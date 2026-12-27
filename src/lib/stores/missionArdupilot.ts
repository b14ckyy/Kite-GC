// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

import { writable, derived, get, type Readable } from 'svelte/store';
import { invoke } from '@tauri-apps/api/core';
import { connection, linkHasMsp } from './connection';
import { settings } from './settings';
import { activeVehicleId, vehicles } from './vehicles';
import { runMissionTransfer } from './missionTransfer';
import { CMD, cmdDef, cmdHasLocation, wireCommandId, type VehicleClass } from '$lib/helpers/arduCommandCatalog';
import { translateWaypoints } from '$lib/helpers/missionGeo';
import { arduMissionKey, arduUploadForm } from '$lib/helpers/arduStoredForm';
import { firstTakeoffIndices, firstTakeoffStored, placeNewFirstTakeoff, placeFormerFirstTakeoff, arduEffectiveStart, type LatLon } from '$lib/helpers/arduTakeoffAnchor';
import { wrapLng } from '$lib/utils/geo';
import { homePosition } from './home';
import { replayActive } from './missionView';
import { MAV_FRAME_MISSION, detectVehicleClass, type ArduWaypoint } from '$lib/helpers/arduMissionTypes';
import { serializeWaypoints, wplHome, type WplHome } from '$lib/helpers/missionFileArdu';
import { createWpSelection } from '$lib/helpers/missionSelection';
import { createUndoHistory } from '$lib/helpers/missionUndo';
import { createProvenance, dropFc, isModified, type SyncFlag, type SyncFlags, type SyncRefs } from '$lib/helpers/missionProvenance';
import { arduVehicleClass, setArduVehicleClass } from './arduVehicleClass';
import { autopilotSystem } from './autopilotSystem';

export * from '$lib/helpers/arduMissionTypes';
export * from '$lib/helpers/missionFileArdu';
export * from './arduVehicleClass';

// ── Stores ────────────────────────────────────────────────────────────

const arduWps = writable<ArduWaypoint[]>([]);
/** Written only in this file: loads through `arduAdopt`, edits through `arduSetEdited`. Set directly by the
 *  clears (`arduMissionClear`, `arduWipe`), `arduSetLaunchSystem`, `arduTranslateWps`, undo / redo, slot
 *  swaps and fleet records. */
export const arduMission: Readable<ArduWaypoint[]> = arduWps;

const selection = createWpSelection();
export const arduSelectedWpIndex = selection.primary;

/** Planned start point of the ArduPilot mission (degrees). Kept apart from INAV's `launchPoint` and never
 *  mirrored into `homePosition`: a stale INAV launch must not leak into an ArduPilot plan. */
export const arduLaunchPoint = writable<LatLon | null>(null);

/** Edit-mode multi-select and batch ops, in pick order. */
export const arduSelectedWpIndices = selection.indices;
export const arduWpListPick = selection.listPick;

export function arduSelectWpSingle(i: number): void {
  selection.single(i);
}

/** Ctrl/⌘-click, badge tap. */
export function arduToggleWpSelection(i: number): void {
  selection.toggle(i);
}

/** Shift-click: the clicked `b` comes last. */
export function arduSelectWpRange(a: number, b: number): void {
  selection.range(a, b);
}

export function arduClearWpSelection(): void {
  selection.clear();
}

/** Ctrl+A in edit mode — the "move the whole mission" entry point. */
export function arduSelectAllWps(): void {
  const n: number[] = [];
  get(arduMission).forEach((_, i) => n.push(i));
  selection.set(n);
}

/** Box select on the map. */
export function arduSetWpSelection(indices: Iterable<number>): void {
  selection.set(indices);
}

/** Batch-remove all selected waypoints (descending so indices stay valid), as one undo step. */
export function arduRemoveSelectedWps(): void {
  const ids = [...get(arduSelectedWpIndices)].sort((a, b) => b - a);
  if (ids.length === 0) return;
  arduBeginUndoGroup();
  try {
    for (const idx of ids) arduRemoveWp(idx);
  } finally {
    arduEndUndoGroup();
  }
  arduClearWpSelection();
}
export const arduEditMode       = writable<boolean>(false);

/** View mode: the selected item whose editor the panel's pencil opened, else null. */
export const arduTempEditWp = writable<number | null>(null);
arduSelectedWpIndex.subscribe((i) => { if (get(arduTempEditWp) !== i) arduTempEditWp.set(null); });
arduEditMode.subscribe((on) => { if (on) arduTempEditWp.set(null); });

