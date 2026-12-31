// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// The Status tab's cards from the live data: INAV only from its MSP poll, ArduPilot / PX4 from the telemetry
// stream. A null card has no data for this system and is hidden; a null row value shows as a dash.

import type { FcInfo } from '$lib/stores/connection';
import type { GpsReceiver, TelemetryData } from '$lib/stores/telemetry';
import type { FcStatusLive, InavStatusSnapshot } from '$lib/stores/fcStatus';
import type { MavSystemHealth } from '$lib/types/fcStatus';
import { armingStatus, inavDisableReasonKeys, isArmed, type ArmingLevel } from '$lib/helpers/arming';
import { helperFor, type FcStatusSpec, type FcSystem, type StatusStorageField, type StatusSystemField } from './system';

type Translate = (key: string, options?: { values?: Record<string, string | number> }) => string;

export type StatusTone = 'ok' | 'warn' | 'fault';

export interface StatusRow {
  label: string;
  value: string | null;
  tone?: StatusTone;
}

export interface StatusArming {
  level: ArmingLevel;
  blockers: string[];
}

export interface StatusSensor {
  key: string;
  label: string;
  state: string;
  tone: StatusTone | 'none';
}

export interface FcStatusView {
  arming: StatusArming | null;
  sensors: StatusSensor[] | null;
  system: StatusRow[] | null;
  battery: StatusRow[] | null;
  storage: StatusRow[] | null;
  gps: StatusRow[] | null;
}

/** `telem`, `prearm` and `fcInfo` feed ArduPilot / PX4 only: INAV's view must not follow the tunnel's telemetry. */
export interface StatusInputs {
  system: FcSystem;
  live: FcStatusLive;
  telem: TelemetryData | null;
  prearm: string | null;
  fcInfo: FcInfo | null;
}

const EMPTY_VIEW: FcStatusView = { arming: null, sensors: null, system: null, battery: null, storage: null, gps: null };

/** `undefined` leaves the row out (hardware or counter this FC does not have); `null` shows a dash. */
type Cell = { value: string | null; tone?: StatusTone } | undefined;

interface SensorStates {
  gyro: number;
  acc: number;
  mag: number;
  baro: number;
  gps: number;
  pitot: number;
  rangefinder: number;
  opflow: number;
}

const SENSOR_ORDER: (keyof SensorStates)[] = ['gyro', 'acc', 'mag', 'baro', 'gps', 'pitot', 'rangefinder', 'opflow'];

const SENSOR_LABEL: Record<keyof SensorStates, string> = {
  gyro: 'sensors.gyro',
  acc: 'sensors.acc',
  mag: 'sensors.mag',
  baro: 'sensors.baro',
  gps: 'sensors.gps',
  pitot: 'sensors.pitot',
  rangefinder: 'sensors.rangefinder',
  opflow: 'fcConfig.status.sensor.opflow',
};

const PLATFORM_KEYS: Record<number, string> = {
  0: 'platform.multirotor', 1: 'platform.airplane', 2: 'platform.helicopter', 3: 'platform.tricopter',
  4: 'platform.rover', 5: 'platform.boat', 6: 'platform.other', 7: 'platform.vtol', 255: 'platform.generic',
};

export function platformLabel(type: number, t: Translate): string {
  const key = PLATFORM_KEYS[type];
  return key ? t(key) : t('platform.unknown', { values: { type } });
}

/** INAV `BlackboxDevice` numbers. */
const LOG_DEVICE_KEYS: Record<number, string> = {
  0: 'fcConfig.status.storage.deviceSerial',
  1: 'fcConfig.status.storage.deviceFlash',
  2: 'fcConfig.status.storage.deviceSd',
  3: 'fcConfig.status.storage.deviceFile',
};

