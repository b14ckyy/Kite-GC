// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// Counts mounted modal backdrops: the mission panel's shortcuts (undo, redo, select all) stay off under one.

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
