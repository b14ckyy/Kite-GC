// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// FC Config parameter traffic of the active vehicle (stores/fcConfig.ts). Nothing is read before the user starts a load or
// while `fcParamsLock` is set; leaving the Parameters tab stops reads, closing the panel also Set All. Dev-Docs active/FC_CONFIG.md.

import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { get } from 'svelte/store';
import { connection } from '$lib/stores/connection';
import { activeVehicleId } from '$lib/stores/vehicles';
import { emptyFcConfigDebug, fcConfigDebug, type FcConfigDebug } from '$lib/stores/fcConfigDebug';
import {
  emptyMeta,
  emptyParams,
  emptySession,
  fcConfigSystem,
  fcMetaNoticeDismissed,
  fcParamEdits,
  fcParamMeta,
  fcParamRows,
  fcParams,
  fcParamsLock,
  fcWriteSession,
  type FcParamRowState,
  type FcParamsState,
} from '$lib/stores/fcConfig';
import { helperFor } from '$lib/helpers/fcconfig/system';
import { errorCode, parseRejected, valuesEqual } from '$lib/helpers/fcconfig/params';
import { absentRows, applyRangeReply, nextStep, viewOf, type IndexView, type LazyOptions, type LazyStep } from '$lib/helpers/fcconfig/indexPlan';
import type { ParamBlock, ParamEntry, ParamMetaSet, ParamProgressEvent, ParamValue } from '$lib/types/fcParams';

const LAZY_DEBOUNCE_MS = 150;
/** Settings per range or name read: on a slow link the screen fills piece by piece. */
const LAZY_CHUNK = 10;
const LAZY_OPTIONS: LazyOptions = { chunk: LAZY_CHUNK, slack: 2, maxTries: 3 };
/** Bounds one pump; a new one starts when the rows on screen or the list change. */
const LAZY_MAX_ROUNDS = 60;

let started = false;
/** Bumped by a vehicle change or disconnect: results for an older vehicle are dropped. */
let gen = 0;
/** Bumped by every full / block read and by a stop: a superseded read leaves the state alone. */
let loadGen = 0;
let lazyGen = 0;
let lazyRuns = 0;
let setAllGen = 0;
let lazyTimer: ReturnType<typeof setTimeout> | null = null;
let wanted: string[] = [];
/** Range rounds per row, kept across pumps: a reply that changes the list starts a new pump. */
let tries = new Map<string, number>();
/** Rows not on this FC: left out of a completed name read, or no free index between their neighbours. */
let absent = new Set<string>();
/** Setting count from the PG list (the index estimate's scale); 0 = unknown. */
let fcTotal: number | null = null;
/** The backend has no range read: rows are read by name. */
let rangeUnsupported = false;
let suspended = true;
let blockBase = 0;
let blockTotal = 0;

function dbg(change: (d: FcConfigDebug) => Partial<FcConfigDebug>): void {
  if (import.meta.env.DEV) fcConfigDebug.update((d) => ({ ...d, ...change(d) }));
}

function clearLazyTimer(): void {
  if (lazyTimer) clearTimeout(lazyTimer);
  lazyTimer = null;
}

function reset(): void {
  gen++;
  loadGen++;
  lazyGen++;
  setAllGen++;
  clearLazyTimer();
  wanted = [];
  tries = new Map();
  absent = new Set();
  fcTotal = null;
  rangeUnsupported = false;
  if (import.meta.env.DEV) fcConfigDebug.set(emptyFcConfigDebug());
  fcParams.set(emptyParams());
  fcParamMeta.set(emptyMeta());
  fcParamEdits.set(new Map());
  fcParamRows.set(new Map());
  fcWriteSession.set(emptySession());
}

/** A PX4 reads its metadata over the link, so a loading set counts as traffic. */
function reading(): boolean {
  return get(fcParams).load != null || lazyRuns > 0 || get(fcParamMeta).status === 'loading';
}

function busy(): boolean {
  return reading() || get(fcWriteSession).setAll != null;
}

/** Ends every running read; what is loaded stays. `fc_params_cancel` ends reads only (writes run uncancellable in
 *  the backend), so it never disturbs a Set All. */
function stopReads(): void {
  const running = reading();
  loadGen++;
  lazyGen++;
  clearLazyTimer();
  if (running) void invoke('fc_params_cancel').catch(() => {});
  fcParams.update((s) => (s.load ? { ...s, load: null } : s));
}

