// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// Neutral route model of a mission: both systems map their waypoints onto it, so distance, climb, time
// and the library metadata are computed once. Time is null unless every leg has an explicit speed.

const EARTH_R = 6371000;

/** Great-circle distance in metres between two lat/lon points (degrees). */
export function haversineM(aLat: number, aLon: number, bLat: number, bLon: number): number {
  const d2r = Math.PI / 180;
  const dLat = (bLat - aLat) * d2r;
  const dLon = (bLon - aLon) * d2r;
  const h =
    Math.sin(dLat / 2) ** 2 +
    Math.cos(aLat * d2r) * Math.cos(bLat * d2r) * Math.sin(dLon / 2) ** 2;
  return 2 * EARTH_R * Math.asin(Math.min(1, Math.sqrt(h)));
}

/** One flight-path node, already resolved by the per-stack adapter. */
export interface RoutePoint {
  lat: number; // degrees
  lon: number; // degrees
  altM: number; // metres (reference-agnostic — used only for climb/descent deltas)
  /** Cruise speed (m/s) in effect for the leg ENDING at this point, or null when unknown. */
  legSpeedMs: number | null;
}

/** One executable mission step for the jump simulator: a flight-path node, a jump redirect, or
 *  neither (a modifier / non-geo command). A jump's `targetIndex` points into the SAME command array
 *  (the per-stack adapter maps its target WP number / tag to an index). */
export interface RouteCommand {
  point: RoutePoint | null;
  jump: { targetIndex: number; repeats: number } | null;
  /** A point-less step after which the path does not continue from the point before (a leg home). Ignored by
   *  the stats. */
  breaksPath?: boolean;
}

export interface SimulatedRoute {
  /** Flight-path nodes actually flown, with jumps expanded (cross-jump legs included). */
  points: RoutePoint[];
  /** An infinite jump (repeats < 0) was present — the route is one pass plus a "repeats forever" hint. */
  hasInfiniteJump: boolean;
  /** The step cap was hit (a pathological config) — the returned points are a partial traversal. */
  truncated: boolean;
}

/** `simulateRoute` with the command index of each point and whether a `breaksPath` step ran before it. */
export interface RouteTrace extends SimulatedRoute {
  sources: number[];
  breakBefore: boolean[];
}

/** Jump counters are one-shot (ArduPilot / INAV: nested loops do not multiply); an infinite jump is not taken,
 *  only flagged, so the route is one full pass. */
export function traceRoute(cmds: RouteCommand[], maxSteps = 50000): RouteTrace {
  const points: RoutePoint[] = [];
  const sources: number[] = [];
  const breakBefore: boolean[] = [];
  const finiteRemaining = new Map<number, number>(); // jump index → remaining finite repeats
  let hasInfiniteJump = false;
  let truncated = false;
  let pendingBreak = false;
  let pc = 0;
  let steps = 0;

  while (pc >= 0 && pc < cmds.length) {
    if (++steps > maxSteps) { truncated = true; break; }
    const c = cmds[pc];
    if (c.point) {
      points.push(c.point); sources.push(pc); breakBefore.push(pendingBreak);
      pendingBreak = false; pc++; continue;
    }
    if (c.breaksPath) pendingBreak = true;
    if (c.jump && c.jump.targetIndex >= 0 && c.jump.targetIndex < cmds.length) {
      const { targetIndex, repeats } = c.jump;
      if (repeats < 0) { hasInfiniteJump = true; pc++; continue; }
      let rem = finiteRemaining.get(pc);
      if (rem === undefined) rem = repeats;
      if (rem > 0) { finiteRemaining.set(pc, rem - 1); pc = targetIndex; continue; }
      finiteRemaining.set(pc, 0); pc++; continue;
    }
    pc++; // modifier / non-geo / invalid jump target → skip
  }
  return { points, hasInfiniteJump, truncated, sources, breakBefore };
}

/** The flight-path nodes actually flown, jumps expanded (`traceRoute`). */
export function simulateRoute(cmds: RouteCommand[], maxSteps = 50000): SimulatedRoute {
  const { points, hasInfiniteJump, truncated } = traceRoute(cmds, maxSteps);
  return { points, hasInfiniteJump, truncated };
}

