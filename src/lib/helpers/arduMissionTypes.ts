// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// ArduPilot / PX4 mission item types, MAVLink ids and the vehicle-class mapping. No store import.

import type { VehicleClass } from '$lib/helpers/arduCommandCatalog';

// ── MAV_CMD constants ─────────────────────────────────────────────────
export const MAV_CMD_NAV_WAYPOINT        = 16;
export const MAV_CMD_NAV_LOITER_UNLIM   = 17;
export const MAV_CMD_NAV_LOITER_TURNS   = 18;
export const MAV_CMD_NAV_LOITER_TIME    = 19;
export const MAV_CMD_NAV_RETURN_TO_LAUNCH = 20;
export const MAV_CMD_NAV_LAND           = 21;
export const MAV_CMD_NAV_TAKEOFF        = 22;
export const MAV_CMD_DO_JUMP            = 177;
export const MAV_CMD_DO_CHANGE_SPEED    = 178;
export const MAV_CMD_DO_SET_ROI         = 201;
export const MAV_CMD_CONDITION_DELAY    = 112;

// ── MAV_FRAME constants ───────────────────────────────────────────────
export const MAV_FRAME_GLOBAL                = 0;   // absolute AMSL
export const MAV_FRAME_GLOBAL_RELATIVE_ALT   = 3;   // relative to home
export const MAV_FRAME_GLOBAL_TERRAIN_ALT    = 10;  // terrain-relative
export const MAV_FRAME_MISSION               = 2;   // no position — pure action items (DO_* / CONDITION_*)

export type MavFrame = 0 | 2 | 3 | 10;

// ── Types ─────────────────────────────────────────────────────────────

export interface ArduWaypoint {
  command: number;
  frame: MavFrame;
  param1: number;
  param2: number;
  param3: number;
  param4: number;
  lat: number;           // degrees * 1e7 (same internal convention as INAV)
  lon: number;
  alt: number;           // metres float
  autocontinue: boolean;
  /** Kite's AGL reference (`helpers/arduAltRef.ts`): `alt` above the ground at the item; frame TERRAIN, the nearest
   *  meaning for code that ignores the flag. Never on the wire: resolved to AMSL before an upload or a file export. */
  agl?: boolean;
}

export const MAV_CMD_SHORT: Record<number, string> = {
  [MAV_CMD_NAV_WAYPOINT]:          'WPT',
  [MAV_CMD_NAV_LOITER_UNLIM]:      'LTR∞',
  [MAV_CMD_NAV_LOITER_TURNS]:      'LTRT',
  [MAV_CMD_NAV_LOITER_TIME]:       'LTRS',
  [MAV_CMD_NAV_RETURN_TO_LAUNCH]:  'RTL',
  [MAV_CMD_NAV_LAND]:              'LND',
  [MAV_CMD_NAV_TAKEOFF]:           'TKO',
  [MAV_CMD_DO_JUMP]:               'JMP',
  [MAV_CMD_DO_CHANGE_SPEED]:       'SPD',
  [MAV_CMD_DO_SET_ROI]:            'ROI',
  [MAV_CMD_CONDITION_DELAY]:       'DLY',
};

export const VEHICLE_CLASSES: VehicleClass[] = ['plane', 'copter', 'quadplane', 'rover', 'boat', 'sub'];

export function coerceVehicleClass(s: string): VehicleClass {
  return (VEHICLE_CLASSES as string[]).includes(s) ? (s as VehicleClass) : 'plane';
}

/** MAV_TYPE → vehicle class. PX4 reports an accurate MAV_TYPE for every airframe, so the class is read
 *  straight from it (unlike ArduPilot, where a QuadPlane lies and reports MAV_TYPE_FIXED_WING). */
export function mavTypeToClass(mavType: number): VehicleClass | null {
  if (mavType === 1) return 'plane';                              // FIXED_WING
  if ([2, 3, 4, 13, 14, 15].includes(mavType)) return 'copter';  // quad/coaxial/heli/hexa/octo/tri
  if (mavType === 10) return 'rover';                             // GROUND_ROVER
  if (mavType === 11) return 'boat';                              // SURFACE_BOAT
  if (mavType === 12) return 'sub';                              // SUBMARINE
  if (mavType >= 19 && mavType <= 25) return 'quadplane';        // VTOL family
  return null;
}

/** Map the FC's variant + MAVLink vehicle type to a class. For **PX4** the class comes straight from
 *  the MAV_TYPE (PX4 reports it accurately). For **ArduPilot** the MAV_TYPE is only a reliable QuadPlane
 *  signal (a QuadPlane reports fc_variant "ArduPlane" but a VTOL_* MAV_TYPE); otherwise the per-vehicle
 *  fc_variant string ("ArduPlane"/"ArduCopter"/…) is authoritative. */
export function detectVehicleClass(variant: string, mavType: number | null | undefined): VehicleClass | null {
  if (variant.toLowerCase() === 'px4') return mavType != null ? mavTypeToClass(mavType) : null;
  // MAV_TYPE VTOL range (19–25: tailsitter duo/quad, tiltrotor, …) → QuadPlane.
  if (mavType != null && mavType >= 19 && mavType <= 25) return 'quadplane';
  const v = variant.toLowerCase();
  if (v.includes('plane')) return 'plane';
  if (v.includes('copter') || v.includes('heli')) return 'copter';
  if (v.includes('rover')) return 'rover';
  if (v.includes('boat')) return 'boat';
  if (v.includes('sub')) return 'sub';
  return null;
}
