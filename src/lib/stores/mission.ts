// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// Mission Planning Store
// Frontend state for INAV waypoint missions.
// Mirrors the Rust MissionStore, synced via Tauri invoke commands.

import { writable, derived, get, type Readable } from 'svelte/store';
import { invoke } from '@tauri-apps/api/core';
import { connection } from './connection';
import { homePosition } from './home';
import { settings } from './settings';
import { frameMissionOnMap } from './mapCamera';
import { notSentMessage, runMissionTransfer } from './missionTransfer';
import {
  WpAction, WP_FLAG_NORMAL, WP_FLAG_LAST, WP_FLAG_FBH, hasLocation, isModifier, toDeg, hashWaypoints,
  type Waypoint, type MissionInfo, type Mission,
} from '$lib/helpers/inavMissionTypes';
import { moveInavGroup, translateInavWaypoints } from '$lib/helpers/missionGeometry';
import { createWpSelection } from '$lib/helpers/missionSelection';
import { createUndoHistory } from '$lib/helpers/missionUndo';
import {
  ORIGIN_FLAGS, createProvenance, isModified, type SyncFlag, type SyncFlags, type SyncRefs, type SyncStates,
} from '$lib/helpers/missionProvenance';
import { nextStartPoint } from '$lib/helpers/startPoint';
import { replayActive } from './missionView';

export * from '$lib/helpers/inavMissionTypes';
export { replayActive, showMission } from './missionView';

// ── Store ───────────────────────────────────────────────────────────

function createEmptyMission(): Mission {
  return {
    waypoints: [],
    info: { max_waypoints: 0, is_valid: false, wp_count: 0 },
    dirty: false,
  };
}

export const mission = writable<Mission>(createEmptyMission());

/** Geo-waypoints only (for map markers) */
export const geoWaypoints = derived(mission, ($m) =>
  $m.waypoints.filter((wp) => hasLocation(wp.action))
);

const selection = createWpSelection();

/** Drives the single-WP editor (panel detail + map bubble); -1 = none or several. */
export const selectedWpIndex = selection.primary;
/** Edit-mode multi-select and batch ops, in pick order. */
export const selectedWpIndices = selection.indices;
export const wpListPick = selection.listPick;

export function selectWpSingle(i: number): void {
  selection.single(i);
}

/** Ctrl-click / circle tap / map tap. */
export function toggleWpSelection(i: number): void {
  selection.toggle(i);
}

/** Shift-click: the clicked `b` comes last. */
export function selectWpRange(a: number, b: number): void {
  selection.range(a, b);
}

export function clearWpSelection(): void {
  selection.clear();
}

/** Every item of the open tab. */
export function selectAllWps(): void {
  selection.set(get(mission).waypoints.map((_, i) => i));
}