/** DB id of the currently loaded/imported library mission (null = fresh / never saved).
 *  ArduPilot/PX4 counterpart to `mission.ts` `loadedMissionId`: set on DB-load and on import when
 *  the content hash matches an existing row; the link target for arm-time/End-Flight recording
 *  saves. See docs/active/ARDUPILOT_MISSION_LIBRARY.md. */
export const arduLoadedMissionId = writable<number | null>(null);

// ── Mission provenance (FC / FILE / DB) of the live planner; a parked vehicle slot holds its own copy ──
export type ArduSyncFlag = SyncFlag;
const LIVE = 'live';
const arduProv = createProvenance<typeof LIVE, ArduWaypoint>(serializeWaypoints);
const arduProvVersion = arduProv.version;

/** Call after FC download / upload, file open, DB load / save. */
export function markArduMissionSynced(flag: ArduSyncFlag, wps: ArduWaypoint[]): void {
  arduProv.mark(LIVE, flag, wps);
  arduProv.bump();
}

/** Drop the FC flag: the FC's mission is unknown (link gone, upload broken off). */
export function clearArduFcFlag(): void {
  if (arduProv.clearFc()) arduProv.bump();
}

export type ArduMissionFlags = SyncFlags;

export const arduMissionFlags = derived(
  [arduMission, arduProvVersion],
  ([m]): ArduMissionFlags => arduProv.flags(LIVE, m),
);

export const arduMissionModified = derived(
  [arduMission, arduMissionFlags],
  ([m, f]) => isModified(m.length, f),
);

/** Whether the current mission still matches what's on the FC — gates "Set active WP". */
export const arduMissionFcSynced = derived(arduMissionFlags, (f) => f.fc);

// Drop the FC provenance flag on any disconnect — the on-FC mission is then unknown (mirrors INAV).
let _arduPrevConn = 'disconnected';
connection.subscribe((c) => {
  if (_arduPrevConn === 'connected' && c.status !== 'connected') clearArduFcFlag();
  _arduPrevConn = c.status;
});

// ── Modifier grouping (INAV-style list/editor presentation over the flat sequence) ──
// A "group" = a location command (a map waypoint) plus the non-location commands attached to it. Most
// modifiers (DO_*/CONDITION_*, executed on arrival / gating the next leg) TRAIL their waypoint. A
// JUMP_TAG is the exception: it's a jump *target* — the FC resumes at the next nav waypoint after the
// tag — so it LEADS the waypoint it marks (grouped with the FOLLOWING location, not the preceding one),
// which matches both the FC behaviour and "the tag belongs to this waypoint". Leading modifiers before
// the first waypoint group with `anchor: null`. Indices are the original flat-array indices (for editing).

export interface ArduGroup {
  anchorIdx: number;                          // -1 for a leading modifier-only group
  anchor: ArduWaypoint | null;
  modifiers: { idx: number; wp: ArduWaypoint }[];
}

export function groupArduMission(wps: ArduWaypoint[]): ArduGroup[] {
  const groups: ArduGroup[] = [];
  let current: ArduGroup | null = null;
  let leading: { idx: number; wp: ArduWaypoint }[] = []; // JUMP_TAGs awaiting their target waypoint

  wps.forEach((wp, idx) => {
    if (cmdHasLocation(wp.command)) {
      current = { anchorIdx: idx, anchor: wp, modifiers: [...leading] }; // leading tags belong to this WP
      leading = [];
      groups.push(current);
    } else if (wp.command === CMD.JUMP_TAG) {
      leading.push({ idx, wp }); // defer: attach to the NEXT location (the jump target)
    } else {
      if (!current) { current = { anchorIdx: -1, anchor: null, modifiers: [] }; groups.push(current); }
      current.modifiers.push({ idx, wp });
    }
  });
  // Trailing JUMP_TAG(s) with no following waypoint → attach to the last group (fallback).
  if (leading.length) {
    if (!current) { current = { anchorIdx: -1, anchor: null, modifiers: [] }; groups.push(current); }
    current.modifiers.push(...leading);
  }
  return groups;
}

/** Index in the flat sequence just after the given group's TRAILING items (where a new trailing
 *  modifier is inserted). Leading modifiers (JUMP_TAGs, idx < anchorIdx) are ignored here. */
export function groupEndIndex(g: ArduGroup): number {
  let end = g.anchorIdx;
  for (const m of g.modifiers) if (m.idx > end) end = m.idx;
  return end + 1;
}

// ── Mutations ─────────────────────────────────────────────────────────

