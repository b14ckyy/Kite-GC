// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// Store sequences of the golden master: drives the exported functions of the INAV and ArduPilot mission
// stores and of the editor facade, and records each step's published events in order plus the state after
// it. Module state is shared in the bundle: every sequence starts from a wipe and leaves no slot behind.

import { get, type Readable } from 'svelte/store';
import {
  WP_FLAG_FBH, WP_FLAG_LAST, WpAction, activeMissionIndex, addMission, allMissionWaypoints, beginUndoGroup, canRedo, canUndo,
  clearFcFlags, clearUndoHistory, clearWpSelection, editMode, endUndoGroup, launchPoint, loadedMissionId, markAllMissionsSynced,
  markMissionSynced, mission, missionAddWp, missionClear, missionCount, missionFlags, missionModified,
  missionRemoveWp, missionSetWaypoints, missionTranslateWps, missionUpdateWp, missionWipe, moveWaypointToMission, redo,
  removeMission, removeSelectedWps, selectWpRange, selectWpSingle, selectedWpIndex, selectedWpIndices, setWpSelection,
  switchMission, tempEditWp, toggleWpSelection, undo, wpListPick, type Waypoint,
} from '$lib/stores/mission';
import {
  arduAddWp, arduAdopt, arduBeginUndoGroup, arduCanRedo, arduCanUndo, arduClearUndoHistory, arduClearWpSelection,
  arduDropVehicleFcFlag, arduEditMode, arduEndUndoGroup, arduLaunchPoint, arduLoadedMissionId, arduMission,
  arduMissionClear, arduMissionFcSynced, arduMissionFlags, arduMissionModified, arduMissionStatusByVehicle,
  arduMissionsByVehicle, arduRedo, arduRemoveWp, arduReplaceWps, arduSelectAllWps, arduSelectWpRange,
  arduSelectWpSingle, arduSelectedWpIndex, arduSelectedWpIndices, arduSetLaunchSystem, arduSetVehicleMission,
  arduSetWpSelection, arduTempEditWp, arduToggleWpSelection, arduTranslateWps, arduUndo, arduUpdateWp, arduWipe, arduLibraryHome, arduFileHome,
  arduWpListPick, clearArduFcFlag, markArduMissionSynced, type ArduWaypoint,
} from '$lib/stores/missionArdupilot';
import { editorFor, type FlownMission, type LibraryTarget } from '$lib/stores/missionEditor';
import { autopilotSystem, writeAutopilotSystem } from '$lib/stores/autopilotSystem';
import { missionContentHash } from '$lib/helpers/missionLibrary';
import { setLibraryRows } from './mission-golden-tauri';
import { frameMissionSignal } from '$lib/stores/mapCamera';
import type { LibraryMission } from '$lib/stores/flightlogTypes';
import { activeVehicleId, vehicles, type VehicleSummary } from '$lib/stores/vehicles';
import { connection, type ConnectionStatus } from '$lib/stores/connection';
import { clearHome, homePosition } from '$lib/stores/home';
import { telemetry } from '$lib/stores/telemetry';
import { startMarker, startReference } from '$lib/stores/startPoint';
import { replayActive } from '$lib/stores/missionView';
import { loadMavFileToMap } from '$lib/controllers/missionLoad';
import { arduAglIndices, withArduRef } from '$lib/helpers/arduAltRef';

type Section = Record<string, unknown>;

interface Probe { name: string; listen(cb: (v: unknown) => void): () => void }

function probe<T>(name: string, store: Readable<T>, fmt: (v: T) => unknown = (v) => v): Probe {
  return { name, listen: (cb) => store.subscribe((v) => cb(fmt(v))) };
}

/** Subscribes in the order given; the call each subscribe makes at once is not an event. */
class Recorder {
  private events: [string, unknown][] = [];
  private readonly steps: Section[] = [];
  private readonly unsubs: (() => void)[] = [];

  constructor(probes: Probe[], private readonly stateOf: () => Section) {
    for (const p of probes) {
      let live = false;
      this.unsubs.push(p.listen((v) => { if (live) this.events.push([p.name, v]); }));
      live = true;
    }
  }

  async step(label: string, fn: () => unknown, withEvents = true): Promise<void> {
    this.events = [];
    const extra = await fn();
    const entry: Section = { step: label };
    if (withEvents) entry.events = this.events;
    if (extra !== undefined) entry.result = extra;
    entry.state = this.stateOf();
    this.steps.push(entry);
  }

  stop(): Section[] {
    for (const u of this.unsubs) u();
    return this.steps;
  }
}

// Sets keep their insertion order (the normaliser would sort them).
const order = (s: ReadonlySet<number>): number[] => [...s];

const arduText = (wps: readonly ArduWaypoint[]): string[] => wps.map((w) =>
  `${w.command}/${w.frame} ${w.param1},${w.param2},${w.param3},${w.param4} ${w.lat},${w.lon},${w.alt}${w.autocontinue ? '' : ' manual'}`);

const inavText = (wps: readonly Waypoint[]): string[] => wps.map((w) =>
  `#${w.number} ${w.action} ${w.lat},${w.lon},${w.altitude} p${w.p1},${w.p2},${w.p3} f${w.flag} m${w.alt_mode ?? 0}`);

const ap = (command: number, k: number, alt = 50): ArduWaypoint => ({
  command, frame: 3, param1: 0, param2: 0, param3: 0, param4: 0,
  lat: -353620000 + k * 1000, lon: 1491640000 + k * 1000, alt, autocontinue: true,
});
const WP = 16;
const TAKEOFF = 22;
const DO_SPEED = 178;

const iv = (k: number): [number, number, number] => [470000000 + k * 1000, 80000000 + k * 1000, 5000 + k * 100];
const addInav = (k: number) => missionAddWp(WpAction.Waypoint, ...iv(k));

const fakeVehicle = (id: string): VehicleSummary => ({
  vehicleId: id, linkId: 1, sysid: 1, compid: 1, fcVariant: 'ArduPlane', platformType: 0, mavType: 1,
  protocol: 'MAVLink', primary: true, fcUid: null, fcVersion: null, name: id, lastSeen: 0,
});
const setVehicles = (ids: string[]) => vehicles.set(new Map(ids.map((id) => [id, fakeVehicle(id)])));

const setConnection = (status: ConnectionStatus) => connection.update((c) => ({ ...c, status }));

function resetArdu(): void {
  arduSetLaunchSystem('ardupilot');
  arduWipe();
  arduEditMode.set(false);
  arduTempEditWp.set(null);
}

async function resetInav(): Promise<void> {
  await missionWipe();
  editMode.set(false);
  tempEditWp.set(null);
}

/** Leaves no slot behind: a non-empty `vehicles` deletes the slot of every vehicle it lacks. */
function dropVehicleSlots(): void {
  activeVehicleId.set(null);
  setVehicles(['(none)']);
  setVehicles([]);
}

// ── 1. Selection ─────────────────────────────────────────────────────────────

