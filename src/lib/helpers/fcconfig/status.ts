// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// The Status tab's cards. INAV builds them from `InavLive` (two feeds, one view), ArduPilot / PX4 from the telemetry
// stream. A null card has no data for this system and is hidden; a null row value shows as a dash.

import type { FcInfo } from '$lib/stores/connection';
import type { GpsReceiver, TelemetryData } from '$lib/stores/telemetry';
import type { FcStatusLive, InavConfig, InavLive } from '$lib/stores/fcStatus';
import type { InavSystemEvent, MavSystemHealth } from '$lib/types/fcStatus';
import type { ParamMeta } from '$lib/types/fcParams';
import type { VehicleClass } from '$lib/helpers/arduCommandCatalog';
import { armingStatus, inavDisableReasonKeys, isArmed, type ArmingLevel } from '$lib/helpers/arming';
import { helperFor, type FcStatusSpec, type FcSystem, type StatusStorageField, type StatusSystemField } from './system';
import { modesView, portsView, sensorTypes, type ConfigInputs, type StatusModes, type StatusPort, type StatusSensorKey } from './statusConfig';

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
  /** Configured hardware type, where the FC reports one. */
  type: string | null;
  tone: StatusTone | 'none';
}

export interface FcStatusView {
  arming: StatusArming | null;
  sensors: StatusSensor[] | null;
  system: StatusRow[] | null;
  battery: StatusRow[] | null;
  storage: StatusRow[] | null;
  gps: StatusRow[] | null;
  ports: StatusPort[] | null;
  modes: StatusModes | null;
}

/** INAV reads `inav` only (`telem` must not reach its view: on a tunnel link it is the MAVLink stream). */
export interface StatusInputs {
  system: FcSystem;
  live: FcStatusLive;
  inav: InavLive | null;
  /** The I2C error count when the page opened: a count at boot is normal, only a rising one is marked. */
  i2cBaseline?: number | null;
  telem: TelemetryData | null;
  prearm: string | null;
  fcInfo: FcInfo | null;
  cls: VehicleClass | null;
  meta: Map<string, ParamMeta>;
}

/** `undefined` leaves the row out (hardware or counter this FC does not have); `null` shows a dash. */
type Cell = { value: string | null; tone?: StatusTone } | undefined;

type SensorStates = Record<StatusSensorKey, number>;

const SENSOR_ORDER: StatusSensorKey[] = ['gyro', 'acc', 'mag', 'baro', 'gps', 'pitot', 'rangefinder', 'opflow'];

