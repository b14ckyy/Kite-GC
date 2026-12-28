// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

/** Flight-mode output registry — the single presentation source for the unified flight-mode model
 *  (docs/active/FLIGHT_MODE_UNIFIED.md): canonical id (from the backend adapters) → display label + semantic
 *  category (the shared colour axis). Mode names stay English (pilot terminology). */

/** Canonical, protocol-agnostic flight mode (mirrors the backend struct). */
export interface FlightModeState {
  primary: string;
  modifiers: string[];
}

export type ModeCategory =
  | 'manual' | 'acro' | 'stabilized' | 'althold' | 'poshold' | 'cruise'
  | 'mission' | 'guided' | 'rth' | 'launch' | 'land' | 'failsafe' | 'autotune' | 'other';

/** Category → colour (the only place flight-mode colours are defined). */
export const CATEGORY_COLOR: Record<ModeCategory, string> = {
  manual:     '#808080',
  acro:       '#c0c0c0',
  stabilized: '#59aa29',
  althold:    '#e8c820',
  poshold:    '#1abc9c',
  cruise:     '#ff8c00',
  mission:    '#37a8db',
  guided:     '#2980b9',
  rth:        '#9b59b6',
  launch:     '#e91e9c',
  land:       '#e67e22',
  failsafe:   '#e60000',
  autotune:   '#e8c820',
  other:      '#808080',
};

interface ModeDef {
  label: string;          // exact mode name (primary badge)
  category: ModeCategory; // shared semantic bucket (colour)
  short?: string;         // compact label for modifier chips (INAV stacking)
}

/** Canonical id → definition; cross-protocol-identical modes (acro/manual/poshold/…) share one entry. */
export const MODE_REGISTRY: Record<string, ModeDef> = {
  // ── INAV primary ──
  failsafe_rth: { label: 'Failsafe RTH', category: 'failsafe' },
  failsafe:     { label: 'Failsafe',     category: 'failsafe' },
  mission:      { label: 'Mission',      category: 'mission' },
  rth:          { label: 'RTH',          category: 'rth' },
  launch:       { label: 'Launch',       category: 'launch' },
  poshold:      { label: 'PosHold',      category: 'poshold' },
  cruise:       { label: 'Cruise',       category: 'cruise' },
  angle:        { label: 'Angle',        category: 'stabilized' },
  horizon:      { label: 'Horizon',      category: 'stabilized' },
  anglehold:    { label: 'AngleHold',    category: 'stabilized' },
  turtle:       { label: 'Turtle',       category: 'other' },
  manual:       { label: 'Manual',       category: 'manual' },
  acro:         { label: 'Acro',         category: 'acro' },
  // INAV over MAVLink, where the heartbeat shares one number. Multirotor: also course hold / cruise, rarely flown.
  angle_horizon:     { label: 'Angle / Horizon', category: 'stabilized' },
  // Fixed wing: also AngleHold, the rare member.
  horizon_anglehold: { label: 'Horizon',         category: 'stabilized' },

  // ── INAV modifiers (chips) ──
  althold:      { label: 'AltHold',  category: 'althold',  short: 'ALT' },
  headinghold:  { label: 'Heading',  category: 'other',    short: 'HDG' },
  headfree:     { label: 'HeadFree', category: 'other',    short: 'HFREE' },
  soaring:      { label: 'Soaring',  category: 'other',    short: 'SOAR' },
  autotune:     { label: 'AutoTune', category: 'autotune', short: 'TUNE' },
  flaperon:     { label: 'Flaperon', category: 'other',    short: 'FLAP' },
  autoland:     { label: 'Autoland', category: 'land',     short: 'LAND' },

  // ── ArduPilot (Plane + Copter, Rover + Sub below; shared ids reuse the entries above) ──
  ardu_auto:    { label: 'Auto',        category: 'mission' },
  rtl:          { label: 'RTL',         category: 'rth' },
  guided:       { label: 'Guided',      category: 'guided' },
  guided_nogps: { label: 'Guided NoGPS', category: 'guided' },
  loiter:       { label: 'Loiter',      category: 'poshold' },
  circle:       { label: 'Circle',      category: 'cruise' },
  land:         { label: 'Land',        category: 'land' },
  stabilize:    { label: 'Stabilize',   category: 'stabilized' },
  training:     { label: 'Training',    category: 'stabilized' },
  fbwa:         { label: 'FBW-A',       category: 'stabilized' },
  fbwb:         { label: 'FBW-B',       category: 'althold' },
  takeoff:      { label: 'Takeoff',     category: 'launch' },
  avoid_adsb:   { label: 'Avoid ADSB',  category: 'failsafe' },
  drift:        { label: 'Drift',       category: 'other' },
  sport:        { label: 'Sport',       category: 'stabilized' },
  flip:         { label: 'Flip',        category: 'acro' },
  brake:        { label: 'Brake',       category: 'other' },
  throw:        { label: 'Throw',       category: 'launch' },
  smartrtl:     { label: 'SmartRTL',    category: 'rth' },
  flowhold:     { label: 'FlowHold',    category: 'poshold' },
  follow:       { label: 'Follow',      category: 'guided' },
  zigzag:       { label: 'ZigZag',      category: 'mission' },
  systemid:     { label: 'SystemID',    category: 'other' },
  autorotate:   { label: 'Autorotate',  category: 'failsafe' },
  autortl:      { label: 'AutoRTL',     category: 'rth' },
  qstabilize:   { label: 'QStabilize',  category: 'stabilized' },
  qhover:       { label: 'QHover',      category: 'althold' },
  qloiter:      { label: 'QLoiter',     category: 'poshold' },
  qland:        { label: 'QLand',       category: 'land' },
  qrtl:         { label: 'QRTL',        category: 'rth' },
  qautotune:    { label: 'QAutoTune',   category: 'autotune' },
  qacro:        { label: 'QAcro',       category: 'acro' },
  thermal:      { label: 'Thermal',     category: 'other' },
  loiter_qland: { label: 'Loiter QLand', category: 'land' },
  initialising: { label: 'Initialising', category: 'other' },

  // ── ArduRover / Boat ──
  rover_hold:   { label: 'Hold',        category: 'poshold' },
  steering:     { label: 'Steering',    category: 'stabilized' },
  simple:       { label: 'Simple',      category: 'stabilized' },
  dock:         { label: 'Dock',        category: 'land' },

  // ── ArduSub ──
  depth_hold:   { label: 'Depth Hold',  category: 'althold' },
  surface:      { label: 'Surface',     category: 'land' },
  surftrak:     { label: 'Surftrak',    category: 'althold' },
  motor_detect: { label: 'Motor Detection', category: 'other' },

  // ── PX4 (main + sub mode; shared manual/acro/mission/land/takeoff reuse the entries above) ──
  px4_altitude:     { label: 'Altitude',       category: 'althold' },
  px4_position:     { label: 'Position',       category: 'poshold' },
  px4_orbit:        { label: 'Orbit',          category: 'cruise' },
  px4_offboard:     { label: 'Offboard',       category: 'guided' },
  px4_stabilized:   { label: 'Stabilized',     category: 'stabilized' },
  px4_rattitude:    { label: 'Rattitude',      category: 'acro' },
  px4_return:       { label: 'Return',         category: 'rth' },
  px4_hold:         { label: 'Hold',           category: 'poshold' },
  px4_ready:        { label: 'Ready',          category: 'other' },
  px4_follow_me:    { label: 'Follow Me',      category: 'guided' },
  px4_precland:     { label: 'Precision Land', category: 'land' },
  px4_vtol_takeoff: { label: 'VTOL Takeoff',   category: 'launch' },
  px4_termination:  { label: 'Termination',    category: 'failsafe' },
};

