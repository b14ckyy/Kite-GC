// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// AGL items of an ArduPilot / PX4 mission resolved to AMSL with Kite's terrain data, the counterpart of INAV's
// `resolve_agl` (commands/mission.rs). The ground is read where the terrain profile places the item.

import { invoke } from '@tauri-apps/api/core';
import type { ArduWaypoint } from './arduMissionTypes';
import { hasArduAgl, isArduAgl, nextArduRef, withArduRef, type ArduAltRef } from './arduAltRef';
import { arduTerrainPos } from './arduTerrainInput';
import { cmdIsTakeoff } from './arduCommandCatalog';
import type { ArduPosContext, LatLon } from './arduTakeoffAnchor';

export interface ArduAglResolved {
  wps: ArduWaypoint[];
  /** Item number (1-based) of the first AGL item without a ground elevation; `wps` is then the input. */
  missing: number | null;
}

/** Where each AGL item's ground is read; null: the item has no position. */
export function arduAglPoints(wps: readonly ArduWaypoint[], ctx: ArduPosContext): { i: number; at: LatLon | null }[] {
  const out: { i: number; at: LatLon | null }[] = [];
  wps.forEach((w, i) => { if (isArduAgl(w)) out.push({ i, at: arduTerrainPos(wps, i, ctx) }); });
  return out;
}

/** `ground` per item index. AMSL = ground + AGL, in centimetres as INAV's resolve rounds it. */
export function applyArduAgl(wps: readonly ArduWaypoint[], ground: ReadonlyMap<number, number | null>): ArduAglResolved {
  const out = [...wps];
  for (let i = 0; i < wps.length; i++) {
    if (!isArduAgl(wps[i])) continue;
    const g = ground.get(i);
    if (g == null || !Number.isFinite(g)) return { wps: [...wps], missing: i + 1 };
    out[i] = withArduRef(wps[i], 'amsl', Math.round((g + wps[i].alt) * 100) / 100);
  }
  return { wps: out, missing: null };
}

async function elevations(points: (LatLon | null)[]): Promise<(number | null)[]> {
  const asked = points.filter((p): p is LatLon => p != null);
  if (asked.length === 0) return points.map(() => null);
  let got: (number | null)[];
  try {
    got = await invoke<(number | null)[]>('terrain_elevations', { points: asked.map((p) => [p.lat, p.lon]) });
  } catch (e) {
    console.warn('[mission] terrain lookup for AGL items failed, treated as no terrain data', e);
    return points.map(() => null);
  }
  let k = 0;
  return points.map((p) => (p ? got[k++] ?? null : null));
}

/** The mission as it goes to the FC or into a `.waypoints` file. Without AGL items no terrain is read. */
export async function resolveArduAgl(wps: readonly ArduWaypoint[], ctx: ArduPosContext): Promise<ArduAglResolved> {
  if (!hasArduAgl(wps)) return { wps: [...wps], missing: null };
  const pts = arduAglPoints(wps, ctx);
  const elev = await elevations(pts.map((p) => p.at));
  return applyArduAgl(wps, new Map(pts.map((p, k) => [p.i, elev[k]])));
}

/** Item numbers (1-based) of the AGL items without a ground elevation. */
export async function arduAglGaps(wps: readonly ArduWaypoint[], ctx: ArduPosContext): Promise<number[]> {
  if (!hasArduAgl(wps)) return [];
  const pts = arduAglPoints(wps, ctx);
  const elev = await elevations(pts.map((p) => p.at));
  return pts.filter((_, k) => elev[k] == null).map((p) => p.i + 1);
}

/** Whether item `i` has a ground elevation where it is placed. */
export async function arduHasGround(wps: readonly ArduWaypoint[], i: number, ctx: ArduPosContext): Promise<boolean> {
  const [e] = await elevations([arduTerrainPos(wps, i, ctx)]);
  return e != null;
}

/** `nextArduRef`, with AGL left out where an item has no terrain data (INAV's rule): it could not be resolved. */
export async function nextArduRefChecked(
  wps: readonly ArduWaypoint[], items: readonly number[], cur: ArduAltRef, system: 'ardupilot' | 'px4', ctx: ArduPosContext,
): Promise<ArduAltRef> {
  const takeoff = items.some((i) => cmdIsTakeoff(wps[i].command));
  const next = nextArduRef(cur, system, takeoff);
  if (next !== 'agl') return next;
  for (const i of items) if (!(await arduHasGround(wps, i, ctx))) return nextArduRef(next, system, takeoff);
  return next;
}
