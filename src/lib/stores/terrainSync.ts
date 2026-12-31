// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// ArduPilot terrain pre-sync: what each FC (by hardware id) got in this session, and the Debug Monitor's view.

import { get, writable } from 'svelte/store';
import { connection } from './connection';
import { vehicles } from './vehicles';

/** Signature of the terrain track of the last completed pre-sync, per FC hardware id; this session only. */
const synced = new Map<string, string>();

export function terrainSyncRemembered(uid: string): string | undefined {
  return synced.get(uid);
}

export function rememberTerrainSync(uid: string, signature: string): void {
  synced.set(uid, signature);
}

/** A mission downloaded from the FC counts as new: its next upload asks again. */
export function forgetTerrainSync(uid: string | null): void {
  if (uid) synced.delete(uid);
}

/** The FC hardware id of `vehicleId` (the primary's entry carries the handshake's); with no vehicle, the connected
 *  FC's. null when none is reported. */
export function fcUidFor(vehicleId: string | null): string | null {
  if (vehicleId) return get(vehicles).get(vehicleId)?.fcUid ?? null;
  return get(connection).fcInfo?.fc_uid ?? null;
}

/** The plan (by identity) whose terrain legs are on the FC's card after a pre-sync; an edit replaces the plan. */
export const terrainSyncedPlan = writable<readonly unknown[] | null>(null);

export interface TerrainSyncDebug {
  state: 'idle' | 'running' | 'done' | 'cancelled' | 'armed' | 'disconnected' | 'failed' | 'skipped';
  current: number;
  total: number;
  /** Blocks found complete on the FC's card without a request. */
  onCard: number;
  spacing: number | null;
  detail: string;
}

/** Dev builds only. */
export const terrainSyncDebug = writable<TerrainSyncDebug>({ state: 'idle', current: 0, total: 0, onCard: 0, spacing: null, detail: '' });
