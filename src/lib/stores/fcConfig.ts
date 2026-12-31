// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// FC Config panel state of the active vehicle. Written by controllers/fcConfig.ts only (views read it);
// dropped on disconnect and vehicle switch.

import { derived, writable } from 'svelte/store';
import { connection, connectProgress } from './connection';
import { activeVehicle } from './vehicles';
import { rcEngaged } from './rcEngage';
import { systemOf, type FcSystem } from '$lib/helpers/fcconfig/system';
import type { ParamEntry, ParamMeta, ParamMetaSet, ParamValue } from '$lib/types/fcParams';

export const fcConfigSystem = derived([connection, activeVehicle], ([c, v]) => systemOf(c, v?.fcVariant ?? null));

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