async function inavSelection(): Promise<Section[]> {
  await resetInav();
  const r = new Recorder([
    probe('selectedWpIndex', selectedWpIndex),
    probe('selectedWpIndices', selectedWpIndices, order),
    probe('tempEditWp', tempEditWp),
  ], () => ({
    selectedWpIndex: get(selectedWpIndex), selectedWpIndices: order(get(selectedWpIndices)), tempEditWp: get(tempEditWp),
  }));
  await r.step('single 2', () => selectWpSingle(2));
  await r.step('pencil on 2', () => tempEditWp.set(2));
  await r.step('single 2 again: primary unchanged', () => selectWpSingle(2));
  await r.step('single 3: primary changes', () => selectWpSingle(3));
  await r.step('toggle 5 in', () => toggleWpSelection(5));
  await r.step('toggle 7 in', () => toggleWpSelection(7));
  await r.step('toggle 3 out', () => toggleWpSelection(3));
  await r.step('toggle 5 out: one member left', () => toggleWpSelection(5));
  await r.step('pencil on 7', () => tempEditWp.set(7));
  await r.step('toggle 7 out: none left', () => toggleWpSelection(7));
  await r.step('range 2..5', () => selectWpRange(2, 5));
  await r.step('range 5..2', () => selectWpRange(5, 2));
  await r.step('range 4..4', () => selectWpRange(4, 4));
  await r.step('pencil on 4', () => tempEditWp.set(4));
  await r.step('edit mode on', () => editMode.set(true));
  await r.step('edit mode off', () => editMode.set(false));
  await r.step('pencil on 4 again', () => tempEditWp.set(4));
  await r.step('active mission index changes', () => activeMissionIndex.set(2));
  await r.step('active mission index back', () => activeMissionIndex.set(1));
  await r.step('clear', () => clearWpSelection());
  await r.step('clear again', () => clearWpSelection());
  await r.step('list pick object', () => ({ ...wpListPick }));
  return r.stop();
}

async function arduSelection(): Promise<Section[]> {
  resetArdu();
  arduAdopt([ap(WP, 0), ap(WP, 1), ap(WP, 2), ap(WP, 3), ap(WP, 4)], { source: 'none' });
  const r = new Recorder([
    probe('arduSelectedWpIndex', arduSelectedWpIndex),
    probe('arduSelectedWpIndices', arduSelectedWpIndices, order),
    probe('arduTempEditWp', arduTempEditWp),
  ], () => ({
    arduSelectedWpIndex: get(arduSelectedWpIndex), arduSelectedWpIndices: order(get(arduSelectedWpIndices)),
    arduTempEditWp: get(arduTempEditWp),
  }));
  await r.step('single 2', () => arduSelectWpSingle(2));
  await r.step('pencil on 2', () => arduTempEditWp.set(2));
  await r.step('single 2 again: primary unchanged', () => arduSelectWpSingle(2));
  await r.step('single 3: primary changes', () => arduSelectWpSingle(3));
  await r.step('toggle 0 in', () => arduToggleWpSelection(0));
  await r.step('toggle 4 in', () => arduToggleWpSelection(4));
  await r.step('toggle 3 out', () => arduToggleWpSelection(3));
  await r.step('toggle 0 out: one member left', () => arduToggleWpSelection(0));
  await r.step('pencil on 4', () => arduTempEditWp.set(4));
  await r.step('toggle 4 out: none left', () => arduToggleWpSelection(4));
  await r.step('range 1..3', () => arduSelectWpRange(1, 3));
  await r.step('range 3..1', () => arduSelectWpRange(3, 1));
  await r.step('range 2..2', () => arduSelectWpRange(2, 2));
  await r.step('pencil on 2', () => arduTempEditWp.set(2));
  await r.step('edit mode on', () => arduEditMode.set(true));
  await r.step('edit mode off', () => arduEditMode.set(false));
  await r.step('select all', () => arduSelectAllWps());
  await r.step('set 4, 1, 3', () => arduSetWpSelection([4, 1, 3]));
  await r.step('set 2', () => arduSetWpSelection([2]));
  await r.step('set 2 again', () => arduSetWpSelection(new Set([2])));
  await r.step('set empty', () => arduSetWpSelection([]));
  await r.step('single 1, then clear', () => { arduSelectWpSingle(1); arduClearWpSelection(); });
  await r.step('list pick object', () => ({ ...arduWpListPick }));
  return r.stop();
}

// ── 2. ArduPilot undo ────────────────────────────────────────────────────────

function arduUndoState(): Section {
  return {
    mission: arduText(get(arduMission)), arduCanUndo: get(arduCanUndo), arduCanRedo: get(arduCanRedo),
    arduSelectedWpIndex: get(arduSelectedWpIndex), arduSelectedWpIndices: order(get(arduSelectedWpIndices)),
    arduLaunchPoint: get(arduLaunchPoint),
  };
}

function arduUndoProbes(): Probe[] {
  return [
    probe('arduMission', arduMission, arduText),
    probe('arduCanUndo', arduCanUndo),
    probe('arduCanRedo', arduCanRedo),
    probe('arduSelectedWpIndex', arduSelectedWpIndex),
    probe('arduSelectedWpIndices', arduSelectedWpIndices, order),
    probe('arduLaunchPoint', arduLaunchPoint),
  ];
}

function countSteps(canStep: () => boolean, stepOnce: () => void): number {
  let n = 0;
  while (canStep() && n < 1000) { stepOnce(); n++; }
  return n;
}

async function arduUndoSequence(): Promise<Section[]> {
  resetArdu();
  const r = new Recorder(arduUndoProbes(), arduUndoState);
  await r.step('adopt two waypoints', () => arduAdopt([ap(WP, 0), ap(WP, 1)], { source: 'none' }));
  await r.step('add', () => arduAddWp(ap(WP, 2)));
  await r.step('update 1', () => arduUpdateWp(1, ap(WP, 11, 80)));
  await r.step('select 2, remove 0', () => { arduSelectWpSingle(2); arduRemoveWp(0); });
  await r.step('replace', () => arduReplaceWps([ap(WP, 5), ap(DO_SPEED, 0), ap(WP, 6)]));
  await r.step('group of three edits', () => {
    arduBeginUndoGroup();
    arduAddWp(ap(WP, 7));
    arduUpdateWp(0, ap(WP, 8));
    arduRemoveWp(1);
    arduEndUndoGroup();
  });
  await r.step('undo the group', () => arduUndo());
  await r.step('redo the group', () => arduRedo());
  await r.step('unbalanced end, then add', () => { arduEndUndoGroup(); arduAddWp(ap(WP, 9)); });
  await r.step('undo', () => arduUndo());
  await r.step('undo', () => arduUndo());
  await r.step('redo', () => arduRedo());
  await r.step('undo', () => arduUndo());
  await r.step('new edit after undo empties redo', () => arduAddWp(ap(WP, 10)));
  await r.step('redo with an empty stack', () => arduRedo());
  await r.step('clear history', () => arduClearUndoHistory());
  await r.step('undo with an empty stack', () => arduUndo());
  await r.step('55 adds, then every undo and every redo', () => {
    for (let k = 0; k < 55; k++) arduAddWp(ap(WP, 100 + k));
    const length = get(arduMission).length;
    const undos = countSteps(() => get(arduCanUndo), arduUndo);
    const afterUndo = get(arduMission).length;
    const redos = countSteps(() => get(arduCanRedo), arduRedo);
    return { length, undos, afterUndo, redos, afterRedo: get(arduMission).length };
  }, false);
  await r.step('clear history while a group is open, then add', () => {
    arduClearUndoHistory();
    arduBeginUndoGroup();
    arduClearUndoHistory();
    arduAddWp(ap(WP, 200));
  });
  await r.step('undo', () => arduUndo());
  await r.step('clear mission', () => arduMissionClear());
  await r.step('undo the clear', () => arduUndo());

  await r.step('adopt take-off and waypoint', () => arduAdopt([ap(TAKEOFF, 20, 30), ap(WP, 21)], { source: 'none' }));
  await r.step('drag the first take-off', () => arduUpdateWp(0, ap(TAKEOFF, 25, 30)));
  await r.step('undo the drag: the start point goes back with it', () => arduUndo());
  await r.step('redo the drag', () => arduRedo());
  await r.step('move the start point', () => arduLaunchPoint.set({ lat: -35.3, lon: 149.1 }));
  await r.step('undo after the move: the point the step holds', () => arduUndo());
  await r.step('translate the take-off', () => arduTranslateWps(new Set([0]), 2000, -1000));
  await r.step('undo the translation', () => arduUndo());
  await r.step('redo the translation', () => arduRedo());

  // `arduSetVehicleMission` reaches the live planner only for the active vehicle.
  setVehicles(['V1']);
  await r.step('vehicle V1 becomes active', () => activeVehicleId.set('V1'));
  await r.step('add on V1', () => arduAddWp(ap(WP, 40)));
  await r.step('fleet record for the active vehicle', () => arduSetVehicleMission('V1', [ap(WP, 41), ap(WP, 42)], false));
  await r.step('fleet record for the active vehicle, FC synced', () => arduSetVehicleMission('V1', [ap(WP, 43)], true));
  await r.step('undo after the records', () => arduUndo());
  await r.step('redo', () => arduRedo());
  const steps = r.stop();
  dropVehicleSlots();
  return steps;
}

