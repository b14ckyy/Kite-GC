# Video problems

Find the heading that matches what you see; each entry gives the cause and the fix. The entries run
from a feed that won't start, through a picture that plays badly, to platform specifics. For how the
video feature works in the first place, see the **[Video guide](../guides/video.md)**.

## A local camera / capture card doesn't appear

**Cause:** the device was connected after the list opened, another app holds it, the operating system
has not granted Kite camera access, or the device is not exposed to the ordinary camera list.

**Fix:**

- **Connect it before opening the source list**, then reopen the **Camera** dropdown: devices are
  enumerated when the list opens.
- **Close other apps using it.** A webcam or capture card can usually be opened by **one app at a
  time**; quit anything else holding it (OBS, a browser tab, another GCS).
- **Check OS permissions.** The operating system may need to grant camera access to Kite.
- **Try Native Capture (Advanced).** Some capture devices, notably certain USB HDMI dongles and
  especially on Linux, aren't exposed to the **Camera** list but *are* reachable through **Native
  Capture (Advanced)**. Switch the source kind and reopen the device dropdown. Native Capture uses the
  **ffmpeg** helper, which Kite downloads automatically the first time.

## An RTSP stream won't start

**What you see:** **Start** brings up no picture, or the stream stops with an error message.

**Cause:** a helper is missing, the address or the network is wrong, the transport doesn't match the
server, or Kite cannot play the stream. Which helper is needed depends on how your machine plays RTSP:

| Path | Used | Needs |
|---|---|---|
| **Native RTSP client** | with the *Native RTSP client* toggle in the Video panel on (the default); Android, iPhone and iPad always use it and have no toggle | **no helper at all**: no MediaMTX, no ffmpeg |
| **Classic, direct path** | with the toggle off, on Windows and macOS | **MediaMTX**, a small bundled engine Kite downloads automatically the first time you start an RTSP source |
| **Classic, image path** | with the toggle off, where the browser engine offers no direct video path (common on Linux, see [below](#linux-high-cpu-load-or-a-stuttering-picture)), and always for a source that already sends **MJPEG**, which the direct path cannot carry | only the **ffmpeg** helper, no MediaMTX |

**Fix:**

- **Try the classic path.** If a stream won't start with the Native RTSP client, switching the toggle
  off is the quickest test (desktop only).
- **Let the helper download finish.** The Video panel shows the status of whichever helper your
  machine needs and offers the download if it's missing. If the download fails (no internet, or an
  unsupported CPU architecture), you get a hint to install it manually. On a machine that only ever
  uses the image path, MediaMTX is neither required nor offered.
- **Check the URL and reachability.** A typo, a camera that's off, a firewall, or a source on a
  different network will all stop it. Confirm the exact `rtsp://…` URL works in another player (e.g.
  VLC) from the same machine.
- **Match the transport.** Some servers are **UDP-only** (they reject TCP clients): set the
  connection's **Transport** to **UDP** in the Video panel. If UDP is blocked on your network, try
  **TCP**. What **Auto** does depends on the path:
    - Native RTSP client: tries UDP first and switches to TCP when no packets arrive.
    - Classic direct path: lets the engine negotiate, and falls back to an ffmpeg reader for servers
      that refuse every forced transport.
    - Image path: ffmpeg negotiates the transport itself and reads both.
- **Read the error.** Kite stops instead of reconnecting when retrying cannot help:

| Message | What to do |
|---|---|
| *"That is not an RTSP address — it has to start with rtsp:// (or rtsps://)."* | Fix the URL. |
| *"The server refuses unicast streaming (RTSP 461) …"* (Native RTSP client) | The server only offers multicast; check its unicast / multicast setting. |
| *"No supported video track for this path — the stream offers …"* (Native RTSP client) | The stream's codec is not supported; see [the next entry](#the-stream-keeps-showing-reconnecting). |
| *"This stream's codec cannot be carried over WebRTC (e.g. HEVC). Enable the native RTSP client instead."* (classic direct path) | Switch the **Native RTSP client** on. |

## The stream keeps showing "Reconnecting…"

**What you see:** the video shows **"Reconnecting…"** and the picture never comes back. Kite **keeps
trying until the stream returns or you press Stop**.

**Cause:** Kite lost the feed, or never got a picture it can play. Check the codec first: from Kite's
side an unplayable stream and an unreachable one look much alike, so on the classic path a stream it
cannot play retries forever instead of reporting a codec problem.

- **The codec.** Over RTSP Kite supports **H.264 and MJPEG** everywhere. **HEVC/H.265** plays only
  where the **Native RTSP client** decodes (Android, iPhone and iPad always; Windows, Linux and macOS with the
  client on, the default; Windows additionally needs the "HEVC Video Extensions"), plus macOS on the
  classic path, whose browser engine plays HEVC itself. A stream in a codec the classic path cannot
  play on your system (HEVC elsewhere, and often VP8, VP9 or AV1) can fail in exactly this way there.
  The Native RTSP client and, for HEVC, the classic direct path stop with a codec error instead (see
  [An RTSP stream won't start](#an-rtsp-stream-wont-start)).
- **The source** is down or unreachable.
- **The transport** doesn't match the server (see [above](#an-rtsp-stream-wont-start)).
- **A firewall** started blocking the media packets.

**Fix:**

- If another player shows your stream fine while Kite only reconnects, check the codec at the source
  first. Switching it to **H.264** is the quickest test. (Codec support is limited by what we can
  test, not by what is possible; a request is welcome.)
- Otherwise check the source in another player, the **Transport** setting and the firewall.

A few reconnect cycles in a row are normal when a source restarts or the network path changes (e.g.
switching between Wi-Fi and a cellular link).

## A specific RTSP server gives a black screen

**What you see:** a black screen from one particular server, notably the **OBS RTSP server**, with the
**Native RTSP client** switched off.

**Cause:** some servers reject the classic engine's native reader. Kite automatically retries such
sources through an **ffmpeg fallback** reader, but that needs **ffmpeg**, a separate optional download.

**Fix:** the Video panel offers an **ffmpeg (fallback)** download when it's missing. Install it and
start the stream again. The panel shows **which reader is live** (native vs the ffmpeg fallback), so
you can tell which path your source is using.

## The picture stutters or shows "frames out of order"

**Cause:** almost always the **source encoder**, not Kite. The classic direct path (Native RTSP
client off) uses WebRTC, which tolerates **B-frames** poorly. Real **FPV / DJI / IP-camera** streams
are usually fine (no B-frames). This is a property of the stream Kite receives; it can't be fixed
downstream for a pass-through feed.

**Fix:** set **OBS** and similar software encoders to **B-frames = 0**, a **baseline / main** profile
and an **ultra-low-latency** tuning.

## Playback looks uneven (micro-stutter, no real freezes)

**What you see:** the stream runs without dropouts, but single frames look duplicated or skipped, most
visible in smooth camera pans.

**Cause:** the frames arrive slightly unevenly (network jitter).

**Fix:** raise the **Smoothing buffer (frames)** in the Video panel (RTSP section, below the
connection list) one step at a time (see the
[video guide](../guides/video.md#rtsp-connections-transport-and-auto-reconnect)). Each step trades one
frame time of latency (~17 ms at 60 fps) for smoothing; it works on both video paths. On a clean
local network the buffer usually makes no visible difference: leave it at **0** there.

## The picture is smooth, then hitches — over and over, at a steady rhythm

**What you see:** a stutter that returns **on a regular beat**: every ten seconds or so, a second or
two of jerky picture, then smooth again.

**Cause:** the **network link**, not Kite and not the encoder. A decoder that can't keep up drops
frames evenly; it doesn't hand you a smooth picture for ten seconds and then a burst. The usual cause
is **Wi-Fi**: a laptop periodically looks around for other access points, and while it does, traffic
pauses for a tenth of a second or more. Either end of the link can do it: the machine running Kite,
or the one sending the stream.

**Check it without Kite:** leave the video running and, from a terminal, ping the source:

```
ping <address-of-your-video-source>
```

If the round-trip times jump from a few milliseconds to a hundred or more **in clusters that repeat
on the same rhythm as the stutter**, the link is the cause, and no video setting will help.

**Fix:**

- **Use a cable** on either machine, which is the quickest way to confirm it.
- Move closer to the access point, or onto a less crowded channel.
- If the machine has to stay on Wi-Fi, turning off its power-saving mode for the wireless adapter is
  worth a try.
- **Raise the smoothing buffer** (see [Playback looks uneven](#playback-looks-uneven-micro-stutter-no-real-freezes))
  if you have to live with the link. It cannot bring back frames that never arrived, but it holds a
  small cushion of frames and plays them out evenly, so a short pause in delivery no longer becomes a
  visible hitch. Match it to the gaps you measured: a pause of a tenth of a second needs about six
  frame times at 60 fps to be covered completely, so a setting that is too small will smooth part of
  the hitch and no more. With the [Debug Monitor](reporting-issues.md#advanced-the-debug-monitor-debug) open (Video stats), *Smoothing buffer held* shows what the cushion
  actually contains: if it keeps falling to zero, the link's pauses are longer than the depth you chose.

## Latency is high

**What you see:** the picture lags far behind. With a sensibly configured encoder, end-to-end latency
is low (roughly a couple of hundred milliseconds).

**Cause:** usually the **source**: a large keyframe interval, a big encoder buffer, or a
non-low-latency tuning. Every **Smoothing buffer** step above 0 also adds latency on purpose.

**Fix:** tune the encoder / camera for low-latency streaming, and set the **Smoothing buffer** in the
Video panel's RTSP section back to 0 for the minimum.

## macOS: an H.264 stream freezes and reconnects every few seconds

**What you see:** on the classic path (**Native RTSP client** switched off), with H.264 from **OBS
using a hardware encoder** (NVENC and Quick Sync in our tests), the picture stops right after it
starts, and Kite reconnects every few seconds, over and over.

**Cause:** the stream itself: the macOS browser engine's decoder refuses it, and the classic path
hands the stream on unchanged. The same stream plays with the **Native RTSP client** on, and the same
source plays on the classic path once OBS encodes in software (x264). Other hardware encoders may
behave the same; we have not seen it with a camera so far.

**Fix:**

- **Turn the Native RTSP client on** (Video panel → RTSP section; it is the default). That is the fix.
- If you need the classic path, switch the source to a software H.264 encoder.

## Linux: high CPU load or a stuttering picture

**First:** if the stream is H.264 or HEVC, make sure the **Native RTSP client** is on (the default;
Video panel → RTSP section). It takes the browser engine out of the picture entirely and decodes in
hardware where the machine can. Everything below applies to the **classic path**, with the Native RTSP
client switched off.

**Cause:** on the classic path Kite depends on your distribution's browser-engine build for video (see
the **[platform notes](../guides/video.md#platform-notes-what-to-expect-per-operating-system)** in the
guide). Where the engine offers no direct playback path, Kite converts the stream frame by frame,
which is what drives the CPU up and limits the resolution you can sustain.

**Check what your system offers.** Restart Kite, start your stream, then open the log
(**Settings → Data → Diagnostics**, the default **Warnings** level is enough) and look for:

```
[webkit]    WebKitGTK 2.xx.y — enable-webrtc set, reads back as true
[gstreamer] webrtcbin=… · ice(nice)=… · dtls=… · srtp=… · rtpbin=… · h264 decoders=[…]
            WebRTC is unavailable in this WebView — falling back to the MJPEG image path
```

**If the last line is there, the direct playback path isn't available on this machine.** You cannot
install your way out of this one: the direct video path is a **compile-time option of the browser
engine**. If your distribution built WebKitGTK without it, no package adds it, and the engine still
reports the feature as "enabled" because that switch only sets a preference with nothing behind it.
Several distributions build it that way, **Debian 13** (engine 2.52.5) and the **Raspberry Pi 5**
among them. You can check your own machine in a terminal (`strings` comes with `binutils`):

```bash
strings /usr/lib/*/libwebkit2gtk-4.1.so.0 | grep -cw createOffer
```

- **0**: this engine has no WebRTC compiled in. Kite's image path is then the normal, expected path
  on that machine and the log line above is not a fault to chase; go on with the fixes below, which
  are the ones that actually help.
- **1 or more**: the engine can do it, and then the plugins do matter: if any of `webrtcbin`,
  `ice(nice)`, `dtls`, `srtp` or `rtpbin` reads `false` in your log, install
  `gstreamer1.0-plugins-bad`, `gstreamer1.0-nice`, `gstreamer1.0-plugins-good`, plus
  `gstreamer1.0-libav` if the decoder list is empty (recent Kite **.deb** packages request these
  automatically on install).

**Hardware conversion is used automatically where it exists.** Kite tests the machine once, the first
time it is needed, and writes the verdict to the log:

| Hardware | What it does | Log line |
|---|---|---|
| Desktop graphics, Intel and AMD (VAAPI) | **both halves**, decoding and re-encoding, with the frames never leaving the GPU: a large saving | `[ffmpeg] VAAPI hardware H.264-decode + MJPEG-encode: …` |
| Boards whose chip decodes H.264 itself (Raspberry Pi 3 and 4 among them) | the **decoding half** | `[ffmpeg] V4L2 hardware H.264 decoding: …` |
| Raspberry Pi 5 | nothing: it has no such decoder, everything is done on the CPU | |
| NVIDIA cards | **not specifically covered**: if the test fails, Kite converts on the CPU | |

Kite deliberately uses hardware only when it can do the *whole* conversion on a desktop GPU: doing
just one half there means copying every frame back out of graphics memory, which is slower than
staying on the CPU altogether.

**Fix:**

- **Send a smaller or slower stream from the source.** This is the one lever that really works,
  because it removes the work at *every* stage: network, decoding, conversion and display. On a
  single-board computer, 480p at 30 fps is comfortable where 720p60 is not; converting a 720p60
  stream in software is simply beyond a small machine, and no setting inside Kite changes that. Set
  it where the stream is produced (your video transmitter, camera or streaming server), not in Kite.
- **Force the CPU path** if the picture is broken or unstable with hardware conversion: switch on
  **Disable hardware acceleration** in the Video panel. It only appears when the test above found
  working hardware, since otherwise the conversion already runs on the CPU. The Video panel also
  states which path is live: `Transcode: Hardware`, `Software`, or `Copy` when nothing needs
  converting at all.
- **Show the video in fewer places at once.** The stream is read and decoded **once** for all of
  them, but every visible surface (widget, floating window, fullscreen swap) is still drawn and
  composited separately, so closing the ones you don't need helps.

**Expect each frame to cost more here than on Windows.** Even with the conversion sorted out, the
picture still has to be decoded for display, and the Linux engine is markedly slower at it, more so
while the machine is busy. A frame rate that is effortless on Windows can be out of reach on
comparable Linux hardware, which is why a smaller stream from the source matters so much more here.

!!! tip "Before blaming the machine: does the stutter have a rhythm?"
    A picture that is smooth for several seconds, hitches briefly and repeats that on a steady beat
    points at the **network link**, not the decoding: see
    [The picture is smooth, then hitches](#the-picture-is-smooth-then-hitches-over-and-over-at-a-steady-rhythm).

## Linux: the CPU stays busy after I stop the video

**What you see:** stopping the feed leaves a processor core fully loaded, and it never drops until you
quit Kite.

**Cause:** a fault in **WebKitGTK 2.50.x**, not in Kite: the video helpers shut down correctly and
drawing stops, but the engine keeps working on something afterwards. Nothing inside Kite can switch it
off. Kite logs the engine version on every start (**Settings → Data → Diagnostics**):

```
[webkit] WebKitGTK 2.50.6 — enable-webrtc set, reads back as true
```

WebKitGTK 2.50 is what **Debian 12, Raspberry Pi OS Bookworm and Ubuntu 22.04** ship, and it is the
reason Kite's Linux downloads are built for newer systems (see
**[Installation](../getting-started/installation.md)**). Debian 13, Raspberry Pi OS Trixie and Ubuntu
24.04 carry 2.52, where the engine settles back to idle.

**Fix:** **upgrade the distribution.** Reinstalling Kite, or building it yourself, cannot change which
engine your system provides.

## Raspberry Pi 5: an HEVC stream freezes and stays dead until a reboot

**What you see:** the picture freezes after a dropout, or right after the stream starts. Stopping
and starting the stream does not bring it back, and no other program on the Pi can play HEVC either,
until the Pi is rebooted.

**Cause:** a fault in the Pi 5's HEVC decoder driver in Linux kernels **before 6.18.48**: a picture
that was lost on the way makes the decoder hang.

**Fix:** update the system and reboot.

```bash
sudo apt update && sudo apt full-upgrade
sudo reboot
uname -r        # 6.18.48 or newer
```

A current Raspberry Pi OS (Trixie) brings a kernel with the fix through this normal update.

For a smooth picture on the Pi 5:

- **Send HEVC, not H.264.** The Pi 5 decodes only HEVC in hardware.
- **Set a short keyframe interval** at the encoder (1 s): after a lost packet Kite holds the picture
  until the next keyframe.
- **Use a Pi 5 with at least 4 GB of RAM.** The 2 GB model is not enough for Kite.

## Raspberry Pi 4: what to expect

Video can work on a Raspberry Pi 4, with limits:

- **H.264 only.** That is the codec Kite decodes in hardware on the Pi 4.
- **No promise of a smooth picture.** Its processor is much weaker than the Pi 5's, and the map and
  the interface need it too. A smaller or slower stream (480p, 30 fps) helps.
- **At least 4 GB of RAM**, as on the Pi 5. The 2 GB model is not enough.

## Raspberry Pi: garbled or black window right after start

**Cause:** a known quirk of the Pi's graphics driver: the very first drawing surface is often invalid.

**What Kite does:** it detects a Raspberry Pi and briefly resizes its own window once the interface
has loaded, which forces a clean surface. If you still see it, the log line
`[gpu] Raspberry Pi framebuffer nudge: …` tells you the workaround ran and which variant it used.

## Still stuck?

Grab a **diagnostic log** (**Settings → Data → Diagnostics → Log Level = Debug (verbose)**, reproduce, then **Open
Folder** — **Share log file** on Android, iPhone and iPad) and attach it when reporting the problem — it records the engine / ffmpeg startup and any error.
See the [connection troubleshooting](connection.md#getting-a-diagnostic-log) page for the log locations.