export interface RouteStats {
  /** Number of flight-path nodes. */
  geoCount: number;
  legDistanceM: number;
  climbM: number;
  descentM: number;
  /** Total flight time (s), or null when any travel leg's speed is unknown (we don't guess). */
  timeS: number | null;
}

/**
 * Distance / climb / descent / time over an ordered list of flight-path nodes. `extraHoldS` is added
 * to the time (e.g. INAV timed PosHolds) — but only when the travel time itself is known, since a total
 * is meaningless without it.
 */
export function computeRouteStats(points: RoutePoint[], extraHoldS = 0): RouteStats {
  let legDistanceM = 0;
  let climbM = 0;
  let descentM = 0;
  let timeS = 0;
  let timeKnown = true;

  let prev: RoutePoint | null = null;
  for (const p of points) {
    if (prev) {
      const d = haversineM(prev.lat, prev.lon, p.lat, p.lon);
      legDistanceM += d;
      const dAlt = p.altM - prev.altM;
      if (dAlt > 0) climbM += dAlt;
      else descentM += -dAlt;
      if (p.legSpeedMs && p.legSpeedMs > 0) timeS += d / p.legSpeedMs;
      else if (d > 0) timeKnown = false; // a leg of no length needs no speed
    }
    prev = p;
  }

  return {
    geoCount: points.length,
    legDistanceM,
    climbM,
    descentM,
    timeS: points.length > 1 && timeKnown ? timeS + extraHoldS : null,
  };
}

/** Geometry stored with a library row. */
export interface MissionMetadata {
  wpCount: number;
  totalDistanceM: number | null;
  altDiffM: number | null;
  maxAltM: number | null;
  minAltM: number | null;
  bndbox: {
    minLat: number | null;
    minLon: number | null;
    maxLat: number | null;
    maxLon: number | null;
  };
}

/** A located item in degrees and metres; `null` in the list breaks the path (no leg across it). `outOfBox`:
 *  measured, but not part of the bounding box. */
export type MetadataPoint = { lat: number; lon: number; altM: number; outOfBox?: boolean } | null;

/** Straight legs between consecutive located items, jumps not followed. All null without a located item. */
export function computeRouteMetadata(wpCount: number, path: MetadataPoint[]): MissionMetadata {
  const bndbox: MissionMetadata['bndbox'] = { minLat: null, minLon: null, maxLat: null, maxLon: null };
  let located = 0;
  let boxed = 0;
  let dist = 0;
  let prev: MetadataPoint = null;
  let maxA = -Infinity;
  let minA = Infinity;
  let minLat = Infinity;
  let minLon = Infinity;
  let maxLat = -Infinity;
  let maxLon = -Infinity;
  for (const p of path) {
    if (p) {
      located++;
      if (prev) dist += haversineM(prev.lat, prev.lon, p.lat, p.lon);
      maxA = Math.max(maxA, p.altM);
      minA = Math.min(minA, p.altM);
      if (!p.outOfBox) {
        boxed++;
        minLat = Math.min(minLat, p.lat);
        maxLat = Math.max(maxLat, p.lat);
        minLon = Math.min(minLon, p.lon);
        maxLon = Math.max(maxLon, p.lon);
      }
    }
    prev = p;
  }
  if (located === 0) {
    return { wpCount, totalDistanceM: null, altDiffM: null, maxAltM: null, minAltM: null, bndbox };
  }
  if (boxed > 0) {
    bndbox.minLat = minLat;
    bndbox.minLon = minLon;
    bndbox.maxLat = maxLat;
    bndbox.maxLon = maxLon;
  }
  return { wpCount, totalDistanceM: located > 1 ? dist : 0, altDiffM: maxA - minA, maxAltM: maxA, minAltM: minA, bndbox };
}

/** The metadata columns of a library row. */
export function metadataColumns(m: MissionMetadata) {
  return {
    wp_count: m.wpCount,
    total_distance_m: m.totalDistanceM,
    alt_diff_m: m.altDiffM,
    max_alt_m: m.maxAltM,
    min_alt_m: m.minAltM,
    bndbox_min_lat: m.bndbox.minLat,
    bndbox_min_lon: m.bndbox.minLon,
    bndbox_max_lat: m.bndbox.maxLat,
    bndbox_max_lon: m.bndbox.maxLon,
  };
}
