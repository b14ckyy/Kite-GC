# Privacy policy

*Effective: 2026-12-21 (Kite 1.0.0 and later) · Applies to Kite Ground Control on Windows, macOS, Linux,
Android and iOS. Not every feature named here exists on every platform or version; where a feature is
absent, the connection it would make is absent too.*

Kite Ground Control ("Kite") is a ground-control station for RC aircraft and drones. It is free and
open-source software (GPL-3.0-or-later) and is built to work in the field without depending on us.
This page states what data the app handles, what stays on your device, and which outside services the
app contacts while you use it.

The short version:

- **We collect nothing — as of today.** Kite has no user account, no analytics, no crash reporting, no
  advertising and no server of ours that the app reports to. We do not see who uses Kite or how. Should a
  future version ever add anything of that kind, it will be **opt-in**, off by default, and announced in
  the release notes and on this page before it ships.
- **Your data stays on your device.** Settings, flight logs, missions, vehicle and battery records are
  stored locally and leave the device only when you export or share them.
- **Some features talk to third-party services directly from your device** (map tiles, terrain,
  weather, ADS-B traffic, airspace data, the update check, the provider list). Those services see the technical details of
  such requests. The list below says exactly which ones and when.

## Who provides Kite

Kite is free software published under the GNU General Public License v3 or later by

**Marc Hoffmann** · [b14ckyy@outlook.com](mailto:b14ckyy@outlook.com)

The complete source code is public in the project's [GitHub repository](https://github.com/b14ckyy/Kite-GC),
so every statement on this page can be checked against the code. As the licence states, the software is
provided **as is, without warranty of any kind** and without any obligation on the authors; this page
describes what the app does, it does not create liability beyond the licence terms. Questions about this
policy go to the address above.

## What Kite stores on your device

Everything Kite keeps is a local file on the device you run it on. Nothing is synchronised to a cloud
service by the app.

