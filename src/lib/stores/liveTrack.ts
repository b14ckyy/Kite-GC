// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// Live flown track (RAM) of the active vehicle — lat/lon + altitude per point for the 3D trail and the
// Terrain Analyzer; cleared on each new arm, refilled from the recording when a flight is resumed.

import { get, writable } from 'svelte/store';
import { activeVehicleId, vehicles } from '$lib/stores/vehicles';

export interface LiveTrackPoint {
  lat: number;
  lon: number;
  alt_m: number; // sea level as `liveTrueMsl` gives it; the link's raw height where that is unknown
  mode_primary: string; // canonical flight-mode id (for the 3D trail's per-segment colour)
  timestamp_ms: number;
}

export const liveTrack = writable<LiveTrackPoint[]>([]);

// ── Multi-vehicle: `liveTrack` is the ACTIVE vehicle's track. Every vehicle's points are parked by id
// so a switch shows the new vehicle's own track (never a line joining two aircraft) and switching back
// restores the previous one. Points are appended by the page from the active telemetry, so a vehicle
// only grows its track while active — the 3D fleet layer draws the inactive ones from allTelemetry.
const tracks = new Map<string, LiveTrackPoint[]>();
let trackOwner: string | null = null;
activeVehicleId.subscribe((id) => {
  if (id === trackOwner) return;
  if (trackOwner) tracks.set(trackOwner, get(liveTrack));
  trackOwner = id;
  liveTrack.set(id ? (tracks.get(id) ?? []) : []);
});
vehicles.subscribe((known) => {
  for (const id of [...tracks.keys()]) if (!known.has(id) && id !== trackOwner) tracks.delete(id);
});

/** Don't add a point unless the craft moved at least this far (matches map trail). */
const MIN_DIST_M = 5;
const EARTH_R = 6371000;

function haversine(aLat: number, aLon: number, bLat: number, bLon: number): number {
  const toRad = Math.PI / 180;
  const dLat = (bLat - aLat) * toRad;
  const dLon = (bLon - aLon) * toRad;
  const la1 = aLat * toRad;
  const la2 = bLat * toRad;
  const h = Math.sin(dLat / 2) ** 2 + Math.cos(la1) * Math.cos(la2) * Math.sin(dLon / 2) ** 2;
  return 2 * EARTH_R * Math.asin(Math.min(1, Math.sqrt(h)));
}

export function appendLivePoint(lat: number, lon: number, alt_m: number, mode_primary: string, timestamp_ms: number): void {
  liveTrack.update((arr) => {
    if (arr.length > 0) {
      const last = arr[arr.length - 1];
      if (haversine(last.lat, last.lon, lat, lon) < MIN_DIST_M) return arr;
    }
    // Mutate in place (O(1) append); `update` still notifies subscribers.
    arr.push({ lat, lon, alt_m, mode_primary, timestamp_ms });
    return arr;
  });
}

export function clearLiveTrack(): void {
  liveTrack.set([]);
}

let restoredAtMs = 0;

/** Points the backend buffered while the page was hidden (BACKGROUND_TELEMETRY.md). A buffered
 *  flight that began after our last point is a new flight — start over. Not after a restore: its
 *  points are older than the buffer's flight start, which a reconnect resets. */
export function backfillLivePoints(points: LiveTrackPoint[], flightStartMs: number): void {
  if (points.length === 0) return;
  const cur = get(liveTrack);
  if (cur.length > 0 && cur[cur.length - 1].timestamp_ms < flightStartMs && flightStartMs > restoredAtMs) clearLiveTrack();
  for (const p of points) appendLivePoint(p.lat, p.lon, p.alt_m, p.mode_primary, p.timestamp_ms);
}

/** A resumed flight's earlier points, in front of those that arrived since.
 *  Emptied first: the 3D trail rebuilds only when the store shrinks. */
export function restoreLivePoints(points: LiveTrackPoint[]): LiveTrackPoint[] {
  if (points.length === 0) return get(liveTrack);
  restoredAtMs = Date.now();
  const lastMs = points[points.length - 1].timestamp_ms;
  const merged = [...points, ...get(liveTrack).filter((p) => p.timestamp_ms > lastMs)];
  liveTrack.set([]);
  liveTrack.set(merged);
  return merged;
}
