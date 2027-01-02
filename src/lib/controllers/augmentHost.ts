// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2027 Marc Hoffmann (b14ckyy)

// Where the one augmented-HUD overlay is drawn: each video surface registers the box its picture is fitted into,
// and the overlay moves into the highest-priority box that shows the picture (the native sink's priority).

import { writable } from 'svelte/store';
import { PRIORITY, openNativeSurfaces, type NativeSurfaceId } from './nativeVideo';
import { videoState } from '$lib/stores/video';

/** How the picture fills the host box, as CSS object-fit. The native sink letterboxes into its rect (contain)
 *  unless the surface asks for `data-nv-cover`; a DOM picture follows its own object-fit. */
export type AugmentFit = 'contain' | 'cover';

export interface AugmentHostSpec {
  id: NativeSurfaceId;
  fit: AugmentFit;
}

export interface AugmentHost extends AugmentHostSpec {
  el: HTMLElement;
}

const regs: AugmentHost[] = [];
let open = new Set<NativeSurfaceId>();
let nativeSink = false;
let current: AugmentHost | null = null;
const host = writable<AugmentHost | null>(null);

/** The host the overlay belongs in; null = none shows the picture. */
export const activeAugmentHost = { subscribe: host.subscribe };

// With the native sink a surface shows the picture only while its hole is cut, the placeholder otherwise.
// The newest registration of an id wins: a re-created tile mounts before the old one goes.
function pick(): AugmentHost | null {
  for (const id of PRIORITY) {
    if (nativeSink && !open.has(id)) continue;
    for (let i = regs.length - 1; i >= 0; i--) if (regs[i].id === id) return regs[i];
  }
  return null;
}

function refresh(): void {
  const next = pick();
  if (next?.el === current?.el && next?.fit === current?.fit) return;
  current = next;
  host.set(next);
}

openNativeSurfaces.subscribe((s) => {
  open = s;
  refresh();
});
videoState.subscribe((s) => {
  if (s.nativeSink === nativeSink) return;
  nativeSink = s.nativeSink;
  refresh();
});

/** Svelte action: `el` bounds the surface's picture (a positioned box) while it is mounted. */
export function augmentHost(el: HTMLElement, spec: AugmentHostSpec): { update(spec: AugmentHostSpec): void; destroy(): void } {
  let reg: AugmentHost = { el, ...spec };
  regs.push(reg);
  refresh();
  return {
    update(next) {
      const i = regs.indexOf(reg);
      reg = { el, ...next };
      if (i >= 0) regs[i] = reg;
      refresh();
    },
    destroy() {
      const i = regs.indexOf(reg);
      if (i >= 0) regs.splice(i, 1);
      refresh();
    },
  };
}
