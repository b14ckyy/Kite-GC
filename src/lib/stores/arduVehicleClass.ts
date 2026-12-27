// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// Imported only by missionArdupilot.ts, as its last import: this `connection` subscriber must stay
// ahead of that store's own.

import { writable, get } from 'svelte/store';
import { connection, linkHasMsp } from './connection';
import { settings } from './settings';
import { activeVehicleId, isActive } from './vehicles';
import type { VehicleClass } from '$lib/helpers/arduCommandCatalog';
import { coerceVehicleClass, detectVehicleClass } from '$lib/helpers/arduMissionTypes';

// ── Vehicle class (drives the command catalog filter) ─────────────────
// Online: derived from the FC (variant, MAV_TYPE, Q_ENABLE) and locked. Offline: the operator picks it.

export const arduVehicleClass = writable<VehicleClass>(coerceVehicleClass(get(settings).lastArduVehicleClass));

/** Set the vehicle class from the offline selector and remember it. Ignored while connected (the class
 *  is then locked to the detected FC). */
export function setArduVehicleClass(cls: VehicleClass): void {
  if (get(connection).status === 'connected') return;
  arduVehicleClass.set(cls);
  settings.patch({ lastArduVehicleClass: cls });
}

// Vehicles whose Q_ENABLE answered 1, kept until every link is closed: the answer comes once, possibly
// before connect returns, and wins over the class derived from the HEARTBEAT ("plane").
const _quadplanes = new Set<string>();

/** Whether the FC of this vehicle answered Q_ENABLE = 1 on the current link. */
export function isQuadplane(vehicleId: string | null | undefined): boolean {
  return _quadplanes.has(vehicleId ?? '');
}

export function noteQuadplane(payload: { vehicleId?: string }): void {
  if (!payload.vehicleId) return;
  _quadplanes.add(payload.vehicleId);
  if (isActive(payload) && get(arduVehicleClass) === 'plane' && !linkHasMsp(get(connection))) {
    arduVehicleClass.set('quadplane');
  }
}

let _lastVariantForClass = '';
connection.subscribe((c) => {
  if (c.status === 'disconnected' || c.status === 'error') _quadplanes.clear();
  if (c.status !== 'connected' || !c.fcInfo) { _lastVariantForClass = ''; return; }
  // An INAV MSP link (direct or MSP over MAVLink) has no ArduPilot vehicle class — its HEARTBEAT MAV_TYPE
  // (e.g. a VTOL type on a tunnel link) must not re-class the ArduPilot planner.
  if (linkHasMsp(c)) return;
  const vehicleId = get(activeVehicleId) ?? '';
  const key = `${vehicleId}/${c.fcInfo.fc_variant}/${c.fcInfo.mav_type ?? ''}`;
  if (key === _lastVariantForClass) return;
  _lastVariantForClass = key;
  const cls = detectVehicleClass(c.fcInfo.fc_variant, c.fcInfo.mav_type);
  if (cls) arduVehicleClass.set(cls === 'plane' && _quadplanes.has(vehicleId) ? 'quadplane' : cls);
});