const SENSOR_LABEL: Record<StatusSensorKey, string> = {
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

/** Direct MSP: the scheduler's telemetry already polls all of it. */
export function inavLiveDirect(telem: TelemetryData, sys: InavSystemEvent | null): InavLive | null {
  if (!telem.statusSeen) return null;
  return {
    armingFlags: telem.armingFlags,
    cpuLoad: telem.cpuLoad,
    cycleTimeUs: sys?.cycle_time_us ?? null,
    i2cErrors: sys?.i2c_errors ?? null,
    activeBoxes: sys?.active_boxes ?? null,
    sensors: {
      gyro: telem.sensorGyro, acc: telem.sensorAcc, mag: telem.sensorMag, baro: telem.sensorBaro, gps: telem.sensorGps,
      rangefinder: telem.sensorRangefinder, pitot: telem.sensorPitot, opflow: telem.sensorOpflow,
    },
    battery: { voltage: telem.voltage, current: telem.current },
    gps: { fix_type: telem.fixType, num_sat: telem.numSat, hdop: telem.gpsHdop > 0 ? telem.gpsHdop : null },
  };
}

/** Permanent ids of the boxes set in an activeModes bitset (indexed in MSP_BOXIDS order). */
function activeBoxIds(modes: number[], boxIds: number[]): number[] {
  const out: number[] = [];
  modes.forEach((byte, i) => {
    for (let bit = 0; bit < 8; bit++) {
      const id = boxIds[i * 8 + bit];
      if (byte & (1 << bit) && id !== undefined) out.push(id);
    }
  });
  return out;
}

/** Tunnel: the tab's own poll; the active modes need the box ids of the read on open. */
export function inavLiveTunnel(poll: (InavLive & { activeModes: number[] }) | null, cfg: InavConfig | null): InavLive | null {
  if (!poll) return null;
  const { activeModes, ...live } = poll;
  return { ...live, activeBoxes: cfg?.boxIds ? activeBoxIds(activeModes, cfg.boxIds) : null };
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

function sensorTiles(states: SensorStates, gpsWarn: boolean, types: Partial<Record<StatusSensorKey, string>>, t: Translate): StatusSensor[] {
  return SENSOR_ORDER.map((key) => {
    const s = states[key];
    const warn = key === 'gps' && s === 1 && gpsWarn;
    const tone: StatusSensor['tone'] = s === 0 ? 'none' : s === 1 ? (warn ? 'warn' : 'ok') : 'fault';
    const state = warn ? t('fcConfig.status.sensor.noFix')
      : s === 0 ? t('fcConfig.status.sensor.none')
      : s === 1 ? t('fcConfig.status.sensor.ok')
      : s === 2 ? t('fcConfig.status.sensor.unavailable')
      : t('fcConfig.status.sensor.unhealthy');
    return { key, label: t(SENSOR_LABEL[key]), state, type: types[key] ?? null, tone };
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

function configInputs(i: StatusInputs, activeBoxes: number[] | null): ConfigInputs {
  return { system: i.system, cls: i.cls, inav: i.live.inavConfig, activeBoxes, params: i.live.params, meta: i.meta, rc: i.live.rc };
}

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

function inavStorage(cfg: InavConfig | null, spec: FcStatusSpec, t: Translate): StatusRow[] | null {
  const bb = cfg?.blackbox ?? null;
  const flash = cfg?.flash ?? null;
  const sd = cfg?.sd ?? null;
  return rows(spec.storage, {
    logging: !bb ? { value: null }
      : !bb.supported ? { value: t('fcConfig.status.storage.unsupported') }
      : bb.enabled ? { value: t('fcConfig.status.storage.on'), tone: 'ok' }
      : { value: t('fcConfig.status.storage.off') },
    logDevice: bb?.supported ? { value: LOG_DEVICE_KEYS[bb.device] ? t(LOG_DEVICE_KEYS[bb.device]) : String(bb.device) } : undefined,
    flash: flash && flash.total > 0
      ? flash.ready
        ? { value: t('fcConfig.status.storage.usedOf', { values: { used: formatBytes(flash.used), total: formatBytes(flash.total) } }) }
        : { value: t('fcConfig.status.storage.notReady'), tone: 'warn' }
      : undefined,
    sd: sd?.supported
      ? sd.state === 4
        ? { value: t('fcConfig.status.storage.freeOf', { values: { free: formatBytes(sd.free_kb * 1024), total: formatBytes(sd.total_kb * 1024) } }) }
        : { value: SD_STATE_KEYS[sd.state] ? t(SD_STATE_KEYS[sd.state]) : String(sd.state), tone: sd.state === 1 ? 'fault' : 'warn' }
      : undefined,
  }, STORAGE_LABELS, t);
}

function inavView(i: StatusInputs, spec: FcStatusSpec, t: Translate): FcStatusView {
  const s = i.inav;
  const cfg = configInputs(i, s?.activeBoxes ?? null);
  const storage = inavStorage(i.live.inavConfig, spec, t);
  const ports = portsView(cfg, t);
  const modes = modesView(cfg, t);
  if (!s) return { arming: null, sensors: null, system: null, battery: null, storage, gps: null, ports, modes };

  const flags = s.armingFlags;
  const blockers = isArmed(flags) ? [] : inavBlockers(flags, t);
  const arming: StatusArming = { level: isArmed(flags) ? 'armed' : blockers.length ? 'notReady' : 'ready', blockers };
  const sensors = s.sensors ? sensorTiles(s.sensors, (s.gps?.fix_type ?? 0) < 2, sensorTypes(cfg), t) : null;
  const system = rows(spec.system, {
    cpuLoad: { value: `${s.cpuLoad} %` },
    cycleTime: { value: s.cycleTimeUs === null ? null : `${s.cycleTimeUs} µs` },
    i2cErrors: s.i2cErrors === null ? { value: null } : { value: String(s.i2cErrors), tone: i.i2cBaseline != null && s.i2cErrors > i.i2cBaseline ? 'warn' : undefined },
  }, SYSTEM_LABELS, t);
  const gpsPresent = s.gps !== null && (s.sensors?.gps ?? 1) !== 0;
  const gps = gpsPresent && s.gps ? gpsRows(fixLabel(s.gps.fix_type, null, t), s.gps.fix_type, s.gps.num_sat, s.gps.hdop, t) : null;
  const battery = s.battery ? batteryRows(s.battery.voltage, s.battery.current, t) : null;
  return { arming, sensors, system, battery, storage, gps, ports, modes };
}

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
  const cfg = configInputs(i, null);
  const ports = portsView(cfg, t);
  const modes = modesView(cfg, t);
  if (!telem) return { arming: null, sensors: null, system: null, battery: null, storage: null, gps: null, ports, modes };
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
  }, telem.fixType < 2 || telem.gpsReceivers.some((r) => r.fixType < 2), sensorTypes(cfg), t) : null;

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

  // u16 max = not sent; 0 = no monitor configured. Current -1 cA = not measured (MAVLink), -100 cA = what PX4 SITL
  // sends; any other negative value is a real (charging / regenerating) current.
  const voltage = m && m.voltage_mv !== 0 && m.voltage_mv !== 0xffff ? m.voltage_mv / 1000 : null;
  const current = m && m.current_ca !== -1 && m.current_ca !== -100 ? m.current_ca / 100 : null;

  return { arming, sensors, system, battery: batteryRows(voltage, current, t), storage, gps: mavGps(telem, t), ports, modes };
}

export function statusView(i: StatusInputs, t: Translate): FcStatusView {
  const spec = helperFor(i.system).status;
  return spec.source === 'msp' ? inavView(i, spec, t) : mavView(i, spec, t);
}