// Shown when no FC is connected (empty primary id). Kept short so the badge stays inside the
// widget bounds (the full "Unknown" overflowed the fixed-size card).
const UNKNOWN: ModeDef = { label: 'N/A', category: 'other' };

function def(id: string | null | undefined): ModeDef {
  if (!id) return UNKNOWN;
  return MODE_REGISTRY[id] ?? { label: id, category: 'other' };
}

/** The canonical modes in which the FC's position target is the guided ("Fly Here") point — the modes
 *  the live Guided toggle stands for (`MavMode.guided`). In any other mode the same record field holds
 *  the mission item or home. */
const GUIDED_TARGET_MODES = new Set(['guided', 'px4_hold']);

/** The guided target a recorded sample shows, or null. */
export function guidedTargetOf(r: { mode_primary: string | null; target_lat: number | null; target_lon: number | null }): { lat: number; lon: number } | null {
  if (r.target_lat == null || r.target_lon == null || !GUIDED_TARGET_MODES.has(r.mode_primary ?? '')) return null;
  return { lat: r.target_lat, lon: r.target_lon };
}

/** Display label for a canonical mode id (primary badge). */
export function modeLabel(id: string | null | undefined): string {
  return def(id).label;
}

/** Compact label for a modifier chip (falls back to the full label). */
export function modeShort(id: string): string {
  const d = def(id);
  return d.short ?? d.label;
}

/** Semantic category for a canonical mode id. */
export function modeCategory(id: string | null | undefined): ModeCategory {
  return def(id).category;
}

/** Colour for a canonical mode id (via its category). */
export function modeColor(id: string | null | undefined): string {
  return CATEGORY_COLOR[def(id).category];
}
