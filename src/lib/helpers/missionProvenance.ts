// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// Sync provenance (FC / file / library) per key. A flag holds the mission's identity at its sync and is lit
// while the content still matches: an edit clears it, an undo back to the synced content relights it.

import { writable, type Readable } from 'svelte/store';

export type SyncFlag = 'fc' | 'file' | 'db';
export interface SyncFlags { fc: boolean; file: boolean; db: boolean }
export type SyncRefs = Partial<Record<SyncFlag, string>>;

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

/** Nothing here publishes: the caller bumps `version` once its change is complete. */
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
  snapshot(key: K): SyncRefs;
  restore(key: K, refs: SyncRefs): void;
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
    snapshot: (key) => ({ ...refs.get(key) }),
    restore(key, r) {
      refs.set(key, { ...r });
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
