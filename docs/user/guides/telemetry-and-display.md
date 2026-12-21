# Telemetry & display

Once you're [connected](connecting.md), Kite turns the link into a live cockpit: a moving map behind a
set of flight instruments, with the aircraft's status along the top. This guide explains what every
part shows and how to arrange it to your liking.

Everything here works the same way on a **live** link and during **[log replay](logbook.md)** — the
widgets and map are driven by the same telemetry stream either way. The one exception is the
[raw telemetry](#raw-telemetry) popup, which is there only while you are connected.

## The moving map

The map fills the whole background and is always interactive — pan and zoom even with a panel open.
It draws, in real time:

- **Your aircraft** — an icon at the current position, rotated to its heading.
- **The flown track** — a trail behind the aircraft.
- **Home** — the home/launch point once the flight controller sets it.
- **The mission** — any loaded or downloaded waypoints (see **[Missions](missions.md)**).

### Direction indicators

At the aircraft, Kite can draw short **direction lines**: the **heading** (where the nose points),
the **course over ground** (where it's actually travelling — the two differ in wind), and a
**predicted-turn** arc. Toggle them with **Direction indicators** in **[Settings](../reference/settings.md)**
(on by default).

### Map controls

A small cluster of buttons sits in one corner of the map:

- **2D / 3D** — switch between the flat moving map and the full 3D globe. The button shows the mode
  you'll switch *to*. The 3D view has its own controls — see the **[3D map guide](map-3d.md)**.
- **Follow mode** — cycles **Free → Follow → Heading-up**: free panning, keep the aircraft centred, or
  centre *and* rotate the map to the aircraft's heading.
- **Zoom + / −** — the mouse wheel works too.

![The map control cluster in its different states](../assets/guides/telemetry/map_controls.png)
/// caption
The map controls — the 2D/3D, follow-mode and zoom buttons (shown here in several states).
///

### Map search

The **magnifier** button takes the map to a place or to coordinates. On the desktop and on a tablet
it sits in the top bar, left of the connection controls; on a phone it is the top button of the map
control cluster. It opens one text line (in the top bar, in a small box below the button):

- Type a **place** — a town, a region, an airfield — and press **Enter**. Kite asks OpenStreetMap's
  search service once per Enter (it does not search while you type) and lists up to five matches;
  pick one and the map jumps there, zoomed to the size of the place. A single match jumps at once.
  This needs internet.
- Type **coordinates** and the map jumps without asking any service, so this works offline. Kite
  understands decimal degrees (`51.4886, 11.97`), degrees with decimal minutes
  (`51 29.316 N 11 58.2 E`) and degrees, minutes and seconds (`51°29'19"N 11°58'12"E`), with or
  without the letters N S E W, latitude first.
- The **location** button left of the line jumps to your own position: the ground-station position
  Kite already knows, otherwise it asks the operating system once.

A small pin marks the target for a few seconds. The search works on the 2D and the 3D map; in 3D a
follow, orbit or FPV camera is released to the free camera for the jump. It is a way to move the
map, not an address finder: Kite stores no search history and offers no routing.

## Aircraft status (top bar)

The centre of the top bar is a live health summary of the connected craft:

- **Arming indicator** — whether the aircraft is **ARMED** or **DISARMED**.
- **Sensor-health tiles** — gyro, accelerometer, mag, baro, GPS, and rangefinder / airspeed when
  fitted. **Green** = OK, **amber** = warning, **red** = fault. Tiles only appear for sensors your
  craft actually reports, so the row adapts to the airframe. The **GPS** tile also turns amber while
  the fix is below 3D. When the autopilot reports **two GPS receivers**, it stays amber until both
  have a 3D fix, and its tooltip lists **GPS1** and **GPS2**, each with its fix and satellite count.
- **Battery** — the primary pack's voltage and charge. See the **Battery** widget below for the full
  read-out, and **[Batteries](batteries.md)** for the pack library.

The same arming state is repeated at the far right of the **status bar** (the thin strip along the very
bottom), alongside the connection dot, firmware variant, version and port.

## System messages

Text messages from the flight controller (ArduPilot / PX4 — INAV has no such message source) appear in
a banner at the top of the map, centred below the top bar and beside an open panel rather than over
it. Kite's own notices use the same banner — a geozone or geofence breach it detects while the aircraft
is armed, for example. Each line starts with a severity icon in its colour: **⚠** error, **▲** warning,
**ⓘ** info, **⋯** debug. The banner shows about five lines and scrolls to the newest.

- A line disappears **20 seconds** after it arrived; the banner fades out with the last one.
- When the same text arrives again while it is still on screen, the line is not repeated: a **×N**
  counter at its end counts the repeats, and its 20 seconds start over.
- A **tone** marks a new line: a soft single note for info, a two-note fall for a warning, a low double
  tone for an error. Warnings and errors sound on every repeat, info only the first time, debug never.
  There is no separate sound switch — the tones follow the lines that are shown.
- Which severities are shown is set with **System Messages** in
  **[Settings → Alerts](../reference/settings.md#alerts)** (default *Warnings*; *Off* shows none).

A **red line pinned at the top** of the banner is a Kite notice, not a flight-controller message:
**Telemetry lost — no data for …** with a running timer, while a connected link has gone silent. It
ignores the System Messages setting, sounds an alarm of three falling notes that repeats every minute,
and stays until data returns or you disconnect — see
**[Reconnecting](connecting.md#reconnecting)**.

## Widgets & the docks

Flight instruments live in two **docks**: the **right dock** down the side and the **bottom dock**
along the bottom. Each widget is self-contained and updates live.

### Arranging widgets

- **Choose which widgets appear** in **[Settings](../reference/settings.md)** — toggle each on or off.
- **Rearrange them**: **long-press** a widget (hold the mouse button or your finger on it for half a
  second) to enter **edit mode** — the widget is picked up straight away, so you can drag it to a new
  place or into the other dock. In edit mode a press picks a widget up immediately. Click anywhere
  outside the docks, or press **Escape**, to leave edit mode.
- **Resize them**: in edit mode each widget shows a **resize button** in its corner. Every tap steps
  it to its next size — square widgets toggle **small ↔ large**, the wide ones (Live AGL, Weather, Video) cycle
  **wide → large square → small square**. The aspect ratio never changes (a widget is only rescaled),
  and a dock shrinks to its largest widget, so a row of small tiles frees the space above it. The
  Video widget always **crops to fill** its tile, whatever its size.
- Widgets scale to fit the dock, and your layout (which dock each widget sits in, and its size) is
  **remembered between sessions**.
- **On a phone** the docks are replaced by a widget column on the right edge with two swipeable pages;
  long-press a widget to rearrange or resize — see **Kite on a phone** in the
  **[Quick tour](../getting-started/quick-tour.md#kite-on-a-phone)**.

![Live AGL, wide](../assets/getting-started/widgets/liveagl.png){ width="328" }
![Live AGL, large](../assets/getting-started/widgets/liveagl_l.png){ width="168" }
![Live AGL, small](../assets/getting-started/widgets/liveagl_s.png){ width="104" }
/// caption
The three sizes of a wide widget: wide, large and small.
///

![A widget dock in edit mode](../assets/guides/telemetry/widget_edit_mode.png)
/// caption
Edit mode — drag widgets to reorder them or move them between the docks.
///

### The widgets

| Widget | What it shows |
|---|---|
| **AHI** (artificial horizon) | Pitch and roll against an artificial horizon, plus a flight-path-vector marker. |
| **Speed** | Airspeed when available (ground speed otherwise), with ground speed on a second line — or **ground speed only** (no second line) when airspeed is turned off in Settings. A **throttle** bar (0–100 %) sits on the left and a derived **acceleration** bar on the right. |
| **Altitude** | The aircraft's barometric / navigation altitude (relative to home). |
| **Compass** | A rotating rose with the heading at the centre and a fixed top pointer. An amber **course-over-ground** bug rides the rim while moving — the gap to the nose is your **crab angle** — with the COG value read out above the heading. When wind is reported, a blue **wind arrow** (pointing downwind) and wind speed appear — see **Wind** in **[Settings](../reference/settings.md)** for which firmware sends it live. |
| **GPS** | Latitude / longitude, satellite count, fix type (No fix / 2D / 3D / 3D DGPS) and HDOP. On a MAVLink link the position is the autopilot's fused estimate, and the fix type also reads **RTK FLT**, **RTK FIX** and **NO GPS** (a receiver that was detected has stopped reporting). When the autopilot reports **two GPS receivers** (ArduPilot), the fix type, satellite count and HDOP come from the better receiver — the higher fix, then more satellites — and the title becomes a button: **EKF** is this fused view, **CYC** alternates every three seconds between **GPS1** and **GPS2** with each receiver's own position and values. The autopilot does not report which receiver it is navigating on. The receivers' own values are recorded with the flight, so **CYC** works in the replay of a flight recorded by Kite 2.0 as well, and in the replay of an ArduPilot DataFlash or PX4 ULog log imported with it. |
| **Home** | A large arrow pointing to home relative to the aircraft's heading, with distance and bearing. |
| **Battery** | A charge bar (FC % when reported), voltage, current and **power (V × A)**, plus charge drawn. On multi-battery aircraft (ArduPilot / PX4) it follows the highest-draw pack automatically, with manual pinning; add a second **Battery 2** widget to watch two packs at once — see **[Batteries](batteries.md)**. |
| **Flight Mode** | The current flight mode as a colour-coded badge — colour by mode category (shared with the track colours), with sub-mode modifier chips and waypoint progress during a mission. |
| **RC Link** | Link quality — shows whatever the active protocol provides and hides the rest (CRSF / SmartPort / INAV 9.1+ give LQ + RSSI %/dBm + SNR; MAVLink, LTM and INAV before 9.1 give RSSI only). |
| **Live AGL** | A forward-looking terrain-profile HUD: flown terrain on the left, **estimated** terrain ahead on the right, with a projected flight line that warns of a ground intersection. |
| **Terrain Radar** | A top-down, track-up terrain-awareness display (EGPWS-style): a forward fan coloured by clearance against your altitude, with a **range** and **REL / PRED** mode button (shown in dock edit mode). |
| **Weather** | The **forecast wind at the aircraft's height**, from a weather model — independent of the wind the flight controller estimates. A blue arrow on the rose shows where the wind blows **relative to the nose** (the aircraft shape points up), an orange triangle on the rim points **home**, so you see at a glance whether the way back is into the wind. Next to it: the wind speed, the gusts near the ground (**G**), an icon for the general weather, and a height scale from the ground to 200 m with dots at 30, 80, 130 and 180 m and a marker at the aircraft's height above home; above 200 m the tip of the scale lights up instead. The wind value is for the real height at any altitude. The wide size adds the wind at the same height **30, 60 and 90 minutes** from now; the small size shows the rose and the speed only. Needs internet: the data is fetched every five minutes for the aircraft's position (the home position without a GPS fix), and the icon and the arrows turn grey when it is older than 30 minutes — the last values stay on as a reference. The home triangle appears from 100 m away from home. In replay the widget shows the weather that was recorded with the flight, as it was at the replayed moment; a flight without recorded weather shows N/A. The position is sent rounded to about 1 km. While a flight is recorded the data is stored with the flight — also without the widget, unless **Record Weather with Flights** is off ([Settings](../reference/settings.md)). |
| **Video** | A live video feed embedded as a widget — an RTSP stream or a local capture device / camera (e.g. a USB capture card). See **[Video](video.md)**. |

!!! tip "Units are global"
    Speed, altitude, distance, vertical speed and temperature units come from **[Settings](../reference/settings.md)**
    and apply everywhere — every widget and map read-out follows them.

### Raw telemetry

For the unconverted figures, click **≡ Raw** in the top bar (it appears next to **⇅ Relay** while you
are connected). A popup lists **every value the telemetry pipeline holds** — GPS (the fused position,
and on a MAVLink link each receiver with its own position, fix, DOP and accuracy values), attitude, altitude
and speeds, wind, battery (per pack on multi-battery aircraft), RC link, status and flight-mode flags,
sensor health, EKF and flight-controller identity — each with its name and **raw unit** (metres, m/s,
degrees, volts, the FC's own RSSI scale). Bitfields are shown as decimal and hex. It is read-only and
updates live; close it with the ✕, Escape, or a click outside.

## How smooth it looks: telemetry rates

How often the instruments update depends on the **telemetry rates** in **[Settings](../reference/settings.md)**
— chiefly the **attitude** rate (drives AHI / compass responsiveness) and the **position** rate (map
movement, speed, altitude). Higher rates look smoother but use more link bandwidth; the defaults are
conservative so they're safe even on a slow over-the-air link.

On **MAVLink**, Kite normally requests only the messages it needs at those two rates and turns the rest
of the firmware's high-rate streams down, so a narrow telemetry radio isn't flooded. The **Full MAVLink
Telemetry** option turns that off: Kite hands rate control back to the **flight controller**, which then
streams whichever fields at whatever rates *it* is configured for. Use it on a fast link (USB, Wi-Fi,
high-bandwidth radio) or when you want a complete `.tlog` recording. (These rate requests are sticky on
the FC until it reboots.)

## UAV Info panel

The **UAV Info** tool on the navigation rail is a quick read-out of *what you're connected to*:

- **Flight controller** — craft name, firmware variant and version, board / target, vehicle type, the
  API version, and hardware revision when reported. Shown for any connection (INAV, ArduPilot, PX4).
- **Features** *(INAV)* — badges for the INAV capabilities Kite can use (autoland, geozones, MSP-RC,
  AUX-RC, ADS-B, MSP over MAVLink), lit when your INAV version supports them. These are version-dependent
  and INAV-specific, so the section appears only on an INAV link. On an INAV-over-MAVLink link
  (**MSP/MAV**, see **[Connecting](connecting.md#inav-over-mavlink-mspmav)**) MSP-RC, AUX-RC and ADS-B
  stay unlit, with *Not available over MSP/MAV* as their tooltip.

The **vehicle type** row is a dropdown. Kite fills it with the type it detected during the handshake (the
INAV mixer platform, or the MAVLink vehicle type plus the QuadPlane check), and you can change it at any
time — when the flight controller's platform setting does not match the airframe, or on a telemetry-only
link where Kite can only say *Generic*. The map and the 3D model follow your choice, and the flight
recorder stores it with the flight, including a flight that is already being recorded. The override is
not saved: it lasts until you disconnect, and every connect starts from the detected type again.

To set the type for good, give the aircraft an entry in the [vehicle library](vehicles.md): when a
vehicle there carries the flight controller's hardware ID, its type is used on every connect, whatever
the link detects. A library type of *Other* leaves the detection alone. INAV and MAVLink links report
that ID, shown as **FC ID** (shortened, with a copy button for the full value) and stored with each
flight — it is also how a flight finds its [vehicle](vehicles.md#linking-flights). Telemetry-only
links, INAV over plain MAVLink (without MSP/MAV) and simulators that report a placeholder (INAV SITL,
PX4 SITL as system ID 1) have none: there the type always starts from what the link detects.

**Save to vehicle library** creates a [vehicle library](vehicles.md) entry from the connected craft in
one click — name and craft name, the vehicle type, the board as FC model, firmware and version, the FC
ID, the sensors the flight controller reports (GPS, compass, airspeed, rangefinder, optical flow; RTK only
while the GPS has an RTK fix at that moment) and whether blackbox / dataflash logging is enabled. It
appears on INAV and MAVLink links only. When a vehicle already carries this FC ID the button
reads **View in vehicle library** instead and jumps straight to that entry. After saving, Kite offers to
link the logged flights of this craft name or FC ID that belong to no vehicle yet. After swapping the
flight controller of an existing vehicle, copy the new FC ID from here into the vehicle's build sheet —
the button finds it again and the vehicle's earlier flights stay linked.

![The UAV Info panel](../assets/guides/telemetry/uav_info.png)
/// caption
The UAV Info panel on an INAV link — flight-controller identity and the version-gated feature badges.
///

## Where to go next

- Fly a planned route: **[Missions](missions.md)**.
- See it in 3D: **[3D map](map-3d.md)**.
- Review a recorded flight with the same instruments: **[Logbook](logbook.md)**.
