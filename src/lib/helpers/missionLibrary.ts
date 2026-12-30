// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// Library payload: content hash (hashWaypoints over the form the FC gets, AGL → AMSL) + metadata.
// Dev-Docs archive/MISSION_LIBRARY_AND_DB.md.

import { get } from 'svelte/store';
import { invoke } from '@tauri-apps/api/core';
import { hashWaypoints, hasLocation, toDeg, altToM, fliesOverHome, WpAction, WP_FLAG_LAST, ALT_MODE_AMSL, ALT_MODE_AGL, launchPoint, type Waypoint } from '$lib/stores/mission';
import type { LibraryMissionInput } from '$lib/stores/flightlogTypes';
import { missionDbFindByHash, missionDbList, missionDbSetHash } from '$lib/stores/flightlog';
import { altDeltasKnown, sameAltRef, computeRouteStats, simulateRoute, type AltRef, type RouteCommand } from '$lib/helpers/missionStats';
import { arduMissionKey, arduPlannerKey } from '$lib/helpers/arduStoredForm';
import type { ArduWaypoint } from '$lib/stores/missionArdupilot';

const EARTH_R = 6371000;
const D2R = Math.PI / 180;

/** Great-circle distance in metres (matches the Rust haversine_m). */
function haversineM(aLat: number, aLon: number, bLat: number, bLon: number): number {
  const dLat = (bLat - aLat) * D2R;
  const dLon = (bLon - aLon) * D2R;
  const h =
    Math.sin(dLat / 2) ** 2 +
    Math.cos(aLat * D2R) * Math.cos(bLat * D2R) * Math.sin(dLon / 2) ** 2;
  return 2 * EARTH_R * Math.asin(Math.min(1, Math.sqrt(h)));
}

/** SHA-256 hex of a string. Shared with the ArduPilot library builder so both protocols derive
 *  their DB `content_hash` the same way. */