// ── 3. ArduPilot provenance ──────────────────────────────────────────────────

async function arduProvenance(): Promise<Section[]> {
  resetArdu();
  const r = new Recorder([
    probe('arduMissionFlags', arduMissionFlags),
    probe('arduMissionModified', arduMissionModified),
    probe('arduMissionFcSynced', arduMissionFcSynced),
    probe('arduLoadedMissionId', arduLoadedMissionId),
  ], () => ({
    mission: arduText(get(arduMission)), arduMissionFlags: get(arduMissionFlags),
    arduMissionModified: get(arduMissionModified), arduMissionFcSynced: get(arduMissionFcSynced),
    arduLoadedMissionId: get(arduLoadedMissionId),
  }));
  const m1 = [ap(TAKEOFF, 0), ap(WP, 1), ap(WP, 2)];
  await r.step('mark file on the empty mission', () => markArduMissionSynced('file', []));
  await r.step('adopt from a file', () => arduAdopt(m1, { source: 'file' }));
  await r.step('mark db', () => markArduMissionSynced('db', get(arduMission)));
  await r.step('edit', () => arduAddWp(ap(WP, 3)));
  await r.step('undo back to the synced content', () => arduUndo());
  await r.step('mark fc', () => markArduMissionSynced('fc', get(arduMission)));
  await r.step('clear fc', () => clearArduFcFlag());
  await r.step('clear fc without one', () => clearArduFcFlag());
  await r.step('mark fc again', () => markArduMissionSynced('fc', get(arduMission)));
  await r.step('connecting', () => setConnection('connecting'));
  await r.step('connected', () => setConnection('connected'));
  await r.step('connection lost', () => setConnection('error'));
  await r.step('disconnected', () => setConnection('disconnected'));
  await r.step('mark fc with other content', () => markArduMissionSynced('fc', [ap(WP, 9)]));
  await r.step('clear the mission', () => arduMissionClear());
  await r.step('undo the clear', () => arduUndo());
  await r.step('adopt from the FC', () => arduAdopt([ap(WP, 5)], { source: 'fc' }));
  await r.step('adopt from the library', () => arduAdopt(m1, { source: 'db', libraryId: 7 }));
  await r.step('adopt marking nothing', () => arduAdopt([ap(WP, 6)], { source: 'none' }));
  await r.step('adopt the first content again, marking nothing', () => arduAdopt([...m1], { source: 'none' }));
  await r.step('wipe', () => arduWipe());
  await r.step('adopt the first content after the wipe', () => arduAdopt([...m1], { source: 'none' }));
  return r.stop();
}

// ── 4. ArduPilot vehicle slots ───────────────────────────────────────────────

