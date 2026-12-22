// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// OS file drags: the drop zones while a file is over the window, and the routing of the drop. With
// `dragDropEnabled` they arrive as native `tauri://drag-*` events; the WebView gets no DOM drag events.

import { listen } from '@tauri-apps/api/event';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { classifyDrop, dropZones, panelTarget, type DropContext, type DropPlan, type DropZones } from '$lib/helpers/fileDrop';

type Pos = { x: number; y: number };
export type DropSpot = 'panel' | 'rest';
export interface ZoneRect { left: number; top: number; right: number; bottom: number }

export interface FileDropHost<S extends object> {
  /** Read once at start. False: no zones and no panel switch; drops still route. */
  zonesEnabled: () => boolean;
  context: () => DropContext;
  activeTab: () => string;
  snapshot: () => S;
  showTab: (tab: string) => void;
  restore: (snapshot: S) => void;
  route: (plan: DropPlan, onPanel: boolean) => void;
}

// WebView2 registers a drop target per child window: crossing between them is a leave plus an enter.
const LEAVE_GRACE_MS = 150;
// A plain mouse move this long after the last drag event means the drag ended without a leave.
const STALE_DRAG_MS = 400;

/** Tauri reports drag positions in physical pixels of the window. */
function toCss(pos: Pos): Pos {
  const dpr = window.devicePixelRatio || 1;
  return { x: pos.x / dpr, y: pos.y / dpr };
}

function sameRect(a: ZoneRect | null, b: ZoneRect | null): boolean {
  if (!a || !b) return a === b;
  return a.left === b.left && a.top === b.top && a.right === b.right && a.bottom === b.bottom;
}

export class FileDropController<S extends object> {
  zones = $state<DropZones | null>(null);
  hover = $state<DropSpot | null>(null);
  /** Viewport box of the panel zone; null while its panel is not on screen. */
  panelRect = $state<ZoneRect | null>(null);

  #host: FileDropHost<S>;
  #plan: DropPlan | null = null;
  #key = '';
  #snapshot: S | null = null;
  #leaveTimer: ReturnType<typeof setTimeout> | undefined;
  #frame = 0;
  #lastDragAt = 0;

  constructor(host: FileDropHost<S>) {
    this.#host = host;
  }

  start(): void {
    void listen<{ paths?: string[]; position?: Pos }>('tauri://drag-drop', (e) => this.#drop(e.payload.paths ?? [], e.payload.position));
    if (!this.#host.zonesEnabled()) return;
    // A plain `listen` also hears the detached video window: zones only for this window, drops keep that reach.
    const own = { target: getCurrentWindow().label };
    void listen<{ paths?: string[]; position: Pos }>('tauri://drag-enter', (e) => this.#enter(e.payload.paths ?? [], e.payload.position), own);
    void listen<{ position: Pos }>('tauri://drag-over', (e) => this.#over(e.payload.position), own);
    void listen('tauri://drag-leave', () => this.#leave(), own);
  }

  /** A drop on the panel `plan` goes to: that panel's tab is active and (with a position) the pointer is on it. */
  #onPanel(plan: DropPlan, pos: Pos | undefined): boolean {
    const target = panelTarget(plan.kind);
    if (!target || this.#host.activeTab() !== target.tab) return false;
    if (!pos) return true;
    const p = toCss(pos);
    return document.elementFromPoint(p.x, p.y)?.closest(target.hit) != null;
  }

  #enter(paths: string[], pos: Pos): void {
    clearTimeout(this.#leaveTimer);
    this.#lastDragAt = performance.now();
    const key = paths.join('\n');
    if (this.zones && key === this.#key) {
      this.#over(pos);
      return;
    }
    if (this.zones) this.#end(true);
    const plan = classifyDrop(paths);
    const zones = plan ? dropZones(plan, this.#host.context()) : null;
    if (!plan || !zones) return;
    this.#plan = plan;
    this.#key = key;
    if (zones.panel) {
      this.#snapshot = this.#host.snapshot();
      this.#host.showTab(zones.panel.tab);
      this.#frame = requestAnimationFrame(this.#measure);
    }
    this.zones = zones;
    window.addEventListener('pointermove', this.#onPointerMove);
    this.#over(pos);
  }

  #over(pos: Pos): void {
    if (!this.zones || !this.#plan) return;
    this.#lastDragAt = performance.now();
    this.hover = this.#onPanel(this.#plan, pos) ? 'panel' : 'rest';
  }

  #leave(): void {
    if (!this.zones) return;
    clearTimeout(this.#leaveTimer);
    this.#leaveTimer = setTimeout(() => this.#end(true), LEAVE_GRACE_MS);
  }

  #drop(paths: string[], pos: Pos | undefined): void {
    const plan = classifyDrop(paths);
    const onPanel = plan ? this.#onPanel(plan, pos) : false;
    // Dropped where no zone showed: nothing takes the file, so the panels go back as after a leave.
    const zones = this.zones;
    this.#end(zones != null && (onPanel ? !zones.panel : !zones.rest));
    if (plan) this.#host.route(plan, onPanel);
  }

  /** Ends the drag; `restore` puts the panels back as they were before it. */
  #end(restore: boolean): void {
    clearTimeout(this.#leaveTimer);
    cancelAnimationFrame(this.#frame);
    window.removeEventListener('pointermove', this.#onPointerMove);
    const snapshot = this.#snapshot;
    this.#snapshot = null;
    this.#plan = null;
    this.#key = '';
    this.zones = null;
    this.hover = null;
    this.panelRect = null;
    if (restore && snapshot) this.#host.restore(snapshot);
  }

  // Per frame while a panel zone shows: the panel slides in and changes size with its content.
  #measure = (): void => {
    const shell = this.zones?.panel ? document.querySelector(this.zones.panel.shell) : null;
    const r = shell?.getBoundingClientRect();
    const next = r && r.width > 0 && r.height > 0 ? { left: r.left, top: r.top, right: r.right, bottom: r.bottom } : null;
    if (!sameRect(next, this.panelRect)) this.panelRect = next;
    this.#frame = requestAnimationFrame(this.#measure);
  };

  #onPointerMove = (): void => {
    if (performance.now() - this.#lastDragAt > STALE_DRAG_MS) this.#end(true);
  };
}
