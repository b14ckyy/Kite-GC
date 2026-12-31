// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// INAV row loading by setting index (a read by name is a linear search on the FC). The metadata list is in the
// firmware's table order and the FC's table only lacks entries: a row's index lies between its loaded neighbours'.

export interface Indexed {
  name: string;
  index: number | null;
}

export interface LazyList<E extends Indexed> {
  names: string[];
  entries: Map<string, E>;
}

export interface IndexView {
  names: string[];
  /** The FC index of a loaded row; null when unloaded or not trusted. */
  indexOf: (name: string) => number | null;
  /** From the metadata, not inserted from an FC reply: only these bound the search. */
  isMeta: (name: string) => boolean;
  isLoaded: (name: string) => boolean;
  /** Setting count from the PG list; 0 = unknown. */
  total: number;
}

export function viewOf<E extends Indexed>(l: LazyList<E>, isMeta: (name: string) => boolean, total: number): IndexView {
  return {
    names: l.names,
    indexOf: (n) => l.entries.get(n)?.index ?? null,
    isMeta,
    isLoaded: (n) => l.entries.has(n),
    total,
  };
}

interface Neighbour {
  pos: number;
  index: number;
}

function neighbours(v: IndexView, p: number): { above: Neighbour | null; below: Neighbour | null } {
  let above: Neighbour | null = null;
  let below: Neighbour | null = null;
  for (let i = p - 1; i >= 0 && !above; i--) {
    const k = v.isMeta(v.names[i]) ? v.indexOf(v.names[i]) : null;
    if (k != null) above = { pos: i, index: k };
  }
  for (let i = p + 1; i < v.names.length && !below; i++) {
    const k = v.isMeta(v.names[i]) ? v.indexOf(v.names[i]) : null;
    if (k != null) below = { pos: i, index: k };
  }
  return { above, below };
}

export interface RangePlan {
  first: number;
  count: number;
}

/** The index window for the unloaded row at list position `p`; null when no free index is left or the
 *  neighbours contradict the list order (then only a read by name can place it). */
export function planRange(v: IndexView, p: number, chunk: number, slack: number): RangePlan | null {
  const { above, below } = neighbours(v, p);
  if (above && below && above.index >= below.index) return null;
  const lo = above ? above.index + 1 : 0;
  const hi = below ? below.index - 1 : Math.max(v.total, lo + chunk) - 1;
  if (lo > hi) return null;
  // Between the neighbours (or the list ends) by row distance: the lacking entries spread over a long stretch.
  const from = above ?? { pos: -1, index: -1 };
  const to = below ?? (v.total > 0 ? { pos: v.names.length, index: v.total } : null);
  const est = to
    ? from.index + Math.round(((p - from.pos) * (to.index - from.index)) / (to.pos - from.pos))
    : from.index + (p - from.pos);
  // An estimate past `hi` keeps the full window, shifted down: a one-index window would creep a step per round.
  const first = Math.max(lo, Math.min(est - slack, hi - chunk + 1));
  return { first, count: Math.min(chunk, hi - first + 1) };
}

/** Unloaded metadata rows between two loaded neighbours with no free index between them: not on this FC. */
export function absentRows(v: IndexView): string[] {
  const out: string[] = [];
  let prev: number | null = null;
  let gap: string[] = [];
  let occupied: number[] = [];
  for (const n of v.names) {
    const k = v.isMeta(n) ? v.indexOf(n) : null;
    if (k != null) {
      if (prev != null && k > prev && gap.length) {
        const p = prev;
        const used = occupied.filter((x) => x > p && x < k).length;
        if (k - p - 1 - used <= 0) out.push(...gap);
      }
      prev = k;
      gap = [];
      occupied = [];
    } else if (!v.isLoaded(n)) {
      gap.push(n);
    } else {
      const x = v.indexOf(n);
      if (x != null) occupied.push(x);
    }
  }
  return out;
}

/** Where a setting the metadata lacks goes: after the last row with a smaller index. */
export function insertPos(v: IndexView, index: number): number {
  let pos = -1;
  for (let i = 0; i < v.names.length; i++) {
    const k = v.indexOf(v.names[i]);
    if (k == null) continue;
    if (k < index) pos = i;
    else if (v.isMeta(v.names[i])) break;
  }
  return pos + 1;
}

/** Fills the unloaded rows of a range reply by name; a loaded row keeps its entry (it may hold a newer value). An
 *  index outside the requested window is not trusted (the LTO index trap); a name the list lacks is inserted at its
 *  index, or dropped without a trusted one. `names` stays the same array when nothing was inserted. */
export function applyRangeReply<E extends Indexed>(
  l: LazyList<E>,
  reply: E[],
  first: number,
  count: number,
  isMeta: (name: string) => boolean,
  total: number,
): LazyList<E> {
  const entries = new Map(l.entries);
  let names = l.names;
  const inList = new Set(names);
  for (const raw of reply) {
    if (entries.has(raw.name)) continue;
    const ok = raw.index != null && raw.index >= first && raw.index < first + count;
    const e = ok ? raw : { ...raw, index: null };
    if (inList.has(e.name)) {
      entries.set(e.name, e);
    } else if (e.index != null) {
      if (names === l.names) names = names.slice();
      entries.set(e.name, e);
      names.splice(insertPos(viewOf({ names, entries }, isMeta, total), e.index), 0, e.name);
      inList.add(e.name);
    }
  }
  return { names, entries };
}

export type LazyStep =
  | { kind: 'range'; first: number; count: number; target: string }
  | { kind: 'names'; names: string[] };

export interface LazyOptions {
  chunk: number;
  slack: number;
  /** Range rounds per row before it is read by name. */
  maxTries: number;
}

/** The next read for the unloaded rows on screen (`missing`, list order); `tries` counts range rounds per row. */
export function nextStep(v: IndexView, missing: string[], tries: Map<string, number>, o: LazyOptions): LazyStep | null {
  if (!missing.length) return null;
  const target = missing[0];
  if ((tries.get(target) ?? 0) < o.maxTries) {
    const p = v.names.indexOf(target);
    const plan = p >= 0 ? planRange(v, p, o.chunk, o.slack) : null;
    if (plan) return { kind: 'range', ...plan, target };
  }
  const names = missing.filter((n) => n === target || (tries.get(n) ?? 0) >= o.maxTries).slice(0, o.chunk);
  return { kind: 'names', names };
}
