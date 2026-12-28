// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// A mission as the firmware keeps it, i.e. what a download returns (ArduPilot's AP_Mission, PX4's item
// fields). The library identity runs over it, ArduPilot's upload too; the planner keeps its own values.
// Dev-Docs active/MISSION_EDITOR_UNIFICATION.md, appendix.

import type { ArduWaypoint, MavFrame } from '$lib/helpers/arduMissionTypes';
import { cmdDef, wireCommandId } from './arduCommandCatalog';
import { arduAglIndices } from './arduAltRef';

const MAV_FRAME_MISSION: MavFrame = 2;

/** ArduPilot's `AP_Mission::stored_in_location()` — the mission commands whose x/y/z are a coordinate
 *  (NAV_* incl. GUIDED_ENABLE / PAYLOAD_PLACE, DO_SET_HOME, DO_LAND_START, DO_RETURN_PATH_START,
 *  DO_GO_AROUND, DO_SET_ROI / _LOCATION). RTL (20) is kept in the set: ArduPilot gets its frame unchanged. */
const ARDUPILOT_LOCATION_CMDS: ReadonlySet<number> = new Set([
  16, 17, 18, 19, 20, 21, 22, 30, 31, 82, 84, 85, 92, 94, 179, 188, 189, 191, 195, 201,
]);

/** Catalog commands without a location go out in MAV_FRAME_MISSION: PX4 reads any global frame as a
 *  position and rejects lat 0. Unknown commands keep their frame: a wrong guess turns a relative altitude
 *  into an absolute one. Legacy ids go out as their command (`wireCommandId`). */
export function framesForUpload(wps: readonly ArduWaypoint[]): ArduWaypoint[] {
  return wps.map((w) => {
    const command = wireCommandId(w.command);
    const frame = cmdDef(command) && !ARDUPILOT_LOCATION_CMDS.has(command) ? MAV_FRAME_MISSION : w.frame;
    return command === w.command && frame === w.frame ? w : { ...w, command, frame };
  });
}

/** PX4's parser knows RTL and DO_LAND_START only in MAV_FRAME_MISSION; in a global frame it answers
 *  MAV_MISSION_UNSUPPORTED. ArduPilot keeps both as location commands. */
const PX4_MISSION_FRAME_CMDS: ReadonlySet<number> = new Set([20, 189]);

function px4FramesForUpload(wps: readonly ArduWaypoint[]): ArduWaypoint[] {
  return framesForUpload(wps).map((w) =>
    PX4_MISSION_FRAME_CMDS.has(w.command) && w.frame !== MAV_FRAME_MISSION ? { ...w, frame: MAV_FRAME_MISSION } : w);
}

/** How AP_Mission stores one param. Casts from float are undefined in C++ out of range: saturated here. */
type ParamRule =
  | 'keep' | 'drop' | 'u8' | 'u16' | 'i8' | 'i16'
  | 'sign'          // -1 if < 0, else +1
  | 'signEps'       // -1 if is_negative() (<= -FLT_EPSILON), else +1
  | 'flag'          // 1 if > 0, else 0
  | 'bit0'          // (uint32)p & 1
  | 'absU16Sign'    // |p| as u16, sign kept (loiter_ccw)
  | 'absU16SignEps' // same, sign by is_negative()
  | 'cmU16'         // metres stored as u16 centimetres
  | 'turns'         // LOITER_TURNS: N >= 1 whole, 0 < N < 1 in 1/256 steps, max 255
  | 'turnsRadius';  // LOITER_TURNS: <= 255 m whole, above in 10 m steps up to 2550, sign kept

/** x / y of a command without a location (int32 on the wire); z is a float there. */
type XyRule = 'keep' | 'drop' | 'u8';

interface StoredRule {
  p: [ParamRule, ParamRule, ParamRule, ParamRule];
  x?: XyRule;
  y?: XyRule;
  z?: 'keep' | 'drop' | 'u8';
}

type Entry = StoredRule | { plane: StoredRule; other: StoredRule };

const DROP4: StoredRule = { p: ['drop', 'drop', 'drop', 'drop'] };
const P1_U16: StoredRule = { p: ['u16', 'drop', 'drop', 'drop'] };
const P1_KEEP: StoredRule = { p: ['keep', 'drop', 'drop', 'drop'] };
const JUMP: StoredRule = { p: ['u16', 'i16', 'drop', 'drop'] };

