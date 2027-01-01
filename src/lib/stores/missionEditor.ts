// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// One face for the INAV and the ArduPilot / PX4 mission editor (Dev-Docs active/MISSION_EDITOR_UNIFICATION.md).
// Neither mission store may import it, and it never imports autopilotContext: both close a cycle.

import { derived, get, type Readable, type Writable } from 'svelte/store';
import {
  mission, missionFlags, loadedMissionId, editMode, tempEditWp, launchPoint, missionWipe, missionLoadLibrary,
  loadWithLaunch, getTotalWpCount, activeMissionIndex, combinedMissionWaypoints,
  missionSetSize, markMissionSynced, markAllMissionsSynced, hashWaypoints, missionModified, anyMissionModified,
  missionDownload, missionLoadFile, forgetMissionLibraryLinks, type Waypoint,
} from './mission';
import {
  arduMission, arduMissionFlags, arduLoadedMissionId, arduEditorSystem, arduEditMode, arduTempEditWp, arduWipe, arduAdopt, arduReplaceWps,
  arduForgetLibraryLinks,
  knownVehicleClass, markArduMissionSynced, arduLibraryHome, arduVehicleClass, arduContentText, arduMissionModified,
  downloadArduMissionFromFc, type ArduWaypoint, type ArduMissionFile,
} from './missionArdupilot';
import { autopilotSystem, type AutopilotSystem } from './autopilotSystem';
import { frameMissionOnMap } from './mapCamera';
import { missionDbGet } from './flightlog';
import { buildMissionInput, findLibraryMission, missionContentHash } from '$lib/helpers/missionLibrary';
import { buildArduMissionInput, editorVehicleClass } from '$lib/helpers/missionLibraryArdu';
import { arduMissionKey } from '$lib/helpers/arduStoredForm';
import { hasArduAgl } from '$lib/helpers/arduAltRef';
import type { SyncFlags } from '$lib/helpers/missionProvenance';
import type { LibraryMission, LibraryMissionInput } from './flightlogTypes';

export interface LibraryLoadOptions {
  /** A replay's linked mission: the flight start stands in for the start point, no framing. */
  replay?: boolean;
}

/** A mission captured for the library when it is created: a dialog may stay open long after. */
export interface LibraryTarget {
  readonly empty: boolean;
  buildInput(name: string, notes?: string | null): Promise<LibraryMissionInput>;
  /** The entry an "Overwrite" may replace: the one this mission was loaded from, when it is one. */
  overwriteId(dbPath: string): Promise<number | null>;
  /** The entry it was loaded from while that still holds exactly these waypoints. Its hash can differ from
   *  this mission's: AGL hashed without terrain, an ArduPilot row saved under another vehicle class. */
  loadedEntry(dbPath: string): Promise<number | null>;
  /** Library id and DB mark onto the mission on screen, only while that still is the captured one. */
  link(id: number): void;
  /** Before `link(id)`: an ArduPilot / PX4 entry with AGL items whose resolved copy is on screen replaces it (one
   *  undo step) and is linked here. 'same': link as usual; 'skip': the mission changed meanwhile, no link. */
  adoptEntry?(id: number, dbPath: string): Promise<'same' | 'adopted' | 'skip'>;
}

/** The mission on screen at the end of a flight, a copy. */
export interface FlownMission {
  readonly system: AutopilotSystem;
  readonly empty: boolean;
  /** FC-synced at capture: the flight links it without asking. */
  readonly fc: boolean;
  readonly target: LibraryTarget;
}

