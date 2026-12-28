// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// "Save to library" for both mission editors, one rule set (Dev-Docs active/MISSION_EDITOR_UNIFICATION.md D8).
// No UI here: the caller passes its dialogs and keeps its own error handling.

import { get } from 'svelte/store';
import { t } from 'svelte-i18n';
import type { DialogOptions } from '$lib/components/ConfirmDialog.svelte';
import { missionDbFindByHash, missionDbGeocode, missionDbGet, missionDbSave, missionDbUpdate } from '$lib/stores/flightlog';
import { autoMissionName } from '$lib/helpers/missionLibrary';
import type { LibraryTarget } from '$lib/stores/missionEditor';
import type { LibraryMission, LibraryMissionInput } from '$lib/stores/flightlogTypes';
import type { ArduWaypoint } from '$lib/helpers/arduMissionTypes';
import { arduMissionKey } from '$lib/helpers/arduStoredForm';

export interface SaveUi {
  /** `ConfirmDialog.show`. */
  confirm(opts: DialogOptions): Promise<string | null>;
  /** `MissionSaveDialog.show`. */
  askName(defaultName: string): Promise<{ name: string; notes: string | null } | null>;
}

export type SaveStatus = 'saved' | 'updated' | 'already' | 'duplicate' | 'cancelled';

export interface SaveOutcome {
  status: SaveStatus;
  id: number | null;
}

const STATUS_KEY: Record<Exclude<SaveStatus, 'cancelled'>, string> = {
  saved: 'mission.saveLibSaved',
  updated: 'mission.saveLibUpdated',
  already: 'mission.saveLibAlready',
  duplicate: 'mission.saveLibDuplicate',
};

export function saveStatusKey(status: SaveStatus): string | null {
  return status === 'cancelled' ? null : STATUS_KEY[status];
}

const CANCELLED: SaveOutcome = { status: 'cancelled', id: null };

function geocode(id: number, lang: string, dbPath: string): void {
  void missionDbGeocode(id, lang, dbPath).catch(() => {});
}

const sameSpot = (aLat: number | null, bLat: number, aLon: number | null, bLon: number): boolean =>
  aLat != null && aLon != null && Math.abs(aLat - bLat) < 1e-7 && Math.abs(aLon - bLon) < 1e-7;

async function entryOf(target: LibraryTarget, hash: string, dbPath: string): Promise<number | null> {
  return (await missionDbFindByHash(hash, dbPath))?.id ?? (await target.loadedEntry(dbPath));
}

/** `link`, after `adoptEntry`: an entry with AGL items takes the place of its resolved copy on screen. */
async function linkSame(target: LibraryTarget, id: number, dbPath: string): Promise<'same' | 'adopted' | 'skip'> {
  const form = target.adoptEntry ? await target.adoptEntry(id, dbPath) : 'same';
  if (form === 'same') target.link(id);
  return form;
}

/** An in-place update writes the input's waypoints: on ArduPilot / PX4 never another form of the row's (an AMSL
 *  copy over its AGL items), which the content hash does not tell apart. */
function sameMavForm(row: LibraryMission, input: LibraryMissionInput): boolean {
  if (row.format === 'inav') return true;
  const cls = input.vehicle_class ?? row.vehicle_class ?? null;
  try {
    const key = (json: string) => arduMissionKey(JSON.parse(json) as ArduWaypoint[], row.format, cls);
    return key(row.waypoints_json) === key(input.waypoints_json);
  } catch {
    return false;
  }
}

/** An entry that already holds the mission is linked before any dialog: the backend's save would return it and
 *  drop the typed name. */
export async function saveToLibrary(target: LibraryTarget, ui: SaveUi, dbPath: string, lang: string): Promise<SaveOutcome> {
  const input = await target.buildInput(autoMissionName());
  const same = await entryOf(target, input.content_hash, dbPath);
  if (same != null) {
    const form = await linkSame(target, same, dbPath);
    if (form === 'skip') return CANCELLED;
    if (form === 'adopted') return { status: 'duplicate', id: same };
    const own = same === (await target.loadedEntry(dbPath)) || same === (await target.overwriteId(dbPath));
    // The start point is not part of the identity: a different one is written into the editor's own entry.
    // Offline the input has no vehicle class, and never a source file: the row keeps its own.
    const row = own ? await missionDbGet(same, dbPath) : null;
    if (row && row.content_hash === input.content_hash && input.home_lat != null && input.home_lon != null
      && !sameSpot(row.home_lat, input.home_lat, row.home_lon, input.home_lon) && sameMavForm(row, input)) {
      const keep = { name: row.name, notes: row.notes ?? '', vehicle_class: input.vehicle_class ?? row.vehicle_class,
        source_xml: input.source_xml ?? row.source_xml };
      await missionDbUpdate(same, { ...input, ...keep }, dbPath);
      geocode(same, lang, dbPath);
      return { status: 'updated', id: same };
    }
    return { status: own ? 'already' : 'duplicate', id: same };
  }

  const ow = await target.overwriteId(dbPath);
  const existing = ow != null ? await missionDbGet(ow, dbPath) : null;
  if (ow != null && existing) {
    const tr = get(t);
    const ans = await ui.confirm({
      title: tr('mission.saveLibUpdateTitle'),
      message: tr('mission.saveLibUpdateMsg'),
      buttons: [
        { label: tr('mission.saveLibNew'), value: 'new' },
        { label: tr('mission.saveLibOverwrite'), value: 'overwrite', primary: true },
      ],
    });
    if (ans == null) return CANCELLED;
    if (ans === 'overwrite') {
      await missionDbUpdate(ow, { ...input, name: existing.name, notes: existing.notes ?? '' }, dbPath);
      target.link(ow);
      geocode(ow, lang, dbPath);
      return { status: 'updated', id: ow };
    }
  }

  const named = await ui.askName(autoMissionName());
  if (!named) return CANCELLED;
  const id = await missionDbSave({ ...input, name: named.name || autoMissionName(), notes: named.notes }, dbPath);
  target.link(id);
  geocode(id, lang, dbPath);
  return { status: 'saved', id };
}

/** No dialog: the entry that holds this mission, saved under an auto name when there is none. */
export async function ensureInLibrary(target: LibraryTarget, dbPath: string, lang: string): Promise<number> {
  const input = await target.buildInput(autoMissionName());
  const same = await entryOf(target, input.content_hash, dbPath);
  if (same != null) {
    await linkSame(target, same, dbPath);
    return same;
  }
  const id = await missionDbSave(input, dbPath);
  target.link(id);
  geocode(id, lang, dbPath);
  return id;
}
