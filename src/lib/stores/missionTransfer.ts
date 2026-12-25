// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

import { writable, get } from 'svelte/store';
import { listen } from '@tauri-apps/api/event';

export interface MissionTransfer {
  kind: 'download' | 'upload';
  current: number;
  total: number;
}

/** The one running FC mission transfer, `null` when idle. Outside the panels: a transfer outlives a
 *  panel that is closed and reopened, and the connect prompt and the control panel start one too. */
export const missionTransfer = writable<MissionTransfer | null>(null);

/** Rejects while another transfer runs: a MAVLink link has one mission receiver, and two transfers
 *  would cross their planner state. MSP and MAVLink emit the same progress events, no total before
 *  the first. */
export async function runMissionTransfer<T>(kind: MissionTransfer['kind'], task: () => Promise<T>): Promise<T> {
  if (get(missionTransfer)) throw new Error('another mission transfer is running');
  missionTransfer.set({ kind, current: 0, total: 0 });
  let unlisten: (() => void) | undefined;
  try {
    unlisten = await listen<{ current: number; total: number }>(`mission-${kind}-progress`, (e) =>
      missionTransfer.set({ kind, current: e.payload.current, total: e.payload.total }),
    );
    return await task();
  } finally {
    unlisten?.();
    missionTransfer.set(null);
  }
}