/** Ends a running Set All after its write in flight; the unsent edits stay and the summary counts them. */
function stopSetAll(): void {
  setAllGen++;
  fcWriteSession.update((s) => (s.setAll ? { ...s, setAll: null } : s));
}

function stopTraffic(): void {
  stopReads();
  stopSetAll();
}

function onProgress(p: ParamProgressEvent): void {
  const s = get(fcParams);
  if (!s.load || p.vehicleId !== s.vehicleId) return;
  const load = s.load.kind === 'full'
    ? { kind: 'full' as const, done: p.done, total: p.total }
    : { kind: 'blocks' as const, done: blockBase + p.done, total: Math.max(blockTotal, blockBase + p.total) };
  fcParams.update((x) => (x.load ? { ...x, load } : x));
}

/** Idempotent; the subscriptions live as long as the app. */
export function startFcConfig(): void {
  if (started) return;
  started = true;
  let connected = get(connection).status === 'connected';
  connection.subscribe((c) => {
    const now = c.status === 'connected';
    if (connected && !now) reset();
    connected = now;
  });
  let vehicle = get(activeVehicleId);
  activeVehicleId.subscribe((id) => {
    if (id === vehicle) return;
    vehicle = id;
    if (id && get(fcParams).vehicleId === id) return;
    if (busy()) void invoke('fc_params_cancel').catch(() => {});
    reset();
  });
  let lock = get(fcParamsLock);
  fcParamsLock.subscribe((l) => {
    const prev = lock;
    lock = l;
    // RC control or a new connect sequence stops everything; a Set All is not resumed.
    if (l !== null && l !== prev) stopTraffic();
    else if (l === null && prev !== null) resumeReads();
  });
  void listen<ParamProgressEvent>('fc-params-progress', (e) => onProgress(e.payload)).catch(() => {});
}

/** Binds the state to the active vehicle; a new vehicle starts empty. Reads nothing from the FC. */
export function initFcParams(): void {
  const vid = get(activeVehicleId);
  const sys = get(fcConfigSystem);
  if (!vid || !sys) return;
  const st = get(fcParams);
  if (st.vehicleId === vid && st.system === sys) return;
  reset();
  fcParams.set({ ...emptyParams(), vehicleId: vid, system: sys });
  // INAV's list comes from the metadata (net / disk) before any value is read.
  if (helperFor(sys).load === 'lazy') {
    const g = gen;
    void loadMeta(vid, g, false).then(() => afterInavMeta(g));
  }
}

/** The Parameters tab left the screen for another FC Config tab: reads stop, a Set All runs on. */
export function suspendFcParams(): void {
  suspended = true;
  if (reading()) stopReads();
}

/** The panel closes (another nav tool): reads and a running Set All stop. */
export function leaveFcConfig(): void {
  suspendFcParams();
  if (get(fcWriteSession).setAll) stopSetAll();
}

export function resumeFcParams(): void {
  suspended = false;
  resumeReads();
}

/** Row loading and a metadata download stopped by leaving the tab start again; not while a Set All holds the link. */
function resumeReads(): void {
  if (suspended || get(fcWriteSession).setAll) return;
  const st = get(fcParams);
  if (st.started && st.vehicleId && get(fcParamMeta).status === 'idle' && !get(fcParamsLock)) void loadMeta(st.vehicleId, gen, false);
  kickPump();
}

async function loadMeta(vid: string, g: number, refresh: boolean): Promise<void> {
  fcParamMeta.update((m) => ({ ...m, status: 'loading', error: null }));
  try {
    const set = await invoke<ParamMetaSet>('fc_params_meta', { vehicleId: vid, refresh });
    if (g !== gen) return;
    fcParamMeta.set({ status: 'ok', set, byName: new Map(set.entries.map((m) => [m.name, m])), error: null });
  } catch (e) {
    if (g !== gen) return;
    const code = errorCode(e);
    console.warn(`[fc-config] no parameter metadata: ${code}`);
    // A stopped download is fetched again by the next load.
    if (code === 'cancelled') fcParamMeta.update((m) => ({ ...m, status: m.set ? 'ok' : 'idle' }));
    else fcParamMeta.update((m) => ({ ...m, status: m.set ? 'ok' : 'error', error: code }));
  }
}

