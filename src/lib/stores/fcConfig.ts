// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// FC Config panel state of the active vehicle. Written by controllers/fcConfig.ts only (views read it);
// dropped on disconnect and vehicle switch.

import { derived, writable } from 'svelte/store';
import { connection, connectProgress } from './connection';
import { activeVehicle } from './vehicles';
import { rcEngaged } from './rcEngage';
import { systemOf, type FcSystem } from '$lib/helpers/fcconfig/system';
import { isNonDefault } from '$lib/helpers/fcconfig/params';
import type { ParamEntry, ParamMeta, ParamMetaSet, ParamValue } from '$lib/types/fcParams';

export const fcConfigSystem = derived([connection, activeVehicle], ([c, v]) => systemOf(c, v));

/** Why the panel sends nothing to the FC right now: the connect sequence still reads its configuration, or
 *  Kite streams RC to the vehicle. null = free. */
export type FcParamsLock = 'connecting' | 'rc' | null;

export const fcParamsLock = derived([connection, connectProgress, rcEngaged], ([c, p, rc]): FcParamsLock => {
  if (c.status !== 'connected' || p !== null) return 'connecting';
  return rc.on ? 'rc' : null;
});

/** `full`: one full read · `blocks`: INAV block by block · `meta`: INAV list from the metadata, values on screen. */
export type ParamListSource = 'full' | 'blocks' | 'meta';

export interface FcParamsState {
  vehicleId: string | null;
  system: FcSystem | null;
  /** The user started loading for this vehicle; nothing is read from the FC before. */
  started: boolean;
  source: ParamListSource | null;
  names: string[];
  entries: Map<string, ParamEntry>;
  /** A running full or block read. */
  load: { kind: 'full' | 'blocks'; done: number; total: number } | null;
  error: string | null;
  /** Every parameter of the FC is in `entries`. */
  complete: boolean;
}

export function emptyParams(): FcParamsState {
  return { vehicleId: null, system: null, started: false, source: null, names: [], entries: new Map(), load: null, error: null, complete: false };
}

export const fcParams = writable<FcParamsState>(emptyParams());

export interface FcMetaState {
  status: 'idle' | 'loading' | 'ok' | 'error';
  set: ParamMetaSet | null;
  byName: Map<string, ParamMeta>;
  error: string | null;
}

export function emptyMeta(): FcMetaState {
  return { status: 'idle', set: null, byName: new Map(), error: null };
}

export const fcParamMeta = writable<FcMetaState>(emptyMeta());

/** Unsent edits by parameter name. */
export const fcParamEdits = writable<Map<string, ParamValue>>(new Map());

export interface FcParamRowState {
  sending: boolean;
  /** Error code of the last write (`rejected:<v>`, `timeout`, …). */
  error: string | null;
}

export const fcParamRows = writable<Map<string, FcParamRowState>>(new Map());

export interface FcWriteSession {
  /** INAV: values were set since the last EEPROM save. */
  unsaved: boolean;
  rebootNeeded: boolean;
  setAll: { done: number; total: number } | null;
  summary: { ok: number; failed: number } | null;
  saving: boolean;
  /** `ok` or the error code of the last save. */
  saveResult: string | null;
}

export function emptySession(): FcWriteSession {
  return { unsaved: false, rebootNeeded: false, setAll: null, summary: null, saving: false, saveResult: null };
}

export const fcWriteSession = writable<FcWriteSession>(emptySession());

export interface FcParamsView {
  search: string;
  modifiedOnly: boolean;
  nonDefaultOnly: boolean;
}

export const fcParamsView = writable<FcParamsView>({ search: '', modifiedOnly: false, nonDefaultOnly: false });

/** The list after search and filters (the header shows its count). The lower-case search text per name is rebuilt
 *  only when the list or the metadata changes, not with every loaded value. */
export const fcParamsFiltered = (() => {
  let hayNames: string[] | null = null;
  let hayMeta: Map<string, ParamMeta> | null = null;
  let hay = new Map<string, string>();
  return derived([fcParams, fcParamMeta, fcParamEdits, fcParamsView], ([st, meta, edits, v]) => {
    const byName = meta.byName;
    if (st.names !== hayNames || byName !== hayMeta) {
      hay = new Map();
      for (const n of st.names) {
        const m = byName.get(n);
        hay.set(n, `${n} ${m?.displayName ?? ''} ${m?.description ?? ''}`.toLowerCase());
      }
      hayNames = st.names;
      hayMeta = byName;
    }
    const defaultsKnown = st.names.some((n) => st.entries.get(n)?.default != null || byName.get(n)?.default != null);
    const q = v.search.trim().toLowerCase();
    const nonDefault = v.nonDefaultOnly && defaultsKnown;
    const names = !q && !v.modifiedOnly && !nonDefault ? st.names : st.names.filter((n) => {
      if (v.modifiedOnly && !edits.has(n)) return false;
      if (nonDefault && isNonDefault(st.entries.get(n) ?? null, byName.get(n) ?? null) !== true) return false;
      return !q || (hay.get(n) ?? n.toLowerCase()).includes(q);
    });
    return { names, defaultsKnown };
  });
})();

/** Neighbouring-version notices the user dismissed, by vehicle and version; for the app session only. */
export const fcMetaNoticeDismissed = writable<Set<string>>(new Set());
