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

/** Altitude reference of a waypoint: home-relative, MSL, or above the terrain under it. */
export type AltRef = 'rel' | 'amsl' | 'trn';

/** Altitude differences are only meaningful when every point shares one REL or AMSL reference; a
 *  terrain-relative point differs from its neighbour by the ground under both. */
export function altDeltasKnown(refs: Iterable<AltRef>): boolean {
  return sameAltRef(refs, true);
}

/** Every point in one reference: a lowest-to-highest range means something only then. */
export function sameAltRef(refs: Iterable<AltRef>, noTerrain = false): boolean {
  let first: AltRef | null = null;
  for (const r of refs) {
    if (first !== null && ((noTerrain && r === 'trn') || r !== first)) return false;
    first = r;
  }
  return true;
}

/** One flight-path node, already resolved by the per-stack adapter. */
export interface RoutePoint {
  lat: number; // degrees
  lon: number; // degrees
  altM: number; // metres in `altRef`, as the waypoint stores it
  altRef: AltRef;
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
  /** null when the points do not share one REL or AMSL reference (see `altDeltasKnown`). */
  climbM: number | null;
  descentM: number | null;
  /** Total flight time (s), or null when any travel leg's speed is unknown (we don't guess). */
  timeS: number | null;
}

/** `extraHoldS` (e.g. INAV timed PosHolds) is added only when the travel time itself is known. */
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

  const altKnown = altDeltasKnown(points.map((p) => p.altRef));
  return {
    geoCount: points.length,
    legDistanceM,
    climbM: altKnown ? climbM : null,
    descentM: altKnown ? descentM : null,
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
export type MetadataPoint = { lat: number; lon: number; altM: number; altRef: AltRef; outOfBox?: boolean } | null;

/** Straight legs between consecutive located items, jumps not followed. All null without a located item. */
export function computeRouteMetadata(wpCount: number, path: MetadataPoint[]): MissionMetadata {
  const bndbox: MissionMetadata['bndbox'] = { minLat: null, minLon: null, maxLat: null, maxLon: null };
  let located = 0;
  let boxed = 0;
  let dist = 0;
  const refs: AltRef[] = [];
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
      refs.push(p.altRef);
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
  // A difference needs one REL or AMSL reference, the range one reference of any kind.
  const oneRef = sameAltRef(refs);
  return {
    wpCount, totalDistanceM: located > 1 ? dist : 0, altDiffM: altDeltasKnown(refs) ? maxA - minA : null,
    maxAltM: oneRef ? maxA : null, minAltM: oneRef ? minA : null, bndbox,
  };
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
