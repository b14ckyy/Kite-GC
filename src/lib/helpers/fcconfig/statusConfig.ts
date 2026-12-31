// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// The Status tab's configuration cards (ports, flight modes, sensor types) from the read when the tab opens.
// INAV: MSP serial config and mode ranges, settings for the sensor types; ArduPilot / PX4: plain parameters.

import type { VehicleClass } from '$lib/helpers/arduCommandCatalog';
import { tableFor } from '$lib/helpers/mavModes';
import { boxName } from '$lib/helpers/inavModes';
import { numOf } from './params';
import type { FcSystem } from './system';
import type { InavConfig } from '$lib/stores/fcStatus';
import type { ParamEntry, ParamMeta } from '$lib/types/fcParams';

type Translate = (key: string, options?: { values?: Record<string, string | number> }) => string;

export type StatusSensorKey = 'gyro' | 'acc' | 'mag' | 'baro' | 'gps' | 'pitot' | 'rangefinder' | 'opflow';

export interface StatusPort {
  label: string;
  value: string;
  used: boolean;
}

export interface StatusModeRow {
  label: string;
  detail: string;
  active: boolean;
}

export interface StatusModes {
  /** The one mode channel (ArduPilot / PX4); INAV names a channel per row. */
  channel: number | null;
  /** Live µs of that channel, where the link carries RC values. */
  live: number | null;
  rows: StatusModeRow[];
}

export interface ConfigInputs {
  system: FcSystem;
  cls: VehicleClass | null;
  inav: InavConfig | null;
  activeBoxes: number[] | null;
  params: Map<string, ParamEntry>;
  meta: Map<string, ParamMeta>;
  rc: number[] | null;
}

const isRover = (cls: VehicleClass | null) => cls === 'rover' || cls === 'boat';
const six = (prefix: string) => [1, 2, 3, 4, 5, 6].map((n) => `${prefix}${n}`);

/** Candidate parameter per sensor; the first one the FC has wins. */
const SENSOR_TYPES: Record<FcSystem, Partial<Record<StatusSensorKey, string[]>>> = {
  inav: {
    acc: ['acc_hardware'], baro: ['baro_hardware'], mag: ['mag_hardware'], pitot: ['pitot_hardware'],
    rangefinder: ['rangefinder_hardware'], opflow: ['opflow_hardware'], gps: ['gps_provider'],
  },
  // GPS1_TYPE from 4.6, GPS_TYPE before.
  ardupilot: { gps: ['GPS1_TYPE', 'GPS_TYPE'], pitot: ['ARSPD_TYPE'], rangefinder: ['RNGFND1_TYPE'], opflow: ['FLOW_TYPE'] },
  px4: { gps: ['GPS_1_PROTOCOL'] },
};

const ARDU_SERIALS = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9];
/** Board-specific on PX4: absent from the SITL metadata, so only asked when the list or metadata has them. */
const PX4_PORT_PARAMS = ['MAV_0_CONFIG', 'MAV_1_CONFIG', 'MAV_2_CONFIG', 'GPS_1_CONFIG', 'GPS_2_CONFIG', 'RC_PORT_CONFIG'];

const serialNames = (ports: number[]) => ports.flatMap((n) => [`SERIAL${n}_PROTOCOL`, `SERIAL${n}_BAUD`]);

function versionAtLeast(version: string, major: number, minor: number): boolean {
  const m = /(\d+)\.(\d+)/.exec(version);
  if (!m) return false;
  const a = Number(m[1]), b = Number(m[2]);
  return a > major || (a === major && b >= minor);
}

/** The names of the read when the tab opens. `certain` exist on every FC of the family and may be asked blind; the
 *  others only when the loaded list or metadata shows them (a missing MAVLink name costs a timeout). */
export function staticParamNames(system: FcSystem, cls: VehicleClass | null, version: string): { certain: string[]; optional: string[] } {
  if (system === 'inav') return { certain: Object.values(SENSOR_TYPES.inav).flat(), optional: [] };
  if (system === 'px4') {
    return { certain: ['RC_MAP_FLTMODE', ...six('COM_FLTMODE'), 'GPS_1_PROTOCOL'], optional: PX4_PORT_PARAMS };
  }
  const modes = isRover(cls) ? ['MODE_CH', ...six('MODE')] : ['FLTMODE_CH', ...six('FLTMODE')];
  const gps = versionAtLeast(version, 4, 6) ? 'GPS1_TYPE' : 'GPS_TYPE';
  return {
    certain: [...serialNames([0, 1, 2, 3]), ...modes, gps, 'RNGFND1_TYPE'],
    optional: [...serialNames(ARDU_SERIALS.slice(4)), gps === 'GPS1_TYPE' ? 'GPS_TYPE' : 'GPS1_TYPE', 'ARSPD_TYPE', 'FLOW_TYPE'],
  };
}

