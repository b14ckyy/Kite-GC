# Vehicles

The vehicle library is a catalogue of your aircraft — a structured **build sheet** for each one, plus
its flight history. It is part of the **[logbook](logbook.md)**: open it with the **Vehicles** button in
the logbook toolbar.

Every flight stores the vehicle it belongs to. Kite recognises it when the flight is saved, by the
flight controller's **FC hardware ID** or by its **craft name**, so the library fills itself in as you
fly.

## The vehicle list

Vehicles are grouped by **type** and can be **searched** by name, craft name, model, type, notes, flight
controller, FC hardware ID or custom sensor. Pick one to open its build sheet; the toolbar also creates
a new vehicle and imports one from a file. While connected over INAV or MAVLink, the
[UAV Info panel](telemetry-and-display.md#uav-info-panel) saves the connected craft here in one click
(**Save to vehicle library**).

![The vehicle library list](../assets/guides/vehicles/vehicle-manager.webp)
/// caption
The vehicle library — your aircraft grouped by type, with search and per-vehicle build sheets.
///

## The build sheet

Fill in as much or as little as you like:

- **Identity** — name, **craft name** (a link key, see [Linking flights](#linking-flights)), **type**
  (fixed-wing, flying-wing, VTOL, multirotor, tricopter, helicopter, rover, boat, other) and **status**
  (active, storage, retired, damaged, **crashed**), plus a header **image** and free-form notes.
- **Airframe** — model, wingspan, length, all-up weight and dry weight.
- **Propulsion** — motors, propellers, ESC, and a recommended battery (cells / capacity).
- **Radio, FPV & datalink** — receiver, video transmitter, camera, gimbal camera, datalink.
- **Sensors** — switches for GPS, RTK, compass, airspeed, rangefinder and optical-flow, plus your own
  **custom sensors** (an ESC temperature probe, a current sensor …): **+** in the edit form adds one,
  with a new name or one you already use on another vehicle. Names are up to 24 characters, each once
  per vehicle; click a sensor's chip in the form to remove it.
- **Flight controller** — model, manufacturer, firmware and version, whether blackbox is available, and
  the **FC hardware ID**, the first key flights are recognised by. It is filled in automatically when
  the vehicle is created from the connected craft via the UAV Info panel.

**The type is more than a label:** when the vehicle carries the FC hardware ID of the connected flight
controller, it sets the [vehicle type](telemetry-and-display.md) Kite uses on that link. *Other* leaves
it to the detection.

![A vehicle build sheet with stats and linked flights](../assets/guides/vehicles/vehicle-manager_details.webp)
/// caption
A build sheet: image header, structured specs, lifetime stats and the flights linked to this aircraft.
///

The sheet shows the vehicle's **lifetime totals** (flight count, time, distance), its records and its
linked flights; a click on a flight opens it in the Logbook.

## Linking flights

When a flight is saved — a live recording, a log import or a `.kflight` import — Kite looks for its
vehicle in this order:

1. the vehicle whose **FC hardware ID** is the one the flight was flown with,
2. else the vehicle whose **craft name** matches the flight's (ignoring case and surrounding spaces).

If several vehicles match, the newest one wins. **When unsure, the flight stays unassigned:** a flight
with an FC ID is never linked by craft name to a vehicle that stores a *different* FC ID (a swapped
flight controller, or a second aircraft with the same name). You decide on the post-flight summary, or
later in the logbook.

The flight keeps the FC ID it was flown with and its recorded craft name (unless you correct the name
with the pencil in the logbook). The link to the vehicle is stored next to them and can be changed at
any time.

What each source reports:

| Source | Reports | Good to know |
|---|---|---|
| **INAV** (also over **MSP/MAV**) | craft name and FC ID | |
| **ArduPilot / PX4** | FC ID, no craft name | Pick the vehicle once on the post-flight summary and let Kite store the FC ID in it: from then on its flights are recognised by themselves. Picking the vehicle later in the logbook links only that one flight. |
| **Imported logs** | no FC ID | They link by craft name. |
| Telemetry-only links, **INAV over plain MAVLink** (without MSP/MAV), simulators that report a placeholder instead of a real ID (INAV SITL, PX4 SITL as system ID 1) | no FC ID | |

### After a flight

The post-flight summary shows the vehicle the flight was recognised as, with a picker to choose another
one or none. After **Save** Kite asks when the choice raises a question:

| Situation | Kite offers |
|---|---|
| The vehicle has **no FC ID yet**, the flight has one | **Store FC ID**. Earlier flights flown with this FC ID or the vehicle's craft name that belong to no vehicle are linked too. |
| The vehicle has a **different FC ID** | **FC swapped — replace ID** (the vehicle keeps its earlier flights and gets this one) · **Create new vehicle** (a second aircraft with the same craft name) · **Leave unassigned** (link it later in the logbook) |
| **No vehicle** matched | **Create vehicle**: opens the Manager pre-filled from the flight; the flight belongs to the new vehicle once it is saved. Not offered for a flight with neither a craft name nor an FC ID. |

### Rules that keep the links clean

- **An FC ID belongs to one vehicle.** When **Store FC ID** or **replace ID** gives a vehicle an FC ID
  another vehicle stores, the question names that vehicle, and answering yes removes the ID there.
  Entering such an FC ID on a build sheet, or importing a `.kvehicle` that carries one, asks first
  whether to move it — Cancel saves nothing. **Save to vehicle library** in the UAV Info panel never
  creates a second vehicle with an FC ID that is already in the library.
- **Existing flights are re-linked only with your OK.** After you create a vehicle (from the
  post-flight summary, from a flight in the logbook, with **Save to vehicle library** or by a
  `.kvehicle` import), change its craft name, or enter an FC ID on a vehicle that had none, Kite counts
  the logged flights without a vehicle that were flown with its craft name or FC ID and asks whether to
  link them. A flight flown with a different FC ID is never counted by its craft name.
- **Swapped the flight controller?** Replace the FC ID on the build sheet: the earlier flights stay
  with the vehicle, and the new FC's flights are recognised by the new ID. Kite asks only when flights
  flown with the new FC ID are already in the logbook without a vehicle, and offers to link those.
- **A linked pair counts once.** A flight that is in the logbook as a
  [linked pair](logbook.md#linked-flights-live-recording-and-onboard-log) — recorded live and imported
  from its log — counts once in the totals and the records, with the values of the log (a live
  recording can lack what the link did not carry).
- **A `.kflight` export does not carry the link** (the library is local); importing it recognises the
  vehicle again in the receiving library.

## INAV extras

When an **INAV** flight controller is connected and disarmed:

- **Write to FC** — writes the build sheet's craft name to the FC, so its future flights carry the same
  craft name as the vehicle.
- **Adopt FC lifetime stats** — reads the FC's onboard `stats` totals (if the feature is enabled) and
  stages them as the vehicle's **lifetime baseline**. Once saved, they are added to the logbook flights,
  so the totals reflect the airframe's whole life, including flights from before you used Kite.

## Duplicating, deleting, moving

- **Duplicate** in a vehicle's detail opens the form for a new vehicle with the build sheet and image
  copied, for a second aircraft of the same build. The **craft name** and the **FC hardware ID** stay
  empty, because they identify one aircraft; the copy starts as active with no flights and no lifetime
  baseline.
- **Deleting a vehicle never deletes flights.** With linked flights, the dialog offers to **transfer**
  them to another vehicle first (when an aircraft is replaced and its pilot keeps the history), or to
  **delete without transfer**: the flights stay in the logbook and belong to no vehicle.
- **Import & export** — a **`.kvehicle`** file moves a vehicle between installs or backs it up. Export
  the open vehicle, or import one with a preview before it is added. The lifetime baseline travels with
  the file.

## Where to go next

- Where vehicles link from: **[Flight logbook](logbook.md)**.
- The other logbook library: **[Batteries](batteries.md)**.
