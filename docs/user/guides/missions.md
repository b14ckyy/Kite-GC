# Missions

Kite's mission planner lets you draw a flight plan on the map, send it to the aircraft, and read one
back. It speaks three flight stacks — **INAV**, **ArduPilot** and **PX4** — and adapts the editor,
the icons and the file format to whichever one is active. This guide covers the shared concepts and
where the three differ; it doesn't drill into every individual waypoint type.

Open the planner from the **Mission** tool on the navigation rail.

## Choosing the flight stack

The planner always targets one stack at a time:

- **Connected** — the stack is **locked** to the connected aircraft (INAV / ArduPilot / PX4), detected
  automatically. You can't switch it by hand while connected.
- **Offline** — pick the stack yourself with the INAV / ArduPilot / PX4 selector so you can plan before
  you fly. For **ArduPilot** there's also a **vehicle-type** dropdown (Plane / Copter / QuadPlane /
  Rover / Boat / Sub), which tunes the available commands and icons. A `.plan` file, a `.kmission` or
  a library mission that names a vehicle type switches this dropdown to it (not while connected — the
  flight controller decides then).

If you connect to a different stack while a plan is loaded, Kite asks before discarding it.

![The flight-stack selector](../assets/guides/missions/system_selector.png)
/// caption
Pick the flight stack (and, for ArduPilot, the vehicle type) when planning offline; it locks to the
connected aircraft once you're linked.
///

## The core idea: main waypoints vs modifiers

Whatever the stack, a mission is an ordered list of items that fall into two kinds:

- **Main waypoints** have a **position on the map** — fly here, hold here, land here.
- **Modifiers** have **no position of their own**. They change the sequence or behaviour at that point.

How each stack names them:

