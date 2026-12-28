// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// Mission Planning Store
// Frontend state for INAV waypoint missions.
// Mirrors the Rust MissionStore, synced via Tauri invoke commands.

import { writable, derived, get } from 'svelte/store';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { connection } from './connection';
import { homePosition } from './home';
import { settings } from './settings';
import { frameMissionOnMap } from './mapCamera';

// ── Types (mirror Rust mission::types) ──────────────────────────────

export enum WpAction {
  Waypoint = 1,
  PosholdUnlim = 2,
  PosholdTime = 3,
  Rth = 4,
  SetPoi = 5,
  Jump = 6,
  SetHead = 7,
  Land = 8,
}

export const WP_ACTION_LABELS: Record<WpAction, string> = {
  [WpAction.Waypoint]: 'Waypoint',
  [WpAction.PosholdUnlim]: 'PosHold ∞',
  [WpAction.PosholdTime]: 'PosHold Time',
  [WpAction.Rth]: 'RTH',
  [WpAction.SetPoi]: 'Set POI',
  [WpAction.Jump]: 'Jump',
  [WpAction.SetHead]: 'Set Head',
  [WpAction.Land]: 'Land',
};

/** i18n translation keys for WP actions — use with $t() in .svelte files */
export const WP_ACTION_KEYS: Record<WpAction, string> = {
  [WpAction.Waypoint]: 'wpAction.waypoint',
  [WpAction.PosholdUnlim]: 'wpAction.posholdUnlim',
  [WpAction.PosholdTime]: 'wpAction.posholdTime',
  [WpAction.Rth]: 'wpAction.rth',
  [WpAction.SetPoi]: 'wpAction.setPoi',
  [WpAction.Jump]: 'wpAction.jump',
  [WpAction.SetHead]: 'wpAction.setHead',
  [WpAction.Land]: 'wpAction.land',
};

export const WP_FLAG_NORMAL = 0x00;
export const WP_FLAG_LAST = 0xa5;
export const WP_FLAG_FBH = 0x48;

/** INAV flies it over home whatever position it stores (flag 0x48, or lat / lon 0): the backend's rule for an
 *  AGL altitude there (`agl_over_home`), any located action. */
export function fliesOverHome(wp: Pick<Waypoint, 'flag' | 'lat' | 'lon'>): boolean {
  return wp.flag === WP_FLAG_FBH || (wp.lat === 0 && wp.lon === 0);
}

/** Altitude reference mode (GCS-side). INAV only knows REL/AMSL; AGL is a
 *  planning-only mode resolved to AMSL on export. */
export const ALT_MODE_REL = 0;
export const ALT_MODE_AMSL = 1;
export const ALT_MODE_AGL = 2;

export interface Waypoint {
  number: number;
  action: WpAction;
  lat: number;
  lon: number;
  altitude: number;
  p1: number;
  p2: number;
  p3: number;
  flag: number;
  /** 0=REL, 1=AMSL, 2=AGL. For REL/AMSL mirrors p3 bit0. */
  alt_mode?: number;
}

export interface MissionInfo {
  max_waypoints: number;
  is_valid: boolean;
  wp_count: number;
}

export interface Mission {
  waypoints: Waypoint[];
  info: MissionInfo;
  dirty: boolean;
  /** Planned home/launch point from the .mission <mwp> meta (lat/lon degrees). */
  home?: { lat: number; lon: number };
}

// ── Helpers ─────────────────────────────────────────────────────────

/** Whether a WP action has a geographic position */
export function hasLocation(action: WpAction): boolean {
  return [WpAction.Waypoint, WpAction.PosholdUnlim, WpAction.PosholdTime, WpAction.SetPoi, WpAction.Land].includes(action);
}

/** Whether a WP action is a modifier (no position) */
export function isModifier(action: WpAction): boolean {
  return [WpAction.Jump, WpAction.Rth, WpAction.SetHead].includes(action);
}

/** Convert lat/lon * 1e7 integer to degrees */
export function toDeg(val: number): number {
  return val / 1e7;
}

/** Convert degrees to lat/lon * 1e7 integer */
export function fromDeg(deg: number): number {
  return Math.round(deg * 1e7);
}

/** Altitude from cm to metres */
export function altToM(cm: number): number {
  return cm / 100;
}

/** Altitude from metres to cm */
export function altFromM(m: number): number {
  return Math.round(m * 100);
}

// ── Store ───────────────────────────────────────────────────────────

function createEmptyMission(): Mission {
  return {
    waypoints: [],
    info: { max_waypoints: 0, is_valid: false, wp_count: 0 },
    dirty: false,
  };
}

export const mission = writable<Mission>(createEmptyMission());

/** DB id of the currently loaded/imported library mission (null = fresh / never saved).
 *  Set on DB-load, and on import when the content hash matches an existing row; drives the
 *  NEW vs OVERWRITE decision on save, and is the link target for arm-time recording saves.
 *  See docs/archive/MISSION_LIBRARY_AND_DB.md. */
export const loadedMissionId = writable<number | null>(null);

/** Geo-waypoints only (for map markers) */
export const geoWaypoints = derived(mission, ($m) =>
  $m.waypoints.filter((wp) => hasLocation(wp.action))
);

/** Primary selected waypoint index (-1 = none / multi-select). Drives the
 *  single-WP editor (panel detail + map bubble). */
export const selectedWpIndex = writable<number>(-1);

