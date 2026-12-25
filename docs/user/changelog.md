# Changelog

What's new in each Kite Ground Control release — the big features up top, the full list of changes
below. The newest release is expanded; click an older version to unfold it. This page is shared by
every released version of the documentation; the **Dev** docs also list what is still being built.

Each version heading ends with the line's support status — **Live**, **Maintenance** or **EOL** — as
defined on the [release support](release-support.md) page. Patch releases (1.0.1, 1.0.2, …) are listed
inside the box of the feature release they belong to, so the notes for one release line stay together.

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
      this still hold the credentials.
    - **Relay: the CRSF output's heading stopped at 188°** for every heading from there round to north.
      It turns through the full circle now.
    - **Telemetry protocol: an LTM downlink could stay without data.** At full RSSI, with the aircraft
      parked at certain attitudes or positions, Kite did not recognise the stream for minutes or not
      at all. LTM and CRSF are recognised from their first frames now.
    - **Portable copy: RC control profiles went into the user profile.** A portable copy kept its
      controller profiles in `Documents/KiteGC/HID-Profiles` instead of its own `data/` folder. They
      now live in `data/HID-Profiles` beside the executable. Profiles you already have are not
      moved: copy the files from the old folder into the new one.
    - **Terrain Analysis: an ArduPilot take-off without coordinates.** The profile ran from 0° / 0°
      to the first waypoint, and Kite downloaded the terrain data along that way. With a home
      position it now starts there, where the map shows the take-off.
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

[#140]: https://github.com/b14ckyy/Kite-GC/pull/140
[#141]: https://github.com/b14ckyy/Kite-GC/pull/141
[#143]: https://github.com/b14ckyy/Kite-GC/pull/143
[#145]: https://github.com/b14ckyy/Kite-GC/pull/145
[#160]: https://github.com/b14ckyy/Kite-GC/pull/160
[#163]: https://github.com/b14ckyy/Kite-GC/pull/163
[#168]: https://github.com/b14ckyy/Kite-GC/issues/168
[#175]: https://github.com/b14ckyy/Kite-GC/pull/175