- **INAV** — main: *Waypoint*, *PosHold*, *Land*, *Set POI*; modifiers: *Jump* (loop back N times),
  *RTH* (return to home), *Set Heading*. The editor's *Add modifier* list also offers **Fly By
  Home**: it inserts a waypoint with the FBH flag at the [launch point](#on-the-map), and the editor
  shows it in its own section (type Waypoint, PosHold or Land, and altitude).
- **ArduPilot / PX4** — the items are MAVLink commands: the **navigation** commands (take-off, waypoint,
  loiter, land, RTL…) are the main steps, and **DO_ / CONDITION_** commands are the modifiers. Commands
  that don't apply to the selected vehicle type get a soft **⚠** warning. They are never blocked, but
  **FC Upload** asks first (*Upload with unsupported commands?*, with their number).

The split is the same on all three, and it's what shapes the list and the map (below).

## How it's displayed

### In the waypoint list

- **Main waypoints** get a **numbered round badge** (1, 2, 3 …).
- **Modifiers** are shown **indented** under the point they follow. Their numbering depends on the
  stack: **INAV** leaves modifiers *unnumbered* (only main waypoints are counted), while **ArduPilot /
  PX4** number *every* item sequentially (modifiers included) — each matching how its flight controller
  counts mission items.
- A **Jump** is drawn as a repeat badge (**↺N**) linking back to its target.
- A **Jump the flight controller would not arm with** — its target does not exist, is not a
  waypoint, PosHold-time or Land, or is its own waypoint or the one next to it, or the jump is the
  first entry of the mission — is marked: the
  waypoint it hangs on gets a dashed red ring, its row in the list a **⚠**. **FC Upload** and
  **EEPROM Save** stay locked until it is corrected; saving to a file or the library still works,
  so a jump can name a waypoint you place later.

### On the map

Waypoints appear as **numbered teardrop markers** joined by the route line, with type-specific icons
(loiter circles for holds, a take-off / land marker, a Set-POI/ROI eye, a home marker, and so on). The
numbers on the map match the list.

**INAV launch point.** An orange **L** marker is the launch / home reference of an INAV plan. Kite
places it at the flight controller's home, else at the first waypoint, else at the map centre; drag it
to where you launch. REL altitudes are converted to and from AGL against it, and the terrain clearance
of a REL mission starts from it. The dashed line of an **RTH** modifier ends at it, and a Fly By Home
waypoint is placed on it. While the flight controller reports its home, the green **H** home marker
takes its place.

Loading a mission — from the flight controller, a file or the library — or switching the mission tab
frames it in the part of the 2D map that panels and widgets leave free, unless the map follows the
aircraft or a replay is running.

### Mission summary (footer)

Under the list a summary line shows the plan's **total distance** and **climb / descent**, plus — when
your waypoints set a cruise speed — an estimated **flight time**. (Without an explicit speed the time is
left out rather than guessed from an assumed cruise.) Next to it sit the waypoint count and the
provenance / **Modified** badges (below). This summary reads the same for INAV, ArduPilot and PX4.

### Numbering differs between stacks

This is the one difference worth remembering:

| Stack | Item 0 | Your waypoints |
|---|---|---|
| **INAV** | — | numbered **1 … N** (modifiers excluded from the count) |
| **ArduPilot** | **Home** — a fixed home slot, shown as a home marker, **not** an editable waypoint | start at **1** |
| **PX4** | no home slot — item 0 is already a real waypoint | numbered as the FC lists them |

So on an ArduPilot plan, "waypoint 1" is your first real point and the home item is managed for you (a
take-off is anchored on it). On PX4 there's no reserved home item at all.

## Altitudes

Each waypoint carries an altitude against a **reference**:

- **INAV** offers three modes: **REL** (relative to the home/launch point — the usual default), **AMSL**
  (absolute, above mean sea level) and **AGL** (above ground level / terrain-following). AGL is a
  **planning aid**: because INAV itself only stores REL/AMSL, Kite resolves each AGL point to an absolute
  altitude (using terrain elevation) when the mission is uploaded or exported.

    !!! warning "AGL needs terrain data"
        Without terrain data for a waypoint — no internet connection and the area not loaded before,
        or a location without elevation data such as open sea — an AGL altitude cannot be converted,
        and sent as it is the aircraft would fly it as a height above home. Kite therefore does not
        let that happen:

        - The altitude-mode button of such a waypoint leaves **AGL** out, and a pattern with
          altitudes above ground is not generated.
        - A mission that already has such a waypoint (a library mission or a `.kmission` opened
          offline) marks it with an **amber ring** on the map and an amber altitude in the list.
          **FC Upload**, **EEPROM Save** and saving a `.mission` file are locked, and the panel
          names the waypoint. **Save to library** stays available and keeps the AGL altitudes, so
          nothing is lost until the terrain data is back. Saving a `.mission` file is locked only
          for the mission that has such a waypoint; an upload sends all missions and is locked by
          any of them.
        - Kite asks for the terrain of an area once per session. If it was offline at that moment,
          **restart Kite** once the connection is back; the lock then clears.
        - Switching a waypoint between altitude modes converts its altitude with the terrain, so
          it stays at the same height. That conversion is a convenience: while the data for it is
          missing the mode still changes and the **number is kept as it is** — set the right value
          for the new mode yourself.
- **ArduPilot / PX4** set a MAVLink **altitude frame** per item — **relative** (to home), **absolute**
  (AMSL) or **terrain** (terrain-following).

!!! tip "Check your clearance"
    The **Terrain** tool plots the ground beneath a planned route so you can sanity-check above-ground
    clearance before you fly. See it alongside the mission.

## Building a mission

- **Add** points by clicking on the map, or click on a leg of the route to **insert** a waypoint
  there; **drag** a marker to move it. **Reorder** with the **▲ / ▼** buttons of the waypoint editor;
  on ArduPilot / PX4 you can also drag a row in the list — the waypoint moves together with its
  modifiers.
- **Edit** a point (type, altitude, parameters) from its popup or the list. The popup's number fields
  are the same **+ / −** fields as everywhere in Kite: click into one and the mouse wheel steps it.
  The **trash can** buttons remove the waypoint or one of its modifiers; a tap on the map closes the
  popup. A popup too tall for the map — several modifiers, a small screen — leaves its marker and
  **docks at the right edge** of the map, beside the widgets, where it scrolls; the map moves so the
  waypoint stays visible next to it.
- **Edit one waypoint without edit mode**: select it, then press the **pencil** button in the header
  of the detail box below the list. Its editor popup opens for this waypoint alone; markers still
  cannot be dragged and a click on the map adds nothing. Select another waypoint, tap the map or
  press the pencil again to close it.
- **Edit mode is 2D only; the pencil also works on the 3D map.** Switching edit mode on changes to
  the 2D map, and switching to the 3D map ends edit mode. With the pencil on the 3D map, the
  editor opens docked at the right edge and the free camera flies to the waypoint; a position is
  changed there through its fields. Batch Edit stays on the 2D map.
- **Click a waypoint in the list** (outside edit mode) to find it on the map: the map centres on it,
  or — when no part of the mission is in view — shows the whole mission. The 3D map does the same
  with its free camera.
- **A selected waypoint holds a follow camera.** While the 2D map follows the aircraft, selecting a
  waypoint — in the list, on the map, or by opening its editor — keeps the map on that waypoint
  instead, and a heading-up map stops turning. Deselect it (tap the map) or press the follow button, and the map is back on the aircraft.
- **Multi-select** (while **editing**) to act on several waypoints at once:
    - In the **list**: **Ctrl/⌘-click** rows to toggle them, **Shift-click** for an inclusive range, or
      tap a number **badge** to toggle a single one.
    - On the **map**: **tap a marker** to toggle it in or out of the selection — no modifier key needed,
      so it works on touchscreens. Tapping empty map clears the selection.
    - With more than one selected, **Batch Edit** opens by itself next to the waypoint picked last;
      a pick in the list moves the map to that waypoint. Closed with **✕** or **Esc**, it stays
      closed until the selection changes. Change the **altitude** and its **reference / frame** for the whole selection at once, and
      **attach an action** to every selected waypoint — an INAV **user-action** flag, or an
      ArduPilot / PX4 **`DO_` command** (speed change, camera trigger, servo, relay, …) — the same set
      as the single-waypoint editor's *Add modifier*. **Delete** the whole selection in one undoable step from the toolbar.
    - Works the same on **INAV, ArduPilot and PX4**.
    - **ArduPilot / PX4 only:** **Ctrl/⌘+A** selects every waypoint, and dragging one selected marker
      moves the whole selection. **Ctrl/⌘+drag** on the 2D map draws a selection box.
- **Undo / redo** (**Ctrl+Z** / **Ctrl+Y**, or **Ctrl+Shift+Z** to redo) and **clear** are available
  while editing.
- **Survey patterns** — generate an area scan instead of placing every leg by hand (see
  [Survey patterns](#survey-patterns) below).

![Editing a mission — the waypoint list and map](../assets/guides/missions/editing.png)
/// caption
Building a mission: the numbered waypoint list (main waypoints with indented modifiers) and the route
on the map.
///

## Survey patterns

Instead of placing every leg by hand, the **Pattern Generator** fills an area with a flight pattern and
**appends** it to the current mission. Turn on **Edit** mode, then click **Pattern**, pick a shape,
position it on the map (drag the centre / corners / radius handle, or move the polygon vertices), set the
parameters, and press **Generate & Append**.

![The Pattern Generator panel and a shape on the map](../assets/guides/missions/pattern_generator.png)
/// caption
The Pattern Generator: pick a shape, shape it on the map, set spacing / altitude / actions, then Generate & Append.
///

| Shape | Pattern |
|---|---|
| **Rectangle** / **Polygon** | Back-and-forth zig-zag (lawn striping) across the area |
| **Rectangle Lawnmower** / **Polygon Lawnmower** | Concentric inward loops following the outline |
| **Circle** | Concentric rings, outer → inner |
| **Spiral** | A single inward spiral |

A concave polygon is handled automatically (the lawnmower splits it into convex pieces).

### Defining the area on the map

Most of the shaping happens directly on the map:

- **Move the whole pattern** — drag the **centre handle**.
- **Rectangle** — drag a **corner** to resize.
- **Circle / Spiral** — drag the **radius handle**.
- **Polygon** — drag a **yellow corner** to move a vertex; click a **grey midpoint** to **add** a vertex;
  to **remove** one, drag a corner onto the red **"Drop here to delete vertex"** banner or **right-click**
  it (a polygon keeps at least three corners). A self-intersecting shape snaps back.

The pattern settings **persist**, so you can move the shape and press **Generate & Append** again to drop
**another** copy elsewhere — each Generate appends to the current mission.

### Key parameters

- **Line spacing** — distance between adjacent legs (your camera footprint / desired overlap).
- **Altitude** and **Speed** — applied to every generated waypoint.
- **Orientation** — rotates the pattern; for zig-zags you can rotate the **scan lines** independently of
  the shape.
- **Turn distance** (line patterns) — extends each leg *beyond* the area so a fixed-wing aircraft has
  room to turn and line up before the next leg. This is the only part that deliberately reaches outside
  the area; the shape itself is never enlarged.
- **Stay inside area** (polygon) — **off**: the scan crosses gaps in a concave area as one continuous
  serpentine; **on**: it fills each connected sub-region without flying across the gaps.
- Pattern-specific: **Ring points** (circle / spiral), **direction / start corner** (lawnmower).

### Triggering actions along the pattern (cameras, servos, …)

How you fire a camera (or a servo / relay) along the pattern depends on the flight stack, because the
firmwares model it differently:

| | INAV | ArduPilot / PX4 |
|---|---|---|
| **Mechanism** | **User Action** flags **UA 1–4** — a per-waypoint bitmask you program on the FC | **Action waypoints** — real `DO_` mission items inserted into the sequence |
| **In the panel** | Tick UA 1–4 for each slot | Pick a command per slot from a dropdown |
| **Choices** | Whatever you've mapped UA 1–4 to in INAV | **Camera Auto-Trigger**, **Take Photo**, **Aux Function**, **Set / Repeat Servo**, **Set / Repeat Relay** (PX4: its supported subset) |

The **slots** are the same idea on both: **Line Start** / **Line End** for the zig-zag shapes (e.g. start
the camera at the beginning of each scan leg, stop it at the end), and **Start** / **Track** / **End**
for the loop / ring / spiral shapes (first waypoint / every waypoint / last waypoint).

!!! tip "Mapping run on ArduPilot / PX4"
    Set **Line Start → Camera Auto-Trigger** with your trigger distance, and **Line End → Camera
    Auto-Trigger** with distance **0** (stop). The camera then fires along each leg and is off during the
    turns and any gap.

### While the generator is open

The existing mission stays **visible but non-interactive** — you can see it to plan where the pattern
attaches, but its waypoints can't be dragged or edited until you leave the generator (the same on all
three stacks). Generating **appends** the pattern as a **single undo step**, so one **Ctrl+Z** removes
the whole pattern. On INAV the 120-waypoint limit is checked, with the option to truncate.

## Sending it to the aircraft

| Action | INAV | ArduPilot / PX4 |
|---|---|---|
| **Upload** (GCS → FC) | over MSP | over MAVLink |
| **Download** (FC → GCS) | over MSP | over MAVLink |
| **Save to FC permanently** | **EEPROM save / load** (survives a power cycle) | — (the FC keeps the uploaded mission) |

Up- and downloads show an **"x of n"** progress counter as the waypoints transfer.

**When you connect, Kite offers the mission the aircraft holds.** On INAV it asks the flight
controller right after connecting and offers to download its mission, or to upload the one on the
map. On ArduPilot and PX4 Kite sends no request of its own: when the firmware reports the size of
its mission with the telemetry (seen with ArduPlane 4.7), Kite asks once per connection whether to
download it. A firmware that does not report the size is not asked about; use **Download** in the
mission panel there.

An INAV flight controller reached over a MAVLink-only radio link (**MSP/MAV**, INAV 10.0+) uses the
INAV column: Kite carries the MSP transfer inside the MAVLink stream, EEPROM save and multi-mission
included — see **[Connecting → INAV over MAVLink](connecting.md#inav-over-mavlink-mspmav)**.

After a download the plan is tagged **FC** (see provenance below); the mission you see is exactly what
the aircraft will fly. If the library already holds exactly this mission, it is tagged **DB** as well
and counts as that library entry — saving it again or linking it to a flight uses the entry instead of
creating a second one. For INAV this also holds for a mission planned with **AGL** altitudes: the
aircraft stores them converted to AMSL, Kite recognises the mission all the same and shows it as it is
in the library, with its AGL altitudes. The same holds for a `.mission` file you open. This needs the
terrain data of the mission's area.

## Files & the mission library

- **Save / load files** — INAV uses `.mission` (MultiWii XML); ArduPilot and PX4 use `.waypoints`
  (the QGroundControl-compatible plain-text format). Kite also **imports QGroundControl `.plan`
  files** (the only format modern QGC saves, so the usual hand-off in PX4 workflows). A Survey
  arrives as the waypoints QGC generated for it, camera commands included; the pattern itself is
  not kept. A command Kite has no editor for is listed with its number and uploaded unchanged. A
  pattern item that stores no waypoints is refused with a message — upload such a plan to the
  flight controller from QGC and download the mission in Kite. A plan's embedded geofence/rally
  sections are ignored. Saving from Kite produces `.waypoints`, which QGC can open. You can also
  drag a file onto the map.
- **Provenance badges** tell you where the loaded plan came from — **FC** (downloaded), **FILE** (opened
  from disk) or **DB** (from the library) — plus a **Modified** badge once you've edited it. Shown for
  all three stacks.

### The mission library (Mission Manager)

Save a plan into Kite's **library** to reuse it across sessions, then open the **Mission Manager** with
the **Manager** button on the mission toolbar (shown while edit mode is off) to browse them. Missions are grouped by **location** (named automatically from their coordinates) and can
be **searched**, **loaded to the map**, **exported** to a file, or **deleted** — with a warning when
flights still link to a mission you're removing. Saving **de-duplicates by content**, so re-saving an
unchanged plan won't pile up copies. There are **two export buttons**: **`.kmission`**, Kite's own
file with everything the entry holds (name, notes, target system, planned home, vehicle class) for
moving it to another Kite install, and the flight stack's own format (`.mission` / `.waypoints`) with
the waypoints only, for other tools. **Import** takes both, and QGroundControl `.plan` files. For a
`.mission`, `.waypoints` or `.plan` file it asks whether to **Load to map only** or **Import to
library** (which loads it on the map too). Importing a mission the library already has adds
nothing.

Click a mission to open its details: a preview, its **Name** and **Notes** (edit them and press **Save
name & notes**), the waypoint count, distance, altitudes, location, and the flights linked to it — click
one to open it in the Logbook. **Load to Map**, the two export buttons and the delete button sit at the
top of these details; a mission is deleted from there. With missions of more than one flight stack in
the library, a format filter next to **Import** shows one stack at a time. While an aircraft is
connected, a mission for another flight stack cannot be loaded (*Connected to a different autopilot —
disconnect to load this mission*).

Dropping files onto the window follows one rule: **`.kmission` files are always imported into the
library** — several at once if you like — while `.mission`, `.waypoints` and `.plan` files are only
loaded onto the map. A dropped `.kmission` is additionally shown on the map when the map holds no
mission (in either editor); with a vehicle connected, only when it is a mission for that vehicle's
flight stack. If the drop also contains a plain mission file, that one gets the map.

![The Mission Manager](../assets/guides/missions/mission_manager.png)
/// caption
The Mission Manager — your saved missions, grouped by location, ready to load to the map, export or delete.
///

!!! example "SCREENSHOT PLACEHOLDER"
    **File:** `assets/guides/missions/mission_manager.png` (replaces existing) · **Shows:** Mission Manager with an entry opened · **State:** detail toolbar with **Load to Map**, the two export buttons (`.mission` / `.waypoints` and `.kmission`) and the delete button; Name / Notes with **Save name & notes**; a linked flight in the list · **Window:** desktop

## Multiple missions (INAV)

INAV lets you keep **several missions** (up to nine) and switch between them with the mission tabs —
handy for storing alternates. Uploading sends **all** of them to the flight controller as one combined
mission set (and **EEPROM save** stores the whole set); downloading reads it back and splits it into the
separate tabs again — so a multi-mission round-trips cleanly. ArduPilot and PX4 work with a **single**
mission.

With more than one mission tab, the waypoint editor and Batch Edit show a **Move to mission** row
(while **editing**): pick the tab and press **Move**. The waypoint goes to the end of that mission
together with its modifiers and a Fly-by-Home waypoint attached to it. A **Jump** that moves along
is set to target waypoint 1, because its old target does not exist in the other mission — set it
again there.

**Save to library** asks, when more than one tab holds waypoints, whether to store **all missions as
one library entry** or only the mission of the current tab. In the Mission Manager such an entry
carries a **MULTI** badge; its preview draws every mission in its own colour, and the arrows in the
preview step through the missions one by one. **Loading it to the map replaces every mission tab**
(Kite asks first when tabs would be lost), and exporting it writes one `.mission` file with all
missions. Opening a `.mission` file that holds several missions fills the tabs the same way. **Save**
to a file from the panel still writes the current tab only. Linking a flight in the logbook always
links the mission of the open tab, not the whole set.

## Staying clear of airspace

If the aircraft has **geozones** (INAV) or a **geofence** (ArduPilot / PX4) set, Kite can check your
plan against them and warn about waypoints that breach a no-fly area. See **[Safety](safety.md)**.

## Where to go next

- Watch the mission fly: **[Telemetry & display](telemetry-and-display.md)**.
- Keep clear of terrain and airspace: **[Safety](safety.md)**.
- 3D preview of the route: **[3D map](map-3d.md)**.
