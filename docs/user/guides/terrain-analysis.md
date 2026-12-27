# Terrain & RF analysis

The **Terrain** tool plots the ground beneath your flight, a planned mission *or* a flown track, so you
can answer two questions before (or after) you fly:

- **Will I hit the ground?** The vertical clearance of your path over the terrain.
- **Will my radio link hold?** Where hills, trees and buildings shadow the link to the ground station.

It can also **correct waypoint altitudes** to hold a chosen ground clearance, and **mirror the chart
onto the map** so you see where a point of the profile is on the ground.

Open it from the **Terrain** tool on the navigation rail; it is always there and works for **INAV,
ArduPilot and PX4**.

!!! note "Needs elevation data"
    The terrain comes from an online elevation source. What was loaded stays in the
    **[Terrain Cache](../reference/settings.md#cache)**, so an area you analysed before also works
    offline. Out of coverage, or offline in a new area, the panel shows *Terrain data unavailable*.
    Everything here is a **planning and analysis aid**: it never commands the aircraft.

!!! warning "Data from external providers"
    Kite shows the elevation data as the source delivers it and cannot guarantee that it is accurate,
    complete or current. The model describes the ground, coarsely: trees, buildings, masts and power
    lines are not in it, and a ridge can be higher than the model says. Plan your clearance with a margin.

---

## Reading the profile

Two toggles in the header choose what the chart shows:

| Toggle | Option | What it shows |
|---|---|---|
| Mode | **Waypoints** | your *planned* mission along its legs. The markers are numbered as in the mission panel; on ArduPilot / PX4 the `DO_` items leave gaps (1, 2, 4, 5 …) |
| | **Track** | a *flown* flight: the live track while connected, or a flight loaded from the logbook (see [Track mode](#track-mode)) |
| Datum | **MSL** | absolute height above mean sea level, with the **RF loss field** (see [RF link analysis](#rf-link-analysis-msl-view)) |
| | **AGL** | height above the ground directly below, with the **line-of-sight clearance line** instead |

![Terrain analysis — flight path over the sampled ground profile](../assets/guides/safety/terrain_analysis.webp)
/// caption
The profile: your path (blue) over the sampled terrain (brown), with the clearance floor and any
below-clearance stretch flagged.
///

The chart draws:

- **Flight path** (blue): your mission or track altitude.
- **Terrain** (brown fill): the sampled ground.
- **Clearance floor** (dashed): the terrain **plus** your **Ground Clearance**. A stretch of the path
  below it is drawn red as **Below clearance**.
- **Logged RSSI** (Track mode, when the flight has it).
- **Jumps** (Waypoints mode, purple dashed): a `JUMP` in the mission is followed once. The leg back to
  its target is drawn and checked against the terrain like every other leg, and it counts for **Min
  clearance**. It ends in a **↩** marker with the number of the target; a vertical line then cuts the
  profile, and it continues from the waypoint before the jump, as the mission does once the jump is
  used up. Other common ground stations leave that leg out of their profile or run it on without a
  mark; here it is set apart, so you see which part of the profile only the jump flies.

Below the chart: **Min clearance** (⚠ when it breaks the floor), **Max climb** angle and **Distance**.
Hover the chart for distance, terrain, altitude and clearance at that point, with a marker on the map.
**Zoom** with the wheel, **pan** by dragging; **double-click** or **↻** resets the view. **Map** in the
header shrinks the panel to a strip above the 2D map (see [Map view](#map-view-the-chart-on-the-map)).

**Ground Clearance** sets the minimum height above ground you want to keep. It drives the clearance
floor and the below-clearance highlight, and it is the target of Terrain Correction.

---

## Terrain correction (Waypoints mode)

**Terrain Correction** adjusts your waypoint altitudes to hold the Ground Clearance target, on all three
flight stacks. Pick a mode:

| Mode | What it does | Use it for |
|---|---|---|
| **Off** | display only | |
| **Follow** | sets every waypoint in range to the target height above ground, then raises any leg that would still clip the terrain | a route that should keep a steady height above ground |
| **Check** | only **raises** waypoints below the target, never lowers one | a hand-planned mission that should be made safe, not reshaped |

A **green dashed line** previews the corrected path; the panel shows **Changed** (how many waypoints
move) and the resulting min clearance. The legs flown through a jump are corrected too; a waypoint the
route passes twice keeps one altitude. Tune it with:

- **Range (WP)**: limit the correction to a range of waypoint numbers. It covers the whole mission until
  you narrow it.
- **Fixed-wing**: also cap the **Climb angle** and **Descent angle**; the lower end of a leg that would
  be too steep is raised.
- **Add WP**: click the chart to set a marker on the path (a pin appears on the map), then add a
  waypoint there, for example on top of a ridge, and re-run the correction so the path hugs the terrain
  more tightly.

**Apply** writes the new altitudes into the mission. Two limits are shown rather than hidden:

- *Climb-angle limit forces some waypoints above the target clearance*: the fixed-wing angle cap won.
- *A leg between fixed waypoints stays below clearance*: moving one end cannot clear that leg. Raise the
  fixed waypoint, widen the range, or add a waypoint.

!!! note "How the corrected altitude is stored"
    INAV stores corrected waypoints as **AGL**, resolved to an absolute height from the terrain at
    upload. ArduPilot stores them in the **terrain** frame: the aircraft follows them as intended
    only with a terrain database on the flight controller. PX4 does not take that frame: there the
    corrected height is written as an **absolute** (AMSL) altitude.

---

## RF link analysis (MSL view)

**RF Link Analysis** estimates where terrain **shadows the radio link** between the aircraft and the
ground station. Switch on one or more methods and pick the **band** your link uses: **5.8 GHz**,
**2.4 GHz**, **900 MHz** or **433 MHz**.

| Method | What it models | Use it for |
|---|---|---|
| **LOS** | geometric line of sight: is the straight path blocked by terrain? (on / off) | a quick check whether a hill is in the way |
| **Fresnel** | knife-edge **diffraction** loss: a continuous loss that also covers partial blockage. Replaces LOS while both are on | the realistic picture |
| **Two-Ray** | ground-reflection **multipath**: interference lobes and nulls | low bands over flat terrain at long range, where it matters most |

- In the **MSL** view the result is a **loss rainbow** behind the profile (green = clear → red = heavily
  attenuated) **and** coloured **shadow wedges on the map**.
- In the **AGL** view only the **sightline clearance line** is drawn.
- **Clutter / vegetation** adds a height to the bare terrain for forest or small buildings. It tapers to
  zero at both ends (you launch from a clearing, the aircraft is airborne), so only clutter along the
  path blocks.
- **Logged RSSI** (Track mode, only when the flight carries RSSI) overlays the link strength actually
  recorded, to compare the model with reality.

**The origin** (the ground-station antenna) is the mission's
[start reference](missions.md#the-start-point) in Waypoints mode (on ArduPilot the first take-off where
the map shows it), and the **first fix** in Track mode. When there is none (no home, no GPS fix and no
waypoint with a position), a hint asks for a launch reference instead, because a wrong origin would
give misleading shadows.

!!! warning "What the estimate is — and isn't"
    This is a **terrain-only** estimate from the launch point. It **excludes** near-field effects,
    antenna pattern and aircraft attitude, and the two-ray null *depth* is approximate (the lobe
    *positions* are the trustworthy part). Treat it as a planning aid, not a link budget.

---

## Track mode

Track mode profiles a **flown** flight instead of a plan:

- **Live**: while connected, the current flight's track streams in and the profile grows in real time.
  **Follow** keeps the view on the latest fix.
- **Loaded**: open a flight from the **[logbook](logbook.md)** (or a blackbox / log) to analyse it
  afterwards. Its path is drawn on the sea-level heights of the
  [track export](logbook.md#exporting), so a flight recorded with heights relative to the arming
  point stands on the terrain of its launch point.

If the track carries **logged signal strength**, the **Logged RSSI** line plots it along the route, to
compare with the modelled link.

---

## Map view: the chart on the map

**Map** switches the panel to a wide strip so the **2D map stays visible** next to the profile. The
strip shows only the chart; mode, datum, ground clearance and the readouts are set in the full view,
so press **Map** again to change them.

![The terrain strip above the 2D map during a replay, with the replay player below it](../assets/guides/safety/terrain_strip_replay.webp)
/// caption
The strip during a replay: flight path, terrain and logged RSSI over the distance flown, the replay
player and the stick display below it.
///

![The strip in Waypoints and in Track mode](../assets/guides/safety/terrain_compact.webp)
/// caption
The strip in both modes: a planned mission across a mountain (top) and the live track in the climb
(bottom, following the aircraft).
///

![The strip in flight](../assets/guides/telemetry/terrain_live.webp)
/// caption
In flight: the strip in Track mode above the map, the Live AGL and Terrain Radar widgets with the
same ground ahead of the aircraft.
///

The strip ties chart and map together:

- **Hover** the chart: a dot tracks the matching point on the map.
- **Click** the chart: a **pin** drops on the map at that point and stays there after you close the
  panel. It is the same pin **Add WP** uses.
- With RF analysis on, the **shadow wedges** on the map show where the link is degraded, pointing out
  from the launch origin.

---

## Where to go next

- Keep clear of airspace too: **[Safety](safety.md)**.
- Plan the route first: **[Missions](missions.md)**.
- Review a flown flight: **[Logbook](logbook.md)**.
