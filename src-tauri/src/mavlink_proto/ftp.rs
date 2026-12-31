// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// MAVFTP client (FILE_TRANSFER_PROTOCOL #110): read one file by BurstReadFile, lost packets by ReadFile.
// The reply to request seq n carries seq n + 1; a request re-sent with the same seq makes ArduPilot resend its reply.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use ::mavlink::ardupilotmega::{MavMessage, FILE_TRANSFER_PROTOCOL_DATA};

use super::codec::GCS_SYSTEM_ID;
use super::handler::MavlinkCommand;

pub const OP_TERMINATE_SESSION: u8 = 1;
pub const OP_RESET_SESSIONS: u8 = 2;
pub const OP_OPEN_FILE_RO: u8 = 4;
pub const OP_READ_FILE: u8 = 5;
pub const OP_BURST_READ_FILE: u8 = 15;
pub const OP_ACK: u8 = 128;
pub const OP_NAK: u8 = 129;

pub const ERR_FAIL_ERRNO: u8 = 2;
pub const ERR_EOF: u8 = 6;

/// Data bytes per frame: the 251-byte payload minus the 12-byte header.
pub const DATA_MAX: usize = 239;
/// The size an open reply claims is the FC's word: larger files are refused, the buffer is never sized by it alone.
pub const FILE_MAX: usize = 16 << 20;
const PREALLOC_MAX: usize = 1 << 20;
/// ArduPilot ends a burst after this many packets.
const BURST_PACKETS: u32 = 2000;
/// A burst counts as stopped after this many reply timeouts without a packet: ArduPilot spaces burst packets to a
/// third of the port's bandwidth, over 1.6 s apart at 4800 baud.
const BURST_IDLE_FACTOR: u32 = 3;
const HEADER_LEN: usize = 12;
const AUTOPILOT_COMPONENT: u8 = 1;

/// One FTP user per process: the handler has one receiver slot per link, and ArduPilot one session per requester.
static FTP_SLOT: Mutex<()> = Mutex::new(());
static NEXT_TOKEN: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FtpFrame {
    pub seq: u16,
    pub session: u8,
    pub opcode: u8,
    pub req_opcode: u8,
    pub burst_complete: u8,
    pub offset: u32,
    /// `size` bytes of the data field.
    pub data: Vec<u8>,
}

impl FtpFrame {
    pub fn encode(&self) -> [u8; 251] {
        let mut p = [0u8; 251];
        let n = self.data.len().min(DATA_MAX);
        p[0..2].copy_from_slice(&self.seq.to_le_bytes());
        p[2] = self.session;
        p[3] = self.opcode;
        p[4] = n as u8;
        p[5] = self.req_opcode;
        p[6] = self.burst_complete;
        p[8..12].copy_from_slice(&self.offset.to_le_bytes());
        p[HEADER_LEN..HEADER_LEN + n].copy_from_slice(&self.data[..n]);
        p
    }

    /// A `size` beyond the data field is clamped.
    pub fn decode(p: &[u8; 251]) -> Self {
        let n = (p[4] as usize).min(DATA_MAX);
        Self {
            seq: u16::from_le_bytes([p[0], p[1]]),
            session: p[2],
            opcode: p[3],
            req_opcode: p[5],
            burst_complete: p[6],
            offset: u32::from_le_bytes([p[8], p[9], p[10], p[11]]),
            data: p[HEADER_LEN..HEADER_LEN + n].to_vec(),
        }
    }
}

/// The link's one MAVFTP receiver. Only the token that registered may clear it.
#[derive(Default)]
pub(crate) struct FtpSlot {
    active: Option<(u64, u8, mpsc::Sender<FtpFrame>)>,
}

impl FtpSlot {
    pub(crate) fn register(&mut self, sysid: u8, token: u64, tx: mpsc::Sender<FtpFrame>) {
        if let Some((old, ..)) = self.active.replace((token, sysid, tx)) {
            log::warn!("MAVFTP receiver replaced (token {} by {}, sysid={})", old, token, sysid);
        }
    }

    pub(crate) fn unregister(&mut self, token: u64) {
        if self.active.as_ref().is_some_and(|(t, ..)| *t == token) {
            self.active = None;
        }
    }

    pub(crate) fn is_active(&self) -> bool {
        self.active.is_some()
    }

