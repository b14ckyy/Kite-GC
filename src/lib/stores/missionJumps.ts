// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// JUMP entries of the INAV missions that the flight controller would not arm with. The planner marks
// them and locks the FC upload; the editor's number field stays free, so a jump can name a waypoint
// that is placed later.

import { derived } from 'svelte/store';
import { mission, activeMissionIndex, missionCount, allJumpErrors, type JumpError } from './mission';

export const jumpErrors = derived([mission, missionCount, activeMissionIndex], () => allJumpErrors());

/** The errors of the active mission, keyed by the jump's `wpNumber`. */
export const jumpErrorsActive = derived([jumpErrors, activeMissionIndex], ([$errors, $idx]) =>
  new Map<number, JumpError>($errors.filter((e) => e.mission === $idx).map((e) => [e.wpNumber, e])));
