// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// The paths an ArduPilot FC flies along the ground (legs into a TRN item, the circle of a TRN loiter), as `[lat, lon]`
// polylines for the terrain pre-sync; the backend samples them at the FC's grid spacing.

import { CMD, cmdIsLoiter, cmdParams, type VehicleClass } from './arduCommandCatalog';
import { arduFollowsTerrain } from './arduAltRef';
import { arduRouteCommands } from './missionLibraryArdu';
import { traceRoute } from './missionRoute';
import { destinationPoint } from '$lib/utils/geo';
import type { ArduPosContext } from './arduTakeoffAnchor';
import type { ArduWaypoint } from './arduMissionTypes';

export type SyncPath = [number, number][];

const CIRCLE_VERTICES = 24;

/** The loiter radius the FC flies (m), as the map draws it: the item's own, else `fcLoiterRadius`; null: none. */
function loiterRadiusM(w: ArduWaypoint, vehicle: VehicleClass | null, fcLoiterRadius: number | null): number | null {
  const idx = w.command === CMD.NAV_LOITER_TO_ALT ? 2 : 3;
  const signOnly = !!cmdParams(w.command, 'ardupilot', vehicle)?.[idx]?.sign;
  const own = signOnly ? 0 : Math.abs(idx === 2 ? w.param2 : w.param3);
  const r = own > 0 ? own : (fcLoiterRadius ?? 0);
  return r > 0 ? r : null;
}

function circle(lat: number, lon: number, r: number): SyncPath {
  const out: SyncPath = [];
  for (let k = 0; k <= CIRCLE_VERTICES; k++) {
    const p = destinationPoint(lat, lon, (360 * k) / CIRCLE_VERTICES, r);
    out.push([p.lat, p.lon]);
  }
  return out;
}

/** Each path once; empty when nothing is flown along the ground (PX4, no TRN item). A jump repeated forever is
 *  not traced (`traceRoute`), its leg back to the target is added here. */
export function terrainSyncPaths(
  wps: readonly ArduWaypoint[], ctx: ArduPosContext, vehicle: VehicleClass | null, fcLoiterRadius: number | null,
): SyncPath[] {
  if (ctx.system !== 'ardupilot') return [];
  const follows = (i: number) => arduFollowsTerrain(wps[i], ctx.system);
  const cmds = arduRouteCommands(wps, ctx).cmds;
  const route = traceRoute(cmds);
  const seen = new Set<string>();
  const out: SyncPath[] = [];
  const add = (p: SyncPath) => {
    const key = p.map(([a, b]) => `${a},${b}`).join(';');
    if (seen.has(key)) return;
    seen.add(key);
    out.push(p);
  };
  route.points.forEach((p, k) => {
    const i = route.sources[k];
    if (!follows(i)) return;
    const prev = k > 0 && !route.breakBefore[k] ? route.points[k - 1] : null;
    add(prev ? [[prev.lat, prev.lon], [p.lat, p.lon]] : [[p.lat, p.lon]]);
    if (cmdIsLoiter(wps[i].command)) {
      const r = loiterRadiusM(wps[i], vehicle, fcLoiterRadius);
      add(r ? circle(p.lat, p.lon, r) : [[p.lat, p.lon]]);
    }
  });
  cmds.forEach((c, j) => {
    if (!c.jump || c.jump.repeats >= 0 || c.jump.targetIndex < 0 || c.jump.targetIndex >= cmds.length) return;
    let from = null;
    for (let i = j - 1; i >= 0 && !from; i--) from = cmds[i].point;
    let to = -1;
    for (let i = c.jump.targetIndex; i < cmds.length && to < 0; i++) if (cmds[i].point) to = i;
    const dest = to >= 0 ? cmds[to].point : null;
    if (from && dest && follows(to)) add([[from.lat, from.lon], [dest.lat, dest.lon]]);
  });
  return out;
}

/** What the pre-sync memory compares: the paths (TRN items and the points before them) plus the FC's spacing. */
export function terrainSyncSignature(paths: readonly SyncPath[], spacingM: number | null): string {
  return `${spacingM ?? '?'}|${JSON.stringify(paths)}`;
}
