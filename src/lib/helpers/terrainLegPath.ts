// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// The flown height along a leg the firmware flies above the ground, and its drawing pattern. Pure, no imports:
// model and firmware sources in Dev-Docs active/MISSION_TERRAIN_LEGS.md.

/** Lengths in m, speeds in m/s. `tracking`: terrain + interpolated height, no look-ahead, no rate limit. */
export type TerrainLegModel =
  | { kind: 'plane'; lookaheadM: number; spacingM: number; climbMs: number; sinkMs: number; speedMs: number }
  | { kind: 'tracking' };

export type PlaneTerrainParams = Omit<Extract<TerrainLegModel, { kind: 'plane' }>, 'kind'>;

/** ArduPlane's defaults of TERRAIN_LOOKAHD, TERRAIN_SPACING, TECS_CLMB_MAX, TECS_SINK_MAX, AIRSPEED_CRUISE. */
export const PLANE_TERRAIN_DEFAULTS: Readonly<PlaneTerrainParams> = {
  lookaheadM: 2000, spacingM: 100, climbMs: 5, sinkMs: 5, speedMs: 12,
};

/** One drawing section of a terrain-following leg, counted from the leg's start. */
export const TERRAIN_LEG_SECTION_M = 150;
/** A short piece in another colour on every section boundary marks the leg as terrain-following. */
const TERRAIN_LEG_JOINT_M = 24;
export const TERRAIN_LEG_JOINT_COLOR = '#ffffff';

const LOOKAHEAD_MAX_M = 1000;
/** ArduPlane's default TECS_HDEM_TCONST. */
const DEMAND_LAG_S = 3;
const EPS = 1e-6;

/** `dist` from the leg's start (the first sample). */
export interface LegSample { dist: number; elev: number | null }

const clamp = (v: number, lo: number, hi: number): number => Math.min(hi, Math.max(lo, v));

export function withLegSpeed(model: TerrainLegModel, speedMs: number | null | undefined): TerrainLegModel {
  return model.kind === 'plane' && speedMs != null && speedMs > 0 ? { ...model, speedMs } : model;
}

/** Interior gaps linear, the ends held at the nearest value; null without any terrain. */
function filledElev(samples: readonly LegSample[]): number[] | null {
  const n = samples.length;
  const out: (number | null)[] = samples.map((s) => s.elev);
  const first = out.findIndex((e) => e != null);
  if (first < 0) return null;
  let last = n - 1;
  while (out[last] == null) last--;
  for (let i = 0; i < first; i++) out[i] = out[first];
  for (let i = last + 1; i < n; i++) out[i] = out[last];
  let i = first;
  while (i <= last) {
    if (out[i] != null) { i++; continue; }
    const a = i - 1;
    let b = i;
    while (out[b] == null) b++;
    const span = samples[b].dist - samples[a].dist || 1;
    for (let k = i; k < b; k++) {
      out[k] = (out[a] as number) + ((out[b] as number) - (out[a] as number)) * ((samples[k].dist - samples[a].dist) / span);
    }
    i = b;
  }
  return out as number[];
}

/**
 * Flown MSL height at each sample; null when the leg has no terrain data (the caller keeps the straight line).
 * `startAgl` / `endAgl`: the two waypoint heights above their ground, `startMsl`: where the vehicle starts the leg.
 */
