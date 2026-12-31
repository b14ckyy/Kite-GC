// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// Flown paths of the terrain-following legs of a drawn route (3D map, KML), sampled like the terrain profile.

import { invoke } from '@tauri-apps/api/core';
import { PROFILE_SPACING_M } from './terrainProfile';
import { flownLegHeights, withLegSpeed, type TerrainLegModel } from './terrainLegPath';

/** A located route point; `follows` and `speedMs` are about the leg INTO it. */
export interface RouteNode { lat: number; lon: number; altMsl: number; ground: number | null; follows: boolean; speedMs: number | null }

export interface FlownPoint { lat: number; lon: number; altMsl: number; ground: number | null; dist: number }

interface RawSample { dist_m: number; lat: number; lon: number; elev_m: number | null }

/** Per leg `nodes[s] → nodes[s + 1]`: its flown points, both ends included; null for a straight leg or one without
 *  terrain data. A leg starts where a flown leg before it ended. */
export async function flownRouteLegs(nodes: readonly RouteNode[], model: TerrainLegModel | null): Promise<(FlownPoint[] | null)[]> {
  const legs = nodes.length - 1;
  const out: (FlownPoint[] | null)[] = new Array(Math.max(0, legs)).fill(null);
  if (!model || legs < 1 || !nodes.some((n, k) => k > 0 && n.follows)) return out;
  // A failed sample keeps the straight leg. Jump repeats fly the same leg again: sampled once.
  const sampled = new Map<string, Promise<RawSample[] | null>>();
  const raws = await Promise.all(Array.from({ length: legs }, (_, s) => {
    const a = nodes[s];
    const b = nodes[s + 1];
    if (!b.follows) return Promise.resolve(null);
    const key = `${a.lat},${a.lon},${b.lat},${b.lon}`;
    let p = sampled.get(key);
    if (!p) {
      p = invoke<RawSample[]>('terrain_profile', { points: [[a.lat, a.lon], [b.lat, b.lon]], spacingM: PROFILE_SPACING_M })
        .catch((e) => {
          const message = `[terrain-legs] leg sampling failed, drawn straight: ${e}`;
          console.warn(message);
          void invoke('log_frontend', { level: 'warn', area: 'ui', message }).catch(() => {});
          return null;
        });
      sampled.set(key, p);
    }
    return p;
  }));
  let flownEnd: number | null = null;
  for (let s = 0; s < legs; s++) {
    const raw = raws[s];
    const a = nodes[s];
    const b = nodes[s + 1];
    const g0 = raw ? a.ground ?? raw.find((r) => r.elev_m != null)?.elev_m : null;
    const g1 = raw ? b.ground ?? [...raw].reverse().find((r) => r.elev_m != null)?.elev_m : null;
    const h: number[] | null = raw && g0 != null && g1 != null
      ? flownLegHeights(raw.map((r) => ({ dist: r.dist_m, elev: r.elev_m })), a.altMsl - g0, b.altMsl - g1, flownEnd ?? a.altMsl, withLegSpeed(model, b.speedMs))
      : null;
    if (!raw || !h) { flownEnd = null; continue; }
    out[s] = raw.map((r, i) => ({ lat: r.lat, lon: r.lon, altMsl: h[i], ground: r.elev_m, dist: r.dist_m }));
    flownEnd = h[h.length - 1];
  }
  return out;
}
