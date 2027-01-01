// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

import { writable, derived, get, type Readable } from 'svelte/store';
import { invoke } from '@tauri-apps/api/core';
import { t } from 'svelte-i18n';
import { connection, linkHasMsp } from './connection';
import { settings } from './settings';
import { missionDbGet } from './flightlog';
import { activeVehicleId, vehicles } from './vehicles';
import { notSentMessage, runMissionTransfer } from './missionTransfer';
import { CMD, cmdHasLocation, wireCommandId, type VehicleClass } from '$lib/helpers/arduCommandCatalog';
import { translateWaypoints } from '$lib/helpers/missionGeo';
import { arduMissionKey, arduUploadForm, framesForUpload, px4UploadForm } from '$lib/helpers/arduStoredForm';
import { firstTakeoffIndices, firstTakeoffStored, placeNewFirstTakeoff, placeFormerFirstTakeoff, arduEffectiveStart, type ArduPosContext, type LatLon } from '$lib/helpers/arduTakeoffAnchor';
import { hasArduAgl } from '$lib/helpers/arduAltRef';
import { resolveArduAgl } from '$lib/helpers/arduAglResolve';
import { nextStartPoint } from '$lib/helpers/startPoint';
import { wrapLng } from '$lib/utils/geo';
import { homePosition } from './home';
import { replayActive } from './missionView';
import { MAV_FRAME_MISSION, detectVehicleClass, type ArduWaypoint } from '$lib/helpers/arduMissionTypes';
import { arduContentText, wplHome, type WplHome } from '$lib/helpers/missionFileArdu';
import { createWpSelection } from '$lib/helpers/missionSelection';
import { createUndoHistory } from '$lib/helpers/missionUndo';
import {
  ORIGIN_FLAGS, createProvenance, dropFc, isModified, type SyncFlag, type SyncFlags, type SyncRefs, type SyncStates,
} from '$lib/helpers/missionProvenance';
import { arduVehicleClass, setArduVehicleClass } from './arduVehicleClass';
import { autopilotSystem } from './autopilotSystem';
import { fcUidFor, forgetTerrainSync } from './terrainSync';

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

/** Planned start point of the ArduPilot / PX4 mission (degrees), one for every vehicle. Kept apart from INAV's
 *  `launchPoint`: each mission has its own. */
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
const arduProv = createProvenance<typeof LIVE, ArduWaypoint>(arduContentText);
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

