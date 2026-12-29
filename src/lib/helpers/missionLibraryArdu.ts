// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// Library payload for the MAVLink family (INAV: missionLibrary.ts): content hash + geometry metadata.
// The hash covers the items only (home is not in the array) and runs over what the firmware returns.

import { get } from 'svelte/store';
import { connection } from '$lib/stores/connection';
import type { LibraryMissionInput } from '$lib/stores/flightlogTypes';
import {
  arduVehicleClass,
  MAV_CMD_DO_CHANGE_SPEED,
  MAV_CMD_NAV_LOITER_UNLIM,
  type ArduWaypoint,
} from '$lib/stores/missionArdupilot';
import { sha256Hex, type MissionStats } from './missionLibrary';
import { computeRouteMetadata, computeRouteStats, metadataColumns, simulateRoute, type MissionMetadata, type RouteCommand } from './missionRoute';
import { CMD } from '$lib/helpers/arduCommandCatalog';
import { arduLibraryPosContext, arduRoutePath, arduRoutePos, type ArduPosContext, type LatLon } from '$lib/helpers/arduTakeoffAnchor';
import { arduMissionKey } from './arduStoredForm';
import { hasArduAgl } from './arduAltRef';
import { resolveArduAgl } from './arduAglResolve';
import { missionDbFindByHash } from '$lib/stores/flightlog';

/** The DB `content_hash`. `format` is the DB column ('ardupilot' | 'px4'); the class picks ArduPilot's
 *  WAYPOINT layout (null = unknown). AGL items are resolved as the upload sends them, placed by the row's start
 *  point `home`; without terrain the AGL form is hashed and `rehashLibraryMissions` fixes it later (INAV's rule). */
export async function arduMissionContentHash(
  wps: ArduWaypoint[], format: string, vehicleClass: string | null, home: LatLon | null = null,
): Promise<string> {
  let form = wps;
  if (hasArduAgl(wps)) {
    const r = await resolveArduAgl(wps, arduLibraryPosContext(format, wps, home, vehicleClass));
    if (r.missing == null) form = r.wps;
  }
  return sha256Hex(arduMissionKey(form, format, vehicleClass));
}

export async function findArduLibraryMissionId(
  wps: ArduWaypoint[],
  dbPath: string,
  format: string,
  vehicleClass: string | null,
): Promise<number | null> {
  const hash = await arduMissionContentHash(wps, format, vehicleClass);
  const m = await missionDbFindByHash(hash, dbPath);
  // A PX4 row not re-hashed yet carries the bare stored form, which an ArduPilot hash can equal.
  return m && m.format === format ? m.id : null;
}

export type ArduMissionMetadata = MissionMetadata;

/** The route the stats measure (`arduRoutePath`); `ctx` from `arduLibraryPosContext`. */
export function computeArduMissionMetadata(wps: ArduWaypoint[], ctx: ArduPosContext): ArduMissionMetadata {
  return computeRouteMetadata(wps.length, arduRoutePath(wps, ctx).map((p) => ({ lat: p.lat, lon: p.lon, altM: p.altM, outOfBox: !p.inFit })));
}

/** One command per item, points by `arduRoutePos`. */
export function arduRouteCommands(wps: ArduWaypoint[], ctx: ArduPosContext): { cmds: RouteCommand[]; hasUnlimitedHold: boolean } {
  // JUMP_TAG id → its item index, so a DO_JUMP_TAG can resolve to a redirect target.
  const tagIndex = new Map<number, number>();
  wps.forEach((w, i) => { if (w.command === CMD.JUMP_TAG) tagIndex.set(Math.round(w.param1), i); });

  // Geo nodes carry the forward cruise speed (DO_CHANGE_SPEED air/groundspeed). DO_JUMP (param1 = target seq,
  // 1-based) and DO_JUMP_TAG (param1 = tag id) become redirects (param2 = num_times, -1 = infinite), which
  // simulateRoute expands into the flown path.
  let curSpeedMs: number | null = null;
  let hasUnlimitedHold = false;
  const cmds: RouteCommand[] = wps.map((w, i) => {
    if (w.command === MAV_CMD_DO_CHANGE_SPEED) {
      // param1: speed type (0 airspeed, 1 groundspeed, 2 climb, 3 descent); param2: speed m/s (-1 = no change).
      if ((w.param1 === 0 || w.param1 === 1) && w.param2 > 0) curSpeedMs = w.param2;
      return { point: null, jump: null };
    }
    if (w.command === MAV_CMD_NAV_LOITER_UNLIM) hasUnlimitedHold = true;
    if (w.command === CMD.DO_JUMP) {
      return { point: null, jump: { targetIndex: Math.round(w.param1) - 1, repeats: Math.round(w.param2) } };
    }
    if (w.command === CMD.DO_JUMP_TAG) {
      return { point: null, jump: { targetIndex: tagIndex.get(Math.round(w.param1)) ?? -1, repeats: Math.round(w.param2) } };
    }
    const p = arduRoutePos(wps, i, ctx);
    return { point: p ? { lat: p.lat, lon: p.lon, altM: w.alt, legSpeedMs: curSpeedMs } : null, jump: null };
  });
  return { cmds, hasUnlimitedHold };
}

/** Same shape as INAV's `computeMissionStats`. Time needs a `DO_CHANGE_SPEED` (else `null`); a
 *  `NAV_LOITER_UNLIM` makes it a lower bound. */
export function computeArduMissionStats(wps: ArduWaypoint[], ctx: ArduPosContext): MissionStats {
  const { cmds, hasUnlimitedHold } = arduRouteCommands(wps, ctx);
  const sim = simulateRoute(cmds);

  const s = computeRouteStats(sim.points);
  return {
    geoCount: s.geoCount,
    legDistanceM: s.legDistanceM,
    climbM: s.climbM,
    descentM: s.descentM,
    estTimeS: s.timeS,
    hasUnlimitedHold,
    hasInfiniteJump: sim.hasInfiniteJump,
  };
}

/** The editor's class for a row of `format`. PX4 only while connected: offline it has no class selector, the
 *  store holds ArduPilot's choice. */
export function editorVehicleClass(format: string): string | null {
  return format === 'px4' && get(connection).status !== 'connected' ? null : get(arduVehicleClass);
}

export interface BuildArduMissionOpts {
  name?: string;
  notes?: string | null;
  /** Concrete system stored in the DB `format` column ('ardupilot' | 'px4'). */
  format?: string;
  /** Left out = `editorVehicleClass(format)`; null = unknown (a file that does not say). */
  vehicleClass?: string | null;
  /** The planned start point (degrees); outside the identity hash. */
  home?: { lat: number; lon: number } | null;
}

/** `home_lat/lon` carry the planned start point, never the FC home. */
export async function buildArduMissionInput(
  wps: ArduWaypoint[],
  opts: BuildArduMissionOpts = {},
): Promise<LibraryMissionInput> {
  const format = opts.format ?? 'ardupilot';
  const vehicleClass = opts.vehicleClass !== undefined ? opts.vehicleClass : editorVehicleClass(format);
  const m = computeArduMissionMetadata(wps, arduLibraryPosContext(format, wps, opts.home ?? null, vehicleClass));
  return {
    content_hash: await arduMissionContentHash(wps, format, vehicleClass, opts.home ?? null),
    name: opts.name ?? '',
    format,
    waypoints_json: JSON.stringify(wps),
    source_xml: null,
    ...metadataColumns(m),
    notes: opts.notes ?? null,
    home_lat: opts.home?.lat ?? null,
    home_lon: opts.home?.lon ?? null,
    vehicle_class: vehicleClass,
  };
}
