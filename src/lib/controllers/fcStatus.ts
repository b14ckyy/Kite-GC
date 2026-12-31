// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// Live data of the FC Config Status tab while it is on screen (stores/fcStatus.ts). INAV is polled over MSP, on a
// tunnel link too, and never while `fcParamsLock` is set; ArduPilot / PX4 only listen. Dev-Docs active/FC_CONFIG.md.

import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { get } from 'svelte/store';
import { isActive } from '$lib/stores/vehicles';
import { fcParamsLock } from '$lib/stores/fcConfig';
import { emptyStatus, fcStatusLive } from '$lib/stores/fcStatus';
import { helperFor, type FcSystem } from '$lib/helpers/fcconfig/system';
import { errorCode } from '$lib/helpers/fcconfig/params';
import type { InavStatusReply, MavSystemHealth, StatusPart } from '$lib/types/fcStatus';

/** Pause after each reply: about 1 Hz on a fast link, and a slow one never queues requests. */
const POLL_GAP_MS = 1000;
const STORAGE_EVERY_MS = 10_000;
const LOCK_RECHECK_MS = 500;

/** Bumped by every start and stop: a reply or event for an older run is dropped. */
let gen = 0;

/** Starts the data of the tab for the active vehicle; the returned function stops it and clears the data. */
export function startFcStatus(system: FcSystem): () => void {
  const g = ++gen;
  fcStatusLive.set(emptyStatus());
  const stop = helperFor(system).status.source === 'msp' ? pollInav(g) : listenMav(g);
  return () => {
    stop();
    if (g !== gen) return;
    gen++;
    fcStatusLive.set(emptyStatus());
  };
}

function okOf<T>(p: StatusPart<T> | null): T | null {
  return p !== null && typeof p === 'object' ? p.ok : null;
}

/** A failed or not requested part keeps the last value. */
function merge<T>(prev: T | null, p: StatusPart<T> | null): T | null {
  if (p === null || p === 'failed') return prev;
  return okOf(p);
}

function pollInav(g: number): () => void {
  let timer: ReturnType<typeof setTimeout> | null = null;
  let blackboxKnown = false;
  let flashWanted = true;
  let sdWanted = true;
  let storageAt = -Infinity;

  const next = (ms: number) => {
    if (g === gen) timer = setTimeout(() => void tick(), ms);
  };

  async function tick(): Promise<void> {
    timer = null;
    if (g !== gen) return;
    if (get(fcParamsLock) !== null) {
      next(LOCK_RECHECK_MS);
      return;
    }
    const storage = Date.now() - storageAt >= STORAGE_EVERY_MS;
    const args = { blackbox: !blackboxKnown, flash: storage && flashWanted, sd: storage && sdWanted };
    try {
      const r = await invoke<InavStatusReply>('fc_status_inav', args);
      if (g !== gen) return;
      if (r.blackbox !== null && r.blackbox !== 'failed') blackboxKnown = true;
      // No chip, no card slot: not asked again.
      const flash = okOf(r.flash);
      if (r.flash === 'unsupported' || (flash && flash.total === 0)) flashWanted = false;
      const sd = okOf(r.sd);
      if (r.sd === 'unsupported' || (sd && !sd.supported)) sdWanted = false;
      if (storage && r.flash !== 'failed' && r.sd !== 'failed') storageAt = Date.now();
      const parts = [r.sensors, r.battery, r.gps, r.blackbox, r.flash, r.sd];
      const error = parts.includes('failed') ? 'incomplete' : null;
      if (error && get(fcStatusLive).error !== error) console.warn('[fc-status] INAV status poll incomplete: a request got no reply');
      fcStatusLive.update((s) => ({
        ...s,
        error,
        inav: {
          status: r.status,
          sensors: merge(s.inav?.sensors ?? null, r.sensors),
          battery: merge(s.inav?.battery ?? null, r.battery),
          gps: merge(s.inav?.gps ?? null, r.gps),
          blackbox: merge(s.inav?.blackbox ?? null, r.blackbox),
          flash: merge(s.inav?.flash ?? null, r.flash),
          sd: merge(s.inav?.sd ?? null, r.sd),
        },
      }));
    } catch (e) {
      if (g !== gen) return;
      const code = errorCode(e);
      if (get(fcStatusLive).error !== code) console.warn(`[fc-status] INAV status poll failed: ${code}`);
      fcStatusLive.update((s) => ({ ...s, error: code }));
    }
    next(POLL_GAP_MS);
  }

  void tick();
  return () => {
    if (timer) clearTimeout(timer);
    timer = null;
  };
}

function listenMav(g: number): () => void {
  let unlisten: UnlistenFn | null = null;
  let stopped = false;
  listen<MavSystemHealth>('telemetry-system', (e) => {
    if (g !== gen || !isActive(e.payload)) return;
    fcStatusLive.update((s) => ({ ...s, mav: e.payload }));
  })
    .then((u) => {
      if (stopped) u();
      else unlisten = u;
    })
    .catch((e) => console.warn('[fc-status] telemetry-system listener failed', e));
  return () => {
    stopped = true;
    unlisten?.();
  };
}
