# Mission fixtures

Input and recorded output of the mission golden master (`tools/helpers/mission-golden.mjs`). Every
file is synthetic and written by hand: no real flight data, no real missions. ArduPilot and PX4
missions sit around the SITL field (-35.3632, 149.1652), INAV missions around 47.0, 8.0.

| File | What it covers |
|---|---|
| `ardu-plane.waypoints` | Plane: take-off with coordinates, loiter turns, speed change, landing sequence; Kite's home line |
| `ardu-quadplane.waypoints` | QuadPlane: VTOL take-off at 0/0, both transitions, loiter to altitude, VTOL land |
| `ardu-copter.waypoints` | Copter: `DO_JUMP`, `JUMP_TAG` + `DO_JUMP_TAG`, ROI (201 and 195), splines, all loiter kinds, `DO_CHANGE_SPEED`, an item with autocontinue 0, a command the catalog does not know |
| `mp-style.waypoints` | Mission Planner layout: home line with 7-decimal coordinates and a 6-decimal altitude, items from seq 1, take-off at 0/0 |
| `kite-old.waypoints` | A file of older Kite versions: no home line, three-decimal altitudes, line 0 an absolute waypoint |
| `qgc-ardupilot.plan` | QGC `.plan` for ArduPilot: planned home, firmware and vehicle type, null params, a missing frame |
| `qgc-px4.plan` | QGC `.plan` for PX4 (VTOL): a survey with its generated items |
| `inav-*.inav.json` | INAV `Waypoint[]` (the `.mission` codec is Rust): a single mission, a set of three missions ending on 0xA5 with fly-by-home waypoints, mixed REL / AMSL altitudes |
| `golden.json` | The recorded result. Never edited by hand |

`mission-golden-entry.ts` lists every fixture and what runs on it, plus inline cases (command catalog,
take-off anchors, parser edge cases, route simulation). A new file here must be added there, or the run
fails.

The `(store-…)` sections come from `mission-golden-stores.ts`: step sequences on the INAV and ArduPilot
mission stores (selection, undo, provenance, INAV tabs, ArduPilot vehicle slots), each step with the store
events in publish order and the state after it. Sets are recorded in insertion order.
`mission-golden-tauri.ts` stands in for Tauri's `invoke`: it emulates the wire shape of the INAV mission
commands on one list, not the Rust store's renumbering and end flags.

```sh
npm run check:mission                 # compare with golden.json
npm run check:mission -- --update     # rewrite golden.json after an intended change, then review its diff
```