/** The FC's lookup name (INAV) or the metadata's label; null without one. */
function labelOf(e: ParamEntry, meta: ParamMeta | undefined): string | null {
  const v = numOf(e.value);
  if (v === null) return e.value.type === 'text' ? e.value.value : null;
  return e.options?.[v - (e.min ?? 0)] ?? meta?.values?.find((x) => x.value === v)?.label ?? null;
}

/** As `labelOf`, else the number. */
export function paramLabel(e: ParamEntry, meta: ParamMeta | undefined): string {
  return labelOf(e, meta) ?? String(numOf(e.value) ?? '');
}

export function sensorTypes(i: ConfigInputs): Partial<Record<StatusSensorKey, string>> {
  const out: Partial<Record<StatusSensorKey, string>> = {};
  for (const [key, names] of Object.entries(SENSOR_TYPES[i.system]) as [StatusSensorKey, string[]][]) {
    const e = names.map((n) => i.params.get(n)).find((x) => x !== undefined);
    // A bare type number says nothing: shown only with its name.
    const label = e ? labelOf(e, i.meta.get(e.name)) : null;
    if (label) out[key] = label;
  }
  return out;
}

/** INAV `serialPortFunction_e` bit → locale key. */
const INAV_FUNCTIONS: Record<number, string> = {
  0: 'msp', 1: 'gps', 3: 'hott', 4: 'ltm', 5: 'smartport', 6: 'rxSerial', 7: 'blackbox', 8: 'mavlink', 9: 'ibus',
  10: 'runcam', 11: 'smartaudio', 12: 'tramp', 14: 'opflow', 15: 'log', 16: 'rangefinder', 17: 'ffpv', 18: 'esc',
  19: 'sim', 20: 'frskyOsd', 21: 'djiOsd', 22: 'servo', 23: 'smartportMaster', 25: 'mspOsd', 26: 'gimbal', 27: 'headtracker',
};

/** Which baud index the firmware opens a function's port with; functions not listed run at a fixed rate. */
const INAV_BAUD_OF: Record<number, 'msp_baud' | 'gps_baud' | 'telemetry_baud' | 'peripheral_baud'> = {
  0: 'msp_baud', 1: 'gps_baud', 14: 'gps_baud', 4: 'telemetry_baud', 8: 'telemetry_baud', 19: 'telemetry_baud',
  7: 'peripheral_baud', 20: 'peripheral_baud', 25: 'peripheral_baud', 26: 'peripheral_baud', 27: 'peripheral_baud',
};

/** INAV `baudRates[]`. */
const INAV_BAUDS = [0, 1200, 2400, 4800, 9600, 19200, 38400, 57600, 115200, 230400, 250000, 460800, 921600, 1000000, 1500000, 2000000, 2470000];

function inavPortName(id: number): string {
  if (id >= 0 && id <= 7) return `UART${id + 1}`;
  if (id === 20) return 'USB VCP';
  if (id === 30 || id === 31) return `SOFTSERIAL${id - 29}`;
  return `#${id}`;
}

function inavPorts(cfg: InavConfig, t: Translate): StatusPort[] | null {
  if (!cfg.serial) return null;
  return cfg.serial.map((p) => {
    const fns: string[] = [];
    for (let bit = 0; bit < 32; bit++) {
      if ((p.functions & ((1 << bit) >>> 0)) === 0) continue;
      const key = INAV_FUNCTIONS[bit];
      let name = key ? t(`fcConfig.status.ports.fn.${key}`) : `bit ${bit}`;
      const baudField = INAV_BAUD_OF[bit];
      if (baudField) {
        const idx = p[baudField];
        name += ` ${idx === 0 ? t('fcConfig.status.ports.auto') : (INAV_BAUDS[idx] ?? `#${idx}`)}`;
      }
      fns.push(name);
    }
    return { label: inavPortName(p.id), value: fns.length ? fns.join(', ') : t('fcConfig.status.ports.unused'), used: fns.length > 0 };
  });
}

