// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// Convert a waypoint's altitude between REL / AMSL / AGL (ArduPilot / PX4: the terrain frame) using terrain
// and the home reference. null when a needed ground reference is missing.

import { get } from 'svelte/store';
import { invoke } from '@tauri-apps/api/core';
import { launchPoint, toDeg, fliesOverHome, ALT_MODE_REL, ALT_MODE_AMSL, ALT_MODE_AGL, type Waypoint } from '$lib/stores/mission';
import { arduFrameRef, type ArduWaypoint } from '$lib/stores/missionArdupilot';
import { homePosition } from '$lib/stores/home';
import { cmdHasLocation, cmdIsTakeoff } from './arduCommandCatalog';

interface LatLon { lat: number; lon: number }

/** Terrain elevation (m, ≈ MSL) at lat/lon via backend, or null. */
async function terrainElev(lat: number, lon: number): Promise<number | null> {
  try {
    return await invoke<number | null>('terrain_elevation', { lat, lon });
  } catch {
    return null;
  }
}

/** Whether the ground elevation under the waypoint is known — the condition for an AGL altitude. */
export async function hasTerrain(wp: Waypoint): Promise<boolean> {
  // Over home an AGL altitude is a height above home: no ground is read for it.
  if (fliesOverHome(wp)) return true;
  return (await terrainElev(toDeg(wp.lat), toDeg(wp.lon))) != null;
}

/** The mode after `cur` in the REL → AMSL → AGL cycle. AGL is left out for a waypoint without terrain
 *  data: it could not be converted for the FC. */
export async function nextAltMode(wp: Waypoint, cur: number): Promise<number> {
  const next = (cur + 1) % 3;
  if (next !== ALT_MODE_AGL) return next;
  return (await hasTerrain(wp)) ? next : ALT_MODE_REL;
}

export async function convertAltCm(wp: Waypoint, fromMode: number, toMode: number): Promise<number | null> {
  // Flown over home, AGL is REL (what the upload sends), not the ground at the stored position.
  if (fliesOverHome(wp)) {
    if (fromMode === ALT_MODE_AGL) fromMode = ALT_MODE_REL;
    if (toMode === ALT_MODE_AGL) toMode = ALT_MODE_REL;
  }
  if (fromMode === toMode) return wp.altitude;
  const lp = get(launchPoint);
  const m = await convertM(wp.altitude / 100, fromMode, toMode, { lat: toDeg(wp.lat), lon: toDeg(wp.lon) }, lp && { lat: lp.lat, lon: lp.lng });
  return m == null ? null : Math.round(m * 100);
}

/** INAV's altitude mode of a MAVLink frame; the terrain frame is above the ground at the item. */
export function frameAltMode(frame: number): number {
  const ref = arduFrameRef(frame);
  return ref === 'amsl' ? ALT_MODE_AMSL : ref === 'trn' ? ALT_MODE_AGL : ALT_MODE_REL;
}

/** REL reference of an ArduPilot / PX4 mission: the FC home or the replay's start, else the first item with
 *  coordinates. A 'manual' home is the INAV launch point. */
function arduHomeRef(wps: readonly ArduWaypoint[]): { pos: LatLon | null; known: boolean } {
  const h = get(homePosition);
  if (h.set && h.source !== 'manual') return { pos: { lat: h.lat, lon: h.lon }, known: true };
  const w = wps.find((x) => cmdHasLocation(x.command) && (x.lat !== 0 || x.lon !== 0));
  return { pos: w ? { lat: w.lat / 1e7, lon: w.lon / 1e7 } : null, known: false };
}

/** The firmware's terrain frame, either number. */
export const isTerrainFrame = (frame: number): boolean => frame === 10 || frame === 11;

/** Item `i`'s altitude (m, cm-rounded) in frame `toFrame`, at the same height. A take-off without coordinates
 *  climbs at home. null when a needed ground elevation is missing. */
export async function convertArduAltM(wps: readonly ArduWaypoint[], i: number, toFrame: number): Promise<number | null> {
  const w = wps[i];
  const fromMode = frameAltMode(w.frame);
  const toMode = frameAltMode(toFrame);
  if (fromMode === toMode) return w.alt;
  const home = arduHomeRef(wps);
  const own = w.lat !== 0 || w.lon !== 0;
  const at = own ? { lat: w.lat / 1e7, lon: w.lon / 1e7 } : cmdIsTakeoff(w.command) && home.known ? home.pos : null;
  const m = await convertM(w.alt, fromMode, toMode, at, home.pos);
  return m == null ? null : Math.round(m * 100) / 100;
}

/** `at`: where the AGL ground is read; `launch`: the REL reference. */
async function convertM(valM: number, fromMode: number, toMode: number, at: LatLon | null, launch: LatLon | null): Promise<number | null> {
  const needWpGround = fromMode === ALT_MODE_AGL || toMode === ALT_MODE_AGL;
  const needLaunch = fromMode === ALT_MODE_REL || toMode === ALT_MODE_REL;
  const wpGround = needWpGround ? (at ? await terrainElev(at.lat, at.lon) : null) : 0;
  const launchGround = needLaunch ? (launch ? await terrainElev(launch.lat, launch.lon) : null) : 0;
  if ((needWpGround && wpGround == null) || (needLaunch && launchGround == null)) {
    return null;
  }
  let absM: number;
  if (fromMode === ALT_MODE_REL) absM = (launchGround as number) + valM;
  else if (fromMode === ALT_MODE_AGL) absM = (wpGround as number) + valM;
  else absM = valM;
  let outM: number;
  if (toMode === ALT_MODE_REL) outM = absM - (launchGround as number);
  else if (toMode === ALT_MODE_AGL) outM = absM - (wpGround as number);
  else outM = absM;
  return outM;
}