export interface MissionEditor {
  readonly family: 'inav' | 'mav';
  /** Marks of the mission on screen (INAV: the open tab). */
  readonly flags: Readable<SyncFlags>;
  /** Items on screen (INAV: the open tab), modifiers included. */
  readonly count: Readable<number>;
  readonly loadedId: Writable<number | null>;
  /** 'screen': the mission on screen; 'all': every INAV tab (the same thing on ArduPilot / PX4). */
  isEmpty(scope: 'screen' | 'all'): boolean;
  /** Filled and without an FC, file or library mark; on INAV the marks are per tab. */
  isUnsaved(scope: 'screen' | 'all'): boolean;
  /** The FC's mission onto the map, framed; resolves to the waypoint count (INAV: every tab). */
  download(opts?: { eeprom?: boolean }): Promise<number>;
  /** Edit mode off and the view-mode editor closed. */
  endEditing(): void;
  /** The clean wipe of a system switch "Clear". */
  wipe(): Promise<void>;
  /** The database was replaced: no library id and no DB ref stay. */
  forgetLibrary(): void;
  /** A library row onto the map; the caller has switched to the row's system. Framing comes last. */
  loadLibrary(row: LibraryMission, opts?: LibraryLoadOptions): Promise<void>;
  /** 'all' on INAV: every filled tab as one set. */
  libraryTarget(scope: 'screen' | 'all'): LibraryTarget;
  snapshotFlown(): FlownMission;
}

export interface InavFileOptions {
  /** Set: the file is linked to the library entry that holds it, shown in the entry's own form. */
  libraryDbPath?: string;
}

export interface InavMissionEditor extends MissionEditor {
  readonly family: 'inav';
  /** A `.mission` file; a set replaces every tab. Resolves to the waypoints as a library entry holds them. */
  loadFile(path: string, opts?: InavFileOptions): Promise<Waypoint[]>;
}

export interface MavFileOptions {
  /** The library entry that holds this file. */
  libraryId?: number | null;
  /** That entry's own form (`mavEntryForm`): loaded instead of the file, which holds its AGL items resolved. */
  entry?: ArduWaypoint[] | null;
}

/** The waypoints of `row` when they hold AGL items that `wps` has resolved (same identity, another form): shown
 *  in the entry's form, as on INAV, or a save would write the AMSL copy over the entry. */
export function mavEntryForm(row: LibraryMission | null, wps: readonly ArduWaypoint[]): ArduWaypoint[] | null {
  if (!row || row.format === 'inav') return null;
  let entry: ArduWaypoint[];
  try {
    entry = JSON.parse(row.waypoints_json) as ArduWaypoint[];
  } catch {
    return null;
  }
  if (!Array.isArray(entry) || !hasArduAgl(entry)) return null;
  return arduMissionKey(entry, row.format, row.vehicle_class) === arduMissionKey(wps, row.format, row.vehicle_class) ? null : entry;
}

export interface MavMissionEditor extends MissionEditor {
  readonly family: 'mav';
  loadFile(file: ArduMissionFile, opts?: MavFileOptions): void;
}

const isSetRow = (row: LibraryMission | null): boolean =>
  row != null && missionSetSize(JSON.parse(row.waypoints_json)) > 1;

async function rowIfSame(id: number | null, dbPath: string, sameAs: (row: LibraryMission) => boolean): Promise<number | null> {
  if (id == null) return null;
  const row = await missionDbGet(id, dbPath);
  return row && sameAs(row) ? id : null;
}

const rowHash = (row: LibraryMission): string => hashWaypoints(JSON.parse(row.waypoints_json) as Waypoint[]);

/** The open tab. The link compares content, so it holds for a copy of the waypoints as well. */
function inavTabTarget(wps: Waypoint[]): LibraryTarget {
  const tab = get(activeMissionIndex);
  const key = hashWaypoints(wps);
  const home = get(launchPoint);
  const loadedId = get(loadedMissionId);
  const dbMarked = get(missionFlags).db;
  return {
    empty: wps.length === 0,
    buildInput: (name, notes) => buildMissionInput(wps, { name, notes, home }),
    async overwriteId(dbPath) {
      if (loadedId == null) return null;
      const row = await missionDbGet(loadedId, dbPath);
      // A single tab never overwrites a set; its DB badge can stem from another entry than the loaded one.
      if (isSetRow(row)) return null;
      if (dbMarked && row?.content_hash !== (await missionContentHash(wps))) return null;
      return loadedId;
    },
    loadedEntry: (dbPath) => rowIfSame(loadedId, dbPath, (row) => rowHash(row) === key),
    link(id) {
      if (get(activeMissionIndex) !== tab || hashWaypoints(get(mission).waypoints) !== key) return;
      loadedMissionId.set(id);
      markMissionSynced('db');
    },
  };
}

