// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// The mission dialogs the page mounts once (MissionDialogHost.svelte), for controllers without a component.

import type { SaveUi } from './missionLibrarySave';

export type ReplaceAnswer = 'discard' | 'save' | null;

/** `several`: more than one INAV tab is replaced. `hidden`: the mission is the one kept in memory for the
 *  editor that is not on screen. */
export interface ReplaceSubject {
  several: boolean;
  hidden: 'inav' | 'mav' | null;
}

export interface MissionDialogHost {
  saveUi: SaveUi;
  /** Null is Cancel. */
  askReplace(subject: ReplaceSubject): Promise<ReplaceAnswer>;
}

let host: MissionDialogHost | null = null;

/** Returns the unregister. */
export function registerMissionDialogs(h: MissionDialogHost): () => void {
  host = h;
  return () => {
    if (host === h) host = null;
  };
}

export function missionDialogs(): MissionDialogHost | null {
  return host;
}
