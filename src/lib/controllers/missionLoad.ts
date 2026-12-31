// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// Every load onto the map goes through here: one question before it replaces an unsaved mission (Dev-Docs
// active/MISSION_EDITOR_UNIFICATION.md D18). It is about the target system's editor and comes before the
// caller's system switch (`prepare`): a Cancel then leaves the map as it was.

import { get } from 'svelte/store';
import { t, locale } from 'svelte-i18n';
import { settings } from '$lib/stores/settings';
import {
  combinedMissionWaypoints, filledMissionCount, firstFilledMission, getTotalWpCount, hashWaypoints, mission,
  missionReadFile, missionSetSize, switchMission, type Mission, type Waypoint,
} from '$lib/stores/mission';
import {
  editorFor, mavEntryForm, type InavFileOptions, type LibraryLoadOptions, type MavFileOptions, type MissionEditor,
} from '$lib/stores/missionEditor';
import { autopilotSystem, systemOfFormat, type AutopilotSystem } from '$lib/stores/autopilotSystem';
import type { ArduMissionFile } from '$lib/helpers/missionFileArdu';
import type { LibraryMission } from '$lib/stores/flightlogTypes';
import { missionDbGet } from '$lib/stores/flightlog';
import { saveToLibrary } from './missionLibrarySave';
import { missionDialogs } from './missionDialogs';
import { transferLocksEditing } from '$lib/stores/missionTransfer';

type Scope = 'screen' | 'all';

/** The caller's system switch, run between the question and the load. False cancels the load. */
export type Prepare = () => boolean | Promise<boolean>;

/** Checked after the question: a transfer started under it would write its result over the load. */
async function prepared(prepare?: Prepare): Promise<boolean> {
  if (get(transferLocksEditing)) throw get(t)('mission.transferLocked');
  return !prepare || (await prepare());
}

/** True when the load may go ahead. "Save" saves to the library first; a cancelled save cancels the load. */
export async function confirmReplace(editor: MissionEditor, scope: Scope): Promise<boolean> {
  if (!editor.isUnsaved(scope)) return true;
  const host = missionDialogs();
  if (!host) {
    console.warn('[mission] no dialog host: an unsaved mission is replaced without the question');
    return true;
  }
  const several = editor.family === 'inav' && scope === 'all' && filledMissionCount() > 1;
  const hidden = editorFor(get(autopilotSystem)) === editor ? null : editor.family;
  const ans = await host.askReplace({ several, hidden });
  if (ans === 'discard') return true;
  if (ans !== 'save') return false;
  // One filled tab is saved as a plain mission, never through the set target (which may overwrite a loaded
  // set entry): when it is not the open one, it is opened first.
  const single = scope === 'all' && !several;
  if (single && editor.family === 'inav' && editor.isEmpty('screen')) {
    const filled = firstFilledMission();
    if (filled != null) await switchMission(filled);
  }
  const target = editor.libraryTarget(single ? 'screen' : scope);
  try {
    const { status } = await saveToLibrary(target, host.saveUi, get(settings).flightLogDbPath, get(locale) ?? 'en');
    return status !== 'cancelled';
  } catch (e) {
    // The caller's catch names its load: say that it was the save that failed. A string, as the stores throw.
    throw get(t)('mission.saveLibFailed', { values: { error: String(e) } });
  }
}

/** Asked only when no tab is unsaved: a set replaces other tabs that all carry a mark. */
async function confirmSetReplace(missions: number): Promise<boolean> {
  if (getTotalWpCount() <= get(mission).waypoints.length) return true;
  const host = missionDialogs();
  if (!host) return true;
  const tr = get(t);
  const onMap = get(autopilotSystem) === 'inav';
  return (await host.saveUi.confirm({
    title: tr('missionMgr.replaceTitle'),
    message: tr(onMap ? 'missionMgr.replaceSetMsg' : 'missionMgr.replaceSetHiddenMsg', { values: { count: String(missions) } }),
    buttons: [{ label: tr('missionMgr.replaceYes'), value: 'replace', primary: true }],
  })) === 'replace';
}

/** A plain mission replaces the open tab, a set every tab. */
async function confirmInavLoad(missions: number, noSetQuestion = false): Promise<boolean> {
  const inav = editorFor('inav');
  if (missions <= 1) return confirmReplace(inav, 'screen');
  if (inav.isUnsaved('all')) return confirmReplace(inav, 'all');
  return noSetQuestion || confirmSetReplace(missions);
}

/** Null when the question was cancelled, else the waypoint count. Every INAV download replaces all tabs. */
export async function downloadToMap(system: AutopilotSystem, opts?: { eeprom?: boolean }): Promise<number | null> {
  const editor = editorFor(system);
  if (!(await confirmReplace(editor, editor.family === 'inav' ? 'all' : 'screen'))) return null;
  return editor.download(opts);
}

/** `replay`: a flight's linked mission. Only the question about an unsaved mission is asked for it, and
 *  `dbPath` names the database the row came from (a log opened without import has its own). */
export async function loadLibraryRowToMap(
  row: LibraryMission,
  prepare?: Prepare,
  opts?: LibraryLoadOptions & { dbPath?: string },
): Promise<boolean> {
  const editor = editorFor(systemOfFormat(row.format));
  if (editor.family === 'inav') {
    const wps = JSON.parse(row.waypoints_json) as Waypoint[];
    const missions = missionSetSize(wps);
    // No set question for the set the map already holds, nor in a replay: nothing is lost there.
    const noSetQuestion = !!opts?.replay || (missions > 1 && hashWaypoints(combinedMissionWaypoints()) === hashWaypoints(wps));
    if (!(await confirmInavLoad(missions, noSetQuestion))) return false;
  } else if (!(await confirmReplace(editor, 'screen'))) {
    return false;
  }
  if (!(await prepared(prepare))) return false;
  // Read again: "Save" in the question may have overwritten this very entry.
  const fresh = await missionDbGet(row.id, opts?.dbPath ?? get(settings).flightLogDbPath).catch((e) => {
    console.warn('[mission] library row re-read failed, loading the one read before the question', e);
    return null;
  });
  await editor.loadLibrary(fresh ?? row, opts?.replay ? { replay: opts.replay } : undefined);
  return true;
}

/** `file`: the file already read by the caller. Null when the question was cancelled. */
export async function loadInavFileToMap(
  path: string,
  opts?: InavFileOptions & { file?: Mission },
  prepare?: Prepare,
): Promise<Waypoint[] | null> {
  // Read without adopting it: whether it is a set decides what the load replaces.
  const file = opts?.file ?? (await missionReadFile(path));
  if (!(await confirmInavLoad(missionSetSize(file.waypoints)))) return null;
  if (!(await prepared(prepare))) return null;
  return editorFor('inav').loadFile(path, opts);
}

/** A file the library holds with AGL items loads as that entry (`mavEntryForm`). */
export async function loadMavFileToMap(file: ArduMissionFile, opts?: MavFileOptions, prepare?: Prepare): Promise<boolean> {
  const editor = editorFor('ardupilot');
  if (!(await confirmReplace(editor, 'screen'))) return false;
  if (!(await prepared(prepare))) return false;
  let load = opts;
  if (opts?.libraryId != null) {
    // Read after `prepare`: it may have found another entry, a "Save" in the question may have written this one.
    const row = await missionDbGet(opts.libraryId, get(settings).flightLogDbPath).catch(() => null);
    if (get(transferLocksEditing)) throw get(t)('mission.transferLocked');
    load = { ...opts, entry: mavEntryForm(row, file.wps) };
  }
  editor.loadFile(file, load);
  return true;
}