export async function sha256Hex(s: string): Promise<string> {
  const buf = await crypto.subtle.digest('SHA-256', new TextEncoder().encode(s));
  return [...new Uint8Array(buf)].map((b) => b.toString(16).padStart(2, '0')).join('');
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

/** Entries hashed by an older rule (INAV: the AGL form; ArduPilot / PX4: the planner's values instead of
 *  the stored form) are found by exactly that hash and re-hashed. One that cannot be (no terrain, or another
 *  entry already holds the new hash) keeps its old hash and is tried again on the next run. */
export async function rehashLibraryMissions(dbPath: string): Promise<void> {
  // Oldest first: when two entries end up with one hash, the original takes it, not the later copy.
  for (const m of (await missionDbList(dbPath)).reverse()) {
    if (m.format !== 'inav' && m.format !== 'ardupilot' && m.format !== 'px4') continue;
    let wps: unknown;
    try {
      wps = JSON.parse(m.waypoints_json);
    } catch {
      continue;
    }
    if (!Array.isArray(wps)) continue;
    try {
      const hash = m.format === 'inav'
        ? await inavRehash(wps, m.content_hash)
        : await arduRehash(wps, m.content_hash, m.format, m.vehicle_class);
      if (hash && !(await missionDbSetHash(m.id, hash, m.content_hash, dbPath))) {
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

async function arduRehash(wps: ArduWaypoint[], current: string, format: string, cls: string | null): Promise<string | null> {
  if (current !== (await sha256Hex(arduPlannerKey(wps)))) return null;
  const hash = await sha256Hex(arduMissionKey(wps, format, cls));
  return hash !== current ? hash : null;
}

/** The library mission id matching these waypoints by content hash, or null (no match).
 *  Used by the import flow to set `loadedMissionId` when an imported mission already exists. */
export async function findLibraryMissionId(wps: Waypoint[], dbPath: string): Promise<number | null> {
  return (await findLibraryMission(wps, dbPath))?.id ?? null;
}

/** The library entry of these waypoints and its own waypoint list — which differs from `wps` where the
 *  entry holds AGL waypoints and `wps` is the resolved form (`sameForm` false). */
export async function findLibraryMission(
  wps: Waypoint[],
  dbPath: string,
): Promise<{ id: number; waypoints: Waypoint[]; sameForm: boolean } | null> {
  const m = await missionDbFindByHash(await missionContentHash(wps), dbPath);
  if (!m) return null;
  const waypoints: Waypoint[] = JSON.parse(m.waypoints_json);
  return { id: m.id, waypoints, sameForm: hashWaypoints(waypoints) === hashWaypoints(wps) };
}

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

/** A waypoint the aircraft flies to: a POI is looked at, not flown; 0 / 0 is "no position". */
const isFlown = (w: Waypoint): boolean => hasLocation(w.action) && w.action !== WpAction.SetPoi && !(w.lat === 0 && w.lon === 0);

/** Geometry metadata over the flown waypoints (legs only; launch→WP1 not included). */
export function computeMissionMetadata(wps: Waypoint[]): MissionMetadata {
  const geo = wps.filter(isFlown);

  let totalDistanceM: number | null = null;
  let maxAltM: number | null = null;
  let minAltM: number | null = null;
  const bndbox = { minLat: null, minLon: null, maxLat: null, maxLon: null } as MissionMetadata['bndbox'];
  const altKnown = altDeltasKnown(geo.map(inavAltRef));

  if (geo.length > 0) {
    let dist = 0;
    let prevLat: number | null = null;
    let prevLon: number | null = null;
    let maxA = -Infinity;
    let minA = Infinity;
    let minLat = Infinity;
    let minLon = Infinity;
    let maxLat = -Infinity;
    let maxLon = -Infinity;

    for (const w of wps) {
      // A mission set: no leg from the end of one mission to the start of the next.
      const ends = w.flag === WP_FLAG_LAST;
      if (!isFlown(w)) {
        if (ends) prevLat = prevLon = null;
        continue;
      }
      const lat = toDeg(w.lat);
      const lon = toDeg(w.lon);
      const altM = altToM(w.altitude);
      if (prevLat !== null && prevLon !== null) dist += haversineM(prevLat, prevLon, lat, lon);
      prevLat = lat;
      prevLon = lon;
      maxA = Math.max(maxA, altM);
      minA = Math.min(minA, altM);
      minLat = Math.min(minLat, lat);
      maxLat = Math.max(maxLat, lat);
      minLon = Math.min(minLon, lon);
      maxLon = Math.max(maxLon, lon);
      if (ends) prevLat = prevLon = null;
    }

    totalDistanceM = geo.length > 1 ? dist : 0;
    maxAltM = maxA;
    minAltM = minA;
    bndbox.minLat = minLat;
    bndbox.minLon = minLon;
    bndbox.maxLat = maxLat;
    bndbox.maxLon = maxLon;
  }

  const altDiffM = altKnown && maxAltM !== null && minAltM !== null ? maxAltM - minAltM : null;

  const oneRef = sameAltRef(geo.map(inavAltRef));
  return { wpCount: wps.length, totalDistanceM, altDiffM, maxAltM: oneRef ? maxAltM : null, minAltM: oneRef ? minAltM : null, bndbox };
}

export interface MissionStats {
  /** Flown route nodes of the active part (up to the first Land/RTH), jump repeats included. */
  geoCount: number;
  /** Sum of straight-line leg distances between geo-WPs (launch→WP1 not included). */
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

/** Editor-facing stats over the active mission part (up to and including the first Land/RTH), JUMPs
 *  expanded by `simulateRoute`. Time only when waypoints set a speed (INAV `p1`, cm/s). */
export function computeMissionStats(wps: Waypoint[]): MissionStats {
  const endIdx = wps.findIndex((w) => w.action === WpAction.Land || w.action === WpAction.Rth);
  const active = endIdx >= 0 ? wps.slice(0, endIdx + 1) : wps;

  // A Waypoint/Land p1 > 0 sets the leg speed from there on; a Jump's p1 is the 1-based target WP,
  // p2 the repeats (-1 = infinite).
  let curSpeedMs: number | null = null;
  const cmds: RouteCommand[] = active.map((w) => {
    if ((w.action === WpAction.Waypoint || w.action === WpAction.Land) && w.p1 > 0) {
      curSpeedMs = w.p1 / 100;
    }
    if (w.action === WpAction.Jump) {
      return { point: null, jump: { targetIndex: Math.round(w.p1) - 1, repeats: Math.round(w.p2) } };
    }
    if (isFlown(w)) {
      return {
        point: { lat: toDeg(w.lat), lon: toDeg(w.lon), altM: altToM(w.altitude), altRef: inavAltRef(w), legSpeedMs: curSpeedMs },
        jump: null,
      };
    }
    return { point: null, jump: null };
  });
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
    wp_count: m.wpCount,
    total_distance_m: m.totalDistanceM,
    alt_diff_m: m.altDiffM,
    max_alt_m: m.maxAltM,
    min_alt_m: m.minAltM,
    bndbox_min_lat: m.bndbox.minLat,
    bndbox_min_lon: m.bndbox.minLon,
    bndbox_max_lat: m.bndbox.maxLat,
    bndbox_max_lon: m.bndbox.maxLon,
    notes: opts.notes ?? null,
    home_lat: home?.lat ?? null,
    home_lon: home?.lng ?? null,
  };
}