    /// True when the frame was taken (from the registered vehicle, addressed to Kite or broadcast).
    pub(crate) fn forward(&mut self, sysid: u8, f: &FILE_TRANSFER_PROTOCOL_DATA) -> bool {
        let Some((_, target, tx)) = &self.active else { return false };
        if *target != sysid || !(f.target_system == GCS_SYSTEM_ID || f.target_system == 0) {
            return false;
        }
        if tx.send(FtpFrame::decode(&f.payload)).is_err() {
            self.active = None;
        }
        true
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FtpError {
    Timeout,
    /// NAK error code and, for FailErrno, the errno.
    Nak(u8, u8),
    /// A reply that does not fit the request (wrong offset, missing session data).
    Protocol(String),
    Cancelled,
    Disconnected,
}

impl std::fmt::Display for FtpError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FtpError::Timeout => write!(f, "no reply"),
            FtpError::Nak(code, errno) => write!(f, "NAK {code} (errno {errno})"),
            FtpError::Protocol(s) => write!(f, "{s}"),
            FtpError::Cancelled => write!(f, "cancelled"),
            FtpError::Disconnected => write!(f, "MAVLink handler stopped"),
        }
    }
}

/// Hooks of a running transfer: `cancelled` is polled while waiting, `hold` before every request
/// (it blocks while the link is busy with something that must not share it).
pub struct Hooks<'a> {
    pub cancelled: &'a dyn Fn() -> bool,
    pub hold: &'a dyn Fn() -> Result<(), FtpError>,
}

pub struct FtpClient<'a> {
    cmd_tx: &'a mpsc::Sender<MavlinkCommand>,
    sysid: u8,
    token: u64,
    rx: mpsc::Receiver<FtpFrame>,
    seq: u16,
    timeout: Duration,
    retries: u32,
    _slot: MutexGuard<'static, ()>,
}

