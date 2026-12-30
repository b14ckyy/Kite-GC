// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// Turn preview per firmware: which points of the flown route are corners, and settings + course change + leg speed
// as a corner construction (turnPreview.ts). Rules and their sources: Dev-Docs active/MISSION_TURN_PREVIEW.md.

import { WpAction, type Waypoint } from './inavMissionTypes';
import type { ArduWaypoint } from './arduMissionTypes';
import { CMD } from './arduCommandCatalog';
import { buildDisplayNumbers, isFlyByHome } from './missionGeometry';
import type { ArduPosContext } from './arduTakeoffAnchor';
import { inavRouteCommands } from './missionLibrary';
import { arduRouteCommands } from './missionLibraryArdu';
import { traceRoute, type RouteCommand, type RoutePoint } from './missionRoute';
import { previewCorners, type CornerPath, type CornerSpec, type GeoPoint, type TurnPathPoint } from './turnPreview';

/** Speeds in m/s, lengths in m, angles in degrees. */
export type TurnSettings =
  | { system: 'inav10'; bankDeg: number; refSpeedMs: number; turnMode: number; trackingM: number }
  | { system: 'inav'; bankDeg: number; refSpeedMs: number; smoothing: number; loiterM: number; trackingM: number }
  | { system: 'arduplane'; wpRadiusM: number; l1Period: number; l1Damping: number; cruiseMs: number; rollLimitDeg: number }
  | { system: 'px4'; npfgPeriod: number; npfgDamping: number; trimMs: number; rollLimitDeg: number };

export function turnSettingsSystem(s: TurnSettings): 'inav' | 'ardupilot' | 'px4' {
  return s.system === 'arduplane' ? 'ardupilot' : s.system === 'px4' ? 'px4' : 'inav';
}

/** No planned arc in the firmware: the line only approximates what its path controller makes of the corner. */
export function turnPreviewApproximate(s: TurnSettings): boolean {
  return s.system === 'arduplane' || s.system === 'px4';
}

export interface CornerInput {
  deltaDeg: number;
  /** Speed the mission sets for the leg into the corner, null: none. */
  speedMs: number | null;
  /** ArduPlane: the waypoint's acceptance radius (param 2), 0 = none. */
  acceptM: number;
}

const G = 9.80665;
const MIN_SPEED_MS = 5;
const NONE: CornerSpec = { kind: 'none' };
const clamp = (v: number, lo: number, hi: number): number => Math.min(hi, Math.max(lo, v));
const speed = (mission: number | null, ref: number) => Math.max(MIN_SPEED_MS, mission ?? ref);

/** The speed a corner is planned for; waypoint speeds are multirotor only before INAV 10.0. */
export function planningSpeedMs(s: TurnSettings, missionSpeedMs: number | null): number {
  switch (s.system) {
    case 'inav10': return speed(missionSpeedMs, s.refSpeedMs);
    case 'inav': return speed(null, s.refSpeedMs);
    case 'arduplane': return speed(missionSpeedMs, s.cruiseMs);
    case 'px4': return speed(missionSpeedMs, s.trimMs);
  }
}

/** R = V² / (g·tan bank), clamped like NAV_FW_TURN_RADIUS_MIN / MAX. */
function bankRadius(v: number, bankDeg: number): number {
  return clamp((v * v) / (G * Math.tan(clamp(bankDeg, 1, 89) * (Math.PI / 180))), 10, 300);
}

/** nav_fw_wp_turn_mode: 0 DIRECT, 1 COORD_FLYBY, 2 COORD_FLYOVER, 3 COORD_FLYINTO. */
function inav10Corner(s: Extract<TurnSettings, { system: 'inav10' }>, c: CornerInput): CornerSpec {
  const r = bankRadius(planningSpeedMs(s, c.speedMs), s.bankDeg);
  if (c.deltaDeg <= 30) return NONE;
  switch (s.turnMode) {
    case 0: return { kind: 'flyOver', radiusM: r };
    case 1: return c.deltaDeg < 160 ? { kind: 'fillet', radiusM: r } : { kind: 'flyOver', radiusM: r };
    case 2: return { kind: s.trackingM > 0 ? 'flyOverS' : 'flyOver', radiusM: r };
    case 3: return { kind: 'flyInto', radiusM: r };
    default: return NONE;
  }
}