function inavSetTarget(): LibraryTarget {
  const wps = combinedMissionWaypoints();
  const key = hashWaypoints(wps);
  const home = get(launchPoint);
  const loadedId = get(loadedMissionId);
  return {
    empty: wps.length === 0,
    buildInput: (name, notes) => buildMissionInput(wps, { name, notes, home }),
    async overwriteId(dbPath) {
      if (loadedId == null) return null;
      return isSetRow(await missionDbGet(loadedId, dbPath)) ? loadedId : null;
    },
    loadedEntry: (dbPath) => rowIfSame(loadedId, dbPath, (row) => rowHash(row) === key),
    link(id) {
      if (hashWaypoints(combinedMissionWaypoints()) !== key) return;
      loadedMissionId.set(id);
      markAllMissionsSynced('db');
    },
  };
}

const mavFormat = (): 'ardupilot' | 'px4' => {
  const system = get(autopilotSystem);
  return system === 'inav' ? arduEditorSystem() : system;
};

function mavTarget(
  wps: ArduWaypoint[],
  format: 'ardupilot' | 'px4',
  vehicleClass: string | null,
  stillOnScreen: () => boolean,
): LibraryTarget {
  const home = arduLibraryHome(format, wps);
  const loadedId = get(arduLoadedMissionId);
  const key = arduMissionKey(wps, format, vehicleClass);
  return {
    empty: wps.length === 0,
    buildInput: (name, notes) => buildArduMissionInput(wps, { name, notes, format, vehicleClass, home }),
    // Never an entry of the other MAVLink system: overwritten from here it would become this system's.
    overwriteId: (dbPath) => rowIfSame(loadedId, dbPath, (row) => row.format === format),
    // The identity of this format and class, as a download's library link compares it; never a row of the
    // other MAVLink system, whose entry is a different one.
    loadedEntry: (dbPath) => rowIfSame(loadedId, dbPath, (row) =>
      row.format === format && arduMissionKey(JSON.parse(row.waypoints_json) as ArduWaypoint[], format, vehicleClass) === key),
    link(id) {
      if (!stillOnScreen()) return;
      arduLoadedMissionId.set(id);
      markArduMissionSynced('db', wps);
    },
    async adoptEntry(id, dbPath) {
      const entry = mavEntryForm(await missionDbGet(id, dbPath).catch(() => null), wps);
      if (!entry) return 'same';
      if (!stillOnScreen()) return 'skip';
      arduReplaceWps(entry);
      arduLoadedMissionId.set(id);
      markArduMissionSynced('db', get(arduMission));
      return 'adopted';
    },
  };
}

/** An entry with AGL waypoints is shown in its own form: left in the file's AMSL form, an overwrite would
 *  turn the entry into it. */
async function linkFileToLibrary(wps: Waypoint[], dbPath: string): Promise<void> {
  const entry = await findLibraryMission(wps, dbPath).catch(() => null);
  if (!entry) return;
  if (!entry.sameForm) await missionLoadLibrary(entry.waypoints);
  loadedMissionId.set(entry.id);
  if (missionSetSize(wps) > 1) markAllMissionsSynced('db');
  else markMissionSynced('db');
}

const inavEditor: InavMissionEditor = {
  family: 'inav',
  flags: missionFlags,
  count: derived(mission, (m) => m.waypoints.length),
  loadedId: loadedMissionId,
  isEmpty: (scope) => (scope === 'all' ? getTotalWpCount() : get(mission).waypoints.length) === 0,
  isUnsaved: (scope) => (scope === 'all' ? anyMissionModified() : get(missionModified)),
  async download(opts) {
    await missionDownload(opts?.eeprom ?? false);
    return getTotalWpCount();
  },
  async loadFile(path, opts) {
    const wps = await missionLoadFile(path);
    if (opts?.libraryDbPath != null) await linkFileToLibrary(wps, opts.libraryDbPath);
    return wps;
  },
  endEditing() {
    editMode.set(false);
    tempEditWp.set(null);
  },
  wipe: missionWipe,
  forgetLibrary: forgetMissionLibraryLinks,
  async loadLibrary(row, opts) {
    const rowHome = row.home_lat != null && row.home_lon != null ? { lat: row.home_lat, lng: row.home_lon } : null;
    // In a replay the flight start stands in for a missing start point: no fresh seed.
    await loadWithLaunch(rowHome, !!opts?.replay, async () => {
      await missionLoadLibrary(JSON.parse(row.waypoints_json));
      loadedMissionId.set(row.id);
    });
    if (!opts?.replay) frameMissionOnMap();
  },
  libraryTarget: (scope) => (scope === 'all' ? inavSetTarget() : inavTabTarget(get(mission).waypoints)),
  snapshotFlown() {
    const target = inavTabTarget([...get(mission).waypoints]);
    return { system: 'inav', empty: target.empty, fc: get(missionFlags).fc, target };
  },
};

