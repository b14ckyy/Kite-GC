// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

//! In-process RTSP bridge — the native video path (Dev-Docs active/MOBILE_RTSP.md):
//! Kite's own RTSP client (`video::rtsp`) reads the source (UDP first, automatic TCP
//! fallback) and routes by the negotiated codec:
//!
//! * **MJPEG** (P1) — frames are broadcast on the same local multipart HTTP port the
//!   ffmpeg image path serves. No MediaMTX, no ffmpeg — and byte-compatible part framing,
//!   so every sink, the off-thread reader and the reconnect wiring work unchanged.
//! * **H264** (P2.1, Windows) — access units go straight into the Media Foundation decode
//!   sink (`video::win_sink`), which renders below the WebView in the hole the frontend
//!   cuts. No HTTP leg at all; the frontend drives the sink's rect/visibility.
//!
//! Reuses `mjpeg_server`'s accept/broadcast machinery through a channel-backed `Read`
//! adapter instead of an ffmpeg stdout — the broadcast loop neither knows nor cares where
//! the parts come from. In sink mode nothing is ever broadcast, but the machinery still
//! runs: the frame sender dropping at RTSP-thread end is what turns "the live feed died"
//! into the ended event, identically for both routes.

use std::io::Read;
use std::net::TcpListener;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use super::mjpeg_server::{accept_loop, broadcast_loop, Client, EndedHook};
use super::rtsp::{run_rtsp, LiveRtspStats, RtspConfig, RtspTransport, VideoCodec};
use super::surface::{SinkSurface, SurfaceRect};
#[cfg(target_os = "android")]
use super::android_sink::AndroidVideoSink;
#[cfg(target_os = "windows")]
use super::win_sink::{SinkCodec, WinVideoSink};
#[cfg(target_os = "linux")]
use super::linux_sink::LinuxVideoSink;
#[cfg(any(target_os = "macos", target_os = "ios"))]
use super::apple_sink::AppleVideoSink;

/// The per-OS decode sink behind the shared routing below — same method surface on all
/// three (start's signature differs and is branched at the one call site).
#[cfg(target_os = "windows")]
type PlatformSink = WinVideoSink;
#[cfg(target_os = "android")]
type PlatformSink = AndroidVideoSink;
#[cfg(target_os = "linux")]
type PlatformSink = LinuxVideoSink;
#[cfg(any(target_os = "macos", target_os = "ios"))]
type PlatformSink = AppleVideoSink;

/// How long `start()` waits for the first frame: RTSP negotiation (incl. a possible 2 s
/// UDP→TCP fallback) plus the first JPEG.
const FIRST_FRAME_TIMEOUT: Duration = Duration::from_secs(12);
/// Linux/HEVC: AUs to wait for an SPS before starting the sink without a verdict. Nothing
/// decodes before the first IRAP anyway (the sets ride with it), so this only caps a
/// set-less stream — it must outlast any keyframe interval (120 was one OBS GOP: a race).
#[cfg(target_os = "linux")]
const SPS_WAIT_AUS: u32 = 3600;

/// One JPEG as an mpjpeg part — byte-compatible with ffmpeg's muxer output (`--ffmpeg`
/// boundary, `Content-length` on every part), which is what the broadcast framing and all
/// sinks already parse.
fn mpjpeg_part(jpeg: &[u8], first: bool) -> Vec<u8> {
    let mut out = Vec::with_capacity(jpeg.len() + 96);
    if !first {
        out.extend_from_slice(b"\r\n");
    }
    out.extend_from_slice(b"--ffmpeg\r\nContent-type: image/jpeg\r\n");
    out.extend_from_slice(format!("Content-length: {}\r\n\r\n", jpeg.len()).as_bytes());
    out.extend_from_slice(jpeg);
    out
}

/// `Read` over the frame channel, so the RTSP client can stand where ffmpeg's stdout does.
/// EOF when the sender is dropped — i.e. when the RTSP thread ends, for whatever reason.
struct ChannelRead {
    rx: Receiver<Vec<u8>>,
    buf: Vec<u8>,
    pos: usize,
}

impl Read for ChannelRead {
    fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
        if self.pos >= self.buf.len() {
            match self.rx.recv() {
                Ok(b) => {
                    self.buf = b;
                    self.pos = 0;
                }
                Err(_) => return Ok(0),
            }
        }
        let n = out.len().min(self.buf.len() - self.pos);
        out[..n].copy_from_slice(&self.buf[self.pos..self.pos + n]);
        self.pos += n;
        Ok(n)
    }
}