async function arduVehicleSlots(): Promise<Section[]> {
  resetArdu();
  const byVehicle = (m: ReadonlyMap<string, ArduWaypoint[]>) => [...m].map(([id, wps]) => [id, arduText(wps)]);
  const statusOf = (m: ReadonlyMap<string, unknown>) => [...m];
  const r = new Recorder([
    probe('arduMission', arduMission, arduText),
    probe('arduMissionFlags', arduMissionFlags),
    probe('arduLoadedMissionId', arduLoadedMissionId),
    probe('arduCanUndo', arduCanUndo),
    probe('arduCanRedo', arduCanRedo),
    probe('arduLaunchPoint', arduLaunchPoint),
    probe('arduMissionsByVehicle', arduMissionsByVehicle, byVehicle),
    probe('arduMissionStatusByVehicle', arduMissionStatusByVehicle, statusOf),
  ], () => ({
    activeVehicleId: get(activeVehicleId), mission: arduText(get(arduMission)), arduMissionFlags: get(arduMissionFlags),
    arduLoadedMissionId: get(arduLoadedMissionId), arduCanUndo: get(arduCanUndo), arduCanRedo: get(arduCanRedo),
    arduLaunchPoint: get(arduLaunchPoint), arduMissionsByVehicle: byVehicle(get(arduMissionsByVehicle)),
    arduMissionStatusByVehicle: statusOf(get(arduMissionStatusByVehicle)),
  }));
  await r.step('offline plan from the library, two edits, one undo, all three marks', () => {
    arduAdopt([ap(TAKEOFF, 0), ap(WP, 1)], { source: 'file', libraryId: 11 });
    arduAddWp(ap(WP, 2));
    arduAddWp(ap(WP, 3));
    arduUndo();
    for (const f of ['fc', 'file', 'db'] as const) markArduMissionSynced(f, get(arduMission));
  });
  await r.step('vehicles A and B known', () => setVehicles(['A', 'B']));
  await r.step('none to A', () => activeVehicleId.set('A'));
  await r.step('redo on A: the history came along', () => arduRedo());
  await r.step('undo on A', () => arduUndo());
  await r.step('edit on A, mark fc, move the start point', () => {
    arduAddWp(ap(WP, 4));
    markArduMissionSynced('fc', get(arduMission));
    arduLaunchPoint.set({ lat: -35.31, lon: 149.11 });
  });
  await r.step('A to B, first time', () => activeVehicleId.set('B'));
  await r.step('edit on B', () => arduRemoveWp(1));
  await r.step('B to A', () => activeVehicleId.set('A'));
  await r.step('undo on A after the switch back', () => arduUndo());
  await r.step('redo on A', () => arduRedo());
  await r.step('fleet record for parked B, FC synced', () => arduSetVehicleMission('B', [ap(WP, 30), ap(WP, 31)], true));
  await r.step('drop the FC mark of parked B', () => arduDropVehicleFcFlag('B'));
  await r.step('drop the FC mark of C, which has no slot', () => arduDropVehicleFcFlag('C'));
  await r.step('drop the FC mark of active A', () => arduDropVehicleFcFlag('A'));
  await r.step('fleet record for unknown C', () => arduSetVehicleMission('C', [ap(WP, 32)], false));
  await r.step('fleet record for parked B again, FC synced', () => arduSetVehicleMission('B', [ap(WP, 33)], true));
  await r.step('A to B: the record cleared its history', () => activeVehicleId.set('B'));
  await r.step('B to A', () => activeVehicleId.set('A'));
  await r.step('vehicles empty: parked FC marks drop, slots stay', () => setVehicles([]));
  await r.step('A to none', () => activeVehicleId.set(null));
  await r.step('two offline edits', () => { arduAddWp(ap(WP, 50)); arduAddWp(ap(WP, 51)); });
  await r.step('only A known: the other slots go', () => setVehicles(['A']));
  await r.step('B known again', () => setVehicles(['A', 'B']));
  await r.step('none to B, without a slot', () => activeVehicleId.set('B'));
  await r.step('edit on B', () => arduAddWp(ap(WP, 52)));
  await r.step('B to A, from its slot', () => activeVehicleId.set('A'));
  await r.step('undo on A', () => arduUndo());
  await r.step('undo on A', () => arduUndo());
  await r.step('undo on A', () => arduUndo());
  await r.step('A to B, from its slot', () => activeVehicleId.set('B'));
  await r.step('undo on B', () => arduUndo());
  await r.step('B gone from vehicles while active', () => setVehicles(['A']));
  await r.step('B to A', () => activeVehicleId.set('A'));
  await r.step('A to B: stashed after the prune, so from its slot', () => activeVehicleId.set('B'));
  await r.step('B to A again', () => activeVehicleId.set('A'));
  await r.step('fleet record for parked B: its first take-off moved', () =>
    arduSetVehicleMission('B', [ap(TAKEOFF, 40), ap(WP, 41)], true));
  await r.step('A to B: one start point, it stays', () => activeVehicleId.set('B'));
  await r.step('B to A: the start point stays', () => activeVehicleId.set('A'));
  await r.step('fleet record for parked B: same take-off, other waypoints', () =>
    arduSetVehicleMission('B', [ap(TAKEOFF, 40), ap(WP, 42)], false));
  await r.step('move the start point on A, then A to B: the moved point stays', () => {
    arduLaunchPoint.set({ lat: -35.2, lon: 149.2 });
    activeVehicleId.set('B');
  });
  const steps = r.stop();
  dropVehicleSlots();
  return steps;
}

// ── 5. INAV provenance and tabs ──────────────────────────────────────────────

function inavState(): Section {
  return {
    activeMissionIndex: get(activeMissionIndex), missionCount: get(missionCount),
    missions: allMissionWaypoints().map(inavText), missionFlags: get(missionFlags),
    missionModified: get(missionModified), canUndo: get(canUndo), canRedo: get(canRedo),
    selectedWpIndex: get(selectedWpIndex), selectedWpIndices: order(get(selectedWpIndices)),
    loadedMissionId: get(loadedMissionId),
  };
}

// Numbered and flagged the way Rust returns a mission, so a tab switch (`normalizeSlot`) keeps the content.
const inavWps = (...ks: number[]): Waypoint[] => ks.map((k, i) => {
  const [lat, lon, altitude] = iv(k);
  const flag = i === ks.length - 1 ? WP_FLAG_LAST : 0;
  return { number: i + 1, action: WpAction.Waypoint, lat, lon, altitude, p1: 0, p2: 0, p3: 0, flag, alt_mode: 0 };
});

async function inavProvenance(): Promise<Section[]> {
  await resetInav();
  const setContent = (wps: Waypoint[]) => mission.update((m) => ({ ...m, waypoints: wps }));
  const r = new Recorder([
    probe('missionFlags', missionFlags),
    probe('missionModified', missionModified),
    probe('activeMissionIndex', activeMissionIndex),
    probe('missionCount', missionCount),
  ], inavState);
  await r.step('mark file on the empty mission', () => markMissionSynced('file'));
  await r.step('content set', () => setContent(inavWps(1, 2)));
  await r.step('mark file', () => markMissionSynced('file'));
  await r.step('mark fc', () => markMissionSynced('fc'));
  await r.step('content edited', () => setContent(inavWps(1, 2, 3)));
  await r.step('content back', () => setContent(inavWps(1, 2)));
  await r.step('second tab', () => addMission());
  await r.step('switch to tab 2', () => switchMission(2));
  await r.step('content on tab 2', () => setContent(inavWps(5)));
  await r.step('mark fc on tab 2: tab 1 loses fc', () => markMissionSynced('fc'));
  await r.step('mark db on tab 2', () => markMissionSynced('db'));
  await r.step('switch to tab 1', () => switchMission(1));
  await r.step('switch to tab 2', () => switchMission(2));
  await r.step('clear fc', () => clearFcFlags());
  await r.step('mark all file', () => markAllMissionsSynced('file'));
  await r.step('mark all fc', () => markAllMissionsSynced('fc'));
  await r.step('switch to tab 1', () => switchMission(1));
  await r.step('connected', () => setConnection('connected'));
  await r.step('disconnected: fc drops', () => setConnection('disconnected'));
  await r.step('switch to tab 2', () => switchMission(2));
  await r.step('active index set without a switch', () => activeMissionIndex.set(1));
  await r.step('active index back', () => activeMissionIndex.set(2));
  return r.stop();
}

// ── 6. INAV undo across tabs ─────────────────────────────────────────────────

