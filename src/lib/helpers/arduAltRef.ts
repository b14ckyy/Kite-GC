// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// The altitude reference of an ArduPilot / PX4 item: its MAVLink frame plus Kite's AGL (D30, Dev-Docs
// active/MISSION_EDITOR_UNIFICATION.md). The INT twins 5 / 6 / 11 come back from PX4 and other ground stations.

import { ALT_MODE_AGL, ALT_MODE_AMSL, ALT_MODE_REL } from './inavMissionTypes';
import {
  MAV_FRAME_GLOBAL, MAV_FRAME_GLOBAL_RELATIVE_ALT, MAV_FRAME_GLOBAL_TERRAIN_ALT, type ArduWaypoint, type MavFrame,
} from './arduMissionTypes';
import { cmdHasLocation, cmdIsTakeoff } from './arduCommandCatalog';
import { fromDisplayKind, type KindUnits } from '$lib/utils/units';
import type { AltRef } from './missionRoute';

/** `trn`: the firmware's terrain frame, flown from the FC's own terrain data. `agl`: Kite resolves it to AMSL. */
export type ArduAltRef = 'rel' | 'amsl' | 'agl' | 'trn';

export const isArduAgl = (w: ArduWaypoint): boolean => w.agl === true && cmdHasLocation(w.command);

export const hasArduAgl = (wps: readonly ArduWaypoint[]): boolean => wps.some(isArduAgl);

/** Indices of the AGL items: part of the identity of a mission that still holds them. */
export function arduAglIndices(wps: readonly ArduWaypoint[]): number[] {
  const out: number[] = [];
  wps.forEach((w, i) => { if (isArduAgl(w)) out.push(i); });
  return out;
}

/** Any other frame counts as relative. */
export function arduAltRef(w: ArduWaypoint): ArduAltRef {
  if (isArduAgl(w)) return 'agl';
  const f: number = w.frame;
  if (f === 0 || f === 5) return 'amsl';
  if (f === 10 || f === 11) return 'trn';
  return 'rel';
}

/** The reference for altitude differences: Kite's AGL stands on the ground like the terrain frame. */
export const arduRouteRef = (w: ArduWaypoint): AltRef => {
  const r = arduAltRef(w);
  return r === 'agl' ? 'trn' : r;
};

/** The firmware's terrain frame on an item Kite does not resolve. */
export const isArduTerrainFrame = (w: ArduWaypoint): boolean => cmdHasLocation(w.command) && arduAltRef(w) === 'trn';

/** The leg into `w` is flown above the ground (the destination's frame governs it); PX4 has no terrain frame. */
export const arduFollowsTerrain = (w: ArduWaypoint, system: string): boolean =>
  system === 'ardupilot' && isArduTerrainFrame(w) && !cmdIsTakeoff(w.command);

export const ARDU_REF_LABEL: Readonly<Record<ArduAltRef, string>> = { rel: 'REL', amsl: 'AMSL', agl: 'AGL', trn: 'TRN' };

export const arduRefLabel = (w: ArduWaypoint): string => ARDU_REF_LABEL[arduAltRef(w)];

/** INAV's altitude mode of the same height; AGL and TRN are both above the ground at the item. */
export function refAltMode(r: ArduAltRef): number {
  return r === 'amsl' ? ALT_MODE_AMSL : r === 'rel' ? ALT_MODE_REL : ALT_MODE_AGL;
}

export const arduAltMode = (w: ArduWaypoint): number => refAltMode(arduAltRef(w));

/** REL → AMSL → AGL (→ TRN on ArduPilot) → REL. PX4 refuses the terrain frame; a take-off is never above the
 *  ground at the item, a TRN or AGL one leaves on the next step. */
export function nextArduRef(cur: ArduAltRef, system: 'ardupilot' | 'px4', takeoff: boolean): ArduAltRef {
  const cycle: ArduAltRef[] = takeoff ? ['rel', 'amsl'] : system === 'ardupilot' ? ['rel', 'amsl', 'agl', 'trn'] : ['rel', 'amsl', 'agl'];
  const k = cycle.indexOf(cur);
  return k < 0 ? 'rel' : cycle[(k + 1) % cycle.length];
}

/** The lowest take-off altitude (m): 1 in the user's unit, as the editor's stepper allows. PX4 rejects a take-off
 *  at or below 0, Plane ends it at once. */
export const takeoffMinM = (units: KindUnits): number => fromDisplayKind(1, 'altitude', units);

/** `alt` for item `w`: a take-off is raised to `takeoffMinM`, any other item keeps it (negative is below home). */
export function takeoffAltFloor(w: ArduWaypoint, alt: number, units: KindUnits): number {
  return cmdIsTakeoff(w.command) ? Math.max(takeoffMinM(units), alt) : alt;
}

const REF_FRAME: Readonly<Record<ArduAltRef, MavFrame>> = {
  rel: MAV_FRAME_GLOBAL_RELATIVE_ALT, amsl: MAV_FRAME_GLOBAL, agl: MAV_FRAME_GLOBAL_TERRAIN_ALT, trn: MAV_FRAME_GLOBAL_TERRAIN_ALT,
};

/** The item in reference `ref`, the number unchanged; `agl` is only present on an AGL item. */
export function withArduRef(w: ArduWaypoint, ref: ArduAltRef, alt: number = w.alt): ArduWaypoint {
  const out: ArduWaypoint = { ...w, frame: REF_FRAME[ref], alt };
  if (ref === 'agl') out.agl = true;
  else delete out.agl;
  return out;
}
