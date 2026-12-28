// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// INAV waypoint types and pure conversions. No store import.

// ── Types (mirror Rust mission::types) ──────────────────────────────

export enum WpAction {
  Waypoint = 1,
  PosholdUnlim = 2,
  PosholdTime = 3,
  Rth = 4,
  SetPoi = 5,
  Jump = 6,
  SetHead = 7,
  Land = 8,
}

export const WP_ACTION_LABELS: Record<WpAction, string> = {
  [WpAction.Waypoint]: 'Waypoint',
  [WpAction.PosholdUnlim]: 'PosHold ∞',
  [WpAction.PosholdTime]: 'PosHold Time',
  [WpAction.Rth]: 'RTH',
  [WpAction.SetPoi]: 'Set POI',
  [WpAction.Jump]: 'Jump',
  [WpAction.SetHead]: 'Set Head',
  [WpAction.Land]: 'Land',
};

/** i18n translation keys for WP actions — use with $t() in .svelte files */
export const WP_ACTION_KEYS: Record<WpAction, string> = {
  [WpAction.Waypoint]: 'wpAction.waypoint',
  [WpAction.PosholdUnlim]: 'wpAction.posholdUnlim',
  [WpAction.PosholdTime]: 'wpAction.posholdTime',
  [WpAction.Rth]: 'wpAction.rth',
  [WpAction.SetPoi]: 'wpAction.setPoi',
  [WpAction.Jump]: 'wpAction.jump',
  [WpAction.SetHead]: 'wpAction.setHead',
  [WpAction.Land]: 'wpAction.land',
};

export const WP_FLAG_NORMAL = 0x00;
export const WP_FLAG_LAST = 0xa5;
export const WP_FLAG_FBH = 0x48;

/** INAV flies it over home whatever position it stores (flag 0x48, or lat / lon 0): the backend's rule for an
 *  AGL altitude there (`agl_over_home`), any located action. */
export function fliesOverHome(wp: { flag: number; lat: number; lon: number }): boolean {
  return wp.flag === WP_FLAG_FBH || (wp.lat === 0 && wp.lon === 0);
}

/** Altitude reference mode (GCS-side). INAV only knows REL/AMSL; AGL is a
 *  planning-only mode resolved to AMSL on export. */
export const ALT_MODE_REL = 0;
export const ALT_MODE_AMSL = 1;
export const ALT_MODE_AGL = 2;

export interface Waypoint {
  number: number;
  action: WpAction;
  lat: number;
  lon: number;
  altitude: number;
  p1: number;
  p2: number;
  p3: number;
  flag: number;
  /** 0=REL, 1=AMSL, 2=AGL. For REL/AMSL mirrors p3 bit0. */
  alt_mode?: number;
}

export interface MissionInfo {
  max_waypoints: number;
  is_valid: boolean;
  wp_count: number;
}

export interface Mission {
  waypoints: Waypoint[];
  info: MissionInfo;
  dirty: boolean;
  /** Planned home/launch point from the .mission <mwp> meta (lat/lon degrees). */
  home?: { lat: number; lon: number };
}

// ── Helpers ─────────────────────────────────────────────────────────

/** Whether a WP action has a geographic position */
export function hasLocation(action: WpAction): boolean {
  return [WpAction.Waypoint, WpAction.PosholdUnlim, WpAction.PosholdTime, WpAction.SetPoi, WpAction.Land].includes(action);
}

/** Whether a WP action is a modifier (no position) */
export function isModifier(action: WpAction): boolean {
  return [WpAction.Jump, WpAction.Rth, WpAction.SetHead].includes(action);
}

/** Convert lat/lon * 1e7 integer to degrees */
export function toDeg(val: number): number {
  return val / 1e7;
}

/** Convert degrees to lat/lon * 1e7 integer */
export function fromDeg(deg: number): number {
  return Math.round(deg * 1e7);
}

/** Altitude from cm to metres */
export function altToM(cm: number): number {
  return cm / 100;
}

/** Altitude from metres to cm */
export function altFromM(m: number): number {
  return Math.round(m * 100);
}

/** Stable content hash of a waypoint list (the WP `number` is positional → excluded).
 *  Exported so the mission library can derive the same identity (SHA-256 of this) — keeping
 *  the DB's `content_hash` consistent with provenance. See helpers/missionLibrary.ts. */
export function hashWaypoints(wps: Waypoint[]): string {
  return JSON.stringify(
    wps.map((w) => [w.action, w.lat, w.lon, w.altitude, w.p1, w.p2, w.p3, w.flag, w.alt_mode ?? 0]),
  );
}
