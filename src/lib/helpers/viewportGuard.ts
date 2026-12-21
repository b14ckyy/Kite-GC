// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

import { invoke } from '@tauri-apps/api/core';

/** iPadOS can leave the page width or the `vw` unit at a background snapshot size when the app
 *  returns; `window.innerWidth` is right then. Re-applying the viewport meta makes WebKit recompute. */

const TOLERANCE_PX = 2;
const RECHECK_MS = 500;

export interface ViewportWidths {
  /** `window.innerWidth`: the width the web view really has. */
  win: number;
  /** Width of the page, what `%` sizes resolve against. */
  page: number;
  /** What `100vw` resolves to. */
  vw: number;
}

export function viewportWidths(): ViewportWidths {
  const probe = document.createElement('div');
  probe.style.cssText =
    'position:fixed;visibility:hidden;pointer-events:none;top:0;left:0;width:100vw;height:0';
  document.body.appendChild(probe);
  const vw = Math.round(probe.getBoundingClientRect().width);
  probe.remove();
  return { win: window.innerWidth, page: document.documentElement.clientWidth, vw };
}

export function viewportIsStale(w: ViewportWidths): boolean {
  return Math.abs(w.page - w.win) > TOLERANCE_PX || Math.abs(w.vw - w.win) > TOLERANCE_PX;
}

function log(message: string) {
  void invoke('log_frontend', { level: 'warn', area: 'ui', message }).catch(() => {});
}

const describe = (w: ViewportWidths) => `window ${w.win}, page ${w.page}, vw ${w.vw}`;

/** An explicit width for one frame, then the original content: both changes make WebKit rebuild
 *  its viewport configuration. */
function reapplyViewportMeta() {
  const meta = document.querySelector<HTMLMetaElement>('meta[name="viewport"]');
  if (!meta) return;
  const original = meta.content;
  meta.content = original.replace('width=device-width', `width=${window.innerWidth}`);
  requestAnimationFrame(() => { meta.content = original; });
}

/** Checks the viewport each time the app becomes visible again. Returns the remover. */
export function installViewportGuard(): () => void {
  let recheck: ReturnType<typeof setTimeout> | undefined;
  const onVisibility = () => {
    if (document.visibilityState !== 'visible') return;
    requestAnimationFrame(() => {
      const before = viewportWidths();
      if (!viewportIsStale(before)) return;
      log(`viewport stale after return (${describe(before)}), re-applying the viewport meta`);
      reapplyViewportMeta();
      clearTimeout(recheck);
      recheck = setTimeout(() => {
        const after = viewportWidths();
        if (viewportIsStale(after)) log(`viewport still stale (${describe(after)})`);
      }, RECHECK_MS);
    });
  };
  document.addEventListener('visibilitychange', onVisibility);
  return () => {
    clearTimeout(recheck);
    document.removeEventListener('visibilitychange', onVisibility);
  };
}