/** Multi-selection of waypoint indices (edit-mode multi-select / batch ops).
 *  The primary (`selectedWpIndex`) is the sole member when size === 1, else -1.
 *  Insertion order is pick order: the last member is the waypoint picked last (batch editor anchor). */
export const selectedWpIndices = writable<Set<number>>(new Set());

/** Raised by the waypoint table before it extends a multi-selection; the map layer consumes it and pans
 *  to the last pick (map picks never pan). */
export const wpListPick = { pending: false };

function syncPrimary(s: Set<number>): void {
  selectedWpIndex.set(s.size === 1 ? (s.values().next().value as number) : -1);
}

/** Replace the selection with a single WP (also the editor primary). */
export function selectWpSingle(i: number): void {
  selectedWpIndices.set(new Set([i]));
  selectedWpIndex.set(i);
}

/** Toggle a WP in/out of the multi-selection (Ctrl-click / circle tap / map tap). */
export function toggleWpSelection(i: number): void {
  selectedWpIndices.update((s) => {
    const n = new Set(s);
    if (n.has(i)) n.delete(i);
    else n.add(i);
    syncPrimary(n);
    return n;
  });
}

/** Select an inclusive index range (Shift-click), built from `a` so the clicked `b` comes last. */
export function selectWpRange(a: number, b: number): void {
  const dir = b >= a ? 1 : -1;
  const n = new Set<number>();
  for (let i = a; i !== b + dir; i += dir) n.add(i);
  selectedWpIndices.set(n);
  syncPrimary(n);
}

/** Clear the entire selection. */
export function clearWpSelection(): void {
  selectedWpIndices.set(new Set());
  selectedWpIndex.set(-1);
}

/** Batch-remove all selected waypoints (descending so indices stay valid). */
export async function removeSelectedWps(): Promise<void> {
  const ids = [...get(selectedWpIndices)].sort((a, b) => b - a);
  if (ids.length === 0) return;
  beginUndoGroup();
  try {
    for (const idx of ids) await missionRemoveWp(idx);
  } finally {
    endUndoGroup();
  }
  clearWpSelection();
}

/** Edit mode toggle */
export const editMode = writable<boolean>(false);

/** Whether the app is in blackbox-replay mode (mirrors +page `showPlayer`).
 *  In replay the mission visibility follows `showMission`; outside replay
 *  (planning / live) a loaded mission is always shown. */
export const replayActive = writable<boolean>(false);

/** Replay-only toggle for showing the loaded mission on the maps (2D + 3D).
 *  Only consulted while `replayActive`; default on. */
export const showMission = writable<boolean>(true);

/** Planning-time launch/home reference point (GCS-side). Used as the base
 *  altitude for REL↔AGL conversions and terrain clearance of REL missions.
 *  Auto-placed when entering edit mode; user-movable. null = not set. */
export interface LaunchPoint { lat: number; lng: number; }
export const launchPoint = writable<LaunchPoint | null>(null);

// ── Multi-Mission Management ────────────────────────────────────────
// INAV multi-mission: up to 9 missions stored as sequential WP list on FC,
// each terminated by flag 0xa5. Max 120 WPs total across all missions.

export const MAX_MISSIONS = 9;
export const MAX_WAYPOINTS_TOTAL = 120;

/** 1-based active mission index */
export const activeMissionIndex = writable<number>(1);

/** Number of mission slots currently in use (starts at 1) */
export const missionCount = writable<number>(1);

/** View mode: the selected waypoint whose editor the panel's pencil opened, else null. */
export const tempEditWp = writable<number | null>(null);
selectedWpIndex.subscribe((i) => { if (get(tempEditWp) !== i) tempEditWp.set(null); });
editMode.subscribe((on) => { if (on) tempEditWp.set(null); });
activeMissionIndex.subscribe(() => tempEditWp.set(null));

/** Cached WP arrays for non-active mission slots (1-based index → waypoints) */
const missionSlots: Map<number, Waypoint[]> = new Map();

// ── Mission provenance flags (FC / FILE / DB) ───────────────────────
// A flag is "valid" while the active mission's content still matches the snapshot
// captured at its sync event — so any edit invalidates the flags and Undo back to a
// synced state restores them, with no per-mutation bookkeeping.
// See docs/active/MISSION_TRACKING_AND_PROVENANCE.md.

export type MissionFlag = 'fc' | 'file' | 'db';

/** Stable content hash of a waypoint list (the WP `number` is positional → excluded).
 *  Exported so the mission library can derive the same identity (SHA-256 of this) — keeping
 *  the DB's `content_hash` consistent with provenance. See helpers/missionLibrary.ts. */
export function hashWaypoints(wps: Waypoint[]): string {
  return JSON.stringify(
    wps.map((w) => [w.action, w.lat, w.lon, w.altitude, w.p1, w.p2, w.p3, w.flag, w.alt_mode ?? 0]),
  );
}

/** Per-slot sync snapshots: slot index → { flag → content hash at sync time }. */
const syncRefs: Map<number, Partial<Record<MissionFlag, string>>> = new Map();
const provVersion = writable(0);
const bumpProv = () => provVersion.update((n) => n + 1);

/** Record the active mission as synced via `flag` (captures current content). For FC it
 *  also clears FC on every other slot — the FC then holds only this mission. */