/// What `start` brought up — decides how the frontend renders the feed.
pub enum Started {
    /// MJPEG broadcast on the local multipart port (the P1 image path).
    Mjpeg { port: u16 },
    /// H264/HEVC into the native decode sink — no local HTTP leg; the frontend
    /// cuts the CSS hole and keeps the sink rect in sync. `codec` names what plays, for
    /// the panel's info line.
    Sink { codec: &'static str },
}

/// RTP 32-bit timestamp → monotonic 64-bit 90 kHz ticks for the sink's sample times.
#[cfg(any(target_os = "windows", target_os = "android", target_os = "linux", target_os = "macos", target_os = "ios"))]
#[cfg_attr(any(target_os = "macos", target_os = "ios"), allow(dead_code))] // Apple feeds the sink `RecordTs`.
#[derive(Default)]
struct SinkTs {
    unwrapped: u64,
    last: Option<u32>,
}

#[cfg(any(target_os = "windows", target_os = "android", target_os = "linux", target_os = "macos", target_os = "ios"))]
#[cfg_attr(any(target_os = "macos", target_os = "ios"), allow(dead_code))]
impl SinkTs {
    fn unwrap(&mut self, ts: u32) -> u64 {
        if let Some(prev) = self.last {
            self.unwrapped = self.unwrapped.wrapping_add(ts.wrapping_sub(prev) as u64);
        }
        self.last = Some(ts);
        self.unwrapped
    }
}

/// RTP time for the recorder: like `SinkTs`, but a step back stays a step back (B-frames arrive in decode
/// order), so the file's times are the presentation times.
#[cfg(any(target_os = "windows", target_os = "android", target_os = "linux", target_os = "macos", target_os = "ios"))]
struct RecordTs {
    ticks: i64,
    last: Option<u32>,
}

#[cfg(any(target_os = "windows", target_os = "android", target_os = "linux", target_os = "macos", target_os = "ios"))]
impl RecordTs {
    fn new() -> Self {
        // Head room for the first pictures stepping back.
        Self { ticks: 1 << 32, last: None }
    }

    fn next(&mut self, ts: u32) -> u64 {
        if let Some(prev) = self.last {
            self.ticks = (self.ticks + ts.wrapping_sub(prev) as i32 as i64).max(0);
        }
        self.last = Some(ts);
        self.ticks as u64
    }
}

#[derive(Default)]
pub struct NativeRtsp {
    inner: Mutex<Option<Running>>,
    /// The active decode sink, when the stream selected that route. Lives on `self` (not
    /// in `Running`) so the rect/visibility commands can reach it without teardown
    /// plumbing; cleared together with the stream.
    #[cfg(any(target_os = "windows", target_os = "android", target_os = "linux", target_os = "macos", target_os = "ios"))]
    sink: Arc<Mutex<Option<PlatformSink>>>,
    /// Which codec the active sink decodes ("H.264"/"H.265"), for the start verdict.
    #[cfg(any(target_os = "windows", target_os = "android", target_os = "linux", target_os = "macos", target_os = "ios"))]
    sink_codec: Arc<Mutex<Option<&'static str>>>,
    /// Live counters of the running stream (fresh per start) — the Debug Monitor's feed.
    live: Mutex<Option<Arc<LiveRtspStats>>>,
    /// Outlives a stream: a reconnect during a recording continues it in a new file.
    recorder: Arc<super::record::VideoRecorder>,
    /// A flight's recordings playing through the decode sink in place of a live stream.
    replay: Mutex<Option<super::record::replay::Replay>>,
    /// Start, stop and replay open run one at a time: each owns the sink slot while it runs.
    lifecycle: Mutex<()>,
    /// Bumped by each of them before it waits for `lifecycle`: a start still waiting for its first
    /// frame sees the change and gives up, instead of holding the newer call for seconds.
    epoch: std::sync::atomic::AtomicU64,
    /// What each window's surface router last published, keyed by window label. The sink always
    /// gets the MERGED list, so one window's push can never drop another window's holes
    /// (VIDEO_MULTISINK_WINDOW.md §4.1).
    surfaces: Mutex<HashMap<String, Vec<SurfaceRect>>>,
    /// Native parent window handle per window label — Windows parents its child surface windows to
    /// it. Seeded with the main window at `start`; the detached video window registers its own.
    parents: Mutex<HashMap<String, isize>>,
}

struct Running {
    stop: Arc<AtomicBool>,
    shutdown: Arc<AtomicBool>,
    rtsp: JoinHandle<()>,
    broadcast: JoinHandle<()>,
    accept: JoinHandle<()>,
}

/// Tear the three threads down in the one order that cannot deadlock and cannot fire a
/// spurious "source died" event: `shutdown` first (so the broadcast's EOF reads as "asked
/// to stop", not "died"), then `stop` (ends the RTSP thread, which drops the frame sender
/// and unblocks the broadcast's channel read), then the joins.
fn teardown(r: Running) {
    r.shutdown.store(true, Ordering::SeqCst);
    r.stop.store(true, Ordering::SeqCst);
    let _ = r.rtsp.join();
    let _ = r.broadcast.join();
    let _ = r.accept.join();
}

impl NativeRtsp {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn recorder(&self) -> &super::record::VideoRecorder {
        &self.recorder
    }

