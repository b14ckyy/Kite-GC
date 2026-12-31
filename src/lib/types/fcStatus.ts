// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// Mirror of `fc_status_inav` / `fc_status_inav_config` (src-tauri/src/commands/fc_status.rs) and the `telemetry-system`
// event. Types only.

/** `failed`: no reply (keep the last value); `unsupported`: the FC does not report it. */
export type StatusPart<T> = { ok: T } | 'unsupported' | 'failed';

export interface InavCoreStatus {
  cycle_time_us: number;
  i2c_errors: number;
  cpu_load: number;
  arming_flags: number;
  /** activeModes bitset, indexed in MSP_BOXIDS order. */
  active_modes: number[];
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

/** Baud fields are INAV `baudRates[]` indices, 0 = auto. */
export interface InavSerialPort {
  id: number;
  functions: number;
  msp_baud: number;
  gps_baud: number;
  telemetry_baud: number;
  peripheral_baud: number;
}

export interface InavModeRange {
  permanent_id: number;
  /** 1-based RC channel. */
  channel: number;
  range_min: number;
  range_max: number;
}

export interface InavLiveReply {
  status: InavCoreStatus;
  sensors: StatusPart<InavSensors>;
  battery: StatusPart<InavBattery>;
  gps: StatusPart<InavGps>;
}

export interface InavConfigReply {
  blackbox: StatusPart<InavBlackbox>;
  flash: StatusPart<InavFlash>;
  sd: StatusPart<InavSd>;
  serial: StatusPart<InavSerialPort[]>;
  modes: StatusPart<InavModeRange[]>;
  /** null = not asked for. */
  box_ids: StatusPart<number[]> | null;
}

/** `telemetry-system` from MAVLink: SYS_STATUS as sent (wire units). */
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

/** `telemetry-system` from the direct-MSP scheduler: what `telemetry-status` leaves out of MSP2_INAV_STATUS. */
export interface InavSystemEvent {
  cycle_time_us: number;
  i2c_errors: number;
  /** Permanent box ids; empty while MSP_BOXIDS has not answered. */
  active_boxes: number[];
}