export function arduMissionClear(): void {
  // Undoable (the confirm dialog promises Ctrl+Z) — a clear is a big, easy-to-regret step.
  arduRecordUndo();
  seedHeld = false;
  arduWps.set([]);
  arduClearWpSelection();
  arduLoadedMissionId.set(null);
}

/** "Clear" at a system switch: mission, start point, selection, history and provenance; not undoable.
 *  Parked vehicle slots stay. */
export function arduWipe(): void {
  seedHeld = false;
  arduWps.set([]);
  arduClearWpSelection();
  arduLoadedMissionId.set(null);
  arduProv.clear();
  arduProv.bump();
  arduClearUndoHistory();
}

// ── Planned start point (ArduPilot only; the system store switches the rules, end of file) ──

let launchRules = false;
// The last MAVLink system the mission was planned for: a detour over INAV keeps it.
let lastMavSystem: 'ardupilot' | 'px4' | null = null;
/** The system the shared editor's mission belongs to, also while INAV is active. */
export function arduEditorSystem(): 'ardupilot' | 'px4' {
  return lastMavSystem ?? 'ardupilot';
}
/** Leaving ArduPilot for PX4, which flies to the take-off, the first take-off takes the start point's place
 *  (one undo step): on ArduPilot a drag moved only the point. */
export function arduSetLaunchSystem(system: 'inav' | 'ardupilot' | 'px4'): void {
  const fromArduPilot = lastMavSystem === 'ardupilot';
  if (system !== 'inav') lastMavSystem = system;
  launchRules = system === 'ardupilot';
  if (launchRules) { syncArduLaunch(); return; }
  const lp = get(arduLaunchPoint);
  if (!fromArduPilot || system !== 'px4' || !lp) return;
  const wps = get(arduMission);
  const lat = Math.round(lp.lat * 1e7), lon = Math.round(lp.lon * 1e7);
  const firsts = firstTakeoffIndices(wps).filter((i) => wps[i].lat !== lat || wps[i].lon !== lon);
  if (firsts.length === 0) return;
  arduRecordUndo();
  arduWps.set(wps.map((w, i) => (firsts.includes(i) ? { ...w, lat, lon } : w)));
}

/** A user edit, with the start point rules applied in the same undo step: a new first take-off goes to the
 *  start point, a first take-off turned into another item stays there. Loads, undo and redo never pass here. */
function arduSetEdited(next: ArduWaypoint[]): void {
  const prev = get(arduMission);
  const start = launchRules ? get(arduLaunchPoint) : null;
  seedHeld = false;
  arduWps.set(placeFormerFirstTakeoff(prev, placeNewFirstTakeoff(prev, next, start), start));
}

let lastTakeoffStored: LatLon | null = null;
/** Set by a load with `seedStart: false`; dropped by the next load, a clear, a user edit, a vehicle swap or
 *  the end of the replay. */
let seedHeld = false;

/** The point adopts a first take-off's coordinates when they change (edit, return from PX4; a load or slot swap
 *  sets it through `arduResetLaunch`, undo / redo keep it) and is seeded when unset (take-off, FC home, first
 *  located item; not in a replay, not while `seedHeld`). It goes with the mission and is never written into it. */
function syncArduLaunch(): void {
  const wps = get(arduMission);
  const cur = get(arduLaunchPoint);
  const put = (p: LatLon | null) => { if (p?.lat !== cur?.lat || p?.lon !== cur?.lon) arduLaunchPoint.set(p); };
  // Also on PX4: a point left over from a cleared mission must not come back on ArduPilot.
  if (wps.length === 0) { lastTakeoffStored = null; put(null); return; }
  if (!launchRules) return;
  const tk = firstTakeoffStored(wps);
  const changed = !!tk && (tk.lat !== lastTakeoffStored?.lat || tk.lon !== lastTakeoffStored?.lon);
  lastTakeoffStored = tk;
  if (changed) { put(tk); return; }
  if (cur || seedHeld) return;
  const h = get(homePosition);
  if (h.set && h.source === 'replay') return;
  if (tk) { put(tk); return; }
  if (h.set && h.source === 'fc') { put({ lat: h.lat, lon: h.lon }); return; }
  const fw = wps.find((w) => cmdHasLocation(w.command) && (w.lat !== 0 || w.lon !== 0));
  if (fw) put({ lat: fw.lat / 1e7, lon: fw.lon / 1e7 });
}

/** After a load or a slot swap: the start point the source or the slot carried (library home, `.plan` planned
 *  home, `.waypoints` home line), else a fresh seed unless `seedHeld`. */