/** INAV `mspSDCardState_e`. */
const SD_STATE_KEYS: Record<number, string> = {
  0: 'fcConfig.status.storage.sdNotPresent',
  1: 'fcConfig.status.storage.sdFault',
  2: 'fcConfig.status.storage.sdInit',
  3: 'fcConfig.status.storage.sdInit',
};

export function formatBytes(n: number): string {
  if (n < 1024) return `${n} B`;
  const units = ['kB', 'MB', 'GB', 'TB'];
  let v = n / 1024;
  let i = 0;
  while (v >= 1024 && i < units.length - 1) {
    v /= 1024;
    i++;
  }
  return `${v.toFixed(v < 10 ? 1 : 0)} ${units[i]}`;
}

/** Unified fix scale (0 none … 3 DGPS); `raw` = MAVLink GPS_FIX_TYPE where known (RTK, no receiver). */
function fixLabel(fix: number, raw: number | null, t: Translate): string {
  if (raw === 0) return t('gps.noGps');
  if (raw === 5) return t('gps.rtkFloat');
  if (raw === 6) return t('gps.rtkFixed');
  const keys: Record<number, string> = { 0: 'gps.noFix', 1: 'gps.fix2d', 2: 'gps.fix3d', 3: 'gps.fix3dDgps' };
  return keys[fix] ? t(keys[fix]) : `FIX:${fix}`;
}

function sensorTiles(states: SensorStates, gpsWarn: boolean, t: Translate): StatusSensor[] {
  return SENSOR_ORDER.map((key) => {
    const s = states[key];
    const warn = key === 'gps' && s === 1 && gpsWarn;
    const tone: StatusSensor['tone'] = s === 0 ? 'none' : s === 1 ? (warn ? 'warn' : 'ok') : 'fault';
    const state = warn ? t('fcConfig.status.sensor.noFix')
      : s === 0 ? t('fcConfig.status.sensor.none')
      : s === 1 ? t('fcConfig.status.sensor.ok')
      : s === 2 ? t('fcConfig.status.sensor.unavailable')
      : t('fcConfig.status.sensor.unhealthy');
    return { key, label: t(SENSOR_LABEL[key]), state, tone };
  });
}

function rows<F extends string>(fields: F[], cells: Partial<Record<F, Cell>>, labels: Record<F, string>, t: Translate): StatusRow[] | null {
  const out: StatusRow[] = [];
  for (const f of fields) {
    const c = cells[f];
    if (c) out.push({ label: t(labels[f]), value: c.value, tone: c.tone });
  }
  return out.some((r) => r.value !== null) ? out : null;
}

const SYSTEM_LABELS: Record<StatusSystemField, string> = {
  cpuLoad: 'fcConfig.status.system.cpuLoad',
  cycleTime: 'fcConfig.status.system.cycleTime',
  i2cErrors: 'fcConfig.status.system.i2cErrors',
  commErrors: 'fcConfig.status.system.commErrors',
  internalErrors: 'fcConfig.status.system.internalErrors',
};

const STORAGE_LABELS: Record<StatusStorageField, string> = {
  logging: 'fcConfig.status.storage.logging',
  logDevice: 'fcConfig.status.storage.device',
  flash: 'fcConfig.status.storage.flash',
  sd: 'fcConfig.status.storage.sd',
  logDropped: 'fcConfig.status.storage.logDropped',
};

const count = (n: number): Cell => ({ value: String(n), tone: n > 0 ? 'warn' : undefined });

function batteryRows(voltage: number | null, current: number | null, t: Translate): StatusRow[] | null {
  if (voltage === null && current === null) return null;
  return [
    { label: t('fcConfig.status.battery.voltage'), value: voltage === null ? null : `${voltage.toFixed(2)} V` },
    { label: t('fcConfig.status.battery.current'), value: current === null ? null : `${current.toFixed(2)} A` },
  ];
}

