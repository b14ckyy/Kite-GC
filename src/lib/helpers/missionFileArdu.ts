// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// ArduPilot / PX4 mission files: QGC `.waypoints` (WPL 110) and `.plan`. No store import.

import { cmdHasLocation, wireCommandId, type VehicleClass } from '$lib/helpers/arduCommandCatalog';
import type { LatLon } from '$lib/helpers/arduTakeoffAnchor';
import { MAV_FRAME_GLOBAL_RELATIVE_ALT, VEHICLE_CLASSES, mavTypeToClass, type ArduWaypoint, type MavFrame } from '$lib/helpers/arduMissionTypes';
import { arduAglIndices } from '$lib/helpers/arduAltRef';

// ── .waypoints file format ────────────────────────────────────────────

/** Number → fixed-point text that never throws: a null/NaN (PX4 "not set", a stale download, a file
 *  with "nan") becomes 0. This serializer also runs inside a store subscriber (provenance flags) — an
 *  exception there froze the whole UI once, because svelte/store's notify queue is left half-flushed. */
function fixed(v: number | null | undefined, digits: number): string {
  return (typeof v === 'number' && Number.isFinite(v) ? v : 0).toFixed(digits);
}

export function serializeWaypoints(wps: ArduWaypoint[]): string {
  const lines = ['QGC WPL 110'];
  wps.forEach((wp, i) => {
    const current = i === 0 ? 1 : 0;
    const latDeg  = fixed(wp.lat / 1e7, 8);
    const lonDeg  = fixed(wp.lon / 1e7, 8);
    const ac      = wp.autocontinue ? 1 : 0;
    lines.push([
      i, current, wp.frame, wp.command,
      fixed(wp.param1, 6), fixed(wp.param2, 6),
      fixed(wp.param3, 6), fixed(wp.param4, 6),
      latDeg, lonDeg, fixed(wp.alt, 3), ac,
    ].join('\t'));
  });
  return lines.join('\n') + '\n';
}

/** The provenance text: `serializeWaypoints` plus the AGL items, which a switch between AGL and TRN changes alone. */
export function arduContentText(wps: ArduWaypoint[]): string {
  const agl = arduAglIndices(wps);
  return agl.length > 0 ? `${serializeWaypoints(wps)}agl ${JSON.stringify(agl)}\n` : serializeWaypoints(wps);
}

/** "nan" (QGC) / blanks → 0: NaN cannot cross the JSON IPC boundary, and 0 means "not set". */
function num(s: string): number {
  const v = parseFloat(s);
  return Number.isFinite(v) ? v : 0;
}

/** Home of a `.waypoints` file: line 0 in Mission Planner, MAVProxy and QGC files (degrees, metres AMSL). */
export interface WplHome { lat: number; lon: number; alt: number }

/** Without the home line Mission Planner and MAVProxy take the first item as home. `serializeWaypoints`
 *  stays the identity text (items only). */
export function serializeWaypointFile(wps: ArduWaypoint[], home: WplHome | null): string {
  // The file has no AGL: written as it is, the number would be read as a terrain altitude.
  if (arduAglIndices(wps).length > 0) throw new Error('AGL items must be resolved before a file export');
  const items = serializeWaypoints(wps).split('\n').slice(1).filter((l) => l !== '').map((l, i) => {
    const c = l.split('\t');
    c[0] = String(i + 1);
    c[1] = '0';
    c[3] = String(wireCommandId(Number(c[3])));
    return c.join('\t');
  });
  // Six decimals on the altitude, as the other ground stations write it: `isHomeLine` tells by that.
  const homeLine = home
    ? ['0', '1', '0', '16', '0.000000', '0.000000', '0.000000', '0.000000',
       home.lat.toFixed(8), home.lon.toFixed(8), home.alt.toFixed(6), '1'].join('\t')
    : '0\t1\t0\t0\t0\t0\t0\t0\t0\t0\t0\t1';
  return ['QGC WPL 110', homeLine, ...items].join('\n') + '\n';
}

/** Falls back to the first located item: a planning reference only, the FC sets its own home. */
export function wplHome(wps: ArduWaypoint[], known: WplHome | null): WplHome | null {
  if (known) return known;
  const w = wps.find((x) => cmdHasLocation(x.command) && (x.lat !== 0 || x.lon !== 0));
  return w ? { lat: w.lat / 1e7, lon: w.lon / 1e7, alt: 0 } : null;
}