/** AP_Mission::stored_in_location(): x / y / z are a position, the frame is kept as 0 / 3 / 10. */
const LOCATED: ReadonlySet<number> = new Set([
  16, 17, 18, 19, 21, 22, 30, 31, 36, 82, 84, 85, 92, 94, 179, 188, 189, 191, 195, 201,
]);

const TABLE: ReadonlyMap<number, Entry> = new Map<number, Entry>([
  [16, { plane: { p: ['drop', 'u8', 'u8', 'drop'] }, other: P1_U16 }], // WAYPOINT
  [82, P1_U16],                                                       // SPLINE_WAYPOINT (Plane rejects it)
  [22, P1_U16],                                                       // TAKEOFF
  [84, DROP4],                                                        // VTOL_TAKEOFF
  [21, { p: ['u16', 'drop', 'drop', 'signEps'] }],                    // LAND
  [85, P1_U16],                                                       // VTOL_LAND
  [17, { p: ['drop', 'drop', 'absU16Sign', 'drop'] }],                // LOITER_UNLIM
  [18, { p: ['turns', 'drop', 'turnsRadius', 'flag'] }],              // LOITER_TURNS
  [19, { p: ['u16', 'drop', 'sign', 'flag'] }],                       // LOITER_TIME
  [31, { p: ['drop', 'absU16Sign', 'drop', 'flag'] }],                // LOITER_TO_ALT
  [36, { p: ['absU16SignEps', 'drop', 'drop', 'drop'] }],             // ARC_WAYPOINT (4.7+)
  [20, DROP4],                                                        // RETURN_TO_LAUNCH
  [30, P1_U16],                                                       // CONTINUE_AND_CHANGE_ALT
  [83, { p: ['keep', 'keep', 'u8', 'drop'] }],                        // ALTITUDE_WAIT
  [94, { p: ['cmU16', 'drop', 'drop', 'drop'] }],                     // PAYLOAD_PLACE
  [93, { p: ['keep', 'i8', 'i8', 'i8'] }],                            // NAV_DELAY
  [92, P1_U16],                                                       // GUIDED_ENABLE
  [213, { p: ['keep', 'keep', 'u8', 'drop'] }],                       // SET_YAW_SPEED
  [112, P1_KEEP],                                                     // CONDITION_DELAY
  [114, P1_KEEP],                                                     // CONDITION_DISTANCE
  [115, { p: ['keep', 'keep', 'i8', 'u8'] }],                         // CONDITION_YAW
  [177, JUMP],                                                        // DO_JUMP
  [601, JUMP],                                                        // DO_JUMP_TAG
  [600, P1_U16],                                                      // JUMP_TAG
  [178, { p: ['u8', 'keep', 'keep', 'drop'] }],                       // DO_CHANGE_SPEED
  [179, P1_U16],                                                      // DO_SET_HOME
  [201, P1_U16],                                                      // DO_SET_ROI
  [195, P1_U16],                                                      // DO_SET_ROI_LOCATION (4.6+)
  [197, P1_U16],                                                      // DO_SET_ROI_NONE (4.6+)
  [181, { p: ['u8', 'u8', 'drop', 'drop'] }],                         // DO_SET_RELAY
  [182, { p: ['u8', 'i16', 'keep', 'drop'] }],                        // DO_REPEAT_RELAY
  [183, { p: ['u8', 'u16', 'drop', 'drop'] }],                        // DO_SET_SERVO
  [184, { p: ['u8', 'u16', 'i16', 'keep'] }],                         // DO_REPEAT_SERVO
  [188, DROP4],                                                       // DO_RETURN_PATH_START (4.6+)
  [189, DROP4],                                                       // DO_LAND_START
  [191, DROP4],                                                       // DO_GO_AROUND
  [202, { p: ['u8', 'u16', 'u8', 'u16'], x: 'u8', y: 'u8', z: 'keep' }], // DO_DIGICAM_CONFIGURE
  [203, { p: ['u8', 'u8', 'i8', 'u8'], x: 'u8', y: 'u8' }],           // DO_DIGICAM_CONTROL
  [205, { p: ['keep', 'keep', 'keep', 'drop'] }],                     // DO_MOUNT_CONTROL (z back as 2 from 4.6)
  [206, { p: ['keep', 'drop', 'u8', 'drop'] }],                       // DO_SET_CAM_TRIGG_DIST
  [207, P1_U16],                                                      // DO_FENCE_ENABLE
  [208, P1_U16],                                                      // DO_PARACHUTE
  [210, P1_U16],                                                      // DO_INVERTED_FLIGHT
  [211, { p: ['u8', 'u8', 'drop', 'drop'] }],                         // DO_GRIPPER
  [3000, { p: ['u8', 'drop', 'drop', 'drop'] }],                      // DO_VTOL_TRANSITION
  [218, { p: ['u16', 'u8', 'drop', 'drop'] }],                        // DO_AUX_FUNCTION
  [42600, { p: ['u8', 'u8', 'keep', 'keep'] }],                       // DO_WINCH
  [223, { p: ['flag', 'flag', 'cmU16', 'bit0'] }],                    // DO_ENGINE_CONTROL
  [1000, { p: ['i8', 'i16', 'i8', 'i8'], x: 'u8', z: 'u8' }],         // DO_GIMBAL_MANAGER_PITCHYAW
  [2000, { p: ['u8', 'keep', 'u16', 'u16'] }],                        // IMAGE_START_CAPTURE
  [222, { p: ['u16', 'keep', 'keep', 'keep'] }],                      // DO_GUIDED_LIMITS
]);