/** nav_fw_wp_turn_smoothing: 0 OFF, 1 ON, 2 ON-CUT. ON-CUT counts the waypoint reached `d` before it and turns from
 *  there at the bank radius. Tracking on: the exit ends on the leg where it fits, else at the next waypoint. */
function inavLegacyCorner(s: Extract<TurnSettings, { system: 'inav' }>, c: CornerInput): CornerSpec {
  const v = planningSpeedMs(s, null);
  const r = bankRadius(v, s.bankDeg);
  if (c.deltaDeg <= 30) return NONE;
  const track = s.trackingM > 0;
  const over = track ? 'flyOverS' : 'flyOver';
  if (s.smoothing === 0 || c.deltaDeg >= 160) return { kind: over, radiusM: r };
  if (s.smoothing === 2) {
    return { kind: over, radiusM: r, leadM: v + s.loiterM * clamp(Math.tan((c.deltaDeg / 2) * (Math.PI / 180)), 1, 2) };
  }
  if (s.smoothing === 1) return s.loiterM >= 1 ? { kind: 'flyAround', loiterM: s.loiterM, radiusM: r, track } : { kind: over, radiusM: r };
  return NONE;
}

const accelMax = (rollLimitDeg: number) => G * Math.tan(clamp(rollLimitDeg, 1, 89) * (Math.PI / 180));

/** Switch at AP_L1_Control::turn_distance (a waypoint's acceptance radius replaces it), then the L1 law
 *  (update_waypoint): L1 = 0.3183·ζ·T·V, a = 4ζ²·V²/L1·sin(Nu), limited by the roll limit. */
function arduPlaneCorner(s: Extract<TurnSettings, { system: 'arduplane' }>, c: CornerInput): CornerSpec {
  const v = planningSpeedMs(s, c.speedMs);
  const l1 = 0.3183 * s.l1Damping * s.l1Period * v;
  const d90 = Math.min(Math.max(0, s.wpRadiusM), l1);
  const d = c.acceptM > 0 ? c.acceptM : c.deltaDeg >= 90 ? d90 : (d90 * c.deltaDeg) / 90;
  const k = 4 * s.l1Damping * s.l1Damping;
  return { kind: 'lineCapture', leadM: d, speedMs: v, lookAheadM: l1, gainPerS: (k * v) / l1, accelMaxMs2: accelMax(s.rollLimitDeg) };
}

/** NPFG as an L1 form: switch at NPFG_SW_DST_MLT (0.32)·ζ·T·V, look-ahead ζ·T·V/π (NPFG's look-ahead angle near the
 *  path), gain p_gain = 4π·ζ/T, limited by FW_R_LIM. Capture angle capped at 45° (NPFG: up to 90°). */
function px4Corner(s: Extract<TurnSettings, { system: 'px4' }>, c: CornerInput): CornerSpec {
  const v = planningSpeedMs(s, c.speedMs);
  return {
    kind: 'lineCapture', leadM: 0.32 * s.npfgDamping * s.npfgPeriod * v, speedMs: v, lookAheadM: 0.3183 * s.npfgDamping * s.npfgPeriod * v,
    gainPerS: (4 * Math.PI * s.npfgDamping) / s.npfgPeriod, accelMaxMs2: accelMax(s.rollLimitDeg),
  };
}

export function cornerSpec(s: TurnSettings, c: CornerInput): CornerSpec {
  switch (s.system) {
    case 'inav10': return inav10Corner(s, c);
    case 'inav': return inavLegacyCorner(s, c);
    case 'arduplane': return arduPlaneCorner(s, c);
    case 'px4': return px4Corner(s, c);
  }
}