function gpsRows(fix: string, fixType: number, sats: number, hdop: number | null, t: Translate): StatusRow[] {
  return [
    { label: t('fcConfig.status.gps.fix'), value: fix, tone: fixType >= 2 ? 'ok' : 'warn' },
    { label: t('fcConfig.status.gps.satellites'), value: String(sats) },
    { label: t('fcConfig.status.gps.hdop'), value: hdop && hdop > 0 ? hdop.toFixed(2) : null },
  ];
}

// ── INAV ──

/** Every set ARMING_DISABLED_* bit; one Kite has no name for still shows, by number. */
function inavBlockers(flags: number, t: Translate): string[] {
  const out = inavDisableReasonKeys(flags).map((k) => t(`arming.reasons.${k}`));
  for (let bit = 6; bit < 32; bit++) {
    const mask = (1 << bit) >>> 0;
    if ((flags & mask) !== 0 && inavDisableReasonKeys(mask).length === 0) {
      out.push(t('fcConfig.status.arming.unknownBit', { values: { bit } }));
    }
  }
  return out;
}

function inavView(s: InavStatusSnapshot | null, spec: FcStatusSpec, t: Translate): FcStatusView {
  if (!s) return EMPTY_VIEW;
  const flags = s.status.arming_flags;
  const blockers = isArmed(flags) ? [] : inavBlockers(flags, t);
  const arming: StatusArming = { level: isArmed(flags) ? 'armed' : blockers.length ? 'notReady' : 'ready', blockers };

  const gpsPresent = s.gps !== null && (s.sensors?.gps ?? 1) !== 0;
  const sensors = s.sensors ? sensorTiles(s.sensors, (s.gps?.fix_type ?? 0) < 2, t) : null;

  const system = rows(spec.system, {
    cpuLoad: { value: `${s.status.cpu_load} %` },
    cycleTime: { value: `${s.status.cycle_time_us} µs` },
    i2cErrors: count(s.status.i2c_errors),
  }, SYSTEM_LABELS, t);

  const bb = s.blackbox;
  const storage = rows(spec.storage, {
    logging: !bb ? { value: null }
      : !bb.supported ? { value: t('fcConfig.status.storage.unsupported') }
      : bb.enabled ? { value: t('fcConfig.status.storage.on'), tone: 'ok' }
      : { value: t('fcConfig.status.storage.off') },
    logDevice: bb?.supported ? { value: LOG_DEVICE_KEYS[bb.device] ? t(LOG_DEVICE_KEYS[bb.device]) : String(bb.device) } : undefined,
    flash: s.flash && s.flash.total > 0
      ? s.flash.ready
        ? { value: t('fcConfig.status.storage.usedOf', { values: { used: formatBytes(s.flash.used), total: formatBytes(s.flash.total) } }) }
        : { value: t('fcConfig.status.storage.notReady'), tone: 'warn' }
      : undefined,
    sd: s.sd?.supported
      ? s.sd.state === 4
        ? { value: t('fcConfig.status.storage.freeOf', { values: { free: formatBytes(s.sd.free_kb * 1024), total: formatBytes(s.sd.total_kb * 1024) } }) }
        : { value: SD_STATE_KEYS[s.sd.state] ? t(SD_STATE_KEYS[s.sd.state]) : String(s.sd.state), tone: s.sd.state === 1 ? 'fault' : 'warn' }
      : undefined,
  }, STORAGE_LABELS, t);

  const gps = gpsPresent && s.gps
    ? gpsRows(fixLabel(s.gps.fix_type, null, t), s.gps.fix_type, s.gps.num_sat, s.gps.hdop, t)
    : null;

  return { arming, sensors, system, battery: s.battery ? batteryRows(s.battery.voltage, s.battery.current, t) : null, storage, gps };
}

// ── ArduPilot / PX4 ──

