// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// Stands in for `@tauri-apps/api/core` in the golden-master bundle: the INAV mission commands the store
// sequences reach, on one in-memory list, `mission_db_get` on given rows and `terrain_elevations` from a given
// function. Wire shape only, not the Rust store's renumbering.

import type { Mission, Waypoint } from '$lib/helpers/inavMissionTypes';

interface StubArgs {
  id?: number;
  waypoints?: Waypoint[];
  index?: number;
  action?: number;
  lat?: number;
  lon?: number;
  altitude?: number;
  p1?: number;
  p2?: number;
  p3?: number;
  flag?: number;
  altMode?: number;
  points?: [number, number][];
}

let stored: Waypoint[] = [];
const libraryRows = new Map<number, unknown>();
let terrain: ((lat: number, lon: number) => number | null) | null = null;

/** The ground `terrain_elevations` answers with; null: the command is refused, as without a stub. */
export function setTerrain(fn: ((lat: number, lon: number) => number | null) | null): void {
  terrain = fn;
}

/** The rows `mission_db_get` answers with. */
export function setLibraryRows(rows: { id: number }[]): void {
  libraryRows.clear();
  for (const r of rows) libraryRows.set(r.id, r);
}

const copy = (wps: Waypoint[]): Waypoint[] => wps.map((w) => ({ ...w }));

function fromArgs(a: StubArgs, number: number): Waypoint {
  return {
    number, action: a.action ?? 0, lat: a.lat ?? 0, lon: a.lon ?? 0, altitude: a.altitude ?? 0,
    p1: a.p1 ?? 0, p2: a.p2 ?? 0, p3: a.p3 ?? 0, flag: a.flag ?? 0, alt_mode: a.altMode ?? 0,
  };
}

function reply(): Mission {
  return { waypoints: copy(stored), info: { max_waypoints: 120, is_valid: true, wp_count: stored.length }, dirty: false };
}

export async function invoke<T>(cmd: string, args: StubArgs = {}): Promise<T> {
  const index = args.index ?? 0;
  switch (cmd) {
    case 'mission_db_get': return (libraryRows.get(args.id ?? -1) ?? null) as T;
    case 'terrain_elevations': {
      const ground = terrain;
      if (!ground) throw new Error('mission golden master: no terrain set');
      return (args.points ?? []).map(([lat, lon]) => ground(lat, lon)) as T;
    }
    case 'mission_set': stored = copy(args.waypoints ?? []); break;
    case 'mission_clear': stored = []; break;
    case 'mission_add_wp': stored.push(fromArgs(args, stored.length + 1)); break;
    case 'mission_insert_wp': stored.splice(index, 0, fromArgs(args, index + 1)); break;
    case 'mission_remove_wp': stored.splice(index, 1); break;
    case 'mission_update_wp': stored[index] = fromArgs(args, stored[index]?.number ?? index + 1); break;
    default: throw new Error(`mission golden master: no stub for the Tauri command ${cmd}`);
  }
  return reply() as T;
}
