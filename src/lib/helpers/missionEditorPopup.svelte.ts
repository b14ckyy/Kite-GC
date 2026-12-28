// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// The map's waypoint editor popup: lifecycle, placement and docking around a mounted editor component
// (`renderEditorView`), which keeps focus and typed text across updates of the same waypoint.

import L from 'leaflet';
import { mount, unmount, untrack, type Component } from 'svelte';

// ── Lifecycle ────────────────────────────────────────────────────────────────

export interface PopupState {
  popup: L.Popup | undefined;
  anchorKey: number;   // identifies the current target (e.g. selected waypoint index)
  /** A layer render held back while a stepper is being worked (see `deferWhileStepping`). */
  renderTimer: ReturnType<typeof setTimeout> | undefined;
  /** For re-placing the popup when the window or the map resizes. */
  latLng: L.LatLng | undefined;
  onResize: (() => void) | undefined;
  /** Docked outside the map container, under the 3D view. */
  inSharedLayer: boolean;
  /** The mounted editor component (`renderEditorView`). */
  view: MountedView | undefined;
  /** The last pointer press landed in the editor (`pressedInEditor`). */
  pressedInside: boolean;
  onPress: ((e: PointerEvent) => void) | undefined;
  /** Until then the next move of the anchor keeps the editor on screen (`holdEditorOnScreen`). */
  holdUntil: number;
}

interface MountedView {
  instance: Record<string, unknown>;
  update(next: Record<string, unknown>): void;
}

export function newPopupState(): PopupState {
  return {
    popup: undefined, anchorKey: -1, renderTimer: undefined, latLng: undefined, onResize: undefined, inSharedLayer: false, view: undefined,
    pressedInside: false, onPress: undefined, holdUntil: 0,
  };
}

/** How long the layer waits after the last stepper change before it redraws its markers. */
const STEPPING_RENDER_DELAY_MS = 500;

/**
 * Holds a layer render while a stepper in the popup has focus: each ± / wheel step writes the store, and a
 * full redraw per step makes the markers flicker. True = scheduled (trailing, restarted per call); false =
 * render now, which also cancels a pending one.
 */
export function deferWhileStepping(state: PopupState, render: () => void): boolean {
  const active = document.activeElement;
  const stepping = !!active && active.classList.contains('ns-input') && !!state.popup?.getElement()?.contains(active);
  if (state.renderTimer !== undefined) { clearTimeout(state.renderTimer); state.renderTimer = undefined; }
  if (!stepping) return false;
  // The hold of a coordinate edit must outlive the render it waits for.
  if (state.holdUntil > performance.now()) state.holdUntil = performance.now() + STEPPING_RENDER_DELAY_MS + HOLD_ON_SCREEN_MS;
  state.renderTimer = setTimeout(() => { state.renderTimer = undefined; render(); }, STEPPING_RENDER_DELAY_MS);
  return true;
}

export interface RenderPopupOpts {
  popupOptions?: L.PopupOptions;
  /** Called once when the popup is freshly created (e.g. to pan it into view). */
  onCreate?: (popup: L.Popup, latLng: L.LatLng) => void;
}

const DEFAULT_POPUP_OPTIONS: L.PopupOptions = {
  closeButton: false, autoClose: false, closeOnClick: false,
  className: 'wp-editor-popup-container', offset: L.point(0, -30), maxWidth: 290, minWidth: 220,
};

/** A resized window can change the answer between marker and dock. */
function watchResize(map: L.Map, state: PopupState): void {
  if (state.onResize) return;
  state.onResize = () => { if (state.popup) queuePlacement(map, state); };
  map.on('resize', state.onResize);
  window.addEventListener('resize', state.onResize);
}

/** On the window in the capture phase: no handler under it can stop the press first. A press elsewhere ends a
 *  pending hold, so a marker drag after an edit that moved nothing still takes the editor along. */