export function flownLegHeights(
  samples: readonly LegSample[], startAgl: number, endAgl: number, startMsl: number, model: TerrainLegModel,
): number[] | null {
  const n = samples.length;
  if (n < 2) return null;
  const elev = filledElev(samples);
  if (!elev) return null;
  const d0 = samples[0].dist;
  const dist = samples.map((s) => s.dist - d0);
  const len = dist[n - 1];
  const agl = (d: number) => startAgl + (endAgl - startAgl) * (len > 0 ? clamp(d / len, 0, 1) : 1);
  // No distance to fly: the vehicle is at the waypoint's height, not still at the start's.
  if (len <= EPS) return elev.map((e) => e + endAgl);
  if (model.kind === 'tracking') return elev.map((e, i) => e + agl(dist[i]));

  // Past the next waypoint the firmware reads its own terrain on; Kite holds the height at the waypoint.
  const terrainAt = (d: number): number => {
    if (d <= 0) return elev[0];
    if (d >= len) return elev[n - 1];
    let lo = 1;
    let hi = n - 1;
    while (lo < hi) {
      const m = (lo + hi) >> 1;
      if (dist[m] < d) lo = m + 1;
      else hi = m;
    }
    const span = dist[lo] - dist[lo - 1] || 1;
    return elev[lo - 1] + (elev[lo] - elev[lo - 1]) * ((d - dist[lo - 1]) / span);
  };

  const v = model.speedMs > 0 ? model.speedMs : PLANE_TERRAIN_DEFAULTS.speedMs;
  const k = (0.5 * model.climbMs) / v;
  const target = (d: number): number => {
    const td = terrainAt(d);
    let la = 0;
    if (model.spacingM > 0 && k > 0) {
      // The last sample sits at the end of the range, not a whole step past it: a step count that changes
      // along the leg would put a sawtooth into the target.
      const range = Math.min(len - d, model.lookaheadM);
      for (let s = model.spacingM; s < range - EPS; s += model.spacingM) la = Math.max(la, terrainAt(d + s) - td - k * s);
      if (range > EPS) la = Math.max(la, terrainAt(d + range) - td - k * range);
      la = clamp(la, 0, LOOKAHEAD_MAX_M);
    }
    return td + agl(d) + la;
  };

  // TECS shapes the demand: rate limit, then a first-order lag.
  const out: number[] = new Array(n);
  let limited = startMsl;
  let h = startMsl;
  out[0] = h;
  for (let i = 1; i < n; i++) {
    const dt = (dist[i] - dist[i - 1]) / v;
    limited += clamp(target(dist[i]) - limited, -model.sinkMs * dt, model.climbMs * dt);
    h += (limited - h) * (1 - Math.exp(-dt / DEMAND_LAG_S));
    out[i] = h;
  }
  return out;
}

/** `pts` cut at the ascending distances `cuts` (from the first point); a cut between two points gets a point of
 *  its own, shared by both runs. Cuts at or past the last point are ignored. */
function cutRuns<T>(pts: readonly T[], dist: (p: T) => number, lerp: (a: T, b: T, t: number) => T, cuts: readonly number[]): T[][] {
  if (pts.length === 0) return [];
  const d0 = dist(pts[0]);
  const runs: T[][] = [[pts[0]]];
  let k = 0;
  for (let i = 1; i < pts.length; i++) {
    const a = pts[i - 1];
    const b = pts[i];
    const da = dist(a) - d0;
    const db = dist(b) - d0;
    while (k < cuts.length && cuts[k] < db - EPS) {
      let p = a;
      if (cuts[k] > da + EPS) {
        p = lerp(a, b, (cuts[k] - da) / (db - da));
        runs[k].push(p);
      }
      k++;
      runs.push([p]);
    }
    runs[k].push(b);
  }
  return runs;
}

function legLength<T>(pts: readonly T[], dist: (p: T) => number): number {
  return pts.length ? dist(pts[pts.length - 1]) - dist(pts[0]) : 0;
}

/** A leg's points in its `TERRAIN_LEG_SECTION_M` sections; each run after the first starts at a boundary. */
export function legSectionRuns<T>(pts: readonly T[], dist: (p: T) => number, lerp: (a: T, b: T, t: number) => T): T[][] {
  const cuts: number[] = [];
  for (let c = TERRAIN_LEG_SECTION_M; c < legLength(pts, dist); c += TERRAIN_LEG_SECTION_M) cuts.push(c);
  return cutRuns(pts, dist, lerp, cuts);
}

/** The drawing pattern of a leg: the route colour with a short `joint` piece (`TERRAIN_LEG_JOINT_COLOR`) centred
 *  on every section boundary. */
export function legPatternRuns<T>(
  pts: readonly T[], dist: (p: T) => number, lerp: (a: T, b: T, t: number) => T,
): { pts: T[]; joint: boolean }[] {
  const cuts: number[] = [];
  const half = TERRAIN_LEG_JOINT_M / 2;
  for (let c = TERRAIN_LEG_SECTION_M; c < legLength(pts, dist); c += TERRAIN_LEG_SECTION_M) cuts.push(c - half, c + half);
  return cutRuns(pts, dist, lerp, cuts).map((run, k) => ({ pts: run, joint: k % 2 === 1 }));
}
