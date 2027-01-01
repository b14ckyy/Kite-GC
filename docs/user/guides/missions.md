# Missions

Kite's mission planner lets you draw a flight plan on the map, send it to the aircraft and read one
back. It works with **INAV**, **ArduPilot** and **PX4** and adapts the editor, the icons and the file
format to the active one. This guide covers the shared concepts and where the three differ, not every
single waypoint type.

Open the planner from the **Mission** tool on the navigation rail. It is always there, so you can plan
without an aircraft connected.

## Choosing the flight stack

- **While connected**, it is locked to the aircraft (INAV / ArduPilot / PX4), detected automatically.
- **Offline**, pick it with the INAV / ArduPilot / PX4 selector. For **ArduPilot** a **vehicle type**
  dropdown (Plane / Copter / QuadPlane / Rover / Boat / Sub) sets which commands and icons are offered.
  A `.plan` file, a `.kmission` or a library mission that names a vehicle type switches the dropdown to
  it.

If you connect to another stack while a plan is loaded, Kite asks before discarding it.

![The flight-stack selector](../assets/guides/missions/system_selector.webp)
/// caption
Pick the flight stack (and, for ArduPilot, the vehicle type) when planning offline; it locks to the
connected aircraft once you're linked.
///

## The idea: main waypoints and modifiers

A mission is an ordered list of two kinds of items:

- **Main waypoints** have a **position on the map**: fly here, hold here, land here.
- **Modifiers** have **no position of their own**. They change the sequence or the behaviour at the
  point they follow.

| Stack | Main waypoints | Modifiers |
|---|---|---|
| **INAV** | *Waypoint*, *PosHold*, *Land*, *Set POI* | *Jump* (loop back N times), *RTH* (return to home), *Set Heading* |
| **ArduPilot / PX4** | the MAVLink navigation commands: take-off, waypoint, loiter, land, RTL … | `DO_` and `CONDITION_` commands |

On INAV the editor's *Add modifier* list also offers **Fly By Home**: it inserts a waypoint with the FBH
flag at the [start reference](#the-start-point), and the editor shows it in its own section (type
Waypoint, PosHold or Land, and altitude).

### In the list and on the map

In the list, main waypoints get a numbered badge and modifiers are indented under the point they
follow; a *Jump* shows as **↺N**. The numbers on the map match the list. The summary under the list
shows the total distance, climb / descent when all waypoints share one altitude reference (REL or AMSL),
and a flight time only when your waypoints set a cruise speed (it is not guessed).

Numbering differs per stack; each counts the way its flight controller does:

| Stack | Home item | Numbering |
|---|---|---|
| **INAV** | none | main waypoints **1 … N**; modifiers have no number |
| **ArduPilot** | item 0 is **Home**: a fixed slot shown as the home marker, **not** an editable waypoint; see [Take-off and start point on ArduPilot and PX4](#take-off-and-start-point-on-ardupilot-and-px4) | every item, modifiers included, from **1** |
| **PX4** | none: item 0 is already a real waypoint | every item, modifiers included, as the flight controller lists them |

### The start point

Every plan has one **start point**: where you plan to launch, on INAV, ArduPilot and PX4 alike. Until
Kite knows something better it measures from there. This **start reference** is the base of relative
altitudes and their conversion to and from AGL, of the terrain clearance, of the heights in the 3D view
and of [Terrain Analysis](terrain-analysis.md). An orange dashed line runs from it to the first waypoint;
on INAV an RTH modifier's dashed line ends at it and a Fly By Home waypoint is placed on it.

| Situation | Start reference | On the map |
|---|---|---|
| **Not connected**, or connected without a home and without a 3D GPS fix | the start point | the orange **L**: **drag it to where you launch**, also outside edit mode |
| **Connected with a 3D fix**, before the flight controller reports its home | the aircraft's position | the **L** at the aircraft; it cannot be dragged |
| **The flight controller has reported its home** (at the latest when it arms with a fix) | home | the green **H**, no **L** |
| **Replay** | the start of the replayed flight | the **H** at that start, no **L** |

Home is only what the flight controller reports, or a replay's start: the start point is never shown
as home, and the Home widget shows N/A until then. A live position never moves the start point: after
a disconnect the **L** is back where you planned it. On ArduPilot a mission that begins with a take-off
shows no **L**: the take-off marker stands for the start point, see
[below](#take-off-and-start-point-on-ardupilot-and-px4).

How the start point comes and goes:

- **It appears with the first waypoint**: on ArduPilot at a first take-off that has coordinates,
  otherwise at the first waypoint with a position, also while an aircraft is connected (a mission is
  often planned for another place than where the aircraft sits). Without a waypoint there is none.
- **It is saved with the mission**: in the library and its exports, in a `.mission` file and as the
  home line of a `.waypoints` file. The flight controller's home is never saved in its place. Moved
  alone, **Save to library** writes it into the entry that holds the mission.
- **Loading a mission brings its start point back.** A mission that carries none, such as a download
  from the flight controller, gets a new one by the rule above; a download that matches a library entry
  takes that entry's.
- **It goes with the last waypoint**: **Clear** removes it (on INAV once no mission tab holds a
  waypoint any more), and **undo** brings it back. Moving it alone is no undo step, and the mission does
  not count as changed by it.
- **One for the whole plan**: on INAV every mission tab shares it.

### Take-off and start point on ArduPilot and PX4

ArduPilot does not fly to a take-off item's position: the aircraft climbs where it stands and then heads
for the next waypoint. Kite shows the take-off where it will happen:

| Situation | On the 2D map |
|---|---|
| **Not connected**, or connected before the aircraft reports its position or home | the take-off marker at the [start point](#the-start-point). **Drag it to where you plan to launch**, also outside edit mode: the drag moves the start point. The mission does not count as changed by it, and the editor has no coordinate fields: the coordinates are not flown |
| **Connected, disarmed** | a small round take-off marker under the aircraft |
| **Armed** | the green **H** home marker stands for the take-off; the path starts there |

A take-off later in the mission, after a landing, is shown at the item before it. In the 3D view a
take-off is drawn at its climb altitude above that spot. The same goes for any other item **without a
position** (0°/0°), such as a landing or a loiter "where the aircraft is": ArduPilot does it in place, so
Kite shows it at the item before it.

On ArduPilot, turning a waypoint into the mission's take-off puts it on the start point.

**PX4 is different:** the take-off keeps its own coordinates, and the **L** marks the start point next
to it. What the take-off means depends on the vehicle type:

| Vehicle type | Take-off item | On the map |
|---|---|---|
| **Plane** | PX4 climbs out towards it until it reaches the take-off altitude, then turns for the next item: the take-off sets only the climb-out direction | the route runs from the start reference straight to the next item; a thin dashed line points from the start to the take-off marker. The mission distance, the library distance and [Terrain Analysis](terrain-analysis.md) count the route the same way |
| **Multicopter, VTOL** and every other type | PX4 flies to it after the climb: an ordinary waypoint | the take-off marker is a point of the route |

The plane rule applies when the vehicle type is **Plane**: the connected aircraft's, offline the one
set for ArduPilot (see [Choosing the flight stack](#choosing-the-flight-stack)).

**Switching the planner between ArduPilot and PX4** puts the first take-off onto the start point, in
both directions and as one undo step; the start point stays. After a switch from ArduPilot to PX4 a
message reminds you to check the take-off: where it sits, or on a plane which way it should climb out.

PX4 knows no item **without a position**: a take-off or waypoint at 0°/0°, as some ground stations save
it, is shown at 0°/0° and the mission panel warns about it, because PX4 would fly there. Give it
coordinates in the waypoint editor.

**PX4 can require a take-off or a landing.** By default a PX4 plane or VTOL does not arm in Mission mode
for a mission without a landing item (its parameter `MIS_TKO_LAND_REQ`); an RTL or a loiter at the end does
not count. While such an aircraft is connected, the mission panel warns when the mission on the map lacks
what that parameter asks for. Nothing is blocked: the upload goes through either way.

## Altitudes

Each waypoint has an altitude against a **reference**:

| Stack | References |
|---|---|
| **INAV** | **REL** relative to home, planned from the [start reference](#the-start-point) (the usual default) · **AMSL** above mean sea level · **AGL** above ground (terrain-following) |
| **ArduPilot / PX4** | **REL** relative to home · **AMSL** above mean sea level · **AGL** above ground · on ArduPilot also **TRN**, the flight controller's own terrain frame |

**AGL is a planning aid on every flight stack**: Kite keeps the AGL value in the planner, the library
and `.kmission` files, and converts each AGL point to an absolute (AMSL) altitude from the terrain when
the mission is uploaded or saved as a `.mission` / `.waypoints` file. A library mission downloaded again is
recognised and shown with its AGL altitudes (see [Sending it to the aircraft](#sending-it-to-the-aircraft)).

**TRN** (ArduPilot only) is the MAVLink terrain frame, sent as it is: the flight controller flies it from
terrain data on its SD card. Without that data it refuses to arm in its default setup, and a plane flies such a
waypoint as a height above home. PX4 does not take the terrain frame and refuses the upload. While a mission holds
a TRN waypoint, the panel shows a note until a pre-sync ran or the aircraft is armed; nothing is blocked.

**Kite supplies the terrain data.** Whenever the flight controller asks for a piece it is missing, Kite sends it,
before and during the flight. After the upload of a mission with a TRN leg (disarmed) Kite asks how to go on:

- **Pre-sync** loads the terrain along those legs onto the SD card right away. A bar in the Mission panel shows
  the progress; uploads and downloads wait until it is through or cancelled, editing stays open. Afterwards the flight needs no link for it.
- **Stream** leaves it to the flight: the flight controller fetches what is missing on the way, as long as the
  link holds.

The question is skipped when the terrain legs have not changed since the last pre-sync of that flight controller.
A flight controller without an SD card, or with `TERRAIN_ENABLE` off, cannot take terrain data; Kite says so.

A leg that **ends at a TRN waypoint** is flown along the ground, not as a straight line, and Kite draws the
estimated path: on the map with a short white mark every 150 m, in 3D with a thin line down to the
ground at each mark, and in the [terrain profile](terrain-analysis.md) with the clearance taken from it.
A plane climbs early before rising ground and is held by its climb and sink rate; a copter follows the ground
directly. Offline the path uses ArduPilot's default settings, and after a mission upload or download with a plane
connected the flight controller's own. It is an estimate without wind; ArduPlane 4.5 and older fly such legs differently.

A **take-off** item is never AGL or TRN: its altitude-mode button switches between REL and AMSL only. An
altitude may be **negative** (a waypoint below home, after a launch from a hill); on ArduPilot / PX4 a
take-off keeps a height above 0.

!!! warning "AGL needs terrain data"
    Without terrain data for a waypoint (offline and the area not loaded before, or a place without
    elevation data such as open sea) an AGL altitude cannot be converted. Sent as it is, the aircraft
    would fly it as a height above home. Kite does not let that happen:

    - The altitude-mode button of such a waypoint leaves **AGL** out, and a pattern with altitudes
      above ground is not generated.
    - A waypoint that already has one (a library mission or a `.kmission` opened offline) gets an
      **amber ring** on the map and an amber altitude in the list, and the panel names it. **FC
      Upload**, **EEPROM Save** (INAV) and saving a `.mission` / `.waypoints` file are locked. On INAV
      the `.mission` lock applies to the mission that has such a waypoint; an upload sends all missions
      and is locked by any of them.
    - **Save to library** stays available and keeps the AGL altitudes, so nothing is lost until the
      terrain data is back.
    - Kite asks for the terrain of an area once per session. If it was offline then, **restart Kite**
      once the connection is back; the lock then clears.
    - Switching a waypoint to another altitude mode converts its altitude with the terrain, so it
      stays at the same height. Between REL and AMSL the mode still changes without terrain data
      and the **number is kept as it is**: set the right value yourself. An **AGL** waypoint
      without terrain data **keeps AGL**: its button says why and does not switch.

A **fly-by-home** waypoint is flown over home, so its AGL altitude is a height above home: Kite sends it
as REL with the same number and needs no terrain data for it.

!!! tip "Check your clearance"
    The **Terrain** tool plots the ground beneath a planned route, so you can check the clearance
    above ground before you fly. See **[Terrain & RF analysis](terrain-analysis.md)**.

## Building a mission

Press **Edit** in the mission toolbar to switch edit mode on, then:

- **Add** a waypoint by clicking the map, or click a leg of the route to **insert** one there; the new
  waypoint is selected and its editor opens. **Drag** a marker to move it.
- **Edit** a waypoint (type, altitude, parameters) in its popup or in the list. The **trash can**
  buttons in the popup remove the waypoint or one of its modifiers.
- **Reorder** with **▲ / ▼** in the waypoint editor; the waypoint moves together with its modifiers.
- **Switch the altitude reference** of a waypoint (or of a selection in the batch editor) and Kite
  converts the number, so the waypoint stays at the same height, on every flight stack. Without the
  terrain data it needs for that, the reference changes and the number is kept; an AGL waypoint
  [stays AGL](#altitudes).
- **Undo / redo** with **Ctrl+Z** / **Ctrl+Y** (or **Ctrl+Shift+Z**); **clear** removes the whole
  mission.
- **Survey patterns** fill an area for you, see [below](#survey-patterns).

**One waypoint without edit mode:** select it, then press the **pencil** in the header of the detail box
below the list. Its popup opens for this waypoint alone; markers stay where they are and a click on the
map adds nothing.

**Edit mode and Batch Edit work on the 2D map only.** Switching edit mode on changes to the 2D map;
switching to the 3D map ends edit mode. The pencil works on the 3D map too; there you change a position
through its fields.

**A selected waypoint holds the map.** While the 2D map follows the aircraft, selecting a waypoint keeps
the map on the waypoint instead, and a heading-up map stops turning. Tap the map to deselect, or press
the follow button, to get back to the aircraft.

![Editing a mission — the waypoint list and map](../assets/guides/missions/editing.webp)
/// caption
Building a mission: the numbered waypoint list (main waypoints with indented modifiers) and the route
on the map.
///

![Editing an ArduPilot mission](../assets/guides/missions/editing_ardupilot.webp)
/// caption
The same on ArduPilot: its own waypoint types, the waypoint editor open on the map and the transfer
buttons of that flight stack.
///

### Several waypoints at once

While editing, select several waypoints to change them together. This works the same on INAV,
ArduPilot and PX4.

| Where | How |
|---|---|
| **List** | **Ctrl/⌘-click** toggles a row, **Shift-click** selects a range, a tap on a number badge toggles one |
| **Map** | a tap on a marker toggles it (no modifier key, so it works on a touchscreen); a tap on empty map clears the selection; **Ctrl/⌘+drag** on the 2D map draws a selection box |
| **List and map** | **Ctrl/⌘+A** selects every waypoint; dragging one selected marker moves them all |

With more than one waypoint selected, **Batch Edit** opens next to the waypoint picked last. It sets:

- the **altitude** and its **reference / frame** for the whole selection;
- an **action on every selected waypoint**: an INAV **user-action** flag, or an ArduPilot / PX4
  `DO_` command (speed change, camera trigger, servo, relay …), the same set as *Add modifier*.

Closed with **✕** or **Esc**, Batch Edit stays closed until the selection changes.

**Delete** in the toolbar removes the whole selection in one undoable step.

## Survey patterns

The **Pattern Generator** fills an area with a flight pattern and **appends** it to the current mission.

1. In edit mode, click **Pattern** and pick a shape.
2. Place and shape it on the map (see below).
3. Set the parameters and, if you need them, the actions.
4. Press **Generate & Append**.

![The Pattern Generator panel and a shape on the map](../assets/guides/missions/pattern_generator.webp)
/// caption
The Pattern Generator: pick a shape, shape it on the map, set spacing / altitude / actions, then Generate & Append.
///

![The Polygon Lawnmower pattern](../assets/guides/missions/pattern_polygon_lawnmower.webp)
/// caption
The same area with **Polygon Lawnmower**.
///

![The Spiral pattern](../assets/guides/missions/pattern_circle.webp)
/// caption
A **Spiral**: radius, ring points and line spacing set its turns.
///

![A pattern appended to a mission](../assets/guides/missions/pattern_appended.webp)
/// caption
After **Generate & Append**: the waypoints of the pattern follow the existing mission, in the list and
on the map.
///

| Shape | Pattern |
|---|---|
| **Rectangle** / **Polygon** | back-and-forth zig-zag (lawn striping) across the area; the usual choice for photo mapping |
| **Rectangle Lawnmower** / **Polygon Lawnmower** | concentric inward loops following the outline |
| **Circle (Stepped)** | concentric rings, outer → inner |
| **Spiral** | a single inward spiral |

A concave polygon works too.

**Shaping it on the map:**

- **Move the whole pattern**: drag the **centre handle**.
- **Rectangle**: drag a **corner**. **Circle / Spiral**: drag the **radius handle**.
- **Polygon**: drag a **yellow corner** to move it, click a **grey midpoint** to add a corner. To
  remove a corner, drag it onto the red **"Drop here to delete vertex"** banner or right-click it. A
  polygon keeps at least three corners; a self-intersecting shape snaps back.

The settings stay, so you can move the shape and press **Generate & Append** again to add **another**
copy elsewhere.

**Parameters:**

| Parameter | What it does |
|---|---|
| **Line Spacing** | distance between adjacent legs: set it from your camera footprint and the overlap you want |
| **Base Altitude**, **Base Speed** | applied to every generated waypoint |
| **Area Orientation**, **Track Orientation** | rotate the pattern; on a zig-zag the scan lines can be rotated apart from the shape |
| **Turn Distance** (line patterns) | extends each leg **beyond** the area so a fixed-wing aircraft has room to turn and line up for the next leg. The only part that reaches outside the area; the shape itself is never enlarged |
| **Stay inside area** (polygon) | **off**: the scan crosses gaps in a concave area as one continuous serpentine · **on**: each connected part is filled without flying across the gaps |
| **Ring Points** (circle / spiral), direction / start corner (lawnmower) | shape-specific |

### Triggering a camera or servo along the pattern

The firmwares model this differently:

| | INAV | ArduPilot / PX4 |
|---|---|---|
| **Mechanism** | **User Action** flags **UA 1–4** per waypoint; what they do you program on the flight controller | **action waypoints**: real `DO_` mission items inserted into the sequence |
| **In the panel** | tick UA 1–4 for each slot | pick a command per slot |
| **Choices** | whatever you mapped UA 1–4 to in INAV | **Camera Auto-Trigger**, **Take Photo**, **Aux Function**, **Set / Repeat Servo**, **Set / Repeat Relay** (PX4: its supported subset) |

The **slots** are the same on both: **Line Start** / **Line End** on the zig-zag shapes (for example
start the camera at the beginning of each scan leg, stop it at the end), and **Start** / **Track** /
**End** on the loop, ring and spiral shapes (first waypoint / every waypoint / last waypoint).

!!! tip "Mapping run on ArduPilot / PX4"
    Set **Line Start → Camera Auto-Trigger** with your trigger distance, and **Line End → Camera
    Auto-Trigger** with distance **0** (stop). The camera then fires along each leg and is off during the
    turns and any gap.

While the generator is open, the existing mission stays visible but cannot be edited. The pattern is
appended as a **single undo step**: one **Ctrl+Z** removes it. On INAV the 120-waypoint limit is
checked, with the option to truncate.

## Turn preview for fixed wing

With a fixed-wing aircraft connected, the map draws a thin white line at each corner of the mission: the
turn the aircraft will fly there, instead of the sharp corner of the planned legs. It is on the 2D and the
3D map and needs nothing set up: Kite reads the few settings the turn depends on from the flight
controller, once per connection, when a mission with at least two waypoints is on the map.

The preview is a planning aid for the scale of a mission, not a prediction. It assumes still air and one
planning speed per leg, and leaves the aircraft's roll behaviour out. In wind, and on an aircraft that is
not tuned well, the flown track differs.

| Flight stack | What the line shows | Planning speed |
|---|---|---|
| **INAV 10** and newer | the turn of the configured waypoint turn mode (`nav_fw_wp_turn_mode`): cut inside the corner, fly over, fly over and return to the leg (with waypoint tracking on), or fly into the next leg. The radius follows from the speed and `nav_fw_bank_angle` | the waypoint's own speed where it has one, else `fw_reference_airspeed` |
| **INAV 7 to 9** | the turn of `nav_fw_wp_turn_smoothing`: off = fly over, ON = around the waypoint on the loiter radius, ON-CUT = an early turn towards the next waypoint. With waypoint tracking on (`nav_fw_wp_tracking_accuracy`) the turn ends on the leg where there is room for it, without it the line points at the next waypoint | `fw_reference_airspeed` |
| **ArduPlane** | the turn from where ArduPlane switches to the next waypoint (`WP_RADIUS` or the L1 distance, whichever is shorter, less for course changes under 90°; a waypoint's own acceptance radius replaces it), flown with the L1 steering (`NAVL1_PERIOD`, `NAVL1_DAMPING`) up to the roll limit (`ROLL_LIMIT_DEG`), until it is back on the leg | the last speed change before the leg, else `AIRSPEED_CRUISE` |
| **PX4** (fixed wing) | the turn from PX4's switch distance (from `NPFG_PERIOD`, `NPFG_DAMPING` and the speed), steered onto the next leg up to the roll limit (`FW_R_LIM`) | the last speed change before the leg, else `FW_AIRSPD_TRIM` |

On ArduPlane and PX4 the line is dashed: these flight stacks do not plan a turn. They switch to the next
leg and steer onto it, so the line is the result of their steering rule at the planning speed (on PX4 a
simplified form of it): at higher
speed and sharp corners it swings out beyond the next leg before it comes back. How quickly the aircraft
rolls is not part of it.

A preview line shows only where the flight leaves the planned legs: it ends where the aircraft is back on
the leg, at the next waypoint where it heads straight for that, or abeam the next waypoint where ArduPlane
or PX4 have not reached the leg by then. The terrain analysis keeps to the planned legs: the terrain data
is too coarse for the difference.

No turn is drawn at a course change of 30° or less (INAV), at hold, loiter, take-off and landing items, at
the last waypoint, on a multirotor or an ArduPilot QuadPlane, and without a connected flight controller. A changed setting
on the flight controller shows after the next connect. **Fixed-wing turn preview** in *Settings → Map →
Mission Control* switches the line off.

## Sending it to the aircraft

| Action | INAV | ArduPilot / PX4 |
|---|---|---|
| **FC Upload** (GCS → FC) | over MSP | over MAVLink |
| **FC Download** (FC → GCS) | over MSP | over MAVLink |
| **Clear FC mission** (the red bin next to **FC Upload**) | replaces the mission in memory with a single RTH waypoint | removes the mission |
| **Keep it over a power cycle** | **EEPROM Save** / **EEPROM Load** | nothing to do: the FC keeps the uploaded mission |

**When you connect, Kite offers the mission the aircraft holds.** On INAV it asks the flight controller
right after connecting and offers to download its mission, or to upload the one on the map. On ArduPilot
and PX4 Kite sends no request of its own: when the firmware reports the size of its mission with the
telemetry (seen with ArduPlane 4.7), Kite asks once per connection whether to download it. With a
firmware that does not report it, use **FC Download**.

An INAV flight controller reached over a MAVLink-only radio link (**MSP/MAV**, INAV 10.0+) uses the
INAV column, EEPROM save and multiple missions included; see
**[Connecting → INAV over MAVLink](connecting.md#inav-over-mavlink-mspmav)**.

**What holds an upload back:**

- **A Jump the flight controller would not arm with**: its target does not exist, is not a Waypoint,
  PosHold with a time or Land, is its own waypoint or the one next to it, or the jump is the first entry
  of the mission. The waypoint it hangs on gets a dashed red ring, its row a **⚠**. **FC Upload** and
  **EEPROM Save** stay locked until it is corrected. Saving to a file or the library still works, so a
  jump can name a waypoint you place later.
- **An AGL waypoint without terrain data**, see [Altitudes](#altitudes).
- **ArduPilot / PX4:** a command that does not apply to the selected vehicle type is marked **⚠**, and
  a banner above the list gives their number. The upload is not blocked: whether the flight controller
  refuses or skips such a command depends on its firmware.
- **INAV in flight:** the flight controller takes no waypoints while its waypoint mode is active (before
  INAV 8.0: while it is armed). **FC Upload** and **Clear FC mission** are locked then, and **EEPROM Save**
  while armed. The upload offered at connect is refused with the same reason.
- **Not connected:** the transfer buttons are greyed; their tooltip names the reason.

**Clear FC mission** asks first, then removes the mission the aircraft holds. The mission in the planner
stays, only its **FC** tag goes. ArduPilot and PX4 delete their mission (geofence and rally points stay);
ArduPilot refuses while it is flying the mission, and on PX4 the button is locked in that case. INAV has no
command for an empty mission, so Kite replaces the mission in its memory with a single Return-to-Home
waypoint; missions saved in the EEPROM are not changed.

**After a download** the plan is tagged **FC**: what you see is exactly what the aircraft will fly. If
the library already holds this mission, it is tagged **DB** as well and counts as that library entry:
saving it again or linking it to a flight uses the entry instead of creating a second one. This also
works for a mission planned with **AGL** altitudes, which the aircraft stores as AMSL: Kite recognises it
and shows it as it is in the library, with its AGL altitudes. On INAV the same holds for a `.mission`
file you open. This needs the terrain data of the mission's area.

On ArduPilot the aircraft keeps only part of what a mission item can carry: a timed loiter has a
direction but no radius, a plane's waypoint no hold time, and most values are stored as whole numbers.
Kite sends and compares that stored form, so a library mission is still recognised when it comes back
from the aircraft, and the waypoint editor offers only the fields ArduPilot keeps for the selected
vehicle type.

## Files & the mission library

**Open** and **Save** in the mission panel read and write files; you can also drag a file onto the map.

Before a file, a library entry, a download from the flight controller or the linked mission of a logbook
flight replaces a mission that is saved nowhere (it has no filled **FILE**, **DB** or **FC** badge), Kite asks
first: **Discard**, **Save to library** or **Cancel**.

| Format | For | |
|---|---|---|
| `.mission` (MultiWii XML) | INAV | open and save |
| `.waypoints` (QGroundControl-compatible plain text) | ArduPilot / PX4 | open and save; QGroundControl opens it |
| `.plan` (QGroundControl) | ArduPilot / PX4 | import only: the only format current QGroundControl saves, so the usual hand-off in PX4 workflows |
| `.kmission` | all three | Kite's own library file, see [below](#the-mission-library-mission-manager) |

The first line of a `.waypoints` file is the **home position**, as Mission Planner and MAVProxy write
it. **Save** in the mission panel and the export from the library write the mission's
[start point](#the-start-point) there, else the position of the first waypoint. On import that line is
not a waypoint: it becomes the mission's start point, on ArduPilot and PX4, as does a `.plan` file's
planned home position.

All formats at a glance: **[File formats](../reference/file-formats.md#missions)**. A `.plan` file comes
in with these limits:

- A **Survey** arrives as the waypoints QGroundControl generated for it, camera commands included; the
  pattern itself is not kept.
- A command Kite has no editor for is listed with its number and uploaded unchanged.
- A pattern item that stores no waypoints is refused with a message. Upload such a plan to the flight
  controller from QGroundControl, then use **FC Download** in Kite.
- Embedded geofence and rally sections are ignored.

**Provenance badges** show where the plan on screen is held: **FC** (downloaded or uploaded), **FILE**
(opened from or saved to disk) and **DB** (the library). Each badge has two looks:

- **Filled**: the plan is identical to that source.
- **Dashed outline**: the plan came from there and was edited since. A dashed **FC** badge means an upload
  is due; saving with a dashed **DB** badge offers to overwrite that entry (a single tab of an INAV mission
  set is saved as a new entry).

Undoing back to the synced plan fills the badge again; on INAV, undoing an added or removed tab drops the
**FC** badge. Loading another plan or downloading from the flight
controller replaces the plan, so the badges of the old one go instead of turning dashed. **Modified** marks
a plan that has no source at all: drawn fresh and not yet saved or uploaded.

The **FC** badge is also the confirmation of a transfer: it appears after a download or an upload that went
through and goes out when an upload fails or the connection ends. It compares with the last transfer, not
live with the flight controller. A download from a flight
controller without a mission leaves the planner empty and says so in a line below the buttons.

### The mission library (Mission Manager)

**Save to library** keeps a plan in Kite for later; saving de-duplicates by content, so re-saving an
unchanged plan adds no copy. The **Manager** button on the mission toolbar (shown while edit mode is
off) opens the **Mission Manager**:

- Missions are grouped by **location** (named from their coordinates). The
  groups open closed; click a place to see its missions. With missions of more than one flight stack in
  the library, a format filter next to **Import** shows one stack at a time. It starts on the flight
  stack the planner is set to; pick another or **All** to see the rest.
- **Click a mission** for its details: a preview, **Name** and **Notes** (edit them and press **Save
  name & notes**), the waypoint count, distance, altitudes, location, and the flights linked to it. A
  click on a flight opens it in the Logbook.
- At the top of the details: **Load to Map**, the two export buttons and delete. Deleting warns when
  flights still link to the mission.
- While an aircraft is connected, a mission for another flight stack cannot be loaded (*Connected to a
  different autopilot — disconnect to load this mission*). ArduPilot and PX4 share one editor, so an
  entry of the one loads with a vehicle of the other connected.
- An entry belongs to the flight stack it was saved for. The same plan saved under ArduPilot and under
  PX4 gives two entries; **Save to library** on an entry of the other one adds a new entry and leaves
  the original as it is.

| Export | Holds | Use it for |
|---|---|---|
| **`.kmission`** | everything the entry holds: name, notes, target system, start point, vehicle class | moving the mission to another Kite installation |
| **`.mission` / `.waypoints`** | the waypoints (a `.waypoints` also the start point as its home line) | other tools |

**Import** takes both kinds and QGroundControl `.plan` files. For a `.mission`, `.waypoints` or `.plan`
file it asks whether to **Load to map only** or **Import to library**; importing saves the mission and
leaves the map as it is. A `.waypoints` file names no flight stack: it is imported for PX4 while the PX4
editor is active, else for ArduPilot.
Importing a mission the library already has adds nothing.

**Dropping files onto the window:** `.kmission` files are always imported into the library, several at
once if you like; `.mission`, `.waypoints` and `.plan` files are only loaded onto the map. A dropped
`.kmission` is also shown on the map when the map holds no mission (in either editor); with a vehicle
connected, only when it is a mission for that vehicle's flight stack. If the drop also contains a plain
mission file, that one gets the map. On the desktop, while you drag, the window is marked with what
the drop does: **Add to the mission library** for `.kmission` files, **Add to the mission library and
load the mission** when a plain mission file comes with them, **Load mission** for a plain mission file
alone.

![The Mission Manager](../assets/guides/missions/mission_manager.webp)
/// caption
The Mission Manager — your saved missions, grouped by location, ready to load to the map, export or delete.
///

## Multiple missions (INAV)

INAV keeps **up to nine missions**, one per mission tab, for example to store alternates. ArduPilot and
PX4 work with a **single** mission.

- **FC Upload** sends all of them as one combined mission set, and **EEPROM Save** stores the whole
  set. **FC Download** reads it back and splits it into the tabs again.
- **Move to mission** (while editing, with more than one tab) in the waypoint editor and in Batch Edit:
  pick the tab and press **Move**. The waypoint goes to the end of that mission together with its
  modifiers and a Fly By Home waypoint attached to it. A **Jump** that moves along is set to target
  waypoint 1, because its old target does not exist in the other mission: set it again there.
- **Save to library**, when more than one tab holds waypoints, asks whether to store **all missions as
  one library entry** or only the mission of the current tab. Such an entry carries a **MULTI** badge
  in the Mission Manager; its preview draws every mission in its own colour, and the arrows in the
  preview step through them.
- **Loading a multi-mission entry replaces every mission tab** (Kite asks first when tabs would be
  lost). Opening a `.mission` file with several missions fills the tabs the same way, and exporting
  the entry writes one `.mission` file with all missions.
- **Save** to a file from the panel writes the **current tab only**.
- Linking a flight in the logbook links the mission of the **open tab**, not the whole set.

## Staying clear of airspace

If the aircraft has INAV **geozones** set, Kite checks your plan against them while you edit and marks
the legs that breach a no-fly area. A geofence (ArduPilot / PX4) is drawn on the map but not checked
yet. See
**[Safety → Plan-vs-airspace check](safety.md#plan-vs-airspace-check)**.

## Settings

Under **[Settings → Map → Mission Control](../reference/settings.md#mission-control)**:

| Setting | What it does | Default |
|---|---|---|
| **Default WP Altitude** | the altitude new waypoints get when you place them | 50 m |
| **Default PH Time** | the loiter time of a new PosHold waypoint | 30 s |

## Where to go next

- Watch the mission fly: **[Telemetry & display](telemetry-and-display.md)**.
- Keep clear of terrain and airspace: **[Safety](safety.md)**.
- 3D preview of the route: **[3D map](map-3d.md)**.
