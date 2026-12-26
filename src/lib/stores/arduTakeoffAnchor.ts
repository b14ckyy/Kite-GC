// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// The live anchor of the ArduPilot first take-off (rule in helpers/arduTakeoffAnchor.ts), fed from the
// connection, telemetry and home. Emits only on a change of kind or a move beyond the dead band: consumers
// re-render on it, and the vehicle position arrives per telemetry frame.

import { derived, readable, type Readable } from 'svelte/store';
import { autopilotSystem } from './autopilotContext';
import { connection } from './connection';
import { telemetry } from './telemetry';
import { homePosition } from './home';
import { arduMission, arduLaunchPoint } from './missionArdupilot';
import { replayActive } from './missionView';
import { isArmed, isValidGpsCoordinate } from '$lib/helpers/telemetry';
import {
  resolveArduTakeoffAnchor, anchorChanged, arduTakeoffPositions, firstTakeoffPos, firstTakeoffIndices, distanceM,
  type ArduAnchorInputs, type ArduTakeoffAnchor, type ArduTakeoffFallback, type LatLon,
} from '$lib/helpers/arduTakeoffAnchor';

function anchorStore(deadBandM: number): Readable<ArduTakeoffAnchor | null> {
  return readable<ArduTakeoffAnchor | null>(null, (set) => {
  const inp: ArduAnchorInputs = { system: 'inav', connected: false, statusSeen: false, armed: false, fcHome: null, vehicle: null };
  let last: ArduTakeoffAnchor | null = null;
  let ready = false;
  const update = () => {
    if (!ready) return;
    const next = resolveArduTakeoffAnchor(inp);
    if (!anchorChanged(last, next, deadBandM)) return;
    last = next;
    set(next);
  };
  const unsubs = [
    autopilotSystem.subscribe((s) => { inp.system = s; update(); }),
    connection.subscribe((c) => { inp.connected = c.status === 'connected'; update(); }),
    homePosition.subscribe((h) => {
      inp.fcHome = h.set && h.source === 'fc' ? { lat: h.lat, lon: h.lon } : null;
      update();
    }),
    telemetry.subscribe((t) => {
      inp.statusSeen = t.statusSeen;
      inp.armed = isArmed(t.armingFlags, t.lastUpdate);
      inp.vehicle = t.lastUpdate > 0 && isValidGpsCoordinate(t.lat, t.lon) ? { lat: t.lat, lon: t.lon } : null;
      update();
    }),
  ];
  // A restarted readable still holds its last value: set it from the sources, changed or not.
  ready = true;
  last = resolveArduTakeoffAnchor(inp);
  set(last);
  return () => { for (const u of unsubs) u(); };
  });
}

export const arduTakeoffAnchor = anchorStore(0.5);
/** For consumers that pay per move (a terrain profile over IPC): the take-off may lag by this band. */
export const arduTakeoffAnchorCoarse = anchorStore(5);

const sameLatLon = (a: LatLon | null, b: LatLon | null) => a === b || (!!a && !!b && a.lat === b.lat && a.lon === b.lon);

/** The no-anchor fallback for `arduTakeoffPositions`; emits only when a point changes (FC home re-sends
 *  would otherwise re-render every consumer). */
export const arduTakeoffFallback: Readable<ArduTakeoffFallback> = readable<ArduTakeoffFallback>(
  { planned: null, replayHome: null },
  (set) => {
    let cur: ArduTakeoffFallback = { planned: null, replayHome: null };
    const put = (next: ArduTakeoffFallback) => {
      if (sameLatLon(cur.planned, next.planned) && sameLatLon(cur.replayHome, next.replayHome)) return;
      cur = next;
      set(next);
    };
    const u1 = arduLaunchPoint.subscribe((p) => put({ ...cur, planned: p }));
    const u2 = homePosition.subscribe((h) => put({ ...cur, replayHome: h.set && h.source === 'replay' ? { lat: h.lat, lon: h.lon } : null }));
    set(cur); // a restarted readable still holds its last value
    return () => { u1(); u2(); };
  },
);

/** The movable launch marker of a mission without a first take-off: offline only (connected or in a replay
 *  the "H" / the aircraft is the reference; the point is kept for later). */
export const arduLaunchMarkerShown: Readable<boolean> = derived(
  [autopilotSystem, arduMission, connection, homePosition, arduLaunchPoint, replayActive],
  ([s, wps, c, h, lp, replay]) => s === 'ardupilot' && !!lp && wps.length > 0 && firstTakeoffIndices(wps).length === 0
    && c.status !== 'connected' && !replay && !(h.set && h.source === 'replay'),
);

/** A stand-in this close to the FC home sits on the "H". */
const STAND_IN_ON_HOME_M = 20;

/** The round stand-in marker sits on the green "H": the 2D "H" is hidden. A home elsewhere (stale after a
 *  landing away, or moved by command) stays visible next to it. */
export const arduTakeoffStandIn: Readable<boolean> = derived(
  [arduTakeoffAnchor, arduMission, homePosition],
  ([a, wps, h]) => {
    if (a?.kind !== 'standIn' || firstTakeoffPos(arduTakeoffPositions(wps, a))?.kind !== 'standIn') return false;
    return !(h.set && h.source === 'fc') || distanceM(a, { lat: h.lat, lon: h.lon }) <= STAND_IN_ON_HOME_M;
  },
);