    /// Play `parts` through the decode sink, following `replay_sync`; ends a live stream. Returns the
    /// codec name and the picture size.
    #[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
    pub fn replay_open(
        &self,
        parts: Vec<super::record::replay::ReplayPart>,
        parent_hwnd: Option<isize>,
    ) -> Result<(&'static str, u32, u32), String> {
        use super::record::replay::{probe, Replay};
        self.epoch.fetch_add(1, Ordering::SeqCst);
        let _turn = self.lifecycle.lock().unwrap();
        self.stop_locked();
        if let Some(h) = parent_hwnd {
            self.parents.lock().unwrap().insert("main".to_string(), h);
        }
        let info = probe(&parts).ok_or("none of the flight's recordings can be read")?;
        let codec_name = match info.codec {
            VideoCodec::H265 => "H.265",
            _ => "H.264",
        };
        #[cfg(target_os = "windows")]
        let sink = {
            if parent_hwnd.is_none() {
                return Err("no window to show the video in".into());
            }
            WinVideoSink::start(match info.codec {
                VideoCodec::H265 => SinkCodec::H265,
                _ => SinkCodec::H264,
            })
        };
        #[cfg(target_os = "linux")]
        let sink = LinuxVideoSink::start(info.codec, super::rtsp::probe_au(&info.first_au));
        #[cfg(target_os = "macos")]
        let sink = AppleVideoSink::start(info.codec);
        let sink = sink.map_err(|e| format!("native decode sink failed: {e}"))?;
        *self.sink.lock().unwrap() = Some(sink);
        *self.sink_codec.lock().unwrap() = Some(codec_name);
        *self.live.lock().unwrap() = Some(Arc::new(LiveRtspStats::default()));
        self.push_surfaces();
        let slot = self.sink.clone();
        let replay = Replay::start(parts, move |au, ts, show| {
            if let Some(s) = slot.lock().unwrap().as_ref() {
                if show {
                    s.push(au, ts);
                } else {
                    s.push_hidden(au, ts);
                }
            }
        });
        // Surfaces published before the sink existed get their picture like one that appears later.
        replay.refresh();
        *self.replay.lock().unwrap() = Some(replay);
        log::info!("[video] replay of a recording on the {codec_name} decode sink");
        Ok((codec_name, info.width, info.height))
    }

    /// The replay's flight time (ms), run state and speed. `None` while no recording plays, else whether
    /// a recording covers that time and whether its picture was handed to the sink.
    pub fn replay_sync(&self, flight_ms: f64, playing: bool, rate: f64) -> Option<(bool, bool)> {
        self.replay.lock().unwrap().as_ref().map(|r| r.sync(flight_ms, playing, rate))
    }

    /// Start the native RTSP client on `url` (`transport`: udp | tcp | else auto). Returns once the FIRST
    /// frame arrived, else the client's own error. `parent_hwnd` is needed on Windows only (without it
    /// MJPEG only); `on_ended` fires when a live feed dies, never on stop.
    pub fn start(
        &self,
        on_ended: EndedHook,
        url: &str,
        transport: &str,
        parent_hwnd: Option<isize>,
    ) -> Result<Started, String> {
        let epoch = self.epoch.fetch_add(1, Ordering::SeqCst) + 1;
        let _turn = self.lifecycle.lock().unwrap();
        self.stop_locked();
        // The main window hosts every surface until the detached video window registers itself.
        if let Some(h) = parent_hwnd {
            self.parents.lock().unwrap().insert("main".to_string(), h);
        }

        let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| format!("bind: {e}"))?;
        listener
            .set_nonblocking(true)
            .map_err(|e| format!("set_nonblocking: {e}"))?;
        let port = listener.local_addr().map_err(|e| format!("addr: {e}"))?.port();

        #[cfg(target_os = "windows")]
        let accept = if parent_hwnd.is_some() {
            vec![VideoCodec::Mjpeg, VideoCodec::H264, VideoCodec::H265]
        } else {
            vec![VideoCodec::Mjpeg]
        };
        // Android, Linux, macOS and iOS need no window handle: their sinks reach a host installed at
        // startup (the SurfaceView over JNI / the GTK layer / the AppKit or UIKit view under the WebView).
        #[cfg(any(target_os = "android", target_os = "linux", target_os = "macos", target_os = "ios"))]
        let accept = {
            let _ = parent_hwnd;
            vec![VideoCodec::Mjpeg, VideoCodec::H264, VideoCodec::H265]
        };
        #[cfg(not(any(target_os = "windows", target_os = "android", target_os = "linux", target_os = "macos", target_os = "ios")))]
        let accept = {
            let _ = parent_hwnd;
            vec![VideoCodec::Mjpeg]
        };

