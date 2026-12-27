// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

import { writable, derived, get, type Readable } from 'svelte/store';
import { t } from 'svelte-i18n';
import { connection, linkHasMsp } from './connection';
import { settings } from './settings';
import { editorFor } from './missionEditor';
import { arduMission, arduVehicleClass } from './missionArdupilot';
import { pushLocalStatus } from './statusText';
import { arduTakeoffPositions, firstTakeoffPos } from '$lib/helpers/arduTakeoffAnchor';
import { exitPatternMode } from './surveyPattern.svelte';
import { autopilotSystem, writeAutopilotSystem, sameFamily, type AutopilotSystem } from './autopilotSystem';

export { autopilotSystem, type AutopilotSystem };

export interface SystemSwitchRequest {
  from: AutopilotSystem;
  to: AutopilotSystem;
  trigger: 'connection' | 'manual';
  hasMission: boolean;
}

function variantToSystem(variant: string): AutopilotSystem | null {
  const v = variant.toLowerCase();
  if (v === 'inav') return 'inav';
  if (v === 'px4') return 'px4';
  // fc_variant is vehicle-specific for ArduPilot ("ArduPlane"/"ArduCopter"/"ArduRover"/"ArduSub",
  // see handshake.rs) — match the family so the planner auto-switches on connect for any of them.
  if (v.startsWith('ardu')) return 'ardupilot';
  return null;
}

function sourceHasMission(system: AutopilotSystem): boolean {
  return !editorFor(system).isEmpty('all');
}

const _pendingSwitch = writable<SystemSwitchRequest | null>(null);

export const autopilotLocked: Readable<boolean> = derived(connection, c => c.status === 'connected');
export const pendingSystemSwitch: Readable<SystemSwitchRequest | null> = { subscribe: _pendingSwitch.subscribe };

export function setAutopilotSystem(system: AutopilotSystem): void {
  if (get(autopilotLocked)) return;
  const current = get(autopilotSystem);
  if (current === system) return;
  if (sameFamily(current, system)) {
    _applySwitch(system);
    return;
  }
  const hasMission = sourceHasMission(current);
  if (hasMission) {
    _pendingSwitch.set({ from: current, to: system, trigger: 'manual', hasMission: true });
    return;
  }
  _applySwitch(system);
}

export function confirmSystemSwitch(action: 'keep' | 'clear' = 'clear'): void {
  const pending = get(_pendingSwitch);
  if (!pending) return;

  if (action === 'clear') {
    _clearSourceMission(pending.from);
  }

  _pendingSwitch.set(null);
  _applySwitch(pending.to);
}

export function cancelSystemSwitch(): void {
  _pendingSwitch.set(null);
}

/** A switch the caller has already asked about: `action` answers its own pending question, no dialog shows;
 *  a question a connect opened stays. True when `system` is active afterwards (false while an FC locks it). */
export function switchAutopilotSystem(system: AutopilotSystem, action: 'keep' | 'clear' = 'keep'): boolean {
  if (get(autopilotSystem) !== system) {
    setAutopilotSystem(system);
    const pending = get(_pendingSwitch);
    if (pending?.trigger === 'manual' && pending.to === system) confirmSystemSwitch(action);
  }
  return get(autopilotSystem) === system;
}

function _applySwitch(system: AutopilotSystem): void {
  // Edit mode and an open view-mode editor belong to the editor being left: kept, they block map clicks
  // (Fly Here) and come back with it. Off before the set, so no system subscriber sees a stale flag;
  // ArduPilot and PX4 share one editor, which keeps them. The survey pattern ends at every switch.
  exitPatternMode();
  if (!sameFamily(get(autopilotSystem), system)) {
    editorFor('inav').endEditing();
    editorFor('ardupilot').endEditing();
  }
  writeAutopilotSystem(system);
  settings.patch({ lastAutopilotSystem: system });
}

/** STATUSTEXT warning severity: passes the default toast filter. */
const SEVERITY_WARNING = 4;

/** After a switch from ArduPilot to PX4 that kept the mission: a take-off placed for ArduPilot, which ignores
 *  its position, is flown to on PX4; on a PX4 plane it only gives the climb-out direction. */
export function hintPx4Takeoff(): void {
  if (firstTakeoffPos(arduTakeoffPositions(get(arduMission), null))?.kind === 'stored') {
    pushLocalStatus(SEVERITY_WARNING, get(t)(get(arduVehicleClass) === 'plane' ? 'mission.px4PlaneTakeoffHint' : 'mission.px4TakeoffHint'));
  }
}

function _clearSourceMission(from: AutopilotSystem): void {
  void editorFor(from).wipe().catch((e) => console.warn('[mission] backend clear at the system switch failed', e));
}

let _lastDetectedVariant = '';

connection.subscribe(conn => {
  if (conn.status === 'disconnected') {
    _lastDetectedVariant = '';
    // The question about a connect is void once the link is gone.
    if (get(_pendingSwitch)?.trigger === 'connection') _pendingSwitch.set(null);
    return;
  }
  if (conn.status !== 'connected' || !conn.fcInfo) return;
  // A link that carries MSP (direct, or MSP over MAVLink to INAV 10.0+) IS INAV — the planner follows
  // that explicitly, not the variant string; every other link maps its variant.
  const mspLink = linkHasMsp(conn);
  const key = mspLink ? 'msp' : conn.fcInfo.fc_variant;
  if (key === _lastDetectedVariant) return;
  _lastDetectedVariant = key;

  const detected = mspLink ? 'inav' : variantToSystem(conn.fcInfo.fc_variant);
  if (!detected) return;

  // The connect decides the system: a manual question still open would switch away from the FC.
  if (get(_pendingSwitch)?.trigger === 'manual') _pendingSwitch.set(null);
  const current = get(autopilotSystem);
  if (detected === current) return;

  // ArduPilot and PX4 share the planner: as with the manual switch, a connect between them keeps the
  // mission without asking, with the same take-off hint.
  if (!sameFamily(current, detected) && sourceHasMission(current)) {
    _pendingSwitch.set({ from: current, to: detected, trigger: 'connection', hasMission: true });
  } else {
    _applySwitch(detected);
    if (current === 'ardupilot' && detected === 'px4') hintPx4Takeoff();
  }
});
