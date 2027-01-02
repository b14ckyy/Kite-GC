# Video

Kite can show a live video feed alongside (or behind) the map — a **local capture device** such as a
webcam or USB capture card, or an **RTSP stream** from a network video source. Open it from the
**Video** tool on the navigation rail.

## Choosing a source

Pick the **source kind** from the dropdown, set it up, then **Start** / **Stop** the feed. Your choice
is remembered.

| Source | What it is | Where |
|---|---|---|
| **Camera (device)** | a webcam or capture card, opened through the system's camera access | everywhere |
| **Native Capture (Advanced)** | the same devices through Kite's capture engine, for more control | desktop |
| **RTSP (network)** | a network stream by its `rtsp://…` address | everywhere |

!!! info "RTSP video codecs"
    Kite plays **H.264**, **HEVC / H.265** and **MJPEG**.

    - **H.264** is the usual choice and works everywhere.
    - **HEVC** needs the *Native RTSP client*, which is the default on every platform. On Windows it
      also needs the free "HEVC Video Extensions" from the Microsoft Store.
    - **MJPEG** costs more bandwidth, but nothing is converted: the lightest option for the computer.

    Other codecs (VP8, VP9, AV1) are not supported by the Native RTSP client. With the client
    switched off, the external engine may play them, depending on the operating system; this is
    untested.

![The Video panel](../assets/guides/video/video_panel.webp)
/// caption
The Video panel with an RTSP stream running: the status line, the saved connections, transport, buffer
and picture options, and the recording switch.
///

### Camera (device) vs Native Capture — which should I use?

Both play a local capture device; they differ in **how** they open it.

