# Frequently asked questions

## Maps

### Which map providers can I use?

Six free map sources are built in, with no account or API key. Pick one under
**[Settings → Interface → Display → Map Provider](reference/settings.md#display)**; the choice applies
to **both the 2D map and the 3D globe**.

- **OpenStreetMap** — the standard street map.
- **ESRI World Street Map** — an alternative street map.
- **ESRI World Imagery** — satellite / aerial imagery.
- **ESRI Hybrid** — satellite imagery with street and place labels on top (the default).
- **OpenTopoMap** — topographic map with contour lines.
- **ESRI Dark Gray** — a dark, low-contrast basemap.

All of them work **offline** once the tiles have been cached — see below. You can also bring your own
maps: **custom online providers** (any tile service by its URL template, with your own API key in the
URL if it needs one; on every platform, cached like the built-in maps) and **custom maps** from a
folder on disk (Windows, Linux and macOS). See **[Your own maps](guides/custom-maps.md)**.

### Can I use the maps offline?

Yes, for the areas you have looked at. Kite caches every map tile it downloads (**[Settings → Map →
Cache → Tile Cache](reference/settings.md#cache)**): pan and zoom over your flying area **while you
still have an internet connection**, and those tiles stay available offline. There is **no bulk
"pre-download this whole region" button**. The default cache is 200 MB and can be raised up to 5 GB.
The same holds for your **[custom online providers](guides/custom-maps.md#custom-online-providers)**.

On the desktop, map tiles you already have can be put into a folder and shown as a
**[custom map](guides/custom-maps.md#custom-maps-from-a-folder)**, straight from disk and without any
connection. Kite does not download those tiles for you.

### Why isn't Google Maps or HERE Maps available?

We left both out on purpose: their terms rule out what a ground station needs (offline caching, no
account per user), and their satellite imagery is **not better** than what Kite already offers.

- **Google Maps.** Other ground stations (Mission Planner, QGroundControl) show Google imagery through
  **undocumented tile endpoints** that Google's Terms of Service forbid outside the official Maps
  Platform; they can be blocked at any time, and that is nothing to build into an open-source
  application. The **official** Map Tiles API needs a billing-enabled API key for every user, forbids
  caching imagery for offline use and mandates Google branding that can't be removed.
- **HERE Maps.** It needs a developer account and API key per user, its Acceptable Use Policy restricts
  "high-risk" use, and it does not permit pre-caching tiles for offline use. Its satellite tiles are the
  same mid-zoom imagery as ESRI, without ESRI's highest zoom levels; at low zoom it serves the older
  Bing basemap that ESRI already has in better quality.

A service you have a key for can be added as a
**[custom online provider](guides/custom-maps.md#custom-online-providers)** by its tile URL template.
Whether its terms allow that use, including Kite's tile cache, is yours to check.

## Connections

### Can I connect an INAV flight controller over MAVLink?

Yes, from **INAV 10.0** on. That version carries MSP inside the MAVLink stream, and Kite uses it
automatically, so missions, safe homes and geozones work over a MAVLink-only radio link.

Older INAV versions connect over MAVLink too, but Kite then only gets what INAV's MAVLink emulation
delivers: best effort, not officially supported. Connect them over **MSP**. See
**[Connecting → INAV over MAVLink](guides/connecting.md#inav-over-mavlink-mspmav)**.

### Why does Kite keep showing a firmware message that Mission Planner doesn't?

Because Kite is connected through **another ground station's MAVLink forward** (Mission Planner's
forward or mirror, for example) and sees the replies to that ground station's requests. ArduPilot
sends its status texts to every connected ground station; Kite shows them as notifications, while
Mission Planner keeps the low-severity ones in its Messages tab.

A typical example is **"Sending unknown message (44)" twice a second**. Mission Planner asks for a
camera message (`CAMERA_FOV_STATUS`) at its 2 Hz status rate. On ArduPilot 4.5 and the early 4.6
betas, a board whose firmware build has no camera field-of-view support (small-flash F405-class
boards, typically) accepts the request and then complains at that rate, at *debug* severity.
Connected directly to the aircraft, without Mission Planner in the loop, the line never appears.

Such messages are harmless. **Update the aircraft to ArduPilot 4.6 or newer**, which refuses such a
request once instead of repeating the complaint, and keep the other ground station up to date. To
keep the banner quiet meanwhile, leave **System Messages** in
**[Settings → Interface → Alerts](reference/settings.md#alerts)** at *Warnings* (the default):
debug-severity texts only appear at *Debug (verbose)*. See
**[System messages](guides/telemetry-and-display.md#system-messages)**.

## Video

### Why is there no video on the iPhone?

At present video is available on the iPad, on Android and on the desktop, but not on the iPhone:
the Video panel only says so there. Whether video can come to the iPhone is being looked into.

### Why does the detached video window not stay on top on Linux?

On a **Wayland** desktop (GNOME's default) an application may not put its own window above other
applications, so *always on top* has no effect there. Put the window beside Kite or on a second
monitor. On Windows and macOS it stays on top. See the
**[platform notes](guides/video.md#platform-notes-what-to-expect-per-operating-system)** in the
Video guide.

### Why does one flight have several video files?

Kite writes the stream to the file as it arrives and never rewrites a file afterwards. A recording
therefore continues in a new file (`…_part2.mkv`) whenever it cannot go on in the old one:

- **The stream dropped and reconnected** during the flight.
- **The file reached just under 4 GB**, so that a FAT32 drive works as the recording folder.
- **Kite was closed or crashed** mid-flight and the flight was continued after the restart.

The logbook treats the parts as one recording: the replay plays them one after the other, and they
share the flight's folder. Joining them into a single `.mkv` afterwards is being looked into for a
future update. See
**[Video → Recording the RTSP stream](guides/video.md#recording-the-rtsp-stream-desktop)**.

## RC control

### My FrSky radio does not reconnect over Bluetooth on Linux

The first connection to a radio works. A second one soon after it, or a change from one radio to
another and back, can fail (the line stays on *Connecting* or *Searching*) or deliver channels that
stutter. We saw this on our Linux test systems; it does not have to happen on yours. It comes from the
Linux Bluetooth stack, not from Kite, and an app cannot change it. Windows is not affected.

What helps: switch the computer's Bluetooth off and on, or leave the radio switched off for about a
minute, then let Kite connect again. See
**[RC control → A FrSky radio over Bluetooth](guides/rc-control.md#a-frsky-radio-over-bluetooth)**.

## Touch screens

### Why can't I scroll a panel or pinch the map by touch on a Raspberry Pi?

Raspberry Pi OS hands its common touch displays to applications as a mouse by default (*Mouse
Emulation*). Kite then gets a single mouse pointer: taps and dragging the map work, but a swipe does
not scroll a panel and two fingers do not zoom the map. It is a setting of the system, not of Kite.

What helps: open the Raspberry Pi **Control Centre**, tab **Screens**, right-click the display and
choose **Touchscreen → Mode → Multitouch**, then **Apply**.

## Flight controller setup

### Can Kite edit flight controller parameters?

Only the ones that belong to a mission or to its safety net. Kite is a **mission planner, mission
manager and flight monitor**, not a configurator: setting up the aircraft itself (ports, receiver,
modes, tuning, sensors, outputs) stays with the tool made for your firmware — **INAV Configurator** for
INAV, **Mission Planner** or **QGroundControl** for ArduPilot and PX4.

What Kite writes to the flight controller is what you plan on the map:

- **Missions** — waypoints and their actions, on INAV, ArduPilot and PX4 ([Missions](guides/missions.md)).
- **INAV geozones** — each zone with its altitude band and breach action
  ([Safety → Geozones](guides/safety.md#inav-geozones)).
- **INAV safe homes and autoland** — the safe-home slots, their approach settings and the global
  autoland configuration ([Safety → Safe Home & Autoland](guides/safety.md#automatic-landing-safe-home-autoland-inav)).
- **ArduPilot / PX4 geofence** — the fence geometry plus the core fence parameters such as enable,
  breach action and altitude / distance limits ([Safety → Geofence](guides/safety.md#ardupilot-px4-geofence)).
- **ArduPilot / PX4 rally points** — the points and their parameters
  ([Safety → Rally points](guides/safety.md#rally-points-ardupilot-px4)).
- A few single settings that belong to a workflow: the **loiter radius** from
  [Vehicle control](guides/vehicle-control.md) on ArduPilot / PX4, and the INAV **craft name** from the
  [Vehicle library](guides/vehicles.md), so that future flights link to the right vehicle.

Nothing is written in the background: a change reaches the flight controller only when you save it or
press the matching button, and only the settings that editor shows.

A general **parameter editor** (every firmware setting in one list) is not ruled out, but it sits far
down the priority list: each firmware already has a configurator that does this well, and a second,
half-complete one inside a ground station adds risk without adding much.
