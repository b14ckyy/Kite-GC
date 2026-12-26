// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// Where the planner shows an ArduPilot take-off: the FC ignores lat / lon of NAV_TAKEOFF and
// NAV_VTOL_TAKEOFF and climbs where it stands. Display only, never written into the mission. PX4 flies to
// the take-off item, so none of this applies there.

import type { ArduWaypoint } from '$lib/stores/missionArdupilot';
import type { AutopilotSystem } from '$lib/stores/autopilotContext';
import { cmdHasLocation, cmdIsTakeoff } from './arduCommandCatalog';

export interface LatLon { lat: number; lon: number }

/** `standIn`: disarmed, a small round marker under the aircraft. `home`: armed (or a replay's start), the "H"
 *  marker is the take-off. */
export interface ArduTakeoffAnchor extends LatLon { kind: 'standIn' | 'home' }

export interface ArduAnchorInputs {
  system: AutopilotSystem;
  connected: boolean;
  /** A status frame has arrived: before it, "disarmed" is only the default. */
  statusSeen: boolean;
  armed: boolean;
  fcHome: LatLon | null;
  vehicle: LatLon | null;
  /** The replayed flight's start (`homePosition` source 'replay'). */
  replayHome: LatLon | null;
}

/** null = no live anchor: the first take-off stays at its stored position. Disarmed, the vehicle wins over
 *  the FC home: after a landing elsewhere the old home stays until the next arming. */
export function resolveArduTakeoffAnchor(i: ArduAnchorInputs): ArduTakeoffAnchor | null {
  if (i.system !== 'ardupilot') return null;
  if (!i.connected) return i.replayHome ? { ...i.replayHome, kind: 'home' } : null;
  if (!i.statusSeen) return null;
  if (i.armed) return i.fcHome ? { ...i.fcHome, kind: 'home' } : null;
  const p = i.vehicle ?? i.fcHome;
  return p ? { ...p, kind: 'standIn' } : null;
}

/** Rough ground distance in metres, enough for a dead band. */
export function distanceM(a: LatLon, b: LatLon): number {
  const dy = (b.lat - a.lat) * 111_320;
  const dx = (b.lon - a.lon) * 111_320 * Math.cos((a.lat * Math.PI) / 180);
  return Math.hypot(dx, dy);
}

export function anchorChanged(a: ArduTakeoffAnchor | null, b: ArduTakeoffAnchor | null, deadBandM: number): boolean {
  if (!a || !b) return a !== b;
  return a.kind !== b.kind || distanceM(a, b) > deadBandM;
}

/** `stored` / `centroid`: no anchor, the first take-off at its own coordinates or, at 0/0, the middle of the
 *  route. `later`: a take-off after another location item, at that item's position. */
export type TakeoffPosKind = 'stored' | 'centroid' | 'standIn' | 'home' | 'later';
export interface TakeoffPos extends LatLon { kind: TakeoffPosKind }

/** Display position of every take-off in `wps` by index; null where it has none. A first take-off is one
 *  with no other location item before it. */
export function arduTakeoffPositions(wps: readonly ArduWaypoint[], anchor: ArduTakeoffAnchor | null): Map<number, TakeoffPos | null> {
  const out = new Map<number, TakeoffPos | null>();
  let seenNav = false;
  let prev: LatLon | null = null;
  let centroid: LatLon | null | undefined;
  for (let i = 0; i < wps.length; i++) {
    const w = wps[i];
    if (!cmdHasLocation(w.command)) continue;
    const own = w.lat !== 0 || w.lon !== 0 ? { lat: w.lat / 1e7, lon: w.lon / 1e7 } : null;
    if (!cmdIsTakeoff(w.command)) { seenNav = true; prev = own; continue; }
    let p: TakeoffPos | null;
    if (seenNav) p = prev ? { ...prev, kind: 'later' } : null;
    else if (anchor) p = { lat: anchor.lat, lon: anchor.lon, kind: anchor.kind };
    else if (own) p = { ...own, kind: 'stored' };
    else {
      if (centroid === undefined) centroid = routeCentroid(wps);
      p = centroid ? { ...centroid, kind: 'centroid' } : null;
    }
    out.set(i, p);
    prev = p ? { lat: p.lat, lon: p.lon } : null;
  }
  return out;
}

/** The first take-off's position, when the mission starts with one. */
export function firstTakeoffPos(positions: ReadonlyMap<number, TakeoffPos | null>): TakeoffPos | null {
  for (const p of positions.values()) if (p && p.kind !== 'later') return p;
  return null;
}

/** Where location item `i` is shown: a take-off from `tk` (ArduPilot; null on PX4), anything else at its own
 *  coordinates. null: not a location item, or nowhere to show it. */
export function arduItemPos(wps: readonly ArduWaypoint[], i: number, tk: ReadonlyMap<number, TakeoffPos | null> | null): LatLon | null {
  const w = wps[i];
  if (!w || !cmdHasLocation(w.command)) return null;
  if (tk?.has(i)) {
    const p = tk.get(i);
    return p ? { lat: p.lat, lon: p.lon } : null;
  }
  return w.lat !== 0 || w.lon !== 0 ? { lat: w.lat / 1e7, lon: w.lon / 1e7 } : null;
}

/** Every location item where the map shows it, for a camera fit. */
export function arduMissionPoints(wps: readonly ArduWaypoint[], tk: ReadonlyMap<number, TakeoffPos | null> | null): LatLon[] {
  const out: LatLon[] = [];
  for (let i = 0; i < wps.length; i++) {
    const p = arduItemPos(wps, i, tk);
    if (p) out.push(p);
  }
  return out;
}

function routeCentroid(wps: readonly ArduWaypoint[]): LatLon | null {
  let sLat = 0, sLon = 0, n = 0;
  for (const w of wps) {
    if (cmdIsTakeoff(w.command) || !cmdHasLocation(w.command)) continue;
    if (w.lat === 0 && w.lon === 0) continue;
    sLat += w.lat / 1e7; sLon += w.lon / 1e7; n++;
  }
  return n > 0 ? { lat: sLat / n, lon: sLon / n } : null;
}
