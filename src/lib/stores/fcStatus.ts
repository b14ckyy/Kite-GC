// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// Live data of the FC Config Status tab. Written by controllers/fcStatus.ts only; empty while the tab is off screen.

import { writable } from 'svelte/store';
import type {
  InavBattery,
  InavBlackbox,
  InavCoreStatus,
  InavFlash,
  InavGps,
  InavSd,
  InavSensors,
  MavSystemHealth,
} from '$lib/types/fcStatus';

/** The INAV poll merged over time; null = not read yet or not reported by the FC. */
export interface InavStatusSnapshot {
  status: InavCoreStatus;
  sensors: InavSensors | null;
  battery: InavBattery | null;
  gps: InavGps | null;
  blackbox: InavBlackbox | null;
  flash: InavFlash | null;
  sd: InavSd | null;
}

export interface FcStatusLive {
  inav: InavStatusSnapshot | null;
  mav: MavSystemHealth | null;
  /** Error code of the last INAV poll; the values shown are from the poll before. */
  error: string | null;
}

export function emptyStatus(): FcStatusLive {
  return { inav: null, mav: null, error: null };
}

export const fcStatusLive = writable<FcStatusLive>(emptyStatus());
