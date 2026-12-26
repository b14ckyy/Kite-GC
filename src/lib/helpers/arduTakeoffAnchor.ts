// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// Where an ArduPilot / PX4 mission item is on the map. ArduPilot ignores lat / lon of NAV_TAKEOFF and
// NAV_VTOL_TAKEOFF and climbs where it stands; PX4 flies to them. Live anchors are display only, never
// written into the mission.

import type { ArduWaypoint } from './arduMissionTypes';
import type { AutopilotSystem } from '$lib/stores/autopilotContext';
import { cmdHasLocation, cmdIsTakeoff, cmdStandaloneCoordinate } from './arduCommandCatalog';

export interface LatLon { lat: number; lon: number }

/** `standIn`: disarmed, a small round marker under the aircraft. `home`: armed, the "H" marker is the take-off. */
export interface ArduTakeoffAnchor extends LatLon { kind: 'standIn' | 'home' }

export interface ArduAnchorInputs {
  system: AutopilotSystem;
  connected: boolean;
  /** A status frame has arrived: before it, "disarmed" is only the default. */
  statusSeen: boolean;
  armed: boolean;
  fcHome: LatLon | null;
  vehicle: LatLon | null;
}

/** null = no live anchor (`arduTakeoffPositions` falls back). Disarmed, the vehicle wins over the FC home:
 *  after a landing elsewhere the old home stays until the next arming. */
export function resolveArduTakeoffAnchor(i: ArduAnchorInputs): ArduTakeoffAnchor | null {
  if (i.system !== 'ardupilot' || !i.connected || !i.statusSeen) return null;
  if (i.armed) return i.fcHome ? { ...i.fcHome, kind: 'home' } : null;
  const p = i.vehicle ?? i.fcHome;
  return p ? { ...p, kind: 'standIn' } : null;
}

/** No live anchor: a first take-off goes to the planned start point (`arduLaunchPoint`), which wins over its
 *  own coordinates; the replay's start (`homePosition` source 'replay') only when it has neither. */
export interface ArduTakeoffFallback { planned: LatLon | null; replayHome: LatLon | null }
export const NO_TAKEOFF_FALLBACK: ArduTakeoffFallback = { planned: null, replayHome: null };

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

/** Without an anchor the first take-off is `planned` (the start point), `stored` (own coordinates, no start
 *  point yet), `home` (replay start) or `centroid` (middle of the route). `later`: after another location
 *  item, at that item's position. */
export type TakeoffPosKind = 'stored' | 'planned' | 'centroid' | 'standIn' | 'home' | 'later';
export interface TakeoffPos extends LatLon { kind: TakeoffPosKind }

/** Indices of the first take-offs: take-offs with no other location item before them. */
export function firstTakeoffIndices(wps: readonly ArduWaypoint[]): number[] {
  const out: number[] = [];
  for (let i = 0; i < wps.length; i++) {
    const c = wps[i].command;
    if (!cmdHasLocation(c)) continue;
    if (!cmdIsTakeoff(c)) break;
    out.push(i);
  }
  return out;
}

