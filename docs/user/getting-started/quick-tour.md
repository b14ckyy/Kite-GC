# Quick tour

A short look at the Kite interface, so you know where everything lives. Each area has its own guide
with the details; this page is the map of the cockpit.

![The Kite interface with its main regions numbered](../assets/getting-started/ui_overview.png)
/// caption
The main interface, with the numbered regions described below.
///

## The layout at a glance

The window is built from a few fixed regions around a full-screen map:

| # | Region | What it's for |
|---|---|---|
| **1** | **Top bar** | Connecting, plus aircraft / sensor / battery status |
| **2** | **Navigation rail & panel** | The tool rail (left edge) and the panel it opens |
| **3** | **Right widget dock** | Flight instruments down the side |
| **4** | **Bottom widget dock** | Flight instruments along the bottom |
| **5** | **Map controls** | Switch 2D/3D, follow mode, zoom |
| — | **Map** | Fills the background: your aircraft, track, home and mission |
| — | **Status bar** | The thin strip at the very bottom: connection & arming state |

A phone has a layout of its own, see [Kite on a phone](#kite-on-a-phone).

## 1 · Top bar

From left to right:

- **Brand & version**: the Kite logo and the running version.
- **Aircraft status** (centre): the **arming indicator**, a **tile per sensor** your aircraft reports
  (green OK, amber warning, red fault) and the **battery**. See
  [Aircraft status](../guides/telemetry-and-display.md#aircraft-status-top-bar).
- **Map search** (magnifier): jump to a place, to coordinates or to your own position. See
  [Map search](../guides/telemetry-and-display.md#map-search).
- **Connection controls** (right): protocol, transport and port while disconnected; once connected,
  the live link status and a **Disconnect** button. See the **[Connecting guide](../guides/connecting.md)**.
- **⇅ Relay**: sends the live telemetry on to a second link, see
  **[Relay & forwarding](../guides/relay-and-forwarding.md)**.
- **≡ Raw** (while connected): a popup with every raw telemetry value, see
  **[Raw telemetry](../guides/telemetry-and-display.md#raw-telemetry)**.
- **Window controls**: minimise, maximise, close.

## 2 · Navigation rail & panels

The rail down the **left edge** holds the tools. Click an icon to open its **panel**. Only one panel is
open at a time, and the map stays live behind it.

- **Click the same icon again** to **park** the panel: it slides out and the map gets the whole screen,
  but nothing is lost. A mission you are editing stays in edit mode, a half-filled form keeps its
  values. The icon shows a dashed frame while the panel is parked; the next click brings it back.
- **Switching to another tool**, or closing the rail with its toggle, closes the panel for real.
- **Where a panel covers a large part of the map** (a small window, a tablet, a phone), it parks
  itself when you start something on the map: placing a waypoint or tapping one in the list while
  editing, starting a survey pattern, loading a library mission, adding a geozone, a fence or a rally
  point, switching their editing on or pressing **Show on map**, setting a safehome, or switching
  **Guided** on. It does not come back on its own: tap its icon when you need it again.

Some tools are on the rail only under a condition, named with each tool below.

??? note "UAV Info"
    What you are connected to: firmware, version, board and vehicle type, and on INAV the features
    Kite can use. One click saves the aircraft to the vehicle library.

    ![The UAV Info panel](../assets/guides/telemetry/uav_info.png)

    *Details: [Telemetry & display → UAV Info panel](../guides/telemetry-and-display.md#uav-info-panel).*

??? note "Mission"
    Plan a waypoint mission, with altitudes above ground (terrain following), survey patterns and
    undo / redo, upload it to the aircraft or download it, and keep missions in the reusable library.

    ![The Mission panel](../assets/guides/missions/editing.png)

    *Details: [Missions](../guides/missions.md).*

??? note "Control"
    Send commands to the vehicle over MAVLink: arm / disarm, change flight mode, take off, RTL, loiter
    and more. Only on the rail while an ArduPilot or PX4 vehicle is connected over MAVLink; not on an
    INAV link, MSP/MAV included.

    !!! example "SCREENSHOT PLACEHOLDER"
        **File:** `assets/getting-started/panels/control.png` (new) · **Shows:** the Control panel · **State:** ArduPilot link, disarmed · **Window:** desktop

    *Details: [Vehicle control](../guides/vehicle-control.md).*

??? note "RC"
    Fly from the ground station with a gamepad, joystick or transmitter: map its axes and buttons to RC
    channels and manage control profiles. Desktop only; on the rail once RC control is switched on in
    Settings, and not on a passive telemetry link or an INAV link over MSP/MAV.

    !!! example "SCREENSHOT PLACEHOLDER"
        **File:** `assets/getting-started/panels/rc-control.png` (new) · **Shows:** the RC panel · **State:** a gamepad selected, channel mapping visible · **Window:** desktop

    *Details: [RC control](../guides/rc-control.md).*

??? note "Terrain"
    The terrain profile under your planned mission or a recorded track: the ground elevation along
    the route and your clearance above it.

    ![The Terrain analysis panel](../assets/guides/safety/terrain_analysis.png)

    *Details: [Terrain analysis](../guides/terrain-analysis.md).*

??? note "Logbook"
    Your flight history: automatic recordings with replay, notes and weather, and the import of INAV
    Blackbox, ArduPilot Dataflash, PX4 ULog, MAVLink `.tlog` and MWPTools raw-MSP logs. The **Vehicle**
    and **Battery** managers are reached from here. On the rail while **Enable Flight Logbook** is on
    (the default).

    ![The Logbook panel](../assets/guides/logbook/logbook_detail.png)

    *Details: [Logbook](../guides/logbook.md) · [Vehicles](../guides/vehicles.md) · [Batteries](../guides/batteries.md).*

??? note "Radar"
    Other aircraft around you (ADS-B and other sources) on the map, with proximity and conflict alerts.
    On the rail while **Radar Tracking** is on (the default).

    ![The Radar panel](../assets/guides/radar/radar_panel.png)

    *Details: [Radar & ADS-B](../guides/radar-and-adsb.md).*

??? note "Airspace"
    Aeronautical overlays (airports, controlled airspace and obstacles), plus the editors for INAV
    **geozones** and ArduPilot / PX4 **geofences**. On the rail while the overlay is on, or while a
    connected flight controller supports geozones or geofences.

    ![The Airspace Manager panel](../assets/guides/airspace/airspace_nearby.png)

    *Details: [Airspace](../guides/airspace.md) · [Safety](../guides/safety.md).*

??? note "Video"
    Set up and watch live video, from a capture device or an RTSP stream, beside or behind the map,
    with one-click map ⇄ video swapping.

    ![The Video panel](../assets/guides/video/video_panel.png)

    *Details: [Video](../guides/video.md).*

??? note "Settings"
    Everything configurable: units, map provider, telemetry rates, flight logging, language, widget
    selection and more.

    ![The Settings panel](../assets/getting-started/panels/settings.png)

    *Details: [Settings reference](../reference/settings.md).*

## 3 & 4 · Widget docks

Two docks hold your **flight widgets**: the **right dock** (3) down the side and the **bottom dock**
(4) along the bottom. Choose them under
**[Settings → Interface → HUD Widgets](../reference/settings.md#hud-widgets)**; **long-press** a
widget to move it, resize it or put it into the other dock. Kite remembers the layout. How it works:
**[Arranging widgets](../guides/telemetry-and-display.md#arranging-widgets)**.

Each widget, at a glance:

??? note "AHI — Artificial Horizon"
    Pitch and roll around a fixed aircraft symbol. A **flight-path-vector marker** shows where the
    aircraft is actually going, offset by angle of attack and crab.

    ![The AHI widget](../assets/getting-started/widgets/ahi.png){ width="252" }

??? note "Speed"
    **Airspeed** when the aircraft reports it, **ground speed** on a second line; without an airspeed
    sensor, ground speed is the big number. A **throttle bar** on the left, an **acceleration bar**
    (from the speed trend, ±4 m/s²) on the right.

    ![The Speed widget](../assets/getting-started/widgets/speed.png){ width="156" }

??? note "Altitude"
    Altitude relative to home, with a **vario** read-out below it (▲ / ▼ for climb and sink).

    ![The Altitude widget](../assets/getting-started/widgets/altitude.png){ width="156" }

??? note "Battery"
    Charge bar, voltage, current, power and charge drawn (mAh). The charge is the **flight
    controller's** percentage when it reports one, otherwise only the voltage shows: Kite does not
    guess a percentage from the voltage.

    On multi-battery ArduPilot / PX4 aircraft it shows one pack at a time. **AUTO** follows the pack
    with the highest draw and jumps to the lowest pack once one drops below the **Battery alert**
    threshold; click the **BAT** label to pin a pack instead (AUTO → pack 1 → pack 2 → …). A second
    **Battery 2** widget watches another pack at the same time, e.g. a QuadPlane's forward and lift
    packs. See **[Batteries](../guides/batteries.md)**.

    ![The Battery widget](../assets/getting-started/widgets/battery.png){ width="156" }

??? note "GPS"
    Latitude / longitude, satellite count, fix type (colour-coded) and HDOP.

    ![The GPS widget](../assets/getting-started/widgets/gps.png){ width="156" }

??? note "RC Link"
    What the radio link reports: LQ, RSSI (% and dBm) and SNR on CRSF, SmartPort and INAV 9.1+; RSSI
    only on MAVLink, LTM and INAV before 9.1. Colour-coded by strength.

    ![The RC Link widget](../assets/getting-started/widgets/rclink.png){ width="156" }

??? note "Compass"
    The heading on a rotating rose. While moving, an amber **course-over-ground** bug on the rim (the
    gap to the nose is your crab angle); with reported wind, a blue **wind arrow** and the wind speed.

    ![The Compass widget](../assets/getting-started/widgets/compass.png){ width="252" }

??? note "Home"
    An arrow to home relative to the aircraft's heading, with distance and bearing. Appears once the
    flight controller has set home.

    ![The Home widget](../assets/getting-started/widgets/home.png){ width="156" }

??? note "Flight Mode"
    The flight mode by its exact name (*Angle*, *Cruise*, *RTL*, *FBW-A*, *QLoiter*, …) on a badge
    coloured by the mode's category, the same colours as the flight track. Active modifiers (AltHold,
    Heading, Soaring, Autoland, …) appear as chips beside it, and during a mission the badge shows the
    current target as **WP N/X**.

    | Colour | Mode category |
    |---|---|
    | green | stabilized |
    | yellow | altitude hold |
    | teal | position hold |
    | orange | cruise, land |
    | blue | mission, guided |
    | violet | RTH / return |
    | magenta | launch / takeoff |
    | red | failsafe |
    | grey | manual (light grey: acro) |

    ![The Flight Mode widget](../assets/getting-started/widgets/flightmode.png){ width="156" }

??? note "Live AGL"
    A side view of the terrain (a wide widget): the terrain flown over on the left, the **estimated**
    terrain ahead on the right, with a dashed projected flight line, so a ground intersection shows
    before it happens. Read-outs give **AGL** and the **minimum clearance ahead** (red when negative).

    ![The Live AGL widget](../assets/getting-started/widgets/liveagl.png){ width="492" }

??? note "Terrain Radar"
    A top-down, track-up terrain display in the style of an airliner's EGPWS: a forward fan coloured
    by clearance against your altitude, red where the ground reaches you. The fan reaches further the
    faster you fly. Its two buttons, the
    clearance scale (60 / 120 / 250 m) and **REL / PRED** (current altitude or the one your sink rate
    predicts), show only while the dock is in edit mode.

    ![The Terrain Radar widget](../assets/getting-started/widgets/terrainradar.png){ width="252" }

??? note "Weather"
    The forecast wind at your flight height from a weather model, relative to the nose, with a pointer
    home; the wide size adds the next 30, 60 and 90 minutes. Needs internet. See
    **[Telemetry & display](../guides/telemetry-and-display.md)**.

    ![The Weather widget](../assets/getting-started/widgets/weather.png){ width="252" }
    ![The Weather widget in its wide size](../assets/getting-started/widgets/weather_w.png){ width="492" }

??? note "Video"
    The live video feed as a widget. **Double-click** it to swap it with the map. Not available on
    iPhone at present. See **[Video](../guides/video.md)**.

    !!! example "SCREENSHOT PLACEHOLDER"
        **File:** `assets/getting-started/widgets/video.png` (new) · **Shows:** the Video widget in a dock · **State:** live stream · **Window:** desktop

## 5 · Map & its controls

The map fills the background and stays interactive, also with a panel open. A small cluster of
buttons sits in one **corner of the map** (5):

- **2D / 3D**: the flat map or the 3D globe. The button shows the mode you switch *to*.
- **Follow mode**: cycles **Free → Follow → Heading-up**.
- **Zoom + / −**, or the mouse wheel.

More in [Map controls](../guides/telemetry-and-display.md#map-controls) and the
**[3D map guide](../guides/map-3d.md)**.

## Status bar

The thin strip along the very **bottom**:

- **Left**: a connection dot (green connected, red not) and, once connected, the firmware, version and
  port (e.g. *INAV 8.0.0 on COM7*). When the aircraft stops sending while the link stays open, the dot
  blinks amber and the text reads **Reconnecting…**; see
  [Reconnecting](../guides/connecting.md#reconnecting).
- **Right**: the **arming state** (ARMED / DISARMED) while connected.

Errors (a failed connection, an import that did not work) show in a **red box** at the bottom edge,
above the status bar. It closes after **30 seconds**, or with its **✕**; the time does not run while
the pointer rests on it or while Kite is in the background. Messages from the flight controller appear in a banner at the top of the
map instead, see **[System messages](../guides/telemetry-and-display.md#system-messages)**.

## Kite on a phone

On a **phone** (Android or iPhone) Kite uses its own **landscape** layout: the map fills the screen,
and the rest floats over it. Tablets keep the desktop layout described above. What a phone or tablet
does differently beyond the layout is on **[Kite on Android, iPhone and iPad](mobile.md)**.

!!! example "SCREENSHOT PLACEHOLDER"
    **File:** `assets/getting-started/phone_layout.png` (new) · **Shows:** the phone layout · **State:** connected, widget column on page 1, one widget in each bottom slot, arming chip with sensor warning · **Window:** phone

- **No top bar, status bar or bottom dock.** The navigation rail's **☰** button sits in the top-left
  corner. The **arming state** sits in the bottom-left corner, with a **sensor warning** chip beside
  it that appears only while a sensor is amber or red.
- **Connecting**: tap the **🔗 chain-link** button at the top right of the map. The pop-out holds
  protocol and transport, the port / host / device, **Connect**, and **Relay**; tap anywhere else to
  close it. The button's dot is **green** while data flows, **amber** while connected without data
  and **red** when not connected.
- **Widget column** on the right edge: a grid of 4 rows and up to 2 columns, on **two pages** (swipe up
  or down). A small widget takes one cell, a large one 2 × 2, a wide one (Live AGL, Weather, Video)
  2 × 1; with only small widgets the column narrows to one cell. Widgets that no longer fit are
  switched off, and [Settings → Interface → HUD Widgets](../reference/settings.md#hud-widgets) tells
  you when the grid is full.
- **Three widget slots** on the bottom edge of the map: a larger one in the middle (square, or wide
  for Live AGL and Weather) and a smaller one on each side. Only the widgets you placed show, and an
  empty middle slot takes no room. The Video widget cannot go into a slot. On an Android phone the
  docked video window lies over the slots: park it with its button, or use the Video widget in the
  column when you want both.
- **Arranging widgets**: **long-press** a widget to enter edit mode, then hold a widget briefly and
  drag it: within the column, to the other page (hold it at the column's top or bottom edge, or
  flick), or into a slot (shown as dashed frames) and back. Nothing is stored before you let go: let
  go beside the column and every widget is back where it was. The corner button steps through the
  sizes. Tap the map to leave edit mode.
- **Map controls**: pinch to zoom (no zoom buttons). **Map search**, **2D / 3D** and **follow** sit at
  the bottom right of the map, next to the widget column.
- **Panels and the replay player** get the room they need: the wider panels (Logbook, Mission and the
  like) may extend over the widget column, and while the replay player shows its full controls on a
  narrow phone, the widget column slides aside until playback runs.
- **Video** shows in a docked window at the bottom right of the map instead of a floating window:
  see [Video on mobile](mobile.md#video).
- **The screen stays on while the aircraft is armed**, not while you wait disarmed on the ground, and
  arming does not wake a dark screen: see [The screen while you fly](mobile.md#the-screen-while-you-fly)
  for the exceptions and the setting that keeps it on.

## Where to go next

- Get linked up: **[Connecting](../guides/connecting.md)**.
- Make sense of the instruments: **[Telemetry & display](../guides/telemetry-and-display.md)**.
- Plan a flight: **[Missions](../guides/missions.md)**.
