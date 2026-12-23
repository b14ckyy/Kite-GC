# Batteries

The battery library tracks each of your packs — its spec, its **lifetime usage** and the flights it
flew. Like the [vehicle library](vehicles.md) it is part of the **[logbook](logbook.md)**: open it with
the **Batteries** button in the logbook toolbar.

A pack is identified by its **serial**, and flights link to a pack by that serial. A printed label or
sticker with the serial on the pack makes it easy to enter the right one after a flight.

## The pack list

The list is grouped by cell count and capacity and can be **searched** by serial, label, maker, model,
notes, connector and chemistry. **Group by** beside the title switches between **Cell count →
Capacity**, **Capacity → Cell count** and **Flat**. Packs in *storage* are collected in a **Storage**
group, retired and damaged ones in **Retired & Damaged**, both at the end.

Pick a pack to open its detail; the toolbar creates a new pack or imports one from a file. The detail
lists the pack's flights, and a click on one opens it in the Logbook.

![The battery library list and a pack's detail](../assets/guides/batteries/battery_manager.webp)
/// caption
The battery library: the grouped pack list (left) and the selected pack's detail — spec, computed
voltage / energy, lifetime totals and linked flights (right).
///

## The pack record

Each pack stores:

- **Serial** — the unique ID and the link key to flights (upper-case letters and digits).
- **Identity** — label, manufacturer, model, **status** (active, storage, retired, damaged), connector
  (XT60, XT90, …), in-service date and notes.
- **Spec** — **chemistry** (LiPo, Li-ion, …), **cell count**, **capacity** (mAh) and the discharge /
  charge **C-ratings**. From chemistry and cell count Kite shows the pack's **nominal / min / max
  voltage** and its **energy** (Wh).

For a set of identical packs, enter one and use **Duplicate** in its detail: the form for a new pack
opens with every value copied except the serial; the copy starts active, with no usage.

## Linking flights

You record the pack(s) you flew and the energy used on the **post-flight summary**; the link can be
edited later in the flight detail.

- **Several packs** — list their serials **comma-separated**, for a parallel pair or a multi-battery
  aircraft (see the per-instance telemetry in **[Telemetry & display](telemetry-and-display.md)**).
- Each pack then lists its linked flights and adds their energy to its lifetime totals.
- **Deleting a flight** — you can first **consolidate** its battery usage into the pack's lifetime
  totals, so the history is not lost. Deleting one record of a
  [linked pair](logbook.md#linked-flights-live-recording-and-onboard-log) whose records both name the
  pack adds nothing: the other record still carries the flight.

## Lifetime tracking

Each pack adds up **lifetime totals** — flight count, flight time, energy drawn (mAh) and charge /
cycle counts — from its linked flights. A flight that is in the logbook twice, recorded live and
imported from its log and [linked as a pair](logbook.md#linked-flights-live-recording-and-onboard-log),
counts once, with the values of the log. Beyond the flights:

- **+ Usage** (above the pack's details) — enter manual deltas, for example bench cycles or flights from
  before you used Kite.
- **Baseline** — set a starting point so the totals reflect the pack's whole life.

## Import & export

A **`.kbatt`** file moves a pack between installs or backs it up. On **export** you either keep just
the baseline or **consolidate** the linked flights into it; on **import** you get a preview, and if the
serial already exists you are asked to resolve it.

## The live battery widget

In flight, the **Battery** widget shows the live pack — voltage, current, power and charge — and on
multi-battery ArduPilot / PX4 aircraft it follows the highest-draw pack automatically. See
**[Telemetry & display](telemetry-and-display.md)**.

## Where to go next

- Where batteries link from: **[Flight logbook](logbook.md)**.
- The other logbook library: **[Vehicles](vehicles.md)**.
- The live readout: **[Telemetry & display](telemetry-and-display.md)**.