function arduResetLaunch(p: LatLon | null): void {
  // Inside another store's notification (vehicle swap) the mission store's subscriber runs late: without this
  // the previous mission's take-off makes this one look moved, and its coordinates replace `p`.
  lastTakeoffStored = firstTakeoffStored(get(arduMission));
  arduLaunchPoint.set(p);
  syncArduLaunch();
}
arduMission.subscribe(() => syncArduLaunch());
homePosition.subscribe(() => syncArduLaunch());
replayActive.subscribe((on) => {
  if (on || !seedHeld) return;
  seedHeld = false;
  syncArduLaunch();
});

export function arduAddWp(wp: ArduWaypoint): void {
  arduRecordUndo();
  arduSetEdited([...get(arduMission), wp]);
}

export function arduRemoveWp(index: number): void {
  arduRecordUndo();
  arduSetEdited(get(arduMission).filter((_, i) => i !== index));
  arduSelectedWpIndex.update(i => (i >= index ? Math.max(-1, i - 1) : i));
}

export function arduUpdateWp(index: number, wp: ArduWaypoint): void {
  arduRecordUndo();
  const next = [...get(arduMission)];
  next[index] = wp;
  arduSetEdited(next);
}

/** One undo step, start point rules applied. */
export function arduReplaceWps(next: ArduWaypoint[]): void {
  arduRecordUndo();
  arduSetEdited(next);
}

export function arduInsertWp(index: number, wp: ArduWaypoint): void {
  const next = [...get(arduMission)];
  next.splice(index, 0, wp);
  arduReplaceWps(next);
}

/** Translate the located waypoints among `indices` by a 1e7-degree delta — a group drag on the map or
 *  a whole-mission move (Ctrl+A, then drag). One undo step. */
export function arduTranslateWps(indices: ReadonlySet<number>, dLat1e7: number, dLon1e7: number): void {
  if (indices.size === 0 || (dLat1e7 === 0 && dLon1e7 === 0)) return;
  // A first take-off in the moved group takes the start point along.
  const lp = launchRules && firstTakeoffIndices(get(arduMission)).some((i) => indices.has(i)) ? get(arduLaunchPoint) : null;
  arduRecordUndo();
  seedHeld = false;
  arduWps.update(wps => translateWaypoints(wps, dLat1e7, dLon1e7, indices));
  if (lp) arduLaunchPoint.set({ lat: lp.lat + dLat1e7 / 1e7, lon: wrapLng(lp.lon + dLon1e7 / 1e7) });
}

/** Moves group `from` with its items (leading tags included, order kept) in front of the first item of group
 *  `before` (`groups.length`: to the end, in front of tags after the last waypoint, which stay); other items
 *  keep their order, a group need not be contiguous. Returns `wps` itself when the group keeps its place. */
export function moveArduGroup(wps: ArduWaypoint[], from: number, before: number): ArduWaypoint[] {
  const groups = groupArduMission(wps);
  if (from < 0 || from >= groups.length || before < 0 || before > groups.length) return wps;
  if (before === from || before === from + 1) return wps;
  const g = groups[from];
  let lastLoc = -1;
  wps.forEach((w, i) => { if (cmdHasLocation(w.command)) lastLoc = i; });
  const trailingTag = (i: number) => i > lastLoc && wps[i].command === CMD.JUMP_TAG;
  const moved = new Set(g.modifiers.map((m) => m.idx).filter((i) => !trailingTag(i)));
  if (g.anchorIdx >= 0) moved.add(g.anchorIdx);
  const t = groups[before];
  const end = wps.findIndex((_, i) => trailingTag(i));
  const first = t ? Math.min(t.anchorIdx < 0 ? Infinity : t.anchorIdx, ...t.modifiers.map((m) => m.idx)) : end < 0 ? wps.length : end;
  const block = wps.filter((_, i) => moved.has(i));
  const head = wps.filter((_, i) => !moved.has(i) && i < first);
  const tail = wps.filter((_, i) => !moved.has(i) && i >= first);
  return [...head, ...block, ...tail];
}

/** List drag-reorder: the group anchored at `fromAnchorIdx` lands in front of the one at `toAnchorIdx`
 *  (`after` = behind it). One undo step. */
export function arduMoveGroup(fromAnchorIdx: number, toAnchorIdx: number, after = false): void {
  if (fromAnchorIdx === toAnchorIdx) return;
  const wps = get(arduMission);
  const groups = groupArduMission(wps);
  const from = groups.findIndex(g => g.anchorIdx === fromAnchorIdx);
  const to = groups.findIndex(g => g.anchorIdx === toAnchorIdx);
  if (from < 0 || to < 0) return;
  const next = moveArduGroup(wps, from, after ? to + 1 : to);
  if (next === wps) return;
  arduReplaceWps(next);
  arduClearWpSelection();
}

