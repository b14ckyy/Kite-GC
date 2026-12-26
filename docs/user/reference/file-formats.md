# File formats

The files Kite reads and writes, grouped by what they're for. **R** = Kite can open/import it, **W** =
Kite can save/export it.

On the desktop you can also drop logs, missions and map layers onto the window. While you drag, Kite
marks the drop zones with what a drop there does: see
[Flight logbook](../guides/logbook.md#importing-logs),
[Missions](../guides/missions.md#the-mission-library-mission-manager) and
[Custom map layers](../guides/airspace.md#adding-a-layer).

## Missions

| Format | Extension | R/W | Notes |
|---|---|---|---|
| **Kite mission** | `.kmission` | R / W | One entry of the mission library as it is: waypoints, name, notes, target system, planned home, vehicle class — an INAV entry with several missions included. For moving missions between Kite installs: an older Kite keeps data of a newer one it cannot use yet and has it after the update. Exported and imported in the Mission Manager. |
| **INAV mission** | `.mission` | R / W | MultiWii XML, compatible with the INAV Configurator and MWPTools. |
| **ArduPilot / PX4 mission** | `.waypoints` | R / W | QGroundControl-compatible plain text; line 0 is the home position, as in Mission Planner and MAVProxy files. |
| **QGroundControl plan** | `.plan` | R | QGC's JSON plan — the format QGC saves (PX4 workflows). A Survey is imported as the waypoints QGC generated for it — the pattern itself (area, spacing, camera) is not kept, so it cannot be re-edited as a pattern in Kite. A pattern item that stores no waypoints is refused with a message. The plan's geofence/rally sections are ignored — manage those in Kite's own Airspace tools. |

You can also drag a mission file straight onto the map; a `.kmission` goes into the library (and onto the map if that is empty). See **[Missions](../guides/missions.md)**.

## Flights & logs

### Import

| Format | Extension | Notes |
|---|---|---|
| **INAV Blackbox** | `.bbl`, `.bfl`, `.txt` | Onboard-flash (`.bbl` / `.bfl`) or SD-card (`.txt`) blackbox. INAV logs only — a Blackbox log from another firmware (e.g. Betaflight) is refused. |
| **ArduPilot Dataflash** | `.bin` | ArduPilot (4.1 or newer) onboard logs. |
| **PX4 ULog** | `.ulg` | PX4 onboard flash / SD-card logs. PX4 logs no throttle output, so replayed throttle shows the thrust setpoint. |
| **MAVLink telemetry** | `.tlog` | A MAVLink ground-station recording. |
| **MWPTools raw-MSP** | `.rawmsp` | mwp's raw telemetry capture. |
| **Kite flight** | `.kflight` | A flight exported from another Kite install. |

Imported **telemetry** logs (`.tlog` / `.rawmsp`) are split into separate flights on the arm / disarm
markers, the same as a live recording.

### Export

| Format | Extension | Notes |
|---|---|---|
| **Kite flight** | `.kflight` | Kite's portable flight file — export selected flights to move them to another install. |
| **Original log file** | `.bbl` / `.txt` / `.bin` / `.ulg` | Re-export the onboard log stored with a flight (Blackbox, Dataflash or ULog). Imported `.tlog` / `.rawmsp` is parsed straight in and **not** kept as a file, so there's nothing to re-export there. |
| **Track** | `.kmz` / `.kml` / `.gpx` / `.csv` | A flight's path for Google Earth, GPS tools or a spreadsheet. |

See **[Flight logbook](../guides/logbook.md)**.

## Libraries

| Format | Extension | R/W | Notes |
|---|---|---|---|
| **Vehicle** | `.kvehicle` | R / W | One aircraft's build sheet (with its lifetime baseline). See **[Vehicles](../guides/vehicles.md)**. |
| **Battery** | `.kbatt` | R / W | One pack's record (optionally with its consolidated usage). See **[Batteries](../guides/batteries.md)**. |

## Map layers

| Format | Extension | R/W | Notes |
|---|---|---|---|
| **KML** | `.kml` | R | Points, lines and areas with their styles, names and descriptions, shown on the 2D and 3D map. Network links, overlays, 3D models and time data are ignored. Added or opened in the Airspace Manager. |
| **KMZ** | `.kmz` | R | A zipped KML; the icons packed into it are shown as well. Icons from the web are never loaded. |

Kite keeps a copy of every file added as a permanent layer (see
[below](#where-your-data-lives)). See **[Custom map layers](../guides/airspace.md#custom-map-layers)**.

## Controller profiles

| Format | Location | Notes |
|---|---|---|
| **RC / HID profile** | `Documents/KiteGC/HID-Profiles/<name>.json` (portable: `data/HID-Profiles/`) | A controller mapping. Plain shareable JSON files — copy them between installs. See **[RC control](../guides/rc-control.md)**. |

## Where your data lives

- **Flight database** — your logbook (flights, vehicles, batteries, saved missions) is one local SQLite
  database; on Windows, Linux and macOS its location is configurable in **[Settings → Data](settings.md)**.
- **Next to the database** — `flights.pre-migration-backup.db`, the full backup Kite writes before an
  update upgrades the database format (only the latest is kept). See
  **[Flight logbook](../guides/logbook.md#the-database-updates-and-the-automatic-backup)**.
  After you open another database and choose **Backup** for the previous one, its copy
  `flights.backup-<date>-<time>.db` lies in the new database folder.
- **Database export** — a `.db` file wherever you saved it (**Settings → Data → Export database**).
- **Video recordings** (desktop) — in the **Recording folder** of the Video panel: by default a
  `KiteGC` folder in your Videos folder (your home folder where the system has none), `data/Videos`
  for a portable copy. Recordings linked to a flight move to `Flights/<name>/` below it. A `.kflight`
  export can copy them into a `<file>_video` folder next to the file. See
  **[Video → Recording](../guides/video.md#recording-the-rtsp-stream-desktop)**.
- **Work files** — always in Kite's own data folder, whatever database folder is set: the temporary
  files of a running recording (`sessions/`), the decode of a flight in **HI-RES** replay
  (`hires-cache/`, emptied when you close the flight) and logs opened without importing them
  (`scratch/`).
- **Caches** — 2D map tiles and terrain are cached on disk (under Settings → Map → Cache); these are the
  files that make the 2D map usable offline. The Airspace Manager's OpenAIP data is cached the same
  way (**Airspace Data** in that section; `aero-cache/` in Kite's own data folder).
- **Custom map layers** — the copies of the KML / KMZ files added with **Add Layer**, renamed to an ID,
  and an `index.json` with their switches, in `layers/` in Kite's own data folder. **Delete** in the
  Airspace Manager removes a copy. See
  **[Custom map layers](../guides/airspace.md#the-layer-list)**.
- **Custom maps** (desktop) — your own map tiles in the custom map location, one `Z/X/Y` folder per
  map, plus a small `.kite-coverage.json` index Kite writes into each map folder. See
  **[Custom maps from a folder](../guides/custom-maps.md#custom-maps-from-a-folder)**.
