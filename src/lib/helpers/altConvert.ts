// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// Convert a waypoint's altitude between REL / AMSL / AGL (TERRAIN) using terrain + the start reference as the
// home. null when a needed ground reference is missing.

import { get } from 'svelte/store';
import { invoke } from '@tauri-apps/api/core';
import { toDeg, fliesOverHome, ALT_MODE_REL, ALT_MODE_AMSL, ALT_MODE_AGL, type Waypoint } from '$lib/stores/mission';
import { startReference } from '$lib/stores/startPoint';
import type { ArduWaypoint } from './arduMissionTypes';
import { arduAltMode, refAltMode, type ArduAltRef } from './arduAltRef';
import { arduTerrainPos } from './arduTerrainInput';
import type { ArduPosContext } from './arduTakeoffAnchor';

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
  const m = await convertM(wp.altitude / 100, fromMode, toMode, { lat: toDeg(wp.lat), lon: toDeg(wp.lon) });
  return m == null ? null : Math.round(m * 100);
}

/** Item `i`'s altitude (m, cm-rounded) in reference `to`; AGL and TRN over the ground where the terrain profile
 *  places it. Only the number changes. */
export async function convertArduAltM(wps: readonly ArduWaypoint[], i: number, to: ArduAltRef, ctx: ArduPosContext): Promise<number | null> {
  const w = wps[i];
  const fromMode = arduAltMode(w);
  const toMode = refAltMode(to);
  if (fromMode === toMode) return w.alt;
  const m = await convertM(w.alt, fromMode, toMode, arduTerrainPos(wps, i, ctx));
  return m == null ? null : Math.round(m * 100) / 100;
}

/** `at`: where the AGL ground is read. */
async function convertM(valM: number, fromMode: number, toMode: number, at: { lat: number; lon: number } | null): Promise<number | null> {
  const lp = get(startReference);
  const needWpGround = fromMode === ALT_MODE_AGL || toMode === ALT_MODE_AGL;
  const needLaunch = fromMode === ALT_MODE_REL || toMode === ALT_MODE_REL;
  const wpGround = needWpGround ? (at ? await terrainElev(at.lat, at.lon) : null) : 0;
  const launchGround = needLaunch ? (lp ? await terrainElev(lp.lat, lp.lon) : null) : 0;
  if ((needWpGround && wpGround == null) || (needLaunch && launchGround == null)) {
    return null;
  }
  // to absolute MSL
  let absM: number;
  if (fromMode === ALT_MODE_REL) absM = (launchGround as number) + valM;
  else if (fromMode === ALT_MODE_AGL) absM = (wpGround as number) + valM;
  else absM = valM;
  // to target mode
  let outM: number;
  if (toMode === ALT_MODE_REL) outM = absM - (launchGround as number);
  else if (toMode === ALT_MODE_AGL) outM = absM - (wpGround as number);
  else outM = absM;
  return outM;
}