const f32 = Math.fround;
const F32_001 = f32(0.01);
const FLT_EPSILON = 2 ** -23;

/** Firmware arithmetic: `alt_cm = z * 100.0f` truncated into an int, back `alt_cm * 0.01f`. */
const fwToCm = (m: number): number => Math.trunc(f32(f32(m) * 100));
const fwFromCm = (cm: number): number => f32(f32(cm) * F32_001);

/** The centimetres a value stands for. A value that came back from the FC (its float32 is exactly
 *  `cm * 0.01f`) maps to that cm: the firmware's truncation of it can lose another centimetre. */
function intendedCm(m: number): number {
  if (!Number.isFinite(m)) return 0;
  const v = f32(m);
  const k0 = Math.round(m * 100);
  for (const k of [k0, k0 - 1, k0 + 1]) if (fwFromCm(k) === v) return k;
  const t = m * 100;
  const r = Math.round(t);
  return Math.abs(t - r) <= Math.max(1e-6, Math.abs(t) * 2 ** -22) ? r : Math.trunc(t);
}

const scratch = new DataView(new ArrayBuffer(4));
function nextF32AwayFromZero(v: number): number {
  if (v === 0) return 0;
  scratch.setFloat32(0, v);
  scratch.setUint32(0, scratch.getUint32(0) + 1);
  return scratch.getFloat32(0);
}

/** The float the firmware truncates to exactly `cm` (plain `cm / 100` often lands one below). */
function wireCm(cm: number): number {
  let w = fwFromCm(cm);
  for (let i = 0; i < 4 && Math.abs(fwToCm(w)) < Math.abs(cm); i++) w = nextF32AwayFromZero(w);
  return w;
}

const RANGE = {
  u8: [0, 255], u16: [0, 65535], u32: [0, 4294967295], i8: [-128, 127], i16: [-32768, 32767],
} as const;

function castInt(v: number, type: keyof typeof RANGE): number {
  const t = Math.trunc(f32(v));
  if (!Number.isFinite(t)) return 0;
  const [lo, hi] = RANGE[type];
  return Math.min(hi, Math.max(lo, t)) || 0;
}

const isNegative = (v: number): boolean => f32(v) <= -FLT_EPSILON;

function storeParam(rule: ParamRule, raw: number, wire: boolean): number {
  const v = Number.isFinite(raw) ? f32(raw) : 0;
  switch (rule) {
    case 'keep': return v;
    case 'drop': return 0;
    case 'u8': case 'u16': case 'i8': case 'i16': return castInt(v, rule);
    case 'sign': return v < 0 ? -1 : 1;
    case 'signEps': return isNegative(v) ? -1 : 1;
    case 'flag': return v > 0 ? 1 : 0;
    case 'bit0': return castInt(v, 'u32') % 2;
    case 'absU16Sign': { const u = castInt(Math.abs(v), 'u16'); return v < 0 ? -u : u; }
    case 'absU16SignEps': { const u = castInt(Math.abs(v), 'u16'); return isNegative(v) ? -u : u; }
    case 'cmU16': {
      const cm = Math.min(65535, Math.max(0, intendedCm(v)));
      return wire ? wireCm(cm) : cm / 100;
    }
    case 'turns': {
      const frac = v > 0 && v < 1;
      const low = castInt(Math.min(255, frac ? v * 256 : v), 'u16');
      return frac ? low / 256 : low;
    }
    case 'turnsRadius': {
      const abs = Math.abs(v);
      const scaled = abs > 255;
      const r = scaled ? Math.trunc(Math.min(255, abs * 0.1)) : Math.trunc(abs);
      return (v < 0 ? -r : r) * (scaled ? 10 : 1);
    }
  }
}

