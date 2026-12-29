# Flight logbook

The logbook is Kite's flight history: every flight it records (or you import) is stored locally, with
stats, notes, weather and links to the aircraft, batteries and mission used — and you can **replay** any
of them on the map and instruments. It works for **INAV**, **ArduPilot** and **PX4** alike.

Open it from the **Logbook** tool on the navigation rail. The tool is there while **Enable Flight
Logbook** is on ([Settings → Data → Flight Logbook](../reference/settings.md#flight-logbook), on by default).

## Recording happens automatically

While you're connected with **flight logging enabled**
([Settings → Data → Flight Logbook](../reference/settings.md#flight-logbook)), Kite records telemetry in the
background and splits it into flights by **arm → disarm**. A re-arm within 5 seconds of a disarm
continues the same flight instead of starting a new one. When a flight ends you get a short
**post-flight summary** where you can:

- **Save or discard** the flight,
- check the **vehicle** the flight was recognised as, or pick another one or none (see
  **[Vehicles](vehicles.md#linking-flights)**),
- enter the **battery** you flew (one or several serials, comma-separated — see **[Batteries](batteries.md)**),
- add **notes**, and
- **link the mission** that was loaded.

If the app is closed or the link drops mid-flight, the next start offers to **recover** the interrupted
recording (save / continue / discard) so the flight isn't lost — note that a recording continued after
an interruption will have a **gap** for the time the link was down.

![The post-flight summary](../assets/guides/logbook/logbook_postflight.webp)
/// caption
The post-flight summary: the totals of the flight, the vehicle and the battery it belongs to, notes, then
save or discard.
///

## The flight list

Flights sit in a collapsible tree by **aircraft**, **location** and **date**. The sort selector sets
the order of the three levels, and Kite keeps it across restarts. Each group shows its flight count and
total time and distance.

The aircraft level is the [vehicle library](vehicles.md): a flight sits under the vehicle it is linked
to, whatever craft name it was recorded with. Flights linked to no vehicle are collected under
**Unknown aircraft**. Linking a flight to another vehicle in its details moves it in the tree.
Kite links a new flight by the flight controller's hardware ID, else by its craft name; ArduPilot, PX4
and an INAV craft without a name are recognised by the hardware ID alone, see
[Linking flights](vehicles.md#linking-flights).

The **search** box looks in the vehicle name, the recorded craft name, location, date and notes; a
flight number such as `#170` finds exactly that flight. Each entry shows date and time, flight number,
recorded craft name, location and duration; pick one to open its details.

## Flight details

| Field | What it shows |
|---|---|
| **Stats** | duration, max altitude / speed / distance, and more |
| **Craft** | the craft name the flight was recorded with. The pencil corrects it without changing the vehicle link |
| **Vehicle** | the **[Vehicle library](vehicles.md)** entry the flight belongs to; a click opens it. Edit picks another vehicle or none; **Add vehicle** creates one pre-filled from the flight and links the flight to it |
| **Type** | the platform type of the flight; the pencil changes it |
| **FC ID** | the flight controller's unique ID, when the flight recorded one (see **[Vehicles](vehicles.md#linking-flights)**) |
| **Battery** | the linked pack(s), each a chip that opens it in the Battery Manager, or marked *(not in library)*. Edit adds or changes serials. See **[Batteries](batteries.md)** |
| **Mission** | the linked mission, which opens in the Mission Manager |
| **Video** | the flight's recordings; **Show folder** opens their folder (see [Video](video.md#recording-the-rtsp-stream-desktop)) |
| **Weather** | editable; only the check button at the end of the row saves the change |
| **Notes**, **Pilot** | editable |
| **Source** | live recording or import, with the flight's number; a linked pair shows both numbers |
| **Storage** | what the flight takes in the database: **≈ size**, an estimate of its recorded data, and **File**, the stored original log on top of that. A linked pair shows each part with its own size. **Raw File** deletes the stored original log; exporting it is the **Blackbox** button above the details (see [Exporting](#exporting)) |

![The flight list and the selected flight's details](../assets/guides/logbook/logbook_detail.webp)
/// caption
The logbook view: the flight list (left) and the selected flight's details (right).
///

## Replaying a flight

While no aircraft is connected, select a flight and press play: Kite replays the recorded telemetry through the
**same instruments and map** as a live flight. The player gives you **play / pause**, a **timeline**
scrubber and **playback speed**, and the flown **track** can be coloured by flight mode, altitude, height
above ground (AGL), speed or signal. If the flight has a linked mission, it's drawn alongside the track. 3D replay works too — see
the **[3D map](map-3d.md)**.

| Control | What it does |
|---|---|
| **Seek buttons** | `|<` back to the start; jumps of ±10 s, ±1 min and ±5 min around play / pause |
| **Speed** | cycles through 0.25× / 0.5× / 1× / 2× / 4× / 10× |
| **Track colouring** | the selector below the timeline; the legend beside it shows the flight modes flown, or the range of altitude or speed in your units, or of the signal value. Speed and signal are scaled to the range the flight was flown in (the inner 95 % of its values; what lies outside takes the end colours): speed from red (slow) to blue (fast), signal from red (weak) to green (strong), a lost link (0) in magenta. **AGL** colours the track by its height above the terrain below it, from 0 to the altitude warning limit of the settings and magenta above the limit (with the limit at 0: up to the highest point of the flight). It compares the height the [3D map](map-3d.md) draws the track at with a 30 m terrain model, so expect an error of 10 m or more; a stretch without terrain data stays plain orange |
| **3D model** | the aircraft model on the map: **Auto (type)** follows the flight's platform type, or choose **Quad**, **Tricopter**, **Plane**, **VTOL** or **Generic** |
| **MISSION** | shows or hides the mission; only there when a mission is on the map |
| **REC / BBX** | the source of a [linked pair](#linked-flights-live-recording-and-onboard-log): **REC** the live recording, **BBX** the imported onboard log. A single flight has only its own source |
| **10 Hz / HI-RES** | see [High-resolution replay](#high-resolution-replay) |
| **Clock** | beside the title: the time of day in the log (flight start plus elapsed time) |

For a flight from an onboard log (INAV Blackbox, ArduPilot Dataflash, PX4 ULog), a **stick overlay**
beside the player shows the recorded stick positions. Live recordings, `.tlog` and `.rawmsp` carry no
RC channels, so they have none.

![Replaying a flight](../assets/guides/logbook/logbook_replay.webp)
/// caption
Replaying a linked flight from its onboard log: the player with the source (**REC** / **BBX**), **10 Hz** /
**HI-RES**, the **MISSION** switch and the flight-mode legend, and the stick overlay beside it.
///

While playback **runs**, the player folds into a slim strip under the top bar that shows the
progress. Hover over it, or tap it, to get the full player back; while playback is **paused** the
full player stays open. A click on the map collapses the Logbook panel to its info card to make
room for the replay.

![The player folded into a strip](../assets/guides/logbook/logbook_player_compact.webp)
/// caption
While playback runs: the player as a strip with the progress, the stick overlay beside it.
///

![The info card of a flight](../assets/guides/logbook/logbook_infocard.webp){ width="330" }
/// caption
The Logbook panel collapsed to the info card of the flight.
///

![A replay with its video recording](../assets/guides/logbook/logbook_replay_video.webp)
/// caption
A flight with a video recording: the recording plays along in the video window.
///

### High-resolution replay

Flights are stored at 10 samples per second; an onboard log usually holds far more. When a flight has
its **original log stored** (INAV Blackbox, ArduPilot Dataflash or PX4 ULog), the player offers a
**HI-RES** switch: the instruments, the horizon and the stick overlay then run at the log's **full
rate**. Together with the slow speeds (0.25× / 0.5×) this is the way to study a manoeuvre frame by
frame. The map track and the timeline stay at 10 Hz.

The first switch to HI-RES prepares the log, which can take a moment on a slower machine. Kite deletes
the prepared data when you close the flight.

### Opening logs without importing them

You don't have to import a log to look at it. On the desktop, while no aircraft is connected, **drop
one or more logs onto the map** or use **Open** in the Logbook toolbar. Every format from
[Importing logs](#importing-logs) except `.kflight` works. Kite replays them like logbook flights, with
the same player and HI-RES. Files opened later join the list, and a flash download with several logs
lists them all. Opening needs **Enable Flight Logbook** switched on. A file dropped **onto the Logbook
panel itself** is imported instead.

Such flights are **read-only**: nothing is edited or linked, and there is no duplicate check. Kite looks
up the location name but no weather (weather is only fetched for live recordings). **Track** exports
the path all the same (see [Exporting](#exporting)).

- **Import** in the detail view imports just that flight the normal way, duplicate check and linking
  included, and takes it off the list. **Dismiss** removes it without importing.
- **Import Logs** in the toolbar imports every opened file, **Close** discards them all.

Both toolbar buttons return you to the regular logbook, as does dismissing the last opened flight.
Restarting Kite also clears the opened logs.

## Importing logs

Use **Import** to pull in logs from outside Kite, one file or a batch. A progress bar tracks the import.

| Format | From |
|---|---|
| **INAV Blackbox** (`.bbl`, `.bfl`, `.txt`) | INAV onboard flash (`.bbl` / `.bfl`) or SD-card (`.txt`) blackbox |
| **ArduPilot Dataflash** (`.bin`) | ArduPilot (4.1 or newer) onboard logs |
| **PX4 ULog** (`.ulg`) | PX4 onboard flash / SD-card logs |
| **MAVLink telemetry** (`.tlog`) | a MAVLink ground-station recording |
| **MWPTools raw-MSP** (`.rawmsp`) | mwp's raw telemetry capture |
| **Kite flight** (`.kflight`) | a flight exported from another Kite install |

- **INAV Blackbox only.** A Blackbox log written by another firmware (Betaflight, for example) is
  refused with a message that names the firmware.
- **Several flights in one file.** A `.bbl` from the flight controller's flash usually holds one log per
  arm / disarm cycle. Kite offers to import them all, each as its own logbook entry. A log that cannot
  be read does not stop the others: Kite imports the rest and then lists which logs failed and why.
- **A log the logbook already holds:** when an onboard log matches an existing flight, Kite says so
  and asks; **Import Anyway** imports it a second time.
- **`.tlog` / `.rawmsp`** are split into flights on the arm / disarm markers, like a live recording. A
  `.tlog` recorded on a link shared by several vehicles imports only the first autopilot in it.
- **`.kflight`** counts the flights done while it is imported. A flight the logbook already holds is
  skipped — the same aircraft name, the same start time (a few seconds apart for a log) and the same
  kind (recorded live or imported from a log) — so a file can be imported again, or over a database
  that came from the same logbook, without doubling anything. The result names how many flights were
  imported and how many were skipped.
- **PX4 ULog:** PX4 doesn't log a throttle *output*, so a replayed `.ulg` flight shows the FC's
  **thrust setpoint** as the throttle value.

**Dropping logs onto the window** (desktop): while you drag logs over Kite, the Logbook panel opens and
is marked **Import into the logbook**; a drop there imports them. While no aircraft is connected, the
rest of the window is marked **Open for replay** (see
[Opening logs without importing them](#opening-logs-without-importing-them)); `.kflight` files are
only imported. Both zones need **Enable Flight Logbook** switched on and no import running. A drag that
leaves the window without a drop puts the panels back as they were.

!!! note "On Android, iPhone and iPad"
    **Import** takes the same formats as on the desktop, picked in the system's file picker: from the
    Download folder, or from a USB stick or a flight controller in mass-storage mode where the
    system's picker offers them. The picker shows every file; Kite checks the name and lists a file
    it cannot import. The mobile database keeps no original log files: a flight imported there (or
    brought over in a `.kflight`) has its track and records but not the stored original, so it has
    no **HI-RES** replay and no original-log export. The **Open** button is a desktop feature.

### Linked flights: live recording and onboard log

A flight can be in the logbook twice: once as Kite's **live recording**, once as the **onboard
log** you import afterwards (INAV Blackbox, ArduPilot Dataflash, PX4 ULog). Kite notices this at the
import — same craft name, start within a minute — and offers to **link** the two.

A linked pair is **one flight** in the logbook:

- one entry in the flight list, marked 🔗;
- one flight in the lifetime totals of its vehicle and batteries;
- two sources to replay: **REC** (the live recording) and **BBX** (the onboard log), switched in
  the player.

A link cannot be undone in the app.

![A linked pair in the logbook](../assets/guides/logbook/logbook_linked.webp)
/// caption
A linked pair: one entry in the list, marked 🔗, and a **Storage** row with the size of each part.
///

## Selecting several flights

Press **Select** next to the search field. The panel shows only the list, and every flight and every
group in it gets a tick box: a tap on a flight ticks it instead of opening it, the box of a group
ticks all its flights. **All** ticks everything the search currently shows, **None** clears the
ticks. They stay when you change the search, so you can collect flights over several searches.
**Done** leaves the mode and drops the ticks. A long press on a flight (touch) or **Ctrl/⌘-click**
(desktop) starts the same mode with that flight ticked.

- **.kflight** exports the ticked flights into one file. A
  [linked pair](#linked-flights-live-recording-and-onboard-log) is exported with both its sources.
- **Delete** removes the ticked flights after a confirmation. Of a linked pair it removes the
  listed record only; the other one stays as a flight of its own. To delete a pair completely,
  open it and use its delete button, which offers **Delete Both**.

    The confirmation offers to add the battery usage of the deleted flights to the lifetime totals
    of their batteries first. When the flights have video recordings that no other flight uses,
    Kite then asks whether to delete those files too (desktop); they go to the recycle bin / trash
    where there is one.

## Exporting

A flight can leave the logbook in three forms:

| Export | What you get | Use it for |
|---|---|---|
| **`.kflight`** | Kite's own flight file: the open flight, or [several at once](#selecting-several-flights) | moving flights to another Kite install |
| **Blackbox** (desktop) | the original onboard log stored with the flight: `.bbl` / `.txt`, `.bin` or `.ulg` | analysis in the firmware's own tools |
| **Track** | the flown path as **KMZ / KML**, **GPX** or **CSV** | Google Earth and other map tools |

While the [Airspace Manager](airspace.md) is switched on, **Track** first asks where the track goes:
into a file, or onto the map as a [temporary layer](airspace.md#a-flight-track-as-a-layer).

A **KMZ / KML** track holds more than the path, each part as a folder you can switch in Google Earth
or another viewer:

| Folder | What it is |
|---|---|
| **Track** | the flown path as one plain line, shown when the file opens |
| **Flight mode**, **Altitude**, **AGL**, **Speed**, **Signal** | the path in the colours of Kite's [track colouring](#replaying-a-flight), hidden when the file opens. Each is made of short pieces; click one for the values at that point (time, mode, altitude, speed, signal, battery, position) in your units. The folder's description is the colour legend |
| **Mission** | the mission linked to the flight: its waypoints and its path |

The pieces follow the telemetry at four points a second at most and skip a standstill; a long flight
uses longer pieces, so that a layer stays at about 5,000 of them. A layer without data is left out:
**Signal** when the flight recorded none (or only 0), **AGL** when the terrain data of the track is not
there. A mission lies at its planned heights, or as a whole on the ground when one of them cannot be
worked out.

The folder layout follows [flightlog2kml](https://codeberg.org/stronnag/flightlog2kml) by Jonathan
Hudson.

A **Track** as KMZ, KML or GPX states heights above mean sea level. Their shape is the flight
controller's altitude estimate; the GPS altitude sets the level, averaged over a minute either side, so
neither whole-metre GPS steps nor a GPS height that wanders for some seconds show in the track. A
start within 12 m of the terrain height at the launch point is taken as standing on the ground, and
the track is moved by that difference; further off, the GPS height stands (a start from a tower, a
recording that began in the air).

A flight whose telemetry carried only heights relative to the arming point (LTM, and CRSF without
sea-level altitude, see [Passive telemetry](connecting.md#passive-telemetry-listen-only)) gets the
terrain height of its launch point added. Both need the terrain data of the place (a connection, or
the tile in the terrain cache). Without it the start is not moved, and a flight with relative heights
is written relative to the ground (KMZ / KML) or with heights above the launch point (GPX). A terrain
download that failed is tried again after a restart. The CSV holds the recorded columns as they are.

**`.kflight`** carries the mission a flight is linked to and the weather recorded with it. On import
the mission goes into the Mission Manager's library, or the flight is linked to the entry that is
already there. A file from a **newer** Kite version is imported as far as this version understands
it, and Kite says so.

**Video recordings** are not inside a `.kflight` file (desktop only):

- **Export:** when a flight has recordings, Kite asks whether to copy them along. They go into a
  folder beside the file, named after it with `_video` added (`Flights_3.kflight` →
  `Flights_3_video`). Keep the two together.
- **Import:** Kite looks into that folder and asks whether to copy the recordings into your own
  recording folder, so the replay shows the video. A recording that is already there is linked
  again by itself.

**Blackbox** exports the log of this flight only, also when it came out of a download with several
flights. Imported `.tlog` / `.rawmsp` telemetry is not kept as a file, so those flights have no
original to export.

The proposed file name of a single flight is its vehicle name and location where known, followed by the
flight's date and local time — `Flight_<number>` stands in when neither is known.

!!! note "On Android"
    An export opens the system **share sheet** instead of a save dialog: send the file to another
    device or person, a cloud drive, or a file manager. The file keeps the proposed name. From
    Android 14 the sheet also offers **Save to device**, which opens the system's save dialog. On
    older versions, share to a file manager app to keep the file on the device — the system's own
    Files app is not offered as a share target on every device.

## The database, updates and the automatic backup

All flights live in one database file, `flights.db`. On the desktop you choose its folder (see
[Changing the database folder](#changing-the-database-folder)).

**When a Kite update changes the database format**, the first start of the new version upgrades it:

1. Kite first writes a **full backup** next to the database, `flights.pre-migration-backup.db`, before
   anything is changed. Then it upgrades the database.
2. A notice shows meanwhile. With a large database this takes several minutes: **do not close Kite**.
3. Afterwards Kite **asks what to do with the backup** and names its size: **Delete now**, **Keep** (not
   asked again) or **Remind me in 14 days** (the question comes back at the first start after that).

Only the **latest** backup is kept: the next upgrade replaces it, and with blackbox logs it can be
several GB. Kite never removes it on its own. **Settings → Data** shows it with its size and a
**Delete** button ([Database backup (pre-update)](../reference/settings.md#flight-logbook)). To keep a
copy permanently, move the file somewhere else yourself.

**Downgrading** Kite after such an upgrade: the older version refuses to touch the newer database. The
logbook shows a notice and the database stays untouched until you install the newer Kite again or
restore a matching backup.

**Deleted database files** (the backup, a replaced or a previous database) go to the recycle bin /
trash on Windows, Linux and macOS where the drive has one. On a drive without one (USB flash drives;
on Linux every drive other than the one with your home folder) they are deleted right away.

### Changing the database folder

**Settings → Data → Database Folder** (Windows, Linux, macOS — on Android and iOS the database always
lives in the app's own storage). The folder cannot be changed while a vehicle is connected or a log
import is running. Changing it closes the flight that is open in the logbook and forgets which library
mission the map mission came from.

When you pick another folder or go back to the default one, Kite asks what to do:

| The new folder | Your choices |
|---|---|
| **holds no database** | **Move** takes the current database and its backup along. **Start new** begins an empty database there and leaves the current one where it is |
| **already holds a database** | **Open** uses the one in the folder (**Upgrade and open** when it is in an older format: it is backed up and upgraded first). **Overwrite** puts the database in use in its place after a second confirmation; the replaced one is deleted. A database written by a newer Kite, or a file Kite cannot read as a database, cannot be opened, only overwritten. If the upgrade fails, Kite goes back to the folder it used before |

**After opening another database** Kite asks about the previous one:

- **Backup** writes a copy named `flights.backup-<date>-<time>.db` into the new folder, then deletes
  the previous database and its pre-update backup **for good** (not to the recycle bin).
- **Keep** leaves it where it is.
- **Delete** removes it.

A move or a backup removes the original only after the copy was checked; with a large database this
takes minutes. **Cancel** in any of these dialogs leaves the folder
setting as it was. Two databases are never merged — to bring flights from one into another, export them
as `.kflight` and import them.

Only the database and its backups live in the folder you choose. Kite's work files — a running
recording, the HI-RES replay cache (`hires-cache`), logs opened without importing them — stay in
Kite's own data folder: a running recording is not written to a removable or network drive, the
flight goes into the database when it ends.

### Exporting and importing the whole database

**Settings → Data** has two exports that go straight to a place you pick in the system's save dialog,
and on Android and iOS an import:

| | What it does |
|---|---|
| **Export database** | a copy of the whole flight database — flights, vehicles, batteries and missions — as one `.db` file. The backup to take before you reinstall Kite or move to another device. On Android and iOS it is written directly from the database and needs no extra free space in the app |
| **Export all flights** | every flight in one `.kflight` file, to bring them into another Kite without selecting them one by one. Vehicles, batteries and missions that belong to no flight are not part of it. It refuses to start when less space is free than the database is large. On the desktop it then asks about the video recordings of those flights (see [Exporting](#exporting)) |
| **Import database** (Android, iOS) | replaces the database in the app with a `.db` file exported this way, after a confirmation: the database in the app and its pre-update backup are **deleted**, not merged. A file in an older format is upgraded after the import; a file from a newer Kite is refused |

**Export database** and **Import database** are not available while a vehicle is connected.

On Windows, Linux and macOS you open an exported database by putting it into a folder as `flights.db`
and choosing that folder as the [database folder](#changing-the-database-folder).

## Vehicles & batteries

From the logbook toolbar you can open the two libraries that flights link to:

- **[Vehicles](vehicles.md)** — your aircraft, with build sheets and per-craft flight history.
- **[Batteries](batteries.md)** — your packs, with cycle / usage tracking and the per-flight links.

## Where to go next

- Set up what gets recorded: **[Settings → Flight Logbook](../reference/settings.md#flight-logbook)**.
- Replay in 3D: **[3D map](map-3d.md)**.
- A log does not import? **[Log import problems](../troubleshooting/log-import.md)**.
- The libraries flights link to: **[Vehicles](vehicles.md)** · **[Batteries](batteries.md)**.
