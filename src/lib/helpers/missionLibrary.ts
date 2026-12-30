// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// Library payload: content hash (hashWaypoints over the form the FC gets, AGL → AMSL) + metadata.
// Dev-Docs archive/MISSION_LIBRARY_AND_DB.md.

import { get } from 'svelte/store';
import { invoke } from '@tauri-apps/api/core';
import { hashWaypoints, toDeg, altToM, fliesOverHome, WpAction, WP_FLAG_LAST, ALT_MODE_AMSL, ALT_MODE_AGL, launchPoint, type Waypoint } from '$lib/stores/mission';
import type { LibraryMissionInput } from '$lib/stores/flightlogTypes';
import { missionDbFindByHash, missionDbList, missionDbMerge, missionDbSetHash } from '$lib/stores/flightlog';
import {
  computeRouteMetadata, computeRouteStats, metadataColumns, simulateRoute,
  type AltRef, type MetadataPoint, type MissionMetadata, type RouteCommand,
} from '$lib/helpers/missionRoute';
import { arduMissionKey, arduPlannerKey, px4BareKey } from '$lib/helpers/arduStoredForm';
import { isFlightPathWp } from '$lib/helpers/missionGeometry';
import type { ArduWaypoint } from '$lib/helpers/arduMissionTypes';
import { hasArduAgl } from '$lib/helpers/arduAltRef';

export type { MissionMetadata };

/** SHA-256 hex of a string. Shared with the ArduPilot library builder so both protocols derive
 *  their DB `content_hash` the same way. */
export async function sha256Hex(s: string): Promise<string> {
  const buf = await crypto.subtle.digest('SHA-256', new TextEncoder().encode(s));
  return [...new Uint8Array(buf)].map((b) => b.toString(16).padStart(2, '0')).join('');
}

/** Auto-name for fresh missions: "New Mission - YYYY-MM-DD HH:MM". */
export function autoMissionName(): string {
  const d = new Date();
  const p = (n: number) => String(n).padStart(2, '0');
  return `New Mission - ${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())} ${p(d.getHours())}:${p(d.getMinutes())}`;
}

const hasAgl = (wps: Waypoint[]) => wps.some((w) => (w.alt_mode ?? 0) === ALT_MODE_AGL);

/** An AGL fly-by-home is flown as REL (backend `agl_over_home`). */
function inavAltRef(w: Waypoint): AltRef {
  const mode = w.alt_mode ?? ((w.p3 & 1) ? ALT_MODE_AMSL : 0);
  if (mode === ALT_MODE_AMSL) return 'amsl';
  if (mode === ALT_MODE_AGL) return fliesOverHome(w) ? 'rel' : 'trn';
  return 'rel';
}

/** SHA-256 over the FC form (AGL resolved). Without terrain the AGL form is hashed; `rehashLibraryMissions`
 *  fixes it later. */
export async function missionContentHash(wps: Waypoint[]): Promise<string> {
  let resolved = wps;
  if (hasAgl(wps)) {
    try {
      resolved = await invoke<Waypoint[]>('mission_resolve_agl', { waypoints: wps });
    } catch (e) {
      // `no-terrain:<wp number>` — NO_TERRAIN_ERROR (commands/mission.rs).
      if (!String(e).startsWith('no-terrain:')) throw e;
    }
  }
  return sha256Hex(hashWaypoints(resolved));
}

/** Entries under an older hash rule (AGL form; ArduPilot / PX4: planner values; PX4: no system prefix) are
 *  re-hashed; one whose new hash another entry holds keeps its old one and is tried again next run. A row in
 *  `imported` (just added by a `.kflight` import) is merged into that entry instead. */