export function markMissionSynced(flag: MissionFlag): void {
  const idx = get(activeMissionIndex);
  const h = hashWaypoints(get(mission).waypoints);
  if (flag === 'fc') {
    for (const [slot, refs] of syncRefs) if (slot !== idx) delete refs.fc;
  }
  const refs = syncRefs.get(idx) ?? {};
  refs[flag] = h;
  syncRefs.set(idx, refs);
  bumpProv();
}

/** Mark EVERY mission slot as synced via `flag` — a multi-mission transfer or a library set covers all
 *  slots at once (unlike `markMissionSynced`, which marks the active one and, for FC, clears the rest). */
export function markAllMissionsSynced(flag: MissionFlag): void {
  const activeIdx = get(activeMissionIndex);
  const count = get(missionCount);
  for (let i = 1; i <= count; i++) {
    const wps = i === activeIdx ? get(mission).waypoints : (missionSlots.get(i) ?? []);
    const refs = syncRefs.get(i) ?? {};
    refs[flag] = hashWaypoints(wps);
    syncRefs.set(i, refs);
  }
  bumpProv();
}

/** Drop the FC flag from all slots: the FC's mission is unknown (link gone, upload broken off). */
export function clearFcFlags(): void {
  for (const refs of syncRefs.values()) delete refs.fc;
  bumpProv();
}

export interface MissionFlags { fc: boolean; file: boolean; db: boolean; }

/** Live provenance flags for the *active* mission (content-compared to the snapshots). */
export const missionFlags = derived(
  [mission, activeMissionIndex, provVersion],
  ([$m, $idx]): MissionFlags => {
    const refs = syncRefs.get($idx);
    if (!refs || $m.waypoints.length === 0) return { fc: false, file: false, db: false };
    const h = hashWaypoints($m.waypoints);
    return { fc: refs.fc === h, file: refs.file === h, db: refs.db === h };
  },
);

/** "Modified" = the mission has content but matches none of its sync snapshots (unsaved
 *  relative to FC/FILE/DB). Content-based, so it clears again on Undo — unlike the old
 *  backend `dirty` flag, which stayed set after an edit+undo. */
export const missionModified = derived([mission, missionFlags], ([$m, $f]) =>
  $m.waypoints.length > 0 && !$f.fc && !$f.file && !$f.db,
);

// The FC flag is only valid while connected — drop it on any disconnect.
let prevConnStatus = 'disconnected';
connection.subscribe((c) => {
  if (prevConnStatus === 'connected' && c.status !== 'connected') clearFcFlags();
  prevConnStatus = c.status;
});

/** Total WP count across all missions */
export const totalWpCount = derived([mission, missionCount], ([$m, $count]) => {
  let total = $m.waypoints.length;
  for (const [idx, wps] of missionSlots) {
    if (idx !== get(activeMissionIndex)) {
      total += wps.length;
    }
  }
  return total;
});

/** Save current mission WPs to the slot cache */
function saveCurrentToSlot() {
  const idx = get(activeMissionIndex);
  const m = get(mission);
  missionSlots.set(idx, [...m.waypoints]);
}

/** Number and end flag as `Mission::renumber` sets them — a slot is only cached here, and a waypoint moved
 *  in from another mission brings its own. */
export function normalizeSlot(wps: Waypoint[]): Waypoint[] {
  const last = wps.length - 1;
  return wps.map((w, i) => ({
    ...w,
    number: i + 1,
    flag: i === last
      ? (w.flag === WP_FLAG_FBH ? WP_FLAG_FBH : WP_FLAG_LAST)
      : (w.flag === WP_FLAG_LAST ? WP_FLAG_NORMAL : w.flag),
  }));
}

/** Sent whole via `mission_set`: a `mission_add_wp` rebuild drops the flag (fly-by-home) and the altitude
 *  mode (AGL). */
async function loadSlot(idx: number): Promise<void> {
  const waypoints = normalizeSlot(missionSlots.get(idx) ?? []);
  mission.set(await invoke<Mission>('mission_set', { waypoints }));
}

export async function switchMission(newIdx: number): Promise<void> {
  const currentIdx = get(activeMissionIndex);
  if (newIdx === currentIdx) return;

  saveCurrentToSlot();
  await loadSlot(newIdx);
  activeMissionIndex.set(newIdx);
  clearWpSelection();
  frameMissionOnMap(); // switching the active multi-mission reframes the map (free pan only)
}

/** Add a new mission tab. Returns new mission index, or -1 if at limit. */
export function addMission(): number {
  const count = get(missionCount);
  if (count >= MAX_MISSIONS) return -1;
  pushUndo();
  const newIdx = count + 1;
  missionSlots.set(newIdx, []);
  missionCount.set(newIdx);
  return newIdx;
}

/** Returns the new active index. */
export async function removeMission(idx: number): Promise<number> {
  const count = get(missionCount);
  beginUndoGroup();
  try {
  if (count <= 1) {
    await missionClear();
    return 1;
  }

  const currentIdx = get(activeMissionIndex);

  if (idx !== currentIdx) {
    saveCurrentToSlot();
  }

  missionSlots.delete(idx);
  for (let i = idx; i < count; i++) {
    const wps = missionSlots.get(i + 1);
    if (wps) {
      missionSlots.set(i, wps);
      missionSlots.delete(i + 1);
    }
  }

  // The sync snapshots are per slot: they move with their mission, or its badges are lost.
  for (let i = idx; i < count; i++) {
    const refs = syncRefs.get(i + 1);
    if (refs) syncRefs.set(i, refs);
    else syncRefs.delete(i);
  }
  syncRefs.delete(count);
  bumpProv();

  const newCount = count - 1;
  missionCount.set(newCount);

  let newActive: number;
  if (idx === currentIdx) {
    newActive = Math.min(idx, newCount);
  } else if (currentIdx > idx) {
    newActive = currentIdx - 1;
  } else {
    newActive = currentIdx;
  }

  await loadSlot(newActive);
  activeMissionIndex.set(newActive);
  clearWpSelection();
  return newActive;
  } finally {
    endUndoGroup();
  }
}