function storeXy(rule: XyRule | undefined, v: number): number {
  if (rule === 'keep') return v;
  if (rule === 'u8') return ((Math.trunc(v) % 256) + 256) % 256;
  return 0;
}

/** WAYPOINT's layout follows the firmware build: ArduPlane (also QuadPlane) or the others. */
function layoutOf(cls: string | null | undefined): 'plane' | 'other' | null {
  if (cls === 'plane' || cls === 'quadplane') return 'plane';
  if (cls === 'copter' || cls === 'rover' || cls === 'boat' || cls === 'sub') return 'other';
  return null;
}

/** Unknown class: a param the layouts treat differently is kept as it is. */
function resolveRule(entry: Entry, cls: string | null | undefined): StoredRule {
  if (!('plane' in entry)) return entry;
  const layout = layoutOf(cls);
  if (layout) return entry[layout];
  const { plane, other } = entry;
  return { p: plane.p.map((r, i) => (r === other.p[i] ? r : 'keep')) as StoredRule['p'] };
}

function storedFrame(frame: number): MavFrame {
  if (frame === 0 || frame === 2 || frame === 5) return 0;
  if (frame === 3 || frame === 6) return 3;
  if (frame === 10 || frame === 11) return 10;
  return frame as MavFrame; // the FC refuses the upload
}

function storeItem(w: ArduWaypoint, cls: string | null | undefined, wire: boolean): ArduWaypoint {
  // A legacy id is the command it stands for: the FC returns that one.
  const command = wireCommandId(w.command);
  const located = LOCATED.has(command);
  const entry = TABLE.get(command);
  const rule = entry ? resolveRule(entry, cls) : null;
  const p = [w.param1, w.param2, w.param3, w.param4].map((v, i) =>
    rule ? storeParam(rule.p[i], v, wire) : storeParam('keep', v, wire));
  let lat = w.lat, lon = w.lon, alt = w.alt;
  if (located) {
    const cm = intendedCm(alt);
    alt = wire ? wireCm(cm) : cm / 100;
  } else if (rule) {
    lat = storeXy(rule.x, lat);
    lon = storeXy(rule.y, lon);
    alt = rule.z === 'keep' ? f32(alt) : rule.z === 'u8' ? castInt(alt, 'u8') : 0;
  } else {
    alt = Number.isFinite(alt) ? f32(alt) : 0;
  }
  return {
    command,
    // Unlisted commands keep their frame on the wire: a newer firmware may store a location there.
    frame: located ? storedFrame(w.frame) : wire && !entry ? w.frame : 0,
    param1: p[0], param2: p[1], param3: p[2], param4: p[3],
    lat, lon, alt,
    autocontinue: true,
  };
}

/** The mission as the FC returns it after an upload. Idempotent. A class it does not know (null) applies
 *  only the rules every vehicle type shares. A command the table does not list keeps its params. */
export function arduStoredForm(wps: readonly ArduWaypoint[], cls: string | null | undefined): ArduWaypoint[] {
  return wps.map((w) => storeItem(w, cls, false));
}

/** The stored form for the wire: centimetre values are sent as the float the firmware truncates to
 *  exactly that centimetre, so the FC holds what `arduStoredForm` describes. */
export function arduUploadForm(wps: readonly ArduWaypoint[], cls: string | null | undefined): ArduWaypoint[] {
  return wps.map((w) => storeItem(w, cls, true));
}

/** PX4 answers a frame with its INT twin (3 comes back as 6): one frame for the identity. */
const PX4_FRAME_OF_TWIN: Readonly<Record<number, MavFrame>> = { 5: 0, 6: 3, 11: 10 };

/** PX4 keeps a position item as fields and rebuilds its params on a download (`mavlink_mission.cpp`):
 *  per param `k` kept, `f` 1 if > 0, `y` a yaw, `0` dropped. Up to 1.16 LAND drops param1 as well.
 *  An item in MAV_FRAME_MISSION keeps all four. */
