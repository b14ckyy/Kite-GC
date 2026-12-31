// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// Live data of the FC Config Status tab. Written by controllers/fcStatus.ts only; empty while the tab is off screen.

import { writable } from 'svelte/store';
import type { ParamEntry } from '$lib/types/fcParams';
import type {
  InavBattery,
  InavBlackbox,
  InavFlash,
  InavGps,
  InavModeRange,
  InavSd,
  InavSensors,
  InavSerialPort,
  InavSystemEvent,
  MavSystemHealth,
} from '$lib/types/fcStatus';

/** INAV's live values, from the telemetry stores (direct MSP) or the tab's own poll (tunnel); one view for both. */
export interface InavLive {
  armingFlags: number;
  cpuLoad: number;
  cycleTimeUs: number | null;
  i2cErrors: number | null;
  /** Permanent box ids of the active modes; null = not known. */
  activeBoxes: number[] | null;
  sensors: InavSensors | null;
  battery: InavBattery | null;
  gps: InavGps | null;
}

/** INAV's configuration read when the tab opens; null = not read yet or not reported by the FC. */
export interface InavConfig {
  blackbox: InavBlackbox | null;
  flash: InavFlash | null;
  sd: InavSd | null;
  serial: InavSerialPort[] | null;
  modes: InavModeRange[] | null;
  boxIds: number[] | null;
}

export type StaticState = 'idle' | 'waiting' | 'loading' | 'done' | 'error';

export interface FcStatusLive {
  /** Tunnel only: the tab's own poll, raw active modes still to be resolved with `inavConfig.boxIds`. */
  inavPoll: (InavLive & { activeModes: number[] }) | null;
  /** Direct MSP only: the scheduler's `telemetry-system`. */
  inavSys: InavSystemEvent | null;
  inavConfig: InavConfig | null;
  mav: MavSystemHealth | null;
  /** MAVLink RC_CHANNELS in µs, CH1 first. */
  rc: number[] | null;
  /** Parameters of the static read (sensor types; MAVLink ports and modes), by name. */
  params: Map<string, ParamEntry>;
  staticState: StaticState;
  /** Error code of the last INAV poll; the values shown are from the poll before. */
  error: string | null;
}

export function emptyStatus(): FcStatusLive {
  return { inavPoll: null, inavSys: null, inavConfig: null, mav: null, rc: null, params: new Map(), staticState: 'idle', error: null };
}

export const fcStatusLive = writable<FcStatusLive>(emptyStatus());
