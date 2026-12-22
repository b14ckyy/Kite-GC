# Safety

This page covers the features that keep an aircraft out of trouble: **terrain clearance**, **keep-in /
keep-out areas** and **automatic landing / return**. Most of them are *editors* for settings that live
on the flight controller: Kite reads them, lets you change them on the map and writes them back. The
flight controller does the enforcing in flight.

- **Geozones, geofence and rally points** are edited in the **Airspace** tool. It is on the navigation
  rail while a flight controller that has them is connected, or while the
  [Airspace Manager](airspace.md) is switched on.
- **Safe homes and autoland** are edited in the **Safe Home Manager**, opened from the **Mission** tool.
- **Terrain clearance** is the **Terrain** tool, always on the rail.

!!! warning "These are previews, not the last word"
    Kite's checks help you catch mistakes before you fly, but the flight controller is what actually
    enforces fences, geozones and landings. Always confirm the configuration on the FC and test
    conservatively.

What you get depends on the flight stack, because the three firmwares model safety differently:

| Capability | INAV | ArduPilot / PX4 |
|---|---|---|
| Keep-in / keep-out areas | **Geozones** | **Geofence** |
| Divert / return locations | safe homes | **Rally points** |
| Automatic landing | **Safe Home + fixed-wing autoland**, per-site editor | through a flight mode (Land / RTL) |
| Terrain clearance preview and correction | ✓ | ✓ |
| Plan-vs-airspace check | ✓ | ✓ |

---

## Terrain clearance

The simplest safety check is **"will I hit the ground?"** The **Terrain** tool plots the ground beneath
a planned route or a flown track against your path and flags every stretch below your **clearance
floor**.
A `JUMP` in the mission is followed: the leg it flies back is part of the check.

![Terrain analysis — flight path over the sampled ground profile](../assets/guides/safety/terrain_analysis.webp)
/// caption
The Terrain tool: your route (or track) plotted over the ground beneath it, with the clearance floor and
any below-clearance stretches flagged.
///

It is a planning aid that needs elevation data and never commands the aircraft. It can also **correct
waypoint altitudes** to hold your clearance target and analyse the **radio link** against the terrain;
see **[Terrain & RF analysis](terrain-analysis.md)**.

---

## Keep-in & keep-out areas

Both firmware families let you define areas the aircraft should stay inside (**inclusion / flight
zones**) or out of (**exclusion / no-fly zones**). Kite edits them on the map and uploads them. The
colours are the same throughout Kite: **inclusion = blue**, **exclusion = amber**.

The two models differ in where the limits live:

| | INAV geozones | ArduPilot / PX4 geofence |
|---|---|---|
| Shapes | circle, polygon | circle, polygon; ArduPilot adds an optional return point |
| Altitude limits | per zone: a lower and an upper altitude | global parameters for the whole fence |
| Breach action | per zone | one global action |
| Saving | writes, stores and **reboots** the FC | no reboot |

So with INAV, different areas can have different ceilings and reactions; on the MAVLink side a fence is
*geometry plus one global rule*. If you fly both, plan around that.

**Editing works the same for both:**

1. Open the **Airspace** tool and its settings view (gear button). The editors of the connected flight
   controller sit at the top; with the Airspace Manager switched off, the panel opens in this view.
2. Add a **Circle** or **Polygon**.
3. Switch on **Edit on map**, then drag the handles, click an edge to insert a vertex, or type exact
   coordinates in the popup.
4. Set the zone's details in the panel (below), then **Save to FC**. **Revert** drops unsaved changes.

### INAV — Geozones