| | **Camera (device)** | **Native Capture (Advanced)** |
|---|---|---|
| Setup | Nothing to install | Needs the **ffmpeg** helper (downloaded automatically) |
| Device list | What the system exposes to apps | Read from the capture hardware — can find devices the Camera list doesn't show (e.g. some USB HDMI capture dongles) |
| Resolution / frame rate | A **request**: Auto / 480p / 720p / 1080p and Auto / 30 / 60 fps; the camera picks the closest mode | **Device-verified**: only what your device reports |
| [Detached window](#where-the-video-shows) | No | Yes |

**Start with Camera (device).** Switch to **Native Capture** if your device isn't listed, or to pin an
exact resolution and frame rate.

### Picture settings

- **Resolution**, **Frame rate** and, for Native Capture, **Format** — what the source offers. Where
  the device offers **MJPEG**, take it: the picture is passed through without conversion.
- **Mirror horizontally** — flips the picture, for a front-facing camera. Not available on Android for
  an H.264 / HEVC stream.
- **Rotate 180°** — for a camera mounted upside down.

The panel has no preview: the picture is in the floating window or the Video widget (see
[Where the video shows](#where-the-video-shows)). The top of the panel shows the state of the source
and, while it is live, resolution, frame rate and codec.

### RTSP connections, transport and auto-reconnect

Type the `rtsp://…` address and press **Start**.

- **Transport** — **Auto** (the default) tries UDP first and falls back to TCP. Force **UDP** for a
  UDP-only source (some FPV air units), **TCP** when the network blocks UDP.
- **Save** stores the address and transport as a named entry. A click on an entry in the list
  connects to it; ✎ edits it, the red bin button removes it.
- **Smoothing buffer (frames)** — **0** (the default) is the lowest latency. Raise it step by step
  when playback looks uneven on a jittery link such as cellular; every step adds one frame of delay.
- **Native RTSP client** (desktop; on by default) — Kite's own stream client with hardware decoding.
  Switch it off only when a source does not work with it; Kite then uses an external engine.
  Android, iPhone and iPad always use the native client.

**Auto-reconnect:** when a running stream drops or stalls, Kite reconnects by itself and keeps trying
until the stream is back or you press **Stop**. The video shows **"Reconnecting… (n)"** meanwhile. A
stream Kite cannot play at all stops with a message instead — see
**[Video troubleshooting](../troubleshooting/video.md#an-rtsp-stream-wont-start)**.

### Recording the RTSP stream (desktop)

Switch on **Record the video stream** and Kite saves the video of every flight as a file: from arming
to disarming, including the last seconds before you armed. Recording needs a connected aircraft;
without a link nothing is recorded.

| | |
|---|---|
| **Needs** | the Native RTSP client and an H.264 or HEVC stream; Windows, Linux, macOS |
| **Format** | `.mkv`, the stream as it arrives without re-encoding; plays in VLC, mpv and the Windows media player |
| **Folder** | the **Recording folder**: by default `KiteGC` in your videos folder, `data/Videos` for a [portable copy](../getting-started/installation.md#installed-vs-portable-mode). **Choose folder** changes it |
| **File name** | vehicle name and local time, e.g. `Wing_2026-11-20_14-05-31.mkv` |

While a recording runs, a line below the recording folder shows the file and its size. If writing
fails, it reads *Recording failed:* followed by the error.

**MJPEG streams are not recorded.** At a useful bitrate for 720p to 1080p, an MJPEG recording takes
10 to 20 GB per hour.

**Recordings belong to their flight.** When the flight is saved, its details in the logbook show the
recording under **Video**, and the files move into a folder of their own, `Flights/<name>/`.
**Show folder** in the flight details opens it.

- **Renaming and sorting is fine.** Kite finds a recording again under another name or in a
  subfolder (up to six levels deep), as long as it stays below the recording folder. A file Kite
  cannot find is shown struck through in the flight details.
- **Do not convert or re-save a file** with another program: it loses the link to its flight.
- **A dropout splits the file.** When the stream reconnects during a flight, the recording goes on in
  a new file (`…_part2.mkv`). A new file also starts just below 4 GB. See the
  [FAQ](../faq.md#why-does-one-flight-have-several-video-files).
- **Nothing is lost when Kite closes or crashes mid-flight.** What was written stays and joins the
  flight when that is saved after the next start; after a crash the last seconds can be missing.
- **Clean up unlinked recordings…** (shown while recording is switched on) lists the recordings no
  flight is linked to — typically of flights you deleted — and removes them when you confirm. It
  leaves alone a recording that is still being written and every file Kite did not write.

    !!! warning "Several flight databases, one recording folder"
        The clean-up only knows the flights of the database that is open. Recordings that belong to
        flights in another database count as unlinked and would be removed.
- **To another computer:** export the flights as `.kflight` and let Kite copy the recordings along.
  See [Logbook → Exporting](logbook.md#exporting).

#### Watching the recording with the replay

Open a flight that has a recording while no aircraft is connected: the video plays **in step with the
replay**. Play, pause, speed and the timeline move the picture along with the aircraft on the map.

A running live stream is stopped for this; start it again from the Video panel afterwards. For parts
of the flight without video, such as a dropout, the window says so.

!!! note "Helpers download themselves"
    Camera sources and RTSP with the Native RTSP client need nothing extra. **Native Capture** and
    RTSP with the client switched off use helper programs (ffmpeg, MediaMTX), which Kite downloads
    the first time they are needed.

## Where the video shows

The same feed can show in several places at once.

- **Video widget** — a widget in a dock like any other. The picture fills its tile; while video is
  off, the tile takes no space.
- **Floating window** — a frame over the map. Move it with the handle in its bottom-left corner,
  resize it with the grip at the top right. Dropped into the bottom-left corner of the screen, it
  docks beside the bottom widgets. The **camera button** hides the window and brings it back; the
  stream keeps running meanwhile. While a Video widget is active, **Start** leaves the window hidden.
- **Detached window** (desktop; Native RTSP client or Native Capture) — the floating window as a
  window of its own, for a second monitor. Hold the pointer over the floating window and click the
  **unplug button** at its top left. The detached window stays on top of other applications and has
  buttons for fullscreen and for the way back into Kite. Kite remembers where it stood. It cannot
  show the map, so the [swap](#map-video-swap) does not work there.
- **On a phone** — instead of the floating window, a **docked window** sits at the bottom right of
  the map. The marker in its corner switches between two sizes, the camera button hides it. While a
  dropped stream is being retried the button turns **amber**; tap it to open the Video panel.

On Android and on an iPhone an RTSP stream shows in one place at a time. On an Android tablet the
widget steps aside while the floating window is shown; on a phone the docked window and its button
are hidden while the Video widget is active.

![The floating video window and the video widget](../assets/guides/video/video_floating_widget.webp)
/// caption
The floating video window (over the map) and the dockable Video widget — both showing the same feed.
///

![The docked video window on a phone](../assets/guides/video/video_phone_docked.webp)
/// caption
On a phone: the docked video window at the bottom right, the camera button above the map buttons.
///

## Map ↔ video swap

**Double-click** (or double-tap) the Video widget or the floating window to **swap it with the map**:
the video becomes the full-screen background and the map moves into the small frame. Double-click
again to swap back.

- **In the floating window** the small map works like the big one: pan, zoom, tilt and rotate.
- **In the widget, and on a phone,** the small map only follows the aircraft. A tap switches between
  heading-up and north-up; the mouse wheel, a pinch or a finger slid up or down zooms.

Opening the mission editor brings the map back to full screen.

![The map swapped into the video — mini-map over a full-screen feed](../assets/guides/video/video_map_swap.webp)
/// caption
Swapped: the live video fills the background while the map rides in the smaller frame.
///

![The swap on a phone](../assets/guides/video/video_phone_swap.webp)
/// caption
The swap on a phone: the video fills the screen, the map moves into the widget column.
///

### Unobstructed fullscreen

By default the swapped-in video fills the whole area, and widgets, docks and the navigation rail lie
on top of it. With **Unobstructed fullscreen** (Video panel) the complete picture is shown in a box
that keeps clear of them, with a blurred map around it. Not available on a phone.

### Augmented HUD

With **Augmented HUD** (Video panel) the live video gets an overlay that is placed in the picture as the
camera sees it, in the widget, the floating window and the swapped-in full-screen video (not in the
detached window): the home point, the waypoints and legs of the loaded mission, and an FPV HUD with
horizon, heading, speed and altitude. Waypoints grow as you approach them and fade when they are close;
what lies behind a hill is hidden.

The overlay needs a GPS fix and is not shown while a recording is replayed. Hiding things behind terrain needs the
[Cesium Ion token](map-3d.md) of the 3D map; without it everything is drawn as if the land were flat.

**Lining it up with your camera.** The overlay only fits when Kite knows how the camera looks out of the
aircraft. Set this once per aircraft:

1. Switch on **Align mode**. Map imagery appears at the left and right edge of the picture, the middle
   stays clear.
2. Change **FOV (horizontal)** until the terrain at the edges is as wide as in the video.
3. Use **Pitch offset**, **Yaw offset** and **Roll offset** until the edges run into the video without a
   step. Positive values turn the camera up, to the right, and right side down.
4. Switch **Align mode** off.

The values are saved per flight controller and come back when that aircraft connects again.

**FPV HUD** and **Waypoints** switch the two parts of the overlay on and off.

A camera with strong lens distortion never fits over the whole picture; line it up for the middle.

## Platform notes: what to expect per operating system

Video depends on parts of the operating system that Kite does not ship, so it differs per platform.
With the **Native RTSP client** (the default) network video works the same way everywhere:

| Platform | RTSP | Good to know |
|---|---|---|
| **Windows** | Native RTSP client, hardware decoding | HEVC needs the "HEVC Video Extensions" from the Microsoft Store |
| **macOS** | Native RTSP client, hardware decoding | with the client off, the external engine plays HEVC too |
| **Linux** | Native RTSP client, hardware decoding on Intel / AMD graphics and the Raspberry Pi | needs the GStreamer plugins, see below |
| **Android** | Native RTSP client only, hardware decoding | no helper programs, no engine choice |
| **iPhone and iPad** | Native RTSP client only, hardware decoding | |

**Linux**

- **Keep the Native RTSP client on.** With it Linux plays network video as well as Windows and macOS.
  The client uses your distribution's GStreamer plugins: the `.deb` installs them, elsewhere install
  `gstreamer1.0-plugins-base`, `-good`, `-bad`, `gstreamer1.0-gtk3` and `gstreamer1.0-libav` or their
  equivalents. If one is missing, Kite names the element it could not find.
- **With the client off, video is provided as-is.** Playback then depends on the browser engine and
  the plugins of your distribution: on many systems, Raspberry Pi OS and Debian among them, expect
  clearly more latency and CPU load. See
  **[Video troubleshooting](../troubleshooting/video.md#linux-high-cpu-load-or-a-stuttering-picture)**.
- **Wayland:** the detached video window cannot stay on top of other applications there. Put it on a
  second monitor or beside Kite.
- **An MJPEG source** is the lightest choice on Linux either way.

**Raspberry Pi**

- **Pi 5: send HEVC, not H.264.** The Pi 5 decodes only HEVC in hardware; H.264 runs on the CPU. Set a
  short keyframe interval at the encoder (1 s), and keep the system updated: older kernels have a
  decoder fault, see
  **[Video troubleshooting](../troubleshooting/video.md#raspberry-pi-5-an-hevc-stream-freezes-and-stays-dead-until-a-reboot)**.
- **Pi 4: H.264 only,** and without a promise of a smooth picture. See
  **[Video troubleshooting](../troubleshooting/video.md#raspberry-pi-4-what-to-expect)**.
- **Both need at least 4 GB of RAM.**

**Android**

- **The GCS marker can freeze during a Wi-Fi stream.** Location updates make Android scan for Wi-Fi
  networks, which interrupts a stream on the same Wi-Fi every few seconds. Kite therefore pauses the
  *Continuous* location mode while an RTSP stream runs over Wi-Fi and resumes it when the stream
  stops. A manually placed marker and streams over mobile data are not affected.

## Where to go next

- Put the Video widget in a dock: **[Telemetry & display](telemetry-and-display.md)**.
- Trouble getting a stream? **[Video troubleshooting](../troubleshooting/video.md)**.