/** Get total WP count across all missions (synchronous) */
export function getTotalWpCount(): number {
  let total = get(mission).waypoints.length;
  const currentIdx = get(activeMissionIndex);
  for (const [idx, wps] of missionSlots) {
    if (idx !== currentIdx) {
      total += wps.length;
    }
  }
  return total;
}

/** The waypoints of slot `i` (the active slot is read live, not from the cache). */
function slotWaypoints(i: number): Waypoint[] {
  return i === get(activeMissionIndex) ? get(mission).waypoints : (missionSlots.get(i) ?? []);
}

export function allMissionWaypoints(): Waypoint[][] {
  const out: Waypoint[][] = [];
  for (let i = 1; i <= get(missionCount); i++) out.push(slotWaypoints(i));
  return out;
}

/** A JUMP the flight controller would refuse to arm with. `wpNumber` and `markerNumber` are 1-based list positions. */
export interface JumpError {
  mission: number;
  wpNumber: number;
  /** List position of the waypoint the jump hangs on; 0 when no waypoint precedes it. */
  markerNumber: number;
  /** The number the planner shows for that waypoint. */
  shown: number;
  kind: 'target' | 'self';
}

/** INAV's arming check for jumps: the target must exist and be a WAYPOINT, HOLD_TIME or LAND, it may not
 *  be the list entry right before or after the jump (`self`), and a jump cannot open the mission. */
function jumpErrorsIn(wps: Waypoint[], missionNumber: number): JumpError[] {
  const out: JumpError[] = [];
  let shown = 0;
  let parent = -1;
  let parentShown = 0;
  wps.forEach((w, j) => {
    if (!isModifier(w.action)) { shown++; parent = j; parentShown = shown; }
    if (w.action !== WpAction.Jump) return;
    const t = w.p1 - 1;
    const target = wps[t];
    const valid = !!target && [WpAction.Waypoint, WpAction.PosholdTime, WpAction.Land].includes(target.action);
    const kind = j === 0 || !valid ? 'target' : Math.abs(t - j) <= 1 ? 'self' : null;
    if (kind) out.push({ mission: missionNumber, wpNumber: j + 1, markerNumber: parent + 1, shown: parentShown || 1, kind });
  });
  return out;
}

export function allJumpErrors(): JumpError[] {
  return allMissionWaypoints().flatMap((wps, m) => jumpErrorsIn(wps, m + 1));
}

export function filledMissionCount(): number {
  let n = 0;
  for (let i = 1; i <= get(missionCount); i++) if (slotWaypoints(i).length > 0) n++;
  return n;
}

/** All filled slots as ONE list (library set / `.mission` form): each mission ends on 0xA5, the only
 *  boundary INAV knows. A final fly-by-home cannot keep 0x48 next to it and becomes lat/lon 0 (= home). */
export function combinedMissionWaypoints(): Waypoint[] {
  const out: Waypoint[] = [];
  for (let i = 1; i <= get(missionCount); i++) {
    const seg = slotWaypoints(i);
    seg.forEach((w, k) => {
      if (k < seg.length - 1) out.push({ ...w, flag: w.flag === WP_FLAG_LAST ? WP_FLAG_NORMAL : w.flag });
      else if (w.flag === WP_FLAG_FBH) out.push({ ...w, flag: WP_FLAG_LAST, lat: 0, lon: 0 });
      else out.push({ ...w, flag: WP_FLAG_LAST });
    });
  }
  out.forEach((w, k) => { w.number = k + 1; });
  return out;
}

export function missionSetSize(wps: Waypoint[]): number {
  return splitMultiMission(wps).length;
}

/** "Clear" at a system switch: every slot, the Rust store, selection, history and provenance; not undoable.
 *  The frontend is wiped before the first await. The launch point stays. */
export async function missionWipe(): Promise<void> {
  missionSlots.clear();
  missionCount.set(1);
  activeMissionIndex.set(1);
  mission.set(createEmptyMission());
  clearWpSelection();
  loadedMissionId.set(null);
  syncRefs.clear();
  bumpProv();
  clearUndoHistory();
  // Else the next `mission_add_wp` appends to the waypoints the backend still holds.
  await invoke('mission_clear');
}

// ── Undo / Redo ─────────────────────────────────────────────────────
// Snapshot-based history covering ALL missions (active + cached slots) so
// cross-mission edits like "Move to Mission N" are undoable. The launch point
// is intentionally excluded — it is not part of what gets uploaded to the FC.
//
// One snapshot = one user action. The primitive mutators (add/insert/remove/
// update/reorder/clear) record a step automatically via pushUndo(). Multi-step
// actions (batch edit/delete, move, pattern append, terrain correction) wrap
// their primitives in beginUndoGroup()/endUndoGroup() so the whole action
// collapses into a single undo step.

