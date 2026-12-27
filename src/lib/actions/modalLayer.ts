// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// Marks a modal dialog's backdrop while it is mounted: page shortcuts (mission undo / redo) stay off under it.

let mounted = 0;

export function modalLayer(_node: HTMLElement) {
  mounted++;
  return {
    destroy() {
      mounted--;
    },
  };
}

export function modalOpen(): boolean {
  return mounted > 0;
}
