// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// Reads the turn-preview settings (stores/turnPreview.ts) once per connection and active vehicle, only while the
// preview applies and the editor holds two located waypoints; on a connect after its own reads. A failed read is
// retried once, at the next mission change. Rules: Dev-Docs active/MISSION_TURN_PREVIEW.md.

import { invoke } from '@tauri-apps/api/core';
import { get } from 'svelte/store';
import { connection, connectProgress } from '$lib/stores/connection';
import { activeVehicleId } from '$lib/stores/vehicles';
import { mission } from '$lib/stores/mission';
import { arduMission } from '$lib/stores/missionArdupilot';
import { turnPreviewEnabled, turnPreviewSystem, turnSettings } from '$lib/stores/turnPreview';
import { isFlightPathWp } from '$lib/helpers/missionGeometry';
import { cmdHasLocation } from '$lib/helpers/arduCommandCatalog';
import type { AutopilotSystem } from '$lib/stores/autopilotSystem';
import type { TurnSettings } from '$lib/helpers/turnPreviewModels';

/** `inav_turn_settings` (commands/turn_preview.rs); null: the FC does not know the setting or it was not needed. */
interface InavTurnRead {
  bank_angle_deg: number | null;
  reference_airspeed_cms: number | null;
  wp_turn_mode: number | null;
  wp_tracking_accuracy: number | null;
  wp_turn_smoothing: number | null;
  loiter_radius_cm: number | null;
}

const MAX_ATTEMPTS = 2;

let started = false;
let gen = 0;
let inFlight = false;
let loaded = false;
let failures = 0;
let retryArmed = false;
// The vehicle whose FC info `connection` carries; undefined right after a switch, until the switch's update.
let infoFor: string | null | undefined = undefined;

function reset(): void {
  gen++;
  inFlight = false;
  loaded = false;
  failures = 0;
  retryArmed = false;
  turnSettings.set(null);
}

const positive = (v: number | null): v is number => v != null && Number.isFinite(v) && v > 0;

function inavSettings(r: InavTurnRead): TurnSettings | null {
  const bank = r.bank_angle_deg;
  const ref = r.reference_airspeed_cms;
  if (!positive(bank) || bank >= 90 || !positive(ref)) return null;
  if (r.wp_turn_mode != null) {
    // The tracking accuracy only matters for COORD_FLYOVER and is read only then.
    if (r.wp_turn_mode === 2 && r.wp_tracking_accuracy == null) return null;
    return { system: 'inav10', bankDeg: bank, refSpeedMs: ref / 100, turnMode: r.wp_turn_mode, trackingM: r.wp_tracking_accuracy ?? 0 };
  }
  if (r.wp_turn_smoothing == null) return null;
  if (r.wp_turn_smoothing !== 0 && r.loiter_radius_cm == null) return null;
  return {
    system: 'inav', bankDeg: bank, refSpeedMs: ref / 100, smoothing: r.wp_turn_smoothing,
    loiterM: (r.loiter_radius_cm ?? 0) / 100, trackingM: r.wp_tracking_accuracy ?? 0,
  };
}

/** One parameter per call on the single param slot; the first missing one ends the read, and so does a reset
 *  (`g` no longer current). */
async function mavSettings(system: 'ardupilot' | 'px4', vehicleId: string | null, g: number): Promise<TurnSettings | null> {
  const read = (name: string) => (g === gen ? invoke<number | null>('mav_read_param', { vehicleId, name }) : Promise.resolve(null));
  if (system === 'ardupilot') {
    const wpRadiusM = await read('WP_RADIUS');
    if (wpRadiusM == null) return null;
    const l1Period = await read('NAVL1_PERIOD');
    if (!positive(l1Period)) return null;
    const l1Damping = await read('NAVL1_DAMPING');
    if (!positive(l1Damping)) return null;
    // AIRSPEED_CRUISE (m/s) from ArduPlane 4.5, TRIM_ARSPD_CM (cm/s) before.
    let cruiseMs = await read('AIRSPEED_CRUISE');
    if (cruiseMs == null) {
      const cm = await read('TRIM_ARSPD_CM');
      cruiseMs = cm != null ? cm / 100 : null;
    }
    if (!positive(cruiseMs)) return null;
    // ROLL_LIMIT_DEG (deg) from ArduPlane 4.5, LIM_ROLL_CD (centidegrees) before.
    let rollLimitDeg = await read('ROLL_LIMIT_DEG');
    if (rollLimitDeg == null) {
      const cd = await read('LIM_ROLL_CD');
      rollLimitDeg = cd != null ? cd / 100 : null;
    }
    if (!positive(rollLimitDeg) || rollLimitDeg >= 90) return null;
    return { system: 'arduplane', wpRadiusM, l1Period, l1Damping, cruiseMs, rollLimitDeg };
  }
  const npfgPeriod = await read('NPFG_PERIOD');
  if (!positive(npfgPeriod)) return null;
  const npfgDamping = await read('NPFG_DAMPING');
  if (!positive(npfgDamping)) return null;
  const trimMs = await read('FW_AIRSPD_TRIM');
  if (!positive(trimMs)) return null;
  const rollLimitDeg = await read('FW_R_LIM');
  if (!positive(rollLimitDeg) || rollLimitDeg >= 90) return null;
  return { system: 'px4', npfgPeriod, npfgDamping, trimMs, rollLimitDeg };
}