// ── Undo / redo ────────────────────────────────────────────────────────────
// Mutators record BEFORE they change the array; a multi-step action (batch edit, terrain correction)
// wraps them in a begin/end group to make one step. Undo and redo are synchronous.
const cloneWps = (wps: ArduWaypoint[]): ArduWaypoint[] => wps.map(w => ({ ...w }));
const arduHistory = createUndoHistory<ArduWaypoint[]>(() => cloneWps(get(arduMission)));

export const arduCanUndo = arduHistory.canUndo;
export const arduCanRedo = arduHistory.canRedo;

/** Call BEFORE a mutation. No-op while a group or a restore runs; clears the redo stack. */
export function arduRecordUndo(): void {
  arduHistory.record();
}

/** One snapshot now, then per-primitive recording suspended until end. */
export function arduBeginUndoGroup(): void {
  arduHistory.beginGroup();
}
export function arduEndUndoGroup(): void {
  arduHistory.endGroup();
}

function restoreArduStep(snap: ArduWaypoint[]): void {
  arduHistory.suspend();
  lastTakeoffStored = firstTakeoffStored(snap); // the start point is no part of the history: undo keeps it
  arduWps.set(snap);
  arduHistory.resume();
  arduClearWpSelection();
  arduHistory.refresh();
}

export function arduUndo(): void {
  const snap = arduHistory.takeUndo();
  if (snap) restoreArduStep(snap);
}

export function arduRedo(): void {
  const snap = arduHistory.takeRedo();
  if (snap) restoreArduStep(snap);
}

/** Fresh baseline after a load / download / import / clear. */
export function arduClearUndoHistory(): void {
  arduHistory.clear();
}

/** Marks the download FC-synced, which gates "Set active WP". Camera framing stays with the caller. */
export function downloadArduMissionFromFc(): Promise<number> {
  const vehicleId = get(activeVehicleId);
  return withArduFcTransfer(() => runMissionTransfer('download', () => downloadArduFromFc(vehicleId), vehicleId));
}

async function downloadArduFromFc(vehicleId: string | null): Promise<number> {
  const wps = await invoke<ArduWaypoint[]>('ardu_mission_download', { vehicleId });
  // The active vehicle changed while the transfer ran or waited: the plan belongs to the one it was read from.
  if (vehicleId && get(activeVehicleId) !== vehicleId) {
    arduSetVehicleMission(vehicleId, wps, true, true);
    return wps.length;
  }
  // A library entry on screen, unchanged: the download can be it even when its hash was made for another class.
  // Read after the transfer: the entry may have been edited and saved while it ran.
  const id = get(arduLoadedMissionId);
  const shown = id != null && get(arduMissionFlags).db ? { id, wps: get(arduMission) } : null;
  arduAdopt(wps, { source: 'fc' });
  await linkDownloadToLibrary(wps, shown);
  return wps.length;
}

/** System and class of the vehicle a transfer is for, not of whatever is active when it runs; for a
 *  vehicle not known as ArduPilot / PX4, the planner's system and the connected FC's class. */
function uploadFormFor(vehicleId: string | null): { system: 'ardupilot' | 'px4'; cls: VehicleClass | null } {
  const v = vehicleId ? get(vehicles).get(vehicleId) : undefined;
  const variant = v?.fcVariant.toLowerCase() ?? '';
  if (v && (variant === 'px4' || variant.startsWith('ardu'))) {
    return { system: variant === 'px4' ? 'px4' : 'ardupilot', cls: detectVehicleClass(v.fcVariant, v.mavType) };
  }
  return { system: get(autopilotSystem) === 'px4' ? 'px4' : 'ardupilot', cls: arduFcVehicleClass() };
}

/** The FC mark runs after the transfer lock is released, inside the busy window (the FC reports its mission
 *  size before it). Both flags go to `vehicleId`, also when it is parked by then; with no vehicle, to the
 *  planner while still none is active. */