        let live = Arc::new(LiveRtspStats::default());
        *self.live.lock().unwrap() = Some(live.clone());

        let cfg = RtspConfig {
            url: url.to_string(),
            transport: match transport {
                "udp" => RtspTransport::Udp,
                "tcp" => RtspTransport::Tcp,
                _ => RtspTransport::Auto,
            },
            accept,
            live: Some(live),
            #[cfg(target_os = "linux")]
            resync_on_loss: super::linux_sink::hevc_decoder_is_stateless(),
            ..Default::default()
        };

        let stop = Arc::new(AtomicBool::new(false));
        let shutdown = Arc::new(AtomicBool::new(false));
        let clients: Arc<Mutex<Vec<Client>>> = Arc::new(Mutex::new(Vec::new()));
        let (frame_tx, frame_rx) = std::sync::mpsc::channel::<Vec<u8>>();
        let (first_tx, first_rx) = std::sync::mpsc::channel::<()>();
        // The RTSP thread's error, for a start that fails before the first frame.
        let error_slot: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));

        let accept = {
            let clients = clients.clone();
            let shutdown = shutdown.clone();
            thread::spawn(move || accept_loop(listener, clients, shutdown))
        };
        // The MJPEG route's first-frame signal comes from the broadcast loop (first part
        // written); the sink route has no broadcast, so it signals through this clone the
        // moment the sink is up and fed.
        let sink_first = first_tx.clone();
        let broadcast = {
            let shutdown = shutdown.clone();
            let reader = ChannelRead { rx: frame_rx, buf: Vec::new(), pos: 0 };
            thread::spawn(move || broadcast_loop(reader, clients, shutdown, Some(first_tx), on_ended))
        };
        let rtsp = {
            let stop = stop.clone();
            let error_slot = error_slot.clone();
            #[cfg(any(target_os = "windows", target_os = "android", target_os = "linux", target_os = "macos", target_os = "ios"))]
            let sink_slot = self.sink.clone();
            #[cfg(any(target_os = "windows", target_os = "android", target_os = "linux", target_os = "macos", target_os = "ios"))]
            let sink_codec_slot = self.sink_codec.clone();
            let recorder = self.recorder.clone();
            thread::spawn(move || {
                recorder.stream_reset();
                let mut first = true;
                #[cfg(not(any(target_os = "windows", target_os = "android", target_os = "linux", target_os = "macos", target_os = "ios")))]
                let _ = &sink_first;
                #[cfg(any(target_os = "windows", target_os = "android", target_os = "linux", target_os = "macos", target_os = "ios"))]
                let mut sink_ts: Option<SinkTs> = None;
                let mut record_ts = RecordTs::new();
                #[cfg(target_os = "linux")]
                let mut aus_without_sps = 0u32;
                let stop_flag = stop.clone();
                let result = run_rtsp(&cfg, &stop, &mut |frame| match frame.codec {
                    VideoCodec::Mjpeg => {
                        let part = mpjpeg_part(&frame.data, first);
                        first = false;
                        let _ = frame_tx.send(part);
                    }
                    #[cfg(any(target_os = "windows", target_os = "android", target_os = "linux", target_os = "macos", target_os = "ios"))]
                    VideoCodec::H264 | VideoCodec::H265 => {
                        // Linux picks its HEVC route from the SPS: hold the start until an AU carries one
                        // (earlier AUs are undecodable), bounded so a set-less stream still gets a sink.
                        #[cfg(target_os = "linux")]
                        let sps = if sink_ts.is_none() && frame.codec == VideoCodec::H265 {
                            match super::rtsp::probe_au(&frame.data) {
                                super::rtsp::SpsProbe::NoSps if aus_without_sps < SPS_WAIT_AUS => {
                                    aus_without_sps += 1;
                                    return;
                                }
                                p => p,
                            }
                        } else {
                            super::rtsp::SpsProbe::NoSps
                        };
                        if sink_ts.is_none() {
                            // First AU decides the route: bring the decode sink up. It
                            // starts as a 1×1 layer — invisible until the frontend cuts
                            // the CSS hole and pushes the real rect.
                            let codec_name = match frame.codec {
                                VideoCodec::H265 => "H.265",
                                _ => "H.264",
                            };
                            #[cfg(target_os = "windows")]
                            let started_sink = {
                                // Each surface brings the window it is parented to, so the sink
                                // needs no handle here — only the route's presence check.
                                if parent_hwnd.is_none() {
                                    return;
                                }
                                let sink_codec = match frame.codec {
                                    VideoCodec::H265 => SinkCodec::H265,
                                    _ => SinkCodec::H264,
                                };
                                WinVideoSink::start(sink_codec)
                            };
                            #[cfg(target_os = "android")]
                            let started_sink = AndroidVideoSink::start(frame.codec);
                            #[cfg(target_os = "linux")]
                            let started_sink = LinuxVideoSink::start(frame.codec, sps);
                            #[cfg(any(target_os = "macos", target_os = "ios"))]
                            let started_sink = AppleVideoSink::start(frame.codec);
                            match started_sink {
                                Ok(sink) => {
                                    *sink_slot.lock().unwrap() = Some(sink);
                                    *sink_codec_slot.lock().unwrap() = Some(codec_name);
                                    sink_ts = Some(SinkTs::default());
                                    record_ts = RecordTs::new();
                                    let _ = sink_first.send(());
                                }
                                Err(e) => {
                                    if let Ok(mut slot) = error_slot.lock() {
                                        slot.get_or_insert(format!("native decode sink failed: {e}"));
                                    }
                                    stop_flag.store(true, Ordering::SeqCst);
                                    return;
                                }
                            }
                        }
                        let record_time = record_ts.next(frame.rtp_timestamp);
                        // Apple's display layer orders frames by PTS itself, so B-frames must step back.
                        #[cfg(any(target_os = "macos", target_os = "ios"))]
                        let ts = record_time;
                        #[cfg(not(any(target_os = "macos", target_os = "ios")))]
                        let ts = sink_ts.as_mut().unwrap().unwrap(frame.rtp_timestamp);
                        recorder.feed(frame.codec, &frame.data, record_time);
                        if let Some(sink) = sink_slot.lock().unwrap().as_ref() {
                            sink.push(frame.data, ts);
                            if let Some(e) = sink.error() {
                                // Fatal decode error: end the stream — the sender drop
                                // below reads as "the feed died" and the frontend
                                // reconnects with a fresh sink.
                                if let Ok(mut slot) = error_slot.lock() {
                                    slot.get_or_insert(format!("native decode sink failed: {e}"));
                                }
                                stop_flag.store(true, Ordering::SeqCst);
                            }
                        }
                    }
                    // Not on the accept list — the client never selects such a track.
                    #[cfg(not(any(target_os = "windows", target_os = "android", target_os = "linux", target_os = "macos", target_os = "ios")))]
                    _ => {}
                });
                match result {
                    Ok(stats) => log::info!(
                        "[video] native RTSP client ended: {:?}, {} frames ({} dropped), rtp recv={} lost={} reordered={} late={}",
                        stats.transport,
                        stats.frames,
                        stats.dropped_frames,
                        stats.rtp.received,
                        stats.rtp.lost,
                        stats.rtp.reordered,
                        stats.rtp.late_dropped,
                    ),
                    Err(e) => {
                        log::warn!("[video] native RTSP client failed: {e}");
                        if let Ok(mut slot) = error_slot.lock() {
                            slot.get_or_insert(e);
                        }
                    }
                }
                // `frame_tx` (moved into the closure) drops here → the broadcast sees EOF.
            })
        };

        // Report success only once the source delivered — mirrors `MjpegServer::start`.
        let deadline = Instant::now() + FIRST_FRAME_TIMEOUT;
        let failure = loop {
            match first_rx.recv_timeout(Duration::from_millis(100)) {
                Ok(()) => break None,
                Err(RecvTimeoutError::Disconnected) => {
                    break Some("the stream ended before delivering a frame".to_string());
                }
                Err(RecvTimeoutError::Timeout) => {
                    if let Some(e) = error_slot.lock().ok().and_then(|s| s.clone()) {
                        break Some(e);
                    }
                    if self.epoch.load(Ordering::SeqCst) != epoch {
                        break Some("stopped before the first frame".to_string());
                    }
                    if Instant::now() >= deadline {
                        break Some(format!(
                            "no video from the source within {} s",
                            FIRST_FRAME_TIMEOUT.as_secs()
                        ));
                    }
                }
            }
        };
        if let Some(mut msg) = failure {
            teardown(Running { stop, shutdown, rtsp, broadcast, accept });
            #[cfg(any(target_os = "windows", target_os = "android", target_os = "linux", target_os = "macos", target_os = "ios"))]
            drop(self.sink.lock().unwrap().take());
            // The RTSP thread may have written the real reason while we were giving up.
            if let Some(e) = error_slot.lock().ok().and_then(|s| s.clone()) {
                msg = e;
            }
            log::warn!("[video] native RTSP client failed to start — {msg}");
            return Err(msg);
        }

        let started = {
            #[cfg(any(target_os = "windows", target_os = "android", target_os = "linux", target_os = "macos", target_os = "ios"))]
            {
                if self.sink.lock().unwrap().is_some() {
                    Started::Sink {
                        codec: self.sink_codec.lock().unwrap().unwrap_or("H.264"),
                    }
                } else {
                    Started::Mjpeg { port }
                }
            }
            #[cfg(not(any(target_os = "windows", target_os = "android", target_os = "linux", target_os = "macos", target_os = "ios")))]
            Started::Mjpeg { port }
        };
        match &started {
            Started::Mjpeg { .. } => {
                log::info!("[video] native RTSP client live on 127.0.0.1:{port}")
            }
            Started::Sink { codec } => {
                log::info!("[video] native RTSP client live on the {codec} decode sink")
            }
        }
        self.inner
            .lock()
            .unwrap()
            .replace(Running { stop, shutdown, rtsp, broadcast, accept });
        // The sink was created mid-stream by the RTSP thread and knows nothing about the surfaces
        // the routers published before that — hand it the current list instead of waiting a frame.
        self.push_surfaces();
        Ok(started)
    }

    /// Stop the client and the broadcast if running. Idempotent; never fires `on_ended`.
    pub fn stop(&self) {
        self.epoch.fetch_add(1, Ordering::SeqCst);
        let _turn = self.lifecycle.lock().unwrap();
        self.stop_locked();
    }

    fn stop_locked(&self) {
        // The replay thread pushes into the sink: it goes first, like the RTSP thread below. Taken out
        // before the join, which can last: `replay_sync` and `sink_surfaces` wait on this lock.
        let replay = self.replay.lock().unwrap().take();
        drop(replay);
        let taken = self.inner.lock().unwrap().take();
        if let Some(r) = taken {
            teardown(r);
            log::info!("[video] native RTSP client stopped");
        }
        // After the joins: the RTSP thread pushed into the sink, so it must be gone first.
        #[cfg(any(target_os = "windows", target_os = "android", target_os = "linux", target_os = "macos", target_os = "ios"))]
        {
            drop(self.sink.lock().unwrap().take());
            *self.sink_codec.lock().unwrap() = None;
        }
        *self.live.lock().unwrap() = None;
    }

    /// Snapshot of the running stream's live counters for the Debug Monitor: the client
    /// side always, plus the decode sink's numbers when that route is active. `None`
    /// while nothing runs.
    pub fn debug_stats(&self) -> Option<serde_json::Value> {
        let live = self.live.lock().unwrap().as_ref().cloned()?;
        use std::sync::atomic::Ordering::Relaxed;
        let transport = match live.transport.load(Relaxed) {
            1 => Some("udp"),
            2 => Some("tcp"),
            _ => None,
        };
        let sink = {
            #[cfg(any(target_os = "windows", target_os = "android", target_os = "linux", target_os = "macos", target_os = "ios"))]
            {
                self.sink.lock().unwrap().as_ref().map(|s| {
                    let size = s.picture_size();
                    // Frames not shown while no surface was on screen: Android's off-screen mode
                    // (PHONE_VIDEO.md D7) or lost surface, the Apple sink with no outputs; 0 elsewhere.
                    #[cfg(any(target_os = "android", target_os = "macos", target_os = "ios"))]
                    let dropped_hidden = s.frames_dropped_hidden();
                    #[cfg(not(any(target_os = "android", target_os = "macos", target_os = "ios")))]
                    let dropped_hidden = 0u64;
                    serde_json::json!({
                        "presented": s.frames_presented(),
                        "droppedHidden": dropped_hidden,
                        "width": size.map(|v| v.0),
                        "height": size.map(|v| v.1),
                        "error": s.error(),
                        "codec": *self.sink_codec.lock().unwrap(),
                    })
                })
            }
            #[cfg(not(any(target_os = "windows", target_os = "android", target_os = "linux", target_os = "macos", target_os = "ios")))]
            None::<serde_json::Value>
        };
        Some(serde_json::json!({
            "active": true,
            "transport": transport,
            "rtpReceived": live.rtp_received.load(Relaxed),
            "rtpLost": live.rtp_lost.load(Relaxed),
            "rtpReordered": live.rtp_reordered.load(Relaxed),
            "rtpLate": live.rtp_late.load(Relaxed),
            "frames": live.frames.load(Relaxed),
            "framesDropped": live.frames_dropped.load(Relaxed),
            "bytes": live.bytes.load(Relaxed),
            "sink": sink,
        }))
    }

    /// Windows only: the AppKit and GTK hosts find a window by its Tauri LABEL, so only the
    /// Windows sink — which parents a child window to a native handle — needs this.
    #[cfg(target_os = "windows")]
    /// Register `window`'s native handle so surfaces published from it can be hosted
    /// (VIDEO_MULTISINK_WINDOW.md §5.1). Called when the detached video window is created — before
    /// its page can publish anything, so its first surface list already resolves to a parent.
    pub fn register_window(&self, window: &str, parent: isize) {
        self.parents
            .lock()
            .unwrap()
            .insert(window.to_string(), parent);
    }

    #[cfg(desktop)]
    /// A window is gone: drop its handle and everything it published. Without this a destroyed
    /// window's holes would keep an output alive over a parent that no longer exists.
    pub fn forget_window(&self, window: &str) {
        self.parents.lock().unwrap().remove(window);
        self.surfaces.lock().unwrap().remove(window);
        self.push_surfaces();
    }

    /// Replace `window`'s published surfaces (VIDEO_MULTISINK_WINDOW.md §4.1) and hand the sink the
    /// merged list. An empty list means that window shows nothing — visibility is implicit, so
    /// there is no second command that could arrive out of order.
    pub fn sink_surfaces(&self, window: &str, rects: Vec<SurfaceRect>) {
        let appeared = {
            let mut all = self.surfaces.lock().unwrap();
            let before: Vec<String> = all.get(window).map(|l| l.iter().map(|r| r.id.clone()).collect()).unwrap_or_default();
            let appeared = rects.iter().any(|r| !before.contains(&r.id));
            if rects.is_empty() {
                all.remove(window);
            } else {
                all.insert(window.to_string(), rects);
            }
            appeared
        };
        self.push_surfaces();
        if appeared {
            if let Some(r) = self.replay.lock().unwrap().as_ref() {
                r.refresh();
            }
        }
    }

    /// Resolve every published surface against its window and hand the list to the active sink.
    /// Surfaces whose window has no native handle yet are dropped rather than guessed.
    fn push_surfaces(&self) {
        #[cfg(any(target_os = "windows", target_os = "android", target_os = "linux", target_os = "macos", target_os = "ios"))]
        {
            let merged: Vec<SinkSurface> = {
                let all = self.surfaces.lock().unwrap();
                let parents = self.parents.lock().unwrap();
                // The main window first, then the others by label: a HashMap iterates in an
                // arbitrary order, and the sink serves the FIRST entries — which window keeps its
                // picture must not depend on that.
                let mut windows: Vec<&String> = all.keys().collect();
                windows.sort_by_key(|w| (w.as_str() != "main", w.as_str()));
                windows
                    .into_iter()
                    .flat_map(|win| {
                        let parent = parents.get(win).copied().unwrap_or(0);
                        all[win]
                            .iter()
                            .map(move |r| SinkSurface::new(win, parent, r))
                    })
                    .collect()
            };
            if let Some(s) = self.sink.lock().unwrap().as_ref() {
                s.set_surfaces(&merged);
            }
        }
    }

    /// Smoothing-buffer depth for the decode sink (frames, 0 = present on decode).
    pub fn sink_buffer(&self, frames: u32) {
        #[cfg(any(target_os = "windows", target_os = "android", target_os = "linux", target_os = "macos", target_os = "ios"))]
        if let Some(s) = self.sink.lock().unwrap().as_ref() {
            s.set_buffer(frames);
        }
        #[cfg(not(any(target_os = "windows", target_os = "android", target_os = "linux", target_os = "macos", target_os = "ios")))]
        let _ = frames;
    }

    /// Horizontal mirror / 180° rotation of the decode sink's picture.
    pub fn sink_orient(&self, mirror: bool, rotate180: bool) {
        #[cfg(any(target_os = "windows", target_os = "android", target_os = "linux", target_os = "macos", target_os = "ios"))]
        if let Some(s) = self.sink.lock().unwrap().as_ref() {
            s.set_orient(mirror, rotate180);
        }
        #[cfg(not(any(target_os = "windows", target_os = "android", target_os = "linux", target_os = "macos", target_os = "ios")))]
        let _ = (mirror, rotate180);
    }

    /// `(frames_presented, picture_size, error)` of the active decode sink; `None` while
    /// no sink runs. Test hook for the Windows/Linux sink end-to-end tests — nothing in the app polls it.
    #[cfg(all(test, any(target_os = "windows", target_os = "linux")))]
    pub fn sink_stats(&self) -> Option<(u64, Option<(u32, u32)>, Option<String>)> {
        #[cfg(any(target_os = "windows", target_os = "android", target_os = "linux", target_os = "macos", target_os = "ios"))]
        {
            self.sink
                .lock()
                .unwrap()
                .as_ref()
                .map(|s| (s.frames_presented(), s.picture_size(), s.error()))
        }
        #[cfg(not(any(target_os = "windows", target_os = "android", target_os = "linux", target_os = "macos", target_os = "ios")))]
        None
    }
}