interface MissionSnapshot {
  activeIdx: number;
  count: number;
  /** 1-based mission index → deep-copied waypoints, for every slot in use */
  missions: Map<number, Waypoint[]>;
  /** The slots' sync snapshots — put back only when a restore changes the number of slots. */
  refs: Map<number, Partial<Record<MissionFlag, string>>>;
}

const UNDO_LIMIT = 50;
let undoStack: MissionSnapshot[] = [];
let redoStack: MissionSnapshot[] = [];
/** >0 while a group/restore is running — suppresses primitive auto-recording. */
let undoSuspend = 0;

/** Reactive flags for the toolbar buttons / shortcut availability. */
export const canUndo = writable<boolean>(false);
export const canRedo = writable<boolean>(false);
function refreshUndoFlags(): void {
  canUndo.set(undoStack.length > 0);
  canRedo.set(redoStack.length > 0);
}

function cloneWps(wps: Waypoint[]): Waypoint[] {
  return wps.map((w) => ({ ...w }));
}

/** Capture the full multi-mission state. The active mission is read live from
 *  the `mission` store; the rest come from the slot cache. */
function captureState(): MissionSnapshot {
  const activeIdx = get(activeMissionIndex);
  const count = get(missionCount);
  const missions = new Map<number, Waypoint[]>();
  for (let i = 1; i <= count; i++) {
    const wps = i === activeIdx ? get(mission).waypoints : (missionSlots.get(i) ?? []);
    missions.set(i, cloneWps(wps));
  }
  const refs = new Map([...syncRefs].map(([slot, r]) => [slot, { ...r }]));
  return { activeIdx, count, missions, refs };
}

/** Restore a captured state to the slot cache + backend (active mission). */
async function restoreState(snap: MissionSnapshot): Promise<void> {
  undoSuspend++; // restoring must not record further steps
  try {
    // A tab added or removed shifted the slots: their sync snapshots go back with them. A plain edit
    // keeps the current ones — a sync made since the snapshot still holds.
    if (snap.count !== get(missionCount)) {
      syncRefs.clear();
      // Not `fc`: what the FC holds may have changed since (upload, disconnect), and that flag is trusted.
      for (const [slot, { fc: _fc, ...r }] of snap.refs) syncRefs.set(slot, r);
      bumpProv();
    }
    missionSlots.clear();
    for (const [i, wps] of snap.missions) missionSlots.set(i, cloneWps(wps));
    missionCount.set(snap.count);
    activeMissionIndex.set(snap.activeIdx);
    const activeWps = snap.missions.get(snap.activeIdx) ?? [];
    await missionSetWaypoints(cloneWps(activeWps));
    clearWpSelection();
  } finally {
    undoSuspend--;
  }
}

/** Push the CURRENT state onto the undo stack (call BEFORE a mutation). No-op
 *  while a group/restore is in progress. Clears the redo stack. */
export function pushUndo(): void {
  if (undoSuspend > 0) return;
  undoStack.push(captureState());
  if (undoStack.length > UNDO_LIMIT) undoStack.shift();
  redoStack = [];
  refreshUndoFlags();
}

/** Begin a grouped action: records one snapshot, then suspends primitive
 *  auto-recording so all inner mutations collapse into that single step. */
export function beginUndoGroup(): void {
  pushUndo();
  undoSuspend++;
}
/** End a grouped action (must be paired with beginUndoGroup). */
export function endUndoGroup(): void {
  if (undoSuspend > 0) undoSuspend--;
}

/** Undo the last recorded action. */
export async function undo(): Promise<void> {
  if (undoStack.length === 0) return;
  redoStack.push(captureState());
  const snap = undoStack.pop() as MissionSnapshot;
  await restoreState(snap);
  refreshUndoFlags();
}

/** Redo the last undone action. */
export async function redo(): Promise<void> {
  if (redoStack.length === 0) return;
  undoStack.push(captureState());
  const snap = redoStack.pop() as MissionSnapshot;
  await restoreState(snap);
  refreshUndoFlags();
}

/** Wipe the history (fresh baseline after a load/download/import). */
export function clearUndoHistory(): void {
  undoStack = [];
  redoStack = [];
  undoSuspend = 0;
  refreshUndoFlags();
}

// ── Backend Sync ────────────────────────────────────────────────────

/** Fetch current mission from backend */
export async function missionGet(): Promise<Mission> {
  const m = await invoke<Mission>('mission_get');
  mission.set(m);
  return m;
}

/** Replace ALL waypoints of the active mission in one backend call, preserving
 *  every field (including alt_mode). Used by undo/redo restore. */
export async function missionSetWaypoints(waypoints: Waypoint[]): Promise<Mission> {
  const m = await invoke<Mission>('mission_set', { waypoints });
  mission.set(m);
  return m;
}

/** Clear mission */
export async function missionClear(): Promise<void> {
  pushUndo();
  await invoke<Mission>('mission_clear');
  mission.set(createEmptyMission());
  clearWpSelection();
  loadedMissionId.set(null);
}

/** Add a waypoint */
export async function missionAddWp(
  action: WpAction,
  lat: number,
  lon: number,
  altitude: number,
  p1 = 0,
  p2 = 0,
  p3 = 0,
  altMode?: number
): Promise<Mission> {
  pushUndo();
  const m = await invoke<Mission>('mission_add_wp', {
    action, lat, lon, altitude, p1, p2, p3, altMode,
  });
  mission.set(m);
  return m;
}