impl<'a> FtpClient<'a> {
    /// Waits for the process-wide FTP slot (polling `cancelled`), then registers the handler receiver.
    pub fn open(
        cmd_tx: &'a mpsc::Sender<MavlinkCommand>,
        sysid: u8,
        timeout: Duration,
        retries: u32,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Self, FtpError> {
        let slot = loop {
            match FTP_SLOT.try_lock() {
                Ok(g) => break g,
                Err(std::sync::TryLockError::Poisoned(p)) => break p.into_inner(),
                Err(std::sync::TryLockError::WouldBlock) => {
                    if cancelled() {
                        return Err(FtpError::Cancelled);
                    }
                    std::thread::sleep(Duration::from_millis(50));
                }
            }
        };
        let token = NEXT_TOKEN.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = mpsc::channel();
        cmd_tx
            .send(MavlinkCommand::RegisterFtpReceiver { sysid, token, tx })
            .map_err(|_| FtpError::Disconnected)?;
        Ok(Self { cmd_tx, sysid, token, rx, seq: 0, timeout, retries, _slot: slot })
    }

    fn send(&self, frame: &FtpFrame) -> Result<(), FtpError> {
        let msg = MavMessage::FILE_TRANSFER_PROTOCOL(FILE_TRANSFER_PROTOCOL_DATA {
            target_network: 0,
            target_system: self.sysid,
            target_component: AUTOPILOT_COMPONENT,
            payload: frame.encode(),
        });
        let (reply_tx, reply_rx) = mpsc::channel();
        self.cmd_tx
            .send(MavlinkCommand::SendMessage { msg, reply: reply_tx })
            .map_err(|_| FtpError::Disconnected)?;
        match reply_rx.recv_timeout(Duration::from_secs(5)) {
            Ok(Ok(())) => Ok(()),
            _ => Err(FtpError::Disconnected),
        }
    }

    /// One request → its ACK (data) or NAK (`Err(Nak)`); a timeout re-sends the same seq up to `retries` times.
    pub fn request(&mut self, mut frame: FtpFrame, hooks: &Hooks) -> Result<FtpFrame, FtpError> {
        frame.seq = self.seq;
        let want_seq = self.seq.wrapping_add(1);
        for attempt in 0..=self.retries {
            (hooks.hold)()?;
            if attempt > 0 {
                log::debug!("MAVFTP: op {} seq {} re-sent ({}/{})", frame.opcode, frame.seq, attempt, self.retries);
            }
            self.send(&frame)?;
            let deadline = Instant::now() + self.timeout;
            loop {
                if (hooks.cancelled)() {
                    return Err(FtpError::Cancelled);
                }
                let left = deadline.saturating_duration_since(Instant::now());
                if left.is_zero() {
                    break;
                }
                match self.rx.recv_timeout(left.min(Duration::from_millis(100))) {
                    Ok(r) if r.seq == want_seq && r.req_opcode == frame.opcode => {
                        self.seq = want_seq;
                        return match r.opcode {
                            OP_ACK => Ok(r),
                            OP_NAK => Err(FtpError::Nak(
                                r.data.first().copied().unwrap_or(0),
                                if r.data.first() == Some(&ERR_FAIL_ERRNO) { r.data.get(1).copied().unwrap_or(0) } else { 0 },
                            )),
                            other => Err(FtpError::Protocol(format!("reply opcode {other}"))),
                        };
                    }
                    Ok(r) => log::debug!("MAVFTP: stray reply seq {} op {} (waiting for seq {})", r.seq, r.req_opcode, want_seq),
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                    Err(mpsc::RecvTimeoutError::Disconnected) => return Err(FtpError::Disconnected),
                }
            }
        }
        Err(FtpError::Timeout)
    }

    /// Read `path` to its end. `progress(bytes_so_far, size_from_open)` as data arrives. Every read asks for
    /// `DATA_MAX` bytes: ArduPilot's packed files fix the read size at the first read and pad entries to it.
    pub fn read_file(
        &mut self,
        path: &str,
        hooks: &Hooks,
        mut progress: impl FnMut(&[u8], u32),
    ) -> Result<Vec<u8>, FtpError> {
        let _ = self.request(FtpFrame { opcode: OP_RESET_SESSIONS, ..Default::default() }, hooks)?;
        let open = self.request(
            FtpFrame { opcode: OP_OPEN_FILE_RO, data: path.as_bytes().to_vec(), ..Default::default() },
            hooks,
        )?;
        let session = open.session;
        let size = match open.data.as_slice() {
            [a, b, c, d, ..] => u32::from_le_bytes([*a, *b, *c, *d]),
            _ => 0,
        };
        let result = self.read_session(session, size, hooks, &mut progress);
        // Best effort: ArduPilot also closes an idle session by itself after 20 s.
        if !matches!(result, Err(FtpError::Disconnected)) {
            let _ = self.request(FtpFrame { opcode: OP_TERMINATE_SESSION, session, ..Default::default() }, &Hooks {
                cancelled: &|| false,
                hold: &|| Ok(()),
            });
        }
        result
    }

    /// BurstReadFile from the first missing offset; ReadFile for a lost packet between received ones.
    fn read_session(
        &mut self,
        session: u8,
        size: u32,
        hooks: &Hooks,
        progress: &mut impl FnMut(&[u8], u32),
    ) -> Result<Vec<u8>, FtpError> {
        if size as usize > FILE_MAX {
            return Err(FtpError::Protocol(format!("file of {size} bytes is larger than {FILE_MAX}")));
        }
        let mut out: Vec<u8> = Vec::with_capacity((size as usize).min(PREALLOC_MAX));
        let mut chunks: BTreeMap<u32, Vec<u8>> = BTreeMap::new();
        let mut eof = false;
        let mut bursts = 0u32;
        loop {
            let before = out.len();
            take_contiguous(&mut chunks, &mut out);
            if out.len() > FILE_MAX {
                return Err(FtpError::Protocol(format!("file grows past {FILE_MAX} bytes")));
            }
            if out.len() > before {
                progress(&out, size);
            }
            let offset = out.len() as u32;
            let beyond = chunks.keys().any(|&k| k > offset);
            if !beyond {
                if eof {
                    return Ok(out);
                }
                bursts += 1;
                if bursts > 1 + self.retries + out.len() as u32 / (DATA_MAX as u32 * BURST_PACKETS) {
                    return Err(FtpError::Timeout);
                }
                eof = self.burst(session, offset, hooks, &mut chunks)?;
                continue;
            }
            let req = FtpFrame { opcode: OP_READ_FILE, session, offset, ..Default::default() };
            match self.request_read(req, hooks) {
                Ok(r) if r.offset == offset && !r.data.is_empty() => {
                    chunks.insert(offset, r.data);
                }
                Ok(r) => return Err(FtpError::Protocol(format!("read at {offset} answered for {} ({} bytes)", r.offset, r.data.len()))),
                Err(FtpError::Nak(ERR_EOF, _)) => return Ok(out),
                Err(e) => return Err(e),
            }
        }
    }

    /// One burst into `chunks`; `Ok(true)` once the FC reported the end of the file. A burst that stops without
    /// its end (lost packets, the FC's packet limit) leaves the rest to the caller.
    fn burst(&mut self, session: u8, offset: u32, hooks: &Hooks, chunks: &mut BTreeMap<u32, Vec<u8>>) -> Result<bool, FtpError> {
        (hooks.hold)()?;
        let frame = FtpFrame { seq: self.seq, opcode: OP_BURST_READ_FILE, session, offset, data: vec![0u8; DATA_MAX], ..Default::default() };
        self.send(&frame)?;
        let mut got_any = false;
        let mut idle_until = Instant::now() + self.timeout * BURST_IDLE_FACTOR;
        while Instant::now() < idle_until {
            if (hooks.cancelled)() {
                return Err(FtpError::Cancelled);
            }
            match self.rx.recv_timeout(Duration::from_millis(100)) {
                Ok(r) if r.req_opcode == OP_BURST_READ_FILE && r.session == session => {
                    idle_until = Instant::now() + self.timeout * BURST_IDLE_FACTOR;
                    self.seq = r.seq.wrapping_add(1);
                    match r.opcode {
                        OP_ACK => {
                            got_any = true;
                            let done = r.burst_complete != 0;
                            if !r.data.is_empty() {
                                chunks.insert(r.offset, r.data);
                            }
                            if done {
                                return Ok(false);
                            }
                        }
                        OP_NAK if r.data.first() == Some(&ERR_EOF) => return Ok(true),
                        OP_NAK => return Err(FtpError::Nak(r.data.first().copied().unwrap_or(0), r.data.get(1).copied().unwrap_or(0))),
                        other => return Err(FtpError::Protocol(format!("burst reply opcode {other}"))),
                    }
                }
                Ok(r) => log::debug!("MAVFTP: stray reply seq {} op {} during a burst", r.seq, r.req_opcode),
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => return Err(FtpError::Disconnected),
            }
        }
        if !got_any {
            log::debug!("MAVFTP: burst at {} got no reply", offset);
        }
        // The next request must not reuse a seq the FC may still answer.
        self.seq = self.seq.wrapping_add(1);
        Ok(false)
    }

    /// ReadFile carries the wanted byte count in `size`, which `encode` takes from `data.len()` (zeros, trimmed on the wire).
    fn request_read(&mut self, req: FtpFrame, hooks: &Hooks) -> Result<FtpFrame, FtpError> {
        let frame = FtpFrame { data: vec![0u8; DATA_MAX], ..req };
        self.request(frame, hooks)
    }
}

/// Move the chunks that continue `out` without a gap into it.
fn take_contiguous(chunks: &mut BTreeMap<u32, Vec<u8>>, out: &mut Vec<u8>) {
    while let Some(d) = chunks.remove(&(out.len() as u32)) {
        out.extend_from_slice(&d);
    }
    // Chunks that start inside what is already there (a re-sent packet) add nothing.
    let have = out.len() as u32;
    chunks.retain(|&k, _| k > have);
}

impl Drop for FtpClient<'_> {
    fn drop(&mut self) {
        let _ = self.cmd_tx.send(MavlinkCommand::UnregisterFtpReceiver { token: self.token });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_layout_round_trips() {
        let f = FtpFrame { seq: 0x1234, session: 2, opcode: OP_READ_FILE, req_opcode: 0, burst_complete: 0, offset: 0x0102_0304, data: vec![9; 7] };
        let p = f.encode();
        assert_eq!(&p[0..12], &[0x34, 0x12, 2, OP_READ_FILE, 7, 0, 0, 0, 0x04, 0x03, 0x02, 0x01]);
        assert_eq!(FtpFrame::decode(&p), f);
    }

    #[test]
    fn contiguous_chunks_are_joined_up_to_the_first_gap() {
        let mut chunks = BTreeMap::new();
        chunks.insert(0, vec![1, 2]);
        chunks.insert(2, vec![3]);
        chunks.insert(6, vec![7]);
        chunks.insert(1, vec![9]); // overlaps what is joined already
        let mut out = Vec::new();
        take_contiguous(&mut chunks, &mut out);
        assert_eq!(out, vec![1, 2, 3]);
        assert_eq!(chunks.keys().copied().collect::<Vec<_>>(), vec![6]);
    }

    #[test]
    fn oversized_size_is_clamped() {
        let mut p = [0u8; 251];
        p[4] = 250;
        assert_eq!(FtpFrame::decode(&p).data.len(), DATA_MAX);
    }
}