function afterInavMeta(g: number): void {
  if (g !== gen) return;
  const st = get(fcParams);
  if (!st.system || !st.vehicleId || helperFor(st.system).load !== 'lazy' || st.source) return;
  const set = get(fcParamMeta).set;
  if (set?.entries.length) {
    const names = [...new Set(set.entries.map((m) => m.name))];
    fcParams.update((s) => ({ ...s, source: 'meta', names }));
    kickPump();
  } else if (st.started && !suspended && !get(fcParamsLock) && !get(fcWriteSession).setAll) {
    void readBlocks(st.vehicleId, g);
  }
}

/** Locked like the reads: a PX4 may serve its metadata from the FC. */
export function retryMeta(refresh: boolean): void {
  const vid = get(fcParams).vehicleId;
  if (!vid || get(fcParamsLock)) return;
  const g = gen;
  void loadMeta(vid, g, refresh).then(() => afterInavMeta(g));
}

function applyFull(s: FcParamsState, res: ParamEntry[]): FcParamsState {
  const entries = new Map(res.map((e) => [e.name, e]));
  let names: string[];
  if (s.names.length && s.source !== 'full') {
    const kept = s.names.filter((n) => entries.has(n));
    const seen = new Set(kept);
    names = kept.concat(res.map((e) => e.name).filter((n) => !seen.has(n)));
  } else {
    names = [...new Set(res.map((e) => e.name))];
    if (s.system && helperFor(s.system).order === 'name') names.sort();
  }
  return { ...s, source: s.source ?? 'full', names, entries, load: null, error: null, complete: true };
}

/** Edits of vanished parameters, or equal to the value now on the FC, go. */
function pruneEdits(): void {
  const entries = get(fcParams).entries;
  fcParamEdits.update((m) => {
    let next: Map<string, ParamValue> | null = null;
    for (const [name, v] of m) {
      const e = entries.get(name);
      if (!e || valuesEqual(e.value, v)) (next ??= new Map(m)).delete(name);
    }
    return next ?? m;
  });
}

function failRead(code: string): void {
  if (code !== 'cancelled') console.warn(`[fc-config] parameter read failed: ${code}`);
  fcParams.update((s) => ({ ...s, load: null, error: code === 'cancelled' ? null : code }));
}

async function readAll(vid: string, g: number): Promise<void> {
  const lg = ++loadGen;
  lazyGen++;
  clearLazyTimer();
  fcParams.update((s) => ({ ...s, load: { kind: 'full', done: 0, total: 0 }, error: null }));
  let res: ParamEntry[];
  try {
    res = await invoke<ParamEntry[]>('fc_params_read', { vehicleId: vid });
  } catch (e) {
    if (g === gen && lg === loadGen) failRead(errorCode(e));
    return;
  }
  if (g !== gen || lg !== loadGen) return;
  fcParams.update((s) => applyFull(s, res));
  pruneEdits();
}

async function readBlocks(vid: string, g: number): Promise<void> {
  const lg = ++loadGen;
  const stale = () => g !== gen || lg !== loadGen;
  fcParams.update((s) => ({ ...s, source: 'blocks', load: { kind: 'blocks', done: 0, total: 0 }, error: null }));
  try {
    const blocks = await invoke<ParamBlock[]>('fc_params_blocks', { vehicleId: vid });
    if (stale()) return;
    blockBase = 0;
    blockTotal = blocks.reduce((n, b) => n + b.count, 0);
    for (const b of blocks) {
      const res = await invoke<ParamEntry[]>('fc_params_read', { vehicleId: vid, block: b.id });
      if (stale()) return;
      blockBase += b.count;
      const load = { kind: 'blocks' as const, done: blockBase, total: Math.max(blockTotal, blockBase) };
      fcParams.update((s) => {
        const entries = new Map(s.entries);
        const names = s.names.slice();
        for (const e of res) {
          if (!entries.has(e.name)) names.push(e.name);
          entries.set(e.name, e);
        }
        return { ...s, entries, names, load };
      });
    }
    // Not `complete`: a full read also probes past the PG list, where settings can sit that no block names.
    fcParams.update((s) => ({ ...s, load: null }));
  } catch (e) {
    if (!stale()) failRead(errorCode(e));
  }
}

