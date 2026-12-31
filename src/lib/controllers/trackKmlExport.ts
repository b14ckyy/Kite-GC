// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// The frontend's part of the KML track layers (`src-tauri/src/flightlog/track_kml.rs`): mode colours, units and
// the flight's linked mission, its route resolved here. Labels stay English: the file is for other apps.

import { invoke } from '@tauri-apps/api/core';
import type { Flight, LibraryMission, TrackKmlExtras, TrackKmlMission } from '$lib/stores/flightlogTypes';
import type { InterfaceSettings } from '$lib/stores/settings';
import { missionDbForFlight } from '$lib/stores/flightlog';
import { MODE_REGISTRY, modeColor, modeLabel } from '$lib/helpers/flightModeRegistry';
import { convertAltitude, convertDistance, convertLength, convertSpeed } from '$lib/utils/units';
import { traceRoute } from '$lib/helpers/missionRoute';
import { inavRouteCommands } from '$lib/helpers/missionLibrary';
import { arduRouteCommands } from '$lib/helpers/missionLibraryArdu';
import { resolveArduMissionAltitudes, resolveMissionAltitudes } from '$lib/helpers/terrainProfile';
import { splitMultiMission } from '$lib/stores/mission';
import {
  ALT_MODE_AGL, ALT_MODE_AMSL, WP_ACTION_LABELS, hasLocation, toDeg, type Waypoint,
} from '$lib/helpers/inavMissionTypes';
import { buildDisplayNumbers } from '$lib/helpers/missionGeometry';
import { arduLibraryPosContext, firstTakeoffPos, type LatLon } from '$lib/helpers/arduTakeoffAnchor';
import { cmdName } from '$lib/helpers/arduCommandCatalog';
import { ARDU_REF_LABEL, arduAltRef, arduFollowsTerrain } from '$lib/helpers/arduAltRef';
import { flownRouteLegs } from '$lib/helpers/terrainLegRoute';
import { terrainLegParams, terrainLegParamsUid, terrainModelFor } from '$lib/stores/terrainLegs';
import type { PlaneTerrainParams } from '$lib/helpers/terrainLegPath';
import { get } from 'svelte/store';
import type { ArduWaypoint } from '$lib/helpers/arduMissionTypes';
import { MISSION_PATH_COLOR } from '$lib/helpers/missionIconPrimitives';
import { isValidGpsCoordinate } from '$lib/helpers/telemetry';

type Units = TrackKmlExtras['units'];

function kmlUnits(u: InterfaceSettings): Units {
  const scale = (c: { value: number; unit: string }, of = 1) => ({ factor: c.value / of, label: c.unit });
  // Far enough to switch to km / mi.
  const far = 1e7;
  return {
    altitude: scale(convertAltitude(1, u.altitudeUnit)),
    speed: scale(convertSpeed(1, u.speedUnit)),
    distance: scale(convertLength(1, u.distanceUnit)),
    distanceLong: scale(convertDistance(far, u.distanceUnit), far),
  };
}

function modeTable(): TrackKmlExtras['modes'] {
  const out: TrackKmlExtras['modes'] = {};
  for (const id of [...Object.keys(MODE_REGISTRY), '']) out[id] = { label: modeLabel(id), color: modeColor(id) };
  return out;
}

const altText = (m: number, units: Units) => `${(m * units.altitude.factor).toFixed(1)} ${units.altitude.label}`;

const INAV_REF: Record<number, string> = { [ALT_MODE_AMSL]: 'AMSL', [ALT_MODE_AGL]: 'AGL' };

/** Sea-level heights from the 3D map's resolution; REL needs the terrain at the start point, AGL the one under the waypoint. */
async function inavMission(m: LibraryMission, start: { lat: number; lng: number } | null, units: Units): Promise<TrackKmlMission> {
  const wps: Waypoint[] = JSON.parse(m.waypoints_json);
  const { alts, launchGround } = await resolveMissionAltitudes(wps, start);
  const mode = (w: Waypoint) => w.alt_mode ?? ((w.p3 & 1) ? ALT_MODE_AMSL : 0);
  const msl = [...alts.entries()].every(([i, a]) => {
    const md = mode(wps[i]);
    return md === ALT_MODE_AMSL || launchGround != null || (md === ALT_MODE_AGL && a.ground != null);
  });

  const segments = splitMultiMission(wps);
  const points: TrackKmlMission['points'] = [];
  const paths: TrackKmlMission['paths'] = [];
  let offset = 0;
  segments.forEach((seg, k) => {
    const prefix = segments.length > 1 ? `M${k + 1} ` : '';
    const numbers = buildDisplayNumbers(seg);
    seg.forEach((w, j) => {
      const a = alts.get(offset + j);
      if (!a || !hasLocation(w.action)) return;
      const rows: [string, string][] = [
        ['Type', WP_ACTION_LABELS[w.action] ?? String(w.action)],
        ['Altitude', `${altText(w.altitude / 100, units)} ${INAV_REF[mode(w)] ?? 'REL'}`],
      ];
      if (msl) rows.push(['Altitude MSL', altText(a.altMsl, units)]);
      points.push({ lat: toDeg(w.lat), lon: toDeg(w.lon), height: a.altMsl, label: `${prefix}WP ${numbers.get(j) ?? j + 1}`, rows });
    });
    const route = traceRoute(inavRouteCommands(seg).cmds);
    paths.push(route.points.map((p, i) => ({ lat: p.lat, lon: p.lon, height: alts.get(offset + route.sources[i])?.altMsl ?? 0 })));
    offset += seg.length;
  });
  return { name: m.name, heights: msl ? 'msl' : 'ground', color: MISSION_PATH_COLOR, points, paths };
}