/** Display position of every take-off in `wps` by index; null where it has none. */
export function arduTakeoffPositions(
  wps: readonly ArduWaypoint[],
  anchor: ArduTakeoffAnchor | null,
  fallback: ArduTakeoffFallback = NO_TAKEOFF_FALLBACK,
): Map<number, TakeoffPos | null> {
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
    else if (fallback.planned) p = { ...fallback.planned, kind: 'planned' };
    else if (own) p = { ...own, kind: 'stored' };
    else if (fallback.replayHome) p = { ...fallback.replayHome, kind: 'home' };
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

export function firstTakeoffStored(wps: readonly ArduWaypoint[]): LatLon | null {
  for (const i of firstTakeoffIndices(wps)) {
    const w = wps[i];
    if (w.lat !== 0 || w.lon !== 0) return { lat: w.lat / 1e7, lon: w.lon / 1e7 };
  }
  return null;
}

/** The start point a library save stores with the mission. */
export function arduEffectiveStart(wps: readonly ArduWaypoint[], planned: LatLon | null): LatLon | null {
  return planned ?? firstTakeoffStored(wps);
}

/** An edit that turns `next` into a mission with a first take-off where `prev` had none puts that take-off
 *  at the start point (so a waypoint made a take-off sits there, not at its old place). */
export function placeNewFirstTakeoff(prev: readonly ArduWaypoint[], next: ArduWaypoint[], start: LatLon | null): ArduWaypoint[] {
  if (!start || firstTakeoffIndices(prev).length > 0) return next;
  const firsts = firstTakeoffIndices(next);
  if (firsts.length === 0) return next;
  const lat = Math.round(start.lat * 1e7), lon = Math.round(start.lon * 1e7);
  const out = [...next];
  for (const i of firsts) out[i] = { ...out[i], lat, lon };
  return out;
}

/** A first take-off turned into another location item keeps the place it was shown at, the start point: its
 *  own coordinates may be stale or 0/0. A retype is a new object; an item of `prev` at that index was moved. */
export function placeFormerFirstTakeoff(prev: readonly ArduWaypoint[], next: ArduWaypoint[], start: LatLon | null): ArduWaypoint[] {
  if (!start || prev.length !== next.length) return next;
  const changed = firstTakeoffIndices(prev).filter((i) => !prev.includes(next[i]) && cmdHasLocation(next[i].command) && !cmdIsTakeoff(next[i].command));
  if (changed.length === 0) return next;
  const lat = Math.round(start.lat * 1e7), lon = Math.round(start.lon * 1e7);
  const out = [...next];
  for (const i of changed) out[i] = { ...out[i], lat, lon };
  return out;
}

/** PX4 has no "not set" for a take-off position: it climbs, then flies towards 0°/0°. */
export function takeoffAtZero(w: ArduWaypoint): boolean {
  return cmdIsTakeoff(w.command) && w.lat === 0 && w.lon === 0;
}

/** What places a mission item: the system and, on ArduPilot, its take-offs (`arduTakeoffPositions`). */
export interface ArduPosContext {
  system: 'ardupilot' | 'px4';
  takeoffs: ReadonlyMap<number, TakeoffPos | null> | null;
}

/** Any system but ArduPilot gets PX4's rule. */
export function arduPosContext(
  system: AutopilotSystem,
  wps: readonly ArduWaypoint[],
  anchor: ArduTakeoffAnchor | null,
  fallback: ArduTakeoffFallback = NO_TAKEOFF_FALLBACK,
): ArduPosContext {
  return system === 'ardupilot'
    ? { system, takeoffs: arduTakeoffPositions(wps, anchor, fallback) }
    : { system: 'px4', takeoffs: null };
}

/** A library row's context, never live: take-offs at the start point saved with it, else their own coordinates,
 *  else the centroid (which `arduRoutePos` does not measure). `format`: the row's system column. */
export function arduLibraryPosContext(format: string, wps: readonly ArduWaypoint[], planned: LatLon | null): ArduPosContext {
  return arduPosContext(format === 'px4' ? 'px4' : 'ardupilot', wps, null, { planned, replayHome: null });
}

const ownPos = (w: ArduWaypoint): LatLon | null => (w.lat !== 0 || w.lon !== 0 ? { lat: w.lat / 1e7, lon: w.lon / 1e7 } : null);

/** Where location item `i` is: an ArduPilot take-off from `ctx.takeoffs`, a PX4 take-off at its own
 *  coordinates (0/0 too), anything else at its own. null: not a location item, or no position. */
export function arduItemPos(wps: readonly ArduWaypoint[], i: number, ctx: ArduPosContext): LatLon | null {
  const w = wps[i];
  if (!w || !cmdHasLocation(w.command)) return null;
  if (cmdIsTakeoff(w.command)) {
    if (ctx.system === 'px4') return { lat: w.lat / 1e7, lon: w.lon / 1e7 };
    if (ctx.takeoffs) {
      const p = ctx.takeoffs.get(i);
      return p ? { lat: p.lat, lon: p.lon } : null;
    }
  }
  return ownPos(w);
}

/** `arduItemPos`, plus a coordinate off the route (ROI, Set Home, Landing Start) at its own. */
export function arduMarkerPos(wps: readonly ArduWaypoint[], i: number, ctx: ArduPosContext): LatLon | null {
  const w = wps[i];
  if (w && cmdStandaloneCoordinate(w.command)) return ownPos(w);
  return arduItemPos(wps, i, ctx);
}

/** A route point for measuring: `arduItemPos`, never the centroid estimate of an ArduPilot take-off. */
export function arduRoutePos(wps: readonly ArduWaypoint[], i: number, ctx: ArduPosContext): LatLon | null {
  return ctx.takeoffs?.get(i)?.kind === 'centroid' ? null : arduItemPos(wps, i, ctx);
}

/** A point no camera fit or bounding box takes: a PX4 take-off at 0/0 would frame half the globe. */
export function outOfFit(w: ArduWaypoint, ctx: ArduPosContext): boolean {
  return ctx.system === 'px4' && takeoffAtZero(w);
}

export interface ArduRoutePoint extends LatLon { altM: number; inFit: boolean }

/** The route in item order, jumps not followed (library preview and metadata). */
export function arduRoutePath(wps: readonly ArduWaypoint[], ctx: ArduPosContext): ArduRoutePoint[] {
  const out: ArduRoutePoint[] = [];
  for (let i = 0; i < wps.length; i++) {
    const p = arduRoutePos(wps, i, ctx);
    if (p) out.push({ ...p, altM: wps[i].alt, inFit: !outOfFit(wps[i], ctx) });
  }
  return out;
}

/** The location items a camera fit takes, where they are (`outOfFit` ones left out). */
export function arduMissionPoints(wps: readonly ArduWaypoint[], ctx: ArduPosContext): LatLon[] {
  const out: LatLon[] = [];
  for (let i = 0; i < wps.length; i++) {
    if (outOfFit(wps[i], ctx)) continue;
    const p = arduItemPos(wps, i, ctx);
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
