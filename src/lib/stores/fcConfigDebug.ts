// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// Live numbers of the INAV row loader for the Debug Monitor; written by controllers/fcConfig.ts in dev builds only.

import { writable } from 'svelte/store';

export interface FcConfigDebug {
  /** Setting count from the PG list; null = not asked yet, 0 = unknown. */
  fcTotal: number | null;
  pumps: number;
  rounds: number;
  rangeReads: number;
  rangeIndexes: number;
  nameReads: number;
  nameCount: number;
  removedAbsent: number;
  lastError: string | null;
}

export function emptyFcConfigDebug(): FcConfigDebug {
  return { fcTotal: null, pumps: 0, rounds: 0, rangeReads: 0, rangeIndexes: 0, nameReads: 0, nameCount: 0, removedAbsent: 0, lastError: null };
}

export const fcConfigDebug = writable<FcConfigDebug>(emptyFcConfigDebug());
