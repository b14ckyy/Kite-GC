// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// Reads the active ArduPlane's terrain-following settings (stores/terrainLegs.ts) after a completed mission transfer of
// any vehicle (a fleet's too), only for a mission with a terrain-following leg; never at connect. Dev-Docs active/MISSION_TERRAIN_LEGS.md.

import { invoke } from '@tauri-apps/api/core';
import { get } from 'svelte/store';
import { connection, linkIsArduPilot } from '$lib/stores/connection';
import { activeVehicle, activeVehicleId } from '$lib/stores/vehicles';
import { autopilotSystem } from '$lib/stores/autopilotSystem';
import { arduFcTransferBusy, arduMission, arduMissionFcSynced, arduVehicleClass } from '$lib/stores/missionArdupilot';
import { terrainLegParams, terrainLegParamsMissing, terrainLegParamsUid } from '$lib/stores/terrainLegs';
import { arduFollowsTerrain } from '$lib/helpers/arduAltRef';
import { PLANE_TERRAIN_DEFAULTS, type PlaneTerrainParams } from '$lib/helpers/terrainLegPath';

let started = false;
let gen = 0;
let inFlight = false;

/** Into the console and the log file a tester can send. */
function warn(message: string): void {
  console.warn(message);
  void invoke('log_frontend', { level: 'warn', area: 'ui', message }).catch(() => {});
}

function reset(): void {
  gen++;
  inFlight = false;
  terrainLegParams.set(null);
  terrainLegParamsUid.set(null);
  if (import.meta.env.DEV) terrainLegParamsMissing.set([]);
}

/** The look-ahead loop runs per 30 m sample and look-ahead step: the spacing bounds its cost. */
const MIN_SPACING_M = 5;
const MAX_LOOKAHEAD_M = 10000;

/** One parameter per call on the single param slot. An unknown or unusable one keeps its default. */
async function readParams(vehicleId: string | null, g: number): Promise<{ p: PlaneTerrainParams; missing: string[] }> {
  const read = (name: string) => (g === gen ? invoke<number | null>('mav_read_param', { vehicleId, name }) : Promise.resolve(null));
  const missing: string[] = [];
  const pick = async (name: string, def: number, ok: (v: number) => boolean): Promise<number> => {
    const v = await read(name);
    if (v != null && Number.isFinite(v) && ok(v)) return v;
    missing.push(name);
    return def;
  };
  const positive = (v: number) => v > 0;
  const d = PLANE_TERRAIN_DEFAULTS;
  const lookaheadM = Math.min(MAX_LOOKAHEAD_M, await pick('TERRAIN_LOOKAHD', d.lookaheadM, (v) => v >= 0));
  const spacingM = Math.max(MIN_SPACING_M, await pick('TERRAIN_SPACING', d.spacingM, () => true));
  const climbMs = await pick('TECS_CLMB_MAX', d.climbMs, positive);
  const sinkMs = await pick('TECS_SINK_MAX', d.sinkMs, positive);
  // AIRSPEED_CRUISE (m/s) from ArduPlane 4.5, TRIM_ARSPD_CM (cm/s) before.
  let speedMs = await read('AIRSPEED_CRUISE');
  if (speedMs == null) {
    const cm = await read('TRIM_ARSPD_CM');
    speedMs = cm != null ? cm / 100 : null;
  }
  if (speedMs == null || !Number.isFinite(speedMs) || speedMs <= 0) {
    missing.push('AIRSPEED_CRUISE');
    speedMs = d.speedMs;
  }
  return { p: { lookaheadM, spacingM, climbMs, sinkMs, speedMs }, missing };
}

async function load(vehicleId: string | null): Promise<void> {
  const g = gen;
  const uid = get(activeVehicle)?.fcUid ?? get(connection).fcInfo?.fc_uid ?? null;
  inFlight = true;
  try {
    const { p, missing } = await readParams(vehicleId, g);
    if (g !== gen) return;
    if (missing.length) warn(`[terrain-legs] defaults kept for ${missing.join(', ')}`);
    if (import.meta.env.DEV) terrainLegParamsMissing.set(missing);
    console.debug('[terrain-legs] settings', p);
    terrainLegParams.set(p);
    terrainLegParamsUid.set(uid);
  } catch (e) {
    if (g === gen) warn(`[terrain-legs] settings read failed, defaults kept: ${e}`);
  } finally {
    if (g === gen) inFlight = false;
  }
}

function evaluate(): void {
  if (inFlight) return;
  const c = get(connection);
  if (!linkIsArduPilot(c) || !c.fcInfo?.fc_variant.toLowerCase().startsWith('ardu')) return;
  if (get(autopilotSystem) !== 'ardupilot') return;
  const cls = get(arduVehicleClass);
  if (cls !== 'plane' && cls !== 'quadplane') return;
  // The transfer completed for the mission on screen.
  if (!get(arduMissionFcSynced)) return;
  if (!get(arduMission).some((w) => arduFollowsTerrain(w, 'ardupilot'))) return;
  void load(get(activeVehicleId));
}

/** Idempotent; the subscriptions live as long as the app. */
export function startTerrainLegParams(): void {
  if (started) return;
  started = true;
  let connected = false;
  connection.subscribe((c) => {
    const now = c.status === 'connected';
    if (connected && !now) reset();
    connected = now;
  });
  let vehicle = get(activeVehicleId);
  activeVehicleId.subscribe((id) => {
    if (id === vehicle) return;
    vehicle = id;
    reset();
  });
  let busy = get(arduFcTransferBusy);
  arduFcTransferBusy.subscribe((b) => {
    const ended = busy && !b;
    busy = b;
    if (ended) queueMicrotask(evaluate);
  });
}