| Data | What it contains | Where |
| --- | --- | --- |
| **Settings** | Units, layout, connection settings, map providers, API keys you entered (Cesium ion, OpenAIP, maps of the online provider catalog, and any key inside the URL of a custom online provider), interface options | App data folder of the OS |
| **Provider list** | The last downloaded copy of the online provider catalog (`provider-catalog-v1.json`): map and ADS-B services, nothing about you | App data folder of the OS |
| **Flight log database** | Telemetry recorded during flights: GPS track, altitude, speed, battery, flight modes, events; take-off place name and weather; your vehicle and battery records; the flight controller's hardware ID where the firmware reports one | App data folder of the OS |
| **Database backup** | A full copy of the flight log database (`flights.pre-migration-backup.db`), written automatically before an update upgrades the database format. Only the latest is kept; Settings → Data → *Database backup* deletes it | Next to the flight log database |
| **Replay caches** | Temporary decodes of a stored onboard log for **HI-RES** replay (`hires-cache/`), and logs opened for replay without importing them (`scratch/`). Removed when you close the flight or the opened logs, and at the next app start | App data folder of the OS |
| **Missions, geozones, safe homes** | Waypoints and areas you plan, with coordinates | Files you save |
| **Terrain cache** | Elevation tiles for areas you planned or flew in, kept so terrain features work offline | App data folder of the OS |
| **Airspace data** | The OpenAIP airspaces, obstacles, airports and RC fields of the countries around you, as downloaded (`aero-cache/`). Downloaded again after 7 days; Settings → Map → Cache → *Airspace Data* → *Clear* deletes it | App data folder of the OS |
| **Custom map layers** | Copies of the KML / KMZ files you added in the Airspace Manager, with your switches (`layers/`). *Delete* in the Airspace Manager removes a copy; a temporarily opened file is never stored | App data folder of the OS |
| **Last known position** | A coarse (city-level) position, used to time the automatic night mode on the next start | Settings |
| **Diagnostic log** | Technical events (port names, firmware strings, connection state, errors, including errors of the app's interface) — no coordinates and no personal data. Level and location under Settings → Data → Diagnostics; *Off* stops writing it | App log folder of the OS |

The exact locations and file formats are listed under
[Reference → File formats](reference/file-formats.md) and
[Troubleshooting → Connection](troubleshooting/connection.md#getting-a-diagnostic-log).

Deleting the app's data folder, or uninstalling the app on Android and iOS, removes all of it. One
exception on Android: if you pointed the raw logs at a folder of your own (Settings → Data), Kite
moves them there, and they stay when the app is uninstalled. The same goes for every file you
exported.

## Data that leaves your device only when you act

These transfers happen only because you trigger them, and you choose the recipient every time:

- **Exports** — flight logs (`.kflight`), vehicle (`.kvehicle`) and battery (`.kbatt`) files, missions
  (`.mission`, `.waypoints`). Kite writes the file where you tell it to; on Android and iOS it
  hands the file to the system share sheet.
- **Diagnostic log** — Settings → Data → Diagnostics → *Open Folder* shows you the log file, and on Android
  and iOS *Share log file* passes it to the app you pick (mail, messenger, cloud drive). Attaching it to a bug
  report is your step; nothing is uploaded by Kite itself.
- **Reporting a problem** — the About dialog and the docs link to GitHub. Anything you post there is
  governed by [GitHub's privacy statement](https://docs.github.com/site-policy/privacy-policies).
- **Telemetry and video on your network** — telemetry forwarding, the video relay and the Telemetry API
  send live data to other devices *only after you enable them* under Settings, and only to the addresses
  you configure. The Telemetry API listens on the local machine only unless you switch *Reachable on the
  network* on; it has no password, so on the network any device that connects to it can read the
  telemetry, including the ground-station position.
- **Helper programs** — when you press *Download* for a helper on the desktop, Kite fetches it from its
  publisher's GitHub releases: MediaMTX for RTSP video from bluenviron/mediamtx, and ffmpeg from
  BtbN/FFmpeg-Builds; Kite 1.x also the Blackbox decoder from iNavFlight/blackbox-tools (later versions
  decode INAV Blackbox logs themselves and fetch it only when started with the fallback switch
  `KITE_BLACKBOX_LEGACY=1`). The request carries only what any download does (your IP address and a
  user-agent string naming Kite); it is governed by [GitHub's privacy statement](https://docs.github.com/site-policy/privacy-policies).

## Third-party services the app contacts

Kite is a client: for some features it downloads data from public services straight from your device.
The app sends only what the request needs — usually a map position and a radius — plus what every
internet request carries (your IP address and a user-agent string). Requests Kite makes itself name
Kite and its version there. Some requests are made by the system's web view and carry its browser
user agent instead: the 3D map's requests to Cesium ion, a map tile Kite's own download could not
fetch, and on the 2D map the coarser stand-in tile where a satellite map has no detail. None of these
requests contain your name, your flight logs or any identifier for your device or your aircraft.
Each provider handles the request under its own privacy policy, which we link below.

### Automatic

| When | Service | What is sent | How to switch it off |
| --- | --- | --- | --- |
| **At every app start** | GitHub Releases API ([GitHub privacy statement](https://docs.github.com/site-policy/privacy-policies)) | A request for the latest release (with *Patch releases only* or *Include pre-releases*, and for a beta installed from Google Play: the list of recent releases), including its release notes. No data about you or your installation. Not on iPhone and iPad, where the update check is off | Settings → Updates → *Check for updates: Disabled* (a copy from Google Play: the switch off) |
| **At app start, at most once a day** (when the saved copy is missing or a day old), and when you press *Refresh* | Kite's documentation site on GitHub Pages, `b14ckyy.github.io` ([GitHub privacy statement](https://docs.github.com/site-policy/privacy-policies)) | A request for one file, the [provider list](guides/custom-maps.md#online-provider-catalog) (`catalog/v1/providers.json`). No data about you, your installation or your settings. On by default. Nothing is requested while a `providers.json` lies next to the program (desktop) | Settings → Map → Online provider catalog → *Fetch the provider list online* (the last downloaded copy stays in use) |
| **When a flight is recorded** (the aircraft arms with a valid GPS fix) | Open-Meteo ([privacy](https://open-meteo.com/en/terms)) and OpenStreetMap Nominatim ([privacy](https://osmfoundation.org/wiki/Privacy_Policy)) | The take-off coordinates — to Open-Meteo rounded to two decimals (about 1 km) — to store the weather and the place name in the logbook entry | Settings → Data → Flight Logbook → *Record Weather with Flights* (Open-Meteo) and *Auto-Detect Flight Location* (Nominatim) |
| **While the map is shown** | The map tile provider you selected: OpenStreetMap ([privacy](https://osmfoundation.org/wiki/Privacy_Policy)), Esri ArcGIS ([privacy](https://www.esri.com/en-us/privacy/overview)); Kite 1.0.1 and earlier also CARTO ([privacy](https://carto.com/privacy)) for the dark map — or, with a map of the [online provider catalog](guides/custom-maps.md#online-provider-catalog) selected (OpenTopoMap, for example), that service, under its own policy (its *Terms* link in Settings → Map → Online provider catalog); with a [custom online provider](guides/custom-maps.md#custom-online-providers) selected, the service you added, under its own policy | The map tiles for the area on screen, i.e. which region you are looking at; for a catalog map with a key, also that key; for a custom online provider also the API key you put into its URL | Use the map without internet — Kite then shows only what the system's web cache still holds |
| **When a terrain feature needs elevation** (AGL planning, terrain clearance, line-of-sight analysis, terrain radar) | Copernicus DEM on AWS Open Data ([AWS privacy notice](https://aws.amazon.com/privacy/)) | The 1°×1° elevation tile covering the area | Downloads only for areas you plan or fly in; tiles are cached |

### Only when you start it

| Action | Service | What is sent |
| --- | --- | --- |
| **Map search** — a place name entered in the search line and sent with Enter | OpenStreetMap Nominatim ([privacy](https://osmfoundation.org/wiki/Privacy_Policy)) | The text you typed and the app's language, once per Enter. Nothing is sent while you type, and coordinates you enter are not sent at all — Kite reads them itself. Kite does not log the text |
| **Update and Restart** in the update notice (desktop) | GitHub release downloads ([GitHub privacy statement](https://docs.github.com/site-policy/privacy-policies)) | Requests for the new release's files: for an installed copy the update manifest (`latest.json`) and the package it names for your platform, for a portable copy the portable ZIP. Nothing is downloaded until you press the button |

### Only while the feature is enabled

| Feature | Service | What is sent |
| --- | --- | --- |
| **3D map** | Cesium ion ([privacy](https://cesium.com/legal/privacy-policy/)) with the access token *you* created; imagery and terrain from the providers configured in your Cesium account | Terrain and imagery requests for the area on screen — and, with *3D Buildings (OSM)* switched on, the OpenStreetMap building tiles Cesium serves for that area — authenticated with your own token, i.e. under your own Cesium account |
| **Radar / ADS-B traffic** | The online services you switched on: those of the [online provider catalog](guides/custom-maps.md#online-provider-catalog) (adsb.fi, on by default) and any you add yourself (community ADS-B aggregators; each publishes its own terms) | The query centre (the map viewport or your aircraft's position) and a search radius, polled while the radar is on |
| **Weather widget** (off by default), and **while a flight is recorded** unless *Record Weather with Flights* is off (Settings → Data → Flight Logbook) — never for a replay | Open-Meteo ([privacy](https://open-meteo.com/en/terms)) | The aircraft's position **rounded to two decimals (about 1 km)** — with the widget, while there is no GPS fix, the home position or else the mission's planned start point — every five minutes (every minute while a request fails), to get the forecast wind and weather for that place. The rounding is enough for the forecast model and too coarse to follow the aircraft. The answers that arrive during a recorded flight are stored with it in the flight log database |
| **Airspace Manager** | OpenAIP ([privacy](https://www.openaip.net/privacy)) with the API key *you* registered | The two-letter code of the country you are in and of each country within 50 km (for example `DE`) — not your position — authenticated with your key. Each country is downloaded once and kept on the device; it is requested again only after 7 days, after **Clear**, or when its earlier download failed |

!!! note "Weather and place-name lookup"
    The logbook enrichment sends the take-off position to Open-Meteo and Nominatim automatically when
    a recorded flight is stored or a log is imported, and again when you open a flight that still lacks the data. If you fly
    without internet, the lookup simply fails and the entry stays without weather and place name. Both
    lookups have their own switch under **Settings → Data → Flight Logbook**.

## Device permissions

Kite asks for a permission only when the feature that needs it is used, and uses it only for that
feature. Denying a permission disables that feature and nothing else.

| Permission | Used for | Platforms that ask |
| --- | --- | --- |
| **Location** | Placing the ground-station marker on the map, the reference point for the radar, and the sunset timing of the automatic night mode. The position is not written to the flight log and not sent to any online service; a coarse last-known value stays in the settings. With the **Telemetry API** switched on, the ground-station marker's position (with *Continuous*, the device location) is part of the telemetry it serves — to programs on the same device, or on your network with *Reachable on the network* on | Android, iOS, macOS, Windows (system dialog); Linux has no permission system |
| **Camera** | The *Camera (device)* video source: showing an FPV feed from a capture device or built-in camera. The image is displayed only; Kite does not record it | Android, iOS, macOS, Windows |
| **Microphone** | Declared together with the camera for the capture source. Kite does not record or transmit audio | Android |
| **Bluetooth** | Connecting to a flight controller or telemetry link over BLE or Bluetooth SPP. On Android 12+ the scan is declared *never for location* — it cannot be used to derive your position | Android, iOS, macOS |
| **Local network** | Telemetry over Wi-Fi (TCP/UDP), RTSP video from an onboard computer, the Telemetry API | iOS, macOS 15+ |
| **USB** | Serial connection to a flight controller. Granted per device by the system dialog | Android |
| **Notifications** | The persistent notification that keeps the telemetry link alive while Kite is in the background | Android 13+ |
| **Network state / Wi-Fi state** | Showing which network the tablet is on, so a telemetry bridge's soft-AP can be recognised, and telling whether an RTSP stream runs over Wi-Fi, so continuous location updates can pause while it plays | Android (no prompt) |

## Your data, your control

The only personal data involved is what your device sends when it contacts the services above (your IP
address) and, if you grant it, the optional location permission — both used on your device, only to
provide the functions you use. We do not store, see or receive any of it, so there is nothing we could
hand over, correct or delete on your behalf: everything Kite keeps is on your device and under your
control, and every outside connection is listed above so you can decide whether to use the feature that
makes it. Requests to a third-party service are subject to that service's own policy; contact them
directly for anything concerning their processing.

If you do not agree with how Kite works as described here, do not use the app.

## Children

Kite is a tool for operating aircraft and is not directed at children under 16.

## Changes to this policy

When the app gains a feature that changes what leaves your device, this page is updated with the
release that ships it and the change is listed in the [changelog](changelog.md). The effective date
at the top tells you the version you are reading.
