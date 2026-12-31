// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// The model the mission drawings fly terrain-following legs with; controllers/terrainLegParams.ts reads the FC's values.

import { derived, writable, type Readable } from 'svelte/store';
import { autopilotSystem } from './autopilotSystem';
import { arduVehicleClass } from './missionArdupilot';
import { PLANE_TERRAIN_DEFAULTS, type PlaneTerrainParams, type TerrainLegModel } from '$lib/helpers/terrainLegPath';

/** As read from the connected ArduPlane; null: the defaults (offline, before the read, after a failed one). */
export const terrainLegParams = writable<PlaneTerrainParams | null>(null);
/** The FC hardware id `terrainLegParams` were read from; null with them. */
export const terrainLegParamsUid = writable<string | null>(null);

/** Dev builds only (Debug Monitor): the parameters of the last read that kept their default. */
export const terrainLegParamsMissing = writable<string[]>([]);

/** Plane and VTOL plane fly the plane model, a copter tracks the ground; any other class draws straight legs. */
export function terrainModelFor(vehicleClass: string | null, params: PlaneTerrainParams | null): TerrainLegModel | null {
  if (vehicleClass === 'plane' || vehicleClass === 'quadplane') return { kind: 'plane', ...(params ?? PLANE_TERRAIN_DEFAULTS) };
  if (vehicleClass === 'copter') return { kind: 'tracking' };
  return null;
}

/** null: no leg of the planner's mission follows the ground (not ArduPilot, or a class without the model). */
export const terrainLegModel: Readable<TerrainLegModel | null> = derived(
  [autopilotSystem, arduVehicleClass, terrainLegParams],
  ([sys, cls, p]) => (sys === 'ardupilot' ? terrainModelFor(cls, p) : null),
);
