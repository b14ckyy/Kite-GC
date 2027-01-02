# Changelog

What's new in each Kite Ground Control release — the big features up top, the full list of changes
below. The newest release is expanded; click an older version to unfold it. This page is shared by
every released version of the documentation; the **Dev** docs also list what is still being built.

Each version heading ends with the line's support status — **Live**, **Maintenance** or **EOL**, or
**Pre-release** before the first release of a line — as defined on the
[release support](release-support.md) page. Patch releases (1.0.1, 1.0.2, …) are listed
inside the box of the feature release they belong to, so the notes for one release line stay together.

???+ note "2.1 — in development"

    What is being built for the release after 2.0. None of it is in a released version yet.

    **Added**

    - **Turn preview for fixed wing** — with a plane connected, the mission map shows roughly how it turns at each corner,
      in 2D and 3D, from the flight controller's own turn settings. See [Turn preview](guides/missions.md#turn-preview-for-fixed-wing). [#514]
    - **Replay: AGL as a track colour** — the flown track coloured by its height above the terrain, from 0 to the
      altitude warning limit, magenta above it. See [Replay](guides/logbook.md#replaying-a-flight). [#515]
    - **KMZ / KML track export with telemetry layers** — next to the plain track the file carries the path coloured by
      flight mode, altitude, AGL, speed and signal, with the values behind every piece, and the linked mission.
      See [Exporting](guides/logbook.md#exporting). [#519]
    - **Online provider catalog** — more maps and ADS-B services from a list Kite fetches once a day, with key and layer settings;
      OpenTopoMap and adsb.fi now come from it. See [Online provider catalog](guides/custom-maps.md#online-provider-catalog). [#522]
    - **2D ↔ 3D as one move** — the 3D view tilts up out of the 2D map and swings back down into it, and in the free
      camera both maps keep the same place and scale. See [Switching between 2D and 3D](guides/map-3d.md#switching-between-2d-and-3d). [#525]
    - **ArduPilot terrain-frame legs drawn as flown** — a leg to a TRN waypoint follows the ground in the terrain profile,
      in 3D and in the mission KML, with the plane's early climb before rising ground. See [Altitudes](guides/missions.md#altitudes). [#531]
    - **Terrain data for ArduPilot** — Kite sends the flight controller the terrain it asks for, and after the upload of a
      mission with TRN legs it can load their terrain onto the SD card before take-off. See [Altitudes](guides/missions.md#altitudes). [#532]
    - **FC Config panel** — a live status page and the full parameter list for INAV, ArduPilot and PX4,
      with descriptions, ranges and defaults. Values are set one at a time or all changes at once. [#533]
    - **Custom map layers** — KML and KMZ files as overlays on the 2D and the 3D map, in the file's
      colours, with a 2D / 3D switch per folder. See [Custom map layers](guides/airspace.md#custom-map-layers). [#418]
    - **Drop zones** — while a file is dragged over the window, Kite shows what a drop does where and
      brings up the panel that takes it: flight logs, missions and map layers (desktop). [#418]
    - **Flight tracks as map layers** — the logbook's **Track** button can put a flight on the map as a
      temporary layer, and several flights or files side by side in it. See [A flight track as a layer](guides/airspace.md#a-flight-track-as-a-layer). [#442]
    - **A start point for ArduPilot missions** — a mission without a take-off gets a movable launch marker
      as its home reference while you plan offline, as on INAV; a `.waypoints` file carries it as its home line. [#462] [#467]
    - **AGL altitudes on ArduPilot and PX4** — a waypoint can be planned above ground on every flight stack now.
      Kite turns it into an absolute altitude from its terrain data at upload, as on INAV; ArduPilot keeps its own
      terrain frame ("TRN") as a fourth choice. See [Altitudes](guides/missions.md#altitudes). [#500]
    - **Clear FC mission** — a small red button next to **FC Upload** removes the mission the flight controller
      holds and leaves the one in the planner alone. INAV has no such command and gets a single RTH waypoint instead. [#500]
    - **MAVLink telemetry levels** — Full, Standard or Low Bandwidth for very slow links; at Standard, Kite switches to
      Low Bandwidth by itself while the link cannot keep up, and back once it can. [#538]
    - **Recent network connections** — a button next to the transport dropdown lists the last five hosts and ports that
      connected, per TCP and UDP, tagged with what answered there. See [TCP and UDP](guides/connecting.md#recent-connections). [#544] [#545]
    - **Augmented HUD over the video** — the swapped-in video shows home, the mission and an FPV HUD placed in the
      picture as the camera sees them, hidden behind terrain where a hill is in the way. Lined up once per aircraft.
      See [Augmented HUD](guides/video.md#augmented-hud). [#549]

    **Improved**

    - **Flight track with a dark outline on the 2D map** — the live trail and the replay track stand out on any map, and
      where the track crosses itself the later pass lies on top. The live trail in 3D has the outline too. [#548]
    - **System messages keep a history** — the messages hang in a frame below the top bar; a click opens the last 50
      of the session with their times. See [System messages](guides/telemetry-and-display.md#system-messages). [#547]
    - **Mission badges show an edited plan** — FC, FILE and DB stay as a dashed outline when the plan came from there and
      was changed since, so it is clear what an upload or a save will replace. See [Files & the mission library](guides/missions.md#files-the-mission-library). [#546]
    - **3D map: airspaces, obstacles and airfields stay through a turn** — with a free camera their range window sits
      under the camera instead of at the point it looks at, so turning in place no longer rebuilds them a moment later. [#509]
    - **3D Detail instead of High-Resolution 3D** — Low, Medium or High; High draws the same map tiles as the 2D map, at more
      graphics memory. A High-Resolution 3D switched on becomes Medium, switched off Low. See [Settings](reference/settings.md#3d-view). [#525]
    - **3D camera modes** — changing the mode moves the camera instead of cutting, every mode remembers its view, and the order is
      Free, Orbit, Follow, FPV. The map search's location button goes to the aircraft while one is on the map. See [Camera modes](guides/map-3d.md#camera-modes). [#528]
    - **INAV: move several waypoints at once** — Ctrl+drag on the 2D map draws a selection box, and dragging one
      selected marker moves the whole selection, as on ArduPilot / PX4. A click on a leg opens the new waypoint's editor. [#500]
    - **The waypoint editor on the map stays put** — changing a waypoint's coordinates moves the map under the
      editor instead of the editor across the screen, and marking a field's text with the mouse no longer closes it. [#500]
    - **A scrollbar no longer moves a panel's content** — scroll fields in panels and dialogs keep the
      bar's width free on both sides, so the content stays centred when the bar appears. [#433]
    - **Progress bars where Kite waits** — connecting shows its steps below the Connect button,
      mission transfers and the airspace download show a bar in their panel. [#455]
    - **One planned start point for INAV, ArduPilot and PX4** — it appears with the first waypoint, is saved with
      the mission, comes back with undo and goes with Clear. Connected with a GPS fix, the vehicle is the reference. [#488]
    - **"Keep in memory" when a vehicle of another flight stack connects** — a mission on the map no longer has
      to be cleared to stay connected; it is kept for its own planner, as with the manual switch. [#488]
    - **Home is the flight controller's home only** — the planned start point is no longer shown as Home; the
      Home widget fills once the flight controller reports its home. [#488]
    - **PX4 fixed wing: the take-off is a direction** — route, distance and terrain profile start at the start
      point and go straight to the next waypoint, as PX4 flies it; a dashed line shows the climb-out direction. [#488]
    - **Terrain profile shows the whole ArduPilot / PX4 route** — spline waypoints, VTOL take-off and landing,
      Loiter to Altitude and items without their own position are on the profile, as on the map. [#488]
    - **One library entry per flight stack** — the same mission saved for ArduPilot and for PX4 is kept as two
      entries, and saving an entry loaded for the other one adds a new entry instead of changing it. [#488]
    - **Clear feedback in the mission panel** — saving, loading and clearing are confirmed in a green banner, a
      refusal or failure shows in amber, in the place of the distance line so nothing moves. [#488]
    - **Loading asks before it replaces an unsaved mission** — a file, a library entry, a download from the flight
      controller or a logbook flight's mission no longer overwrites one that is saved nowhere: Discard, Save or Cancel. [#488]
    - **The map shows a mission after every load** — also after the download offered at connect and after
      "Map only" import; a dropped INAV file moves the map once instead of twice. [#488]
    - **Connecting the other MAVLink system keeps the mission** — a PX4 vehicle with an ArduPilot mission in
      the planner (or the other way round) no longer asks to clear it or disconnect, like the manual switch. [#488]
    - **ArduPilot take-offs are shown where they happen** — ArduPilot ignores a take-off's position, so it
      marks your planned launch spot offline, sits under the aircraft when connected and at home once armed. See [Take-off and start point on ArduPilot and PX4](guides/missions.md#take-off-and-start-point-on-ardupilot-and-px4). [#462]
    - **PX4: a warning when the mission lacks a required take-off or landing** — a PX4 plane or VTOL does not
      arm for a mission without a landing by default. The mission panel says so while such an aircraft is
      connected. See [Missions](guides/missions.md#take-off-and-start-point-on-ardupilot-and-px4). [#488]

    **Fixed**

    - **INAV missions: saving a changed tab offered to overwrite the wrong library entry** — with several mission tabs
      loaded from different entries, Kite remembered only the last one. [#546]
    - **ESRI Hybrid in 3D: street and place labels stay sharp up close** — they were drawn enlarged from a coarser level. [#525]
    - **Telemetry relay: the flight mode behind a relay was wrong or missing** — the MAVLink output always reported a
      generic vehicle in its first mode, and LTM / CRSF / SmartPort sent wrong modes for an ArduPilot or PX4 vehicle. [#512]
    - **A typed number could be stored outside its field's limits** — 400 in a heading stored 400 while the
      field showed 359, and a fraction in a whole-number field was dropped without a word. Typed values keep to the limits now. [#500]
    - **ArduPilot / PX4: the selection box left ROI points out** — an ROI, Set Home or Land Start marker inside
      the box was not selected. The box takes every marker it covers. [#500]
    - **ArduPilot / PX4: altitudes below the start** — waypoints can carry a negative altitude now (take-off items
      keep a minimum), for a launch from a hill. [#500]
    - **Batch edit: Apply without a change took an undo step** — and emptied the redo history. It does nothing
      now; after removing a waypoint the multi-selection follows the list (ArduPilot / PX4). [#500]
    - **Mission transfers could overlap** — a second upload or download could start while one was running,
      and the two got in each other's way. The transfer buttons now stay locked until it ends. [#459]
    - **ArduPilot / PX4: a refused upload no longer drops the FC badge** — when Kite refuses a mission before
      sending anything, the flight controller still holds what it held, and the badge now says so. [#488]
    - **ArduPilot mission editor: undo covers the waypoint popup** — moving a waypoint up or down and adding a
      modifier are undo steps now, and removing a waypoint with its modifiers is one step. [#488]
    - **ArduPilot mission editor: items stayed selected** — after loading another mission, or after moving or
      removing a waypoint in its popup, items you never picked could be drawn selected. [#488]
    - **ArduPilot missions: File and DB badges** — a mission shown from a replay, loaded with "Map only" or
      saved to a file now shows where it is stored, and a replay sets the vehicle type saved with it. [#488]
    - **"Clear & Switch" left the mission behind** — after changing the autopilot system with Clear, an
      ArduPilot mission came back with Ctrl+Z. [#488]
    - **Undo after loading a library mission (INAV)** — Ctrl+Z after "Load to map" brought back the mission
      that was replaced. Loading a mission starts a fresh undo history now. [#488]
    - **Mission Manager: importing an INAV file** — the file went onto the map before Kite asked, and with
      ArduPilot selected into the hidden INAV editor. It asks first now, and **Import to library** leaves the map alone. [#488]
    - **Replay: the "Mission" switch for ArduPilot / PX4 flights** — the button was missing in the player, and
      the 2D map ignored it. [#488]
    - **ArduPilot / PX4: mission, geofence and rally transfers at the same time** — a second transfer on the
      same link broke the running one ("MAVLink handler stopped"), for example a mission download started
      while the geofence still loaded after connecting. They wait for each other now. [#488]
    - **ArduPilot / PX4: a transfer could take the previous one's late answer** — an upload started right after
      another transfer could report success although nothing was sent. Late answers are ignored now. [#488]
    - **ArduPilot on a MAVLink 1 port: slow connect** — geofence and rally points need MAVLink 2. Kite waited
      ten seconds for each list after connecting; it takes the flight controller's refusal at once now. [#488]
    - **Edit mode after switching between INAV and ArduPilot / PX4** — the edit mode of the editor you left
      stayed on unseen: Fly Here clicks on the map did nothing and geofence and rally points showed with
      their layer off. The switch ends it now. [#488]
    - **PX4: a take-off or waypoint without a position** — Kite drew such a take-off at home, but PX4 flies to
      0°/0°. Items at 0°/0° are shown there now, with a warning at the top of the mission panel. [#488]
    - **ArduPilot: a waypoint without a position** — a landing or loiter "where the aircraft is" (0°/0°) was
      drawn at 0°/0° with a line across the map. It sits at the waypoint before it now and counts in the figures. [#488]
    - **INAV: a point of interest counted as a flown waypoint** — the mission's distance, time and altitude
      figures, in the panel and in the library, leave a POI out now. [#488]
    - **Selection box (ArduPilot / PX4)** — Ctrl+drag skipped a take-off without coordinates of its own. The
      box picks every item where the map shows it. [#488]
    - **Active waypoint in a replay** — for an ArduPilot / PX4 log the highlight looked at the INAV mission; the
      "track this mission?" question was asked about the mission left on the map before the linked one loaded. [#488]
    - **Save to library** — INAV asked for a name and then "saved" a mission the library already held; ArduPilot
      / PX4 asked New or Overwrite for an unchanged one. Both say at once that the library holds it. [#488]
    - **Mission of a flight (ArduPilot / PX4)** — a mission in sync with the flight controller is linked to its
      flight without asking, as on INAV; **Link mission** no longer links a changed mission's old entry. [#488]

[#418]: https://github.com/b14ckyy/Kite-GC/pull/418
[#433]: https://github.com/b14ckyy/Kite-GC/pull/433
[#442]: https://github.com/b14ckyy/Kite-GC/pull/442
[#455]: https://github.com/b14ckyy/Kite-GC/pull/455
[#459]: https://github.com/b14ckyy/Kite-GC/pull/459
[#462]: https://github.com/b14ckyy/Kite-GC/pull/462
[#467]: https://github.com/b14ckyy/Kite-GC/pull/467

???+ note "2.0 — Release candidate · Pre-release"

    **2.0 is a release candidate.** Its features are complete; until the final release it
    only takes fixes. Kite 1.0 stays the stable version meanwhile. The pre-releases are on the
    [releases page](https://github.com/b14ckyy/Kite-GC/releases).

    **Why 2.0, not 1.1:** the flight database changes its schema with this release. Kite
    writes one backup next to it before migrating (`flights.pre-migration-backup.db`) — but the
    migrated database cannot be opened by Kite 1.0 any more, so there is no way back except that
    backup. A step that closes the door behind you is a major version.
    (More than 800 lines of changelog would have made the case on their own.)

    **Highlights**

    ??? info "Kite goes mobile — Android, iPhone and iPad"
        Kite runs natively on **Android** tablets and phones, with USB serial, Bluetooth LE and
        Wi-Fi links. It comes from Google Play or as an APK download. [#79]

        **iPhone and iPad** get a native app as well, contributed by Sebastian Kumor: the phone
        interface on the iPhone, the tablet interface on the iPad, connected over Bluetooth LE or
        the network (TCP / UDP) — these devices have no serial port. Both play RTSP video
        with hardware decoding. The app is a public beta on
        [TestFlight](https://testflight.apple.com/join/nHHaavXa); the App Store version follows later.
        [#16] · [#221] · [#444]

        On every mobile device, features the device cannot provide are hidden.

        **Phones have their own interface.** In landscape the map fills the whole screen. A
        chain-link button opens the connection pop-out, and the instruments sit in a **widget
        column** on the right edge with two swipeable pages, plus three slots on the map's bottom
        edge. Long-press a widget to rearrange or resize it. [#102] · [#173]

        **Video on a phone** sits in a docked window at the bottom-right of the map; a camera
        button parks it and brings it back. It can also run in the Video widget of the column,
        and a double-tap swaps map and video. [#105] · [#444]

        **The screen stays on while the aircraft is armed.** Connected but disarmed, the device's
        own screen timeout applies. A continuous raw recording, or a telemetry feed that does not
        report arming, keeps the screen on for the whole connection, and **Stay awake without
        connection** in the settings keeps it on whenever Kite is open. [#285]

        **Android only: the link keeps running in the background.** While connected, Android shows
        a notification with the aircraft, battery, flight mode and distance to home. Minimising
        Kite or switching apps does not stop telemetry or the recording. iOS does not offer the
        interfaces for this. [#111]

        **RC control** from Kite is not available on phones and tablets for now. We will look at
        it again for a later update.

    ??? info "Native RTSP video — hardware decode, two surfaces, a window of its own"
        Kite has its **own RTSP client** and decodes H.264/H.265 with the **operating system's
        hardware decoder** on Windows, Android, Linux, macOS, iPad and iPhone. RTSP no longer needs the
        external video engine, which lowers latency and CPU load; on the desktop the classic engine
        can still be selected in the Video panel. [#85] · [#88] · [#89] · [#126] · [#221] · [#444]

        **Two places at once (desktop).** The picture runs in the Video widget and in the floating
        window or the fullscreen swap at the same time. [#129] · [#132] · [#135]

        **A window of its own (desktop).** A button on the floating window moves the picture into
        its own always-on-top window — beside Kite or on a second monitor, where it opens again at
        the next start, in fullscreen if you left it that way. The **Native Capture** source can use
        this window too. A Wayland desktop cannot keep it above other applications.
        [#130] · [#132] · [#135] · [#452]

        **Unobstructed fullscreen.** A new switch in the Video panel keeps the fullscreen video
        clear of the interface: the picture no longer runs underneath the widgets but takes the
        free area beside them, and grows into the space of a dock that is hidden or empty. It
        keeps the stream's exact aspect ratio, and instead of black bars a blurred map that follows
        the aircraft fills the rest of the screen. Off by default. [#90]

        Details in the [Video](guides/video.md) guide.

    ??? info "Video recording — every flight's RTSP stream as a file"
        With **Record the video stream** switched on, Kite writes the RTSP video to a Matroska file
        (`.mkv`) from arming to disarming — the stream as it arrives, without re-encoding, including
        the seconds since the last keyframe before you armed. The file is named after the vehicle and
        the time, lands in a `KiteGC` folder in your videos folder (a portable copy: `data/Videos`
        beside the executable; or a folder you choose), and the saved flight shows it in its details.
        Needs the native RTSP client and an H.264 or HEVC source; Windows, Linux and macOS.

        Coming from a 2.0 beta with a **portable** copy: until rc1 it recorded into the `KiteGC`
        folder of your videos folder (on Linux of your home folder) as well. Move that folder's
        content into `data/Videos`, or set it as the **Recording folder**, and the flights find
        their recordings again.

        **Replay with video.** Open such a flight in the logbook and the recording plays in the
        video window in step with the replay — play, pause, speed and the timeline move both. Where
        nothing was recorded, the window says so. Details:
        [Video → Recording the RTSP stream](guides/video.md#recording-the-rtsp-stream-desktop). [#333]

        **Recordings travel with a `.kflight`.** After exporting flights Kite offers to copy their
        recordings into a folder next to the file, and the import on another computer offers to copy
        them into the recording folder there. Deleting a flight asks whether its recordings go as
        well, and the Video panel can clean up recordings no flight is linked to. [#338]

        **One folder per flight.** When a flight is saved, its recordings move into
        `Flights/<flight>/` below the recording folder, which leaves the folder itself to the
        recordings that are being written or have no flight yet. **Show folder** in the flight
        details opens it in the file manager. [#343]

    ??? info "INAV over ELRS, mLRS, SiK or Wi-Fi — the full planner on a MAVLink-only link"
        ELRS and mLRS in MAVLink mode, SiK radios and MAVLink Wi-Fi bridges carry no MSP, and MSP
        is what an INAV flight controller needs for missions, safe homes and geozones. **INAV 10.0**
        can carry MSP inside the MAVLink stream, and Kite uses that by itself: connect with the
        **MAVLink** protocol, and when the flight controller answers on the tunnel the status shows
        **MSP/MAV**. Mission upload and download (EEPROM and multi-mission included), safe homes,
        geozones, craft name and flight statistics then work as over a direct MSP link. Telemetry
        stays MAVLink; nothing is polled through the tunnel.

        Needs INAV 10.0 or newer. RC control from Kite and the flight controller's own ADS-B
        receiver are not available on this path. INAV versions before 10.0 connect over MAVLink on a
        best-effort basis and are not officially supported. Setup and limits:
        [Connecting → INAV over MAVLink](guides/connecting.md#inav-over-mavlink-mspmav). [#202]

        On a slow link Kite measures the round trip and gives the tunnel more time, so it is found
        there too instead of falling back to plain MAVLink. [#337]

        **RadioMaster AX12.** Kite runs on this Android transmitter and connects through its
        built-in ELRS module: pick the internal port in the serial port list, the baud rate is
        already set. With INAV 10.0 on the aircraft that link carries the planner as described
        above. [#317]

    ??? info "Your own maps — online with your own key, offline from a folder"
        **Custom online providers.** Add any online tile service by its URL template under
        Settings → Map → Providers; an API key goes into the URL. **Test** checks the service and
        detects its tile size. The provider then appears in the map selector, on the 2D map and the
        3D globe, on every platform, and its tiles go into the tile cache. [#249]

        **Offline tiles from a folder (desktop).** Put tiles in the usual `Z/X/Y` layout into a
        subfolder of the custom map location and the folder appears in the map selector, on the 2D
        map and the 3D globe, without internet. Gaps are filled from lower zoom levels, and a frame
        on the 2D map shows where the detailed tiles are. Not on Android and iOS; the 3D terrain
        still needs the internet. [#246] · [#253]

        Both are described in [Your own maps](guides/custom-maps.md).

    ??? info "Logbook and replay — native Blackbox import, HI-RES replay, the logbook as one file"
        **INAV Blackbox import without a helper program.** Kite decodes INAV Blackbox logs itself:
        no `blackbox_decode` download, faster imports, and the stretches the old tool lost after a
        flight-mode change are in the track. Only INAV logs are accepted; a Blackbox log from
        another firmware is refused with a message that names it. If an import goes wrong, starting
        Kite with the environment variable `KITE_BLACKBOX_LEGACY=1` brings back the old decoder for
        now (see [Log import problems](troubleshooting/log-import.md)) — please report the log that
        failed. [#234]

        **High-resolution replay.** A **HI-RES** switch in the player re-decodes the stored onboard
        log at its full rate for the horizon, the instruments and the stick overlay, with
        slow-motion speeds of 0.25× and 0.5×. [#97]

        **Open a log without importing it.** Drop a log on the map, or use the Logbook's **Open**
        button, while disconnected. It replays like a logbook flight, and you import it only if you
        want to keep it. [#99]

        **A smaller flight database.** The upgrade removes an unused text copy from imported INAV
        Blackbox flights; a logbook that consists of such flights can shrink by more than 30 %.
        Flights from ArduPilot and PX4 logs keep their size. For every flight, space freed by
        deleting flights or stored logs is now handed back to the disk. [#232]

        **Take your logbook with you.** Settings → Data saves the whole flight database as one
        file and loads it again, on every platform — on Android and iOS that is the way to keep a
        logbook across a reinstall. The same place writes every flight into a single `.kflight`.
        See [Logbook](guides/logbook.md#exporting-and-importing-the-whole-database). [#325]

    ??? info "Telemetry API — live telemetry for other programs"
        Kite can **serve its live telemetry as JSON** to other programs: an NDJSON stream over TCP
        (port 27300), an HTTP snapshot (port 27301) and UDP subscribers. It is read-only and holds
        everything the Raw telemetry view shows — position, attitude, battery, link, flight mode,
        sensors, home and the ground-station position — the same for INAV, ArduPilot, PX4 and
        passive links. It keeps running in the background, also on Android. Loopback by default,
        one switch for the network. Every field and examples are in the
        **[Telemetry API](reference/telemetry-api.md)** reference. [#123]

    ??? info "Widgets in several sizes, a weather widget and a raw telemetry view"
        Every flight widget has **two or three sizes**: in edit mode a corner button steps it from
        small to large (and, for the wide Live AGL and Video tiles, to a square). The docks shrink
        to their largest widget, which hands the freed space back to the map. Widgets are
        rearranged by **long-pressing** them, with the mouse or a finger. [#101] · [#127]

        The **≡ Raw** button in the top bar opens one view with every value the telemetry link
        delivers, in its raw unit. It replaces the Raw Telemetry widget. [#101]

        **Weather widget.** A new widget shows the forecast wind at the height your aircraft is
        flying at — direction relative to the nose, speed and gusts — and, in its wide size, the
        wind for the next 30, 60 and 90 minutes. The forecast is also stored with every recorded
        flight, so a replay shows the wind of that day. Needs internet. [#299] · [#316]

    ??? info "Your radio as a wireless controller — RC control over Bluetooth"
        RC control on the desktop can take its sticks from a radio over Bluetooth, without a cable.
        Set the radio's Bluetooth trainer link to **Slave** and pick the radio once with the
        Bluetooth button in the RC panel; from then on Kite connects whenever the radio is on in
        that mode, and it appears in the device list like a joystick. The older FrSky Bluetooth module, also
        retro-fitted to EdgeTX radios, is paired without a prompt on Windows and Linux. Setup:
        [RC control → A FrSky radio over Bluetooth](guides/rc-control.md#a-frsky-radio-over-bluetooth).
        [#348]

    ??? info "Kite looks better than ever — one standard for panels, dialogs and lists"
        Panels, dialogs and lists now share one set of controls. Buttons and fields have one
        height; the ones that command the aircraft (Vehicle Control, the waypoint editors, the
        guided target) are a step larger, and lists and detail rows use small in-line buttons.
        Fold-out sections share one bar, and the tabs and switches of the Radar panel and undo /
        redo of the mission panels sit in the title row. [#301] · [#396]

        **Dialogs keep their buttons in view.** A dialog with long content has a fixed title, a
        framed field that scrolls and a button row that never scrolls away, and every dialog stays
        inside the window. A click beside a dialog that asks for a decision or holds input no
        longer dismisses it. [#300] · [#330] · [#405]

        **Actions sit above the detail.** In the logbook and in the vehicle and battery lists,
        the exports, Edit, Duplicate and Delete are in one row above the detail box. [#405]

        **The small things:** one thin scrollbar everywhere, one blue focus frame on every field
        and dropdown, and error messages as a toast that wraps its text instead of cutting it
        after one line. [#399] · [#405]

        The rules behind it are written down for contributors:
        [Design principles](for-developers/ui-framework.md#design-principles).

    ??? info "Kite updates itself"
        The update notice shows the **release notes** in the dialog, and next to *Open Release Page*
        there is **Update and Restart**: Kite downloads the new version, installs it and starts
        again — on Windows and Linux through the installer of the package you have (a `.deb`/`.rpm`
        asks for your password), on macOS by replacing the app bundle, and a **portable** copy
        replaces its own executable. Nothing is downloaded until you press the button. Android has
        no in-app install: a copy from Google Play gets the notice with a button to the Play Store
        and an on/off switch in the settings, a copy from the `.apk` is offered the release page.
        On iPhone and iPad the update check is off.

        **Patch releases only.** A new choice under Settings → Updates keeps you on the bug-fix
        line of the version you run: 2.0.0 is told about 2.0.1, never about 2.1.0. The default
        stays *Stable releases*. [#162]

    **Added**

    *Mobile*

    - **Android support** — native app for tablets and phones with USB serial, Bluetooth LE and
      Wi-Fi links, a touch layout and shared storage folders (Google Play or APK download).
      [#79]
    - **iPhone & iPad support** — native iOS/iPadOS build with phone and tablet layouts, Bluetooth
      LE and Wi-Fi (TCP / UDP) links (public beta on TestFlight, the App Store follows later).
      Contributed by Sebastian Kumor. [#16]
    - **Android on 32-bit ARM** — beside the arm64 APK there is one for 32-bit ARM devices
      (`armv7`), and the Play Store version carries both. It has not run on such a device yet.
      [#340]
    - **RadioMaster AX12** — on this Android transmitter Kite connects through the built-in ELRS
      module: the serial port list offers the internal UART and presets its baud rate, and the
      phone layout is used whatever the display density is set to. [#317]
    - **Phone layout** — landscape interface with a full-screen map, a connection pop-out, a widget
      column with two pages, three widget slots on the map's bottom edge and long-press editing.
      [#102] · [#173]
    - **Phone video** — docked window in two sizes with a park button, the Video widget in the
      column and a map ⇄ video swap. [#105] · [#152]
    - **Background telemetry on Android** — a notification keeps the link, the recording and the
      track running while Kite is minimised. [#111]
    - **Screen stays on while armed** — on phones and tablets; for the whole connection during a
      continuous raw recording or without an arming state in the feed, and always with **Stay awake
      without connection**. [#285]
    - **Log import on Android, iPhone and iPad** — the logbook takes every format the desktop does
      (INAV Blackbox, ArduPilot Dataflash, PX4 ULog, `.tlog`, `.rawmsp`, `.kflight`), picked in the
      system's file picker, also from a USB stick. The original log file is not kept on these
      devices, so such a flight has no HI-RES replay. See
      [Logbook](guides/logbook.md#importing-logs). [#398]

    *Video*

    - **Native RTSP video client** — Kite's own RTSP client with the operating system's hardware
      decoder (H.264/H.265) on Windows [#85], Android [#88], Linux [#89], macOS [#126], iPad
      [#221] and iPhone [#444].
    - **Rotate the video by 180°** — for a camera mounted upside down; beside the mirror switch in
      the Video panel. [#85]
    - **RTSP: a stream that cannot play says why** — an unsupported codec, an address that is not
      `rtsp://`, or a server that refuses the connection type stops with a message instead of
      reconnecting forever. [#85]
    - **Video in two places at once** — with the native RTSP client the picture runs in the Video
      widget and in the floating window or the fullscreen swap at the same time. Desktop only.
      [#129] · [#132] · [#135]
    - **Detached video window** — the floating video frame moves into its own always-on-top window,
      beside Kite or on a second monitor, and returns there at the next start. Needs the native
      RTSP client or the Native Capture source; Windows, macOS and Linux.
      [#130] · [#132] · [#135] · [#452]
    - **Unobstructed fullscreen video** — a switch in the Video panel keeps the fullscreen video
      clear of the widgets instead of running underneath them, with a blurred map that follows the
      aircraft as the backdrop instead of black bars. [#90]
    - **Mini-map gestures** — when the map is swapped into the Video widget or into the phone's
      docked video window, a tap on it toggles heading-up ⇄ north-up and sliding one finger up or
      down zooms. The map in the floating window and in the detached window is operated as usual.
      [#152]

    *Map*

    - **Map search** — a magnifier button jumps the 2D or 3D map to a place or to coordinates, and
      a location button next to it to your own position. See
      [Map search](guides/telemetry-and-display.md#map-search). [#263]
    - **Custom online map providers** — add any online tile service by its URL template, with your
      own API key if it needs one. See [Your own maps](guides/custom-maps.md). [#249]
    - **Custom offline maps (desktop)** — a folder of tiles in the `Z/X/Y` layout shows up in the
      map selector and works without internet. See [Your own maps](guides/custom-maps.md).
      [#246] · [#253]
    - **3D buildings** — optional OpenStreetMap building extrusions on the 3D map. [#48]
    - **High-Resolution 3D** — the globe at the screen's native pixel density, or at half
      resolution for weak GPUs; Settings → Map → 3D View. [#111]
    - **Guided "Fly Here" from the 3D map** — a click or tap on the terrain opens the same target
      form as on the 2D map, in every camera mode except FPV. See
      [Vehicle control](guides/vehicle-control.md#guided-flight-fly-here). [#265]

    *Logbook and replay*

    - **Android: exports go to the share sheet** — flights, tracks, missions, vehicles and batteries
      are handed to the system share sheet instead of a save dialog (Android 14 and later also offer
      *Save to device* there). See [Logbook](guides/logbook.md#exporting). [#315]
    - **Database upgrade you can see** — while Kite backs up and upgrades the flight database it
      shows a notice instead of an empty logbook; afterwards it names the size of the backup and asks
      whether to delete it (to the recycle bin on desktop), keep it, or be reminded in 14 days.
      Choosing a database folder with an older database asks before upgrading it. See
      [Logbook](guides/logbook.md#the-database-updates-and-the-automatic-backup). [#313]
    - **Export database, Import database, Export all flights** — Settings → Data saves the whole
      flight database as one file and writes every flight into one `.kflight`, on every platform;
      Android and iOS can import a database file again, which is the way to keep a logbook across
      a reinstall. See [Logbook](guides/logbook.md#exporting-and-importing-the-whole-database). [#325]
    - **Android: no database folder any more, raw logs are moved** — the copy of the database that
      Kite wrote into a chosen folder at every disconnect doubled the storage and slowed the
      disconnect; it is replaced by **Export database**. A database copy already in your folder
      stays there. Raw logs now arrive in the chosen folder — they are moved there at disconnect,
      and at the first start every raw log recorded so far. [#325]
    - **Logbook: select several flights** — **Select** next to the search field puts a tick box
      on every flight and every group, so several flights can be exported into one `.kflight` or
      deleted in one go, by touch as well. An export now shows its progress instead of leaving
      the window unresponsive. See [Logbook](guides/logbook.md#selecting-several-flights). [#330]
    - **Missions: a download from the aircraft is recognised as a library mission** — when the
      library already holds exactly the mission that came from the flight controller, it shows the
      **DB** badge next to **FC** and is linked to that entry. An INAV mission planned with AGL
      altitudes comes back with them, instead of the AMSL values the aircraft stores. [#330]
    - **Missions: AGL waypoints without terrain data are marked and locked** — an amber ring on
      the map, and FC upload and `.mission` export stay locked until the terrain data is there;
      the altitude-mode button no longer offers AGL where it cannot be converted.
      See [Missions](guides/missions.md). [#330]
    - **Panels and the docked video share the left edge** — with the video window docked bottom-left
      a panel ends above it and follows its size, instead of lying over the picture; a panel
      narrower than the gap to the widget tiles runs down to the status bar. Where the window is
      too low for that, the panel overlays the video as before. [#330]
    - **Replay shows the guided target** (ArduPilot, PX4) — a flight recorded by Kite, or imported from
      a `.tlog`, keeps the target the flight controller reported; in replay the Fly Here marker is back
      wherever the aircraft flew in its guided mode.
      See [Vehicle control](guides/vehicle-control.md#guided-flight-fly-here). [#331]
    - **`.kflight` from a newer Kite version** — the import takes over what this version knows and
      says that not all data could be imported, instead of leaving it out silently. [#331]
    - **Storage use is shown** — Settings → Data names the size of the flight database, and a
      flight's detail view shows what its data and its stored original log take. [#330]
    - **INAV Blackbox import without a helper program** — Kite decodes INAV Blackbox logs itself;
      imports are faster and no longer lose the frames after a flight-mode change. [#234]
    - **PX4 ULog import** — the logbook imports `.ulg` logs, split into flights like any other
      log. [#82]
    - **High-resolution replay** — a HI-RES switch in the player re-decodes the stored log at its
      full rate; new slow-motion speeds 0.25× / 0.5×. [#97]
    - **Open a log without importing it** — drop an onboard log on the map or use the Logbook's
      Open button to replay it straight from the file. [#99]
    - **Automatic database backup** — before an update upgrades the flight database, a full backup
      is written next to it; Settings shows it with its size and a delete button. [#96]
    - **Duplicate a battery or a vehicle** — **Duplicate** in the detail of a pack or a vehicle opens
      the form for a new one with the values copied; the battery serial, and the vehicle's craft name
      and FC hardware ID, are left empty. [#389]
    - **Custom sensors on a vehicle** — next to the built-in sensor switches, a vehicle's build sheet
      takes sensors of your own: **+** adds one by name, with the names your other vehicles use offered
      as you type, and a click on its chip in the form removes it. They show with the other sensors and
      are found by the vehicle search. See [Vehicles](guides/vehicles.md#the-build-sheet). [#390]

    *Vehicles and control*

    - **RC control: a radio over Bluetooth (desktop)** — a radio in FrSky's Bluetooth trainer mode
      becomes an input device of RC control, without a cable. Kite remembers a list of radios,
      connects to the one in trainer mode by itself and tells trainer data from telemetry in both
      directions. The older FrSky Bluetooth module, also retro-fitted to EdgeTX radios, is paired
      with its code without a prompt (Windows and Linux). Frame format taken from garfield2412's
      FrSky-Bluetooth-Trainer. See
      [A FrSky radio over Bluetooth](guides/rc-control.md#a-frsky-radio-over-bluetooth). [#348]
    - **INAV over a MAVLink-only link (MSP/MAV)** — with INAV 10.0, missions, safe homes, geozones,
      craft name and flight statistics work over ELRS/mLRS in MAVLink mode, SiK radios and MAVLink
      Wi-Fi bridges. INAV versions before 10.0 connect over MAVLink on a best-effort basis and
      are not officially supported. See
      [Connecting → INAV over MAVLink](guides/connecting.md#inav-over-mavlink-mspmav). [#202]
    - **ArduPlane: Takeoff button for fixed-wing planes** — switches the plane to TAKEOFF mode
      (hold to confirm). In that mode the motor starts as soon as you arm. [#242]
    - **Vehicle type override, FC ID and "Save to vehicle library" in the UAV Info panel** — the
      detected type can be changed until you disconnect, the flight controller's hardware ID is
      shown, and the connected craft can be saved as a library vehicle. [#157]
    - **Kite mission file (`.kmission`)** — the Mission Manager exports a library entry with
      everything it holds (name, notes, target system, planned home, vehicle class) and imports it on
      another install; the flight stack's own format stays available. ArduPilot missions now
      remember the vehicle class they were planned for, and a QGroundControl plan sets it. See
      [Missions](guides/missions.md#the-mission-library-mission-manager). [#314]
    - **INAV: several missions as one library entry** — with more than one mission tab in use,
      *Save to library* can store all of them together; loading the entry brings every tab back. A
      `.mission` file with several missions now opens into the tabs instead of one long mission. See
      [Missions](guides/missions.md#multiple-missions-inav). [#309]
    - **QGroundControl plans with a Survey can be imported** — the survey arrives as the waypoints
      QGC generated for it, camera commands included. Before, such a plan was refused. See
      [Missions](guides/missions.md#files-the-mission-library). [#308]
    - **Vehicle type from the vehicle library** — a library vehicle whose FC ID matches the
      connected flight controller sets the type on every connect: map model, UAV Info and the
      recorded flights. Check the type of your library vehicles — until now it was only a label.
      The library also knows *Tricopter* now. See
      [Telemetry & display](guides/telemetry-and-display.md). [#305]
    - **Local radar devices over the network** — an ADS-B receiver and the FormationFlight module
      connect over TCP or UDP as well as over a serial port. See
      [Radar & ADS-B](guides/radar-and-adsb.md#connecting-a-local-device). [#261]
    - **ArduPilot and PX4: the mission on the aircraft is offered when you connect.** INAV
      already asked whether to download the flight controller's mission; on ArduPilot and PX4
      nothing happened and the mission had to be fetched by hand. Where the firmware reports
      the mission size with the telemetry, Kite now asks once per connection, without an extra
      request to the aircraft. [#344]
    - **PX4: the RC panel shows `COM_RC_IN_MODE`** — with a one-click fix when the parameter
      blocks joystick input (desktop). See [RC control](guides/rc-control.md). Contributed by
      dldnjsxo95. [#195] · [#205]

    *Connection and data*

    - **Telemetry API** — Kite serves its live telemetry as read-only JSON over TCP, HTTP and UDP
      for other programs. See the [Telemetry API](reference/telemetry-api.md) reference. [#123]
    - **Default protocol** — Settings → Interface → UI pins the protocol Kite opens with to MSP,
      MAVLink or Telemetry; the default stays *Last used*. [#151]

    - **Telemetry API: every GPS receiver on its own** — on a MAVLink link the new `gpsReceivers`
      group lists each receiver the autopilot reports with its own position, satellites, fix type
      (unified and raw MAVLink value) and HDOP. See the
      [Telemetry API](reference/telemetry-api.md) reference. [#297]

    *Interface*

    - **GPS widget shows both receivers** — on an ArduPilot aircraft with two GPS receivers the
      widget's title switches between **EKF** (the fused position, with fix type and satellites
      of the better receiver) and **CYC**, which alternates between GPS1 and GPS2 every three
      seconds. On MAVLink the fix type now also reads NO GPS, RTK FLT and RTK FIX. The GPS
      sensor tile turns amber as soon as one of the two receivers is below a 3D fix. See
      [Telemetry & display](guides/telemetry-and-display.md). [#297]
    - **Weather widget** — the forecast wind at the aircraft's height, shown relative to the nose,
      with gusts, a weather icon, the direction home and, in the wide size, the wind for the next
      30, 60 and 90 minutes. Needs internet. See
      [Telemetry & display](guides/telemetry-and-display.md). [#299]
    - **Weather is recorded with the flight** — the forecast wind by height is fetched every five
      minutes while a flight is recorded, with or without the weather widget, and stored with the
      flight; in replay the weather widget shows it as it was at the replayed moment. On Android
      the widget's data now stays current while Kite runs in the background with a connection. [#316]
    - **GPS receivers are recorded with the flight** — on a MAVLink link the raw values of each
      receiver (position, fix, satellites, HDOP / VDOP, accuracy, speed, course, dual-antenna yaw) are
      stored as the autopilot sends them (once per second, or at its own rate with Full MAVLink
      Telemetry), and the GPS widget's **CYC** view works in the replay. The Raw
      telemetry popup lists every receiver, and the Telemetry API's `gpsReceivers` group carries
      the added values. An imported ArduPilot DataFlash or PX4 ULog log brings its receivers'
      values as well. [#319] · [#322]
    - **The logbook remembers its sort order.** [#319]
    - **Weather requests carry a rounded position** — two decimals, about 1 km: enough for the
      forecast model, too coarse to follow the aircraft. Two new switches under Settings → Data →
      Flight Logbook, both on by default: **Record Weather with Flights** and **Auto-Detect Flight
      Location** (the place-name lookup). See [Privacy](privacy.md). [#316]
    - **Telemetry lost notice** — when a link that had delivered data is silent for five seconds, a red
      line is pinned above the system messages with a running timer and an alarm tone that repeats
      every minute, until data returns or you disconnect. See
      [Connecting](guides/connecting.md#reconnecting). [#300]
    - **Resizable widgets** — every flight widget has two or three sizes, switched with a corner
      button in edit mode; the docks adapt to their largest widget. [#101]
    - **Raw telemetry view** — the **≡ Raw** button in the top bar lists every telemetry value in
      its raw unit. [#101]
    - **Update and Restart** — the update notice shows the release notes and installs the new
      version in place. [#162]
    - **Patch releases only** — an update channel that offers bug-fix releases of the running
      version only (2.0.0 → 2.0.1, never 2.1.0). [#162]
    - **The computer stays awake while armed** — on Windows, macOS and Linux the screen stays on and
      the computer does not go to sleep by itself while the aircraft is armed, by the same rule as on
      phones and tablets; **Stay awake without connection** is in the settings there too. [#292]
    - **Slovak interface language**, contributed by Sebastian Kumor. [#222]
    - **Spanish interface language.** [#225]

    **Changed**

    *Video*

    - **RTSP uses Kite's own client by default** on Windows, macOS and Linux; the classic engine
      (MediaMTX / ffmpeg) can still be selected in the Video panel. **Disable hardware
      acceleration** appears only where it has an effect: on Linux, on the classic path, when Kite
      found hardware for the stream conversion. [#259]
    - **Floating video window** — starting a source slides the window in, and a camera button next
      to it parks it off-screen and brings it back while the stream keeps running. The Video panel
      shows the source's state, resolution, frame rate, codec and bitrate instead of a preview.
      [#127]
    - **The floating video window moves by a handle** in its bottom-left corner; dragging the
      picture, the right mouse button and two fingers go to the map in the frame. [#152]
    - **The map inside the floating window or a widget has no + / − zoom buttons.** Zoom it with
      the mouse wheel, a pinch or the mini-map's slide gesture. [#152]

    *Map*

    - **Mission editor: the waypoint right-click menu is gone.** Its two entries were hard to find
      and are now where the editing happens. **Batch Edit** opens by itself next to the waypoint
      picked last as soon as more than one is selected. **Move to mission** (INAV) is a row in the
      waypoint editor and in Batch Edit, shown when there is more than one mission; the waypoint
      now takes its modifiers along, and a Jump that moves is set to target waypoint 1. New: a
      **pencil** button in the waypoint detail box opens the editor for one waypoint without
      switching to edit mode. [#386]
    - **The pencil edits a waypoint on the 3D map as well.** Its editor opens docked at the right
      edge and the free camera flies to the waypoint; before, the pencil switched to the 2D map.
      Edit mode itself stays on the 2D map: switching to 3D now ends it instead of leaving it on
      with nothing to edit. [#388]
    - **INAV missions: a Jump without a valid target locks the upload.** A jump whose target does
      not exist, is no waypoint it can jump to, or is its own waypoint is marked on the map and
      in the list, and FC Upload and EEPROM Save stay locked until it is corrected. Before, such a
      mission was uploaded and the flight controller refused to arm. [#387]
    - **Loading or switching a mission frames it in the free part of the map**, beside the panel
      and the widgets, and zooms in further on a small mission. [#386]
    - **The mission path has its own colour** — bright cyan on the 2D and 3D map, no longer the
      blue of the trail flown in a mission. The live trail and jump lines are wider. [#432]
    - **Bigger icons on the map buttons** — the 2D / 3D, follow, camera-mode and video buttons use
      one icon size that fills the button. [#263]
    - **3D mission markers** match the 2D marker size and are sharp on high-DPI screens. [#111]
    - **Many radar contacts load the map less** — a contact's symbol is redrawn only when it
      visibly changes, not on every position update. [#174]
    - **Location names for the logbook** — requests to OpenStreetMap's Nominatim are at least a
      second apart, and flights from the same field reuse the name instead of asking again. [#255]
    - **Following an aircraft on the 2D map costs much less.** The aircraft model is turned
      instead of redrawn on every heading change, and in heading-up mode turning the map no
      longer restyles every tile and line on it — smoother panels and gestures while following,
      on every platform. [#288]
    - **Live AGL widget: lighter, and more room ahead.** The terrain profile redraws once per
      new position or turn instead of on every telemetry message, which costs noticeably fewer
      frames on tablets and phones. The flown part now takes 15 % of the width instead of a third,
      so more of the terrain ahead is visible. [#298]
    - **The video tile makes room when it has nothing to show.** In the widget docks the Video
      widget takes no space while video is off (unless it is the dock's only widget), and on
      Android — for an RTSP stream on the native client — also while the floating video window
      is shown; it comes back by itself, and edit mode always shows it for placing. A mini map
      in the floating window moves into the video tile when the window is put away; in that
      Android case it returns to the window when the window is shown again. [#298]
    - **The aircraft model no longer fills a mini map.** On the 2D map its span is capped at a
      quarter of the visible map height, so a map shown in the floating window or a widget tile
      keeps its content readable. [#298]
    - **A larger floating video window** — it can be resized up to 40 % of the app window's height
      instead of 30 %. [#298]
    - **Waypoint editor** — its remove buttons show a trash can instead of an X, and an editor too
      tall for the map docks at the right edge and scrolls instead of growing out of the screen. [#330]
    - **Missions: a click in the waypoint list shows the waypoint on the map** — the map centres on
      it, or shows the whole mission when none of it is in view. A selected waypoint also holds a
      follow camera, so the map stays on it until you deselect it.
      See [Missions](guides/missions.md#building-a-mission). [#330]
    - **After a disconnect the aircraft leaves the map when it was disarmed.** Disconnected while
      armed, it stays at its last position as the generic arrow until the next connection. [#449]

    *Logbook and replay*

    - **Logbook: the flight tree follows the vehicle library** — a flight sits under the vehicle it is
      linked to, not under its recorded craft name, and moves when you link it to another one; flights
      linked to no vehicle are collected under "Unknown aircraft". [#513]
    - **Replay: the speed and signal track colours use the range the flight was flown in** — the scale
      covers the inner 95 % of the values instead of running from 0 or from a single spike, so a cruise
      flight is no longer one colour. Slow is now the red end of the speed scale, and a lost link
      (signal 0) is drawn in magenta. [#517]
    - **Replay: the player hangs below the terrain strip.** With the Terrain Analysis in its
      **Map** strip the replay player lay underneath it; it now hangs from the strip's
      lower edge, so the player stays usable while the profile is on screen. [#346]
    - **A smaller flight database** — imported INAV Blackbox flights no longer carry an unused
      text copy of their rows, and space freed by deleting flights or stored logs is handed back
      to the disk. [#232]
    - **Flights belong to their vehicle by FC ID** — every flight stores the library vehicle it
      belongs to, recognised by the flight controller's hardware ID first and by the craft name
      second; when unsure, the flight stays unassigned. Existing flights are linked once during
      the database upgrade. The post-flight summary and the flight detail show the vehicle and
      let you change it. [#228]
    - **`.kflight` files carry the linked mission and the recorded weather** — an imported flight
      shows its mission again, and the weather widget works in its replay. Kite 1.0 imports such a
      file without them. [#318]
    - **`.kflight` files of INAV Blackbox flights are smaller** — a file written by 2.0 still
      imports into Kite 1.0. [#232]
    - **Compact Database runs in the background** behind a notice, is refused while a flight is
      being recorded or an import is running, and reports how much space was freed. [#243]
    - **Vehicle, battery and mission pages list their flights as rows** — the last five, and **All
      flights** folds out the whole list grouped by location (for a battery by location and
      aircraft). A row opens the flight, and so do the buttons beside first use, last use and the
      records. See [Vehicles](guides/vehicles.md) and [Batteries](guides/batteries.md). [#400]
    - **Readable file names for exported flights** — vehicle, location, date and time instead of
      the flight number, on every platform. [#315]
    - **The flight database moves with its folder** — changing the database folder on Windows,
      Linux and macOS now asks whether to move the database there. A database already in the new
      folder can be opened or overwritten, and the previous one backed up into the new folder, kept
      or deleted. Kite's work files (running recordings, the HI-RES replay cache, logs opened
      without importing) now always stay in its own data folder, so a database on a slow, removable
      or network drive does not slow them down.
      See [Logbook](guides/logbook.md#changing-the-database-folder). [#325]

    *Vehicles and control*

    - **ArduPilot: the control panel offers the modes your flight controller really has.** From
      ArduPilot 4.7 on, Kite reads the mode list from the flight controller. Older ArduPilot
      versions and PX4 use the built-in list, which is complete for Copter, Plane and Rover now.
      [#242]
    - **Stick-flown modes fold out from an "RC modes" bar** instead of the *Show all modes*
      checkbox; the bar shows *No RC link* while those modes are locked. [#242]
    - **ArduPilot: returning and landing are hold-to-confirm buttons in one place.** A QuadPlane
      has **RTL / QRTL** and **Loiter QLand / QLand**, a fixed-wing plane on ArduPilot 4.7 gets
      **AutoLand** next to RTL, a rover or boat shows only RTL, and a Sub shows **Surface**.
      SmartRTL and Auto RTL need a hold too. [#242] · [#258]
    - **System messages default to *Warning*, and a new *Debug* level** shows the texts a flight
      controller sends at its debug severity; they no longer appear as info messages. [#186]
    - **Control panel: Takeoff and AUTO swap places** (ArduPilot, PX4) — once the vehicle flies, or
      when the mission begins with a takeoff waypoint, the mission mode sits under the mode readout
      and the takeoff moves to the other modes. From the ground it is a **Hold to AUTO**.
      See [Vehicle control](guides/vehicle-control.md#takeoff-return-and-landing). [#330]
    - **Safe Home Manager: INAV 10.0 counts as validated** — the hint about a firmware newer than
      the validated range shows from the version after it. [#412]

    *Connection and data*

    - **Network links: an empty host means this device.** The host field starts empty with a
      `localhost` hint; left empty, Kite connects to `127.0.0.1`. [#237]
    - **The network port follows the protocol.** MAVLink offers UDP 14550 or TCP 5760 and MSP
      offers TCP 5761. A port you typed yourself is never touched. [#151]
    - **The diagnostics log has a size limit** — a day's log file stops at 50 MB and is kept; the
      log continues in a second file for that day, which starts over each time it reaches 50 MB.
      [#271]
    - **Errors of the user interface are written to the diagnostics log file** as well, so a
      report from a release build is complete. [#193]
    - **TCP links: a broken connection is re-established instead of ending the session.** When
      the TCP connection to a Wi-Fi bridge or a simulator broke (the other end restarted or
      closed it), Kite disconnected, cleared the map and asked what to do with the recording.
      Kite now connects to the same address again in the background and carries on; meanwhile
      the link shows as stalled, like a radio dropout. Over TCP and UDP the connection only
      ends when the computer has no network left to reach the address, or when a TCP
      connection breaks before any data arrived. [#358]
    - **Bluetooth LE: a dropped link is re-established on every platform.** On Windows, Linux
      and macOS Kite already reconnected to a Bluetooth module that was out of range or
      restarted. On Android, iPhone and iPad, and for a listen-only telemetry link on every
      platform, the connection ended instead. Now the link comes back by itself everywhere and
      shows as stalled meanwhile; it only ends when Bluetooth is switched off or no longer
      allowed. [#359]

    *Interface*

    - **Settings has three tabs: Interface, Map and Data.** The new Map tab gathers the 3D view,
      the mission defaults, the providers and the caches. *Tile Provider* is now called **Map
      Provider**, and the 3D **Altitude Curtain** is off by default for new installations. See
      [Settings](reference/settings.md). [#250]
    - **One control standard across the panels** — buttons and fields have one height, the ones
      that command the aircraft (Vehicle Control, the waypoint editors, the guided target) are a
      step larger, and lists and detail rows use small in-line buttons. Fold-out sections share
      one bar, and the tabs and switches of the Radar panel and undo / redo of the mission panels
      sit in the title row. [#301] · [#396]
    - **Dialogs with long content keep their buttons in view** — the vehicle and battery forms,
      the custom online providers, End Flight and About have a fixed title, a framed field that
      scrolls, and a button row below it that never scrolls away. Their fields have the standard
      look of the panels. [#405]
    - **Logbook, vehicle and battery details: the actions sit above the detail** — the exports and
      the delete button of a flight, and Edit, Duplicate, Export and Delete of a vehicle or a pack,
      are in the row above the detail box, which got taller for it. The battery sort picker sits
      beside the panel title like the logbook's. [#405]
    - **One thin scrollbar everywhere**, and a focused text field or dropdown shows the blue frame
      of the other controls instead of the browser's dark ring. [#405]
    - **Airspace Manager: a clicked airspace is fitted into view and highlighted** — the 2D map
      shows the whole airspace with a glowing outline instead of jumping to its first corner; a
      click on the map removes the highlight. Obstacles and airfields open at a fixed zoom, and
      the obstacle icons are twice as large, to be found on a satellite map. The
      list of airspaces at a clicked map point has the look of the panels, and its entries are
      clickable the same way. [#407]
    - **Large airspaces no longer tint the whole 2D map** — an airspace that starts above the
      ground and is more than twice as wide as the visible map is left out of the map and of
      its click list when you zoom in; the Nearby list keeps it. Airspaces that reach the ground
      and prohibited, restricted and danger areas are drawn as before, and one with a floor
      within about 1000 m shows in the overview whatever its type. [#407]
    - **Airspace Manager: the airspace your aircraft is in is marked** — its entry leads the
      Nearby list in amber, judged sideways and by height. A hint, not an alert. The entries
      carry the colour of their airspace type as a bar on the left. [#407]
    - **Airspaces where you plan, not only where you are** — with the 2D map moved away from
      the aircraft or the ground station, the map centre is a second point the airspace data
      is loaded around. Before, a mission planned in another region showed none. [#407]
    - **Airspaces on the 3D map are easier to see** — drawn from 10 km instead of 5, with an
      outline along floor and ceiling; obstacle columns are stronger and airfield markers
      larger. A selected airspace glows, the free camera flies an entry into view, and the
      orbit camera turns towards it and returns to its former view afterwards. [#408]
    - **Airspace Manager: stored data in the panel's settings** — the settings view shows how much
      space the downloaded data takes and for how many countries, with a button to clear it. [#409]
    - **Error messages are a toast** at the bottom of the window: the text wraps instead of being
      cut after one line, and the message closes after 30 seconds or with its ✕. A failed log
      import is also written to the diagnostics log. [#399]
    - **Radar list: one click selects, the second moves the map** — the first click on a row
      marks the aircraft, a click on the marked row centres the map on it. See
      [Radar and ADS-B](guides/radar-and-adsb.md). [#396]
    - **Widgets are rearranged by long-pressing them** — mouse or finger; the ✎ button is gone.
      Click outside the docks or press Escape to finish. [#127]
    - **The replay player folds away while playing** — a slim strip with craft, time and progress
      replaces the panel; hover or tap it to unfold. The player is also narrower. [#100] · [#102]
    - **Park a panel with a second click** — clicking the active tool's icon again slides the
      panel off the map without losing its state; click once more to bring it back. [#102]
    - **The mouse wheel steps any + / − number field** that has the focus; a field without focus
      never reacts, so scrolling a panel stays safe. [#189] · [#191]
    - **Less graphics load while an aircraft moves** — the heading and course lines on the 2D map no
      longer redraw a map-sized layer for every frame. On a laptop-class graphics chip the map's share
      of the load fell to a fraction in free pan and to about half while following. [#332]
    - **Power Saving also slows the 2D map's motion to 20 frames per second**, like the 3D view; the
      setting now reads Off / On / Auto. On a tablet this roughly halves the battery current while the
      map follows a moving aircraft. [#332]
    - **The 3D view rests while the aircraft stands** — with a live link it kept drawing the globe at
      the telemetry rate even when nothing moved; it now draws only what changed. [#332]
    - **The 3D view keeps more of the terrain it has shown** — on the desktop, looking away and back
      no longer rebuilds terrain and imagery; phones and tablets keep a smaller part. [#332]
    - **The + / − map buttons zoom continuously while held**, and in the free 3D camera one press
      now zooms as far as one mouse wheel click instead of a fixed 80 m. [#332]
    - **Power Saving also drops the glass blur** of panels and widgets. [#174]
    - **Live AGL: the projected flight line is smoother**, and the compass and horizon have the
      frosted-glass look of the other widgets. [#101]
    - **The second battery widget is labelled "BAT 2".** [#237]
    - **Terrain Analysis: Map is a tracking strip** — the chart takes the whole height of the
      strip; beside it are only Map, Follow, reset and the legend. See
      [Terrain analysis](guides/terrain-analysis.md#map-view-the-chart-on-the-map). [#301] · [#396]
    - **Alerts and windows are layered the right way round** — a traffic alert no longer lies
      over an open panel's controls; where the panel hides it, the panel's title bar takes the
      alert's colour. The raw-telemetry window and the HI-RES progress window now open in front
      of the panels and dim them. [#330]
    - **Dialogs close through their buttons** — a click beside a dialog that asks for a decision
      or holds input no longer dismisses it (and with it what you typed); Escape still cancels. [#330]
    - **Panels get out of the way on small screens** — a panel that covers a large part of the map
      parks itself when you start an action that goes on on the map (place or edit a waypoint,
      start a survey pattern, load a library mission, add or show a zone, a fence or a rally point,
      set a safehome, switch Guided on), and the Logbook parks itself where
      its info card would cover the replay player. A tap on the icon brings it back. [#330]
    - **System messages: the tones can be switched off** with **System Message Sound** in
      Settings → Interface → Alerts. The **Telemetry lost** alarm is not affected. [#412]

    **Fixed**

    Every fix of 1.0.1, 1.0.2 and 1.0.3 is part of 2.0. This list holds what is fixed in 2.0 only.

    - **ArduPilot / PX4: less traffic on slow radio links.** Unless Full MAVLink Telemetry is on, Kite switches
      off the flight controller's streams it does not use, not just a fixed list. [#535]
    - **3D map: the first switch to 3D no longer waits on the tile cache.** With a well-filled map cache
      the screen stayed black for a second or more before anything appeared. [#523]
    - **3D map: the jump to the aircraft on connect and the mission fit no longer end on the ground** — in terrain several
      hundred metres above sea level the camera aimed below the surface and stopped right on it. [#526]
    - **Missions: no invented climb across altitude references.** Climb, descent and the altitude difference of
      newly saved library missions are left out when the waypoints mix relative, sea-level or terrain heights, and so is
      the library's altitude range. An INAV *Set POI* no longer counts as a flown point in distance and climb. [#527]
    - **Android: importing a vehicle (`.kvehicle`) or a battery pack (`.kbatt`) failed** with a read error:
      the file picked on the device could not be opened. [#530]
    - **Vehicle library: "Blackbox / Dataflash" is right for a vehicle saved from a connection.** It was always
      "No" for INAV and always "Yes" for PX4, whatever the flight controller logged. [#534]
    - **PX4: no more waypoints in the terrain frame.** PX4 does not take them and refused the whole upload.
      The reference switch goes between REL and AMSL there, the terrain correction writes AMSL, and the survey
      patterns do not offer "Ground". [#491]
    - **ArduPilot / PX4 mission editor: your units everywhere.** The waypoint list, the waypoint editor on
      the map, the batch editor and the tooltips showed and took metres and m/s only, whatever was set under
      Settings. They follow the unit settings now, like the INAV editor; the mission itself stays metric. [#489]
    - **INAV: an AGL waypoint without terrain data could be switched to another reference.** 50 m above
      ground became 50 m above home, and the upload lock was gone. Such a waypoint keeps AGL now until the
      terrain data is back. [#493]
    - **ArduPilot / PX4: an ROI dragged together with its waypoint jumped back.** Moving several selected
      markers at once left ROI points where they were. They move with the selection now. [#495]
    - **INAV waypoint list: two labels.** A fly-by-home row showed the internal name "mission.home" instead of
      "Home", and a free heading read "Free" in every language. [#495]
    - **A click on a long leg could insert the waypoint into the short leg next to it.** The leg was picked by
      its midpoint, so a click near the end of a long leg landed in its neighbour (survey patterns). [#497]
    - **INAV: a fly-by-home waypoint with an AGL altitude could be flown at the wrong height.** Its altitude
      was taken above the ground at the position stored with it; INAV flies it over home. It goes as height
      above home now. [#497]
    - **Mission Manager opens tidy.** Every location was unfolded and every flight stack's missions were
      listed. The locations open closed now, and the filter starts on the planner's flight stack. [#497]
    - **INAV: an upload in flight was reported as done although INAV ignored it.** INAV takes no mission while
      its waypoint mode is on (8.0 and newer) or while armed (older). **FC Upload** is locked then. [#501]
    - **ArduPilot / PX4: switching a waypoint's altitude reference kept the number.** 800 m AMSL became 800 m
      above home. The altitude is converted with the terrain now, so the waypoint keeps its height. [#501]
    - **Mission shortcuts acted under an open dialog.** Ctrl+Z and Ctrl+Y changed the mission behind a
      question, and **Overwrite** then saved the wrong mission to the library. They do nothing while a dialog is open. [#501]
    - **INAV over MAVLink showed wrong flight modes.** A fixed wing's Angle read as Loiter, its mission as an
      unknown mode. Over MSP/MAV the modes carry INAV's own names now; a multirotor's Angle and Horizon share
      one, "Angle / Horizon". [#503]
    - **INAV: a home set or reset in flight did not reach the map**, and the home marker could stay missing
      after a connect in flight. While armed, Kite now reads the home from the aircraft every 10 s. [#506]
    - **PX4: a mission read from the aircraft showed absolute altitudes as relative ones**, in the waypoint
      list, on the map, in the 3D view and in the terrain analysis. They read as AMSL now. [#504]
    - **iPhone and iPad: Kite opens on iOS 27.** A build made with Xcode 27 closed right at launch
      on iOS 27 and iPadOS 27, because Apple now requires every app to declare its scenes. Kite now
      declares them.
    - **Vehicle and battery lifetime: a linked flight pair counted twice.** A flight recorded live
      and also imported from its log is in the logbook as a linked pair. A vehicle's flight count,
      time and distance included it twice, and so did a battery pack's count, time and energy when
      both records named the pack. The pair now counts once, with the values of its log, also when
      a pack is exported with its flights consolidated or a deleted flight's usage is consolidated
      into the pack. Totals already consolidated into a pack's baseline are not corrected. [#402]
    - **Importing a `.kflight` twice no longer doubles flights.** Only flights that came from a log
      were recognised as already present; flights recorded live were added again with every import.
      The import now also shows how many of the file's flights are done while it runs. [#401]
    - **Airspace Manager: the OpenAIP data is back.** OpenAIP removed the location query from its
      public API on 26 November 2026, and since then the overlay stayed empty. Kite now downloads
      the data per country — the one you are in and its neighbours within 50 km — and keeps it on
      the device for 7 days, so OpenAIP no longer receives your position, only the country code. The
      first load of a country takes a while; the Nearby view shows its progress, and says why nothing
      is shown when the key is rejected, OpenAIP limits the requests or there is no connection.
      **Settings → Map → Cache → Airspace Data** shows the stored data and clears it. RC airfields
      show their permitted altitude now, and setting the provider to *None* takes the data off the
      map. [#392]
    - **3D map: the follow view without an aircraft position jumped to 0° N 0° E.** With the camera on
      *Follow* before any position had arrived, dragging to tilt or pressing a zoom button sent the
      camera to the Gulf of Guinea. Both now wait for the first position; the tilt and zoom you set
      apply from then on. [#395]
    - **Flight trail: the flown track comes back when a flight is continued.** After a lost
      connection to an armed aircraft (TCP or Bluetooth out of range, a cable pulled, the app
      restarted) and **Continue on Reconnect**, the map started with an empty trail although the
      recording carried on as one flight. The same happened on arming again shortly after a
      landing, where Kite continues the same recording. The track flown so far is now drawn
      again, on the 2D and the 3D map. [#357]
    - **Relay: a UDP relay aimed at Kite's own port no longer freezes the app.** A UDP relay whose
      target was the port Kite itself receives telemetry on (for example `127.0.0.1:14550` while
      connected over UDP on 14550) fed its MAVLink output back into the link, where it was read as
      vehicle telemetry and relayed again, faster and faster, until Kite stopped responding. Such a
      relay is now refused with a message, and Kite ignores what its own relays send. The same could
      happen through a second ground station that forwards the relay's output back to Kite; a relay
      now sends at most 100 times per second, so such a ring can no longer build up. [#355]
    - **Relay: LTM and CRSF carry the altitude above home.** The LTM output wrote the GPS altitude
      (above sea level) where LTM consumers expect the altitude above home, and the CRSF output had
      no altitude above home at all. A tracker or a second Kite behind the relay showed the sea-level
      figure as the flight altitude. LTM now carries the altitude above home. CRSF follows INAV's
      current layout: the GPS frame stays above sea level, and the barometer-altitude frame carries
      the altitude above home and the vertical speed (it replaces the separate vario frame). [#339]
    - **Telemetry mode: a lost link no longer stays "connected".** When the source of a passive
      telemetry link went away — the radio's Bluetooth dropped, the TCP side closed — Kite kept
      showing "connected", and on Android the background notification and the screen hold stayed.
      The link now shows as stalled and comes back by itself like every other link; when it cannot,
      the connection ends with the question what to do with a flight that was being recorded.
      [#339] [#358] [#359]
    - **INAV missions: removing a tab kept the wrong badges.** After removing one of several
      missions, the tabs behind it lost their DB / FILE badge and showed "Modified" although
      nothing in them had changed. The badges now move with their mission, also through undo. [#339]
    - **Replay: a linked Blackbox track lost the height of a rooftop or tower start.** For a flight
      recorded over CRSF or LTM and switched to its linked Blackbox log, the track was anchored on the
      terrain at the start point instead of the log's own altitude. [#320]
    - **Map: waypoint markers could blink out for a moment** when the aircraft moved on to the next
      waypoint — seen on a tablet under load. The active waypoint is now marked in place. [#326]
    - **Missions: waypoints could not be set on a repeated copy of the world map** — with the view
      east of the date line, or panned once around the world, a new waypoint was refused and a
      dragged one jumped back. [#330]
    - **Missions: the waypoint editor was pulled away by a follow camera** — with the map following
      the aircraft, opening a waypoint's editor moved the map to the waypoint and the next position
      update took it back to the aircraft. The map now stays on the waypoint while it is selected. [#330]
    - **Replay of imported ArduPilot logs showed the wrong GPS fix type** — a plain 3D fix
      read as "3D DGPS". Logs imported from now on are right; re-import an older one to correct
      it. [#322]
    - **Logbook: a flight imported from a `.tlog` had no battery percentage**, and with a second battery
      monitor its used capacity was wrong or missing. Logs imported from now on are right. [#542]
    - **Full-width buttons were too flat** where they stood alone in a column (Set Home Here and
      Download Mission in Vehicle Control, Add Source and Add Local Source in the radar settings). [#301]
    - **Dialogs taller than the window were cut off** at the top and the bottom, with their buttons
      out of reach — on a phone, in a small window or at a high UI scale. Every dialog now stays
      inside the window and scrolls, and its buttons stay in view. [#300]
    - **3D map without a Cesium Ion token: the mission appeared 15 seconds late.** Without a token
      there is no world terrain, and every drawing of the mission waited for it: after the first
      switch to 3D, and after each change to a waypoint. The mission is now drawn at once, also
      when the terrain fails to load (invalid token, no connection to Cesium Ion). The live
      flight trail, which was not drawn at all without world terrain, is drawn as well. [#388]
    - **3D map: leaving FPV left the camera in the cockpit** — banked with the aircraft and
      looking at the horizon, and on a touch screen it could hardly be tilted or turned. The free
      camera now starts behind and above the aircraft, looking down at it. [#262]
    - **Floating video window at a UI scale above 100 %** — the snapped window landed past the
      bottom edge of the screen. [#127]
    - **INAV flash download: one unreadable log ended the import.** If one log of a `.bbl` was
      damaged, the following flights were never imported. Kite now imports the rest and shows
      which logs failed and why. [#243]
    - **UDP links: a busy local port, and several senders on one port.** When another program
      already listens on the port you target, Kite binds the same port plus 10000 instead of a
      random one, so a relay finds it again after a reconnect. Commands go to every source heard
      in the last ten seconds instead of only the last one. Contributed by dldnjsxo95.
      [#194] · [#204]
    - **PX4: take-off and land headed for 0°N 0°E, missions with unset yaw or action items did
      not upload, and integer parameters were read and written wrongly.** A geofence or
      rally save lists the parameters Kite could not write as a warning instead of failing. For ArduPilot too: mission, fence and rally transfers pass through a routing relay
      such as Mission Planner's MAVLink mirror. Contributed by dldnjsxo95. [#195] · [#205]
    - **Windows: an Xbox-class gamepad that was listed but delivered no input** is now read
      through XInput. If the sticks feel inverted after this, re-learn the mapping in the RC
      panel. This includes an Xbox controller connected over Bluetooth, which shows its axes and
      buttons after the first stick movement or button press. [#196] · [#376]
    - **macOS 13 / 14: panels, widgets and map buttons had no background blur**; they were only
      semi-transparent. macOS 15 was not affected. [#274]
    - **Chinese and Bulgarian** — the connection-status and toolbar strings that fell back to
      English are translated. [#154] · [#156]
    - **Telemetry protocol: a MAVLink downlink was recognised but not decoded.** The connection
      showed "MAVLink" and received bytes, the map and the widgets stayed empty and the link
      indicator never turned green. A one-way MAVLink stream is decoded now, also one relayed by
      another Kite. [#414]
    - **Vehicle and battery forms: a double click on Save could create the vehicle twice**, when
      the database was slow to answer; for a battery it showed a failed save although the pack
      was stored. [#389]
    - **Connecting to another autopilot system with a mission in the planner asked nothing while
      the Mission panel was closed** — the planner stayed on the old system. The question now
      shows whatever is open. [#412]
    - **Logbook: a flight's track came back to the map after a disconnect without its player**, so
      there was nothing to unload it with. A connect now ends the replay; a click on the flight
      brings it back. [#412]
    - **3D: terrain did not hide what lies behind it** when the Cesium Ion token was entered in a
      running 3D view; airspace walls showed through mountains until the next start. [#412]
    - **Coordinates with a decimal comma** — on a system with that number format the Lat / Lon
      fields of the waypoint editor and the Safe Home Manager showed `51,4812345`. They show a
      point now and take either. [#412]
    - **Traffic alerts: the ⓘ texts of the two stages quoted the default thresholds**, also after
      you had changed them. They show the values in use, in your units. [#412]
    - **Terrain Analysis: the jump leg of an ArduPilot / PX4 mission ended at the wrong waypoint**
      when a command without a position (Change Speed, a delay) stood before the jump target. A
      jump to a tag is part of the profile now, too. [#412]
    - **3D map: a Cesium Ion token that Cesium rejected left the globe black**, at every start and
      without a message. Kite asks for a valid token now and shows the map without terrain relief
      until it has one. [#420]
    - **Track export: the heights were relative to the launch point.** In Google Earth a level flight
      followed the terrain below it, and a GPX put the flight near sea level. KMZ, KML and GPX carry
      heights above mean sea level now. [#421] · [#422]
    - **Track export: the track began late after a reconnect.** In a flight continued after a lost
      link, the first seconds after each reconnect were missing from the exported track. [#441]
    - **A failed mission upload left the FC badge lit** — the plan looked in sync with the flight
      controller although the upload had broken off. The badge now goes out. [#460]
    - **Replay: the 3D track drifted off the real height** on long climbs and fast flights, and a
      vertical climb was drawn at one height. The 3D replay and Terrain Analysis use the same
      sea-level heights as the track export now. [#423]
    - **3D map: loading a flight put the camera right at the aircraft**, and changing the track colour
      moved it there again. A loaded flight is framed as a whole now, seen from the south. [#423]
    - **3D map: the live aircraft and its trail hung on the raw GPS altitude**: whole-metre steps over
      MSP, above or below the ground before take-off, the trail of an LTM or CRSF link without sea-level
      altitude far under the terrain. They follow the altitude estimate on the GPS level now. [#424]
    - **3D map: the home marker's "H" sat under the terrain**, and its dot was large and blurred. It is
      one marker on the ground now. [#424]
    - **Airspace Manager: RC fields were missing on the 3D map**, whatever their 3D switch said. They
      show there now, within the airfield range, with the badge of the 2D map. [#426]
    - **Smaller display fixes** — "INAV INAV …" as the firmware of a Blackbox flight; the value
      column of the vehicle and battery sheets starting at a different position in every section;
      a relay row breaking into two lines; "Start Corner" in the pattern generator untranslated.
      [#412]
    - **ArduPilot: a library mission was not recognised after it came back from the aircraft.** ArduPilot
      stores only part of a mission item, so a download differed from what was uploaded and lost its
      **DB** tag. Kite now compares the form the firmware stores; the library is updated once at start. [#473]
    - **ArduPilot: the waypoint editor offered fields the firmware throws away** — a radius on a timed
      loiter, a hold time on a plane's waypoint, yaw on waypoints and take-off. It shows what ArduPilot
      keeps for the selected vehicle type, and a timed loiter has a direction instead. PX4 is unchanged. [#473]
    - **ArduPilot / PX4: Save to library while a download finishes** — when a mission download ended with the
      save dialog still open, the saved entry stayed linked to the downloaded mission and the next save offered to overwrite it. [#477]
    - **ArduPilot / PX4: the replay of a recorded flight never showed its active waypoint** — a flight recorded
      over MAVLink stored no waypoint number, so there was nothing to highlight. New recordings carry it. [#479]
    - **PX4: a library mission was not recognised when it came back from the aircraft** — it lost its library
      tag with the first download after an upload, and a flight was not linked to it. [#481]
    - **PX4: "Set Servo" in a mission** — PX4 has no such mission command and refused the whole upload. It is
      no longer offered for PX4. [#481]
    - **PX4: a mission with RTL or "Landing Sequence Start" could not be uploaded** — PX4 refused the whole
      mission. "Set Home" is no longer offered for PX4: it cannot work there as a mission item. [#483]
    - **PX4 1.18: a mission with a pass radius or a take-off pitch was refused** — PX4 1.18 rejects an upload
      with a value in a field it does not use. Kite sends those fields empty to PX4 now. [#485]
    - **ArduPilot: moving a waypoint separated it from its jump tag.** After ▲ / ▼ or a drag in the list, a
      jump to that tag skipped it or went to another waypoint. A tag stays in front of its waypoint now. [#502]

    **Removed**

    - **Video window (detach)** — the old detached window was the browser's Picture-in-Picture and
      only existed on Windows. The detached video window replaces it. [#129]
    - **Raw Telemetry widget** — replaced by the **≡ Raw** view. [#101]
    - **`blackbox_decode` download** — no longer needed for INAV Blackbox imports. [#234]
    - **Linux AppImage** — Linux comes as `.deb`, `.rpm` and the portable ZIP, each for x64 and
      arm64. The AppImage could not play video and showed an empty window on Ubuntu 26.04. [#340]

??? note "1.0 — Initial release · Live"

    The first stable release of **Kite Ground Control**: a cross-platform ground station for
    **INAV**, **ArduPilot** and **PX4** — live telemetry over serial, Bluetooth and network links,
    mission planning on 2D and 3D maps, safety subsystems (safe homes, geozones, geofence), a full
    flight logbook with replay, FPV video, radar / airspace awareness and telemetry relaying.

    Everything this version contains is covered by the regular documentation — start with the
    [quick tour](getting-started/quick-tour.md) or the [GitHub release](https://github.com/b14ckyy/Kite-GC/releases).

    ---

    **1.0.3**{ .kite-patch } *unreleased*{ .kite-badge }

    **Removed**

    - **Airspace Manager: the aeronautical overlay from OpenAIP.** OpenAIP removed the location query
      from its public API on 26 November 2026. Since then every Kite version got no airspaces,
      obstacles, airports or RC airfields, with or without a valid key. In 1.0.3 the provider setting
      is locked to *None* and no request is sent any more; a stored API key is kept. The overlay
      returns with Kite 2.0, which loads the data in a different way. Geozones, geofence and rally
      points are not affected.

    **Fixed**

    - **Diagnostics log: a stream URL with user name and password was written in full.** A video
      source such as `rtsp://user:password@camera/…` appeared like that in the log file, also in
      a log sent in for support. The log now shows `rtsp://***@camera/…`. Logs written before
      this still hold the credentials. [#413]
    - **Relay: the CRSF output's heading stopped at 188°** for every heading from there round to north.
      It turns through the full circle now. [#425]
    - **Telemetry protocol: an LTM downlink could stay without data.** At full RSSI, with the aircraft
      parked at certain attitudes or positions, Kite did not recognise the stream for minutes or not
      at all. LTM and CRSF are recognised from their first frames now. [#428]
    - **Logbook: a flight imported from a `.tlog` replayed with the pitch reversed**, nose down in a climb.
      Flights imported before this keep it: delete them and import the file again. [#540]
    - **Portable copy: RC control profiles went into the user profile.** A portable copy kept its
      controller profiles in `Documents/KiteGC/HID-Profiles` instead of its own `data/` folder. They
      now live in `data/HID-Profiles` beside the executable. Profiles you already have are not
      moved: copy the files from the old folder into the new one. [#404]
    - **Terrain Analysis: an ArduPilot take-off without coordinates.** The profile ran from 0° / 0°
      to the first waypoint, and Kite downloaded the terrain data along that way. With a home
      position it now starts there, where the map shows the take-off. [#448]
    - **`.waypoints` files and Mission Planner.** Kite read the file's home line as waypoint 1 and wrote
      none itself, so Mission Planner took the first item, usually the take-off, as home. Both are fixed. [#463]
    - **ArduPilot / PX4 mission distance.** A take-off without coordinates added a leg from 0° / 0°, and
      VTOL, spline, loiter-to-altitude and payload items were left out, also in the library preview. [#468]
    - **PX4: the active waypoint was one behind.** The mode widget and the highlight on the map showed the
      waypoint before the one the aircraft was flying to. PX4 counts its mission items from 0. [#480]
    - **PX4: "Set WP" and "Restart Mission" did nothing.** PX4 does not take the command Kite sent for them.
      It gets the matching message now. [#480]
    - **INAV: "Clear & Switch" at a flight-stack switch did not clear for good.** The next waypoint you
      added brought the cleared mission back. [#501]
    - **3D map: a double-clicked object could not be left again, and the view could crash.** A double
      click on an aircraft, a traffic contact or a marker makes the 3D camera follow it. The camera
      button did not end that, so the follow, orbit and FPV views fought it: FPV showed a black
      screen, and zooming afterwards stopped the 3D view with "normalized result is not a number".
      Now a single click anywhere else ends it and the camera flies back to where it was before.
      The camera button also gives the camera back, staying where it is (press it again for the
      follow view). In the follow, orbit and FPV views a double click does nothing. The camera is
      also released when a mission is framed, the view jumps to the aircraft on connect, or a
      followed traffic contact disappears.
    - **INAV missions: a JUMP showed the wrong target number.** INAV counts JUMP, RTH and SET_HEAD
      entries as list positions of their own, and Kite showed that position as if it were the waypoint
      number. With such an entry before the target, a jump entered as "to WP 5" pointed at WP 4; the
      line on the map and the flight controller followed the stored position, only the number was off.
      The editor, the map label, the waypoint list and the detail box now use the waypoint numbers
      shown on the map. A jump also stays on its target when a waypoint is inserted or removed before
      it, and a jump whose target is removed moves to the nearest waypoint it can jump to. Stored
      missions and `.mission` files are unchanged; check the jump targets of missions
      planned with an older version.
    - **INAV missions: an AGL waypoint without terrain data was flown as relative to home.** INAV stores
      altitudes relative to home or above sea level only, so Kite converts AGL waypoints with the terrain
      elevation before an upload or a `.mission` export. When terrain data for a waypoint was missing
      (offline, and the area never loaded before), the waypoint went out with its AGL number unconverted
      — 30 m above ground on a hill 50 m above home became 30 m above home. Upload and export now
      refuse and name the waypoint; nothing is written to the flight controller or the file. The
      altitude-mode switch in the waypoint editor had the same gap and now leaves the waypoint unchanged
      when it cannot convert.
    - **INAV missions: switching mission tabs changed the mission.** Switching to another mission tab,
      or removing one, silently turned fly-by-home waypoints into normal waypoints and AGL altitudes
      into relative or sea-level ones with the same number. Missions now keep their waypoints as they are.
    - **INAV missions: a fly-by-home waypoint split the mission.** Kite treated fly-by-home as the end
      of a mission: a download split the mission in two there, and an upload dropped the flag inside a
      mission. Fly-by-home is an ordinary waypoint now, as it is in INAV.
    - **INAV missions: moving a waypoint left its modifiers behind.** The up / down buttons in the
      waypoint editor moved the waypoint alone and left its Jump, RTH, Set Heading and fly-by-home
      entries where they were — a waypoint moved below its RTH could not be edited any more. A waypoint
      now moves together with them, Jump targets follow, and a waypoint cannot be moved behind an RTH.
      Also fixed: after two quick changes an edit could apply to the neighbouring waypoint as well.
    - **INAV missions: wrong waypoint count after an upload.** The message after an upload or an EEPROM
      save named the count of the open tab although all missions are uploaded, and "Total" below the
      list did not update.
    - **INAV missions: the RTH line on the map ended at waypoint 1.** The dashed line of an RTH entry
      now runs to the home reference (the "L" marker, or the home position of the connected flight
      controller) on the 2D and the 3D map; without a home reference no line is drawn. The map label
      of an RTH without landing reads "RTH" instead of "RTH Hover".
    - **Replay: the legend of the altitude and speed track colours ignored the unit settings.** It
      always showed metres and m/s; it now uses the altitude and speed units set under Settings →
      Interface, like the rest of the display.
    - **Logbook: imported INAV Blackbox logs had the wrong time of day.** The start time in a Blackbox
      log already carries its UTC offset, but Kite shifted it once more by the time zone of the flight
      location. A flight at 14:32 in California was listed at 22:32, and the 3D replay showed a night
      sky. New imports get the right time. Flights imported before keep their wrong time, and
      importing the same log again adds a second entry instead of reporting a duplicate. To correct
      one, delete the old entry first (use *Export Blackbox* on it if you no longer have the file;
      its notes and links are not carried over), then import the log again.
    - **Mission Manager: every QGroundControl plan was imported as ArduPilot.** With a PX4 vehicle
      connected such a plan could not be loaded to the map, and the library stored the wrong system. The
      plan's own firmware type decides now.
    - **ArduPilot: the GPS widget flickered between 0/0 and "NO FIX" without a satellite fix.** A
      position message without a fix was taken as a 3D fix at latitude 0, longitude 0, about once a
      second. The fix type the receiver reports is used now.
    - **ArduPilot QuadPlane: detected at random.** From one connect to the next, Vehicle Control came
      up with or without the takeoff altitude and the VTOL transition buttons, and the map showed the
      plane airframe. A QuadPlane is now detected on every connect and shown as VTOL. The EKF label in
      the header could be missing for the same reason, and a passive LTM / CRSF link could have its
      relative altitude treated as sea-level altitude for the session.
    - **3D map: the follow camera spun a full turn when the heading passed north.** In a right-hand
      loiter this happened on every lap from the second one on.
    - **Logbook: `.tlog` files from Mission Planner and QGroundControl imported with wrong times or cut
      short.** A message Kite could not read shifted the timestamps of the records after it, could
      swallow records, and could end the import silently with the rest of the flight missing. Records
      are now cut by their length, and the import resumes after a damaged stretch. Logs recorded by
      Kite itself were not affected.
    - **RC control: a second controller took over when the one in use disappeared.** With two
      controllers connected, losing the one that had control let the other continue with the same
      mapping. Control now ends with its input device. *Take control* is also disabled while no input
      device is selected — before, it sent the last values of a device that was gone.
    - **Radio telemetry (CRSF): no vertical speed and no Live AGL with newer flight controller
      firmware.** INAV 10 with its new CRSF layout, ArduPilot and PX4 send the vertical speed inside the
      barometer frame and the sea-level altitude in the GPS frame. Kite read the vertical speed from the
      older vario frame only and took the GPS altitude as relative to the arming point, which left Live
      AGL and the 3D altitude without a reference. Both forms of the barometer frame are read now, and
      a link whose altitude matches the terrain when the vehicle arms is treated as sea-level altitude.
    - **Radar: the adsb.lol online source showed an error for most of the day.** adsb.lol now allows 500
      requests per day and address, which the default poll rate uses up in about 40 minutes. It is no
      longer a built-in source; **adsb.fi** remains. When a provider answers that its rate limit is
      reached and says how long to wait, Kite pauses that feed until then instead of asking again every
      minute. If you had adsb.fi switched off and used adsb.lol only, switch adsb.fi back on (Radar
      panel → Online sources).
    - **"Disconnect while recording" and recovery dialogs: button labels wrapped.** On macOS the buttons
      did not fit, shrank and broke their labels over two lines at different heights. The dialog now
      takes the width its buttons need.
    - **ArduPilot Rover / Boat: "Set Reverse" was uploaded as a waypoint at 0°/0°** — Kite used a command
      id that does not exist. It is `DO_SET_REVERSE` now, also for missions saved with the old id. [#474]
    - **ArduPilot / PX4: a mission command Kite does not know went out as a waypoint** — for example one of
      a newer firmware in a file from another ground station. The upload is refused now and names the item. [#474]

    ---

    **1.0.2**{ .kite-patch } *2026-11-15*{ .kite-badge }

    **Fixed**

    - **ArduPilot / PX4 mission editor: waypoint popup under the side panel.** Selecting a waypoint
      near the left edge of the map moved it under the mission panel instead of into view, and the
      map kept shifting while you edited values. The editor now centres the waypoint in the visible
      map area, the way the INAV tab already did.
    - **ArduPilot / PX4 mission editor: edit mode stayed on after you left the Mission tab.**
      Switching to another tab or closing the side panel left the editor active — the thick edit
      lines stayed, and every click on the map kept adding waypoints until you pressed *Edit*
      again. Leaving the Mission tab now ends edit mode, as it always did for INAV missions.
    - **MAVLink (ArduPilot / PX4): losing the connection could leave the app stuck on "connected".**
      When the link was really gone — a serial cable unplugged, a socket closed — the status bar
      stayed on "connected" until you clicked Disconnect, and a flight that was being recorded
      never offered the "Device connection lost" recovery prompt (Discard / Save / Continue on
      reconnect). Both now work the way they already do on INAV/MSP.
    - **MAVLink (ArduPilot / PX4): a silent vehicle still showed as a healthy connection.** If the
      aircraft stopped sending data while the link itself stayed open — a radio dropout, for example —
      the status bar kept showing a normal connection instead of "Reconnecting…". It now switches to
      "Reconnecting…" a few seconds after the vehicle goes quiet, and back once data resumes.
    - **Network (UDP) links on Windows could drop unexpectedly.** If the other side of a UDP
      connection closed its socket, Windows reported this as a connection error on the next receive
      and Kite disconnected the whole link, even though the other side might come back on its own.
      The link now stays up and shows "Reconnecting…" instead.
    - **Terrain radar and Live AGL: a blank strip along every terrain-tile edge.** The elevation
      sampler refused the last row and column of each 1° Copernicus tile, so a roughly 30 m wide
      strip along every full degree of latitude and longitude reported no terrain. In the terrain
      radar that strip stayed unpainted, which reads as "terrain far below" rather than "unknown";
      Live AGL and the terrain analysis showed a gap. The sampler now covers the whole tile.
    - **"Unfinished recording found": Save Incomplete and Continue on Reconnect always failed.** After a
      crash or a forced close mid-flight the prompt appeared on the next start, but both ways of keeping
      the recording ended in an error ("no such table: flights") and the temp log stayed where it was;
      only Discard worked. Both actions now recover the flight again. Not affected: the "Device
      connection lost" prompt shown while the app is still running.
    - **A failed geofence, rally or geozone save is now reported.** When writing the fence, the rally
      points (ArduPilot / PX4) or the geozones (INAV) to the flight controller failed — a link hiccup,
      a timeout, an item the FC refused — nothing was shown and the Save button simply came back,
      while what the vehicle actually held might not have matched the panel. The panel now shows the
      error under the Save button.
    - **Two Cancel buttons in a confirmation dialog.** Deleting a vehicle and the survey generator's
      "waypoint limit exceeded" question showed *Cancel* twice. Each dialog now has one.
    - **Relay and GPS fix state: one fix scale for every link.** Passive links (LTM, CRSF, SmartPort)
      reported the fix on a different scale than MSP and MAVLink, so the Relay re-encoded an INAV or
      ArduPilot 3D fix as 2D on its LTM and MAVLink outputs and as "no fix" on SmartPort, the map's
      automatic jump to the aircraft on its first fix never happened on an INAV link (and only with an
      RTK fix on ArduPilot/PX4), and the GPS widget coloured a plain 3D fix amber and labelled a passive
      2D fix "3D". All links now use 0 none / 1 2D / 2 3D / 3 DGPS-RTK, and the Relay maps it correctly
      for every output. One visible consequence on passive links: a 2D fix now counts as "no 3D fix"
      everywhere, the same as on MSP and MAVLink — no home is set for that flight until the fix is 3D,
      and ADS-B conflict alerts and the radar distance reference wait for it. Also fixed on the way: the
      2D map no longer jumps to the aircraft when you framed a mission in the meantime, and the
      FormationFlight radar answer reports the fix on INAV's scale.
    - **Your location is no longer taken from the aircraft.** The first 3D fix of a connection was
      stored as your own position and, in the GCS modes without an OS fix, moved the GCS marker to the
      aircraft — on a reconnect in flight, to an airborne aircraft. Now, while your own position is
      unknown, the aircraft's home position stands in for the GCS location; a manually set GCS
      position and a live OS position keep precedence.
    - **ArduPilot flight-log import with two GPS receivers: zig-zag track.** Logs (.bin) from an
      aircraft with a second GPS receiver were imported with the positions of both receivers mixed
      into one track, so the track was jagged and the HDOP, satellite count and raw GPS altitude
      jumped back and forth during replay. The import now follows the receiver the flight controller
      was actually using, and switches with it if the autopilot changed receivers mid-flight.
    - **`.tlog` import: a log that carries several vehicles is no longer mixed into one flight.** When
      a MAVLink log held frames of more than one aircraft on the same link, their positions and
      attitudes ended up interleaved in a single track. The import now follows the first autopilot it
      sees and skips the others.
    - **A flight that could not be saved was dropped without a word.** If saving a recorded flight
      failed — the database busy with a long import, a full disk — the post-flight summary simply
      closed: no error, no logbook entry, and the notes and battery serials you had entered were
      gone. The recording itself was still on disk, but the next *Discard Recording* in the same
      session deleted it. Now Kite shows the error and offers **Retry**; if you cancel, the recording
      is kept and offered again at the next start. The same holds for *Save* in the "connection lost"
      and "unfinished recording" prompts. The automatic save when you arm again keeps the recording
      the same way, without a message, and offers it at the next start.
    - **ArduSub: the control panel sent ArduRover's mode numbers.** On a Sub the mode buttons meant
      something else to the vehicle: *Steering* switched to **Auto and started the mission**, *Manual*
      switched to Stabilize, and Auto, Loiter, SmartRTL and the Guided toggle were refused. The
      panel now offers ArduSub's own modes: Guided, Auto, PosHold, Circle and Surface, and with an
      RC source Stabilize, Acro, Depth Hold, Manual and Surftrak. Clicking a target on the map
      ("Fly Here") stays unavailable on a Sub.
    - **ArduRover, Boat and ArduSub: wrong flight-mode names.** Their modes were read with ArduCopter's
      table, so a rover in Hold showed as "Guided", one in Guided as "AutoTune", a Sub in Manual as
      "Avoid ADSB" — in the mode widget, the track colours, recordings and imported logs. Each vehicle
      type is now read with its own table, and ArduCopter's Turtle and ArduPlane's Autoland and
      Initialising have names instead of a raw number. Flights recorded or imported before this
      fix keep the names they were stored with.
    - **ArduRover / Boat: Hold was missing from the mode buttons.** It is offered now.
    - **Pressing F5 while connected left Kite connected with no way to disconnect.** F5 (or
      Ctrl+R) reloaded the user interface only. The connection to the flight controller stayed
      open in the background, but the status bar showed "disconnected" and the Connect button
      could no longer reach it — only quitting Kite helped. The reload keys no longer do anything,
      and should the interface ever restart on its own while connected, Connect now offers to
      close the leftover connection and connect again.
    - **The dark map showed "API KEY REQUIRED" instead of the map.** The provider of *CartoDB Dark
      Matter* now demands an API key for every tile. The dark map is **ESRI Dark Gray** instead;
      if you had the CartoDB map selected, Kite switches to it by itself. Its tiles end at zoom
      level 16 — zoomed in further, Kite enlarges them.
    - **QuadPlane: QHover was offered without an RC source.** QHover only holds the altitude; the
      pilot holds the position. It is now behind *Show all modes* and locked without an RC source,
      like the other stick-flown modes.
    - **macOS: a lost network (TCP) connection filled the log file without end.** When the Mac itself
      dropped a TCP connection to an ArduPilot / PX4 vehicle — a network change, for example — Kite
      did not notice the loss: the status bar stayed on "connected", and the diagnostic log grew by
      the same error line many thousand times a second, to several gigabytes within minutes. Kite now
      treats this as the lost connection it is and disconnects, with the "Device connection lost"
      prompt for a running recording. On every system, a read error that keeps repeating is written
      to the log once every few seconds instead of every time.
    - **Linux: bright lines along the map tile edges, and a very slow map.** After a system update
      to WebKitGTK 2.54 the 2D map showed a thin bright grid, one line at every tile border, with
      every map provider and at any display scaling — and moving the map dropped to a few frames
      per second, worst with video running. The tiles are drawn without those lines again, and
      the map moves as smoothly as before. One thing remains on these systems and is not Kite's to
      fix: after each zoom step the map shows the previous zoom level for a single frame. That is a
      fault in WebKitGTK 2.54 itself (WebKit bug 321993), corrected by its developers; it goes away
      with a later system update.
    - **Update check with *Include pre-releases*: a beta or release candidate could go unannounced.**
      Kite compared itself against whichever release GitHub listed first, which is not always the
      highest version: a patch release published after a beta of the next version hid that beta.
      Kite now picks the highest version from the list itself.
    ---

    **1.0.1**{ .kite-patch } *2026-09-13*{ .kite-badge }

    **Added**

    - **Community link in About.** The About dialog links to the Kite Discord
      (https://discord.gg/3FM7EWhkg9) next to the source repository. [#163]
    - **Privacy policy in About.** The About dialog links to the published privacy policy, so it
      is reachable from inside the app. [#160]

    **Fixed**

    - **The 3D live view stuttered more the longer a flight went on.** The live trail was rebuilt
      on every frame, so its cost grew with the length of the track, and the hidden 2D map kept
      re-centring and drawing the aircraft underneath. Both now cost the same on every frame. [#140]
    - **"Incomplete recording found" came back on every start.** When unfinished temp logs had piled
      up (the app killed mid-recording, for example by the operating system), the prompt offered them
      one per launch and Discard removed only that one. Discard now clears every leftover, and a
      recording in progress is never touched. [#145]
    - **HDOP on INAV showed the wrong figure.** The GPS tile read the position-error field instead
      of HDOP, because the first field of INAV's GPS statistics message is 16 bits and Kite decoded
      it as 32. The recorder stored the same two values one field out. [#143]
    - **"Fly Here" opened with an empty radius field** on fixed wing, which reads as "no radius"
      while the vehicle would in fact use its configured one. The field now shows the aircraft's own
      loiter radius. Leave it alone and the aircraft keeps using that setting, turn direction
      included; type a value and yours wins. [#143]
    - **The radius stepper was clipped** by the edge of the "Fly Here" popup, so its "+" button
      could not be reached. [#143]
    - **A saved Telemetry connection came back as MSP.** Restoring the last-used protocol mapped
      everything that was not MAVLink onto MSP, so the passive Telemetry choice was silently
      rewritten. [#143]
    - **Bulgarian translation corrected** — 26 strings, contributed by teodoryantcheff. [#141]
    - **Markers and pop-ups turned with the map in heading-up mode.** Waypoint markers, labels,
      the "Fly Here" pop-up and the waypoint editor rotated together with the map tiles, so they
      were unreadable while the map followed the aircraft's heading. They now stay bound to their
      position but upright; the aircraft symbol and radar contacts keep pointing along their
      track. [#168]
    - **The 3D view was stuck in daylight.** Since 1.0.0 the globe and the sky ignored the real
      sun: the terrain stayed bright and the sky blue wherever you looked and at any time of day,
      and a replay's flight time changed nothing either. The lighting that keeps the aircraft model
      readable had taken over the whole scene's light. The model keeps its own lighting; the globe,
      the sky and the day/night line follow the real sun again. [#175]

[#16]: https://github.com/b14ckyy/Kite-GC/pull/16
[#48]: https://github.com/b14ckyy/Kite-GC/pull/48
[#79]: https://github.com/b14ckyy/Kite-GC/pull/79
[#82]: https://github.com/b14ckyy/Kite-GC/pull/82
[#85]: https://github.com/b14ckyy/Kite-GC/pull/85
[#88]: https://github.com/b14ckyy/Kite-GC/pull/88
[#89]: https://github.com/b14ckyy/Kite-GC/pull/89
[#90]: https://github.com/b14ckyy/Kite-GC/pull/90
[#96]: https://github.com/b14ckyy/Kite-GC/pull/96
[#97]: https://github.com/b14ckyy/Kite-GC/pull/97
[#99]: https://github.com/b14ckyy/Kite-GC/pull/99
[#100]: https://github.com/b14ckyy/Kite-GC/pull/100
[#101]: https://github.com/b14ckyy/Kite-GC/pull/101
[#102]: https://github.com/b14ckyy/Kite-GC/pull/102
[#105]: https://github.com/b14ckyy/Kite-GC/pull/105
[#111]: https://github.com/b14ckyy/Kite-GC/pull/111
[#123]: https://github.com/b14ckyy/Kite-GC/pull/123
[#126]: https://github.com/b14ckyy/Kite-GC/pull/126
[#221]: https://github.com/b14ckyy/Kite-GC/pull/221
[#127]: https://github.com/b14ckyy/Kite-GC/pull/127
[#129]: https://github.com/b14ckyy/Kite-GC/pull/129
[#130]: https://github.com/b14ckyy/Kite-GC/pull/130
[#132]: https://github.com/b14ckyy/Kite-GC/pull/132
[#135]: https://github.com/b14ckyy/Kite-GC/pull/135
[#140]: https://github.com/b14ckyy/Kite-GC/pull/140
[#141]: https://github.com/b14ckyy/Kite-GC/pull/141
[#222]: https://github.com/b14ckyy/Kite-GC/pull/222
[#225]: https://github.com/b14ckyy/Kite-GC/pull/225
[#228]: https://github.com/b14ckyy/Kite-GC/pull/228
[#232]: https://github.com/b14ckyy/Kite-GC/pull/232
[#234]: https://github.com/b14ckyy/Kite-GC/pull/234
[#237]: https://github.com/b14ckyy/Kite-GC/pull/237
[#242]: https://github.com/b14ckyy/Kite-GC/pull/242
[#243]: https://github.com/b14ckyy/Kite-GC/pull/243
[#246]: https://github.com/b14ckyy/Kite-GC/pull/246
[#249]: https://github.com/b14ckyy/Kite-GC/pull/249
[#250]: https://github.com/b14ckyy/Kite-GC/pull/250
[#253]: https://github.com/b14ckyy/Kite-GC/pull/253
[#255]: https://github.com/b14ckyy/Kite-GC/pull/255
[#258]: https://github.com/b14ckyy/Kite-GC/pull/258
[#261]: https://github.com/b14ckyy/Kite-GC/pull/261
[#262]: https://github.com/b14ckyy/Kite-GC/pull/262
[#263]: https://github.com/b14ckyy/Kite-GC/pull/263
[#265]: https://github.com/b14ckyy/Kite-GC/pull/265
[#271]: https://github.com/b14ckyy/Kite-GC/pull/271
[#274]: https://github.com/b14ckyy/Kite-GC/pull/274
[#285]: https://github.com/b14ckyy/Kite-GC/pull/285
[#288]: https://github.com/b14ckyy/Kite-GC/pull/288
[#292]: https://github.com/b14ckyy/Kite-GC/pull/292
[#259]: https://github.com/b14ckyy/Kite-GC/pull/259
[#143]: https://github.com/b14ckyy/Kite-GC/pull/143
[#145]: https://github.com/b14ckyy/Kite-GC/pull/145
[#151]: https://github.com/b14ckyy/Kite-GC/pull/151
[#152]: https://github.com/b14ckyy/Kite-GC/pull/152
[#154]: https://github.com/b14ckyy/Kite-GC/pull/154
[#156]: https://github.com/b14ckyy/Kite-GC/pull/156
[#157]: https://github.com/b14ckyy/Kite-GC/pull/157
[#160]: https://github.com/b14ckyy/Kite-GC/pull/160
[#162]: https://github.com/b14ckyy/Kite-GC/pull/162
[#163]: https://github.com/b14ckyy/Kite-GC/pull/163
[#168]: https://github.com/b14ckyy/Kite-GC/issues/168
[#173]: https://github.com/b14ckyy/Kite-GC/pull/173
[#174]: https://github.com/b14ckyy/Kite-GC/pull/174
[#175]: https://github.com/b14ckyy/Kite-GC/pull/175
[#186]: https://github.com/b14ckyy/Kite-GC/pull/186
[#189]: https://github.com/b14ckyy/Kite-GC/pull/189
[#191]: https://github.com/b14ckyy/Kite-GC/pull/191
[#193]: https://github.com/b14ckyy/Kite-GC/pull/193
[#196]: https://github.com/b14ckyy/Kite-GC/pull/196
[#202]: https://github.com/b14ckyy/Kite-GC/pull/202
[#194]: https://github.com/b14ckyy/Kite-GC/pull/194
[#204]: https://github.com/b14ckyy/Kite-GC/pull/204
[#195]: https://github.com/b14ckyy/Kite-GC/pull/195
[#205]: https://github.com/b14ckyy/Kite-GC/pull/205
[#376]: https://github.com/b14ckyy/Kite-GC/pull/376
[#297]: https://github.com/b14ckyy/Kite-GC/pull/297
[#298]: https://github.com/b14ckyy/Kite-GC/pull/298
[#299]: https://github.com/b14ckyy/Kite-GC/pull/299
[#300]: https://github.com/b14ckyy/Kite-GC/pull/300
[#301]: https://github.com/b14ckyy/Kite-GC/pull/301
[#305]: https://github.com/b14ckyy/Kite-GC/pull/305
[#308]: https://github.com/b14ckyy/Kite-GC/pull/308
[#309]: https://github.com/b14ckyy/Kite-GC/pull/309
[#313]: https://github.com/b14ckyy/Kite-GC/pull/313
[#314]: https://github.com/b14ckyy/Kite-GC/pull/314
[#315]: https://github.com/b14ckyy/Kite-GC/pull/315
[#316]: https://github.com/b14ckyy/Kite-GC/pull/316
[#317]: https://github.com/b14ckyy/Kite-GC/pull/317
[#318]: https://github.com/b14ckyy/Kite-GC/pull/318
[#319]: https://github.com/b14ckyy/Kite-GC/pull/319
[#320]: https://github.com/b14ckyy/Kite-GC/pull/320
[#322]: https://github.com/b14ckyy/Kite-GC/pull/322
[#325]: https://github.com/b14ckyy/Kite-GC/pull/325
[#326]: https://github.com/b14ckyy/Kite-GC/pull/326
[#330]: https://github.com/b14ckyy/Kite-GC/pull/330
[#331]: https://github.com/b14ckyy/Kite-GC/pull/331
[#332]: https://github.com/b14ckyy/Kite-GC/pull/332
[#333]: https://github.com/b14ckyy/Kite-GC/pull/333
[#337]: https://github.com/b14ckyy/Kite-GC/pull/337
[#338]: https://github.com/b14ckyy/Kite-GC/pull/338
[#339]: https://github.com/b14ckyy/Kite-GC/pull/339
[#340]: https://github.com/b14ckyy/Kite-GC/pull/340
[#343]: https://github.com/b14ckyy/Kite-GC/pull/343
[#344]: https://github.com/b14ckyy/Kite-GC/pull/344
[#346]: https://github.com/b14ckyy/Kite-GC/pull/346
[#348]: https://github.com/b14ckyy/Kite-GC/pull/348
[#355]: https://github.com/b14ckyy/Kite-GC/pull/355
[#357]: https://github.com/b14ckyy/Kite-GC/pull/357
[#358]: https://github.com/b14ckyy/Kite-GC/pull/358
[#359]: https://github.com/b14ckyy/Kite-GC/pull/359
[#386]: https://github.com/b14ckyy/Kite-GC/pull/386
[#387]: https://github.com/b14ckyy/Kite-GC/pull/387
[#388]: https://github.com/b14ckyy/Kite-GC/pull/388
[#389]: https://github.com/b14ckyy/Kite-GC/pull/389
[#390]: https://github.com/b14ckyy/Kite-GC/pull/390
[#392]: https://github.com/b14ckyy/Kite-GC/pull/392
[#395]: https://github.com/b14ckyy/Kite-GC/pull/395
[#396]: https://github.com/b14ckyy/Kite-GC/pull/396
[#398]: https://github.com/b14ckyy/Kite-GC/pull/398
[#399]: https://github.com/b14ckyy/Kite-GC/pull/399
[#400]: https://github.com/b14ckyy/Kite-GC/pull/400
[#401]: https://github.com/b14ckyy/Kite-GC/pull/401
[#402]: https://github.com/b14ckyy/Kite-GC/pull/402
[#404]: https://github.com/b14ckyy/Kite-GC/pull/404
[#405]: https://github.com/b14ckyy/Kite-GC/pull/405
[#407]: https://github.com/b14ckyy/Kite-GC/pull/407
[#408]: https://github.com/b14ckyy/Kite-GC/pull/408
[#409]: https://github.com/b14ckyy/Kite-GC/pull/409
[#412]: https://github.com/b14ckyy/Kite-GC/pull/412
[#413]: https://github.com/b14ckyy/Kite-GC/pull/413
[#414]: https://github.com/b14ckyy/Kite-GC/pull/414
[#420]: https://github.com/b14ckyy/Kite-GC/pull/420
[#421]: https://github.com/b14ckyy/Kite-GC/pull/421
[#422]: https://github.com/b14ckyy/Kite-GC/pull/422
[#423]: https://github.com/b14ckyy/Kite-GC/pull/423
[#424]: https://github.com/b14ckyy/Kite-GC/pull/424
[#425]: https://github.com/b14ckyy/Kite-GC/pull/425
[#426]: https://github.com/b14ckyy/Kite-GC/pull/426
[#428]: https://github.com/b14ckyy/Kite-GC/pull/428
[#432]: https://github.com/b14ckyy/Kite-GC/pull/432
[#441]: https://github.com/b14ckyy/Kite-GC/pull/441
[#444]: https://github.com/b14ckyy/Kite-GC/pull/444
[#448]: https://github.com/b14ckyy/Kite-GC/pull/448
[#463]: https://github.com/b14ckyy/Kite-GC/pull/463
[#449]: https://github.com/b14ckyy/Kite-GC/pull/449
[#452]: https://github.com/b14ckyy/Kite-GC/pull/452
[#460]: https://github.com/b14ckyy/Kite-GC/pull/460
[#468]: https://github.com/b14ckyy/Kite-GC/pull/468
[#473]: https://github.com/b14ckyy/Kite-GC/pull/473
[#474]: https://github.com/b14ckyy/Kite-GC/pull/474
[#477]: https://github.com/b14ckyy/Kite-GC/pull/477
[#479]: https://github.com/b14ckyy/Kite-GC/pull/479
[#480]: https://github.com/b14ckyy/Kite-GC/pull/480
[#481]: https://github.com/b14ckyy/Kite-GC/pull/481
[#483]: https://github.com/b14ckyy/Kite-GC/pull/483
[#485]: https://github.com/b14ckyy/Kite-GC/pull/485
[#488]: https://github.com/b14ckyy/Kite-GC/pull/488
[#489]: https://github.com/b14ckyy/Kite-GC/pull/489
[#491]: https://github.com/b14ckyy/Kite-GC/pull/491
[#493]: https://github.com/b14ckyy/Kite-GC/pull/493
[#495]: https://github.com/b14ckyy/Kite-GC/pull/495
[#497]: https://github.com/b14ckyy/Kite-GC/pull/497
[#500]: https://github.com/b14ckyy/Kite-GC/pull/500
[#502]: https://github.com/b14ckyy/Kite-GC/pull/502
[#501]: https://github.com/b14ckyy/Kite-GC/pull/501
[#503]: https://github.com/b14ckyy/Kite-GC/pull/503
[#504]: https://github.com/b14ckyy/Kite-GC/pull/504
[#506]: https://github.com/b14ckyy/Kite-GC/pull/506
[#509]: https://github.com/b14ckyy/Kite-GC/pull/509
[#512]: https://github.com/b14ckyy/Kite-GC/pull/512
[#513]: https://github.com/b14ckyy/Kite-GC/pull/513
[#514]: https://github.com/b14ckyy/Kite-GC/pull/514
[#515]: https://github.com/b14ckyy/Kite-GC/pull/515
[#517]: https://github.com/b14ckyy/Kite-GC/pull/517
[#519]: https://github.com/b14ckyy/Kite-GC/pull/519
[#522]: https://github.com/b14ckyy/Kite-GC/pull/522
[#523]: https://github.com/b14ckyy/Kite-GC/pull/523
[#525]: https://github.com/b14ckyy/Kite-GC/pull/525
[#526]: https://github.com/b14ckyy/Kite-GC/pull/526
[#527]: https://github.com/b14ckyy/Kite-GC/pull/527
[#528]: https://github.com/b14ckyy/Kite-GC/pull/528
[#530]: https://github.com/b14ckyy/Kite-GC/pull/530
[#531]: https://github.com/b14ckyy/Kite-GC/pull/531
[#532]: https://github.com/b14ckyy/Kite-GC/pull/532
[#533]: https://github.com/b14ckyy/Kite-GC/pull/533
[#534]: https://github.com/b14ckyy/Kite-GC/pull/534
[#535]: https://github.com/b14ckyy/Kite-GC/pull/535
[#538]: https://github.com/b14ckyy/Kite-GC/pull/538
[#540]: https://github.com/b14ckyy/Kite-GC/pull/540
[#542]: https://github.com/b14ckyy/Kite-GC/pull/542
[#544]: https://github.com/b14ckyy/Kite-GC/pull/544
[#545]: https://github.com/b14ckyy/Kite-GC/pull/545
[#546]: https://github.com/b14ckyy/Kite-GC/pull/546
[#547]: https://github.com/b14ckyy/Kite-GC/pull/547
[#548]: https://github.com/b14ckyy/Kite-GC/pull/548
[#549]: https://github.com/b14ckyy/Kite-GC/pull/549