export async function rehashLibraryMissions(dbPath: string, imported?: ReadonlySet<number>): Promise<void> {
  // Oldest first, imported rows last (they carry the file's date): of two entries that end up with one hash,
  // the library's own takes it. Rows without terrain lookups first: an INAV or AGL row may wait for a terrain
  // tile, and a save in between would not find a row still under its old hash.
  const rows = (await missionDbList(dbPath)).reverse();
  const waits = (m: { format: string; waypoints_json: string }) => m.format === 'inav' || m.waypoints_json.includes('"agl":true');
  const rank = (m: { id: number; format: string; waypoints_json: string }) => (waits(m) ? 2 : 0) + (imported?.has(m.id) ? 1 : 0);
  for (const m of rows.sort((a, b) => rank(a) - rank(b))) {
    if (m.format !== 'inav' && m.format !== 'ardupilot' && m.format !== 'px4') continue;
    let wps: unknown;
    try {
      wps = JSON.parse(m.waypoints_json);
    } catch {
      continue;
    }
    if (!Array.isArray(wps)) continue;
    try {
      const home = m.home_lat != null && m.home_lon != null ? { lat: m.home_lat, lon: m.home_lon } : null;
      const hash = m.format === 'inav'
        ? await inavRehash(wps, m.content_hash)
        : await arduRehash(wps, m.content_hash, m.format, m.vehicle_class, home);
      if (!hash || (await missionDbSetHash(m.id, hash, m.content_hash, dbPath))) continue;
      const holder = imported?.has(m.id) ? await missionDbFindByHash(hash, dbPath) : null;
      if (holder && holder.id !== m.id && holder.format === m.format) {
        await missionDbMerge(m.id, holder.id, dbPath);
      } else {
        console.warn(`[mission] library entry ${m.id} keeps its old hash: another entry holds the new one, or the entry changed meanwhile`);
      }
    } catch (e) {
      console.warn(`[mission] library entry ${m.id} keeps its old hash`, e);
    }
  }
}

async function inavRehash(wps: Waypoint[], current: string): Promise<string | null> {
  if (!hasAgl(wps)) return null;
  // An AGL fly-by-home was hashed as AMSL over its stored position: no old form to know the entry by, so its
  // hash is taken anew (no terrain: thrown, the entry keeps its hash until the next run).
  if (wps.some((w) => (w.alt_mode ?? 0) === ALT_MODE_AGL && fliesOverHome(w))) {
    const hash = await sha256Hex(hashWaypoints(await invoke<Waypoint[]>('mission_resolve_agl', { waypoints: wps })));
    return hash !== current ? hash : null;
  }
  if (current !== (await sha256Hex(hashWaypoints(wps)))) return null;
  const hash = await missionContentHash(wps);
  return hash !== current ? hash : null;
}

/** An AGL row hashed without terrain is resolved once the terrain is there, like an INAV one. */
async function arduRehash(
  wps: ArduWaypoint[], current: string, format: string, cls: string | null, home: { lat: number; lon: number } | null,
): Promise<string | null> {
  if (hasArduAgl(wps)) {
    if (current !== (await sha256Hex(arduMissionKey(wps, format, cls)))) return null;
    // Imported here: that helper imports this one.
    const { arduMissionContentHash } = await import('$lib/helpers/missionLibraryArdu');
    const hash = await arduMissionContentHash(wps, format, cls, home);
    return hash !== current ? hash : null;
  }
  const old = current === (await sha256Hex(arduPlannerKey(wps)))
    || (format === 'px4' && current === (await sha256Hex(px4BareKey(wps))));
  if (!old) return null;
  const hash = await sha256Hex(arduMissionKey(wps, format, cls));
  return hash !== current ? hash : null;
}

/** The library entry of these waypoints and its own waypoint list — which differs from `wps` where the
 *  entry holds AGL waypoints and `wps` is the resolved form (`sameForm` false). */
export async function findLibraryMission(
  wps: Waypoint[],
  dbPath: string,
): Promise<{ id: number; waypoints: Waypoint[]; sameForm: boolean; home: { lat: number; lng: number } | null } | null> {
  const m = await missionDbFindByHash(await missionContentHash(wps), dbPath);
  if (!m) return null;
  const waypoints: Waypoint[] = JSON.parse(m.waypoints_json);
  const home = m.home_lat != null && m.home_lon != null ? { lat: m.home_lat, lng: m.home_lon } : null;
  return { id: m.id, waypoints, sameForm: hashWaypoints(waypoints) === hashWaypoints(wps), home };
}

/** Geometry metadata over the flown waypoints, a POI is not one (legs only; launch→WP1 not included). */
export function computeMissionMetadata(wps: Waypoint[]): MissionMetadata {
  const path: MetadataPoint[] = [];
  for (const w of wps) {
    if (isFlightPathWp(w.action) && !(w.lat === 0 && w.lon === 0)) {
      path.push({ lat: toDeg(w.lat), lon: toDeg(w.lon), altM: altToM(w.altitude), altRef: inavAltRef(w) });
    }
    // A mission set: no leg from the end of one mission to the start of the next.
    if (w.flag === WP_FLAG_LAST) path.push(null);
  }
  return computeRouteMetadata(wps.length, path);
}

