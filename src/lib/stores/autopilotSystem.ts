// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// The planner's autopilot system. The switch logic (connected lock, question, settings write) is
// autopilotContext; nothing here may import a mission store, or the stores form a cycle.

import { writable, get, type Readable } from 'svelte/store';
import { settings } from './settings';

export type AutopilotSystem = 'inav' | 'ardupilot' | 'px4';

function coerceSystem(s: string): AutopilotSystem {
  if (s === 'ardupilot' || s === 'px4') return s;
  return 'inav';
}

/** Of a library row's `format` column: anything but 'ardupilot' / 'px4' is INAV. */
export function systemOfFormat(format: string): AutopilotSystem {
  return coerceSystem(format);
}

/** ArduPilot and PX4 share one editor. */
export function sameFamily(a: AutopilotSystem, b: AutopilotSystem): boolean {
  return (a === 'ardupilot' || a === 'px4') && (b === 'ardupilot' || b === 'px4');
}

const _system = writable<AutopilotSystem>(coerceSystem(get(settings).lastAutopilotSystem));

export const autopilotSystem: Readable<AutopilotSystem> = { subscribe: _system.subscribe };

/** Only for `_applySwitch` in autopilotContext. */
export function writeAutopilotSystem(system: AutopilotSystem): void {
  _system.set(system);
}