function missionReady(system: AutopilotSystem): boolean {
  const located = system === 'inav'
    ? get(mission).waypoints.filter((w) => isFlightPathWp(w.action) && !(w.lat === 0 && w.lon === 0)).length
    : get(arduMission).filter((w) => cmdHasLocation(w.command) && !(w.lat === 0 && w.lon === 0)).length;
  return located >= 2;
}

async function load(system: AutopilotSystem): Promise<void> {
  const g = gen;
  inFlight = true;
  retryArmed = false;
  let s: TurnSettings | null = null;
  let thrown = false;
  try {
    s = system === 'inav'
      ? inavSettings(await invoke<InavTurnRead>('inav_turn_settings'))
      : await mavSettings(system, get(activeVehicleId), g);
  } catch (e) {
    console.warn('[turn-preview] settings read failed', e);
    logWarn(`turn preview: reading the ${system} turn settings failed: ${e}`);
    s = null;
    thrown = true;
  }
  // A disconnect or vehicle switch during the read: the answer belongs to the vehicle before.
  if (g !== gen) return;
  inFlight = false;
  console.log('[turn-preview] settings', s ?? 'incomplete, no preview');
  if (s) {
    loaded = true;
    turnSettings.set(s);
  } else {
    // A missing or out-of-range setting answers the same next time: no retry for it.
    if (!thrown) logWarn(`turn preview: the ${system} turn settings are incomplete or out of range, no preview`);
    failures = thrown ? failures + 1 : MAX_ATTEMPTS;
  }
}

/** Into the log file: a tester's "no turn preview on my plane" is otherwise visible in the dev console only. */
function logWarn(message: string): void {
  void invoke('log_frontend', { level: 'warn', area: 'ui', message }).catch(() => {});
}

function evaluate(): void {
  if (loaded || inFlight || failures >= MAX_ATTEMPTS || (failures > 0 && !retryArmed)) return;
  if (infoFor !== get(activeVehicleId)) return;
  const system = get(turnPreviewSystem);
  if (!system || !get(turnPreviewEnabled) || get(connectProgress) !== null || !missionReady(system)) return;
  void load(system);
}

/** Idempotent; the subscriptions live as long as the app. */
export function startTurnPreview(): void {
  if (started) return;
  started = true;
  let connected = false;
  connection.subscribe((c) => {
    const now = c.status === 'connected';
    if (connected && !now) reset();
    connected = now;
    if (!now) return;
    infoFor = get(activeVehicleId);
    // After the stores derived from it (vehicle class, `turnPreviewSystem`) have followed.
    queueMicrotask(evaluate);
  });
  let vehicle = get(activeVehicleId);
  activeVehicleId.subscribe((id) => {
    if (id === vehicle) return;
    // The first vehicle of a link is the one its FC info describes; a switch waits for the info of the new one.
    infoFor = vehicle === null ? id : undefined;
    vehicle = id;
    reset();
  });
  const onMission = () => {
    if (failures > 0) retryArmed = true;
    evaluate();
  };
  mission.subscribe(onMission);
  arduMission.subscribe(onMission);
  turnPreviewSystem.subscribe(evaluate);
  turnPreviewEnabled.subscribe(evaluate);
  connectProgress.subscribe(evaluate);
}
