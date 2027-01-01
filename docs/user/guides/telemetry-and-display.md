# Telemetry & display

Once you're [connected](connecting.md), Kite shows the flight as a moving map behind a set of flight
instruments, with the aircraft's status along the top. This page covers each part and how to arrange
it.

Everything here works the same on a **live** link and in a **[log replay](logbook.md)**. The one
exception is the [raw telemetry](#raw-telemetry) popup, which is there only while you are connected.

## The moving map

The map fills the background and stays interactive, also with a panel open. It shows **your aircraft**
turned to its heading, the **flown track**, **home** once the flight controller sets it, and the
**mission** (see **[Missions](missions.md)**).

**Direction indicators** at the aircraft: the **heading** (where the nose points), the **course over
ground** (where it is actually going; the two differ in wind) and a **predicted-turn** arc. Switch them
with **Direction indicators** in **[Settings → Data → Telemetry](../reference/settings.md#telemetry)**
(on by default).

### Map controls

A cluster of buttons in a corner of the map:

- **2D / 3D**: the flat map or the 3D globe, see the **[3D map guide](map-3d.md)**.
- **Follow mode** cycles **Free → Follow → Heading-up**: pan freely, keep the aircraft centred, or
  centre *and* turn the map to the aircraft's heading.
- **Zoom + / −**, or the mouse wheel.

![The map control cluster in its different states](../assets/guides/telemetry/map_controls.webp)
/// caption
The map controls in every state: the three follow modes of the 2D map on the left, the four camera modes
of the 3D map on the right.
///

![Heading-up with the direction indicators](../assets/guides/telemetry/heading_follow.webp)
/// caption
Heading-up in a loiter: the heading line, the course over ground (dashed) and the predicted-turn arc
ahead of the aircraft.
///

### Map search

The **magnifier** button takes the map to a place or to coordinates, on the 2D and the 3D map. On the
desktop and on a tablet it sits in the top bar, left of the connection controls; on a phone it is the
top button of the map controls.

| You type | What happens | Internet |
|---|---|---|
| a **place**: a town, a region, an airfield, then **Enter** | Kite asks OpenStreetMap's search service and lists up to five matches; pick one and the map jumps there, zoomed to the size of the place. A single match jumps at once | needed |
| **coordinates**, latitude first, with or without N S E W: `51.4886, 11.97` · `51 29.316 N 11 58.2 E` · `51°29'19"N 11°58'12"E` | the map jumps straight there | not needed |

- The search runs only on **Enter**, not while you type.
- The **location** button left of the line jumps to your own position: the ground-station position
  Kite knows, otherwise it asks the operating system once.
- A small pin marks the target for a few seconds. In 3D a follow, orbit or FPV camera is released to
  the free camera for the jump.
- It moves the map, nothing more: no search history, no routing.

## Aircraft status (top bar)

The centre of the top bar sums up the health of the connected aircraft:

- **Arming indicator**: **ARMED** or **DISARMED**.
- **Sensor tiles**: gyro, accelerometer, mag, baro, GPS, and rangefinder / airspeed when fitted.
  **Green** OK, **amber** warning, **red** fault. Only the sensors your aircraft reports get a tile.
  The **GPS** tile is also amber while the fix is below 3D. With **two GPS receivers** reported by the
  autopilot, it stays amber until both have a 3D fix, and its tooltip lists **GPS1** and **GPS2** with
  fix and satellite count.
- **Battery**: voltage and charge of the main pack. The full readout is the **Battery** widget; the
  pack library is in **[Batteries](batteries.md)**.

The **status bar** along the very bottom repeats the arming state at its right end, next to the
connection dot, firmware, version and port.

## System messages

Text messages from the flight controller appear in a frame that hangs from the top bar over the map,
beside an open panel where there is room for it, else behind the panel. They arrive over a **MAVLink** link: from ArduPilot and PX4, and
from INAV when it is connected over MAVLink (MSP/MAV included). INAV sends the system message of its
OSD this way, on boards with an OSD; from INAV 10.0 also why arming is blocked and flight-mode
changes. An INAV connected over MSP sends none. Kite's own notices use the same frame, for example a geozone or geofence breach it
detects while the aircraft is armed.

| Icon | Severity | Tone |
|---|---|---|
| **⚠** | error | on every repeat |
| **▲** | warning | on every repeat |
| **ⓘ** | info | not while the line is still shown |
| **⋯** | debug | none |

- The frame shows the three newest lines. A line disappears after **20 seconds**, and the frame shrinks
  with it down to a narrow strip with an arrow.
- **Click the strip or a message** to open the history: the last 50 messages since you connected, each with
  the time it last arrived, ten at a time. A click anywhere else or **Esc** closes it. The history stays after
  a disconnect and starts empty with the next connection; the strip appears with the first message. While a
  flight is replayed the strip is hidden, so it does not cover the player.
- A text that arrives again is not repeated: a **×N** counter counts the arrivals, it moves to the end of
  the history, and its 20 seconds start over.
- **System Messages** in **[Settings → Interface → Alerts](../reference/settings.md#alerts)** sets which
  severities are shown (default *Warnings*, *Off* shows none). The tones follow the lines shown;
  **System Message Sound** below it switches them off.

**A red line below the frame**, **Telemetry lost — no data for …** with a running timer, is Kite's
notice that a connected link has gone silent. It ignores both System Messages settings and sounds an
alarm every minute until data returns or you disconnect. It is not part of the history; see
**[Reconnecting](connecting.md#reconnecting)**.

![The system-message banner](../assets/guides/telemetry/system_messages.webp)
/// caption
The system-message banner below the top bar, each line in the colour of its severity.
///

## Widgets & the docks

Flight instruments live in two **docks**: the **right dock** down the side and the **bottom dock**
along the bottom. On a **phone** they are a widget column on the right edge with two swipeable pages,
arranged with the same long-press; see **Kite on a phone** in the
**[Quick tour](../getting-started/quick-tour.md#kite-on-a-phone)**.

### Arranging widgets

1. **Choose the widgets** under
   **[Settings → Interface → HUD Widgets](../reference/settings.md#hud-widgets)**.
2. **Move them**: **long-press** a widget (half a second) to enter **edit mode**; it is picked up at
   once, and you drag it to a new place or into the other dock. In edit mode a press picks a widget up
   right away. A click outside the docks or **Escape** leaves edit mode.
3. **Resize them**: in edit mode the **resize button** in a widget's corner steps through its sizes.
   Square widgets switch **small ↔ large**; the wide ones (Live AGL, Weather, Video) cycle **wide →
   large square → small square**. A dock shrinks to its largest widget.

The layout (dock and size of each widget) is remembered.

![Live AGL, wide](../assets/getting-started/widgets/liveagl.webp){ width="328" }
![Live AGL, large](../assets/getting-started/widgets/liveagl_l.webp){ width="168" }
![Live AGL, small](../assets/getting-started/widgets/liveagl_s.webp){ width="104" }
/// caption
The three sizes of a wide widget: wide, large and small.
///

![A widget dock in edit mode](../assets/guides/telemetry/widget_edit_mode.webp)
/// caption
Edit mode: every widget shows its grip and its size button (top); a picked-up widget and the mark where
it will land (bottom).
///

### The widgets

| Widget | What it shows |
|---|---|
| **AHI** (artificial horizon) | pitch and roll, with a flight-path-vector marker |
| **Speed** | airspeed when available, ground speed otherwise, with ground speed on a second line; ground speed only when **Airspeed** is off in [Settings → Data → Telemetry](../reference/settings.md#telemetry). A **throttle** bar (0–100 %) on the left, an **acceleration** bar on the right |
| **Altitude** | barometric / navigation altitude, relative to home |
| **Compass** | a rose with the heading in the centre. An amber **course-over-ground** bug on the rim while moving (the gap to the nose is your **crab angle**), the COG value above the heading. With wind reported, a blue **wind arrow** (pointing downwind) and the wind speed; which firmware sends wind live: **Wind estimate** in [Settings → Data → Telemetry](../reference/settings.md#telemetry) |
| **GPS** | latitude / longitude, satellites, fix type (No fix / 2D / 3D / 3D DGPS) and HDOP. On MAVLink the position is the autopilot's fused estimate, and the fix type can also read **RTK FLT**, **RTK FIX** and **NO GPS** (a detected receiver stopped reporting). Two receivers: see below |
| **Home** | an arrow to home relative to the aircraft's heading, with distance and bearing; N/A until the flight controller reports its home (in a replay: the flight's start) |
| **Battery** | charge bar (FC % when reported), voltage, current, **power (V × A)** and charge drawn. On multi-battery aircraft (ArduPilot / PX4) it follows the pack with the highest draw, or the one you pin; a second **Battery 2** widget watches two packs at once. See **[Batteries](batteries.md)** |
| **Flight Mode** | the flight mode as a badge coloured by mode category (the same colours as the track), with sub-mode chips and waypoint progress in a mission |
| **RC Link** | what the protocol provides: LQ, RSSI %/dBm and SNR on CRSF, SmartPort and INAV 9.1+; RSSI only on MAVLink, LTM and INAV before 9.1 |
| **Live AGL** | a terrain-profile HUD: flown terrain on the left, **estimated** terrain ahead on the right, with a projected flight line that warns of a ground intersection |
| **Terrain Radar** | a top-down, track-up terrain display (EGPWS-style): a forward fan coloured by clearance against your altitude; **range** and **REL / PRED** mode button in dock edit mode |
| **Weather** | the forecast wind at the aircraft's height, see below |
| **Video** | the live video, see **[Video](video.md)** |

![Live AGL and Terrain Radar in flight](../assets/guides/telemetry/terrain_widgets.webp){ width="742" }
/// caption
Terrain Radar and Live AGL in flight towards rising ground.
///

Speed, altitude, distance, vertical speed and temperature units are global and set under
**[Settings → Interface → Units](../reference/settings.md#units)**; every widget and map readout
follows them.

**GPS with two receivers** (ArduPilot): fix type, satellites and HDOP come from the better receiver
(higher fix, then more satellites), and the widget title becomes a button:

- **EKF**: the fused view.
- **CYC**: alternates every three seconds between **GPS1** and **GPS2**, each with its own position
  and values.

The autopilot does not report which receiver it navigates on. The receivers' values are recorded with
the flight, so **CYC** also works in the replay of a flight recorded by Kite 2.0, and of an ArduPilot
DataFlash or PX4 ULog log imported with it.

**Weather** shows the forecast wind at the aircraft's height from a weather model, independent of the
wind the flight controller estimates:

- **On the rose**: a blue arrow for where the wind blows **relative to the nose** (the aircraft shape
  points up), and an orange triangle on the rim pointing **home**, from 100 m away from home: you see
  at once whether the way back is into the wind.
- **Next to it**: wind speed, gusts near the ground (**G**), an icon for the general weather, and a
  height scale from the ground to 200 m (dots at 30, 80, 130 and 180 m, a marker at the aircraft's
  height above home; above 200 m its tip lights up). The wind value is for the real height at any
  altitude.
- **Sizes**: the wide size adds the wind at the same height **30, 60 and 90 minutes** ahead; the small
  size shows only the rose and the speed.
- **Needs internet.** The data is fetched every five minutes for the aircraft's position (without a GPS
  fix: home, else the mission's [start point](missions.md#the-start-point)), sent rounded to about
  1 km. Older than 30 minutes, the icon and arrows turn grey and the last values stay as a reference.
- **Recorded with the flight**, also without the widget, unless **Record Weather with Flights** is off
  ([Settings → Data → Flight Logbook](../reference/settings.md#flight-logbook)). In replay the widget
  shows the recorded weather at the replayed moment; a flight without it shows N/A.

## Raw telemetry

**≡ Raw** in the top bar (next to **⇅ Relay**, while connected; not on the phone) opens a read-only
list of **every value the telemetry holds**, each with its name and **raw unit** (metres, m/s, degrees,
volts, the FC's own RSSI scale), updating live. Use it to check a figure without unit conversion.

- GPS: the fused position, and on MAVLink each receiver with its own position, fix, DOP and accuracy
- attitude, altitude and speeds, wind
- battery, per pack on multi-battery aircraft
- RC link, status and flight-mode flags, sensor health, EKF, flight-controller identity

Bitfields are shown as decimal and hex.

## Telemetry rates

How often the instruments update depends on the **Attitude** rate (AHI, compass) and the **GPS
Position** rate (map, speed, altitude) in
**[Settings → Data → Telemetry](../reference/settings.md#telemetry)**. Higher rates look smoother but
use more link bandwidth; the defaults are safe on a slow radio link.

On **MAVLink**, the **MAVLink Telemetry** level in the same group decides how much the flight
controller sends:

| Level | What you get | Use it for |
|---|---|---|
| **Standard** | Attitude and position at the two rates, the status messages about once a second. Kite switches off the streams it does not use. | RC telemetry links (the default) |
| **Low Bandwidth** | Attitude and position at the two rates, everything else slower: battery, GPS status, system status and mission every 2 to 4 seconds, home and wind every 30 seconds. A second GPS receiver is not shown. | Very slow links, such as MAVLink over a low-rate ELRS link |
| **Full** | The flight controller streams what it is configured for; the two rates and the wind switch have no effect. | Fast links (USB, Wi-Fi, a high-bandwidth radio) and a complete `.tlog` recording |

A change of the level reaches a connected vehicle at once. The two rates apply at the next connect.

At **Standard**, Kite watches the attitude rate. When the link delivers less than half of the selected
rate for 30 seconds, Kite switches to Low Bandwidth by itself and shows a message; the setting then
reads **Low Bandwidth (automatic)**. When the link recovers, Kite tries Standard again every five
minutes and stays there if the rate holds. Your stored setting is not changed.

- The rate requests stay on the flight controller until it reboots. After a reboot during a
  connection, Kite sends them again.
- Kite is built to be the primary ground station. A second ground station on the **same** telemetry
  port gets the reduced streams too; select **Full** if it needs the full set.

## UAV Info panel

The **UAV Info** tool on the navigation rail shows *what you are connected to*:

- **Flight controller**, for any connection: craft name, firmware and version, board / target, vehicle
  type, API version, and hardware revision when reported.
- **Features** (INAV links only): badges for the INAV capabilities Kite can use (autoland, geozones,
  MSP-RC, AUX-RC, ADS-B, MSP over MAVLink), lit when your INAV version supports them. On an INAV link
  over MAVLink (**MSP/MAV**, see **[Connecting](connecting.md#inav-over-mavlink-mspmav)**) MSP-RC,
  AUX-RC and ADS-B stay unlit, with *Not available over MSP/MAV* as their tooltip.

![The UAV Info panel](../assets/guides/telemetry/uav_info.webp)
/// caption
The UAV Info panel on an INAV link — flight-controller identity and the version-gated feature badges.
///

### Vehicle type

The **vehicle type** row is a dropdown, filled with the type Kite detected (the INAV mixer platform, or
the MAVLink vehicle type plus the QuadPlane check). Change it when the flight controller's platform
setting does not match the airframe, or on a telemetry-only link that can only say *Generic*. The map,
the 3D model and the flight recorder follow your choice, also for a flight already being recorded.

The choice lasts until you disconnect; every connect starts from the detected type again. To set the
type for good, give the aircraft an entry in the [vehicle library](vehicles.md): a vehicle there that
carries the flight controller's **FC ID** gets its type on every connect, whatever the link detects. A
library type of *Other* leaves the detection alone.

### FC ID and the vehicle library

INAV and MAVLink links report a hardware ID, shown as **FC ID** (shortened, with a copy button for the
full value) and stored with each flight; it is how a flight finds its
[vehicle](vehicles.md#linking-flights). Links without one, where the type always comes from
detection: telemetry-only links, INAV over plain MAVLink (without MSP/MAV), and simulators that report
a placeholder (INAV SITL, PX4 SITL as system ID 1).

**Save to vehicle library** (INAV and MAVLink links) creates a library entry from the connected
aircraft in one click: name and craft name, vehicle type, board as FC model, firmware and version, FC
ID, the sensors the flight controller reports (GPS, compass, airspeed, rangefinder, optical flow; RTK
only while the GPS has an RTK fix at that moment) and whether blackbox / dataflash logging is on.

- When a vehicle already carries this FC ID, the button reads **View in vehicle library** and opens
  that entry.
- After saving, Kite offers to link the logged flights of this craft name or FC ID that belong to no
  vehicle yet.
- After swapping the flight controller of a vehicle, copy the new FC ID from here into the vehicle's
  build sheet: the button finds the vehicle again, and its earlier flights stay linked.

## Where to go next

- Fly a planned route: **[Missions](missions.md)**.
- See it in 3D: **[3D map](map-3d.md)**.
- Review a recorded flight with the same instruments: **[Logbook](logbook.md)**.
