// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2027 Marc Hoffmann (b14ckyy)

// Black casing under the 2D flight track. A run is cut into chunks, each drawn as casing + colour in flight
// order, so where the track crosses itself the casing of the later pass runs over the earlier one.

import L from 'leaflet';

/** Butt caps: a round cap would reach into the colour of the chunk before it. */
const CASING: L.PolylineOptions = { color: '#000', weight: 4.4, opacity: 0.85, lineCap: 'butt', interactive: false };

export const TRACK_OPACITY = 0.95;
/** Segments per chunk of the live trail. */
export const TRAIL_CHUNK = 100;

export function trackCasing(points: L.LatLngExpression[]): L.Polyline {
  return L.polyline(points, CASING);
}

/** Chunk size for a finished track of `total` points: bounded path count, crossings still apart. */
export function trackChunk(total: number): number {
  return Math.max(32, Math.ceil(total / 200));
}

/** Casing and colour lines of one run, in drawing order; neighbouring chunks share their joint point. */
export function outlinedRun(points: L.LatLngExpression[], style: L.PolylineOptions, chunk: number): L.Polyline[] {
  const lines: L.Polyline[] = [];
  for (let i = 0; i < points.length - 1; i += chunk) {
    const part = points.slice(i, i + chunk + 1);
    lines.push(trackCasing(part), L.polyline(part, style));
  }
  return lines;
}