function watchPress(state: PopupState): void {
  if (state.onPress) return;
  state.onPress = (e) => {
    state.pressedInside = e.target instanceof Node && !!state.popup?.getElement()?.contains(e.target);
    if (!state.pressedInside) state.holdUntil = 0;
  };
  window.addEventListener('pointerdown', state.onPress, true);
}

/** For the layer's map click: a press in the editor released outside it clicks their nearest common ancestor
 *  (map pane, or the container when docked), and Leaflet fires a map click for that. */
export function pressedInEditor(state: PopupState): boolean {
  return state.pressedInside;
}

/** The store write that answers an edit in the editor may arrive later (INAV goes through the backend). */
const HOLD_ON_SCREEN_MS = 1000;

/** Called by the editor before an edit that can move its anchor: the map moves under the editor instead. */
export function holdEditorOnScreen(state: PopupState): void {
  state.holdUntil = performance.now() + HOLD_ON_SCREEN_MS;
}

/** Props the mounted component reads through getters, one signal per key: an unchanged value notifies nothing. */
function liveProps<P extends Record<string, unknown>>(initial: P): { props: P; update(next: P): void } {
  const props = {} as P;
  const setters: ((next: P) => void)[] = [];
  for (const key of Object.keys(initial) as (keyof P)[]) {
    let value = $state.raw(initial[key]);
    Object.defineProperty(props, key, { enumerable: true, get: () => value });
    setters.push((next) => { value = next[key]; });
  }
  return { props, update: (next) => { for (const set of setters) set(next); } };
}

/**
 * Create or update the popup with a mounted editor component. The same `anchorKey` updates the props in
 * place (the component keeps focus and typed text); another one mounts a fresh popup.
 */
export function renderEditorView<P extends Record<string, unknown>>(
  map: L.Map,
  state: PopupState,
  anchorKey: number,
  latLng: L.LatLng,
  component: Component<P>,
  props: P,
  opts: RenderPopupOpts = {},
): void {
  state.latLng = latLng;
  watchResize(map, state);
  watchPress(state);
  if (state.popup && state.view && state.anchorKey === anchorKey) {
    const prev = state.popup.getLatLng();
    if (prev && !prev.equals(latLng) && state.holdUntil > performance.now()) {
      state.holdUntil = 0;
      // Stopped first: a running pan animation would overwrite the pane offset. Set and panned in one task,
      // so no frame shows the editor at the new anchor.
      map.stop();
      const delta = map.latLngToContainerPoint(latLng).subtract(map.latLngToContainerPoint(prev));
      state.popup.setLatLng(latLng);
      map.panBy(delta, { animate: false });
    } else {
      state.popup.setLatLng(latLng);
    }
    state.view.update(props);
    queuePlacement(map, state);
  } else {
    removePopup(map, state);
    // Content node, not the popup's own: Leaflet's `update()` re-appends a node but replaces a string.
    const host = document.createElement('div');
    const live = liveProps(props);
    // Untracked: the caller is a layer effect, which must not depend on the props it writes.
    const instance = untrack(() => mount(component, { target: host, props: live.props }));
    // A control removed by its own click is detached when the event reaches the map: Leaflet's walk up to the
    // popup's click guard finds nothing and takes it for a map click. After `mount`: Svelte's delegated
    // handler on `host` skips an event whose propagation is already stopped.
    L.DomEvent.on(host, 'click', L.DomEvent.stopPropagation);
    state.view = { instance, update: live.update as MountedView['update'] };
    state.popup = L.popup({ ...DEFAULT_POPUP_OPTIONS, ...opts.popupOptions })
      .setLatLng(latLng).setContent(host).addTo(map);
    opts.onCreate?.(state.popup, latLng);
    queuePlacement(map, state);
  }
  state.anchorKey = anchorKey;
}

/** Moves an open editor with its marker, without a render. */
export function moveEditorPopup(state: PopupState, latLng: L.LatLng): void {
  if (!state.popup) return;
  state.popup.setLatLng(latLng);
  state.latLng = latLng;
}