function mavLogging(m: MavSystemHealth | null, fcInfo: FcInfo | null, t: Translate): Cell {
  if (m?.logging === 1) return { value: t('fcConfig.status.storage.on'), tone: 'ok' };
  if (m?.logging === 3) return { value: t('fcConfig.status.storage.failed'), tone: 'fault' };
  // No LOGGING bit: the logging backend parameter read at connect.
  const bb = fcInfo?.blackbox ?? null;
  if (bb === null) return { value: null };
  return bb ? { value: t('fcConfig.status.storage.on'), tone: 'ok' } : { value: t('fcConfig.status.storage.off') };
}

function mavGps(telem: TelemetryData, t: Translate): StatusRow[] | null {
  const rx = telem.gpsReceivers;
  if (rx.length === 0) {
    if (telem.sensorGps === 0) return null;
    return gpsRows(fixLabel(telem.fixType, null, t), telem.fixType, telem.numSat, telem.gpsHdop, t);
  }
  if (rx.length === 1) return gpsRows(fixLabel(rx[0].fixType, rx[0].fixRaw, t), rx[0].fixType, rx[0].numSat, rx[0].hdop, t);
  return rx.map((r: GpsReceiver) => ({
    label: t('fcConfig.status.gps.receiver', { values: { n: r.id + 1 } }),
    value: t('fcConfig.status.gps.summary', {
      values: { fix: fixLabel(r.fixType, r.fixRaw, t), sats: r.numSat, hdop: r.hdop && r.hdop > 0 ? r.hdop.toFixed(2) : '—' },
    }),
    tone: r.fixType >= 2 ? 'ok' : 'warn',
  }));
}

function mavView(i: StatusInputs, spec: FcStatusSpec, t: Translate): FcStatusView {
  const telem = i.telem;
  if (!telem) return EMPTY_VIEW;
  const m = i.live.mav;
  const a = armingStatus(telem, i.prearm, false);
  const arming: StatusArming | null = a && {
    level: a.level,
    blockers: a.level !== 'notReady' ? []
      : a.prearmText ? a.prearmText.split('\n')
      : [t('fcConfig.status.arming.noReason')],
  };

  // The sensor fields come from SYS_STATUS too: before the first one they are not known.
  const sensors = m ? sensorTiles({
    gyro: telem.sensorGyro, acc: telem.sensorAcc, mag: telem.sensorMag, baro: telem.sensorBaro,
    gps: telem.sensorGps, pitot: telem.sensorPitot, rangefinder: telem.sensorRangefinder, opflow: telem.sensorOpflow,
  }, telem.fixType < 2 || telem.gpsReceivers.some((r) => r.fixType < 2), t) : null;

  const internalMask = m ? (m.errors_count[0] | (m.errors_count[1] << 16)) >>> 0 : 0;
  const system = m ? rows(spec.system, {
    cpuLoad: { value: `${(m.load / 10).toFixed(1)} %` },
    commErrors: count(m.errors_comm),
    internalErrors: {
      value: internalMask ? `${m.errors_count[3]} (0x${internalMask.toString(16)})` : String(m.errors_count[3]),
      tone: internalMask ? 'fault' : undefined,
    },
  }, SYSTEM_LABELS, t) : null;

  const storage = rows(spec.storage, {
    logging: mavLogging(m, i.fcInfo, t),
    // u16 max: built without logging.
    logDropped: m && m.errors_count[2] !== 0xffff ? count(m.errors_count[2]) : undefined,
  }, STORAGE_LABELS, t);

  // u16 max = not sent; 0 = no monitor configured. Current -1 = not measured.
  const voltage = m && m.voltage_mv !== 0 && m.voltage_mv !== 0xffff ? m.voltage_mv / 1000 : null;
  const current = m && m.current_ca !== -1 ? m.current_ca / 100 : null;

  return { arming, sensors, system, battery: batteryRows(voltage, current, t), storage, gps: mavGps(telem, t) };
}

export function statusView(i: StatusInputs, t: Translate): FcStatusView {
  const spec = helperFor(i.system).status;
  return spec.source === 'msp' ? inavView(i.live.inav, spec, t) : mavView(i, spec, t);
}