function arduPorts(i: ConfigInputs, t: Translate): StatusPort[] | null {
  const out: StatusPort[] = [];
  for (const n of ARDU_SERIALS) {
    const proto = i.params.get(`SERIAL${n}_PROTOCOL`);
    if (!proto) continue;
    const baud = i.params.get(`SERIAL${n}_BAUD`);
    // -1 = None.
    const used = numOf(proto.value) !== -1;
    const value = used
      ? [paramLabel(proto, i.meta.get(proto.name)), baud ? paramLabel(baud, i.meta.get(baud.name)) : null].filter(Boolean).join(' · ')
      : t('fcConfig.status.ports.unused');
    out.push({ label: `SERIAL${n}`, value, used });
  }
  return out.length ? out : null;
}

function px4Ports(i: ConfigInputs): StatusPort[] | null {
  const out: StatusPort[] = [];
  for (const name of PX4_PORT_PARAMS) {
    const e = i.params.get(name);
    if (!e) continue;
    out.push({ label: name, value: paramLabel(e, i.meta.get(name)), used: numOf(e.value) !== 0 });
  }
  return out.length ? out : null;
}

export function portsView(i: ConfigInputs, t: Translate): StatusPort[] | null {
  if (i.system === 'inav') return i.inav ? inavPorts(i.inav, t) : null;
  return i.system === 'ardupilot' ? arduPorts(i, t) : px4Ports(i);
}

/** ArduPilot RC_Channel::read_6pos_switch band edges (µs). */
const ARDU_SWITCH_EDGES = [1231, 1361, 1491, 1621, 1750];

function liveOf(rc: number[] | null, channel: number | null): number | null {
  if (!rc || !channel) return null;
  const v = rc[channel - 1];
  // 0 / u16 max: the channel is not sent.
  return v && v !== 0xffff ? v : null;
}

function inavModes(i: ConfigInputs, t: Translate): StatusModes | null {
  const ranges = i.inav?.modes;
  if (!ranges?.length) return null;
  return {
    channel: null,
    live: null,
    rows: ranges.map((r) => ({
      label: boxName(r.permanent_id),
      detail: t('fcConfig.status.modes.inavRange', { values: { ch: r.channel, min: r.range_min, max: r.range_max } }),
      active: i.activeBoxes?.includes(r.permanent_id) ?? false,
    })),
  };
}

function arduModes(i: ConfigInputs, t: Translate): StatusModes | null {
  const rover = isRover(i.cls);
  const chEntry = i.params.get(rover ? 'MODE_CH' : 'FLTMODE_CH');
  const slots = six(rover ? 'MODE' : 'FLTMODE').map((n) => i.params.get(n));
  if (!chEntry && slots.every((s) => !s)) return null;
  const channel = (chEntry && numOf(chEntry.value)) || null;
  const live = liveOf(i.rc, channel);
  const table = tableFor('ardupilot', i.cls ?? 'plane');
  const rows = slots.map((e, k) => {
    const lo = k === 0 ? null : ARDU_SWITCH_EDGES[k - 1];
    const hi = k === 5 ? null : ARDU_SWITCH_EDGES[k];
    const v = e ? numOf(e.value) : null;
    const metaLabel = e && v !== null ? i.meta.get(e.name)?.values?.find((x) => x.value === v)?.label : undefined;
    const label = v === null ? '—' : metaLabel ?? table.find((m) => m.main === v)?.name ?? `#${v}`;
    const detail = lo === null ? `< ${hi} µs` : hi === null ? `≥ ${lo} µs` : `${lo}–${hi - 1} µs`;
    const active = live !== null && (lo === null || live >= lo) && (hi === null || live < hi);
    return { label: t('fcConfig.status.modes.slot', { values: { n: k + 1, mode: label } }), detail, active };
  });
  return { channel, live, rows };
}

function px4Modes(i: ConfigInputs, t: Translate): StatusModes | null {
  const chEntry = i.params.get('RC_MAP_FLTMODE');
  const slots = six('COM_FLTMODE').map((n) => i.params.get(n));
  if (!chEntry && slots.every((s) => !s)) return null;
  const channel = (chEntry && numOf(chEntry.value)) || null;
  const rows = slots.map((e, k) => {
    const v = e ? numOf(e.value) : null;
    // -1 = unassigned.
    const mode = !e || v === null ? '—' : v === -1 ? t('fcConfig.status.modes.unassigned') : paramLabel(e, i.meta.get(e.name));
    return { label: t('fcConfig.status.modes.slot', { values: { n: k + 1, mode } }), detail: '', active: false };
  });
  return { channel, live: liveOf(i.rc, channel), rows };
}

export function modesView(i: ConfigInputs, t: Translate): StatusModes | null {
  if (i.system === 'inav') return inavModes(i, t);
  return i.system === 'ardupilot' ? arduModes(i, t) : px4Modes(i, t);
}
