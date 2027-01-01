<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset=".github/kitegc-banner-dark.png">
    <img alt="Kite Ground Control" src=".github/kitegc-banner-light.png" width="560">
  </picture>
</p>

<p align="center"><b>A modern, cross-platform ground control station for INAV, ArduPilot &amp; PX4 UAV systems.</b></p>

<p align="center">
  <a href="LICENSE"><img alt="License: GPL-3.0-or-later" src="https://img.shields.io/badge/License-GPLv3-blue.svg"></a>
  <a href="https://b14ckyy.github.io/Kite-GC/"><img alt="Documentation" src="https://img.shields.io/badge/docs-online-37a8db"></a>
  <img alt="Platform" src="https://img.shields.io/badge/platform-Windows%20%7C%20macOS%20%7C%20Linux%20%7C%20Android%20%7C%20iOS-555">
  <a href="https://github.com/b14ckyy/Kite-GC/releases/latest"><img alt="Stable release" src="https://img.shields.io/github/v/release/b14ckyy/Kite-GC?label=stable&color=59aa29"></a>
  <a href="https://github.com/b14ckyy/Kite-GC/releases"><img alt="Newest pre-release" src="https://img.shields.io/github/v/release/b14ckyy/Kite-GC?include_prereleases&label=pre-release&color=e8a33d"></a>
  <a href="https://discord.gg/3FM7EWhkg9"><img alt="Discord" src="https://img.shields.io/badge/Discord-join-5865F2?logo=discord&logoColor=white"></a>
  <a href="https://paypal.me/b14ckyy"><img alt="Donate via PayPal" src="https://img.shields.io/badge/Donate-PayPal-00457C?logo=paypal&logoColor=white"></a>
</p>

---
## Development state

**Kite 2.0 is feature-complete and in its pre-release phase.** Beta 2 was the feature freeze: from
there the 2.0 line only takes fixes, through the release candidates to the final. **Kite 1.0 stays the
stable version** until then.

