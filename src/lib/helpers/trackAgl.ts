// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// Height above the terrain along a replay track for the AGL colour mode. Terrain is sampled no finer
// than its own grid; the colour only changes at a station.

import { haversineDistance } from '$lib/utils/geo';
import { isValidGpsCoordinate } from './telemetry';
import { GRADIENT_STEPS } from './trackColors';

/** Copernicus GLO-30 post spacing: a closer lookup only interpolates between the same posts. */
export const AGL_STATION_SPACING_M = 30;

export interface AglPoint {
  lat: number | null;
  lon: number | null;
  height_msl?: number;
  nav_alt_m: number | null;
  baro_alt_m: number | null;
}

export interface TrackAgl {
  /** Keyed by the record objects of the computed track (a copy of a record finds nothing); held from one
   *  colour station to the next. No entry where the terrain under the record is unknown. */
  values: Map<AglPoint, number>;
  /** Top of the colour scale: the warning limit, or the track's highest AGL with the limit off. */
  scaleMax: number;
  limitOn: boolean;
}

/** Indices of the records whose terrain is looked up: the first and last valid fix and every fix at least
 *  AGL_STATION_SPACING_M (straight line) from the previous station. */
export function terrainStations(track: readonly AglPoint[]): number[] {
  const out: number[] = [];
  let lastLat = 0;
  let lastLon = 0;
  let lastValid = -1;
  for (let i = 0; i < track.length; i++) {
    const { lat, lon } = track[i];
    if (!isValidGpsCoordinate(lat, lon)) continue;
    lastValid = i;
    if (out.length === 0 || haversineDistance(lastLat, lastLon, lat!, lon!) >= AGL_STATION_SPACING_M) {
      out.push(i);
      lastLat = lat!;
      lastLon = lon!;
    }
  }
  if (lastValid >= 0 && out[out.length - 1] !== lastValid) out.push(lastValid);
  return out;
}

/**
 * AGL per record from the terrain at `stations` (`ground` index-aligned with it, null = no data). Terrain
 * between two stations with data is linear over the flown distance; a single station without data is
 * bridged, past a longer run there is none. A record without `height_msl` flies at the terrain under the first fix plus its launch-relative
 * altitude. Null when no record gets a value.
 */
export function computeTrackAgl(
  track: readonly AglPoint[],
  stations: readonly number[],
  ground: readonly (number | null)[],
  warnAltitudeM: number,
): TrackAgl | null {
  const valid: number[] = [];
  const dist: number[] = [];
  let prev = -1;
  for (let i = 0; i < track.length; i++) {
    const p = track[i];
    if (!isValidGpsCoordinate(p.lat, p.lon)) continue;
    const d = prev < 0 ? 0 : dist[dist.length - 1] + haversineDistance(track[prev].lat!, track[prev].lon!, p.lat!, p.lon!);
    valid.push(i);
    dist.push(d);
    prev = i;
  }

  const stationDist: number[] = [];
  for (let v = 0, s = 0; v < valid.length && s < stations.length; v++) {
    if (valid[v] === stations[s]) stationDist[s++] = dist[v];
  }
  // One station without data between stations with data is a sample on a tile edge, not a hole: bridged.
  // Longer runs stay unknown, and every record belongs to the station at or before it.
  const filled = stations.map((_, s) => {
    const at = (j: number) => {
      const g = ground[j];
      return g != null && Number.isFinite(g) ? g : null;
    };
    const g = at(s);
    if (g != null) return g;
    const a = s > 0 ? at(s - 1) : null;
    const c = s + 1 < stations.length ? at(s + 1) : null;
    if (a == null || c == null) return s === 0 || s === stations.length - 1 ? (a ?? c) : null;
    const span = stationDist[s + 1] - stationDist[s - 1];
    return span > 0 ? a + ((stationDist[s] - stationDist[s - 1]) / span) * (c - a) : a;
  });
  const known = (s: number) => filled[s];
  const terrain: (number | null)[] = [];
  let k = -1;
  valid.forEach((i, v) => {
    while (k + 1 < stations.length && stations[k + 1] <= i) k++;
    const g0 = k < 0 ? null : known(k);
    if (g0 == null) {
      terrain.push(null);
      return;
    }
    const g1 = k + 1 < stations.length ? known(k + 1) : null;
    if (g1 == null) {
      terrain.push(g0);
      return;
    }
    const span = stationDist[k + 1] - stationDist[k];
    terrain.push(span > 0 ? g0 + ((dist[v] - stationDist[k]) / span) * (g1 - g0) : g0);
  });

  const startGround = terrain[0] ?? null;
  const height = valid.map((i): number | null => {
    const p = track[i];
    if (p.height_msl != null) return p.height_msl;
    return startGround == null ? null : startGround + (p.nav_alt_m ?? p.baro_alt_m ?? 0);
  });
  const raw = height.map((h, v) => {
    const g = terrain[v];
    return h == null || g == null ? null : h - g;
  });
  if (!raw.some((a) => a != null)) return null;

  const limitOn = warnAltitudeM > 0;
  let scaleMax = warnAltitudeM;
  if (!limitOn) {
    scaleMax = 0;
    for (const a of raw) if (a != null && a > scaleMax) scaleMax = a;
  }
  const step = scaleMax / GRADIENT_STEPS;

  // The forced end station only closes the terrain line: as a colour station it would leave a stub.
  const colourAt = new Set(stations);
  const n = stations.length;
  if (n >= 2) {
    const a = track[stations[n - 2]];
    const b = track[stations[n - 1]];
    if (haversineDistance(a.lat!, a.lon!, b.lat!, b.lon!) < AGL_STATION_SPACING_M) colourAt.delete(stations[n - 1]);
  }

  const values = new Map<AglPoint, number>();
  let held: number | null = null;
  let refHeight = 0;
  valid.forEach((i, v) => {
    const h = height[v];
    // A climb or descent on the spot never covers the station spacing: one colour step of height counts too.
    if (v === 0 || colourAt.has(i) || (h != null && step > 0 && Math.abs(h - refHeight) >= step)) {
      held = raw[v];
      refHeight = h ?? refHeight;
    }
    if (held != null) values.set(track[i], held);
  });

  return { values, scaleMax, limitOn };
}
