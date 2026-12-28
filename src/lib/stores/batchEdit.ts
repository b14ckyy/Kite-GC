// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// Batch edit popup anchor: the screen rect (client px) of the marker it sits next to, and the editor that
// opened it. Written by the mission layers; both popups are mounted, each shows only its own owner's anchor.

import { get, writable } from 'svelte/store';

export type BatchOwner = 'inav' | 'ardu';
export interface BatchAnchor { left: number; right: number; top: number }
export interface BatchEditState extends BatchAnchor { owner: BatchOwner }

export const batchEdit = writable<BatchEditState | null>(null);

export function openBatchEdit(owner: BatchOwner, anchor: BatchAnchor): void {
  batchEdit.set({ owner, ...anchor });
}

/** Without an owner: whichever is open. */
export function closeBatchEdit(owner?: BatchOwner): void {
  const cur = get(batchEdit);
  if (cur && (!owner || cur.owner === owner)) batchEdit.set(null);
}

export function batchEditOpen(owner: BatchOwner): boolean {
  return get(batchEdit)?.owner === owner;
}
