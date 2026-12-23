# Kite on Android, iPhone and iPad

Kite runs on Android phones and tablets, on iPhone and on iPad. It is the same app as on the desktop,
but a phone or tablet cannot do everything a PC can — it cannot run helper programs, has no window
manager, and on iOS has no serial ports. Kite hides what a device cannot provide instead of offering
something that would not work. This page collects those differences in one place; each section links to
the full guide.

## Getting the app

| | Android | iPhone / iPad |
|---|---|---|
| **Download** | From [Google Play](https://play.google.com/store/apps/details?id=com.kitegc.app), or an `.apk` from the Releases page, installed by hand (sideload) | Public beta on [TestFlight](https://testflight.apple.com/join/nHHaavXa); the App Store version follows later |
| **Needs** | Android 7.0 or newer | iOS / iPadOS 16 or newer |
| **Details** | [Installation → Android](installation.md#android) | [Installation → iPhone and iPad](installation.md#iphone-and-ipad) |

## Layout: phone or tablet

- **Phones** (Android phones and iPhone) get their own **landscape** layout: a full-screen map, the
  connection pop-out behind the 🔗 button, a widget column with two pages on the right edge, three
  widget slots along the bottom edge. See **[Quick tour → Kite on a phone](quick-tour.md#kite-on-a-phone)**.
- **Tablets** (iPad and Android tablets) use the **desktop layout** — top bar, docks, navigation rail —
  without window controls.
- On both, the frosted-glass blur of the widgets, buttons and chips over the map is always off (only
  the panels keep it), and **High-Resolution 3D** starts switched off. See
  **[Power Saving](../reference/settings.md#display)** and
  **[High-Resolution 3D](../reference/settings.md#3d-view)** in the Settings reference.
- **Android:** Kite runs full screen in landscape, phones and tablets alike, and turns with the device
  between the two landscape sides. The system bars are hidden; swipe in from the edge to bring them
  back for a moment. Kite's text ignores the system font size: use **UI Scale** in
  [Settings → Interface → UI](../reference/settings.md#ui) instead. The back gesture or button closes
  Kite only when pressed twice within two seconds (*Press back again to close Kite*), so a stray swipe
  while panning the map does not end the link.

## Connecting

| | Android | iPhone / iPad |
|---|---|---|
| **Serial (USB)** | Yes, over an OTG adapter; Android asks per device whether Kite may use it | No serial transport |
| **BLE** | Yes (the first scan asks for the *Nearby devices* permission) | Yes |
| **TCP / UDP (Wi-Fi)** | Yes | Yes (the first network connection asks for *Local Network* access) |

A fresh install starts on **MAVLink** over **UDP** port `14550`, the usual Wi-Fi telemetry setup. Kite
remembers your last connection from then on, as on the desktop. Details:
**[Connecting](../guides/connecting.md)**.

**Android: the link keeps running in the background.** While connected, a notification shows the
aircraft, battery, flight mode and distance to home, and telemetry, recording and the track continue
while Kite is minimised. See the Android note in **[Connecting](../guides/connecting.md)**.

### The screen while you fly

The screen stays on **while the aircraft is armed**. Connected but disarmed, the normal screen timeout
of the device applies, and Kite does not switch a screen back on that has already gone dark: wake the
device before take-off.

- **For the whole connection** the screen stays on during a continuous raw recording
  (**Continuous Raw Logging** in [Settings → Data → Flight Logbook](../reference/settings.md#flight-logbook))
  and with a telemetry feed that does not report whether the aircraft is armed.
- **Whenever Kite is open**, connected or not, with **Stay awake without connection** in
  [Settings → Interface → UI](../reference/settings.md#ui).

While Kite holds the screen it stays at its normal brightness — the system offers an app no "dim, but
stay on".

## Logbook and logs

- **Import** takes the same formats as on the desktop — **`.kflight`**, **`.tlog`**, **`.rawmsp`** and
  the onboard logs (INAV Blackbox, ArduPilot Dataflash, PX4 ULog) — picked in the system's file picker.
  The picker shows every file; Kite checks the name after the pick and lists a file it cannot import.
- **No original log files.** The mobile database does not keep them, so **HI-RES** replay, the
  original-log export and the **Open** button (replay without importing) are desktop features. The
  exception is a database imported from a desktop install with **Import database**: it arrives
  complete, original log files included. **Original log files** in
  [Settings → Data → Flight Logbook](../reference/settings.md#flight-logbook) then shows their size,
  and **Remove** deletes them to free the space — the flights, their tracks and telemetry stay.
- **The flight database** lives in the app's private storage and goes away with the app when you
  uninstall it. **Export database** in
  [Settings → Data → Flight Logbook](../reference/settings.md#flight-logbook) saves it as one file before that, and
  **Import database** brings it back; **Export all flights** writes every flight into one `.kflight`
  for a desktop install. See
  [Logbook](../guides/logbook.md#exporting-and-importing-the-whole-database).
- **Android:** **Raw Log Folder** in
  [Settings → Data → Flight Logbook](../reference/settings.md#flight-logbook) can name a folder of
  your own (an SD card, for example). Raw logs are then moved there when the vehicle disconnects, and
  stay when the app is uninstalled.

See **[Flight logbook](../guides/logbook.md)**.

## Video

| | Android | iPad | iPhone |
|---|---|---|---|
| **Video** | Yes | Yes | **No video** — the Video panel says so |
| **RTSP** | Kite's own RTSP client: H.264 / HEVC in hardware, MJPEG directly; no helper programs | Kite's own RTSP client: H.264 / HEVC in hardware (VideoToolbox) | — |
| **Sources in the Video panel** | *Camera (device)* and *RTSP* — *Native Capture* needs ffmpeg and is desktop-only | as Android | — |

**On an Android phone** the video sits in a **docked window** at the bottom right of the map instead
of the floating window; tablets get the floating window.

- Once a source runs (Video panel → **Start**), a **camera button** appears above the map buttons. It
  slides the docked window in, and out again behind the widget column; the stream keeps running, so
  the picture is back at once.
- The marker in the window's top-left corner switches between a normal and a compact size.
- **Double-tap** the window to swap video and map: the video fills the map area and the small window
  holds a plain 2D follow map (see [Map ↔ video swap](../guides/video.md#map-video-swap)). The camera
  button then becomes a **map button** that hides and shows the small map; double-tap the full-screen
  video to bring the map back.
- The **Video widget** works as on the desktop; while it is active, the docked window and its button
  stay hidden.

Also on Android: with hardware decoding the picture cannot be mirrored, and while an RTSP stream runs
over Wi-Fi, continuous GCS location updates pause.

See **[Video](../guides/video.md)**, especially its platform notes.

## Not available on mobile

- **The detached video window** and the **Native Capture** video source.
- **RC control** as a whole — no RC tool and no switch for it in Settings on a phone or tablet. The
  [RC control](../guides/rc-control.md) set-up with a gamepad, joystick or transmitter is a desktop
  feature.
- On a **phone** also: the **≡ Raw** telemetry popup and the stick overlay beside the replay player.

## Updates and diagnostics

- **Updates:** Android tells you about a new version at start-up like the desktop, but has no in-app
  install. Installed from Google Play, the notice offers the Play Store and the setting is an on/off
  switch; installed from the `.apk`, the notice offers the release page. On iPhone and iPad the
  update check is switched off. See **[Settings → Updates](../reference/settings.md#updates)**.
- **Exports on Android** (flights, tracks, missions, vehicles, batteries) open the system **share sheet**
  instead of a save dialog — an export on a mobile device is mostly a hand-over to another device or
  person. From Android 14 the sheet has a **Save to device** action; on older versions share to a file
  manager app to keep the file locally. iPhone and iPad still use the save dialog.
- **Diagnostic log:** the log folder is app-private, so **Share log file** in
  [Settings → Data → Diagnostics](../reference/settings.md#diagnostics) replaces *Open Folder* — pick the day
  and hand it to mail or a messenger. See
  **[Reporting a problem](../troubleshooting/reporting-issues.md)**.
