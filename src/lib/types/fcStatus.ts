// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// Mirror of `fc_status_inav` (src-tauri/src/commands/fc_status.rs) and the MAVLink `telemetry-system` event. Types only.

/** `failed`: no reply (keep the last value); `unsupported`: the FC does not report it. */
export type StatusPart<T> = { ok: T } | 'unsupported' | 'failed';

export interface InavCoreStatus {
  cycle_time_us: number;
  i2c_errors: number;
  cpu_load: number;
  arming_flags: number;
}

/** hardwareSensorStatus_e: 0 none, 1 ok, 2 unavailable, 3 unhealthy. */
export interface InavSensors {
  gyro: number;
  acc: number;
  mag: number;
  baro: number;
  gps: number;
  rangefinder: number;
  pitot: number;
  opflow: number;
}

export interface InavBattery {
  voltage: number;
  current: number;
}

export interface InavGps {
  fix_type: number;
  num_sat: number;
  hdop: number | null;
}

export interface InavBlackbox {
  supported: boolean;
  enabled: boolean;
  device: number;
}

export interface InavFlash {
  ready: boolean;
  total: number;
  used: number;
}

export interface InavSd {
  supported: boolean;
  state: number;
  free_kb: number;
  total_kb: number;
}

export interface InavStatusReply {
  status: InavCoreStatus;
  sensors: StatusPart<InavSensors>;
  battery: StatusPart<InavBattery>;
  gps: StatusPart<InavGps>;
  /** null = not asked for. */
  blackbox: StatusPart<InavBlackbox> | null;
  flash: StatusPart<InavFlash> | null;
  sd: StatusPart<InavSd> | null;
}

/** SYS_STATUS as sent (wire units). */
export interface MavSystemHealth {
  /** Per mille. */
  load: number;
  errors_comm: number;
  errors_count: [number, number, number, number];
  /** LOGGING sensor bit: 0 not present, 1 healthy, 3 unhealthy. */
  logging: number;
  voltage_mv: number;
  current_ca: number;
}
