// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// Snapshot undo / redo of one mission editor. The restore stays with the store: ArduPilot's is synchronous,
// INAV's awaits the backend.

import { writable, type Writable } from 'svelte/store';

export interface UndoStacks<S> { undo: S[]; redo: S[] }

export interface UndoHistory<S> {
  canUndo: Writable<boolean>;
  canRedo: Writable<boolean>;
  /** Call BEFORE a change. No-op while suspended (a group or a restore); empties redo. */
  record(): void;
  /** One step now; recording stays suspended until `endGroup`. */
  beginGroup(): void;
  endGroup(): void;
  /** Also ends every open group. */
  clear(): void;
  /** Pushes the current state onto redo and returns the last undo step, undefined when there is none.
   *  The caller restores it suspended, then refreshes. */
  takeUndo(): S | undefined;
  takeRedo(): S | undefined;
  suspend(): void;
  resume(): void;
  refresh(): void;
  /** The live arrays, not copies: a parked slot shares them until the next `clear` or `attach` (`record` replaces redo). */
  stacks(): UndoStacks<S>;
  attach(stacks: UndoStacks<S>): void;
}

export function createUndoHistory<S>(capture: () => S, limit = 50): UndoHistory<S> {
  let undo: S[] = [];
  let redo: S[] = [];
  let suspended = 0;
  const canUndo = writable<boolean>(false);
  const canRedo = writable<boolean>(false);
  const refresh = () => {
    canUndo.set(undo.length > 0);
    canRedo.set(redo.length > 0);
  };
  const record = () => {
    if (suspended > 0) return;
    undo.push(capture());
    if (undo.length > limit) undo.shift();
    redo = [];
    refresh();
  };
  return {
    canUndo,
    canRedo,
    record,
    beginGroup() {
      record();
      suspended++;
    },
    endGroup() {
      if (suspended > 0) suspended--;
    },
    clear() {
      undo = [];
      redo = [];
      suspended = 0;
      refresh();
    },
    takeUndo() {
      if (undo.length === 0) return undefined;
      redo.push(capture());
      return undo.pop();
    },
    takeRedo() {
      if (redo.length === 0) return undefined;
      undo.push(capture());
      return redo.pop();
    },
    suspend() {
      suspended++;
    },
    resume() {
      suspended--;
    },
    refresh,
    stacks: () => ({ undo, redo }),
    attach(s) {
      undo = s.undo;
      redo = s.redo;
    },
  };
}
