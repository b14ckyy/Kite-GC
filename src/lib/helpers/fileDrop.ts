// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// What a file drop on the window does, by file extension: one rule set for the drop zones and the drop itself.

import type { ButtonIcon } from '$lib/components/panel/Button.svelte';

/** Logs the logbook imports (picker, drop on the panel, mobile pick). */
export const LOG_IMPORT_EXTS = ['txt', 'bbl', 'bfl', 'bin', 'ulg', 'kflight', 'rawmsp', 'tlog'];
/** Logs that open for replay without an import. `.kflight` stays import-only: it IS a logbook export. */
export const LOG_OPEN_EXTS = ['txt', 'bbl', 'bfl', 'bin', 'ulg', 'rawmsp', 'tlog'];

const extTest = (exts: string[]) => {
  const re = new RegExp(`\\.(${exts.join('|')})$`, 'i');
  return (name: string) => re.test(name);
};
export const isImportableLog = extTest(LOG_IMPORT_EXTS);
export const isOpenableLog = extTest(LOG_OPEN_EXTS);
const isLibraryMission = extTest(['kmission']);
// `.txt` is no mission file: the SD-card blackbox logs use it.
const isMissionFile = extTest(['mission', 'plan', 'waypoints']);
const isLayerFile = extTest(['kml', 'kmz']);

export type DropKind = 'library' | 'mission' | 'log' | 'layer';

export interface DropPlan {
  kind: DropKind;
  /** Every dropped path: the log importers report or skip the ones they do not take. */
  paths: string[];
  library: string[];
  /** The one plain mission file a drop loads. */
  mission: string | null;
  layers: string[];
}

/** Precedence: library > mission > log > layer, so a layer file mixed into a log drop is handled as before. */
export function classifyDrop(paths: string[]): DropPlan | null {
  const library = paths.filter(isLibraryMission);
  const mission = paths.find(isMissionFile) ?? null;
  const layers = paths.filter(isLayerFile);
  const kind: DropKind | null = library.length ? 'library'
    : mission ? 'mission'
    : paths.some(isImportableLog) ? 'log'
    : layers.length ? 'layer'
    : null;
  return kind ? { kind, paths, library, mission, layers } : null;
}

/** The panel that takes a drop: `hit` decides the drop (an ancestor of the element under the pointer),
 *  `shell` is the box its zone covers. */
export interface PanelTarget {
  tab: 'logbook' | 'airspace';
  hit: string;
  shell: string;
}

const LOGBOOK_TARGET: PanelTarget = { tab: 'logbook', hit: '.lbv2', shell: '.lbv2 .ps' };
const AIRSPACE_TARGET: PanelTarget = { tab: 'airspace', hit: '.airspace-host', shell: '.airspace-host .ps' };

export function panelTarget(kind: DropKind): PanelTarget | null {
  return kind === 'log' ? LOGBOOK_TARGET : kind === 'layer' ? AIRSPACE_TARGET : null;
}

export interface ZoneLabel {
  key: string;
  icon: ButtonIcon;
}

export interface DropZones {
  panel: (PanelTarget & { label: ZoneLabel }) | null;
  /** The window outside the panel zone. */
  rest: ZoneLabel | null;
}

export interface DropContext {
  canImportLog: boolean;
  /** Desktop, disconnected, logging on, no import running. */
  canOpenLog: boolean;
  /** The Airspace Manager's tab is there (the manager is on, or a flight controller with zones is connected). */
  layerPanel: boolean;
}

/** The zones a drag shows; null when the drop would do nothing. */
export function dropZones(plan: DropPlan, ctx: DropContext): DropZones | null {
  switch (plan.kind) {
    case 'library':
      return { panel: null, rest: { key: plan.mission ? 'fileDrop.addLibraryAndLoad' : 'fileDrop.addLibrary', icon: 'library' } };
    case 'mission':
      return { panel: null, rest: { key: 'fileDrop.loadMission', icon: 'map' } };
    case 'layer':
      return {
        panel: ctx.layerPanel ? { ...AIRSPACE_TARGET, label: { key: 'fileDrop.importLayer', icon: 'import' } } : null,
        rest: { key: 'fileDrop.showLayer', icon: 'map' },
      };
    case 'log': {
      const panel = ctx.canImportLog ? { ...LOGBOOK_TARGET, label: { key: 'fileDrop.importLog', icon: 'import' as const } } : null;
      const rest = ctx.canOpenLog && plan.paths.some(isOpenableLog) ? { key: 'fileDrop.openLog', icon: 'open' as const } : null;
      return panel || rest ? { panel, rest } : null;
    }
  }
}
