// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// One face for the INAV and the ArduPilot / PX4 mission editor (Dev-Docs active/MISSION_EDITOR_UNIFICATION.md).
// Neither mission store may import it, and it never imports autopilotContext: both close a cycle.

import { derived, get, type Readable, type Writable } from 'svelte/store';
import {
  mission, missionFlags, loadedMissionId, editMode, tempEditWp, launchPoint, missionWipe, missionLoadLibrary,
  applyMissionLaunchDefault, getTotalWpCount, hasLocation, toDeg,
} from './mission';
import {
  arduMission, arduMissionFlags, arduLoadedMissionId, arduEditMode, arduTempEditWp, arduWipe, arduAdopt,
  knownVehicleClass, type ArduWaypoint,
} from './missionArdupilot';
import { autopilotSystem, type AutopilotSystem } from './autopilotSystem';
import { frameMissionOnMap } from './mapCamera';
import type { SyncFlags } from '$lib/helpers/missionProvenance';
import type { LibraryMission } from './flightlogTypes';

export interface LibraryLoadOptions {
  /** A replay's linked mission: the flight start stands in for the start point, no framing. */
  replay?: { startLat: number | null; startLon: number | null };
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
  /** Edit mode off and the view-mode editor closed. */
  endEditing(): void;
  /** The clean wipe of a system switch "Clear". */
  wipe(): Promise<void>;
  /** A library row onto the map; the caller has switched to the row's system. Framing comes last. */
  loadLibrary(row: LibraryMission, opts?: LibraryLoadOptions): Promise<void>;
}

const inavEditor: MissionEditor = {
  family: 'inav',
  flags: missionFlags,
  count: derived(mission, (m) => m.waypoints.length),
  loadedId: loadedMissionId,
  isEmpty: (scope) => (scope === 'all' ? getTotalWpCount() : get(mission).waypoints.length) === 0,
  endEditing() {
    editMode.set(false);
    tempEditWp.set(null);
  },
  wipe: missionWipe,
  async loadLibrary(row, opts) {
    const loaded = await missionLoadLibrary(JSON.parse(row.waypoints_json));
    loadedMissionId.set(row.id);
    const rowHome = row.home_lat != null && row.home_lon != null ? { lat: row.home_lat, lng: row.home_lon } : undefined;
    const replay = opts?.replay;
    if (replay) {
      // REL altitudes and the 3D height: the real flown start, else the saved home, else the first waypoint.
      if (replay.startLat != null && replay.startLon != null) {
        launchPoint.set({ lat: replay.startLat, lng: replay.startLon });
      } else if (rowHome) {
        launchPoint.set(rowHome);
      } else {
        const fw = get(mission).waypoints.find((w) => hasLocation(w.action) && !(w.lat === 0 && w.lon === 0));
        if (fw) launchPoint.set({ lat: toDeg(fw.lat), lng: toDeg(fw.lon) });
      }
      return;
    }
    // FC home, else the saved home, else the first waypoint; the previous mission's launch is dropped.
    applyMissionLaunchDefault(loaded, rowHome, true);
    frameMissionOnMap();
  },
};

const mavEditor: MissionEditor = {
  family: 'mav',
  flags: arduMissionFlags,
  count: derived(arduMission, (wps) => wps.length),
  loadedId: arduLoadedMissionId,
  isEmpty: () => get(arduMission).length === 0,
  endEditing() {
    arduEditMode.set(false);
    arduTempEditWp.set(null);
  },
  // Not async: the wipe is done when the call returns.
  wipe() {
    arduWipe();
    return Promise.resolve();
  },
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
};

/** ArduPilot and PX4 get the same editor. */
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
