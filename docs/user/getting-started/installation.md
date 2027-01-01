# Installation

Kite Ground Control is a small, self-contained app (a few tens of MB — it uses your system's web view
rather than bundling a whole browser). Pick your platform, install it, and you're ready to connect.

## Downloads

<!-- kite:downloads -->

Release files are named `KiteGC_<OS>_<arch>_<version>_<type>`, where the type is one of:

- `installer`
- `portable`: Windows and Linux, see [Installed vs portable mode](#installed-vs-portable-mode)
- `standalone`: the macOS `.app`, zipped — it runs without an install

The macOS `..._update.tar.gz` belongs to the in-app updater
([Settings → Updates](../reference/settings.md#updates)); you don't need to download it.

## Platform notes

### Windows

Run the installer — it installs for you or for all users — or unzip the portable ZIP anywhere.

### Linux

```bash
# Debian / Ubuntu
sudo dpkg -i KiteGC_Linux_*_installer.deb

# Fedora / openSUSE
sudo rpm -i KiteGC_Linux_*_installer.rpm

# Portable — no install needed
unzip KiteGC_Linux_*_portable.zip -d kite-gc
./kite-gc/kite-gc
```

The portable ZIP uses your system's WebKitGTK 4.1 and GStreamer, which the `.deb` and `.rpm` ask your
package manager for. There is no AppImage from Kite 2.0 on.

!!! warning "Linux: needs a current distribution (glibc 2.39 or newer)"
    Every Linux download, the portable ZIP included, is compiled on Ubuntu 24.04. They run on Ubuntu
    24.04+, Debian 13 (Trixie), Raspberry Pi OS Trixie, Fedora 40+ or a current rolling release. On
    **Debian 12, Raspberry Pi OS Bookworm and Ubuntu 22.04** they refuse to start with a message like
    `version 'GLIBC_2.39' not found`.

    You can **[build Kite yourself](../for-developers/building.md)** on such a system, but video
    misbehaves there however you installed it: those systems ship WebKitGTK 2.50, in which a stopped
    video stream can leave a CPU core permanently busy until Kite is closed. WebKitGTK 2.52 (Debian 13,
    Ubuntu 24.04) does not do this. The only real fix is a newer distribution.

    **Deepin 25** falls just short as well (glibc 2.38) and stays there. It ships WebKitGTK 2.52, so a
    Kite you build yourself runs there without the video problem.

### macOS

One **universal** build for Apple Silicon and Intel, **signed and notarized**: it opens like any other
app, without a Gatekeeper warning. If you are still running a beta or release candidate, replace it
with the release build.

It needs **macOS 13 (Ventura) or newer** — on macOS 11 or 12 the app installs but does not start.

### Android

Kite needs **Android 7.0 or newer**.

To install an `.apk` by hand, download it on the device and open it; Android asks once to allow
installs from that browser or file manager. Kite keeps its data in the app's private storage, so
uninstalling the app deletes your flights: export them first, see
[Logbook and logs](mobile.md#logbook-and-logs), which also covers moving the raw logs to a folder of
your own.

Layouts, connections and what differs from the desktop:
[Kite on Android, iPhone and iPad](mobile.md).

### iPhone and iPad

The app is a public beta on **TestFlight**: install Apple's TestFlight app, then open the
[invitation link](https://testflight.apple.com/join/nHHaavXa) on the device. The App Store version
follows later. It needs **iOS / iPadOS 16 or newer**. See [Kite on Android, iPhone and iPad](mobile.md).

## Installed vs portable mode

- **Installed** (`.exe` / `.deb` / `.rpm` / `.dmg`) — integrates with your system (Start menu / app
  launcher / Applications, uninstaller) and keeps its data in your user profile.
- **Portable** (Windows and Linux) — the ZIP holds the executable **and** an empty file named
  **`.portable`**. With that file next to the executable Kite keeps **everything** — flight database,
  raw logs, video recordings, RC control profiles, downloaded helper tools — in a `data/` folder
  beside it and writes nothing to your user profile. Good for a USB stick or a folder you move between PCs.

Delete the `.portable` file to turn a portable copy into a normal install (your data stays in
`data/`); add one next to the executable to do the opposite. On macOS the app always runs as a normal
install.

## Test builds

Between releases, automatic builds are published in a repository of their own:
[Kite-GC-nightly](https://github.com/b14ckyy/Kite-GC-nightly/releases). They are for trying a fix or
a new feature early, not for flying: nobody has tested them before they appear.

- **Pre-release build** (marked *Latest*): while a version is in its release-candidate phase, the
  release candidate plus every fix merged since. Take this one to check a fix you reported.
- **Nightly** (marked *Pre-release*): the development branch with the features of the version after
  that. Features can be unfinished or broken.

Both exist only as [portable](#installed-vs-portable-mode) ZIPs for Windows (x64) and Linux (x64,
arm64), built in the night after a change. Unpacked into a folder of its own, a test build leaves an
installed Kite and its data alone.

- **Do not copy a flight database from a test build back into a released version.** A newer build can
  change the database so that the release no longer opens it.
- **When you report a bug, name the build**: the date and the commit from its title. A pre-release
  build shows the same version number in the program as the release candidate before it.

## Where your data is stored

In a normal install Kite follows each OS's conventions; in portable mode everything lives under
`data/` next to the executable.

| Data | Windows (installed) | Linux (installed) | macOS (installed) | Portable |
|---|---|---|---|---|
| Flight database (`flights.db`) | `%APPDATA%\kite-gc\` | `~/.local/share/kite-gc/` | `~/Library/Application Support/kite-gc/` | `<app>/data/` |
| Raw logs (`.tlog`, raw-MSP) | `Documents\KiteGC\` | `~/Documents/KiteGC/` (XDG) | `~/Documents/KiteGC/` | `<app>/data/` |
| Video recordings (default location) | `Videos\KiteGC\` | `~/Videos/KiteGC/` (XDG) | `~/Movies/KiteGC/` | `<app>/data/Videos/` |
| [RC control profiles](../guides/rc-control.md) | `Documents\KiteGC\HID-Profiles\` | `~/Documents/KiteGC/HID-Profiles/` (XDG) | `~/Documents/KiteGC/HID-Profiles/` | `<app>/data/HID-Profiles/` |
| Airspace data, [custom map layers](../guides/airspace.md#custom-map-layers), terrain cache, replay work files (`aero-cache`, `layers`, `terrain`, `sessions`, `hires-cache`, `scratch`) | `%APPDATA%\kite-gc\` | `~/.local/share/kite-gc/` | `~/Library/Application Support/kite-gc/` | `<app>/data/` |
| Downloaded helper tools | `%APPDATA%\kite-gc\bin\` | `~/.local/share/kite-gc/bin/` | `~/Library/Application Support/kite-gc/bin/` | `<app>/data/bin/` |
| [Custom maps](../guides/custom-maps.md#the-map-folder) (default location) | `%APPDATA%\kite-gc\custom_maps\` | `~/.local/share/kite-gc/custom_maps/` | `~/Library/Application Support/kite-gc/custom_maps/` | `<app>/data/custom_maps/` |
| Preferences & layout (settings, widget/panel layout) | web-view storage in your user profile | web-view storage in your user profile | web-view storage in your user profile | `<app>/data/` |
| Window size & position | `%APPDATA%\com.kitegc.app\` | `~/.config/com.kitegc.app/` | `~/Library/Application Support/com.kitegc.app/` | not saved in portable mode |

**Preferences and layout** live in the web view's local storage (WebView2 on Windows, WebKitGTK on
Linux, WKWebView on macOS). Portable mode redirects that storage into `data/`, so a portable copy
carries its settings with it. One exception: a portable copy does not restore the window size and
position, because that path cannot be redirected.

!!! note "Custom locations"
    The **database folder** and the **raw-log folder** are independent and can each be pointed
    anywhere in **[Settings → Data → Flight Logbook](../reference/settings.md#flight-logbook)** —
    handy for putting the database on a larger or faster drive. On Windows the Documents path follows
    a OneDrive relocation automatically.

## Memory requirements

Kite's memory use is almost entirely the map: tiles are held as textures by the web view, so it grows
with the size of the window in pixels. The 3D view and a larger screen need more, video adds very little.

| | Minimum free RAM | Recommended free RAM |
|---|---|---|
| **Android** | 1 GB | 2 GB |
| **Desktop** (Windows, Linux, macOS) | 2 GB | 4 GB |
| **Raspberry Pi 4 / 5** | a model with 4 GB | a model with 8 GB |

"Free" means available to Kite while it runs, on top of the system and your other apps. The recommended
values also cover 4K and ultrawide screens with headroom.

## Storage requirements

The app itself is small. What grows over time is your flight data:

- **Flight database** — a time series per flight. A large library built over many flights can reach
  tens to a few hundred MB.
- **Imported onboard logs** (INAV Blackbox, ArduPilot Dataflash, PX4 ULog) keep the **original log
  file inside the database** and are the biggest single contributor. You can delete the stored
  original of a flight from its logbook entry and keep the decoded data.
- **Raw logs** (`.tlog` / raw-MSP) are written separately under `Documents/KiteGC`, independent of the
  database.

To get space back:

- **Deleting flights** shrinks the database over time.
- **Compact Database** (desktop) in
  [Settings → Data → Flight Logbook](../reference/settings.md#flight-logbook) rebuilds the whole file
  at once. Kite is blocked while it runs (minutes on a slow drive), so do it between flights.
- **Database Folder** (desktop) in the same place moves the database to another drive.

## External dependencies & automatic downloads

Kite needs **nothing extra to connect and fly**. A few **optional** features rely on a small helper
program, which Kite offers to **download automatically the first time you use that feature**:

| Helper | Used for | How it's provided |
|---|---|---|
| `ffmpeg` | **Video** (native capture + fallback decoding for some RTSP sources on the classic path) | auto-download on **Windows & Linux**; **bundled inside the app on macOS** |
| `mediamtx` | **Video** (the classic RTSP → low-latency engine, used with the *Native RTSP client* switched off) | auto-download on **Windows, Linux & macOS** |

RTSP through Kite's own **Native RTSP client** needs neither helper — Android, iPhone and iPad always use it,
the desktop by default unless it is switched off in the Video panel (see **[Video](../guides/video.md)**).

- Downloaded helpers are stored in Kite's tools folder (`…\kite-gc\bin`, or `data\bin` in portable
  mode) — they don't touch your system.
  Linux auto-downloads cover the common 64-bit CPUs (Intel/AMD `x86_64` and ARM `aarch64`).
- Kite finds a helper if it's **on your `PATH`**, **next to the app**, or in that tools folder. Where a
  helper isn't provided automatically — on an unsupported CPU like 32-bit/armv7 — install it yourself
  (e.g. `brew install ffmpeg` on macOS, or your package manager / a manual download) and put it on
  your `PATH` or next to the app; Kite will pick it up.
- These downloads need **internet access**. The **map** also needs it: both **2D map tiles** and
  **3D terrain** are streamed on demand and cached after first view — Kite has no offline map download.
  On the desktop, map tiles you already have can be shown from a folder as a
  [custom map](../guides/custom-maps.md#custom-maps-from-a-folder). Connecting to your aircraft, live telemetry, and logging all
  work fully offline.

## First run

Launch Kite, and head to **[your first connection](first-connection.md)**. New to the interface?
The **[quick tour](quick-tour.md)** points out where everything is.