function removePopup(map: L.Map, state: PopupState): void {
  if (state.view) { unmount(state.view.instance); state.view = undefined; }
  if (state.popup) map.removeLayer(state.popup);
  state.popup = undefined;
  state.inSharedLayer = false;
  state.holdUntil = 0;
}

// ── Placement: at the marker, or docked ──────────────────────────────────────

/** Share of the free map height above which the editor leaves its marker and docks at the right; it
 *  returns below the lower share, so an editor near the limit does not switch on every change. */
const DOCK_HEIGHT_FRACTION = 0.75;
const UNDOCK_HEIGHT_FRACTION = 0.65;
const DOCK_MARGIN_PX = 8;
/** Where the waypoint sits once the editor is docked: this far left of the editor's edge. */
const DOCK_MARKER_GAP_PX = 70;
const DOCK_MOVE_MS = 220;

/** `translate`, not `transform`: Leaflet owns `transform`, and the docked class pins it with `!important`. */
function slideFrom(el: HTMLElement, before: DOMRect): void {
  const after = el.getBoundingClientRect();
  const dx = before.left - after.left;
  const dy = before.top - after.top;
  if (Math.abs(dx) < 1 && Math.abs(dy) < 1) return;
  el.animate([{ translate: `${dx}px ${dy}px` }, { translate: '0 0' }], { duration: DOCK_MOVE_MS, easing: 'ease-out' });
}

/** What the UI's bars and widget docks cover of the map, in px from the map container's edges. */
export function coveredEdges(mapRect: DOMRect): { top: number; right: number; bottom: number } {
  const edge = (selector: string) => {
    const el = document.querySelector<HTMLElement>(selector);
    const r = el?.getBoundingClientRect();
    return r && r.width > 0 && r.height > 0 ? r : null;
  };
  const toolbar = edge('.zone-toolbar');
  const side = edge('.zone-side-dock:not(.zone-hidden)') ?? edge('.zone-phone-widgets .pwp');
  const bottom = edge('.zone-bottom-dock:not(.zone-hidden)') ?? edge('.pbb');
  // A phone's widget panel sits below the map in portrait: only a column at the side narrows the map.
  const sideIsColumn = side != null && side.height > side.width;
  return {
    top: toolbar ? Math.max(0, toolbar.bottom - mapRect.top) : 0,
    right: sideIsColumn ? Math.max(0, mapRect.right - side.left) : 0,
    bottom: bottom ? Math.max(0, mapRect.bottom - bottom.top) : 0,
  };
}

/** Container point the waypoint moves to when its editor opens: right of a left panel and below the middle
 *  (the editor opens upward); in heading-up the container centre, the visual centre and zoom anchor. */
export function editorMarkerTarget(map: L.Map): L.Point {
  const size = map.getSize();
  return map.getContainer().classList.contains('heading-up') ? size.divideBy(2) : L.point(size.x * 0.55, size.y * 0.6);
}

function queuePlacement(map: L.Map, state: PopupState): void {
  requestAnimationFrame(() => placeEditor(map, state));
}

/** Docks at the right edge of the free map area, where it scrolls: an editor too tall for that height (in
 *  the map container) and every editor under the 3D view (in the layer both maps share). The popup still
 *  owns content and removal; the docked class overrides the position Leaflet keeps writing. */