async function inavUndo(): Promise<Section[]> {
  await resetInav();
  const r = new Recorder([
    probe('mission', mission, (m) => inavText(m.waypoints)),
    probe('activeMissionIndex', activeMissionIndex),
    probe('missionCount', missionCount),
    probe('missionFlags', missionFlags),
    probe('canUndo', canUndo),
    probe('canRedo', canRedo),
    probe('selectedWpIndex', selectedWpIndex),
    probe('selectedWpIndices', selectedWpIndices, order),
  ], inavState);
  await r.step('two waypoints on tab 1', async () => { await addInav(1); await addInav(2); });
  await r.step('add tab 2', () => addMission());
  await r.step('switch to tab 2', () => switchMission(2));
  await r.step('two waypoints on tab 2', async () => { await addInav(3); await addInav(4); });
  await r.step('add tab 3, switch, one waypoint', async () => { addMission(); await switchMission(3); await addInav(5); });
  await r.step('marks: 1 file, 2 db + fc, 3 file', async () => {
    await switchMission(1); markMissionSynced('file');
    await switchMission(2); markMissionSynced('db'); markMissionSynced('fc');
    await switchMission(3); markMissionSynced('file');
    await switchMission(1);
  });
  await r.step('remove tab 2 while on tab 1', () => removeMission(2));
  await r.step('switch to the new tab 2: its marks came along', () => switchMission(2));
  await r.step('undo the removal', () => undo());
  await r.step('switch to tab 2: marks back without fc', () => switchMission(2));
  await r.step('redo the removal', () => redo());
  await r.step('undo again', () => undo());
  await r.step('edit on tab 1, then switch to tab 3', async () => { await switchMission(1); await addInav(6); await switchMission(3); });
  await r.step('undo across the switch', () => undo());
  await r.step('redo across the switch', () => redo());
  await r.step('edit on tab 3, mark file', async () => { await addInav(11); markMissionSynced('file'); });
  await r.step('undo the edit: current marks kept', () => undo());
  await r.step('redo: the file mark matches again', () => redo());
  await r.step('group: add, update, remove', async () => {
    beginUndoGroup();
    try {
      await addInav(7);
      await missionUpdateWp(0, { ...inavWps(8)[0] });
      await missionRemoveWp(1);
    } finally {
      endUndoGroup();
    }
  });
  await r.step('undo the group', () => undo());
  await r.step('redo the group', () => redo());
  await r.step('select 0 and 1, remove the selection', async () => { selectWpRange(0, 1); await removeSelectedWps(); });
  await r.step('undo the removal of the selection', () => undo());
  await r.step('move waypoint 0 to tab 2', () => moveWaypointToMission(0, 2));
  await r.step('undo the move', () => undo());
  await r.step('unbalanced end, then add', async () => { endUndoGroup(); await addInav(9); });
  await r.step('undo', () => undo());
  await r.step('clear history while a group is open, then add', async () => {
    clearUndoHistory();
    beginUndoGroup();
    clearUndoHistory();
    await addInav(10);
  });
  await r.step('undo', () => undo());
  await r.step('clear the mission', () => missionClear());
  await r.step('undo the clear', () => undo());
  await r.step('remove the only tab', async () => { await removeMission(3); await removeMission(2); return removeMission(1); });
  await r.step('undo', () => undo());
  await r.step('55 adds, then every undo and every redo', async () => {
    clearUndoHistory();
    for (let k = 0; k < 55; k++) await addInav(100 + k);
    const length = get(mission).waypoints.length;
    let undos = 0;
    while (get(canUndo) && undos < 1000) { await undo(); undos++; }
    const afterUndo = get(mission).waypoints.length;
    let redos = 0;
    while (get(canRedo) && redos < 1000) { await redo(); redos++; }
    return { length, undos, afterUndo, redos, afterRedo: get(mission).waypoints.length };
  }, false);
  await r.step('wipe', () => missionWipe());
  return r.stop();
}

// ── 7. The MissionEditor facade ──────────────────────────────────────────────

function libraryRow(id: number, format: string, wps: unknown[], home: { lat: number; lon: number } | null = null): LibraryMission {
  return {
    id, content_hash: `h${id}`, name: `row ${id}`, format, waypoints_json: JSON.stringify(wps), source_xml: null,
    wp_count: wps.length, total_distance_m: null, alt_diff_m: null, max_alt_m: null, min_alt_m: null,
    bndbox_min_lat: null, bndbox_min_lon: null, bndbox_max_lat: null, bndbox_max_lon: null, location_name: null,
    created_at: '', notes: null, home_lat: home?.lat ?? null, home_lon: home?.lon ?? null, vehicle_class: null,
    extra_json: null,
  };
}

async function facadeSequence(): Promise<Section[]> {
  await resetInav();
  resetArdu();
  launchPoint.set(null);
  const inav = editorFor('inav');
  const mav = editorFor('ardupilot');
  const r = new Recorder([
    probe('frame', frameMissionSignal, () => 'framed'),
    probe('inavCount', inav.count),
    probe('inavFlags', inav.flags),
    probe('inavLoadedId', inav.loadedId),
    probe('launchPoint', launchPoint),
    probe('mavCount', mav.count),
    probe('mavFlags', mav.flags),
    probe('mavLoadedId', mav.loadedId),
    probe('arduLaunchPoint', arduLaunchPoint),
    probe('editMode', editMode),
    probe('tempEditWp', tempEditWp),
    probe('arduEditMode', arduEditMode),
    probe('arduTempEditWp', arduTempEditWp),
  ], () => ({
    ...inavState(), launchPoint: get(launchPoint), editMode: get(editMode), tempEditWp: get(tempEditWp),
    arduMission: arduText(get(arduMission)), arduMissionFlags: get(arduMissionFlags),
    arduLoadedMissionId: get(arduLoadedMissionId), arduLaunchPoint: get(arduLaunchPoint),
    arduEditMode: get(arduEditMode), arduTempEditWp: get(arduTempEditWp),
  }));
  const isEmpty = () => ({
    inav: { screen: inav.isEmpty('screen'), all: inav.isEmpty('all') },
    mav: { screen: mav.isEmpty('screen'), all: mav.isEmpty('all') },
  });
  const plain = libraryRow(21, 'inav', inavWps(1, 2, 3), { lat: 47.1, lon: 8.1 });
  const set = libraryRow(22, 'inav', [...inavWps(4, 5), ...inavWps(6, 7)]);
  const takeoffFirst = [ap(TAKEOFF, 0, 30), ap(WP, 1), ap(WP, 2)];
  const ardu = libraryRow(23, 'ardupilot', takeoffFirst, { lat: -35.3, lon: 149.1 });
  const arduNoHome = libraryRow(24, 'ardupilot', takeoffFirst);

  await r.step('one editor for ArduPilot and PX4', () => ({
    same: editorFor('px4') === mav, inavFamily: inav.family, mavFamily: mav.family,
  }));
  await r.step('empty', isEmpty);
  await r.step('INAV plain row', () => inav.loadLibrary(plain));
  await r.step('INAV set of two', () => inav.loadLibrary(set));
  await r.step('INAV replay with a flight start', () => inav.loadLibrary(plain, { replay: true }));
  await r.step('INAV replay of the set, no start, no home', () => inav.loadLibrary(set, { replay: true }));
  await r.step('ArduPilot row with a home and a first take-off', () => mav.loadLibrary(ardu));
  await r.step('the same row in a replay', () => mav.loadLibrary(ardu, { replay: true }));
  await r.step('ArduPilot row without a home', () => mav.loadLibrary(arduNoHome));
  await r.step('the same row in a replay: no seed', () => mav.loadLibrary(arduNoHome, { replay: true }));
  await r.step('both loaded', isEmpty);
  await r.step('third INAV tab open, empty', async () => { addMission(); await switchMission(3); return isEmpty(); });
  await r.step('end editing: INAV in edit mode, ArduPilot with the view-mode editor open', () => {
    editMode.set(true);
    tempEditWp.set(1);
    arduSelectWpSingle(1);
    arduTempEditWp.set(1);
    const before = {
      editMode: get(editMode), tempEditWp: get(tempEditWp), arduEditMode: get(arduEditMode), arduTempEditWp: get(arduTempEditWp),
    };
    inav.endEditing();
    mav.endEditing();
    return before;
  });
  await r.step('ArduPilot wipe', () => {
    const done = mav.wipe();
    const emptyAtReturn = get(arduMission).length === 0;
    return done.then(() => ({ emptyAtReturn, ...isEmpty() }));
  });
  await r.step('INAV wipe', async () => { await inav.wipe(); return isEmpty(); });
  return r.stop();
}

// ── 8. Library targets of the facade ─────────────────────────────────────────