/** The first load of this vehicle (and the empty state's button). */
export function startLoad(): void {
  const st = get(fcParams);
  if (!st.vehicleId || !st.system || st.load || get(fcParamsLock) || get(fcWriteSession).setAll) return;
  const vid = st.vehicleId;
  const g = gen;
  fcParams.update((s) => ({ ...s, started: true, error: null }));
  if (helperFor(st.system).load === 'full') {
    if (get(fcParamMeta).status === 'idle') void loadMeta(vid, g, false);
    void readAll(vid, g);
    return;
  }
  if (st.source === 'meta') requestValues(wanted, true);
  else if (st.source === 'blocks') void readAll(vid, g);
  else if (get(fcParamMeta).status !== 'loading') void readBlocks(vid, g);
}

/** One full read of every parameter (Reload / INAV "Load all"). */
export function reload(): void {
  const st = get(fcParams);
  if (!st.vehicleId || !st.system || st.load || get(fcParamsLock) || get(fcWriteSession).setAll) return;
  fcParams.update((s) => ({ ...s, started: true }));
  if (get(fcParamMeta).status === 'idle') void loadMeta(st.vehicleId, gen, false);
  void readAll(st.vehicleId, gen);
}

/** Stops the read; the rows on screen (INAV list from the metadata) load on by themselves. */
export function cancelLoad(): void {
  stopReads();
  kickPump();
}

/** The read-failed banner's action: the rows on screen again (INAV list from the metadata), else a full read. */
export function retryLoad(): void {
  const st = get(fcParams);
  if (st.source === 'meta' && st.started) {
    fcParams.update((s) => ({ ...s, error: null }));
    kickPump();
  } else {
    reload();
  }
}

/** The rows on screen (INAV list from the metadata): their missing values are read after a short pause. */
export function requestValues(names: string[], now = false): void {
  // The same rows while a pump runs or waits: a restart would only cancel its read in flight.
  if (!now && (lazyRuns > 0 || lazyTimer) && sameNames(names, wanted)) return;
  wanted = names;
  clearLazyTimer();
  if (now) void pumpLazy();
  else lazyTimer = setTimeout(() => { lazyTimer = null; void pumpLazy(); }, LAZY_DEBOUNCE_MS);
}

/** Reads the rows on screen again after a stop; unlike requestValues it never skips the restart. */
function kickPump(): void {
  clearLazyTimer();
  lazyTimer = setTimeout(() => { lazyTimer = null; void pumpLazy(); }, LAZY_DEBOUNCE_MS);
}

function sameNames(a: string[], b: string[]): boolean {
  return a.length === b.length && a.every((n, i) => n === b[i]);
}

