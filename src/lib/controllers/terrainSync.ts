// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// The terrain pre-sync offered after an ArduPilot mission upload with a terrain-following leg; it runs under the mission
// transfer lock (`missionTransfer` kind 'terrain'). Dev-Docs active/ARDUPILOT_TERRAIN_SUPPLY.md.

import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { get } from 'svelte/store';
import { t } from 'svelte-i18n';
import { connection, linkIsArduPilot } from '$lib/stores/connection';
import { activeVehicleId, vehicles } from '$lib/stores/vehicles';
import { autopilotSystem } from '$lib/stores/autopilotSystem';
import { runMissionTransfer, transferRunning } from '$lib/stores/missionTransfer';
import { fcLoiterRadius, isArmed } from '$lib/controllers/vehicleControl';
import { fcUidFor, rememberTerrainSync, terrainSyncDebug, terrainSyncedPlan, terrainSyncRemembered, type TerrainSyncDebug } from '$lib/stores/terrainSync';
import { terrainSyncPaths, terrainSyncSignature, type SyncPath } from '$lib/helpers/terrainSyncPaths';
import type { ArduWaypoint } from '$lib/helpers/arduMissionTypes';
import type { ArduPosContext } from '$lib/helpers/arduTakeoffAnchor';
import type { VehicleClass } from '$lib/helpers/arduCommandCatalog';
import type { DialogOptions } from '$lib/components/ConfirmDialog.svelte';

/** commands/terrain.rs `PresyncResult`. */
interface PresyncResult {
  status: 'done' | 'cancelled' | 'armed' | 'disconnected' | 'failed';
  error: string | null;
  spacing: number;
  blocks: number;
}

const ERROR_KEYS: Readonly<Record<string, string>> = {
  not_ardupilot: 'terrainSync.errNotArdupilot',
  params_unreadable: 'terrainSync.errParams',
  terrain_disabled: 'terrainSync.errDisabled',
  no_check_reply: 'terrainSync.errNoReply',
  no_storage: 'terrainSync.errNoStorage',
  no_terrain_data: 'terrainSync.errNoTerrain',
  block_timeout: 'terrainSync.errBlockTimeout',
  spacing_changed: 'terrainSync.errSpacingChanged',
  download_disabled: 'terrainSync.errDownloadDisabled',
};

export interface TerrainSyncOffer {
  /** The plan as edited; the upload form (`missionForUpload`) keeps its TRN items. */
  wps: ArduWaypoint[];
  vehicleId: string | null;
  ctx: ArduPosContext;
  vehicle: VehicleClass | null;
  confirm: (opts: DialogOptions) => Promise<string | null>;
  setStatus: (text: string, ok?: boolean) => void;
}

function arduPilotFc(vehicleId: string | null): boolean {
  if (get(autopilotSystem) !== 'ardupilot' || !linkIsArduPilot(get(connection))) return false;
  const v = vehicleId ? get(vehicles).get(vehicleId) : undefined;
  return (v?.fcVariant ?? get(connection).fcInfo?.fc_variant ?? '').toLowerCase().startsWith('ardu');
}

/** Still the vehicle on screen, disarmed, nothing else transferring. */
function eligible(vehicleId: string | null): boolean {
  return arduPilotFc(vehicleId) && get(activeVehicleId) === vehicleId && !get(isArmed) && !get(transferRunning);
}

function setDebug(state: TerrainSyncDebug['state'], detail = ''): void {
  if (import.meta.env.DEV) terrainSyncDebug.update((d) => ({ ...d, state, detail }));
}

/** Call after a completed upload. Not asked again for a track this FC got in full in this session. */
export async function offerTerrainSync(o: TerrainSyncOffer): Promise<void> {
  if (!eligible(o.vehicleId)) return;
  const paths = terrainSyncPaths(o.wps, o.ctx, o.vehicle, get(fcLoiterRadius));
  if (paths.length === 0) return;
  const uid = fcUidFor(o.vehicleId);
  const last = uid ? terrainSyncRemembered(uid) : undefined;
  if (last) {
    const spacing = await invoke<number | null>('mav_read_param', { vehicleId: o.vehicleId, name: 'TERRAIN_SPACING' }).catch(() => null);
    if (spacing != null && terrainSyncSignature(paths, Math.round(spacing)) === last) {
      setDebug('skipped', 'track unchanged since the last pre-sync');
      terrainSyncedPlan.set(o.wps);
      return;
    }
  }
  const tr = get(t);
  const ans = await o.confirm({
    title: tr('terrainSync.title'),
    message: tr('terrainSync.message'),
    buttons: [{ label: tr('terrainSync.presync'), value: 'presync', primary: true }],
    cancelLabel: tr('terrainSync.stream'),
  });
  // Armed, switched or another transfer started under the question.
  if (ans !== 'presync' || !eligible(o.vehicleId)) return;
  if (await runTerrainSync(paths, o.vehicleId, uid, o.setStatus)) terrainSyncedPlan.set(o.wps);
}

/** True when the sync ran to its end. */
async function runTerrainSync(paths: SyncPath[], vehicleId: string | null, uid: string | null, setStatus: (text: string, ok?: boolean) => void): Promise<boolean> {
  const tr = get(t);
  let unlisten: (() => void) | undefined;
  if (import.meta.env.DEV) {
    terrainSyncDebug.set({ state: 'running', current: 0, total: 0, onCard: 0, spacing: null, detail: `${paths.length} paths` });
    unlisten = await listen<{ current: number; total: number; onCard: boolean; vehicleId?: string }>('mission-terrain-progress', (e) => {
      if (vehicleId && e.payload.vehicleId && e.payload.vehicleId !== vehicleId) return;
      const { current, total, onCard } = e.payload;
      terrainSyncDebug.update((d) => ({ ...d, current, total, onCard: d.onCard + (current > 0 && onCard ? 1 : 0) }));
    });
  }
  try {
    const r = await runMissionTransfer('terrain', () => invoke<PresyncResult>('terrain_presync_start', { vehicleId, paths }), vehicleId);
    console.debug('[terrain-sync] result', r);
    if (import.meta.env.DEV) terrainSyncDebug.update((d) => ({ ...d, state: r.status, spacing: r.spacing, detail: r.error ?? `${r.blocks} blocks` }));
    switch (r.status) {
      case 'done':
        if (uid) rememberTerrainSync(uid, terrainSyncSignature(paths, r.spacing));
        setStatus(tr('terrainSync.done', { values: { count: r.blocks } }), true);
        return true;
      case 'cancelled':
        setStatus(tr('terrainSync.cancelled'));
        break;
      case 'failed':
        setStatus(tr(ERROR_KEYS[r.error ?? ''] ?? 'terrainSync.failed', { values: { error: r.error ?? '' } }));
        break;
      // Armed or link gone: what is missing streams in flight.
      default:
        break;
    }
  } catch (e) {
    setDebug('failed', String(e));
    setStatus(tr('terrainSync.failed', { values: { error: String(e) } }));
  } finally {
    unlisten?.();
  }
  return false;
}

/** Ends the running pre-sync after the message in flight; what reached the card stays there. */
export function cancelTerrainSync(): void {
  void invoke('terrain_presync_cancel').catch(() => {});
}