export async function uploadArduMissionToFc(wps: ArduWaypoint[], vehicleId: string | null): Promise<void> {
  const noVehicle = () => vehicleId == null && get(activeVehicleId) == null;
  const { system, cls } = uploadFormFor(vehicleId);
  const waypoints = missionForUpload(wps, system, cls);
  await withArduFcTransfer(async () => {
    await runMissionTransfer('upload', async () => {
      try {
        await invoke<void>('ardu_mission_upload', { waypoints, vehicleId });
      } catch (e) {
        // What the FC holds after a broken upload is unknown.
        if (vehicleId) arduDropVehicleFcFlag(vehicleId);
        else if (noVehicle()) clearArduFcFlag();
        throw e;
      }
    }, vehicleId);
    if (vehicleId) arduMarkVehicleFcSynced(vehicleId, wps);
    else if (noVehicle()) markArduMissionSynced('fc', wps);
  });
}

/** Set while Kite transfers a mission: the size the FC reports changes before the plan counts as FC-synced. */
const fcTransferBusy = writable(false);
export const arduFcTransferBusy = { subscribe: fcTransferBusy.subscribe };
let arduFcTransfers = 0;

/** Run a transfer under `arduFcTransferBusy`; set the sync flags inside `task`, before it drops. */
export async function withArduFcTransfer<T>(task: () => Promise<T>): Promise<T> {
  arduFcTransfers++;
  fcTransferBusy.set(true);
  try {
    return await task();
  } finally {
    if (--arduFcTransfers === 0) fcTransferBusy.set(false);
  }
}

/** What the FC returned may be a mission the library already holds: same content hash → linked and
 *  DB-synced. */
async function linkDownloadToLibrary(wps: ArduWaypoint[], shown: { id: number; wps: ArduWaypoint[] } | null): Promise<void> {
  if (wps.length === 0) return;
  try {
    // Imported here: the helper imports this store.
    const { findArduLibraryMissionId } = await import('$lib/helpers/missionLibraryArdu');
    const format = get(autopilotSystem) === 'px4' ? 'px4' : 'ardupilot';
    const cls = get(arduVehicleClass);
    let id = await findArduLibraryMissionId(wps, get(settings).flightLogDbPath, format, cls);
    // An entry saved without a class (or with another one) carries a hash this FC's form does not give.
    if (id == null && shown && arduMissionKey(shown.wps, format, cls) === arduMissionKey(wps, format, cls)) id = shown.id;
    if (id == null || get(arduMission) !== wps) return;
    arduLoadedMissionId.set(id);
    markArduMissionSynced('db', wps);
  } catch (e) {
    console.warn('[mission] library lookup after the FC download failed', e);
  }
}

// ── Upload framing ────────────────────────────────────────────────────
/** ArduPilot's `AP_Mission::stored_in_location()` — the mission commands whose x/y/z are a coordinate
 *  (NAV_* incl. GUIDED_ENABLE / PAYLOAD_PLACE, DO_SET_HOME, DO_LAND_START, DO_RETURN_PATH_START,
 *  DO_GO_AROUND, DO_SET_ROI / _LOCATION). RTL (20) is kept in the set so it goes out unchanged. */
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

/** What a MISSION upload sends: to ArduPilot the stored form, so the FC holds exactly what the identity
 *  compares (the planner keeps its own values); to PX4 the planner's values. `cls` must be the FC's
 *  own class, null when not detected: a wrong one drops params the FC would keep. */
export function missionForUpload(wps: readonly ArduWaypoint[], system: 'ardupilot' | 'px4', cls: VehicleClass | null): ArduWaypoint[] {
  return framesForUpload(system === 'px4' ? wps : arduUploadForm(wps, cls));
}

/** The class the connected FC reports, or null (not detected, or not an ArduPilot / PX4 link). */
export function arduFcVehicleClass(): VehicleClass | null {
  const c = get(connection);
  if (c.status !== 'connected' || !c.fcInfo || linkHasMsp(c)) return null;
  return detectVehicleClass(c.fcInfo.fc_variant, c.fcInfo.mav_type);
}

/** Never a 'manual' home: it can mirror a stale INAV launch point. */
export function arduFileHome(wps: ArduWaypoint[]): WplHome | null {
  const h = get(homePosition);
  if (h.set && h.source === 'fc') return { lat: h.lat, lon: h.lon, alt: h.alt };
  const start = launchRules ? arduEffectiveStart(wps, get(arduLaunchPoint)) : null;
  return wplHome(wps, start ? { ...start, alt: 0 } : null);
}

/** The library row's home: the planned start point (ArduPilot only; PX4 keeps none). */
export function arduLibraryHome(system: 'ardupilot' | 'px4', wps: readonly ArduWaypoint[]): LatLon | null {
  return system === 'ardupilot' ? arduEffectiveStart(wps, get(arduLaunchPoint)) : null;
}