async function pumpLazy(): Promise<void> {
  const st = get(fcParams);
  if (suspended || st.source !== 'meta' || !st.started || st.load || !st.vehicleId || get(fcParamsLock)) return;
  // A Set All holds the link; its end resumes the rows.
  if (get(fcWriteSession).setAll) return;
  const my = ++lazyGen;
  const g = gen;
  const vid = st.vehicleId;
  lazyRuns++;
  dbg((d) => ({ pumps: d.pumps + 1 }));
  try {
    if (fcTotal == null) {
      try {
        const blocks = await invoke<ParamBlock[]>('fc_params_blocks', { vehicleId: vid });
        if (g !== gen) return;
        fcTotal = blocks.reduce((n, b) => n + b.count, 0);
      } catch (e) {
        if (g !== gen || errorCode(e) === 'cancelled') return;
        fcTotal = 0;
      }
      const t = fcTotal;
      dbg(() => ({ fcTotal: t }));
    }
    for (let round = 0; round < LAZY_MAX_ROUNDS && my === lazyGen && g === gen; round++) {
      dropAbsentByIndex();
      const s = get(fcParams);
      const inList = new Set(s.names);
      const missing = wanted.filter((n) => inList.has(n) && !s.entries.has(n) && !absent.has(n));
      const step: LazyStep | null = rangeUnsupported
        ? (missing.length ? { kind: 'names', names: missing.slice(0, LAZY_CHUNK) } : null)
        : nextStep(lazyView(s), missing, tries, LAZY_OPTIONS);
      if (!step) return;
      dbg((d) => step.kind === 'range'
        ? { rounds: d.rounds + 1, rangeReads: d.rangeReads + 1, rangeIndexes: d.rangeIndexes + step.count }
        : { rounds: d.rounds + 1, nameReads: d.nameReads + 1, nameCount: d.nameCount + step.names.length });
      let res: ParamEntry[];
      try {
        // A newer range or name read supersedes this one; it then rejects with `cancelled`.
        if (step.kind === 'range') {
          tries.set(step.target, (tries.get(step.target) ?? 0) + 1);
          res = await invoke<ParamEntry[]>('fc_params_read_range', { vehicleId: vid, first: step.first, count: step.count });
        } else {
          res = await invoke<ParamEntry[]>('fc_params_read_names', { vehicleId: vid, names: step.names });
        }
      } catch (e) {
        const code = errorCode(e);
        if (code === 'unsupported' && step.kind === 'range') {
          rangeUnsupported = true;
          continue;
        }
        if (code !== 'cancelled' && g === gen) {
          console.warn(`[fc-config] value read failed: ${code}`);
          dbg(() => ({ lastError: code }));
          fcParams.update((x) => ({ ...x, error: code }));
        }
        return;
      }
      if (g !== gen) return;
      if (step.kind === 'range') {
        const { first, count } = step;
        const isMeta = metaName();
        const total = fcTotal ?? 0;
        fcParams.update((x) => ({ ...x, ...applyRangeReply(x, res, first, count, isMeta, total), error: null }));
      } else {
        // A name the FC leaves out of a completed reply does not exist there.
        const got = new Set(res.map((e) => e.name));
        const gone = new Set(step.names.filter((n) => !got.has(n)));
        for (const n of gone) absent.add(n);
        dbg((d) => ({ removedAbsent: d.removedAbsent + gone.size }));
        fcParams.update((x) => {
          const entries = new Map(x.entries);
          for (const e of res) entries.set(e.name, e);
          return { ...x, entries, error: null, names: gone.size ? x.names.filter((n) => !gone.has(n)) : x.names };
        });
      }
    }
  } finally {
    lazyRuns--;
  }
}

function metaName(): (name: string) => boolean {
  const byName = get(fcParamMeta).byName;
  return (n) => byName.has(n);
}

function lazyView(s: FcParamsState): IndexView {
  return viewOf(s, metaName(), fcTotal ?? 0);
}

/** Only with metadata of this exact version: a neighbouring version's order may differ from the FC's table. */
function dropAbsentByIndex(): void {
  if (!get(fcParamMeta).set?.exact) return;
  const gone = absentRows(lazyView(get(fcParams)));
  if (!gone.length) return;
  for (const n of gone) absent.add(n);
  dbg((d) => ({ removedAbsent: d.removedAbsent + gone.length }));
  const drop = new Set(gone);
  fcParams.update((x) => ({ ...x, names: x.names.filter((n) => !drop.has(n)) }));
}

function setRow(name: string, row: FcParamRowState | null): void {
  fcParamRows.update((m) => {
    if (!row && !m.has(name)) return m;
    const next = new Map(m);
    if (row) next.set(name, row);
    else next.delete(name);
    return next;
  });
}

function dropEdit(name: string): void {
  fcParamEdits.update((m) => {
    if (!m.has(name)) return m;
    const next = new Map(m);
    next.delete(name);
    return next;
  });
}

function setEntryValue(name: string, value: ParamValue): void {
  fcParams.update((s) => {
    const e = s.entries.get(name);
    if (!e) return s;
    const entries = new Map(s.entries);
    entries.set(name, { ...e, value });
    return { ...s, entries };
  });
}

/** An edit equal to the FC's value is no edit. */
export function setEdit(name: string, value: ParamValue): void {
  const e = get(fcParams).entries.get(name);
  if (!e) return;
  fcParamEdits.update((m) => {
    const next = new Map(m);
    if (valuesEqual(value, e.value)) next.delete(name);
    else next.set(name, value);
    return next;
  });
  const row = get(fcParamRows).get(name);
  if (row?.error) setRow(name, null);
}

export function revertEdit(name: string): void {
  dropEdit(name);
  setRow(name, null);
}

type WriteResult = 'ok' | 'failed' | 'skipped';