async function describeTarget(t: LibraryTarget): Promise<Section> {
  const i = await t.buildInput('name', 'notes');
  return {
    empty: t.empty, overwriteId: await t.overwriteId(''),
    input: {
      content_hash: i.content_hash, format: i.format, home: [i.home_lat, i.home_lon], vehicle_class: i.vehicle_class,
      wp_count: i.wp_count, name: i.name, notes: i.notes,
    },
  };
}

const flownInfo = (f: FlownMission): Section => ({ system: f.system, empty: f.empty, fc: f.fc });

async function facadeLibrarySequence(): Promise<Section[]> {
  const system = get(autopilotSystem);
  setConnection('disconnected');
  await resetInav();
  resetArdu();
  launchPoint.set({ lat: 47.2, lng: 8.2 });
  const inav = editorFor('inav');
  const mav = editorFor('ardupilot');
  const setContent = (wps: Waypoint[]) => mission.update((m) => ({ ...m, waypoints: wps }));
  const plainWps = inavWps(1, 2, 3);
  const plain = { ...libraryRow(31, 'inav', plainWps), content_hash: await missionContentHash(plainWps) };
  const otherHash = libraryRow(32, 'inav', plainWps);
  const set = libraryRow(33, 'inav', [...inavWps(4, 5), ...inavWps(6, 7)]);
  // The ArduPilot rows the MAVLink steps link: an overwrite needs the entry's system.
  setLibraryRows([plain, otherHash, set, ...[51, 53, 55].map((id) => libraryRow(id, 'ardupilot', []))]);
  const r = new Recorder([
    probe('inavFlags', inav.flags),
    probe('inavLoadedId', inav.loadedId),
    probe('mavFlags', mav.flags),
    probe('mavLoadedId', mav.loadedId),
  ], () => ({
    ...inavState(), launchPoint: get(launchPoint), arduMission: arduText(get(arduMission)),
    arduMissionFlags: get(arduMissionFlags), arduLoadedMissionId: get(arduLoadedMissionId),
  }));

  await r.step('empty', async () => ({
    inavScreen: await describeTarget(inav.libraryTarget('screen')), inavAll: await describeTarget(inav.libraryTarget('all')),
    mav: await describeTarget(mav.libraryTarget('screen')),
  }));
  await r.step('INAV set loaded: this tab, all tabs', async () => {
    await inav.loadLibrary(set);
    return { screen: await describeTarget(inav.libraryTarget('screen')), all: await describeTarget(inav.libraryTarget('all')) };
  });
  await r.step('all tabs, link after an edit: nothing', async () => {
    const t = inav.libraryTarget('all');
    setContent(inavWps(4, 5, 8));
    t.link(40);
  });
  await r.step('all tabs, link without an edit', () => inav.libraryTarget('all').link(41));
  await r.step('this tab, link after an edit: nothing', () => {
    const t = inav.libraryTarget('screen');
    setContent(inavWps(4, 9));
    t.link(42);
  });
  await r.step('this tab, link after a tab switch: nothing', async () => {
    const t = inav.libraryTarget('screen');
    await switchMission(2);
    t.link(43);
    await switchMission(1);
  });
  await r.step('this tab, link without an edit', () => inav.libraryTarget('screen').link(44));
  await r.step('INAV plain row loaded', async () => {
    await resetInav();
    await inav.loadLibrary(plain);
    return describeTarget(inav.libraryTarget('screen'));
  });
  await r.step('INAV row whose hash is another one\'s', async () => {
    await inav.loadLibrary(otherHash);
    return describeTarget(inav.libraryTarget('screen'));
  });
  await r.step('INAV loaded id without a DB mark', async () => {
    setContent(inavWps(1, 2));
    return describeTarget(inav.libraryTarget('screen'));
  });
  await r.step('INAV flown with and without the FC mark', async () => {
    markMissionSynced('fc');
    const withFc = inav.snapshotFlown();
    clearFcFlags();
    return { withFc: flownInfo(withFc), withoutFc: flownInfo(inav.snapshotFlown()), target: await describeTarget(withFc.target) };
  });
  let flown = inav.snapshotFlown();
  await r.step('INAV flown, link after an edit: nothing', () => {
    setContent(inavWps(1, 2, 7));
    flown.target.link(45);
  });
  await r.step('INAV flown, link once the content is back: content compared', () => {
    setContent(inavWps(1, 2));
    flown.target.link(46);
  });

  writeAutopilotSystem('ardupilot');
  await r.step('ArduPilot mission from the library', () => {
    arduAdopt([ap(TAKEOFF, 0, 30), ap(WP, 1), ap(WP, 2)], { source: 'db', libraryId: 51 });
    return describeTarget(mav.libraryTarget('screen'));
  });
  await r.step('ArduPilot, link after an edit: nothing', () => {
    const t = mav.libraryTarget('screen');
    arduAddWp(ap(WP, 3));
    t.link(52);
  });
  await r.step('ArduPilot, link without an edit', () => mav.libraryTarget('screen').link(53));
  await r.step('ArduPilot flown with and without the FC mark', () => {
    markArduMissionSynced('fc', get(arduMission));
    const withFc = mav.snapshotFlown();
    clearArduFcFlag();
    return { withFc: flownInfo(withFc), withoutFc: flownInfo(mav.snapshotFlown()) };
  });
  flown = mav.snapshotFlown();
  await r.step('ArduPilot flown, link after an edit: nothing', () => {
    arduAddWp(ap(WP, 4));
    flown.target.link(54);
  });
  await r.step('ArduPilot flown, link after the undo: content compared', () => {
    arduUndo();
    flown.target.link(55);
  });
  writeAutopilotSystem('px4');
  await r.step('PX4 offline: the flown mission keeps the class', async () => {
    const f = mav.snapshotFlown();
    return { screen: await describeTarget(mav.libraryTarget('screen')), flown: flownInfo(f), flownTarget: await describeTarget(f.target) };
  });
  const steps = r.stop();
  writeAutopilotSystem(system);
  resetArdu();
  await resetInav();
  setLibraryRows([]);
  return steps;
}

// ── 9. Unsaved missions of the facade (the question before a load) ───────────

async function facadeUnsavedSequence(): Promise<Section[]> {
  await resetInav();
  resetArdu();
  const inav = editorFor('inav');
  const mav = editorFor('ardupilot');
  const r = new Recorder([], () => ({
    ...inavState(), arduMission: arduText(get(arduMission)), arduMissionFlags: get(arduMissionFlags),
  }));
  const unsaved = () => ({
    inav: { screen: inav.isUnsaved('screen'), all: inav.isUnsaved('all') },
    mav: { screen: mav.isUnsaved('screen'), all: mav.isUnsaved('all') },
  });
  await r.step('empty', unsaved, false);
  await r.step('INAV single mission, file mark', async () => {
    await addInav(1);
    await addInav(2);
    markMissionSynced('file');
    return unsaved();
  }, false);
  await r.step('INAV single mission, edited', async () => { await addInav(3); return unsaved(); }, false);
  await r.step('INAV set from the library', async () => {
    await inav.loadLibrary(libraryRow(61, 'inav', [...inavWps(4, 5), ...inavWps(6, 7)]));
    return unsaved();
  }, false);
  await r.step('INAV set, the open tab edited', async () => { await addInav(8); return unsaved(); }, false);
  await r.step('INAV set, the edited tab not open', async () => { await switchMission(2); return unsaved(); }, false);
  await r.step('ArduPilot from a file', () => {
    arduAdopt([ap(TAKEOFF, 0, 30), ap(WP, 1)], { source: 'file' });
    return unsaved();
  }, false);
  await r.step('ArduPilot edited', () => { arduAddWp(ap(WP, 2)); return unsaved(); }, false);
  await r.step('ArduPilot FC mark', () => { markArduMissionSynced('fc', get(arduMission)); return unsaved(); }, false);
  const steps = r.stop();
  resetArdu();
  await resetInav();
  return steps;
}