export interface ArduAdoptOptions {
  /** Provenance mark of the source; 'none' marks nothing. */
  source: 'file' | 'fc' | 'db' | 'none';
  libraryId?: number | null;
  /** The start point the source carried. */
  home?: LatLon | null;
  /** false: an unset start point stays unseeded (`seedHeld`). */
  seedStart?: boolean;
  /** Ignored while connected, the FC decides then. */
  vehicleClass?: VehicleClass | null;
}

/** Waypoints go in before the start point: the other way round, a first take-off's stored coordinates would
 *  overwrite the home the source carried. `wps` is not cloned: the library lookup compares by identity. */
export function arduAdopt(wps: ArduWaypoint[], opts: ArduAdoptOptions): void {
  if (opts.vehicleClass) setArduVehicleClass(opts.vehicleClass);
  seedHeld = opts.seedStart === false;
  arduWps.set(wps);
  arduResetLaunch(opts.home ?? null);
  arduClearWpSelection();
  arduClearUndoHistory();
  if (opts.source !== 'none') markArduMissionSynced(opts.source, wps);
  arduLoadedMissionId.set(opts.libraryId ?? null);
}

// ── Per-vehicle missions (multi-vehicle) ───────────────────────────────
// The stores above are the ACTIVE vehicle's planner, the others are parked in slots. A vehicle selected
// for the first time starts from a copy of the plan on screen with fresh provenance; with no vehicle
// active the planner stays as it is, and the next vehicle adopts it.
interface ArduMissionSlot {
  wps: ArduWaypoint[];
  syncRefs: SyncRefs;
  loadedId: number | null;
  undo: ArduWaypoint[][];
  redo: ArduWaypoint[][];
  launch: LatLon | null;
}
const arduSlots = new Map<string, ArduMissionSlot>();
let arduSlotOwner: string | null = null;

/** The planned start point parked with another vehicle's plan. */
export function arduParkedLaunch(vehicleId: string): LatLon | null {
  return arduSlots.get(vehicleId)?.launch ?? null;
}

/** Every vehicle's mission (the active one live, the others as parked), for the fleet map layers. */
export const arduMissionsByVehicle = writable<ReadonlyMap<string, ArduWaypoint[]>>(new Map());

/** Per-vehicle plan status for the fleet panel: size + whether it still matches what that aircraft
 *  holds (`fcSynced`) or has unsaved edits (`modified`). Computed from each slot's own snapshots. */
export interface ArduVehicleMissionStatus {
  count: number;
  locationCount: number;
  fcSynced: boolean;
  modified: boolean;
}
export const arduMissionStatusByVehicle = writable<ReadonlyMap<string, ArduVehicleMissionStatus>>(new Map());

function statusFor(wps: ArduWaypoint[], f: SyncFlags): ArduVehicleMissionStatus {
  const count = wps.length;
  const locationCount = wps.filter((w) => cmdHasLocation(w.command)).length;
  return { count, locationCount, fcSynced: f.fc, modified: isModified(count, f) };
}

function publishArduMissions(): void {
  const out = new Map<string, ArduWaypoint[]>();
  const status = new Map<string, ArduVehicleMissionStatus>();
  for (const [id, slot] of arduSlots) {
    out.set(id, slot.wps);
    status.set(id, statusFor(slot.wps, arduProv.flagsOf(slot.syncRefs, slot.wps)));
  }
  if (arduSlotOwner) {
    const live = get(arduMission);
    out.set(arduSlotOwner, live);
    status.set(arduSlotOwner, statusFor(live, arduProv.flags(LIVE, live)));
  }
  arduMissionsByVehicle.set(out);
  arduMissionStatusByVehicle.set(status);
}
arduProvVersion.subscribe(() => publishArduMissions());

/** Record a plan for `vehicleId` (a group upload, or a download that ended after a vehicle switch): the live
 *  planner when it is the active vehicle, else its parked slot. `fcSynced` lights the FC badge for that vehicle.
 *  `fresh`: another mission than the slot held (a download): no library link, the start point is seeded anew. */