export const arduMissionSyncStates = derived(
  [arduMission, arduProvVersion],
  ([m]): SyncStates => arduProv.states(LIVE, m),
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

/** Undoable, the confirm dialog promises Ctrl+Z. The FC ref stays: the FC still holds what was cleared. */
export function arduMissionClear(): void {
  arduRecordUndo();
  seedHeld = false;
  arduWps.set([]);
  arduClearWpSelection();
  arduLoadedMissionId.set(null);
  arduProv.assign(LIVE, {}, ORIGIN_FLAGS);
  arduProv.bump();
}

/** The database was replaced, its row ids mean nothing now: no library id and no DB ref, in parked plans and
 *  undo steps too (an undo across a clear would bring one back). */
export function arduForgetLibraryLinks(): void {
  arduLoadedMissionId.set(null);
  arduProv.assign(LIVE, {}, ['db']);
  const forget = (steps: ArduUndoStep[]) => {
    for (const s of steps) {
      s.origin.id = null;
      delete s.origin.refs.db;
    }
  };
  const live = arduHistory.stacks();
  forget(live.undo);
  forget(live.redo);
  for (const slot of arduSlots.values()) {
    slot.loadedId = null;
    delete slot.syncRefs.db;
    forget(slot.undo);
    forget(slot.redo);
  }
  arduProv.bump();
}

/** "Clear" at a system switch: mission, selection, history and provenance (the start point goes with the
 *  mission); not undoable. Parked vehicle slots stay. */
export function arduWipe(): void {
  seedHeld = false;
  arduWps.set([]);
  arduClearWpSelection();
  arduLoadedMissionId.set(null);
  arduProv.clear();
  arduProv.bump();
  arduClearUndoHistory();
}

// ── Planned start point (ArduPilot and PX4; the system store switches the rules, end of file) ──

let launchSystem: 'inav' | 'ardupilot' | 'px4' = 'inav';
/** ArduPilot only: the first take-off and the start point are one place. */
let launchRules = false;
// The last MAVLink system the mission was planned for: a detour over INAV keeps it.
let lastMavSystem: 'ardupilot' | 'px4' | null = null;
/** The system the shared editor's mission belongs to, also while INAV is active. */
export function arduEditorSystem(): 'ardupilot' | 'px4' {
  return lastMavSystem ?? 'ardupilot';
}
/** Between ArduPilot and PX4 the first take-off goes onto the start point (one undo step), the point stays:
 *  on ArduPilot a drag moved only the point, on PX4 the take-off may be a climb-out direction far from it. */
export function arduSetLaunchSystem(system: 'inav' | 'ardupilot' | 'px4'): void {
  const crossed = system !== 'inav' && lastMavSystem != null && lastMavSystem !== system;
  if (system !== 'inav') lastMavSystem = system;
  launchSystem = system;
  launchRules = system === 'ardupilot';
  const lp = get(arduLaunchPoint);
  if (crossed && lp) {
    const wps = get(arduMission);
    const lat = Math.round(lp.lat * 1e7), lon = Math.round(lp.lon * 1e7);
    const firsts = firstTakeoffIndices(wps).filter((i) => wps[i].lat !== lat || wps[i].lon !== lon);
    if (firsts.length > 0) {
      arduRecordUndo();
      arduWps.set(wps.map((w, i) => (firsts.includes(i) ? { ...w, lat, lon } : w)));
    }
  }
  syncArduLaunch();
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

/** The rule of helpers/startPoint.ts, plus on ArduPilot: the point adopts a first take-off's coordinates when
 *  they change (an edit; undo / redo and a load keep it). It is never written into the mission. */
function syncArduLaunch(): void {
  const wps = get(arduMission);
  const cur = get(arduLaunchPoint);
  const put = (p: LatLon | null) => { if (p?.lat !== cur?.lat || p?.lon !== cur?.lon) arduLaunchPoint.set(p); };
  // Dropped while INAV is active too: a point left over from a cleared mission must not come back.
  if (launchSystem === 'inav' && wps.length > 0) return;
  const tk = firstTakeoffStored(wps);
  // Not tracked on PX4, where the take-off is an item of its own.
  if (launchRules || wps.length === 0) {
    const changed = !!tk && (tk.lat !== lastTakeoffStored?.lat || tk.lon !== lastTakeoffStored?.lon);
    lastTakeoffStored = tk;
    if (changed) { put(tk); return; }
  }
  const fw = wps.find((w) => cmdHasLocation(w.command) && (w.lat !== 0 || w.lon !== 0));
  put(nextStartPoint(cur, {
    empty: wps.length === 0, held: seedHeld, home: get(homePosition), takeoff: launchRules ? tk : null,
    firstLocated: fw ? { lat: fw.lat / 1e7, lon: fw.lon / 1e7 } : null,
  }));
}

/** After a load: the start point the source carried (library home, `.plan` planned home, `.waypoints` home
 *  line), else a fresh seed unless `seedHeld`. */
function arduResetLaunch(p: LatLon | null): void {
  // Inside another store's notification the mission store's subscriber runs late: without this the previous
  // mission's take-off makes this one look moved, and its coordinates replace `p`.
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
  arduSelectedWpIndices.update((s) => new Set([...s].filter((i) => i !== index).map((i) => (i > index ? i - 1 : i))));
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

/** Translate the items among `indices` that carry a coordinate, ROI-style points included, by a 1e7-degree
 *  delta: a group drag (Ctrl+A, then drag = the whole mission). One undo step. */
export function arduTranslateWps(indices: ReadonlySet<number>, dLat1e7: number, dLon1e7: number): void {
  if (indices.size === 0 || (dLat1e7 === 0 && dLon1e7 === 0)) return;
  // A first take-off in the moved group takes the start point along.
  const lp = launchRules && firstTakeoffIndices(get(arduMission)).some((i) => indices.has(i)) ? get(arduLaunchPoint) : null;
  arduRecordUndo();
  seedHeld = false;
  arduWps.update(wps => translateWaypoints(wps, dLat1e7, dLon1e7, indices, true));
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

// ── Undo / redo ────────────────────────────────────────────────────────────
// Mutators record BEFORE they change the array; a multi-step action (batch edit, terrain correction)
// wraps them in a begin/end group to make one step. Undo and redo are synchronous.
const cloneWps = (wps: ArduWaypoint[]): ArduWaypoint[] => wps.map(w => ({ ...w }));
/** The start point rides along, a drag of it alone is no step. `origin`: the file / library refs and the
 *  library id, put back only across a clear (`restoreArduStep`). */
interface ArduUndoStep { wps: ArduWaypoint[]; launch: LatLon | null; origin: { refs: SyncRefs; id: number | null } }
const arduHistory = createUndoHistory<ArduUndoStep>(() => ({
  wps: cloneWps(get(arduMission)),
  launch: get(arduLaunchPoint),
  origin: { refs: arduProv.snapshot(LIVE), id: get(arduLoadedMissionId) },
}));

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

/** The point goes in first: the mission's subscriber would seed over an unset one. A plain edit keeps the current
 *  refs (a sync made since holds); empty on one side is a clear, whose origin follows the step. */
function restoreArduStep(snap: ArduUndoStep): void {
  arduHistory.suspend();
  const cur = get(arduLaunchPoint);
  if (snap.launch?.lat !== cur?.lat || snap.launch?.lon !== cur?.lon) arduLaunchPoint.set(snap.launch);
  const acrossClear = snap.wps.length === 0 || get(arduMission).length === 0;
  const now = arduProv.snapshot(LIVE);
  const refsBack = acrossClear && ORIGIN_FLAGS.some((f) => now[f] !== snap.origin.refs[f]);
  if (acrossClear) arduLoadedMissionId.set(snap.origin.id);
  if (refsBack) arduProv.assign(LIVE, snap.origin.refs, ORIGIN_FLAGS);
  lastTakeoffStored = firstTakeoffStored(snap.wps);
  arduWps.set(snap.wps);
  if (refsBack) arduProv.bump();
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
  // Its next upload asks for the terrain pre-sync again.
  forgetTerrainSync(fcUidFor(vehicleId));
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
 *  planner while still none is active. `ctx` places the AGL items, whose ground the upload reads. */
export async function uploadArduMissionToFc(wps: ArduWaypoint[], vehicleId: string | null, ctx: ArduPosContext): Promise<void> {
  const noVehicle = () => vehicleId == null && get(activeVehicleId) == null;
  const { system, cls } = uploadFormFor(vehicleId);
  await withArduFcTransfer(async () => {
    await runMissionTransfer('upload', async () => {
      // Refused before anything is sent: the FC keeps what it holds.
      const waypoints = missionForUpload(await resolvedForUpload(wps, ctx), system, cls);
      try {
        await invoke<void>('ardu_mission_upload', { waypoints, vehicleId });
      } catch (e) {
        const refused = notSentMessage(e);
        if (refused != null) throw refused;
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

/** MISSION_CLEAR_ALL on `vehicleId`; the plan stays. Its FC mark goes after anything that reached the FC:
 *  a refusal or a lost ACK leaves what it holds unknown too. */
export async function clearArduFcMission(vehicleId: string | null): Promise<void> {
  const dropMark = () => {
    if (vehicleId) arduDropVehicleFcFlag(vehicleId);
    else if (get(activeVehicleId) == null) clearArduFcFlag();
  };
  await withArduFcTransfer(() => runMissionTransfer('upload', async () => {
    try {
      await invoke<void>('ardu_mission_clear', { vehicleId });
    } catch (e) {
      const refused = notSentMessage(e);
      if (refused != null) throw refused;
      dropMark();
      throw e;
    }
    dropMark();
  }, vehicleId, true));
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
 *  DB-synced, and the entry's saved home replaces the fresh seed unless the point was moved meanwhile. An entry
 *  with AGL items replaces the download, as on INAV: the FC holds their resolved form. */
async function linkDownloadToLibrary(wps: ArduWaypoint[], shown: { id: number; wps: ArduWaypoint[] } | null): Promise<void> {
  if (wps.length === 0) return;
  const seeded = get(arduLaunchPoint);
  try {
    // Imported here: the helper imports this store.
    const { findArduLibraryMissionId } = await import('$lib/helpers/missionLibraryArdu');
    const format = get(autopilotSystem) === 'px4' ? 'px4' : 'ardupilot';
    const cls = get(arduVehicleClass);
    const dbPath = get(settings).flightLogDbPath;
    let id = await findArduLibraryMissionId(wps, dbPath, format, cls);
    // An entry saved without a class (or with another one) carries a hash this FC's form does not give.
    // Not an entry of the other MAVLink system, loaded into the shared editor.
    if (id == null && shown && arduMissionKey(shown.wps, format, cls) === arduMissionKey(wps, format, cls)
      && (await missionDbGet(shown.id, dbPath))?.format === format) id = shown.id;
    if (id == null || get(arduMission) !== wps) return;
    const row = await missionDbGet(id, dbPath).catch(() => null);
    if (get(arduMission) !== wps) return;
    const home = row?.home_lat != null && row.home_lon != null ? { lat: row.home_lat, lon: row.home_lon } : null;
    const entry = row ? (JSON.parse(row.waypoints_json) as ArduWaypoint[]) : [];
    if (hasArduAgl(entry)) {
      const keep = get(arduLaunchPoint) !== seeded ? get(arduLaunchPoint) : null;
      arduAdopt(entry, { source: 'fc', libraryId: id, home: keep ?? home });
      markArduMissionSynced('db', entry);
      return;
    }
    arduLoadedMissionId.set(id);
    markArduMissionSynced('db', wps);
    if (!home || get(arduLaunchPoint) !== seeded) return;
    arduLaunchPoint.set(home);
  } catch (e) {
    console.warn('[mission] library lookup after the FC download failed', e);
  }
}

// ── Upload framing ────────────────────────────────────────────────────

/** What a MISSION upload sends: to ArduPilot the stored form, so the FC holds exactly what the identity
 *  compares (the planner keeps its own values); to PX4 the planner's values without the params it never
 *  keeps. `cls` must be the FC's own class, null when not detected: a wrong one drops params the FC would keep. */
export function missionForUpload(wps: readonly ArduWaypoint[], system: 'ardupilot' | 'px4', cls: VehicleClass | null): ArduWaypoint[] {
  // Sent unresolved, an AGL number would be flown as a terrain altitude, on PX4 the upload refused.
  if (hasArduAgl(wps)) throw new Error('AGL items must be resolved before an upload (resolvedForUpload)');
  return system === 'px4' ? px4UploadForm(wps) : framesForUpload(arduUploadForm(wps, cls));
}

/** AGL items resolved to AMSL (`resolveArduAgl`); throws, naming the item, where terrain data is missing. */
export async function resolvedForUpload(wps: readonly ArduWaypoint[], ctx: ArduPosContext): Promise<ArduWaypoint[]> {
  const r = await resolveArduAgl(wps, ctx);
  if (r.missing != null) throw new Error(get(t)('mission.noTerrainWp', { values: { number: String(r.missing) } }));
  return r.wps;
}

/** The class the connected FC reports, or null (not detected, or not an ArduPilot / PX4 link). */
export function arduFcVehicleClass(): VehicleClass | null {
  const c = get(connection);
  if (c.status !== 'connected' || !c.fcInfo || linkHasMsp(c)) return null;
  return detectVehicleClass(c.fcInfo.fc_variant, c.fcInfo.mav_type);
}

/** The `.waypoints` home line: the planned start point, else the first located item; never the FC home, which a
 *  load would take as the planned point. */
export function arduFileHome(wps: ArduWaypoint[]): WplHome | null {
  const start = arduLibraryHome(arduEditorSystem(), wps);
  return wplHome(wps, start ? { ...start, alt: 0 } : null);
}

/** The library row's home: the planned start point; on ArduPilot a first take-off's coordinates stand in. */
export function arduLibraryHome(system: 'ardupilot' | 'px4', wps: readonly ArduWaypoint[]): LatLon | null {
  const lp = get(arduLaunchPoint);
  return system === 'ardupilot' ? arduEffectiveStart(wps, lp) : lp;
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
 *  overwrite the home the source carried. `wps` is not cloned: the library lookup compares by identity.
 *  The FC ref stays only when the FC holds exactly this content. */
export function arduAdopt(wps: ArduWaypoint[], opts: ArduAdoptOptions): void {
  if (opts.vehicleClass) setArduVehicleClass(opts.vehicleClass);
  seedHeld = opts.seedStart === false;
  arduProv.assign(LIVE, {}, ORIGIN_FLAGS);
  arduProv.dropFcUnlessSame(LIVE, wps);
  arduWps.set(wps);
  arduResetLaunch(opts.home ?? null);
  arduClearWpSelection();
  arduClearUndoHistory();
  if (opts.source !== 'none') arduProv.mark(LIVE, opts.source, wps);
  arduProv.bump();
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
  undo: ArduUndoStep[];
  redo: ArduUndoStep[];
}
const arduSlots = new Map<string, ArduMissionSlot>();
let arduSlotOwner: string | null = null;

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
 *  Another mission than the slot held (`fresh`, or different content) carries no library link and no file or
 *  library ref. */
export function arduSetVehicleMission(vehicleId: string, wps: ArduWaypoint[], fcSynced: boolean, fresh = false): void {
  const held = vehicleId === arduSlotOwner ? get(arduMission) : arduSlots.get(vehicleId)?.wps;
  fresh ||= held != null && arduContentText(held) !== arduContentText(wps);
  if (vehicleId === arduSlotOwner) {
    arduHistory.suspend();
    if (fresh) {
      arduProv.assign(LIVE, {}, ORIGIN_FLAGS);
      arduLoadedMissionId.set(null);
    }
    arduWps.set(cloneWps(wps));
    arduHistory.resume();
    if (fcSynced) markArduMissionSynced('fc', wps);
    else if (fresh) arduProv.bump();
    return;
  }
  const prev = arduSlots.get(vehicleId);
  const refs: SyncRefs = { ...prev?.syncRefs };
  if (fresh) for (const f of ORIGIN_FLAGS) delete refs[f];
  if (fcSynced) refs.fc = arduContentText(wps); else delete refs.fc;
  arduSlots.set(vehicleId, { wps: cloneWps(wps), syncRefs: refs, loadedId: fresh ? null : (prev?.loadedId ?? null), undo: [], redo: [] });
  publishArduMissions();
}

/** `vehicleId` holds `wps` now: its FC mark, on the planner or on its parked plan. A parked plan that was
 *  edited meanwhile stays unmarked, the mark compares content. No slot for a vehicle that has none. */
export function arduMarkVehicleFcSynced(vehicleId: string, wps: ArduWaypoint[]): void {
  if (vehicleId === arduSlotOwner) { markArduMissionSynced('fc', wps); return; }
  const slot = arduSlots.get(vehicleId);
  if (!slot) return;
  slot.syncRefs.fc = arduContentText(wps);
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
  });
}

/** The start point is global and stays, unless the slot's plan is empty. */
function restoreArduSlot(id: string, fromNone: boolean): void {
  const slot = arduSlots.get(id);
  seedHeld = false;
  arduHistory.suspend();
  if (slot) {
    // Before the set: the slot's take-off is no move, it must not take the start point along.
    lastTakeoffStored = firstTakeoffStored(slot.wps);
    arduWps.set(slot.wps);
    syncArduLaunch();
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