// ── 10. The start point: life cycle and reference ────────────────────────────

async function startPointSequence(): Promise<Section[]> {
  const system = get(autopilotSystem);
  const setFix = (lat: number, lon: number, fixType: number) =>
    telemetry.update((t) => ({ ...t, lat, lon, fixType, lastUpdate: 1 }));
  const noTelemetry = () => telemetry.update((t) => ({ ...t, lat: 0, lon: 0, fixType: 0, lastUpdate: 0 }));
  const fcHome = (lat: number, lon: number) => homePosition.set({ lat, lon, alt: 400, set: true, source: 'fc' });
  setConnection('disconnected');
  clearHome();
  noTelemetry();
  writeAutopilotSystem('inav');
  await resetInav();
  resetArdu();
  const inav = editorFor('inav');
  const mav = editorFor('ardupilot');
  const r = new Recorder([
    probe('launchPoint', launchPoint),
    probe('arduLaunchPoint', arduLaunchPoint),
    probe('startReference', startReference),
    probe('startMarker', startMarker),
  ], () => ({
    launchPoint: get(launchPoint), arduLaunchPoint: get(arduLaunchPoint), startReference: get(startReference),
    startMarker: get(startMarker), inavCount: get(mission).waypoints.length, arduCount: get(arduMission).length,
  }));
  const withHome = libraryRow(71, 'inav', inavWps(5, 6), { lat: 46.9, lon: 7.9 });
  const noHome = libraryRow(72, 'inav', inavWps(7, 8));

  await r.step('INAV: no waypoint, no start point', () => undefined);
  await r.step('INAV: the first waypoint placed offline seeds it', () => addInav(1));
  await r.step('INAV: a second waypoint keeps it', () => addInav(2));
  await r.step('INAV: the marker moved', () => launchPoint.set({ lat: 47.3, lng: 8.3 }));
  await r.step('INAV: a tab added and opened: the point stays', async () => { addMission(); await switchMission(2); });
  await r.step('INAV: back to tab 1: the point stays', () => switchMission(1));
  await r.step('INAV: the empty tab removed: the point stays', () => removeMission(2));
  await r.step('INAV: connected with a 3D fix: the vehicle is the reference, the point stays', () => {
    setConnection('connected');
    setFix(47.6, 8.6, 2);
  });
  await r.step('INAV: a move inside the dead band', () => setFix(47.60001, 8.6, 2));
  await r.step('INAV: the FC reports home: home is the reference, the point stays', () => fcHome(47.61, 8.61));
  await r.step('INAV: disconnected: the manual point is back', () => {
    setConnection('disconnected');
    clearHome();
    noTelemetry();
  });
  await r.step('INAV: connected without a 3D fix: the point stays movable', () => {
    setConnection('connected');
    setFix(47.6, 8.6, 1);
  });
  await r.step('INAV: disconnected', () => { setConnection('disconnected'); noTelemetry(); });
  await r.step('INAV: a row with a saved home', () => inav.loadLibrary(withHome));
  await r.step('INAV: cleared by mistake', () => removeMission(1));
  await r.step('INAV: undo: the saved home is back', () => undo());
  await r.step('INAV: a waypoint, then the marker moved', async () => { await addInav(9); launchPoint.set({ lat: 46.8, lng: 7.8 }); });
  await r.step('INAV: undo the waypoint: the point it had before', () => undo());
  await r.step('INAV: redo: the moved point', () => redo());
  await r.step('INAV: a row without a home: a fresh seed', () => inav.loadLibrary(noHome));
  await r.step('INAV: the same row in a replay: no seed', () => inav.loadLibrary(noHome, { replay: true }));
  await r.step('INAV: the replay ends: seeded', () => { replayActive.set(true); replayActive.set(false); });
  await r.step('INAV: clear deletes it', () => removeMission(1));
  await r.step('INAV: undo the clear: a fresh seed', () => undo());
  await r.step('INAV: wipe deletes it', () => missionWipe());

  writeAutopilotSystem('ardupilot');
  await r.step('ArduPilot: the first waypoint placed offline seeds it', () => arduAddWp(ap(WP, 0)));
  await r.step('ArduPilot: connected, 3D fix, FC home: the point stays, a file saves it', () => {
    setConnection('connected');
    setFix(-35.36, 149.17, 2);
    fcHome(-35.361, 149.171);
    return { fileHome: arduFileHome(get(arduMission)) };
  });
  await r.step('ArduPilot: disconnected: the manual point is back', () => {
    setConnection('disconnected');
    clearHome();
    noTelemetry();
  });
  await r.step('ArduPilot: a row with a saved home', () => mav.loadLibrary(libraryRow(73, 'ardupilot', [ap(WP, 5), ap(WP, 6)], { lat: -35.35, lon: 149.15 })));
  await r.step('ArduPilot: cleared by mistake', () => arduMissionClear());
  await r.step('ArduPilot: undo: the saved home is back', () => arduUndo());
  setVehicles(['A', 'B']);
  await r.step('ArduPilot: fleet, none to A', () => activeVehicleId.set('A'));
  await r.step('ArduPilot: fleet, A to B and another plan on B', () => {
    activeVehicleId.set('B');
    arduReplaceWps([ap(WP, 10), ap(WP, 11)]);
  });
  await r.step('ArduPilot: fleet, B to A: the point stays', () => activeVehicleId.set('A'));
  dropVehicleSlots();
  await r.step('ArduPilot: clear deletes it', () => arduMissionClear());
  writeAutopilotSystem('px4');
  const px4State = () => ({ mission: arduText(get(arduMission)), libraryHome: arduLibraryHome('px4', get(arduMission)) });
  await r.step('PX4: a take-off placed first seeds the point at it', () => { arduAddWp(ap(TAKEOFF, 20, 30)); return px4State(); });
  await r.step('PX4: the marker moved, the take-off stays', () => { arduLaunchPoint.set({ lat: -35.37, lon: 149.17 }); return px4State(); });
  await r.step('PX4: a waypoint: take-off and point stay', () => { arduAddWp(ap(WP, 21)); return px4State(); });
  await r.step('PX4: the take-off moved: the point stays', () => { arduUpdateWp(0, ap(TAKEOFF, 22, 30)); return px4State(); });
  await r.step('PX4: connected with a 3D fix: the vehicle is the reference, the point stays', () => {
    setConnection('connected');
    setFix(-35.36, 149.17, 2);
  });
  await r.step('PX4: disconnected: the manual point is back', () => { setConnection('disconnected'); noTelemetry(); });
  await r.step('PX4: clear deletes it', () => arduMissionClear());
  await r.step('PX4: undo the clear: the point is back', () => { arduUndo(); return px4State(); });
  await r.step('PX4: a row with a saved home', () => {
    void mav.loadLibrary(libraryRow(74, 'px4', [ap(TAKEOFF, 30, 30), ap(WP, 31)], { lat: -35.34, lon: 149.14 }));
    return px4State();
  });
  await r.step('PX4: a row without a home: seeded at its first located item', () => {
    void mav.loadLibrary(libraryRow(75, 'px4', [ap(TAKEOFF, 40, 30), ap(WP, 41)]));
    return px4State();
  });
  await r.step('PX4 to ArduPilot: the take-off goes onto the start point, the point stays', () => {
    arduLaunchPoint.set({ lat: -35.37, lon: 149.17 });
    writeAutopilotSystem('ardupilot');
    return px4State();
  });
  await r.step('undo of that switch step: the take-off is back where PX4 had it', () => { arduUndo(); return px4State(); });
  const steps = r.stop();
  writeAutopilotSystem(system);
  resetArdu();
  await resetInav();
  return steps;
}