/** Insert a waypoint at index */
export async function missionInsertWp(
  index: number,
  action: WpAction,
  lat: number,
  lon: number,
  altitude: number,
  p1 = 0,
  p2 = 0,
  p3 = 0,
  altMode?: number
): Promise<Mission> {
  pushUndo();
  const m = await invoke<Mission>('mission_insert_wp', {
    index, action, lat, lon, altitude, p1, p2, p3, altMode,
  });
  mission.set(m);
  return m;
}

/** Remove a waypoint by index */
export async function missionRemoveWp(index: number): Promise<Mission> {
  pushUndo();
  const m = await invoke<Mission>('mission_remove_wp', { index });
  mission.set(m);
  return m;
}

/** Index behind a waypoint's group: its modifiers and a Fly-by-Home child after them travel with it. */
function wpGroupEnd(wps: Waypoint[], i: number): number {
  const isFbh = (wp: Waypoint | undefined) =>
    !!wp && [WpAction.Waypoint, WpAction.PosholdTime, WpAction.Land].includes(wp.action)
    && (wp.flag === WP_FLAG_FBH || (wp.lat === 0 && wp.lon === 0));
  if (isModifier(wps[i].action)) return i + 1;
  let j = i + 1;
  while (j < wps.length && isModifier(wps[j].action)) j++;
  if (!isFbh(wps[i]) && isFbh(wps[j])) {
    j++;
    while (j < wps.length && isModifier(wps[j].action)) j++;
  }
  return j;
}

/** A jump names its target by list position, which means nothing in another mission: it goes to WP 1. */
function movedCopy(wp: Waypoint): Waypoint {
  return wp.action === WpAction.Jump ? { ...wp, p1: 1 } : { ...wp };
}

/** Moves a waypoint with its group (`wpGroupEnd`) to the end of another slot; the target stays in the
 *  slot cache until its tab is opened. */
export async function moveWaypointToMission(wpIndex: number, targetIdx: number): Promise<void> {
  const activeIdx = get(activeMissionIndex);
  if (targetIdx === activeIdx || targetIdx < 1 || targetIdx > get(missionCount)) return;
  const wps = get(mission).waypoints;
  if (wpIndex < 0 || wpIndex >= wps.length) return;
  const end = wpGroupEnd(wps, wpIndex);

  beginUndoGroup();
  try {
    const target = missionSlots.get(targetIdx) ?? [];
    target.push(...wps.slice(wpIndex, end).map(movedCopy));
    missionSlots.set(targetIdx, normalizeSlot(target));

    for (let i = end - 1; i >= wpIndex; i--) await missionRemoveWp(i);
  } finally {
    endUndoGroup();
  }
  clearWpSelection();
}

/** Moves the selected waypoints with their groups to the end of another slot, in list order. */
export async function moveSelectedWpsToMission(targetIdx: number): Promise<void> {
  const activeIdx = get(activeMissionIndex);
  if (targetIdx === activeIdx || targetIdx < 1 || targetIdx > get(missionCount)) return;
  const wps = get(mission).waypoints;
  const picked = new Set<number>();
  for (const i of get(selectedWpIndices)) {
    if (i < 0 || i >= wps.length) continue;
    const end = wpGroupEnd(wps, i);
    for (let j = i; j < end; j++) picked.add(j);
  }
  const sel = [...picked].sort((a, b) => a - b); // ascending = original order
  if (sel.length === 0) return;

  const toMove = sel.map((i) => movedCopy(wps[i]));

  beginUndoGroup();
  try {
    // Append (in order) to the target slot, then remove from the active mission
    // descending so the indices stay valid.
    const target = missionSlots.get(targetIdx) ?? [];
    for (const wp of toMove) target.push(wp);
    missionSlots.set(targetIdx, normalizeSlot(target));

    for (const i of [...sel].sort((a, b) => b - a)) await missionRemoveWp(i);
  } finally {
    endUndoGroup();
  }
  clearWpSelection();
}

/** Update a waypoint at index */
export async function missionUpdateWp(
  index: number,
  wp: Waypoint
): Promise<Mission> {
  pushUndo();
  const m = await invoke<Mission>('mission_update_wp', {
    index,
    action: wp.action,
    lat: wp.lat,
    lon: wp.lon,
    altitude: wp.altitude,
    p1: wp.p1,
    p2: wp.p2,
    p3: wp.p3,
    flag: wp.flag,
    altMode: wp.alt_mode,
  });
  mission.set(m);
  return m;
}

/** Reorder a waypoint */
export async function missionReorderWp(from: number, to: number): Promise<Mission> {
  pushUndo();
  const m = await invoke<Mission>('mission_reorder_wp', { from, to });
  mission.set(m);
  return m;
}

/** Split a combined INAV waypoint list into its missions. INAV ends a mission on 0xA5 only; 0x48
 *  (fly-by-home) is valid on any waypoint and is no boundary. Segments are renumbered 1-based (the
 *  combined list is numbered through); a run without terminator is kept. Capped at MAX_MISSIONS. */
