// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

import { writable, derived, get, type Readable } from 'svelte/store';
import { connection, linkHasMsp } from './connection';
import { settings } from './settings';
import { missionWipe, getTotalWpCount, editMode } from './mission';
import { arduMission, arduWipe, arduSetLaunchSystem, arduEditMode } from './missionArdupilot';
import { exitPatternMode } from './surveyPattern.svelte';

export type AutopilotSystem = 'inav' | 'ardupilot' | 'px4';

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

function coerceSystem(s: string): AutopilotSystem {
  if (s === 'ardupilot' || s === 'px4') return s;
  return 'inav';
}

function sourceHasMission(system: AutopilotSystem): boolean {
  if (system === 'inav') return getTotalWpCount() > 0;
  return get(arduMission).length > 0;
}

function sameFamily(a: AutopilotSystem, b: AutopilotSystem): boolean {
  return (a === 'ardupilot' || a === 'px4') && (b === 'ardupilot' || b === 'px4');
}

const _system = writable<AutopilotSystem>(coerceSystem(get(settings).lastAutopilotSystem));
const _pendingSwitch = writable<SystemSwitchRequest | null>(null);

export const autopilotSystem: Readable<AutopilotSystem> = { subscribe: _system.subscribe };
// The ArduPilot start point rules (missionArdupilot) run on ArduPilot only; leaving it for PX4 hands the point
// to the first take-off.
_system.subscribe(arduSetLaunchSystem);
export const autopilotLocked: Readable<boolean> = derived(connection, c => c.status === 'connected');
export const pendingSystemSwitch: Readable<SystemSwitchRequest | null> = { subscribe: _pendingSwitch.subscribe };

export function setAutopilotSystem(system: AutopilotSystem): void {
  if (get(autopilotLocked)) return;
  const current = get(_system);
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

function _applySwitch(system: AutopilotSystem): void {
  // Survey pattern and edit mode belong to the editor being left: kept, they block map clicks (Fly Here)
  // and come back with it. Off before the set, so no subscriber of the system sees a stale flag.
  exitPatternMode();
  editMode.set(false);
  arduEditMode.set(false);
  _system.set(system);
  settings.patch({ lastAutopilotSystem: system });
}

function _clearSourceMission(from: AutopilotSystem): void {
  if (from === 'inav') {
    void missionWipe().catch((e) => console.warn('[mission] backend clear at the system switch failed', e));
  } else {
    arduWipe();
  }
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

  const current = get(_system);
  if (detected === current) return;

  // ArduPilot and PX4 share the planner: as with the manual switch, a connect between them keeps the
  // mission without asking.
  if (!sameFamily(current, detected) && sourceHasMission(current)) {
    _pendingSwitch.set({ from: current, to: detected, trigger: 'connection', hasMission: true });
  } else {
    _applySwitch(detected);
  }
});