impl Drop for NativeRtsp {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write as _;

    /// End-to-end backend slice against a real RTSP source (tools/simulators/rtsp_test_server.py, a
    /// UAV-Link, an IP cam): client → depacketizer → broadcast → HTTP multipart out.
    /// `KITE_RTSP_URL=rtsp://... cargo test serves_multipart -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn serves_multipart_from_a_real_rtsp_source() {
        let Ok(url) = std::env::var("KITE_RTSP_URL") else {
            eprintln!("KITE_RTSP_URL not set — skipping");
            return;
        };
        let server = NativeRtsp::new();
        let started = server.start(Arc::new(|| {}), &url, "auto", None).expect("start");
        let Started::Mjpeg { port } = started else {
            panic!("expected the MJPEG broadcast route (no parent hwnd was given)");
        };

        let mut sock = std::net::TcpStream::connect(("127.0.0.1", port)).expect("connect");
        sock.write_all(b"GET / HTTP/1.1\r\n\r\n").unwrap();
        sock.set_read_timeout(Some(Duration::from_secs(5))).ok();
        let mut buf = vec![0u8; 512 * 1024];
        let mut got = 0usize;
        while got < buf.len() {
            match sock.read(&mut buf[got..]) {
                Ok(0) => break,
                Ok(n) => {
                    got += n;
                    if got > 200_000 {
                        break;
                    }
                }
                Err(_) => break,
            }
        }
        server.stop();