/** `label`: the waypoint number the editor shows (INAV: `buildDisplayNumbers`, ArduPilot / PX4: item number);
 *  `speedMs`: what the mission sets for the leg into it. */
export interface PreviewPoint extends TurnPathPoint { label: number; speedMs: number | null; acceptM: number }

export type TurnCorner = CornerPath & { at: PreviewPoint };

/** Heights of the route points for a 3D drawing: `at` by the item's index in the mission, null where it has none. */
export interface RouteHeights { start: number | null; at: (index: number) => number | null }

/** Traced route as continuous runs, `start` before the first point. */
function runsOf(
  cmds: RouteCommand[], start: GeoPoint | null, heights: RouteHeights | undefined,
  point: (src: number, p: RoutePoint) => Omit<PreviewPoint, 'h'>,
): PreviewPoint[][] {
  const tr = traceRoute(cmds);
  const runs: PreviewPoint[][] = [
    start ? [{ ...start, corner: false, label: 0, speedMs: null, acceptM: 0, h: heights?.start ?? null }] : [],
  ];
  tr.points.forEach((p, k) => {
    if (tr.breakBefore[k]) runs.push([]);
    const src = tr.sources[k];
    runs[runs.length - 1].push({ ...point(src, p), h: heights ? heights.at(src) : null });
  });
  return runs;
}

/** Corners at plain waypoints only. A fly-by-home (`isFlyByHome`, the 2D layer's test) is home, or breaks the path
 *  without one. */
export function inavTurnPreview(wps: Waypoint[], home: GeoPoint | null, s: TurnSettings, heights?: RouteHeights): TurnCorner[] {
  const { active, cmds } = inavRouteCommands(wps);
  const nums = buildDisplayNumbers(wps);
  const flown = cmds.map((c, i): RouteCommand => {
    const w = active[i];
    if (!isFlyByHome(w)) return c;
    if (!home) return { point: null, jump: null, breaksPath: true };
    return { point: { lat: home.lat, lon: home.lon, altM: c.point?.altM ?? 0, altRef: c.point?.altRef ?? 'rel', legSpeedMs: null }, jump: null };
  });
  const runs = runsOf(flown, home, heights, (src, p) => {
    const w = active[src];
    return {
      lat: p.lat, lon: p.lon, label: nums.get(src) ?? 0,
      corner: w.action === WpAction.Waypoint && !isFlyByHome(w),
      speedMs: w.p1 > 0 ? Math.abs(w.p1) / 100 : null,
      acceptM: 0,
    };
  });
  return previewCorners(runs, (p, deltaDeg) => cornerSpec(s, { deltaDeg, speedMs: p.speedMs, acceptM: 0 }));
}

/** Corners at NAV_WAYPOINT only; an RTL breaks the path (no leg from the point before it to the one after). */
export function arduTurnPreview(
  wps: ArduWaypoint[], ctx: ArduPosContext, start: GeoPoint | null, s: TurnSettings, heights?: RouteHeights,
): TurnCorner[] {
  const { cmds } = arduRouteCommands(wps, ctx);
  const flown = cmds.map((c, i): RouteCommand => (wps[i].command === CMD.NAV_RETURN_TO_LAUNCH ? { ...c, breaksPath: true } : c));
  const runs = runsOf(flown, start, heights, (src, p) => ({
    lat: p.lat, lon: p.lon, label: src + 1,
    corner: wps[src].command === CMD.NAV_WAYPOINT,
    speedMs: p.legSpeedMs,
    acceptM: wps[src].param2 > 0 ? wps[src].param2 : 0,
  }));
  return previewCorners(runs, (p, deltaDeg) => cornerSpec(s, { deltaDeg, speedMs: p.speedMs, acceptM: p.acceptM }));
}