export function arduSetVehicleMission(vehicleId: string, wps: ArduWaypoint[], fcSynced: boolean, fresh = false): void {
  if (vehicleId === arduSlotOwner) {
    arduHistory.suspend();
    arduWps.set(cloneWps(wps));
    arduHistory.resume();
    if (fcSynced) markArduMissionSynced('fc', wps);
    return;
  }
  const prev = arduSlots.get(vehicleId);
  const refs: SyncRefs = { ...prev?.syncRefs };
  if (fcSynced) refs.fc = serializeWaypoints(wps); else delete refs.fc;
  // The rule of `syncArduLaunch` for a parked plan: a first take-off that moved takes the start point along.
  const tk = launchRules ? firstTakeoffStored(wps) : null;
  const was = prev ? firstTakeoffStored(prev.wps) : null;
  const launch = fresh ? null : tk && (tk.lat !== was?.lat || tk.lon !== was?.lon) ? tk : (prev?.launch ?? null);
  arduSlots.set(vehicleId, { wps: cloneWps(wps), syncRefs: refs, loadedId: fresh ? null : (prev?.loadedId ?? null), undo: [], redo: [], launch });
  publishArduMissions();
}

/** `vehicleId` holds `wps` now: its FC mark, on the planner or on its parked plan. A parked plan that was
 *  edited meanwhile stays unmarked, the mark compares content. No slot for a vehicle that has none. */
export function arduMarkVehicleFcSynced(vehicleId: string, wps: ArduWaypoint[]): void {
  if (vehicleId === arduSlotOwner) { markArduMissionSynced('fc', wps); return; }
  const slot = arduSlots.get(vehicleId);
  if (!slot) return;
  slot.syncRefs.fc = serializeWaypoints(wps);
  publishArduMissions();
}

/** A failed send to `vehicleId`: what it holds is unknown. Creates no slot for a vehicle that has none. */
export function arduDropVehicleFcFlag(vehicleId: string): void {
  if (vehicleId === arduSlotOwner) { clearArduFcFlag(); return; }
  const refs = arduSlots.get(vehicleId)?.syncRefs;
  if (refs && dropFc(refs)) publishArduMissions();
}

/** The undo arrays are parked as they are, not copied. */
function stashArduSlot(id: string): void {
  const { undo, redo } = arduHistory.stacks();
  arduSlots.set(id, {
    wps: get(arduMission),
    syncRefs: arduProv.snapshot(LIVE),
    loadedId: get(arduLoadedMissionId),
    undo,
    redo,
    launch: get(arduLaunchPoint),
  });
}

function restoreArduSlot(id: string, fromNone: boolean): void {
  const slot = arduSlots.get(id);
  seedHeld = false;
  arduHistory.suspend();
  if (slot) {
    arduWps.set(slot.wps);
    arduResetLaunch(slot.launch);
    arduProv.restore(LIVE, slot.syncRefs);
    arduLoadedMissionId.set(slot.loadedId);
    arduHistory.attach({ undo: slot.undo, redo: slot.redo });
  } else if (fromNone) {
    // (Re)connect with no vehicle before: the plan on screen is the user's working copy — keep its
    // library id, file/db provenance and undo history. Only what this aircraft holds is unknown yet.
    arduWps.set(cloneWps(get(arduMission)));
    arduProv.clearFc();
    // Own copies: the stacks may still be shared with a slot parked at the last disconnect.
    const { undo, redo } = arduHistory.stacks();
    arduHistory.attach({ undo: [...undo], redo: [...redo] });
  } else {
    // First time on this vehicle: keep the plan on screen as its starting point, but nothing is synced yet.
    arduWps.set(cloneWps(get(arduMission)));
    arduProv.clear();
    arduLoadedMissionId.set(null);
    arduHistory.attach({ undo: [], redo: [] });
  }
  arduHistory.resume();
  arduProv.bump();
  arduHistory.refresh();
  arduClearWpSelection();
}

activeVehicleId.subscribe((id) => {
  if (id === arduSlotOwner) return;
  const prevOwner = arduSlotOwner;
  if (prevOwner) stashArduSlot(prevOwner);
  arduSlotOwner = id;
  if (id) restoreArduSlot(id, prevOwner == null);
  publishArduMissions();
});
arduMission.subscribe(() => publishArduMissions());
vehicles.subscribe((known) => {
  if (known.size === 0) {
    // Disconnect-all keeps the slots for a reconnect in the same session, but what each aircraft holds
    // is unknown from here on — drop every parked FC snapshot so no stale "FC" badge survives.
    let cleared = false;
    for (const slot of arduSlots.values()) if (dropFc(slot.syncRefs)) cleared = true;
    if (cleared) publishArduMissions();
    return;
  }
  let changed = false;
  for (const id of [...arduSlots.keys()]) if (!known.has(id) && id !== arduSlotOwner) { arduSlots.delete(id); changed = true; }
  if (changed) publishArduMissions();
});

// Last in the file: the subscribe calls back at once and needs every declaration and subscriber above.
autopilotSystem.subscribe(arduSetLaunchSystem);