const mavEditor: MavMissionEditor = {
  family: 'mav',
  flags: arduMissionFlags,
  count: derived(arduMission, (wps) => wps.length),
  loadedId: arduLoadedMissionId,
  isEmpty: () => get(arduMission).length === 0,
  isUnsaved: () => get(arduMissionModified),
  // Framed for an empty result too.
  async download() {
    const n = await downloadArduMissionFromFc();
    frameMissionOnMap();
    return n;
  },
  loadFile(file, opts) {
    const libraryId = opts?.libraryId ?? null;
    // The entry's form is not the file's: marked DB only, as on INAV.
    const entry = libraryId != null ? opts?.entry ?? null : null;
    arduAdopt(entry ?? file.wps, { source: entry ? 'db' : 'file', libraryId, home: file.home, vehicleClass: file.vehicleClass });
    if (libraryId != null && !entry) markArduMissionSynced('db', file.wps);
    frameMissionOnMap();
  },
  endEditing() {
    arduEditMode.set(false);
    arduTempEditWp.set(null);
  },
  // Not async: the wipe is done when the call returns.
  wipe() {
    arduWipe();
    return Promise.resolve();
  },
  forgetLibrary: arduForgetLibraryLinks,
  loadLibrary(row, opts) {
    arduAdopt(JSON.parse(row.waypoints_json) as ArduWaypoint[], {
      source: 'db',
      libraryId: row.id,
      home: row.home_lat != null && row.home_lon != null ? { lat: row.home_lat, lon: row.home_lon } : null,
      // In a replay the flight start stands in for a missing start point: no fresh seed.
      seedStart: !opts?.replay,
      vehicleClass: knownVehicleClass(row.vehicle_class),
    });
    if (!opts?.replay) frameMissionOnMap();
    return Promise.resolve();
  },
  libraryTarget() {
    const wps = get(arduMission);
    const format = mavFormat();
    // By identity: the store's array is replaced on every change.
    return mavTarget(wps, format, editorVehicleClass(format), () => get(arduMission) === wps);
  },
  snapshotFlown() {
    const wps = [...get(arduMission)];
    const format = mavFormat();
    const key = arduContentText(wps);
    // The editor's class as it is, PX4 offline too.
    const target = mavTarget(wps, format, get(arduVehicleClass), () => arduContentText(get(arduMission)) === key);
    return { system: format, empty: target.empty, fc: get(arduMissionFlags).fc, target };
  },
};

/** ArduPilot and PX4 get the same editor. */
export function editorFor(system: 'inav'): InavMissionEditor;
export function editorFor(system: 'ardupilot' | 'px4'): MavMissionEditor;
export function editorFor(system: AutopilotSystem): MissionEditor;
export function editorFor(system: AutopilotSystem): MissionEditor {
  return system === 'inav' ? inavEditor : mavEditor;
}

/** Resolve it reactively: a system switch changes the editor under a component that stays mounted. */
export const activeEditor: Readable<MissionEditor> = derived(autopilotSystem, (s) => editorFor(s));

/** Follows `pick(editor)` of the active editor. A value the editor that was left still has queued is dropped:
 *  svelte runs a queued notification even after its unsubscribe. */
function ofActive<T>(pick: (e: MissionEditor) => Readable<T>): Readable<T> {
  return derived(activeEditor, (e, set: (v: T) => void) => {
    let live = true;
    const stop = pick(e).subscribe((v) => { if (live) set(v); });
    return () => { live = false; stop(); };
  });
}

export const activeMissionFlags: Readable<SyncFlags> = ofActive((e) => e.flags);

export const activeMissionCount: Readable<number> = ofActive((e) => e.count);