        let data = &buf[..got];
        let parts = data.windows(8).filter(|w| *w == b"--ffmpeg").count();
        eprintln!("read {got} bytes, {parts} multipart parts");
        assert!(parts >= 2, "expected several multipart JPEG parts, got {parts}");
        assert!(
            data.windows(2).any(|w| w == [0xFF, 0xD8]),
            "expected a JPEG SOI marker in the stream"
        );
    }

    /// End-to-end backend slice of the H264 route (start tools/simulators/rtsp_test_server.py
    /// --codec h264 first): client → depacketizer → routing → MF decode sink, on a real
    /// host window standing in for the Tauri main window.
    /// `KITE_RTSP_URL=rtsp://... cargo test streams_h264_into -- --ignored --nocapture`
    #[cfg(target_os = "windows")]
    #[test]
    #[ignore]
    fn streams_h264_into_the_native_sink() {
        use windows::core::w;
        use windows::Win32::System::LibraryLoader::GetModuleHandleW;
        use windows::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, RegisterClassW,
            TranslateMessage, MSG, WINDOW_EX_STYLE, WNDCLASSW, WS_OVERLAPPEDWINDOW, WS_VISIBLE,
        };

        let Ok(url) = std::env::var("KITE_RTSP_URL") else {
            eprintln!("KITE_RTSP_URL not set — skipping");
            return;
        };

        unsafe extern "system" fn host_proc(
            hwnd: windows::Win32::Foundation::HWND,
            msg: u32,
            wp: windows::Win32::Foundation::WPARAM,
            lp: windows::Win32::Foundation::LPARAM,
        ) -> windows::Win32::Foundation::LRESULT {
            unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
        }

        let (hwnd_tx, hwnd_rx) = std::sync::mpsc::channel::<isize>();
        std::thread::spawn(move || unsafe {
            let class = w!("KiteNativeRtspBenchHost");
            let wc = WNDCLASSW {
                lpfnWndProc: Some(host_proc),
                hInstance: GetModuleHandleW(None).unwrap().into(),
                lpszClassName: class,
                ..Default::default()
            };
            RegisterClassW(&wc);
            let hwnd = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                class,
                w!("Kite native RTSP bench"),
                WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                120,
                120,
                740,
                520,
                None,
                None,
                None,
                None,
            )
            .unwrap();
            let _ = hwnd_tx.send(hwnd.0 as isize);
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        });
        let host = hwnd_rx.recv_timeout(Duration::from_secs(5)).expect("host window");

        let server = NativeRtsp::new();
        let started = server
            .start(Arc::new(|| {}), &url, "auto", Some(host))
            .expect("start");
        assert!(
            matches!(started, Started::Sink { .. }),
            "expected the H264 decode-sink route for this source"
        );
        server.sink_surfaces(
            "main",
            vec![SurfaceRect {
                id: "main".into(),
                x: 40,
                y: 40,
                w: 640,
                h: 400,
                cx: 40,
                cy: 40,
                cw: 640,
                ch: 400,
            }],
        );
        std::thread::sleep(Duration::from_secs(6));
        let (presented, size, err) = server.sink_stats().expect("sink stats");
        eprintln!("presented={presented} size={size:?} err={err:?}");
        server.stop();
        assert!(server.sink_stats().is_none(), "sink must be gone after stop");
        assert!(err.is_none(), "sink error: {err:?}");
        assert!(presented > 50, "expected >50 presented frames, got {presented}");
    }
}