/** Must read the line `parseWaypoints` skips as home; a 0/0 home line means none. */
export function waypointsHomePosition(text: string): LatLon | null {
  const lines = text.trim().split('\n');
  if (!/^QGC WPL 110\b/.test(lines[0]?.trim() ?? '')) return null;
  const c = lines.slice(1).map((l) => l.trim().split('\t')).find((x) => x.length >= 12);
  if (!c || !isHomeLine(c)) return null;
  const lat = num(c[8]), lon = num(c[9]);
  return lat !== 0 || lon !== 0 ? { lat, lon } : null;
}

/** Line 0 is the home position, not an item: an absolute NAV_WAYPOINT (or command 0) without parameters
 *  (a `nan` parameter, as PX4 items carry it, is a real item). A file Kite wrote without a home line starts
 *  with a real item, told by its three-decimal altitude. */
function isHomeLine(c: string[]): boolean {
  if (parseInt(c[0]) !== 0 || parseInt(c[2]) !== 0) return false;
  const cmd = parseInt(c[3]);
  if (cmd !== 16 && cmd !== 0) return false;
  if ([c[4], c[5], c[6], c[7]].some((p) => parseFloat(p) !== 0)) return false;
  return !/^-?\d+\.\d{3}$/.test(c[10].trim());
}

export function parseWaypoints(text: string): ArduWaypoint[] {
  const lines = text.trim().split('\n');
  if (!lines[0]?.startsWith('QGC WPL')) throw new Error('Not a QGC WPL file');
  const wps: ArduWaypoint[] = [];
  // Only the 110 format carries home on line 0.
  let first = /^QGC WPL 110\b/.test(lines[0].trim());
  for (let i = 1; i < lines.length; i++) {
    const line = lines[i].trim();
    if (!line) continue;
    const c = line.split('\t');
    if (c.length < 12) continue;
    const home = first && isHomeLine(c);
    first = false;
    if (home) continue;
    wps.push({
      command:      parseInt(c[3]),
      frame:        parseInt(c[2]) as MavFrame,
      param1:       num(c[4]),
      param2:       num(c[5]),
      param3:       num(c[6]),
      param4:       num(c[7]),
      lat:          Math.round(num(c[8]) * 1e7),
      lon:          Math.round(num(c[9]) * 1e7),
      alt:          num(c[10]),
      autocontinue: c[11].trim() === '1',
    });
  }
  return wps;
}

// ── QGroundControl .plan file format (PX4 ecosystem) ──────────────────
// QGC .plan: `mission.items[]` = SimpleItems (lat / lon / alt in params[4..6]) and ComplexItems (patterns).
// geoFence / rallyPoints are ignored and plannedHomePosition never becomes an item: the working mission holds
// real waypoints only (see `reserve_home` in mavlink_proto/mission.rs). The planned home seeds `arduLaunchPoint`.

/** Which system a .plan targets: `mission.firmwareType` 12 (MAV_AUTOPILOT_PX4) → px4, everything
 *  else (3 = ArduPilotMega, absent, unparseable) → ardupilot. Both share the mission stack — this
 *  only steers which family tab the global drag-drop router activates. */
export function planFirmwareTarget(text: string): 'ardupilot' | 'px4' {
  try {
    const fw = (JSON.parse(text) as { mission?: { firmwareType?: number } })?.mission?.firmwareType;
    return fw === 12 ? 'px4' : 'ardupilot';
  } catch {
    return 'ardupilot';
  }
}

/** Vehicle class a .plan was made for (`mission.vehicleType` is a MAV_TYPE), or null when it does not say. */
export function planVehicleClass(text: string): VehicleClass | null {
  try {
    const type = (JSON.parse(text) as { mission?: { vehicleType?: number } })?.mission?.vehicleType;
    return typeof type === 'number' ? mavTypeToClass(type) : null;
  } catch {
    return null;
  }
}

/** `mission.plannedHomePosition` ([lat, lon, alt], degrees), or null when absent or 0/0. */
export function planHomePosition(text: string): LatLon | null {
  try {
    const h = (JSON.parse(text) as { mission?: { plannedHomePosition?: unknown } })?.mission?.plannedHomePosition;
    if (!Array.isArray(h) || typeof h[0] !== 'number' || typeof h[1] !== 'number') return null;
    if (!Number.isFinite(h[0]) || !Number.isFinite(h[1]) || (h[0] === 0 && h[1] === 0)) return null;
    return { lat: h[0], lon: h[1] };
  } catch {
    return null;
  }
}