export function setWpSelection(indices: Iterable<number>): void {
  selection.set(indices);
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

/** The planned start point of every tab (life cycle at `syncLaunch`). Readers of a reference read
 *  `startReference` (stores/startPoint.ts); the library and the `.mission` meta store this point. */
export interface LaunchPoint { lat: number; lng: number; }
export const launchPoint = writable<LaunchPoint | null>(null);
/** Set by a replay load and during any load; dropped by the next load, a user edit or the end of the replay. */
let launchHeld = false;

// ── Multi-Mission Management ────────────────────────────────────────
// INAV multi-mission: up to 9 missions stored as sequential WP list on FC,
// each terminated by flag 0xa5. Max 120 WPs total across all missions.

export const MAX_MISSIONS = 9;
export const MAX_WAYPOINTS_TOTAL = 120;

/** 1-based active mission index */
export const activeMissionIndex = writable<number>(1);

/** Number of mission slots currently in use (starts at 1) */
export const missionCount = writable<number>(1);

/** Library entry per slot, set and dropped with its DB ref; every slot of a loaded set carries the set's id. */
const libraryIds = writable<ReadonlyMap<number, number>>(new Map());

/** The open tab's library entry (null = fresh / never saved): the Overwrite target on save, the link of a
 *  recording save. */
export const loadedMissionId: Readable<number | null> = derived(
  [libraryIds, activeMissionIndex],
  ([$ids, $idx]) => $ids.get($idx) ?? null,
);

function putLibraryId(slot: number, id: number | null): void {
  libraryIds.update((ids) => {
    const next = new Map(ids);
    if (id == null) next.delete(slot);
    else next.set(slot, id);
    return next;
  });
}

/** The entry the filled tabs came from, null when they name different ones. A tab without an entry (added
 *  to a loaded set) does not count: the save target checks that the entry is a set. */
export function commonLibraryId(): number | null {
  const ids = get(libraryIds);
  let common: number | null = null;
  for (let i = 1; i <= get(missionCount); i++) {
    if (slotWaypoints(i).length === 0) continue;
    const id = ids.get(i);
    if (id == null) continue;
    if (common != null && id !== common) return null;
    common = id;
  }
  return common;
}

/** View mode: the selected waypoint whose editor the panel's pencil opened, else null. */
export const tempEditWp = writable<number | null>(null);
selectedWpIndex.subscribe((i) => { if (get(tempEditWp) !== i) tempEditWp.set(null); });
editMode.subscribe((on) => { if (on) tempEditWp.set(null); });
activeMissionIndex.subscribe(() => tempEditWp.set(null));

/** Cached WP arrays for non-active mission slots (1-based index → waypoints) */
const missionSlots: Map<number, Waypoint[]> = new Map();

// ── Mission provenance flags (FC / FILE / DB), per slot ─────────────

export type MissionFlag = SyncFlag;

const prov = createProvenance<number, Waypoint>(hashWaypoints);

/** Marks the active slot; FC also clears FC on every other slot, the FC then holds only this mission. */
export function markMissionSynced(flag: MissionFlag): void {
  prov.mark(get(activeMissionIndex), flag, get(mission).waypoints, flag === 'fc');
  prov.bump();
}

/** A multi-mission transfer or a library set covers every slot at once. */
export function markAllMissionsSynced(flag: MissionFlag): void {
  const activeIdx = get(activeMissionIndex);
  const count = get(missionCount);
  for (let i = 1; i <= count; i++) {
    prov.mark(i, flag, i === activeIdx ? get(mission).waypoints : (missionSlots.get(i) ?? []));
  }
  prov.bump();
}

/** Library entry `id` with its DB mark on the open tab; `all`: on every tab, a set. */
export function linkMissionToLibrary(id: number, all = false): void {
  if (all) {
    const ids = new Map<number, number>();
    for (let i = 1; i <= get(missionCount); i++) ids.set(i, id);
    libraryIds.set(ids);
    markAllMissionsSynced('db');
  } else {
    putLibraryId(get(activeMissionIndex), id);
    markMissionSynced('db');
  }
}

/** Drop the FC flag from all slots: the FC's mission is unknown (link gone, transfer broken off). */
export function clearFcFlags(): void {
  prov.clearFc();
  prov.bump();
}

export type MissionFlags = SyncFlags;

/** The active slot's flags. */
export const missionFlags = derived(
  [mission, activeMissionIndex, prov.version],
  ([$m, $idx]): MissionFlags => prov.flags($idx, $m.waypoints),
);

export const missionModified = derived([mission, missionFlags], ([$m, $f]) => isModified($m.waypoints.length, $f));

/** The active slot's badge row. */
export const missionSyncStates = derived(
  [mission, activeMissionIndex, prov.version],
  ([$m, $idx]): SyncStates => prov.states($idx, $m.waypoints),
);

/** A load into the slot or a clear of it: the file and library refs of what was there go. A load passes
 *  what it loaded; a clear keeps the FC ref, its undo brings the FC's mission back. */
function dropOrigin(slot: number, loaded?: Waypoint[]): void {
  prov.assign(slot, {}, ORIGIN_FLAGS);
  if (loaded) prov.dropFcUnlessSame(slot, loaded);
}

/** A filled slot without a mark, the active one or another. */
export function anyMissionModified(): boolean {
  for (let i = 1; i <= get(missionCount); i++) {
    const wps = slotWaypoints(i);
    if (isModified(wps.length, prov.flags(i, wps))) return true;
  }
  return false;
}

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
 *  mode (AGL). The index goes first: `mission` subscribers count the tabs by it. */
async function loadSlot(idx: number): Promise<void> {
  const waypoints = normalizeSlot(missionSlots.get(idx) ?? []);
  const m = await invoke<Mission>('mission_set', { waypoints });
  activeMissionIndex.set(idx);
  mission.set(m);
}

export async function switchMission(newIdx: number): Promise<void> {
  const currentIdx = get(activeMissionIndex);
  if (newIdx === currentIdx) return;

  saveCurrentToSlot();
  await loadSlot(newIdx);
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

  // The sync snapshots and library ids are per slot: they move with their mission, or its badges are lost.
  for (let i = idx; i < count; i++) prov.move(i + 1, i);
  prov.delete(count);
  prov.bump();
  libraryIds.update((ids) => new Map([...ids].filter(([i]) => i !== idx).map(([i, id]) => [i > idx ? i - 1 : i, id])));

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

/** The first tab that holds waypoints, null when none does. */
export function firstFilledMission(): number | null {
  for (let i = 1; i <= get(missionCount); i++) if (slotWaypoints(i).length > 0) return i;
  return null;
}

/** All filled slots as ONE list (library set / `.mission` form): each mission ends on 0xA5, the only
 *  boundary INAV knows. A final fly-by-home cannot keep 0x48 next to it and becomes lat/lon 0 (= home). */
export function combinedMissionWaypoints(): Waypoint[] {
  const segments: Waypoint[][] = [];
  for (let i = 1; i <= get(missionCount); i++) segments.push(slotWaypoints(i));
  return combineMissions(segments);
}

/** The pure half of `combinedMissionWaypoints`: the library hash of a set depends on its output. */
export function combineMissions(segments: Waypoint[][]): Waypoint[] {
  const out: Waypoint[] = [];
  for (const seg of segments) {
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

/** The database was replaced, its row ids mean nothing now: no library id and no DB ref on any slot, nor in the
 *  undo steps (an undo across a clear would bring one back). */
export function forgetMissionLibraryLinks(): void {
  libraryIds.set(new Map());
  for (let i = 1; i <= get(missionCount); i++) prov.assign(i, {}, ['db']);
  const { undo, redo } = undoHistory.stacks();
  for (const snap of [...undo, ...redo]) {
    snap.ids.clear();
    for (const r of snap.refs.values()) delete r.db;
  }
  prov.bump();
}

/** "Clear" at a system switch: every slot, the Rust store, selection, history and provenance; not undoable.
 *  The frontend is wiped before the first await. */
export async function missionWipe(): Promise<void> {
  missionSlots.clear();
  missionCount.set(1);
  activeMissionIndex.set(1);
  mission.set(createEmptyMission());
  clearWpSelection();
  libraryIds.set(new Map());
  prov.clear();
  prov.bump();
  clearUndoHistory();
  // Else the next `mission_add_wp` appends to the waypoints the backend still holds.
  await invoke('mission_clear');
}

// ── Undo / Redo ─────────────────────────────────────────────────────
// One step covers every slot, so moves between missions undo too, and the start point (a drag of it alone is
// no step). Primitive mutators record themselves; a multi-step action wraps them in begin/endUndoGroup.

interface MissionSnapshot {
  activeIdx: number;
  count: number;
  /** 1-based mission index → deep-copied waypoints, for every slot in use */
  missions: Map<number, Waypoint[]>;
  /** The slots' sync snapshots and library ids — put back when a restore changes the number of slots or
   *  crosses a clear. */
  refs: Map<number, SyncRefs>;
  ids: Map<number, number>;
  launch: LaunchPoint | null;
}

const undoHistory = createUndoHistory<MissionSnapshot>(captureState);

export const canUndo = undoHistory.canUndo;
export const canRedo = undoHistory.canRedo;

function cloneWps(wps: Waypoint[]): Waypoint[] {
  return wps.map((w) => ({ ...w }));
}

/** The active mission is read live from the `mission` store, the rest from the slot cache. */
function captureState(): MissionSnapshot {
  const activeIdx = get(activeMissionIndex);
  const count = get(missionCount);
  const missions = new Map<number, Waypoint[]>();
  for (let i = 1; i <= count; i++) {
    const wps = i === activeIdx ? get(mission).waypoints : (missionSlots.get(i) ?? []);
    missions.set(i, cloneWps(wps));
  }
  return { activeIdx, count, missions, refs: prov.snapshotAll(), ids: new Map(get(libraryIds)), launch: get(launchPoint) };
}

/** Recording stays suspended across the backend await; the start point is held there and set from the snapshot
 *  after it, so no seed runs over it. */
async function restoreState(snap: MissionSnapshot): Promise<void> {
  undoHistory.suspend();
  const held = launchHeld;
  launchHeld = true;
  try {
    // A tab added or removed shifted the slots: their sync snapshots go back with them. A plain edit
    // keeps the current ones — a sync made since the snapshot still holds.
    if (snap.count !== get(missionCount)) {
      // Not `fc`: what the FC holds may have changed since (upload, disconnect), and that flag is trusted.
      prov.restoreAll(snap.refs, 'fc');
      prov.bump();
      libraryIds.set(new Map(snap.ids));
    } else {
      // Empty on one side is a clear or its redo: the file and library refs and the id it dropped follow the step.
      let changed = false;
      const ids = new Map(get(libraryIds));
      for (const [i, wps] of snap.missions) {
        if (wps.length > 0 && slotWaypoints(i).length > 0) continue;
        const id = snap.ids.get(i);
        if (id == null) ids.delete(i);
        else ids.set(i, id);
        const from = snap.refs.get(i) ?? {};
        const cur = prov.snapshot(i);
        if (ORIGIN_FLAGS.every((f) => cur[f] === from[f])) continue;
        prov.assign(i, from, ORIGIN_FLAGS);
        changed = true;
      }
      if (changed) prov.bump();
      libraryIds.set(ids);
    }
    missionSlots.clear();
    for (const [i, wps] of snap.missions) missionSlots.set(i, cloneWps(wps));
    missionCount.set(snap.count);
    activeMissionIndex.set(snap.activeIdx);
    const activeWps = snap.missions.get(snap.activeIdx) ?? [];
    await missionSetWaypoints(cloneWps(activeWps));
    clearWpSelection();
  } finally {
    launchHeld = held;
    undoHistory.resume();
  }
  syncLaunch(snap.launch);
}

/** Call BEFORE a mutation. No-op while a group or a restore runs; clears the redo stack. A user edit ends the
 *  hold of a replay load on the start point. */
export function pushUndo(): void {
  launchHeld = false;
  undoHistory.record();
}

/** Records one step, then suspends recording until `endUndoGroup`. */
export function beginUndoGroup(): void {
  undoHistory.beginGroup();
}
export function endUndoGroup(): void {
  undoHistory.endGroup();
}

export async function undo(): Promise<void> {
  const snap = undoHistory.takeUndo();
  if (!snap) return;
  await restoreState(snap);
  undoHistory.refresh();
}

export async function redo(): Promise<void> {
  const snap = undoHistory.takeRedo();
  if (!snap) return;
  await restoreState(snap);
  undoHistory.refresh();
}

/** Fresh baseline after a load / download / import. */
export function clearUndoHistory(): void {
  undoHistory.clear();
}

// ── Backend Sync ────────────────────────────────────────────────────

/** Replace ALL waypoints of the active mission in one backend call, preserving
 *  every field (including alt_mode). Used by undo/redo restore. */
export async function missionSetWaypoints(waypoints: Waypoint[]): Promise<Mission> {
  const m = await invoke<Mission>('mission_set', { waypoints });
  mission.set(m);
  return m;
}

/** The open tab only; the FC ref stays, the FC still holds what was cleared. */
export async function missionClear(): Promise<void> {
  pushUndo();
  await invoke<Mission>('mission_clear');
  mission.set(createEmptyMission());
  clearWpSelection();
  putLibraryId(get(activeMissionIndex), null);
  dropOrigin(get(activeMissionIndex));
  prov.bump();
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

/** Moves a waypoint with its group in front of (`after`: behind) another group of the open tab, one undo
 *  step (`moveInavGroup`). False when the move is not allowed. */
export async function missionMoveGroup(fromIdx: number, toIdx: number, after: boolean): Promise<boolean> {
  const moved = moveInavGroup(get(mission).waypoints, fromIdx, toIdx, after);
  if (!moved) return false;
  pushUndo();
  // `mission_set` takes the list as it is: numbers and the end flag are set here.
  const temp = get(tempEditWp) !== null;
  await missionSetWaypoints(normalizeSlot(moved.waypoints));
  selectWpSingle(moved.newIdx);
  if (temp) tempEditWp.set(moved.newIdx); // a view-mode edit follows its waypoint
  return true;
}

/** A group drag of the open tab: one undo step, one write (`translateInavWaypoints`). The start point stays,
 *  as on a single drag. */
export async function missionTranslateWps(indices: ReadonlySet<number>, dLat1e7: number, dLon1e7: number): Promise<void> {
  if (indices.size === 0 || (dLat1e7 === 0 && dLon1e7 === 0)) return;
  const wps = get(mission).waypoints;
  const moved = translateInavWaypoints(wps, indices, dLat1e7, dLon1e7);
  if (moved.every((w, i) => w.lat === wps[i].lat && w.lon === wps[i].lon)) return;
  pushUndo();
  await missionSetWaypoints(moved);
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
  prov.deleteWhere((slot) => slot > count);
  for (let i = 1; i <= count; i++) dropOrigin(i, segments[i - 1] ?? []);
  libraryIds.set(new Map());
  segments.forEach((seg, i) => missionSlots.set(i + 1, seg));
  missionCount.set(count);
  const idx = Math.min(Math.max(1, active), count);
  activeMissionIndex.set(idx);
  const m = await invoke<Mission>('mission_set', { waypoints: missionSlots.get(idx) ?? [] });
  mission.set(m);
  clearWpSelection();
  return m;
}

/** Library entry `id`: a plain mission goes into the active slot, a set replaces ALL slots. */
export async function missionLoadLibrary(wps: Waypoint[], id: number): Promise<Mission> {
  const segments = splitMultiMission(wps);
  if (segments.length <= 1) {
    const m = await missionSetWaypoints(wps);
    clearWpSelection();
    clearUndoHistory();
    dropOrigin(get(activeMissionIndex), m.waypoints);
    linkMissionToLibrary(id);
    return m;
  }
  const m = await loadSegments(segments, 1);
  clearUndoHistory();
  linkMissionToLibrary(id, true);
  return m;
}

/** INAV stores all missions as one list, each ending on 0xA5; the active slot follows
 *  `nav_wp_multi_mission_index`. */
export function missionDownload(fromEeprom = false): Promise<Mission> {
  return runMissionTransfer('download', () => downloadFromFc(fromEeprom));
}

async function downloadFromFc(fromEeprom: boolean): Promise<Mission> {
  // No fallback: a failed read must fail the download, not select mission 1 while the FC flies another
  // (the backend returns 1 when the setting is absent).
  const activeIdx = await invoke<number>('mission_get_active_index');
  let full: Mission;
  try {
    full = await invoke<Mission>('mission_download', { fromEeprom });
  } catch (e) {
    if (fromEeprom) clearFcFlags(); // the FC may have loaded its stored mission before the read broke off
    throw e;
  }
  // The FC keeps no planned start point: the matching entry's saved home, else a fresh seed.
  const { m, entry } = await loadWithLaunch((out) => out.entry?.home ?? null, false, async () => {
    let loaded = await loadSegments(splitMultiMission(full.waypoints), activeIdx);
    // The library entry of what the FC holds, if there is one. Its own form replaces the download where
    // the two differ: the entry has the AGL waypoints the upload resolved to AMSL.
    const downloaded = hashWaypoints(combinedMissionWaypoints());
    let found = await libraryEntryOfDownload();
    if (hashWaypoints(combinedMissionWaypoints()) !== downloaded) found = null; // edited during the lookup
    if (found && !found.sameForm) loaded = await loadSegments(splitMultiMission(found.waypoints), activeIdx);
    return { m: loaded, entry: found };
  });
  clearUndoHistory();
  markAllMissionsSynced('fc');
  if (entry) linkMissionToLibrary(entry.id, true);
  frameMissionOnMap(); // loaded from the FC → frame it (free pan only)
  return m;
}

/** Several missions are looked up as ONE set, like the library stores them. A failed lookup is no
 *  reason to fail the download. */
async function libraryEntryOfDownload(): Promise<{ id: number; waypoints: Waypoint[]; sameForm: boolean; home: LaunchPoint | null } | null> {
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

/** All slots go to the FC as one INAV multi-mission (flagged and renumbered backend-side); the FC's
 *  active mission index is not changed. */
export function missionUpload(saveEeprom = false): Promise<Mission> {
  return runMissionTransfer('upload', () => uploadToFc(saveEeprom));
}

async function uploadToFc(saveEeprom: boolean): Promise<Mission> {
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
    const refused = notSentMessage(e);
    if (refused != null) throw refused;
    clearFcFlags(); // what the FC holds after a broken upload is unknown
    throw e;
  }
  mission.set(m);
  markAllMissionsSynced('fc');
  return m;
}

/** The FC's mission in RAM becomes a single RTH (`mission_clear_fc`); the editor keeps its mission. */
export function missionClearFc(): Promise<MissionInfo> {
  return runMissionTransfer('upload', async () => {
    let info: MissionInfo;
    try {
      info = await invoke<MissionInfo>('mission_clear_fc');
    } catch (e) {
      const refused = notSentMessage(e);
      if (refused != null) throw refused;
      clearFcFlags(); // what the FC holds after a broken send is unknown
      throw e;
    }
    clearFcFlags();
    return info;
  }, null, true);
}

/** Current launch point as [lat, lon] for export, or undefined if unset. */
function launchHomeArg(): [number, number] | undefined {
  const lp = get(launchPoint);
  return lp ? [lp.lat, lp.lng] : undefined;
}

/** The start point rule (helpers/startPoint.ts) over every tab; `from` is the point a load carried. */
function syncLaunch(from: LaunchPoint | null = get(launchPoint)): void {
  const fw = get(mission).waypoints.find((w) => hasLocation(w.action) && !(w.lat === 0 && w.lon === 0));
  const next = nextStartPoint(from && { lat: from.lat, lon: from.lng }, {
    empty: getTotalWpCount() === 0,
    held: launchHeld,
    home: get(homePosition),
    firstLocated: fw ? { lat: toDeg(fw.lat), lon: toDeg(fw.lon) } : null,
  });
  const cur = get(launchPoint);
  if (next?.lat !== cur?.lat || next?.lon !== cur?.lng) launchPoint.set(next && { lat: next.lat, lng: next.lon });
}

/** Seeds nothing from the half-loaded mission, then sets the point the source carried (`home`, or read from the
 *  load's result), else a fresh seed. `hold`: a replay, whose flight start stands in. */
export async function loadWithLaunch<T>(
  home: LaunchPoint | null | ((out: T) => LaunchPoint | null), hold: boolean, load: () => Promise<T>,
): Promise<T> {
  launchHeld = true;
  try {
    const out = await load();
    launchHeld = hold;
    syncLaunch(typeof home === 'function' ? home(out) : home);
    return out;
  } catch (e) {
    launchHeld = false;
    throw e;
  }
}

mission.subscribe(() => syncLaunch());
homePosition.subscribe(() => syncLaunch());
replayActive.subscribe((on) => {
  if (on || !launchHeld) return;
  launchHeld = false;
  syncLaunch();
});

/** A file with several missions (each ending on 0xA5) replaces ALL slots, a plain one only the active
 *  slot. Returns the waypoints as a library entry would hold them. */
async function adoptMissionFile(m: Mission): Promise<Waypoint[]> {
  const segments = splitMultiMission(m.waypoints);
  const isSet = segments.length > 1;
  await loadWithLaunch(m.home ? { lat: m.home.lat, lng: m.home.lon } : null, false, async () => {
    if (isSet) await loadSegments(segments, 1);
    else { mission.set(m); clearWpSelection(); }
  });
  clearUndoHistory();
  if (isSet) markAllMissionsSynced('file');
  else {
    dropOrigin(get(activeMissionIndex), m.waypoints);
    putLibraryId(get(activeMissionIndex), null);
    markMissionSynced('file');
  }
  frameMissionOnMap();
  return isSet ? combinedMissionWaypoints() : m.waypoints;
}

/** Save mission to a .mission file (writes the launch point as <mwp> meta) */
export async function missionSaveFile(path: string): Promise<void> {
  await invoke<void>('mission_save_file', { path, home: launchHomeArg() });
  markMissionSynced('file');
}

export async function missionLoadFile(path: string): Promise<Waypoint[]> {
  return adoptMissionFile(await invoke<Mission>('mission_load_file', { path }));
}

/** The file parsed, nothing loaded: the editor and the Rust store keep their mission. */
export function missionReadFile(path: string): Promise<Mission> {
  return invoke<Mission>('mission_load_file', { path, adopt: false });
}