async function writeOne(name: string): Promise<WriteResult> {
  const st = get(fcParams);
  const value = get(fcParamEdits).get(name);
  const entry = st.entries.get(name);
  if (!st.vehicleId || !st.system || !value || !entry || st.load || get(fcParamsLock)) return 'skipped';
  if (get(fcParamRows).get(name)?.sending) return 'skipped';
  const g = gen;
  const hasSave = helperFor(st.system).hasSave;
  setRow(name, { sending: true, error: null });
  try {
    const fc = await invoke<ParamValue>('fc_params_write', { vehicleId: st.vehicleId, name, value });
    if (g !== gen) return 'skipped';
    setEntryValue(name, fc);
    dropEdit(name);
    setRow(name, null);
    const reboot = get(fcParamMeta).byName.get(name)?.rebootRequired ?? false;
    fcWriteSession.update((s) => ({ ...s, unsaved: s.unsaved || hasSave, rebootNeeded: s.rebootNeeded || reboot, saveResult: null }));
    return 'ok';
  } catch (e) {
    if (g !== gen) return 'skipped';
    const code = errorCode(e);
    // The FC kept its value: the row shows it. Other errors keep the edit.
    if (code.startsWith('rejected')) {
      const v = parseRejected(code, entry.kind);
      if (v) setEntryValue(name, v);
      dropEdit(name);
    }
    setRow(name, { sending: false, error: code });
    return 'failed';
  }
}

export function sendOne(name: string): void {
  if (get(fcWriteSession).setAll) return;
  fcWriteSession.update((s) => ({ ...s, summary: null, saveResult: null }));
  void writeOne(name);
}

/** Closes the Set All summary or the save result banner. */
export function dismissWriteResult(kind: 'summary' | 'save'): void {
  fcWriteSession.update((s) => (kind === 'summary' ? { ...s, summary: null } : { ...s, saveResult: null }));
}

/** Hides the neighbouring-version notice for this firmware set (system and version) until the app restarts. */
export function dismissNeighbourNotice(key: string): void {
  fcMetaNoticeDismissed.update((d) => new Set(d).add(key));
}

/** Every edit in list order, one after the other; a failed row keeps its error and the run goes on. */
export async function sendAll(): Promise<void> {
  const st = get(fcParams);
  if (get(fcWriteSession).setAll || st.load || get(fcParamsLock)) return;
  const edits = get(fcParamEdits);
  const order = st.names.filter((n) => edits.has(n));
  if (!order.length) return;
  const my = ++setAllGen;
  const g = gen;
  let ok = 0;
  let failed = 0;
  // Row loading would compete for the link: it pauses until the run ends.
  if (reading()) stopReads();
  fcWriteSession.update((s) => ({ ...s, setAll: { done: 0, total: order.length }, summary: null, saveResult: null }));
  for (let i = 0; i < order.length; i++) {
    if (my !== setAllGen || g !== gen) break;
    const r = await writeOne(order[i]);
    if (r === 'ok') ok++;
    else if (r === 'failed') failed++;
    if (my === setAllGen && g === gen) {
      fcWriteSession.update((s) => (s.setAll ? { ...s, setAll: { done: i + 1, total: order.length } } : s));
    }
  }
  if (g !== gen) return;
  // A run stopped by leaving the tab or by RC control leaves the rest unsent.
  const left = order.length - ok - failed;
  fcWriteSession.update((s) => ({ ...s, setAll: null, summary: { ok, failed, left } }));
  resumeReads();
}

/** INAV: EEPROM write. The backend refuses it while armed (`refused_armed`). */
export async function saveEeprom(): Promise<void> {
  // The Status tab may save before the Parameters tab bound a vehicle.
  const vid = get(fcParams).vehicleId ?? get(activeVehicleId);
  if (!vid || get(fcParamsLock) || get(fcWriteSession).saving) return;
  const g = gen;
  fcWriteSession.update((s) => ({ ...s, saving: true, saveResult: null, summary: null }));
  try {
    await invoke('fc_params_save', { vehicleId: vid });
    if (g !== gen) return;
    fcWriteSession.update((s) => ({ ...s, saving: false, unsaved: false, saveResult: 'ok' }));
  } catch (e) {
    if (g !== gen) return;
    fcWriteSession.update((s) => ({ ...s, saving: false, saveResult: errorCode(e) }));
  }
}
