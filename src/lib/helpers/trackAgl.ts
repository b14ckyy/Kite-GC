// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// Height above the terrain along a replay track for the AGL colour mode. Terrain is sampled no finer
// than its own grid; the colour only changes at a station.

import { haversineDistance } from '$lib/utils/geo';
import { isValidGpsCoordinate } from './telemetry';
import { GRADIENT_STEPS } from './trackColors';

/** Copernicus GLO-30 grid spacing: a closer lookup returns the same cell again. */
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
   *  colour station to the next. */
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
 * between stations is linear over the flown distance. A record without `height_msl` flies at the terrain
 * under the first fix plus its launch-relative altitude. Null when no station has terrain.
 */
export function computeTrackAgl(
  track: readonly AglPoint[],
  stations: readonly number[],
  ground: readonly (number | null)[],
  warnAltitudeM: number,
): TrackAgl | null {
  const knownIdx: number[] = [];
  const knownGround: number[] = [];
  stations.forEach((idx, k) => {
    const g = ground[k];
    if (g != null && Number.isFinite(g)) {
      knownIdx.push(idx);
      knownGround.push(g);
    }
  });
  if (knownIdx.length === 0) return null;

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

  // Flown distance of each station with terrain; both lists run in track order.
  const knownDist: number[] = [];
  for (let v = 0, k = 0; v < valid.length && k < knownIdx.length; v++) {
    if (valid[v] === knownIdx[k]) {
      knownDist.push(dist[v]);
      k++;
    }
  }

  const terrain: number[] = [];
  let j = 0;
  const last = knownDist.length - 1;
  for (const d of dist) {
    if (d <= knownDist[0]) {
      terrain.push(knownGround[0]);
      continue;
    }
    while (j < last && knownDist[j + 1] <= d) j++;
    if (j >= last) {
      terrain.push(knownGround[last]);
      continue;
    }
    const span = knownDist[j + 1] - knownDist[j];
    const t = span > 0 ? (d - knownDist[j]) / span : 0;
    terrain.push(knownGround[j] + t * (knownGround[j + 1] - knownGround[j]));
  }

  const startGround = terrain[0];
  const height = valid.map((i) => {
    const p = track[i];
    return p.height_msl ?? startGround + (p.nav_alt_m ?? p.baro_alt_m ?? 0);
  });
  const raw = height.map((h, v) => h - terrain[v]);

  const limitOn = warnAltitudeM > 0;
  let scaleMax = warnAltitudeM;
  if (!limitOn) {
    scaleMax = 0;
    for (const a of raw) if (a > scaleMax) scaleMax = a;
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
  let held = 0;
  let refHeight = 0;
  valid.forEach((i, v) => {
    // A climb or descent on the spot never covers the station spacing: one colour step of height counts too.
    if (v === 0 || colourAt.has(i) || (step > 0 && Math.abs(height[v] - refHeight) >= step)) {
      held = raw[v];
      refHeight = height[v];
    }
    values.set(track[i], held);
  });

  return { values, scaleMax, limitOn };
}
