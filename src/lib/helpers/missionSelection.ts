// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// Waypoint selection of one mission editor: the editor primary and the ordered multi-selection.

import { writable, type Writable } from 'svelte/store';

export interface WpSelection {
  /** -1 = none or several, else the sole member of `indices`. */
  primary: Writable<number>;
  /** Insertion order is pick order: the last member is the one picked last (batch editor anchor). */
  indices: Writable<Set<number>>;
  /** Raised by the waypoint table before it extends a multi-selection; the map layer consumes it and pans
   *  to the last pick (map picks never pan). */
  listPick: { pending: boolean };
  single(i: number): void;
  toggle(i: number): void;
  /** Inclusive, built from `a` so `b` comes last. */
  range(a: number, b: number): void;
  clear(): void;
  set(indices: Iterable<number>): void;
}

export function createWpSelection(): WpSelection {
  const primary = writable<number>(-1);
  const indices = writable<Set<number>>(new Set());
  const syncPrimary = (s: Set<number>) => primary.set(s.size === 1 ? (s.values().next().value as number) : -1);
  const set = (from: Iterable<number>) => {
    const n = new Set(from);
    indices.set(n);
    syncPrimary(n);
  };
  return {
    primary,
    indices,
    listPick: { pending: false },
    single(i) {
      indices.set(new Set([i]));
      primary.set(i);
    },
    // The primary is set inside the update, so it publishes before the set; every other operation
    // publishes the set first.
    toggle(i) {
      indices.update((s) => {
        const n = new Set(s);
        if (n.has(i)) n.delete(i);
        else n.add(i);
        syncPrimary(n);
        return n;
      });
    },
    range(a, b) {
      const dir = b >= a ? 1 : -1;
      const n: number[] = [];
      for (let i = a; i !== b + dir; i += dir) n.push(i);
      set(n);
    },
    clear() {
      indices.set(new Set());
      primary.set(-1);
    },
    set,
  };
}
