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
import { arduMission } from './missionArdupilot';
import { isArmed, isValidGpsCoordinate } from '$lib/helpers/telemetry';
import {
  resolveArduTakeoffAnchor, anchorChanged, arduTakeoffPositions, firstTakeoffPos, distanceM,
  type ArduAnchorInputs, type ArduTakeoffAnchor,
} from '$lib/helpers/arduTakeoffAnchor';

const DEAD_BAND_M = 0.5;

export const arduTakeoffAnchor: Readable<ArduTakeoffAnchor | null> = readable<ArduTakeoffAnchor | null>(null, (set) => {
  const inp: ArduAnchorInputs = { system: 'inav', connected: false, statusSeen: false, armed: false, fcHome: null, vehicle: null, replayHome: null };
  let last: ArduTakeoffAnchor | null = null;
  let ready = false;
  const update = () => {
    if (!ready) return;
    const next = resolveArduTakeoffAnchor(inp);
    if (!anchorChanged(last, next, DEAD_BAND_M)) return;
    last = next;
    set(next);
  };
  const unsubs = [
    autopilotSystem.subscribe((s) => { inp.system = s; update(); }),
    connection.subscribe((c) => { inp.connected = c.status === 'connected'; update(); }),
    homePosition.subscribe((h) => {
      inp.fcHome = h.set && h.source === 'fc' ? { lat: h.lat, lon: h.lon } : null;
      inp.replayHome = h.set && h.source === 'replay' ? { lat: h.lat, lon: h.lon } : null;
      update();
    }),
    telemetry.subscribe((t) => {
      inp.statusSeen = t.statusSeen;
      inp.armed = isArmed(t.armingFlags, t.lastUpdate);
      inp.vehicle = t.lastUpdate > 0 && isValidGpsCoordinate(t.lat, t.lon) ? { lat: t.lat, lon: t.lon } : null;
      update();
    }),
  ];
  ready = true;
  update();
  return () => { for (const u of unsubs) u(); };
});

/** A stand-in this close to the FC home sits on the "H". */
const STAND_IN_ON_HOME_M = 20;

/** The round stand-in marker sits on the green "H": the "H" is hidden in 2D and 3D. A home elsewhere (stale
 *  after a landing away, or moved by command) stays visible next to it. */
export const arduTakeoffStandIn: Readable<boolean> = derived(
  [arduTakeoffAnchor, arduMission, homePosition],
  ([a, wps, h]) => {
    if (a?.kind !== 'standIn' || firstTakeoffPos(arduTakeoffPositions(wps, a))?.kind !== 'standIn') return false;
    return !(h.set && h.source === 'fc') || distanceM(a, { lat: h.lat, lon: h.lon }) <= STAND_IN_ON_HOME_M;
  },
);
