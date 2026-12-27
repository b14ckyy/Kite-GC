// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// The active mission's start reference and its "L" marker (rule in helpers/startPoint.ts). Emits only on a
// change of kind or a move beyond the dead band: the vehicle position arrives per telemetry frame.

import { derived, readable, type Readable } from 'svelte/store';
import { autopilotSystem, type AutopilotSystem } from './autopilotSystem';
import { connection } from './connection';
import { telemetry } from './telemetry';
import { homePosition, type HomePosition } from './home';
import { launchPoint, mission, type LaunchPoint } from './mission';
import { arduLaunchPoint, arduMission, arduVehicleClass } from './missionArdupilot';
import { replayActive } from './missionView';
import { firstTakeoffIndices, type ClimbOutInput, type LatLon } from '$lib/helpers/arduTakeoffAnchor';
import {
  resolveStartReference, startMarkerOf, startRefChanged, validatedVehicle, type StartMarker, type StartReference,
} from '$lib/helpers/startPoint';

const DEAD_BAND_M = 5;

/** The reference of relative altitudes, terrain and warnings: FC home or replay start, else a validated vehicle
 *  position while connected, else the planned start point. */
export const startReference: Readable<StartReference | null> = readable<StartReference | null>(null, (set) => {
  let system: AutopilotSystem = 'inav';
  let connected = false;
  let vehicle: LatLon | null = null;
  let home: HomePosition | null = null;
  let inav: LaunchPoint | null = null;
  let mav: LatLon | null = null;
  let last: StartReference | null = null;
  let ready = false;
  const resolve = () => {
    const planned = system === 'inav' ? (inav && { lat: inav.lat, lon: inav.lng }) : mav;
    return home ? resolveStartReference(home, connected ? vehicle : null, planned) : null;
  };
  const update = () => {
    if (!ready) return;
    const next = resolve();
    if (!startRefChanged(last, next, DEAD_BAND_M)) return;
    last = next;
    set(next);
  };
  const unsubs = [
    autopilotSystem.subscribe((s) => { system = s; update(); }),
    connection.subscribe((c) => { connected = c.status === 'connected'; update(); }),
    telemetry.subscribe((t) => { vehicle = validatedVehicle(t); update(); }),
    homePosition.subscribe((h) => { home = h; update(); }),
    launchPoint.subscribe((p) => { inav = p; update(); }),
    arduLaunchPoint.subscribe((p) => { mav = p; update(); }),
  ];
  // A restarted readable still holds its last value: set it from the sources, changed or not.
  ready = true;
  last = resolve();
  set(last);
  return () => { for (const u of unsubs) u(); };
});

/** The "L" of a mission that has no other start marker: an ArduPilot first take-off is one, a PX4 take-off keeps
 *  its own place. Never in a replay. */
export const startMarker: Readable<StartMarker | null> = derived(
  [startReference, autopilotSystem, mission, arduMission, replayActive],
  ([ref, s, m, wps, replay]) => {
    const onMap = s === 'inav'
      ? m.waypoints.length > 0
      : wps.length > 0 && (s === 'px4' || firstTakeoffIndices(wps).length === 0);
    return startMarkerOf(ref, onMap && !replay);
  },
);

/** The live input of a PX4 plane's climb-out take-off (`arduPosContext`): the editor's class and the route start. */
export const arduClimbOut: Readable<ClimbOutInput> = derived(
  [arduVehicleClass, startReference],
  ([vehicleClass, ref]) => ({ vehicleClass, start: ref && { lat: ref.lat, lon: ref.lon } }),
);