const PX4_POSITION_PARAMS: Readonly<Record<number, string>> = {
  16: 'kk0y', 17: '00ky', 19: 'kfkf', 21: 'kk0y', 22: '000y', 31: 'fk0f', 84: '000y', 85: '000y', 195: '0000',
};

/** PX4 never keeps param `n` (1-4) of this command: the upload zeroes it, the editor does not offer it. */
export function px4DropsParam(command: number, n: number): boolean {
  return PX4_POSITION_PARAMS[wireCommandId(command)]?.[n - 1] === '0';
}

const f32OrZero = (v: number): number => {
  const r = f32(v);
  return Number.isFinite(r) ? r : 0;
};

/** PX4 stores a yaw in radians, wrapped to one turn: compared to 0.01 degrees, 360 is 0. */
function px4Yaw(deg: number): number {
  const r = Math.round((((deg % 360) + 360) % 360) * 100) / 100;
  return r >= 360 ? 0 : r;
}

function px4Param(rule: string | undefined, value: number): number {
  const v = f32OrZero(value);
  if (rule === undefined || rule === 'k') return v;
  if (rule === 'f') return v > 0 ? 1 : 0;
  return rule === 'y' ? px4Yaw(v) : 0;
}

/** What a MISSION upload sends to PX4: its frames, and 0 in the params PX4 never keeps. PX4 1.18 refuses
 *  the upload for a value there (MAV_MISSION_INVALID_PARAMn), older versions drop it. */
export function px4UploadForm(wps: readonly ArduWaypoint[]): ArduWaypoint[] {
  return px4FramesForUpload(wps).map((w) => {
    if (!PX4_POSITION_PARAMS[w.command]) return w;
    const kept = (n: number, v: number) => (px4DropsParam(w.command, n) ? 0 : v);
    return {
      ...w,
      param1: kept(1, w.param1),
      param2: kept(2, w.param2),
      param3: kept(3, w.param3),
      param4: kept(4, w.param4),
    };
  });
}

/** A mission as PX4 returns it: the frames an upload sends with the INT twins folded, the params PX4
 *  keeps, values as the 32-bit floats of the wire. Without a position frame x / y are floats in PX4 too:
 *  a coordinate there comes back rounded. Idempotent. */
export function px4StoredForm(wps: readonly ArduWaypoint[]): ArduWaypoint[] {
  return px4FramesForUpload(wps).map((w) => {
    const rules = PX4_POSITION_PARAMS[w.command];
    const noPosition = w.frame === MAV_FRAME_MISSION;
    return {
      ...w,
      lat: noPosition ? f32OrZero(w.lat) : w.lat,
      lon: noPosition ? f32OrZero(w.lon) : w.lon,
      frame: PX4_FRAME_OF_TWIN[w.frame] ?? w.frame,
      param1: px4Param(rules?.[0], w.param1),
      param2: px4Param(rules?.[1], w.param2),
      param3: px4Param(rules?.[2], w.param3),
      param4: px4Param(rules?.[3], w.param4),
      alt: f32OrZero(w.alt),
    };
  });
}

/** Item text over the planner's values: the hash library rows carry until `rehashLibraryMissions`
 *  converts them. */
export function arduPlannerKey(wps: readonly ArduWaypoint[]): string {
  return JSON.stringify(
    wps.map((w) => [w.command, w.frame, w.param1, w.param2, w.param3, w.param4, w.lat, w.lon, w.alt]),
  );
}

/** The PX4 identity before it carried its system: library rows written by that rule are re-hashed. */
export function px4BareKey(wps: readonly ArduWaypoint[]): string {
  return arduPlannerKey(px4StoredForm(wps));
}

/** The library identity of a MAVLink mission: what the firmware returns of it. A PX4 mission carries its
 *  system: a plain mission has the same stored form under both rules and the library's hash is unique. Unresolved
 *  AGL items are named, or an AGL item would equal a TRN one (the content hash resolves them first). */
export function arduMissionKey(wps: readonly ArduWaypoint[], format: string, cls: string | null | undefined): string {
  const key = format === 'px4' ? `px4:${px4BareKey(wps)}` : arduPlannerKey(arduStoredForm(wps, cls));
  const agl = arduAglIndices(wps);
  return agl.length > 0 ? `${key}|agl:${JSON.stringify(agl)}` : key;
}
