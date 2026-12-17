// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// Batch-edit popup state for ArduPilot/PX4 missions, the counterpart of the INAV batchEdit store. Kept
// separate so only one popup reacts at a time (a single mission layer / panel is mounted per stack).

import { writable } from 'svelte/store';
import type { BatchAnchor } from './batchEdit';

export const arduBatchEdit = writable<BatchAnchor | null>(null);

export function openArduBatchEdit(anchor: BatchAnchor): void {
  arduBatchEdit.set(anchor);
}

export function closeArduBatchEdit(): void {
  arduBatchEdit.set(null);
}