**This page describes Kite 2.0.** What is new against 1.0 is in the [changelog](https://b14ckyy.github.io/Kite-GC/2.0/changelog/),
and the [2.0 documentation](https://b14ckyy.github.io/Kite-GC/2.0/) is online next to the one for 1.0.

| Version | Branch | Status | What goes there |
| --- | --- | --- | --- |
| **1.0** | `release/1.0.x` | Stable, maintained until 2.1.0 ships | Fixes for the released 1.0 |
| **2.0** | `release/2.0.x` | Pre-release, features complete | Fixes for 2.0 |
| **2.1** | `development` | In development | New features |

- **A fix** is a pull request against the **oldest release line it affects** and is merged forward
  through the newer ones, so it is made once.
- **A new feature** is a pull request against **`development`**.
- **`master`** is a tested snapshot of `development`: release lines are cut from it, nothing is released
  from it.

Nobody commits to any of these branches directly — see
**[Contributing](https://b14ckyy.github.io/Kite-GC/dev/for-developers/contributing/)** for the full branching model and
**[Release support](https://b14ckyy.github.io/Kite-GC/latest/release-support/)** for how long a version receives fixes.

--- 
**Kite Ground Control (Kite GC)** is a modern, cross-platform ground control station for **INAV**,
**ArduPilot** and **PX4** aircraft — planes, multirotors, VTOL, helicopters, rovers and boats. It
combines everything you expect from a GCS with a fast, intuitive interface and a few things you won't
find anywhere else — like a full 3D flight view, a fleet & battery manager, and live video right next
to the map.

Built with [Tauri 2.0](https://tauri.app/) (Rust backend) and [Svelte 5](https://svelte.dev/)
(TypeScript frontend).

<p align="center">
  <img alt="Kite Ground Control in 3D mode" src="docs/user/assets/main_interface_3d.webp" width="820">
</p>

<p align="center">
  <b><a href="https://b14ckyy.github.io/Kite-GC/">📖 Documentation</a></b>
  &nbsp;·&nbsp;
  <b><a href="https://github.com/b14ckyy/Kite-GC/releases">⬇️ Download</a></b>
  &nbsp;·&nbsp;
  <b><a href="https://discord.gg/3FM7EWhkg9">💬 Discord</a></b>
</p>

## Highlights

- **🧊 Immersive 3D flight view** — a full 3D globe with real terrain, your aircraft and track in 3D, a
  3D mission overlay, an FPV cockpit camera and real-time day/night lighting; switch 2D ⇄ 3D seamlessly.
- **🚁 One GCS for INAV, ArduPilot & PX4** — plan, fly and log across all three autopilots with a
  consistent interface, including passive (listen-only) and relay link modes.
- **📱 Desktop, tablet and phone** — native on Windows, macOS, Linux, Android and iPhone / iPad, with an
  interface of its own for phones.
- **🎥 Live video with recording** — a low-latency RTSP stream on the system's hardware decoder,
  recorded per flight and played back in step with the replay.
- **🏭 Fleet, Battery & Mission managers** — keep a library of your aircraft and batteries with full
  build sheets and lifetime stats, plus a reusable mission library — all linked to your flight log.
- **⚡ Fast & intuitive** — a performance-oriented interface with dockable widgets and panels that
  remembers your layout, so the focus stays on flying.

## The essentials

Everything you'd expect from a ground station:

- **Live telemetry & HUD** — attitude, altitude, speed (incl. airspeed), a compass with wind and
  ground-track indicators, GPS/sensor health, link quality and flight-mode display.
- **Customisable widget dashboard** — drag-and-drop flight widgets in two or three sizes, docked to the
  side and bottom, a weather widget with the forecast wind at flight height, and one view with every
  raw telemetry value.
- **2D moving map** — aircraft, track, home and mission, with heading-up mode and day/night shading.
- **Mission planning** — create, upload, download and edit missions; undo/redo; a survey-pattern
  generator; terrain-following / AGL waypoints.
- **Vehicle control** — arm/disarm, flight-mode changes, takeoff/RTL/loiter and more (ArduPilot/PX4).
- **Comfort** — a multi-language interface (English, German, French, Bulgarian, Chinese, Slovak and Spanish) with persistent
  window, layout and settings between sessions, and updates that install themselves on the desktop.

<p align="center">
  <img alt="Mission editing on the 2D map" src="docs/user/assets/guides/missions/editing.webp" width="820">
</p>

## What makes Kite special

- **Full 3D mode** — Cesium 3D globe with real terrain, a unified 3D mission overlay, an FPV cockpit
  camera with a conformal HUD, and live day/night lighting.
- **Terrain awareness** — AGL (above-ground) waypoints, a terrain-profile analysis for your mission,
  and live *terrain radar* / AGL widgets in flight.
- **Flight Logbook** — automatic recording with replay, plus import of INAV Blackbox, **ArduPilot
  DataFlash**, **PX4 ULog**, MAVLink `.tlog` and **MWPTools-compatible raw-MSP** logs — unified into one
  searchable flight history. Onboard logs replay at their full rate with slow motion, and the whole
  logbook travels as one file.
- **Fleet (Vehicle) Manager** — a build sheet per aircraft (airframe, propulsion, FC, sensors, photo)
  with lifetime statistics, auto-linked to your flights; export/import as `.kvehicle`.
- **Battery Manager** — track each pack by serial: cycles, lifetime usage and health, with `.kbatt`
  export/import.
- **Safety suite** — geofences (ArduPilot/PX4), geozones (INAV), safe-home & fixed-wing autoland,
  airspace overlays (airports, controlled airspace, obstacles) and **foreign-vehicle radar** with
  ADS-B proximity & conflict alerts.
- **Live video** — a local capture device (webcam / USB capture card) or a low-latency RTSP stream
  decoded by the system's hardware decoder, shown alongside (or behind) the map or in a window of its
  own on a second monitor, with one-click map ⇄ video swapping. The RTSP stream is recorded per flight
  and plays back in sync with the replay.
- **INAV on MAVLink-only links** — with INAV 10.0, missions, safe homes and geozones also work over
  ELRS and mLRS in MAVLink mode, SiK radios and Wi-Fi bridges: MSP travels inside the MAVLink stream.
- **Your own maps** — any online tile service with your own key, and offline tiles from a folder on
  the desktop.
- **Telemetry relay** — re-encode and forward live telemetry to other ground stations, handsets or an
  antenna tracker.
- **Telemetry API** — live telemetry as JSON for your own programs and scripts, read-only, over TCP,
  HTTP and UDP.
- **RC control** — fly from the GCS with a gamepad / joystick (HID) or with a radio in Bluetooth
  trainer mode, without a cable (desktop).
- **RF link analysis** — visualise signal quality to find the best antenna setup.

<p align="center">
  <img alt="FPV view in 3D with airspaces" src="docs/user/assets/guides/airspace/airspace_3d.webp" width="405">
  <img alt="Replay of a flight with its recorded video" src="docs/user/assets/guides/logbook/logbook_replay_video.webp" width="405">
</p>

## Supported setups

- **Autopilots:** INAV (7.0+), ArduPilot, PX4.
- **Aircraft:** fixed-wing, flying-wing, VTOL, multirotor, helicopter, rover, boat.
- **Connections:** USB / serial, Bluetooth (SPP & BLE), TCP, UDP.
- **Link modes:** live control link, **passive** listen-only telemetry, or a **relay** that
  re-broadcasts to other ground stations.
- **Platforms:** Windows, macOS (universal, signed and notarized), Linux (x86-64 / ARM64), **Android**
  (tablets and phones; an APK download during the pre-releases, Google Play follows) and
  **iPhone / iPad** (public beta on [TestFlight](https://testflight.apple.com/join/nHHaavXa); the App
  Store version follows later).

<p align="center">
  <img alt="The phone interface" src="docs/user/assets/getting-started/phone_layout.webp" width="640">
</p>

## Download

All packages are on the [**Releases**](https://github.com/b14ckyy/Kite-GC/releases) page:

- **Kite 1.0, stable** — the [latest release](https://github.com/b14ckyy/Kite-GC/releases/latest); see
  [Installation](https://b14ckyy.github.io/Kite-GC/latest/getting-started/installation/) for your platform.
- **Kite 2.0, pre-release** — the newest entry marked *Pre-release*, with the Android `.apk`; iPhone and
  iPad through [TestFlight](https://testflight.apple.com/join/nHHaavXa). See
  [Installation](https://b14ckyy.github.io/Kite-GC/2.0/getting-started/installation/) in the 2.0 documentation.
- **Test builds** — automatic portable builds for Windows and Linux in
  [Kite-GC-nightly](https://github.com/b14ckyy/Kite-GC-nightly/releases): the *pre-release build* is the
  2.0 line with every fix merged since the last release candidate, the *nightly* is the development
  branch with what comes after 2.0. Not smoke-tested: for trying a fix, not for flying.

> **Before you try 2.0:** it upgrades the flight database to a new schema. Kite writes a backup next to
> it first (`flights.pre-migration-backup.db`), but Kite 1.0 cannot open the upgraded database any more.

Or [build from source](#building-from-source).

## Documentation

Full documentation is online at **[b14ckyy.github.io/Kite-GC](https://b14ckyy.github.io/Kite-GC/)**. The site is versioned: it opens
with the stable release, and the version menu in its header switches to 2.0 or to Dev (the state of
`development`). The links below lead to the 2.0 documentation.

- **Getting started:** [Installation](https://b14ckyy.github.io/Kite-GC/2.0/getting-started/installation/) ·
  [First connection](https://b14ckyy.github.io/Kite-GC/2.0/getting-started/first-connection/) ·
  [Quick tour](https://b14ckyy.github.io/Kite-GC/2.0/getting-started/quick-tour/) ·
  [Phones and tablets](https://b14ckyy.github.io/Kite-GC/2.0/getting-started/mobile/)
- **Guides:** [Missions](https://b14ckyy.github.io/Kite-GC/2.0/guides/missions/) ·
  [Telemetry & display](https://b14ckyy.github.io/Kite-GC/2.0/guides/telemetry-and-display/) ·
  [Logbook](https://b14ckyy.github.io/Kite-GC/2.0/guides/logbook/) · [Safety](https://b14ckyy.github.io/Kite-GC/2.0/guides/safety/) ·
  [3D map](https://b14ckyy.github.io/Kite-GC/2.0/guides/map-3d/) · [Video](https://b14ckyy.github.io/Kite-GC/2.0/guides/video/) ·
  [Your own maps](https://b14ckyy.github.io/Kite-GC/2.0/guides/custom-maps/) · [Telemetry API](https://b14ckyy.github.io/Kite-GC/2.0/reference/telemetry-api/)
- **Trouble connecting?** [Troubleshooting → Connection](https://b14ckyy.github.io/Kite-GC/2.0/troubleshooting/connection/)
- **For developers:** [Overview](https://b14ckyy.github.io/Kite-GC/dev/for-developers/) ·
  [Architecture](https://b14ckyy.github.io/Kite-GC/dev/for-developers/architecture/) ·
  [Building from source](https://b14ckyy.github.io/Kite-GC/dev/for-developers/building/) ·
  [Contributing](https://b14ckyy.github.io/Kite-GC/dev/for-developers/contributing/)

## Community

Questions, setups, flight videos, or just want to talk ground stations? The Kite community meets on
Discord (English):

<p align="center">
  <a href="https://discord.gg/3FM7EWhkg9"><img alt="Join the Kite Discord" src="https://img.shields.io/badge/Discord-join%20the%20Kite%20server-5865F2?logo=discord&logoColor=white&style=for-the-badge"></a>
</p>

Ask in `#help` when something does not work — a confirmed bug then becomes a
[GitHub issue](https://github.com/b14ckyy/Kite-GC/issues) (see
[Reporting a problem](https://b14ckyy.github.io/Kite-GC/2.0/troubleshooting/reporting-issues/) for what to include).

## Support development

Kite GC is free, open-source software built in my spare time. If it's useful to you and you'd like to
support its development, a donation is hugely appreciated — thank you! 💛

<p align="center">
  <a href="https://paypal.me/b14ckyy"><img alt="Donate via PayPal" src="https://img.shields.io/badge/Donate%20via-PayPal-00457C?logo=paypal&logoColor=white&style=for-the-badge"></a>
</p>

## Building from source

### Prerequisites
- [Node.js](https://nodejs.org/) LTS (v20 or v24)
- [Rust](https://rustup.rs/) (via rustup)
- [just](https://github.com/casey/just) — the primary task runner
- Platform toolchain & system dependencies — see the [Build Guide](https://b14ckyy.github.io/Kite-GC/dev/for-developers/building/)

### Develop
```bash
npm install      # one-time
just dev         # start with hot reload  (alt: npm run tauri dev)
```

### Build
```bash
just build           # current platform   (alt: npm run tauri build)
just build-windows   # Windows release
just build-macos     # macOS release (on macOS)
just build-linux     # Linux release (on Linux)
```

> **Tip:** install `just` for the best developer experience (see the `justfile` in the project root).
> More detail — setup, troubleshooting and CI — is in the
> [Building from source](https://b14ckyy.github.io/Kite-GC/dev/for-developers/building/) guide, and the
> [Architecture overview](https://b14ckyy.github.io/Kite-GC/dev/for-developers/architecture/) explains how Kite fits together.

## Contributing

Issues and pull requests are welcome — see
**[Contributing](https://b14ckyy.github.io/Kite-GC/dev/for-developers/contributing/)** for the branching
model and coding conventions. CI runs `svelte-check`, `cargo check`, clippy and the Rust tests on
Windows, macOS and Linux for every pull request. Recommended IDE:
[VS Code](https://code.visualstudio.com/) with the
[Svelte](https://marketplace.visualstudio.com/items?itemName=svelte.svelte-vscode),
[Tauri](https://marketplace.visualstudio.com/items?itemName=tauri-apps.tauri-vscode) and
[rust-analyzer](https://marketplace.visualstudio.com/items?itemName=rust-lang.rust-analyzer) extensions.
Contributors meet in `#development` on the [Discord](https://discord.gg/3FM7EWhkg9).

## License

[GPL-3.0-or-later](LICENSE) — Copyright © 2026 Marc Hoffmann ([b14ckyy](https://github.com/b14ckyy)).
