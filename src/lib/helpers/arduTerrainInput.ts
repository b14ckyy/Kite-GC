// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// An ArduPilot / PX4 mission in the INAV shape the terrain profile engine reads, placed by `arduRoutePos`.

import { WpAction, fromDeg, type Waypoint } from './inavMissionTypes';
import { MAV_CMD_DO_SET_ROI, type ArduWaypoint } from './arduMissionTypes';
import { arduAltMode, arduFollowsTerrain } from './arduAltRef';
import { CMD, cmdHasLocation } from './arduCommandCatalog';
import { arduRoutePos, isClimbOutTakeoff, outOfFit, type ArduPosContext, type LatLon } from './arduTakeoffAnchor';
import { arduRouteCommands } from './missionLibraryArdu';

/** `srcIdx[j]`: the index in the source mission of `waypoints[j]`; `correctable[j]`: terrain correction may
 *  rewrite its altitude; `follows[j]`: the leg into it is flown above the ground, at `legSpeedMs[j]` (null: none set). */
export interface ArduTerrainInput {
  waypoints: Waypoint[]; srcIdx: number[]; correctable: boolean[]; follows: boolean[]; legSpeedMs: (number | null)[];
}

/** Engine action and correctability of a located item. A located command not named here is flown as a
 *  waypoint whose altitude stays. */
function locatedAction(command: number): { action: WpAction; correctable: boolean } {
  switch (command) {
    case CMD.NAV_WAYPOINT: case CMD.NAV_SPLINE_WAYPOINT: case CMD.NAV_TAKEOFF:
      return { action: WpAction.Waypoint, correctable: true };
    case CMD.NAV_LOITER_UNLIM: case CMD.NAV_LOITER_TURNS:
      return { action: WpAction.PosholdUnlim, correctable: true };
    case CMD.NAV_LOITER_TIME:
      return { action: WpAction.PosholdTime, correctable: true };
    case CMD.NAV_LAND: case CMD.NAV_VTOL_LAND:
      return { action: WpAction.Land, correctable: false };
    default:
      return { action: WpAction.Waypoint, correctable: false };
  }
}

/** An ArduPilot take-off shown away from its own coordinates, and a PX4 plane's climb-out take-off, climb where
 *  they stand: the height is the climb, not a height over the ground at the item. */
function takeoffBorrowed(i: number, ctx: ArduPosContext): boolean {
  return (ctx.system === 'ardupilot' && !!ctx.takeoffs && ctx.takeoffs.get(i)?.kind !== 'stored') || isClimbOutTakeoff(i, ctx);
}

/** Where the terrain profile places located item `i`. null: an estimate, nothing located before it, a PX4 item
 *  at 0/0. */
export function arduTerrainPos(wps: readonly ArduWaypoint[], i: number, ctx: ArduPosContext): LatLon | null {
  return outOfFit(wps[i], ctx) && !isClimbOutTakeoff(i, ctx) ? null : arduRoutePos(wps, i, ctx);
}

/** One waypoint per located item, RTL, ROI and jump; every other item is dropped. No route position
 *  (`arduTerrainPos`) gives 0/0, which the engine leaves off the route. */
export function arduTerrainInput(wps: readonly ArduWaypoint[], ctx: ArduPosContext): ArduTerrainInput {
  const waypoints: Waypoint[] = [];
  const srcIdx: number[] = [];
  const correctable: boolean[] = [];
  const follows: boolean[] = [];
  const legSpeedMs: (number | null)[] = [];
  const route = arduRouteCommands(wps, ctx).cmds;
  wps.forEach((w, i) => {
    let action: WpAction;
    let canCorrect = false;
    let lat = 0, lon = 0, p1 = 0, p2 = 0;
    if (cmdHasLocation(w.command)) {
      ({ action, correctable: canCorrect } = locatedAction(w.command));
      if (w.command === CMD.NAV_TAKEOFF && takeoffBorrowed(i, ctx)) canCorrect = false;
      if (action === WpAction.PosholdTime) p1 = Math.round(w.param1);
      const p = arduTerrainPos(wps, i, ctx);
      if (p) { lat = fromDeg(p.lat); lon = fromDeg(p.lon); }
    } else if (w.command === CMD.NAV_RETURN_TO_LAUNCH) {
      action = WpAction.Rth;
    } else if (w.command === CMD.DO_SET_ROI_LOCATION || w.command === MAV_CMD_DO_SET_ROI) {
      action = WpAction.SetPoi;
      lat = w.lat; lon = w.lon;
    } else if (w.command === CMD.DO_JUMP) {
      action = WpAction.Jump;
      p1 = Math.round(w.param1); p2 = Math.round(w.param2);
    } else if (w.command === CMD.DO_JUMP_TAG) {
      action = WpAction.Jump;
      const tag = wps.findIndex((t) => t.command === CMD.JUMP_TAG && Math.round(t.param1) === Math.round(w.param1));
      p1 = tag + 1; p2 = Math.round(w.param2);
    } else {
      return;
    }
    waypoints.push({
      number: waypoints.length + 1, action, lat, lon,
      altitude: Math.round(w.alt * 100), alt_mode: arduAltMode(w),
      p1, p2, p3: 0, flag: 0,
    });
    srcIdx.push(i);
    correctable.push(canCorrect);
    follows.push(arduFollowsTerrain(w, ctx.system));
    legSpeedMs.push(route[i].point?.legSpeedMs ?? null);
  });
  // A jump names a mission item (1-based); with items dropped it points at the first one kept at or after it.
  // Never at a POI: the engine follows a jump only onto a route point, and a POI is looked at, not flown.
  waypoints.forEach((w, j) => {
    if (w.action !== WpAction.Jump) return;
    const t = w.p1 > 0 ? srcIdx.findIndex((s, k) => s >= w.p1 - 1 && waypoints[k].action !== WpAction.SetPoi) : -1;
    waypoints[j] = { ...w, p1: t + 1 };
  });
  return { waypoints, srcIdx, correctable, follows, legSpeedMs };
}