export function splitMultiMission(wps: Waypoint[]): Waypoint[][] {
  const segments: Waypoint[][] = [];
  let cur: Waypoint[] = [];
  for (const wp of wps) {
    cur.push({ ...wp });
    if (wp.flag === WP_FLAG_LAST) { segments.push(cur); cur = []; }
  }
  if (cur.length > 0) segments.push(cur);
  for (const seg of segments) seg.forEach((w, i) => { w.number = i + 1; });
  return segments.slice(0, MAX_MISSIONS);
}

/** Replaces every slot; `active` is 1-based and clamped to the segment count. */
async function loadSegments(segments: Waypoint[][], active: number): Promise<Mission> {
  missionSlots.clear();
  const count = Math.max(1, segments.length);
  for (const slot of [...syncRefs.keys()]) if (slot > count) syncRefs.delete(slot);
  segments.forEach((seg, i) => missionSlots.set(i + 1, seg));
  missionCount.set(count);
  const idx = Math.min(Math.max(1, active), count);
  activeMissionIndex.set(idx);
  const m = await invoke<Mission>('mission_set', { waypoints: missionSlots.get(idx) ?? [] });
  mission.set(m);
  clearWpSelection();
  return m;
}

/** Put a library mission on the map and mark it DB-synced. A plain mission goes into the active slot,
 *  a set replaces ALL slots. */
export async function missionLoadLibrary(wps: Waypoint[]): Promise<Mission> {
  const segments = splitMultiMission(wps);
  if (segments.length <= 1) {
    const m = await missionSetWaypoints(wps);
    clearWpSelection();
    markMissionSynced('db');
    return m;
  }
  const m = await loadSegments(segments, 1);
  clearUndoHistory();
  markAllMissionsSynced('db');
  return m;
}

/** INAV stores all missions as one list, each ending on 0xA5; the active slot follows
 *  `nav_wp_multi_mission_index`. */
export async function missionDownload(fromEeprom = false): Promise<Mission> {
  // No fallback: a failed read must fail the download, not select mission 1 while the FC flies another
  // (the backend returns 1 when the setting is absent).
  const activeIdx = await invoke<number>('mission_get_active_index');
  const full = await invoke<Mission>('mission_download', { fromEeprom });
  let m = await loadSegments(splitMultiMission(full.waypoints), activeIdx);

  // The library entry of what the FC holds, if there is one. Its own form replaces the download where
  // the two differ: the entry has the AGL waypoints the upload resolved to AMSL.
  const downloaded = hashWaypoints(combinedMissionWaypoints());
  let entry = await libraryEntryOfDownload();
  if (hashWaypoints(combinedMissionWaypoints()) !== downloaded) entry = null; // edited during the lookup
  if (entry && !entry.sameForm) m = await loadSegments(splitMultiMission(entry.waypoints), activeIdx);

  applyMissionLaunchDefault(m, undefined, true); // FC has no embedded home → UAV HOME, else WP1
  clearUndoHistory();
  markAllMissionsSynced('fc');
  loadedMissionId.set(entry?.id ?? null);
  if (entry) markAllMissionsSynced('db');
  frameMissionOnMap(); // loaded from the FC → frame it (free pan only)
  return m;
}

/** Several missions are looked up as ONE set, like the library stores them. A failed lookup is no
 *  reason to fail the download. */
async function libraryEntryOfDownload(): Promise<{ id: number; waypoints: Waypoint[]; sameForm: boolean } | null> {
  const filled = filledMissionCount();
  const wps = filled > 1 ? combinedMissionWaypoints() : get(mission).waypoints;
  if (wps.length === 0) return null;
  try {
    // Imported here: the helper imports this store.
    const { findLibraryMission } = await import('$lib/helpers/missionLibrary');
    return await findLibraryMission(wps, get(settings).flightLogDbPath);
  } catch (e) {
    console.warn('[mission] library lookup after the FC download failed', e);
    return null;
  }
}

/** Query the FC's mission info (wp_count) without downloading — for the connect prompt. */
export async function missionFcInfo(): Promise<MissionInfo> {
  return invoke<MissionInfo>('mission_fc_info');
}

/** Waypoint-transfer progress emitted by the backend during an FC download/upload (MSP + MAVLink). */
export interface MissionTransferProgress {
  current: number;
  total: number;
}

/**
 * Subscribe to FC waypoint-DOWNLOAD progress (`mission-download-progress`), for an "x of n" indicator.
 * Returns the unlisten fn — call it once the download settles (in a `finally`). Shared by the INAV and
 * ArduPilot mission panels (both backends emit the same event).
 */
export function onMissionDownloadProgress(cb: (p: MissionTransferProgress) => void): Promise<() => void> {
  return listen<MissionTransferProgress>('mission-download-progress', (e) => cb(e.payload));
}

/** Subscribe to FC waypoint-UPLOAD progress (`mission-upload-progress`) — same shape and usage as the
 *  download counter, for an "x of n" indicator while sending a mission (MSP single/multi + MAVLink). */
export function onMissionUploadProgress(cb: (p: MissionTransferProgress) => void): Promise<() => void> {
  return listen<MissionTransferProgress>('mission-upload-progress', (e) => cb(e.payload));
}

const NOT_SENT = 'not-sent:';

/** All slots go to the FC as one INAV multi-mission (flagged and renumbered backend-side); the FC's
 *  active mission index is not changed. */
