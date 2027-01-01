# Settings

A reference for every option in the **Settings** tool (navigation rail). Settings are split across three
tabs: **Interface** (how Kite looks, the units it uses, alerts, language and updates), **Map** (the 3D
view, mission defaults, map and data providers, caches) and **Data** (telemetry, the flight logbook and
diagnostics). Changes apply immediately and are remembered between sessions.

Number fields with **+ / −** buttons also take the mouse wheel: click into the field, then turn the
wheel — up increases, down decreases, and turning fast steps in bigger increments. A field you haven't
clicked into ignores the wheel, so scrolling the panel never changes a value by accident.

![The Settings panel](../assets/getting-started/panels/settings.webp)
/// caption
The Settings panel on its **Interface** tab, in full length.
///

## Interface tab

### Display

| Setting | What it does | Default |
|---|---|---|
| **Map Provider** | The map imagery source — used by **both the 2D map and the 3D globe**. After the built-in maps (OpenStreetMap and four ESRI maps) the list shows your custom online providers under **Custom online maps**, then the maps of the downloaded provider list under **Online catalog** (one that cannot be used yet is greyed out, with its state in brackets); on the desktop it ends with your offline maps under **Custom offline maps**, each marked **▦**. Your own maps are set up under **[Providers](#providers)**, the catalog under **[Online provider catalog](#online-provider-catalog)** (Map tab). See **[Your own maps](../guides/custom-maps.md)**. | ESRI Hybrid |
| **Night Mode** | Dim the 2D map at night — Off / Auto / On. **Auto** dims gradually with the height of the sun at your position (*Your Location*, else the aircraft's home position, else the last map centre); **On** dims fully. | Auto |
| **Power Saving** | Saves battery and graphics load — Off / On / Auto (on while running on battery). While active the map draws the moving aircraft at 20 instead of 60 frames per second, in the 2D and the 3D view; panels, scrolling and the widgets keep their pace. It also drops the smooth bar animations in the speed and battery widgets, so those read the current value directly, and the frosted-glass blur behind panels and widgets. On phones and tablets the glass blur over the map is always off; only the panels keep it. | Auto |
| **Your Location** | Your detected position (used as a fallback reference). **Detect** re-runs OS geolocation. | — |
| **GCS marker** | How the ground-station position is sourced — Off / Manual (draggable — place it once, or right-click the 2D map and choose **Set GCS here**; **Reset** snaps it back to *Your Location*) / Continuous (live). Used as the reference when no aircraft fix is available. While your own position is still unknown, the aircraft's home position stands in for it. | Continuous |

### HUD Widgets

Toggle each **widget** on or off; the indicator shows which dock it currently lives in. For what each
widget shows, see the **[Quick tour](../getting-started/quick-tour.md)**. By default Battery, Speed, AHI,
Altitude and Compass sit in the bottom dock and Home, RC Link and GPS in the right dock; the rest are off.

On a phone the indicator reads **Page 1** / **Page 2** (the widget column), **Bottom left**,
**Bottom centre**, **Bottom right** or **Off**. When the widget grid is full on both pages, switching
another widget on shows **No free slot** — shrink or switch off another widget first.

### Units

These are **global** — every widget, map read-out and panel follows them. See
**[Telemetry & display](../guides/telemetry-and-display.md)**.

| Setting | Options | Default |
|---|---|---|
| **Speed Unit** | km/h · mi/h · m/s · ft/s · kt | km/h |
| **Altitude Unit** | m · ft | m |
| **Distance Unit** | m / km · ft / mi | m / km |
| **Vertical Speed Unit** | m/s · ft/s | m/s |
| **Temperature Unit** | °C · °F | °C |

### Alerts

| Setting | What it does | Default |
|---|---|---|
| **Altitude** | The altitude above which the aircraft is flagged (also the reference for altitude track-colouring). | 120 m |
| **Battery alert** | The charge % at which the battery widget enters its alert state (and multi-battery AUTO drops to the lowest pack). See **[Batteries](../guides/batteries.md)**. | 30 % |
| **System Messages** | How many in-app notifications to show — Off / Errors / Warnings / All / Debug (verbose). *All* shows everything up to the firmware's info level; *Debug (verbose)* adds its developer-level texts (MAVLink severity *debug* — ArduPilot's "Sending unknown message …", for example), without a sound. **MAVLink links only** (ArduPilot, PX4, and INAV when connected over MAVLink); an INAV connected over MSP sends no such messages. See **[System messages](../guides/telemetry-and-display.md#system-messages)**. | Warnings |
| **System Message Sound** | The tones that come with the system messages shown. The **Telemetry lost** alarm sounds either way. | On |

### UI

| Setting | What it does | Default |
|---|---|---|
| **Language** | The UI language — English, Deutsch, Français, 中文, Български, Slovenčina or Español. | English |
| **UI Scale** | Scale the whole interface — 100 %, 125 % or 150 % (for high-DPI or far-away screens). | 100 % |
| **Stay awake without connection** | On: the screen stays on whenever Kite is open, connected or not. Off: Kite keeps the screen on only while the aircraft is armed — and for the whole connection during a continuous raw recording (**Continuous Raw Logging**, below) or when the telemetry feed does not report whether the aircraft is armed. Connected but disarmed, the screen timeout of the device applies, and arming does not switch a screen back on that has already gone dark. On a computer, keeping the screen on also keeps it from going to sleep by itself; closing the lid or choosing Sleep still works. On Linux this needs a desktop session that offers the freedesktop screen-saver inhibit (GNOME and KDE do). | Off |
| **Default Protocol** | Which protocol the connection bar starts on. **Last used** restores whatever you connected with last time, which is what Kite has always done. Pin it to **MSP**, **MAVLink** or **Telemetry** and that choice wins on every launch, whatever the last session used. Kite still remembers the last-used protocol, so switching back to **Last used** picks up where you left off. | Last used |

### Updates

| Setting | What it does | Default |
|---|---|---|
| **Check for updates** | Whether Kite asks GitHub for a newer version when it starts — **Disabled**, **Stable releases**, **Patch releases only** (bug-fix releases of the version you run, e.g. 2.0.0 → 2.0.1, never 2.1.0), or **Include pre-releases** (betas and release candidates; Kite then compares against the highest version of any kind). | Stable releases (from Google Play: on) |

Kite never downloads anything on its own. When a newer version exists you get a notice with the
version you have, the one that is available, and the release notes, plus four choices:

- **Update and Restart** downloads the new version, installs it and restarts Kite. On Windows and
  Linux this runs the installer of the package you installed (a `.deb`/`.rpm` asks for your password);
  on macOS the app bundle is replaced in place. A **portable** copy replaces its own executable and
  restarts. Not on Android, see below.
- **Open Release Page** shows the release on GitHub in your browser, with every download.
- **Remind me later** asks again at the next start.
- **Skip this version** suppresses the notice for that one version only.

**Android** has no in-app install, and what you get depends on where Kite was installed from:

- **From Google Play:** *Check for updates* is a plain on/off switch. Google Play delivers one
  version and installs it by itself, so there is no channel to choose. The notice shows the release
  notes and offers **Open in Play Store** in place of *Update and Restart* and *Open Release Page*.
  A beta from the Play test track is told about newer betas as well.

    The notice gives you a choice only when **automatic updates for Kite are switched off in the Play
    Store** (Kite's store page → ⋮ → *Enable auto-update*). With them on, Google Play installs the
    new version by itself, usually before you have seen the notice.

    The notice can also arrive a little before Google Play offers the version. The store page then
    shows *Open* instead of *Update*; try again later.
- **From the `.apk`:** the setting has all four choices, and the notice offers **Open Release Page**,
  where the new `.apk` is, in place of *Update and Restart*.

On iPhone and iPad the update check is switched off and this section is hidden. TestFlight and the
App Store tell you about new versions themselves, and GitHub releases have no iOS build.

## Map tab { #map }

![The Map tab of the Settings panel](../assets/getting-started/panels/settings_map.webp){ width="406" }
/// caption
The **Map** tab.
///

### 3D View

| Setting | What it does | Default |
|---|---|---|
| **Altitude Curtain (3D)** | Draw the vertical wall from the flight track down to the ground in 3D. An installation that already had this setting keeps its value. See **[3D map](../guides/map-3d.md)**. | Off |
| **3D Buildings (OSM)** | Show OpenStreetMap building extrusions on the 3D globe. The buildings come from Cesium Ion, so the switch stays greyed out until a **Cesium Ion Token** is entered (**[Providers](#providers)**, below). | Off |
| **Real Daytime and Lighting (3D)** | Light the 3D globe with the real sun position (day / night, shadows). | On |
| **Log Replay Time (3D)** | During replay, drive that lighting from the log's actual time of day (needs the option above). | On |
| **3D Detail** | How detailed the 3D map is drawn: **Low**, **Medium** or **High**; a change applies at once. **Low** renders at half the display's pixel density to save GPU and battery. On a screen below double pixel density (a desktop monitor, also at 125 % or 150 % scaling) it also loads the online map tiles up to one zoom level coarser than Medium — as few as a quarter of the tiles, which is all the half-resolution picture can show; on high-density screens (phones, tablets, displays at 200 % scaling and above) and for a custom map from a folder the tiles stay at Medium's level. **Medium** renders at native pixel density with map tiles one zoom level coarser than the 2D map. **High** renders at native pixel density with the same map tiles as the 2D map; it loads about four times as many tiles as Medium, and the map takes about three times its graphics memory. A laptop with a weak integrated GPU may prefer Low. | Medium (desktop) · Low (phone / tablet) |

### Mission Control

| Setting | What it does | Default |
|---|---|---|
| **Default WP Altitude** | The altitude new waypoints get when you place them. | 50 m |
| **Default PH Time** | The default loiter time for a new position-hold (PosHold) waypoint. | 30 s |
| **Fixed-wing turn preview** | Draw the turns a connected fixed-wing aircraft flies at the corners of the mission, on the 2D and the 3D map. Kite reads a few settings from the flight controller for it, once per connection. See **[Turn preview for fixed wing](../guides/missions.md#turn-preview-for-fixed-wing)**. | On |

See **[Missions](../guides/missions.md)**.

### Providers

| Setting | What it does | Default |
|---|---|---|
| **Custom Offline Map Location** *(desktop only)* | The folder Kite reads custom maps from, one subfolder per map — **Choose** another folder or **Use Default**. Below it: how many maps were found, **Show map area** (moves the map to the area the selected custom map covers; shown only while one is selected) and **Rescan** (read the folder again, e.g. after adding tiles or plugging in the drive). You pick the map itself under **Map Provider** (**[Display](#display)**, Interface tab). See **[Custom maps from a folder](../guides/custom-maps.md#custom-maps-from-a-folder)**. | `custom_maps` in Kite's app data folder |
| **Custom Online Provider** | How many online tile services you added (**None**, **1 provider**, …). **Manage** opens the list: **Add provider**, **Edit**, **Delete**, and in the form a **Test** that loads one tile. Each provider is given by its URL template (an API key is simply part of the URL), with a max zoom, a tile size (256 / 512 / 128 px) and an optional attribution. See **[Custom online providers](../guides/custom-maps.md#custom-online-providers)**. | None |
| **Cesium Ion Token** | Your free Cesium Ion token, which enables real-world 3D terrain. See **[3D map](../guides/map-3d.md)**. | (none) |
| **Airspace Manager** | Enable the aeronautical overlay, pick the **Data provider** (OpenAIP) and enter its **API key**. The [custom map layers](../guides/airspace.md#custom-map-layers) need it switched on as well. See **[Airspace Manager](../guides/airspace.md)**. | On, no provider set |

### Online provider catalog

A list of additional map and ADS-B services that Kite downloads from its documentation site. See
**[Online provider catalog](../guides/custom-maps.md#online-provider-catalog)**.

| Setting | What it does | Default |
|---|---|---|
| **Fetch the provider list online** | Download the list at app start, at most once a day. Off stops the download; the services of the last copy stay available. Below it: where the list came from and its date, and **Refresh** (download it now; greyed out while the switch is off or a `providers.json` lies next to the program). | On |
| One row per map | Name, region, **Terms** link and state (**Available**, **Key needed**, **Offline**, **Not usable**). A map that needs a key or has optional layers gets a gear button (**Key and layers**) with an **API key** field and a switch per layer. | — |

The ADS-B services of the list are switched in the Radar panel, see
**[Radar & ADS-B](../guides/radar-and-adsb.md#ads-b)**.

### Cache

| Setting | What it does | Default |
|---|---|---|
| **Tile Cache** | On-disk cache size for the map imagery (**No Cache**, 100 MB … 5 GB), with a usage bar and **Clear**. Used by **both 2D and 3D**, and what makes the map work **offline**. Custom online providers use it like the built-in maps; custom offline maps are read from disk and never go into this cache. | 200 MB |
| **Terrain Cache** | Disk cache for the Copernicus terrain used by terrain analysis (size read-out + **Clear**). | — |
| **Airspace Data** | The OpenAIP data of the [Airspace Manager](../guides/airspace.md), kept on disk per country and downloaded again after 7 days. Size read-out, the countries loaded in this session, and **Clear** (deletes the files; while the Airspace Manager is on, Kite downloads the countries around you again right away). | — |

## Data tab

![The Data tab of the Settings panel](../assets/getting-started/panels/settings_data.webp){ width="406" }
/// caption
The **Data** tab.
///

### Telemetry

Kite polls the link at just **two** configurable rates — **Attitude** and **GPS Position**. Everything
else is *derived* from those: a few fields ride along with (a fraction of) those polls, and the remaining
data — status, battery, flight mode, RC link, … — refreshes at roughly **1 Hz**. So these two rates set
how smooth the instruments feel; the rest is automatic.

| Setting | What it does | Default |
|---|---|---|
| **Attitude** | Attitude (AHI / compass) update rate — 1–5 Hz. Higher is smoother but uses more link bandwidth. | 5 Hz |
| **GPS Position** | Position / speed / altitude update rate — 1–5 Hz. | 2 Hz |
| **Airspeed** | Request airspeed telemetry (when the aircraft has an airspeed sensor). | On |
| **Wind estimate** | Request wind-estimate telemetry (shown on the compass widget). Live wind needs **ArduPilot** or **PX4**, or **INAV 10.0+** — on older INAV the toggle stays without effect. Replay always shows the wind a log recorded. | Off |
| **Direction indicators** | Draw the heading / course / predicted-turn lines at the aircraft on the map. | On |
| **MAVLink Telemetry** | MAVLink only — how much the flight controller sends: **Standard** (Kite's reduced set at the two rates above), **Low Bandwidth** (attitude and position at the two rates, everything else slower, for very slow links) or **Full** (the flight controller's own rates, for fast links / full `.tlog` capture). At Standard, Kite switches to Low Bandwidth by itself while the link cannot keep up. See **[Telemetry & display](../guides/telemetry-and-display.md#telemetry-rates)**. | Standard |
| **Telemetry API** | Serve the live telemetry to other programs as JSON, read-only: a **TCP stream** (port 27300), an **HTTP snapshot** (port 27301) and/or **UDP subscribers** (port 27300, a client subscribes by sending the word `subscribe`); **Reachable on the network** switches the listeners from loopback to all interfaces; **Update rate** 1–10 Hz. The status line shows the endpoints and connected clients. Once switched on: TCP and HTTP on, UDP off, *Reachable on the network* off, 5 Hz. Full contract: **[Telemetry API](telemetry-api.md)**. | Off |
| **Radar Tracking** | Master switch for foreign-vehicle radar, with per-system enables (**ADS-B**, **FormationFlight**). See **[Radar & ADS-B](../guides/radar-and-adsb.md)**. | On (ADS-B on) |
| **RC Control** *(desktop only)* | Enable GCS RC control (reveals the RC tool). See **[RC control](../guides/rc-control.md)**. | Off |
| **FC Config** | Show the FC Config tool (flight controller status and parameters) on the rail while an INAV, ArduPilot or PX4 vehicle is connected. See **[FC Config](../guides/fc-config.md)**. | On |

**Airspeed** and **Wind estimate** each request **extra messages** over the link, so they're separate toggles —
switch them off to save bandwidth on a slow over-the-air radio, and on when the link can spare it.

### Flight Logbook

| Setting | What it does | Default |
|---|---|---|
| **Enable Flight Logbook** | Record a flight-summary entry per flight in the logbook. Off also hides the Logbook tool. | On |
| **Enable Flight Recording** | Record the full telemetry track for replay. Off switches **Save Raw Data Logs** off and greys out both raw-log switches. | On |
| **Save Raw Data Logs** | Also keep the raw MSP/MAVLink stream (`.rawmsp` / `.tlog`) for each recording. With **Enable Flight Logbook** off and **Enable Flight Recording** on it is forced on and locked: the raw log is then the only record. | Off |
| **Continuous Raw Logging** | Record the raw stream the whole time connected, not just while armed. | Off |
| **Record Weather with Flights** | While a flight is recorded, fetch the forecast wind by height every five minutes and store it with the flight; also fetch the current weather for a stored flight. The position is sent to Open-Meteo rounded to two decimals (about 1 km). With a **Weather** widget on screen the wind is fetched and recorded in any case. | On |
| **Auto-Detect Flight Location** | Look up the place name of a flight's start point at OpenStreetMap Nominatim when a flight is stored, imported or opened without one. Off: a flight without a place name stays without one. | On |
| **Database Folder** *(desktop only)* | Where the logbook database lives — **Choose** a folder or **Use Default**. Kite asks whether to move the database along, see [Logbook](../guides/logbook.md#changing-the-database-folder). Both buttons are greyed out while a vehicle is connected. | default path |
| **Export database** | Saves a copy of the whole flight database (flights, vehicles, batteries, missions) as one file. Not while a vehicle is connected. See [Logbook](../guides/logbook.md#exporting-and-importing-the-whole-database). | — |
| **Import database** *(Android, iOS)* | Replaces the flight database with a file from **Export database**, after a confirmation. Not while a vehicle is connected. | — |
| **Export all flights** | Writes every flight into one `.kflight` file. | — |
| **Original log files** *(Android, iOS)* | Shown only when the database holds original log files — one imported from a desktop install — with their size. **Remove** deletes them after a confirmation; flights, tracks and telemetry stay. | — |
| **Compact Database** *(desktop only)* | **Compact now** rebuilds the database file to reclaim space (rarely needed — deleting flights already frees space in the background). Kite shows a blocking notice until it is done; on a hard disk or an SD card this can take several minutes. When it is done, Kite names the new size and how much space was freed. If a flight is being recorded or an import is running, Kite refuses with a message. While it runs it needs free space: up to the size of the database next to the database file, and about the same again in the system's temporary folder. On Android and iOS the button is not shown: the database holds no original log files there, and deleting flights already gives the space back. | — |
| **Database size** | The size of the flight database file. What a single flight takes is shown in its detail view in the logbook. | — |
| **Database backup (pre-update)** | Shown only once a backup exists: the backup Kite wrote before it last upgraded the database format, with its size and a **Delete** button. See **[Flight logbook](../guides/logbook.md#the-database-updates-and-the-automatic-backup)**. | — |
| **Raw Log Folder** | Where raw `.rawmsp` / `.tlog` files are written. On Android they are written in the app's storage and moved into the chosen folder when the vehicle disconnects. | default path |

See **[Flight logbook](../guides/logbook.md)** for how these are used.

### Diagnostics

| Setting | What it does | Default |
|---|---|---|
| **Log Level** | How much Kite writes to its diagnostic log file — Off / Errors / Warnings / Debug (verbose). Raise it when reporting a problem. | Warnings |
| **Log File** | **Open Folder** opens the folder containing the diagnostic log in your file manager. Kite writes one file per day and keeps the last 30 days; a file stops at 50 MB and the log continues in a second file for that day (see [Getting a diagnostic log](../troubleshooting/connection.md#getting-a-diagnostic-log)). The path of the current log file is always shown below the button, so you can reach it by hand when no file manager opens. | — |
| **Log File** → **Share log file** (Android, iOS) | Replaces **Open Folder** there — the log folder is app-private, no file manager can reach it. Opens a list of the day files, newest first, each with its date and size and the one this session writes tagged **current**; tap one to hand it to the system share sheet (mail, messenger, a text editor). **Close** dismisses the list. | — |

## About

The **About** button in the panel header opens Kite's version (with build commit and date), the
license, links to the source code, the privacy policy and the community Discord, the runtime, the
supported autopilot firmware and the third-party licenses.

## See also

- The interface map: **[Quick tour](../getting-started/quick-tour.md)**.
- File formats Kite reads and writes: **[File formats](file-formats.md)**.