/** A vehicle class read from a file or a library entry; unknown values are dropped. */
export function knownVehicleClass(cls: string | null | undefined): VehicleClass | null {
  return cls != null && (VEHICLE_CLASSES as string[]).includes(cls) ? (cls as VehicleClass) : null;
}

/** A `.plan` or `.waypoints` file as the editor loads it; `system` is the firmware a plan names. */
export interface ArduMissionFile {
  wps: ArduWaypoint[];
  vehicleClass: VehicleClass | null;
  home: LatLon | null;
  system: 'ardupilot' | 'px4';
}

/** Without `kind` by content: an Android document URI need not end in the file name, and WPL text never
 *  starts with a brace. */
export function parseArduMissionFile(
  text: string,
  kind: 'plan' | 'waypoints' = text.trimStart().startsWith('{') ? 'plan' : 'waypoints',
): ArduMissionFile {
  if (kind === 'plan') {
    return { wps: parsePlanFile(text), vehicleClass: planVehicleClass(text), home: planHomePosition(text), system: planFirmwareTarget(text) };
  }
  return { wps: parseWaypoints(text), vehicleClass: null, home: waypointsHomePosition(text), system: 'ardupilot' };
}

export function parsePlanFile(text: string): ArduWaypoint[] {
  let root: unknown;
  try {
    root = JSON.parse(text);
  } catch {
    throw new Error('Not a valid .plan file (broken JSON)');
  }
  const plan = root as { fileType?: string; mission?: { items?: unknown[] } };
  if (plan?.fileType !== 'Plan' || !Array.isArray(plan.mission?.items)) {
    throw new Error('Not a QGroundControl .plan file');
  }
  const wps: ArduWaypoint[] = [];
  for (const raw of plan.mission.items) {
    for (const item of planSimpleItems(raw)) wps.push(planItemToWaypoint(item));
  }
  return wps;
}

interface PlanSimpleItem {
  type?: string;
  command?: number;
  frame?: number;
  autoContinue?: boolean;
  params?: (number | null)[];
}

/** A Survey carries the waypoints QGC generated (`TransectStyleComplexItem.Items`) next to its definition;
 *  they are taken as they are. A pattern without them only QGC can expand: the file is refused. */
function planSimpleItems(raw: unknown): PlanSimpleItem[] {
  const item = raw as PlanSimpleItem & {
    complexItemType?: string;
    TransectStyleComplexItem?: { Items?: unknown[] };
  };
  if (item?.type === 'SimpleItem') return [item];
  const generated = item?.TransectStyleComplexItem?.Items;
  if (item?.type === 'ComplexItem' && Array.isArray(generated) && generated.length > 0) {
    return generated.map((g) => {
      if ((g as PlanSimpleItem)?.type !== 'SimpleItem') throw new Error('malformed pattern item in .plan file');
      return g as PlanSimpleItem;
    });
  }
  const kind = item?.complexItemType ?? item?.type ?? 'unknown';
  throw new Error(
    `unsupported "${kind}" item — the file holds only its definition, not the waypoints. Upload the plan to the flight controller from QGroundControl, then download the mission here`,
  );
}

function planItemToWaypoint(item: PlanSimpleItem): ArduWaypoint {
  if (typeof item.command !== 'number' || !Array.isArray(item.params) || item.params.length < 7) {
    throw new Error('malformed mission item in .plan file');
  }
  // null = QGC's "no preference" (typically yaw) → 0, like Kite's own missions; NaN cannot cross the Tauri IPC.
  const p = (i: number): number => {
    const v = item.params?.[i];
    return typeof v === 'number' && Number.isFinite(v) ? v : 0;
  };
  return {
    command: item.command,
    frame: (item.frame ?? MAV_FRAME_GLOBAL_RELATIVE_ALT) as MavFrame,
    param1: p(0),
    param2: p(1),
    param3: p(2),
    param4: p(3),
    lat: Math.round(p(4) * 1e7),
    lon: Math.round(p(5) * 1e7),
    alt: p(6),
    autocontinue: item.autoContinue !== false,
  };
}
