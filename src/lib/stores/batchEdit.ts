// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// Batch-edit popup state: the screen rect (client px) of the marker it sits next to. Opened by the mission
// layer for a multi-selection in edit mode; BatchEditPopup reads the selection + mission itself.

import { writable } from 'svelte/store';

export interface BatchAnchor { left: number; right: number; top: number }

export const batchEdit = writable<BatchAnchor | null>(null);

export function openBatchEdit(anchor: BatchAnchor): void {
  batchEdit.set(anchor);
}

export function closeBatchEdit(): void {
  batchEdit.set(null);
}
