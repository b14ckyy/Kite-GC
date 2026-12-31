// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// Data of the FC Config Status tab while it is on screen (stores/fcStatus.ts). Live values come from telemetry; only
// INAV over the MSP tunnel polls them itself. The configuration is read once on open (and on refresh), never while
// `fcParamsLock` is set or a parameter list read runs. Dev-Docs active/FC_CONFIG.md.

import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { get } from 'svelte/store';
import { activeVehicle, activeVehicleId, isActive } from '$lib/stores/vehicles';
import { connection } from '$lib/stores/connection';
import { fcParamMeta, fcParams, fcParamsLock } from '$lib/stores/fcConfig';
import { emptyStatus, fcStatusLive, type InavConfig } from '$lib/stores/fcStatus';
import type { FcSystem } from '$lib/helpers/fcconfig/system';
import type { VehicleClass } from '$lib/helpers/arduCommandCatalog';
import { errorCode } from '$lib/helpers/fcconfig/params';
import { staticParamNames } from '$lib/helpers/fcconfig/statusConfig';
import type { ParamEntry } from '$lib/types/fcParams';
import type { InavConfigReply, InavLiveReply, InavSystemEvent, MavSystemHealth, StatusPart } from '$lib/types/fcStatus';

/** Pause after each tunnel reply: the tunnel scheduler polls nothing else, and a slow radio must keep room. */
const TUNNEL_GAP_MS = 3000;
const WAIT_RECHECK_MS = 500;

/** `poll`: INAV over the MSP tunnel · `direct`: INAV over MSP · `mav`: ArduPilot / PX4. */
export type StatusFeed = 'poll' | 'direct' | 'mav';

/** Bumped by every start and stop: a reply or event for an older run is dropped. */
let gen = 0;
let current: { g: number; system: FcSystem; feed: StatusFeed; cls: VehicleClass | null; staticGen: number } | null = null;

/** Starts the data of the tab for the active vehicle; the returned function stops it and clears the data. */
export function startFcStatus(system: FcSystem, feed: StatusFeed, cls: VehicleClass | null): () => void {
  const g = ++gen;
  fcStatusLive.set(emptyStatus());
  current = { g, system, feed, cls, staticGen: 0 };
  const stops: (() => void)[] = [listenTo(g, 'telemetry-system', onSystem), listenTo(g, 'telemetry-rc-channels', onRc), cancelOnRc()];
  if (feed === 'poll') stops.push(pollInav(g));
  void loadStatic(g);
  return () => {
    for (const s of stops) s();
    if (g !== gen) return;
    gen++;
    current = null;
    fcStatusLive.set(emptyStatus());
  };
}

export function refreshFcStatus(): void {
  if (current) void loadStatic(current.g);
}

/** RC control engaging ends a running parameter read of the tab; `fc_params_cancel` costs nothing when none runs. */
function cancelOnRc(): () => void {
  let prev = get(fcParamsLock);
  return fcParamsLock.subscribe((l) => {
    if (l === 'rc' && prev !== 'rc') void invoke('fc_params_cancel').catch(() => {});
    prev = l;
  });
}

function onSystem(p: InavSystemEvent | MavSystemHealth): void {
  if ('cycle_time_us' in p) fcStatusLive.update((s) => ({ ...s, inavSys: p }));
  else fcStatusLive.update((s) => ({ ...s, mav: p }));
}

function onRc(p: { value: number[] }): void {
  fcStatusLive.update((s) => ({ ...s, rc: p.value }));
}

function listenTo<T>(g: number, event: string, on: (p: T) => void): () => void {
  let unlisten: UnlistenFn | null = null;
  let stopped = false;
  listen<T>(event, (e) => {
    if (g === gen && isActive(e.payload)) on(e.payload);
  })
    .then((u) => {
      if (stopped) u();
      else unlisten = u;
    })
    .catch((e) => console.warn(`[fc-status] ${event} listener failed`, e));
  return () => {
    stopped = true;
    unlisten?.();
  };
}

function okOf<T>(p: StatusPart<T> | null): T | null {
  return p !== null && typeof p === 'object' ? p.ok : null;
}

/** A failed part keeps the last value. */
function merge<T>(prev: T | null, p: StatusPart<T> | null): T | null {
  if (p === null || p === 'failed') return prev;
  return okOf(p);
}

const sleep = (ms: number) => new Promise<void>((r) => setTimeout(r, ms));

function pollInav(g: number): () => void {
  let timer: ReturnType<typeof setTimeout> | null = null;
  const next = (ms: number) => {
    if (g === gen) timer = setTimeout(() => void tick(), ms);
  };

  async function tick(): Promise<void> {
    timer = null;
    if (g !== gen) return;
    if (get(fcParamsLock) !== null) {
      next(WAIT_RECHECK_MS);
      return;
    }
    try {
      const r = await invoke<InavLiveReply>('fc_status_inav');
      if (g !== gen) return;
      const error = [r.sensors, r.battery, r.gps].includes('failed') ? 'incomplete' : null;
      if (error && get(fcStatusLive).error !== error) console.warn('[fc-status] INAV status poll incomplete: a request got no reply');
      fcStatusLive.update((s) => ({
        ...s,
        error,
        inavPoll: {
          armingFlags: r.status.arming_flags,
          cpuLoad: r.status.cpu_load,
          cycleTimeUs: r.status.cycle_time_us,
          i2cErrors: r.status.i2c_errors,
          activeBoxes: null,
          activeModes: r.status.active_modes,
          sensors: merge(s.inavPoll?.sensors ?? null, r.sensors),
          battery: merge(s.inavPoll?.battery ?? null, r.battery),
          gps: merge(s.inavPoll?.gps ?? null, r.gps),
        },
      }));
    } catch (e) {
      if (g !== gen) return;
      const code = errorCode(e);
      if (get(fcStatusLive).error !== code) console.warn(`[fc-status] INAV status poll failed: ${code}`);
      fcStatusLive.update((s) => ({ ...s, error: code }));
    }
    next(TUNNEL_GAP_MS);
  }

  void tick();
  return () => {
    if (timer) clearTimeout(timer);
    timer = null;
  };
}