/** Sea-level heights from the 3D map's resolution; REL takes the terrain at the start point (the FC's home at
 *  arming), else at the planned start or the first take-off. A terrain-following leg runs along its flown path, by
 *  the row's vehicle class. */
async function arduMission(m: LibraryMission, start: LatLon | null, units: Units, params: PlaneTerrainParams | null): Promise<TrackKmlMission> {
  const wps: ArduWaypoint[] = JSON.parse(m.waypoints_json);
  const planned = m.home_lat != null && m.home_lon != null ? { lat: m.home_lat, lon: m.home_lon } : null;
  const ctx = arduLibraryPosContext(m.format, wps, planned, m.vehicle_class);
  const base = start ?? planned ?? (ctx.takeoffs ? firstTakeoffPos(ctx.takeoffs) : null);
  const homeRefMsl = base ? await invoke<number | null>('terrain_elevation', { lat: base.lat, lon: base.lon }) : null;
  const alts = await resolveArduMissionAltitudes(wps, homeRefMsl, ctx);
  const route = traceRoute(arduRouteCommands(wps, ctx).cmds);
  const resolved = (i: number) => {
    const a = alts.get(i);
    if (!a) return false;
    const ref = arduAltRef(wps[i]);
    return ref === 'amsl' || homeRefMsl != null || (ref !== 'rel' && a.ground != null);
  };
  const msl = [...alts.keys()].every(resolved) && route.sources.every((i) => alts.has(i));

  const points: TrackKmlMission['points'] = [];
  for (const [i, a] of alts) {
    const w = wps[i];
    const rows: [string, string][] = [
      ['Type', cmdName(w.command)],
      ['Altitude', `${altText(w.alt, units)} ${ARDU_REF_LABEL[arduAltRef(w)]}`],
    ];
    if (msl) rows.push(['Altitude MSL', altText(a.altMsl, units)]);
    points.push({ lat: a.lat, lon: a.lon, height: a.altMsl, label: `WP ${i + 1}`, rows });
  }
  const nodes = route.points.map((p, k) => {
    const i = route.sources[k];
    return {
      lat: p.lat, lon: p.lon, altMsl: alts.get(i)?.altMsl ?? 0, ground: alts.get(i)?.ground ?? null,
      follows: arduFollowsTerrain(wps[i], m.format), speedMs: p.legSpeedMs,
    };
  });
  const flown = msl ? await flownRouteLegs(nodes, terrainModelFor(m.vehicle_class, params)) : [];
  const path = nodes.flatMap((n, k) => {
    const leg = k > 0 ? flown[k - 1] : null;
    return leg ? leg.slice(1).map((f) => ({ lat: f.lat, lon: f.lon, height: f.altMsl })) : [{ lat: n.lat, lon: n.lon, height: n.altMsl }];
  });
  return { name: m.name, heights: msl ? 'msl' : 'ground', color: MISSION_PATH_COLOR, points, paths: [path] };
}

/** The flight's linked mission for the KML; null without one or when it cannot be read. */
async function linkedMission(flight: Flight, dbPath: string, units: Units): Promise<TrackKmlMission | null> {
  try {
    const m = await missionDbForFlight(flight.id, dbPath);
    if (!m) return null;
    const start = isValidGpsCoordinate(flight.start_lat, flight.start_lon)
      ? { lat: flight.start_lat!, lon: flight.start_lon! }
      : null;
    if (m.format === 'inav') {
      const home = start ?? (m.home_lat != null && m.home_lon != null ? { lat: m.home_lat, lon: m.home_lon } : null);
      return await inavMission(m, home && { lat: home.lat, lng: home.lon }, units);
    }
    // The FC's terrain settings only for the FC that flew it, the defaults otherwise.
    const uid = get(terrainLegParamsUid);
    const params = uid != null && flight.fc_uid === uid ? get(terrainLegParams) : null;
    if (m.format === 'ardupilot' || m.format === 'px4') return await arduMission(m, start, units, params);
    return null;
  } catch (e) {
    // A mission that cannot be read or placed leaves the export as it is, without the folder.
    void invoke('log_frontend', { level: 'warn', area: 'ui', message: `KML export: linked mission left out: ${e}` }).catch(() => {});
    return null;
  }
}

export async function buildTrackKmlExtras(
  flight: Flight,
  dbPath: string,
  warnAltitudeM: number,
  interfaceUnits: InterfaceSettings,
): Promise<TrackKmlExtras> {
  const units = kmlUnits(interfaceUnits);
  return { modes: modeTable(), warnAltitudeM, units, mission: await linkedMission(flight, dbPath, units) };
}