export interface MissionStats {
  /** Flown route nodes of the active part (up to the first Land/RTH), jump repeats included; a POI is not one. */
  geoCount: number;
  /** Sum of straight-line leg distances between them (launch→WP1 not included). */
  legDistanceM: number;
  /** Positive totals; null when the waypoints' altitude references do not allow a difference. */
  climbM: number | null;
  descentM: number | null;
  /** Flight time in seconds, or null when not every leg has an explicitly-set WP speed (we don't
   *  guess a cruise speed). With <2 geo-WPs it's also null. */
  estTimeS: number | null;
  /** A PosHold-∞ is present → the real flight time is unbounded (the value is a lower bound). */
  hasUnlimitedHold: boolean;
  /** An infinite JUMP loop is present → distance/time are one full pass; the real flight repeats forever. */
  hasInfiniteJump: boolean;
}

/** The part up to and including the first Land / RTH, one command per waypoint of `active`. A POI and a point
 *  at 0/0 are not flown. */
export function inavRouteCommands(wps: Waypoint[]): { active: Waypoint[]; cmds: RouteCommand[] } {
  const endIdx = wps.findIndex((w) => w.action === WpAction.Land || w.action === WpAction.Rth);
  const active = endIdx >= 0 ? wps.slice(0, endIdx + 1) : wps;

  // A Waypoint / Land with p1 > 0 (cm/s) sets the leg speed from there on; a Jump's p1 is its 1-based target
  // position, p2 the repeats (-1 = infinite).
  let curSpeedMs: number | null = null;
  const cmds: RouteCommand[] = active.map((w) => {
    if ((w.action === WpAction.Waypoint || w.action === WpAction.Land) && w.p1 > 0) {
      curSpeedMs = w.p1 / 100;
    }
    if (w.action === WpAction.Jump) {
      return { point: null, jump: { targetIndex: Math.round(w.p1) - 1, repeats: Math.round(w.p2) } };
    }
    if (isFlightPathWp(w.action) && !(w.lat === 0 && w.lon === 0)) {
      return {
        point: { lat: toDeg(w.lat), lon: toDeg(w.lon), altM: altToM(w.altitude), altRef: inavAltRef(w), legSpeedMs: curSpeedMs },
        jump: null,
      };
    }
    return { point: null, jump: null };
  });
  return { active, cmds };
}

/** Over `inavRouteCommands`, jumps followed (`simulateRoute`: an infinite one counts one pass). Time only when
 *  every leg has an explicit speed (`p1`, cm/s). */
export function computeMissionStats(wps: Waypoint[]): MissionStats {
  const { active, cmds } = inavRouteCommands(wps);
  const sim = simulateRoute(cmds);

  let holdS = 0;
  let hasUnlimitedHold = false;
  for (const w of active) {
    if (w.action === WpAction.PosholdTime) holdS += Math.max(0, w.p1);
    else if (w.action === WpAction.PosholdUnlim) hasUnlimitedHold = true;
  }

  const s = computeRouteStats(sim.points, holdS);
  return {
    geoCount: s.geoCount,
    legDistanceM: s.legDistanceM,
    climbM: s.climbM,
    descentM: s.descentM,
    estTimeS: s.timeS,
    hasUnlimitedHold,
    hasInfiniteJump: sim.hasInfiniteJump,
  };
}

export interface BuildMissionOpts {
  name?: string;
  notes?: string | null;
  sourceXml?: string | null;
  format?: string;
  /** Launch/home point to store; defaults to the current `launchPoint` store. `null` = none. */
  home?: { lat: number; lng: number } | null;
}

/** Build the DB save payload (identity hash + canonical waypoints + computed metadata). */
export async function buildMissionInput(
  wps: Waypoint[],
  opts: BuildMissionOpts = {},
): Promise<LibraryMissionInput> {
  const m = computeMissionMetadata(wps);
  // Persist the planned launch/home point (the REL-altitude + 3D-preview reference) — the
  // same point the .mission file export writes as <mwp> meta. opts.home overrides the store.
  const home = opts.home !== undefined ? opts.home : get(launchPoint);
  return {
    content_hash: await missionContentHash(wps),
    name: opts.name ?? '',
    format: opts.format ?? 'inav',
    waypoints_json: JSON.stringify(wps),
    source_xml: opts.sourceXml ?? null,
    ...metadataColumns(m),
    notes: opts.notes ?? null,
    home_lat: home?.lat ?? null,
    home_lon: home?.lng ?? null,
  };
}