function inavConfigOf(r: InavConfigReply, prev: InavConfig | null): InavConfig {
  return {
    blackbox: merge(prev?.blackbox ?? null, r.blackbox),
    flash: merge(prev?.flash ?? null, r.flash),
    sd: merge(prev?.sd ?? null, r.sd),
    serial: merge(prev?.serial ?? null, r.serial),
    modes: merge(prev?.modes ?? null, r.modes),
    boxIds: merge(prev?.boxIds ?? null, r.box_ids),
  };
}

/** Parameters the Parameters tab already holds for this vehicle cost nothing; after its complete read a missing
 *  name does not exist. */
function cachedParams(names: string[], vid: string): { have: Map<string, ParamEntry>; missing: string[] } {
  const st = get(fcParams);
  const have = new Map<string, ParamEntry>();
  if (st.vehicleId !== vid) return { have, missing: names };
  for (const n of names) {
    const e = st.entries.get(n);
    if (e) have.set(n, e);
  }
  return { have, missing: st.complete ? [] : names.filter((n) => !have.has(n)) };
}

async function loadStatic(g: number): Promise<void> {
  const run = current;
  if (!run || run.g !== g) return;
  const my = ++run.staticGen;
  const stale = () => g !== gen || run.staticGen !== my;
  fcStatusLive.update((s) => ({ ...s, staticState: 'waiting' }));
  while (!stale() && (get(fcParamsLock) !== null || get(fcParams).load !== null)) await sleep(WAIT_RECHECK_MS);
  const vid = get(activeVehicleId);
  if (stale() || !vid) return;
  fcStatusLive.update((s) => ({ ...s, staticState: 'loading' }));
  let failed = false;
  if (run.system === 'inav') {
    try {
      const r = await invoke<InavConfigReply>('fc_status_inav_config', { boxIds: run.feed === 'poll' });
      if (stale()) return;
      failed = [r.blackbox, r.flash, r.sd, r.serial, r.modes, r.box_ids].includes('failed');
      fcStatusLive.update((s) => ({ ...s, inavConfig: inavConfigOf(r, s.inavConfig) }));
    } catch (e) {
      if (stale()) return;
      failed = true;
      console.warn(`[fc-status] INAV configuration read failed: ${errorCode(e)}`);
    }
  }
  const names = staticParamNames(run.system, run.cls, get(activeVehicle)?.fcVersion ?? get(connection).fcInfo?.fc_version ?? '');
  const cached = cachedParams([...names.certain, ...names.optional], vid);
  const { have } = cached;
  // Never a name the metadata shows not to exist; without metadata the certain ones first.
  const meta = get(fcParamMeta);
  const known = meta.set?.system === run.system && meta.byName.size ? meta.byName : null;
  const certain = new Set(names.certain);
  const missing = cached.missing.filter((n) => (known ? known.has(n) : certain.has(n)));
  let read: ParamEntry[] = [];
  // A lock that came up meanwhile leaves the names for the refresh button.
  if (missing.length && get(fcParamsLock) !== null) failed = true;
  else if (missing.length) {
    try {
      read = await invoke<ParamEntry[]>('fc_params_read_names', { vehicleId: vid, names: missing });
    } catch (e) {
      if (stale()) return;
      const code = errorCode(e);
      // Cancelled by RC control or another read: the names are still unknown, the refresh reads them.
      failed = true;
      if (code !== 'cancelled') console.warn(`[fc-status] parameter read failed: ${code}`);
    }
  }
  if (stale()) return;
  const params = new Map(have);
  for (const e of read) params.set(e.name, e);
  fcStatusLive.update((s) => ({ ...s, params, staticState: failed ? 'error' : 'done' }));
  // Neither a complete list nor metadata: the optional names follow in a second read (a missing MAVLink name costs a
  // timeout, so they never hold up the first result); its failure leaves the first result as it is.
  const optional = known ? [] : cached.missing.filter((n) => !certain.has(n));
  if (!optional.length || get(fcParamsLock) !== null) return;
  try {
    const more = await invoke<ParamEntry[]>('fc_params_read_names', { vehicleId: vid, names: optional });
    if (stale() || !more.length) return;
    fcStatusLive.update((s) => {
      const next = new Map(s.params);
      for (const e of more) next.set(e.name, e);
      return { ...s, params: next };
    });
  } catch (e) {
    if (!stale()) console.debug(`[fc-status] optional parameter read ended: ${errorCode(e)}`);
  }
}