function placeEditor(map: L.Map, state: PopupState): void {
  const el = state.popup?.getElement();
  const inner = el?.querySelector<HTMLElement>('.wp-editor-popup');
  const latLng = state.latLng;
  if (!el || !inner || !latLng) return;
  const container = map.getContainer();
  // Hidden under the 3D view; a heading-up container keeps its rotated, enlarged box there.
  const shared = getComputedStyle(container).visibility === 'hidden' ? container.closest('.map2d-layer')?.parentElement : null;
  // Edit mode took over an editor opened under 3D: back to its marker, then placed like any other.
  if (!shared && state.inSharedLayer) {
    state.inSharedLayer = false;
    el.classList.remove('wp-editor-docked');
    map.getPane('popupPane')?.appendChild(el);
    state.popup?.setLatLng(latLng);
    queuePlacement(map, state);
    return;
  }
  // Moving the element takes the focus from a field the pilot is typing in; a focused select or button may move.
  if (el.contains(document.activeElement) && document.activeElement instanceof HTMLInputElement) return;
  const mapRect = (shared ?? container).getBoundingClientRect();
  const covered = coveredEdges(mapRect);
  const free = mapRect.height - covered.top - covered.bottom;
  const docked = el.classList.contains('wp-editor-docked');
  // Screen px, like `free`: the editor is drawn at the UI scale. Heading-up rotates the map container
  // and a docked child with it, so the editor stays at its marker then.
  const height = inner.getBoundingClientRect().height;
  const rotated = container.style.transform.includes('rotate');
  const dock = !!shared || (!rotated && height > free * (docked ? UNDOCK_HEIGHT_FRACTION : DOCK_HEIGHT_FRACTION));
  if (dock) {
    el.style.setProperty('--wpe-dock-top', `${covered.top + DOCK_MARGIN_PX}px`);
    el.style.setProperty('--wpe-dock-right', `${covered.right + DOCK_MARGIN_PX}px`);
    el.style.setProperty('--wpe-dock-max-height', `${Math.max(120, free - 2 * DOCK_MARGIN_PX)}px`);
    if (docked) return;
    const before = el.getBoundingClientRect();
    el.classList.add('wp-editor-docked');
    (shared ?? container).appendChild(el);
    // Only the popup's content node stops the wheel: over the docked scrollbar it would zoom the map.
    L.DomEvent.disableScrollPropagation(el);
    if (shared) { state.inSharedLayer = true; return; }
    // Measured before the slide starts: a running animation is part of the element's rect.
    const sheetLeft = el.getBoundingClientRect().left - mapRect.left;
    slideFrom(el, before);
    // The waypoint ends up just left of the editor, at its own height where that is free: the map then
    // moves the way the editor went, and the marker stays clear of a panel on the left.
    map.stop();
    const marker = map.latLngToContainerPoint(latLng);
    const target = L.point(
      Math.max(DOCK_MARKER_GAP_PX, sheetLeft - DOCK_MARKER_GAP_PX),
      Math.min(Math.max(marker.y, covered.top + DOCK_MARKER_GAP_PX), mapRect.height - covered.bottom - DOCK_MARKER_GAP_PX / 2),
    );
    map.panBy(marker.subtract(target), { animate: true });
  } else if (docked) {
    const before = el.getBoundingClientRect();
    el.classList.remove('wp-editor-docked');
    map.getPane('popupPane')?.appendChild(el);
    // Not `update()`: it detaches and re-appends the content node, which drops the focus.
    state.popup?.setLatLng(latLng);
    // The editor opens upward from its marker: bring it down where it would start under the toolbar.
    const overTop = mapRect.top + covered.top + DOCK_MARGIN_PX - el.getBoundingClientRect().top;
    slideFrom(el, before);
    if (overTop > 0) { map.stop(); map.panBy([0, -overTop], { animate: true }); }
  }
}

export function closeEditorPopup(map: L.Map, state: PopupState): void {
  if (state.renderTimer !== undefined) { clearTimeout(state.renderTimer); state.renderTimer = undefined; }
  removePopup(map, state);
  if (state.onResize) {
    map.off('resize', state.onResize);
    window.removeEventListener('resize', state.onResize);
    state.onResize = undefined;
  }
  if (state.onPress) { window.removeEventListener('pointerdown', state.onPress, true); state.onPress = undefined; }
  state.pressedInside = false;
  state.anchorKey = -1; state.latLng = undefined;
}