export async function missionUpload(saveEeprom = false): Promise<Mission> {
  if (allJumpErrors().length > 0) throw new Error('a JUMP has no valid target');
  saveCurrentToSlot();
  const count = get(missionCount);
  const activeIdx = get(activeMissionIndex);
  const missions: Waypoint[][] = [];
  for (let i = 1; i <= count; i++) {
    missions.push(i === activeIdx ? get(mission).waypoints : (missionSlots.get(i) ?? []));
  }
  let m: Mission;
  try {
    m = await invoke<Mission>('mission_upload_multi', { missions, saveEeprom });
  } catch (e) {
    // NOT_SENT_ERROR (commands/mission.rs): refused before the first send, the FC holds what it held.
    if (String(e).startsWith(NOT_SENT)) throw String(e).slice(NOT_SENT.length);
    clearFcFlags(); // what the FC holds after a broken upload is unknown
    throw e;
  }
  mission.set(m);
  markAllMissionsSynced('fc');
  return m;
}

/** Current launch point as [lat, lon] for export, or undefined if unset. */
function launchHomeArg(): [number, number] | undefined {
  const lp = get(launchPoint);
  return lp ? [lp.lat, lp.lng] : undefined;
}

/**
 * Default the planning launch/home point after loading a mission (DB / file / FC) so REL waypoint
 * altitudes resolve correctly even before editing.
 *  1. A home embedded WITH the mission (file `<mwp>` meta / DB row) is authoritative → always applied.
 *  2. Otherwise an existing launch point (e.g. user-placed in edit mode) is KEPT — loading a mission
 *     without its own home must not reset it.
 *  3. Only when none exists is one generated: live UAV HOME, else the first geo-waypoint (WP1).
 */
export function applyMissionLaunchDefault(m: Mission, embeddedHome?: { lat: number; lng: number }, resetLaunch = false) {
  // An authoritative FC home wins over everything: keep the launch reference pinned to the real home.
  const hp = get(homePosition);
  if (hp.set && hp.source === 'fc') { launchPoint.set({ lat: hp.lat, lng: hp.lon }); return; }
  if (embeddedHome) { launchPoint.set(embeddedHome); return; }
  if (m.home) { launchPoint.set({ lat: m.home.lat, lng: m.home.lon }); return; }
  // Keep a user-placed launch — but NOT across a fresh mission load (`resetLaunch`): each loaded mission
  // has its own home/first-WP reference, so a stale launch from a previous mission must not stick.
  if (!resetLaunch && get(launchPoint)) return;
  // Non-FC home fallback. On a fresh load this is SKIPPED: the only authoritative home (source 'fc') was
  // already handled above; what remains here is the 'manual' home, which just MIRRORS the previous
  // launchPoint (set via the launchPoint→homePosition link in +page) — using it would resurrect the
  // exact stale launch we're trying to reset (e.g. a Germany launch sticking to a Macedonia mission).
  const h = get(homePosition);
  if (!resetLaunch && h.set && (h.lat !== 0 || h.lon !== 0)) { launchPoint.set({ lat: h.lat, lng: h.lon }); return; }
  const fw = m.waypoints.find((w) => hasLocation(w.action) && !(w.lat === 0 && w.lon === 0));
  if (fw) launchPoint.set({ lat: toDeg(fw.lat), lng: toDeg(fw.lon) });
  else if (resetLaunch) launchPoint.set(null); // fresh load with no usable reference → drop the stale launch
}

/** Export mission as XML string (includes the launch point as <mwp> meta) */
export async function missionExportXml(): Promise<string> {
  return invoke<string>('mission_export_xml', { home: launchHomeArg() });
}

/** Asked before a file with several missions replaces slots that hold waypoints; false keeps the map. */
export type ConfirmReplaceAll = (missions: number) => Promise<boolean>;

/** A file with several missions (each ending on 0xA5) replaces ALL slots, a plain one only the active
 *  slot. Returns the waypoints as a library entry would hold them, or null when the user declined. */
async function adoptMissionFile(m: Mission, confirm?: ConfirmReplaceAll): Promise<Waypoint[] | null> {
  const segments = splitMultiMission(m.waypoints);
  const isSet = segments.length > 1;
  if (isSet && confirm && getTotalWpCount() > get(mission).waypoints.length && !(await confirm(segments.length))) {
    // The backend store already holds the file: put the active mission back.
    await invoke<Mission>('mission_set', { waypoints: get(mission).waypoints });
    return null;
  }
  const active = isSet ? await loadSegments(segments, 1) : m;
  if (!isSet) { mission.set(m); clearWpSelection(); }
  applyMissionLaunchDefault(active, undefined, true);
  clearUndoHistory();
  if (isSet) markAllMissionsSynced('file');
  else markMissionSynced('file');
  loadedMissionId.set(null);
  frameMissionOnMap();
  return isSet ? combinedMissionWaypoints() : m.waypoints;
}

export async function missionImportXml(xml: string, confirm?: ConfirmReplaceAll): Promise<Waypoint[] | null> {
  return adoptMissionFile(await invoke<Mission>('mission_import_xml', { xml }), confirm);
}

/** Save mission to a .mission file (writes the launch point as <mwp> meta) */
export async function missionSaveFile(path: string): Promise<void> {
  await invoke<void>('mission_save_file', { path, home: launchHomeArg() });
  markMissionSynced('file');
}

export async function missionLoadFile(path: string, confirm?: ConfirmReplaceAll): Promise<Waypoint[] | null> {
  return adoptMissionFile(await invoke<Mission>('mission_load_file', { path }), confirm);
}
