// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

import { writable, derived, get } from 'svelte/store';
import { listen } from '@tauri-apps/api/event';

export interface MissionTransfer {
  /** `terrain`: the ArduPilot terrain pre-sync (controllers/terrainSync.ts), counted in blocks. */
  kind: 'download' | 'upload' | 'terrain';
  /** A clear runs as an upload; only its label differs. */
  clearing?: boolean;
  current: number;
  total: number;
}

/** The one running FC mission transfer, `null` when idle. Outside the panels: a transfer outlives a
 *  panel that is closed and reopened, and the connect prompt and the control panel start one too. */
export const missionTransfer = writable<MissionTransfer | null>(null);

/** A transfer runs: no other FC transfer may start, and the INAV planner locks its editing (a download's result
 *  would replace the edit). Notifies only when it flips, not per progress step. */
export const transferRunning = derived(missionTransfer, (t) => t !== null);

/** The edit lock: a terrain pre-sync keeps the plan editable (its block list is fixed at its start; the next upload
 *  asks again for a changed track). `transferRunning` still locks the FC transfers. */
export const transferLocksEditing = derived(missionTransfer, (t) => t !== null && t.kind !== 'terrain');

/** An upload refused before anything went to the FC, which holds what it held (`NOT_SENT_ERROR`,
 *  commands/mission.rs): its message without the prefix, else null. */
export function notSentMessage(e: unknown): string | null {
  const s = String(e);
  return s.startsWith('not-sent:') ? s.slice('not-sent:'.length) : null;
}

/** Rejects while another transfer runs: two transfers would cross their planner state. MSP and MAVLink
 *  emit the same progress events, no total before the first. MAVLink events name their vehicle; with
 *  `vehicleId` given, another vehicle's (a fleet upload) do not move this transfer's progress. */
export async function runMissionTransfer<T>(
  kind: MissionTransfer['kind'],
  task: () => Promise<T>,
  vehicleId: string | null = null,
  clearing = false,
): Promise<T> {
  if (get(missionTransfer)) throw new Error('another mission transfer is running');
  missionTransfer.set({ kind, clearing, current: 0, total: 0 });
  let unlisten: (() => void) | undefined;
  try {
    unlisten = await listen<{ current: number; total: number; vehicleId?: string }>(`mission-${kind}-progress`, (e) => {
      if (vehicleId && e.payload.vehicleId && e.payload.vehicleId !== vehicleId) return;
      missionTransfer.set({ kind, clearing, current: e.payload.current, total: e.payload.total });
    });
    return await task();
  } finally {
    unlisten?.();
    missionTransfer.set(null);
  }
}