// ── 11. A resolved copy of an AGL library entry ──────────────────────────────

async function arduAglEntrySequence(): Promise<Section[]> {
  const system = get(autopilotSystem);
  writeAutopilotSystem('ardupilot');
  resetArdu();
  const mav = editorFor('ardupilot');
  const r = new Recorder([], () => ({
    mission: arduText(get(arduMission)), agl: arduAglIndices(get(arduMission)), arduMissionFlags: get(arduMissionFlags),
    arduLoadedMissionId: get(arduLoadedMissionId), arduCanUndo: get(arduCanUndo),
  }));
  // The entry holds AGL items; the file is their resolved (AMSL) copy, as a `.waypoints` export writes it.
  const entry = [ap(TAKEOFF, 0, 30), withArduRef(ap(WP, 1, 50), 'agl'), ap(WP, 2, 60)];
  const copy = [ap(TAKEOFF, 0, 30), withArduRef(ap(WP, 1, 631), 'amsl'), ap(WP, 2, 60)];
  const plain = [ap(TAKEOFF, 0, 30), ap(WP, 1, 50), ap(WP, 2, 60)];
  setLibraryRows([libraryRow(81, 'ardupilot', entry), libraryRow(82, 'ardupilot', plain)]);
  const file = (wps: ArduWaypoint[]) => ({ wps, vehicleClass: null, home: null, system: 'ardupilot' as const });

  await r.step('file of the AGL entry, linked: the entry\'s form is loaded', () => loadMavFileToMap(file(copy), { libraryId: 81 }), false);
  await r.step('file of a plain entry, linked: the file as it is', () => loadMavFileToMap(file(plain), { libraryId: 82 }), false);
  await r.step('file without a link', () => loadMavFileToMap(file(copy)), false);
  await r.step('save: the AGL entry takes the place of its copy', () => mav.libraryTarget('screen').adoptEntry?.(81, ''), false);
  await r.step('undo: the copy is back', () => arduUndo(), false);
  await r.step('save: a plain entry, the caller links it', () => mav.libraryTarget('screen').adoptEntry?.(82, ''), false);
  await r.step('save: the mission changed under the lookup', () => {
    const t = mav.libraryTarget('screen');
    arduAddWp(ap(WP, 3));
    return t.adoptEntry?.(81, '');
  }, false);
  const steps = r.stop();
  setLibraryRows([]);
  writeAutopilotSystem(system);
  resetArdu();
  return steps;
}

// ── 12. INAV box selection and group drag ────────────────────────────────────

async function inavTranslateSequence(): Promise<Section[]> {
  await resetInav();
  const r = new Recorder([
    probe('mission', mission, (m) => inavText(m.waypoints)),
    probe('canUndo', canUndo),
    probe('canRedo', canRedo),
    probe('launchPoint', launchPoint),
    probe('selectedWpIndex', selectedWpIndex),
    probe('selectedWpIndices', selectedWpIndices, order),
  ], () => ({
    mission: inavText(get(mission).waypoints), canUndo: get(canUndo), canRedo: get(canRedo), launchPoint: get(launchPoint),
    selectedWpIndex: get(selectedWpIndex), selectedWpIndices: order(get(selectedWpIndices)),
  }));
  const wp = (number: number, action: WpAction, lat: number, lon: number, flag = 0, p1 = 0): Waypoint =>
    ({ number, action, lat, lon, altitude: 5000, p1, p2: 0, p3: 0, flag, alt_mode: 0 });
  const list = [
    wp(1, WpAction.Waypoint, 470001000, 80001000),
    wp(2, WpAction.SetHead, 0, 0, 0, 90),
    wp(3, WpAction.Waypoint, 0, 0, WP_FLAG_FBH),
    wp(4, WpAction.SetPoi, 470003000, 80003000),
    wp(5, WpAction.Waypoint, 470004000, 1799999000, WP_FLAG_LAST),
  ];
  await r.step('load: waypoint, set head, fly-by-home, POI, waypoint next to the antimeridian', async () => {
    await missionSetWaypoints(list);
    clearUndoHistory();
  });
  await r.step('box: set 4, 0, 3', () => setWpSelection([4, 0, 3]));
  await r.step('box: set 2', () => setWpSelection([2]));
  await r.step('box: set empty', () => setWpSelection([]));
  await r.step('translate 0 to 3: the modifier and the fly-by-home stay', () => missionTranslateWps(new Set([0, 1, 2, 3]), 1000, -2000));
  await r.step('translate 4 across the antimeridian', () => missionTranslateWps(new Set([4]), 0, 2000));
  await r.step('translate the modifier alone: no step', () => missionTranslateWps(new Set([1]), 500, 500));
  await r.step('zero delta: no step', () => missionTranslateWps(new Set([0]), 0, 0));
  await r.step('empty set: no step', () => missionTranslateWps(new Set(), 10, 10));
  await r.step('undo the antimeridian move', () => undo());
  await r.step('undo the first move', () => undo());
  await r.step('redo', () => redo());
  const steps = r.stop();
  await resetInav();
  return steps;
}

export async function storeSequences(): Promise<Record<string, Section>> {
  const out: Record<string, Section> = {};
  out['(store-selection)'] = { inav: await inavSelection(), ardupilot: await arduSelection() };
  out['(store-ardu-undo)'] = { steps: await arduUndoSequence() };
  out['(store-ardu-provenance)'] = { steps: await arduProvenance() };
  out['(store-ardu-vehicles)'] = { steps: await arduVehicleSlots() };
  out['(store-inav-provenance)'] = { steps: await inavProvenance() };
  out['(store-inav-undo)'] = { steps: await inavUndo() };
  out['(store-facade)'] = { steps: await facadeSequence() };
  out['(store-facade-library)'] = { steps: await facadeLibrarySequence() };
  out['(store-facade-unsaved)'] = { steps: await facadeUnsavedSequence() };
  out['(store-start-point)'] = { steps: await startPointSequence() };
  out['(store-ardu-agl-entry)'] = { steps: await arduAglEntrySequence() };
  out['(store-inav-translate)'] = { steps: await inavTranslateSequence() };
  return out;
}
