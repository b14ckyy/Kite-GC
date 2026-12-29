// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// AGL of the replay track, computed once per track for the map, the 3D map and the replay bar. The terrain
// is looked up once per track; late heights or a new warning limit only recompute from it.

import { writable } from 'svelte/store';
import { invoke } from '@tauri-apps/api/core';
import type { TelemetryRecord } from './flightlog';
import { computeTrackAgl, terrainStations, type TrackAgl } from '$lib/helpers/trackAgl';

export interface ReplayAglState {
  /** The track the state belongs to: a consumer showing another one ignores it. */
  track: TelemetryRecord[];
  status: 'loading' | 'ready' | 'unavailable';
  agl: TrackAgl | null;
}

export const replayAgl = writable<ReplayAglState | null>(null);

let wanted: { track: TelemetryRecord[]; warnAltitudeM: number } | null = null;
let lookupTrack: TelemetryRecord[] | null = null;
let terrain: { stations: number[]; ground: (number | null)[] } | null = null;
let gen = 0;

function publish(): void {
  if (!wanted || wanted.track !== lookupTrack || !terrain) return;
  const agl = computeTrackAgl(wanted.track, terrain.stations, terrain.ground, wanted.warnAltitudeM);
  replayAgl.set({ track: wanted.track, status: agl ? 'ready' : 'unavailable', agl });
}

/** `track` null = AGL not shown: nothing is looked up, and a lookup in flight only fills the cache. Call it
 *  again when the records got their `height_msl` late; the cached terrain is reused for the same track. */
export function updateReplayAgl(track: TelemetryRecord[] | null, warnAltitudeM: number): void {
  if (!track || track.length === 0) {
    wanted = null;
    // An empty track is the replay closed: the cached one must not outlive it.
    if (track) {
      lookupTrack = null;
      terrain = null;
      gen++;
    }
    replayAgl.set(null);
    return;
  }
  wanted = { track, warnAltitudeM };
  if (track === lookupTrack) {
    if (terrain) publish();
    else replayAgl.set({ track, status: 'loading', agl: null });
    return;
  }

  const my = ++gen;
  lookupTrack = track;
  terrain = null;
  replayAgl.set({ track, status: 'loading', agl: null });
  const stations = terrainStations(track);
  invoke<(number | null)[]>('terrain_elevations', { points: stations.map((i) => [track[i].lat, track[i].lon]) })
    .catch((e) => {
      console.warn('[replayAgl] terrain lookup failed', e);
      return stations.map(() => null);
    })
    .then((ground) => {
      if (my !== gen) return;
      if (ground.length !== stations.length) {
        console.warn(`[replayAgl] ${ground.length} terrain heights for ${stations.length} stations`);
        ground = stations.map(() => null);
      }
      terrain = { stations, ground };
      publish();
    });
}
