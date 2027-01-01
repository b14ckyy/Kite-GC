// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// Sync provenance (FC / file / library) per key. A flag holds the mission's identity at its sync and is lit
// while the content still matches: an edit clears it, an undo back to the synced content relights it.

import { writable, type Readable } from 'svelte/store';

export type SyncFlag = 'fc' | 'file' | 'db';
export interface SyncFlags { fc: boolean; file: boolean; db: boolean }
/** Per source for the badge row: `changed` = a ref the content no longer matches. */
export type SyncState = 'same' | 'changed' | 'none';
export type SyncStates = Record<SyncFlag, SyncState>;
export type SyncRefs = Partial<Record<SyncFlag, string>>;

/** Where the mission came from; a load or a clear drops them. `fc` is what the FC holds: a clear keeps it,
 *  a load only when the FC holds exactly the loaded content. */
export const ORIGIN_FLAGS: readonly SyncFlag[] = ['file', 'db'];

/** True when there was an FC ref to drop. */
export function dropFc(refs: SyncRefs): boolean {
  if (!('fc' in refs)) return false;
  delete refs.fc;
  return true;
}

/** Content that matches none of its refs: unsaved against FC, file and library. */
export function isModified(count: number, f: SyncFlags): boolean {
  return count > 0 && !f.fc && !f.file && !f.db;
}

/** The plain "Modified" badge: no ref at all. */
export function hasNoSource(s: SyncStates): boolean {
  return s.fc === 'none' && s.file === 'none' && s.db === 'none';
}

/** Only `bump` publishes: the caller bumps once its change is complete. */
export interface Provenance<K, W> {
  /** The flags are derived from it, the refs themselves are not reactive. */
  version: Readable<number>;
  bump(): void;
  /** `exclusive` drops FC on every other key: the FC holds one mission. */
  mark(key: K, flag: SyncFlag, wps: W[], exclusive?: boolean): void;
  /** True when one was set. */
  clearFc(): boolean;
  /** No flag on an empty mission. */
  flags(key: K, wps: W[]): SyncFlags;
  flagsOf(refs: SyncRefs | undefined, wps: W[]): SyncFlags;
  /** No state on an empty mission. */
  states(key: K, wps: W[]): SyncStates;
  snapshot(key: K): SyncRefs;
  restore(key: K, refs: SyncRefs): void;
  /** `flags` of `key` as `from` holds them, set or dropped; the other flags stay. */
  assign(key: K, from: SyncRefs, flags: readonly SyncFlag[]): void;
  /** A load of other content: the FC ref goes unless the FC holds exactly what was loaded. */
  dropFcUnlessSame(key: K, wps: W[]): void;
  snapshotAll(): Map<K, SyncRefs>;
  restoreAll(snapshot: ReadonlyMap<K, SyncRefs>, without?: SyncFlag): void;
  /** `to` takes the refs of `from`, or loses its own when `from` has none. */
  move(from: K, to: K): void;
  delete(key: K): void;
  deleteWhere(drop: (key: K) => boolean): void;
  clear(): void;
}

export function createProvenance<K, W>(identity: (wps: W[]) => string): Provenance<K, W> {
  const refs = new Map<K, SyncRefs>();
  const version = writable(0);
  const flagsOf = (r: SyncRefs | undefined, wps: W[]): SyncFlags => {
    if (!r || wps.length === 0) return { fc: false, file: false, db: false };
    const h = identity(wps);
    return { fc: r.fc === h, file: r.file === h, db: r.db === h };
  };
  return {
    version: { subscribe: version.subscribe },
    bump: () => version.update((n) => n + 1),
    mark(key, flag, wps, exclusive = false) {
      const h = identity(wps);
      if (exclusive) {
        for (const [k, r] of refs) if (k !== key) delete r.fc;
      }
      const r = refs.get(key) ?? {};
      r[flag] = h;
      refs.set(key, r);
    },
    clearFc() {
      let dropped = false;
      for (const r of refs.values()) if (dropFc(r)) dropped = true;
      return dropped;
    },
    flags: (key, wps) => flagsOf(refs.get(key), wps),
    flagsOf,
    states(key, wps) {
      const r = refs.get(key);
      const h = r && wps.length > 0 ? identity(wps) : null;
      const state = (f: SyncFlag): SyncState => (h == null || r?.[f] === undefined ? 'none' : r[f] === h ? 'same' : 'changed');
      return { fc: state('fc'), file: state('file'), db: state('db') };
    },
    snapshot: (key) => ({ ...refs.get(key) }),
    restore(key, r) {
      refs.set(key, { ...r });
    },
    assign(key, from, flags) {
      const r = refs.get(key) ?? {};
      for (const f of flags) {
        if (from[f] === undefined) delete r[f];
        else r[f] = from[f];
      }
      refs.set(key, r);
    },
    dropFcUnlessSame(key, wps) {
      const r = refs.get(key);
      if (r?.fc !== undefined && (wps.length === 0 || r.fc !== identity(wps))) delete r.fc;
    },
    snapshotAll: () => new Map([...refs].map(([k, r]) => [k, { ...r }])),
    restoreAll(snapshot, without) {
      refs.clear();
      for (const [k, r] of snapshot) {
        const copy = { ...r };
        if (without) delete copy[without];
        refs.set(k, copy);
      }
    },
    move(from, to) {
      const r = refs.get(from);
      if (r) refs.set(to, r);
      else refs.delete(to);
    },
    delete(key) {
      refs.delete(key);
    },
    deleteWhere(drop) {
      for (const k of [...refs.keys()]) if (drop(k)) refs.delete(k);
    },
    clear() {
      refs.clear();
    },
  };
}