Geozones are INAV's onboard airspace fences, from firmware **8.0**. They show as the **Geozones** map
layer (on by default, and always shown while you edit a mission). They work over a direct MSP link and
over INAV's MSP-over-MAVLink link (**MSP/MAV**, see
[Connecting](connecting.md#inav-over-mavlink-mspmav)).

| Setting | Values |
|---|---|
| **Type** | **Inclusive (FZ)**: flight zone, keep in · **Exclusive (NFZ)**: no-fly zone, keep out |
| **Lower altitude**, **Upper altitude** | the zone's altitude band; upper `0` = no limit |
| **Reference** | **AGL** (above launch) or **AMSL** |
| **Action** | what the FC does at the boundary: **None**, **Avoid**, **Position hold** or **RTH** |

On the map the **colour** shows the type and the **line** the action. A zone the FC enforces is
also filled:

| Action | Line | **Inclusive** (blue) | **Exclusive** (amber) |
|---|---|---|---|
| **None** | thin, dashed | outline only | outline only |
| **Avoid** | thin, solid | outline only | filled |
| **Position hold** | thick, solid | outline only | filled |
| **RTH** | thick, solid | filled | filled |

INAV enforces the zones itself: it steers around no-fly zones in self-levelling modes and plans an RTH
path that avoids them. Up to **63 zones**, sharing a pool of **126 vertices**, fit on the FC.

![The Geozones editor and zones on the map](../assets/guides/safety/geozones.webp)
/// caption
Geozones in the Airspace Manager: the zone list (type, altitude band, action) and the blue inclusion /
amber exclusion areas on the map.
///

**Editing is locked while armed**, because geozones only change with a reboot.

**Saving** checks the zones first (valid shapes, zone and vertex limits, a sensible altitude band), then
writes every zone to the FC, stores it to EEPROM and **reboots** the flight controller: geozones only
take effect after a restart.

- **Direct link:** the link drops and reconnects.
- **MSP/MAV link:** the connection usually survives the restart, so Kite watches the flight controller
  go quiet and answer again. If it cannot see that, the panel shows *Saved to the FC, but the restart
  was not confirmed — power-cycle the FC to activate the zones*. On a slow MSP/MAV link Kite does not
  watch the restart (see [Connecting](connecting.md#inav-over-mavlink-mspmav)).
- **If the write fails** (a link hiccup, a timeout, a zone the FC refuses), the error is shown under the
  save button, and the zones on the FC may then not match the panel.

### ArduPilot / PX4 — Geofence

ArduPilot and PX4 expose a geofence over MAVLink: **Inclusion (keep in)** or **Exclusion (keep out)**,
circle or polygon, shown as the **Geofence** layer. Kite reads and writes the core global parameters in
the panel's **Fence parameters** block, with the right names for the connected autopilot:

- **ArduPilot**: fence enable, breach action, max altitude, home radius, min altitude and margin.
- **PX4**: fence action, max horizontal and max vertical distance.

**Saving** uploads the fence and writes the fence parameters you changed; no reboot is needed.
Parameters Kite could not write are listed as a warning under the save button; the zones are on the
vehicle by then. A fence or rally-point save that fails outright shows its error in the same place.

**The geofence and rally points stay editable while armed**, so a vehicle that a fence or rally setup
keeps in a loiter can be freed in flight.

### Rally points (ArduPilot / PX4)

**Rally points** are alternate return / divert locations the flight controller can use instead of home,
for example for RTL. Kite edits them in the same panel: green **R** markers you drag on the map, each
with a position and an altitude, plus the rally parameters **Use limit** and **Include home**. They load
on connect and upload on save.

![Geofence and rally points on an ArduPilot link](../assets/guides/safety/geofence_rally.webp)
/// caption
Geofence and rally points on an ArduPilot link: the fence zones with their parameters, the rally
points below them, both drawn on the map.
///

INAV has no rally points: it returns to home or to a [safe home](#automatic-landing-safe-home-autoland-inav).

---

## Automatic landing — Safe Home & Autoland (INAV)

A **safe home** is a stored landing site. For fixed wings, INAV (**7.1+**) can fly a complete
**wind-aware automatic landing** there on RTH: loiter, downwind, base, final, glide and flare. Kite is
the editor for both.

On ArduPilot and PX4 this works differently: multirotors and VTOLs land automatically on a Land / RTL
command, and fixed wings autoland only as part of a preloaded mission, so there is no per-site landing
editor.

Open it from the **Mission** tool: the INAV mission panel has a **home** button that opens the **Safe
Home Manager**.

| | Needs |
|---|---|
| **Display**: safe homes and their guard rings, downloaded on every connect and drawn on the map | any connected INAV |
| **Editing and the autoland configuration** | **INAV 7.1+**; validated through 10.0, a newer version shows a hint |

Both work over a direct MSP link and over an **MSP/MAV** link (see
[Connecting](connecting.md#inav-over-mavlink-mspmav)).

![The Safe Home Manager](../assets/guides/safety/safe_home_manager.webp)
/// caption
The Safe Home Manager: the eight safe-home slots, one open with its approach settings, and the approach
drawn on the map. The amber line is the hint for a firmware newer than the validated range.
///

### Setting up a safe home

There are **eight** slots. Set a slot's **position** by dragging it on the map, typing coordinates, or
with **Set here** (the map centre). When autoland is available, each slot also has its own
**approach**:

| Setting | What it sets |
|---|---|
| **Approach alt** / **Land alt** | the height of the pattern entry and of the touchdown |
| **Approach turn** | a **Left** or **Right** circuit |
| **Heading 1** / **Heading 2** | the allowed landing directions. Each allows the opposite heading too, unless marked **Excl.** (that direction only); `0` disables it. INAV picks the one most into wind |
| **Altitudes are sea-level (AMSL)** | this site's altitudes are AMSL instead of relative; switching it converts the values with the terrain elevation at the point |

**Clear safehome** empties a slot. **Show on map** in the toolbar hides or shows the overlay.

### The autoland configuration

The collapsible **Autoland Config** box holds the global approach parameters: **Approach length**,
**Pitch-to-Throttle Modifier**, **Glide alt** and **Glide pitch**, and, only if the aircraft has a
**rangefinder**, **Flare alt** and **Flare pitch** (without a rangefinder there is no flare phase).

### On the map

For each enabled safe home Kite draws, on the 2D and the 3D map:

- the **safe-home marker** (a green / grey "H"),
- a **green max-distance ring** (the `safehome_max_distance` guard), **only while disarmed**,
- a **yellow loiter ring** at the approach altitude,
- the **approach path** as a real descent: level downwind, a step down on base, then a straight final
  to the touchdown point (downwind and base blue, final orange).

### Saving

Edits build up in a working copy: nothing is live until **Save to FC**, which writes the whole package
(safe homes, approaches and autoland settings) to the FC and saves it to EEPROM in one go. **Revert**
drops your unsaved changes.

---

## Plan-vs-airspace check

With **INAV geozones** set, Kite checks your **planned mission** against them automatically while you
edit it. An ArduPilot / PX4 geofence is drawn on the map, but the mission is not checked against it
yet; that check follows in a later update. The results are **hints, never a blocker**:

- a warning bar above the waypoint list, for example *Launch/Home is inside a No-Flight-Zone*, *Mission
  path may cross a No-Flight-Zone*, *Mission path leaves the inclusion zone*;
- the **offending legs drawn red** on the 2D and 3D maps.

The check is **altitude-aware**: a leg that passes *over* a zone's ceiling or *under* an exclusion zone
is not flagged. Inclusion zones are only checked when your launch / home sits inside one, as INAV does.

![A mission flagged against a no-fly zone](../assets/guides/safety/mission_check.webp)
/// caption
The plan-vs-airspace check: a warning bar and red legs where the route would breach a zone.
///

## Where to go next

- Plan a route that respects all this: **[Missions](missions.md)**.
- See the approach and zones in 3D: **[3D map](map-3d.md)**.
- Aeronautical airspace (airports, obstacles) lives in the same panel: **[Airspace Manager](airspace.md)**.
