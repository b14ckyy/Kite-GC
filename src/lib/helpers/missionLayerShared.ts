// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// Leaflet builders both 2D mission layers use. They return what they create: the ArduPilot layer moves
// layers drawn at the take-off anchor in place. Placement, visibility and identities stay in the layers.

import L from 'leaflet';
import { haversineDistance, segmentDistanceDeg } from '$lib/utils/geo';
import { focusWaypointOnMap } from '$lib/stores/mapCamera';
import { batchEditOpen, openBatchEdit, closeBatchEdit, type BatchOwner } from '$lib/stores/batchEdit';
import { editorMarkerTarget } from '$lib/helpers/missionEditorPopup.svelte';
import { MISSION_PATH_COLOR, launchMarkerIcon } from '$lib/helpers/missionIconPrimitives';
import { legSectionRuns, TERRAIN_LEG_ALT_COLOR } from '$lib/helpers/terrainLegPath';
import type { StartMarker } from '$lib/helpers/startPoint';
import type { WpDetailLine } from '$lib/helpers/missionWpDetails';
import type { CornerPath } from '$lib/helpers/turnPreview';

/** Not added to a group: the caller adds it. */
export function paramLabel(latLng: L.LatLng, lines: string[]): L.Marker {
  return L.marker(latLng, {
    icon: L.divIcon({ className: 'wp-param-label-wrapper', html: `<div class="wp-param-label">${lines.join('<br>')}</div>`, iconSize: [1, 1], iconAnchor: [-12, 10] }),
    interactive: false,
  });
}

export function wpTooltipHtml(head: string, detail: WpDetailLine[], modifiers: string[] = []): string {
  const lines = [...detail.map((l) => `${l.label}: ${l.value}`), ...modifiers].join('<br>');
  return `<b>${head}</b>${lines ? '<br>' + lines : ''}`;
}

export function bindWpTooltip(marker: L.Marker, html: string): void {
  marker.bindTooltip(html, { direction: 'top', offset: L.point(0, -20) });
}

export interface LayerSelection {
  toggle(i: number): void;
  clear(): void;
  single(i: number): void;
  /** Read at click time. */
  primary(): number;
}

/** Edit mode: a tap toggles the item (touch-friendly, no modifier key). View mode: a tap selects and
 *  centres it, a second tap deselects. */
export function onMarkerClick(marker: L.Marker, editing: boolean, idx: number, sel: LayerSelection): void {
  marker.on('click', () => {
    if (editing) sel.toggle(idx);
    else if (sel.primary() === idx) sel.clear();
    else { sel.single(idx); const p = marker.getLatLng(); focusWaypointOnMap(p.lat, p.lng, 'marker'); }
  });
}

/** Dragging a member of a multi-selection (`selection()` at drag start, null: none) moves the other selected
 *  markers live and ends in `group` with the delta in 1e7 degrees, one store write; any other drag in `single`. */
export function markerDrag(marker: L.Marker, idx: number, o: {
  selection: () => ReadonlySet<number> | null;
  markerFor: (j: number) => L.Marker | undefined;
  group: (indices: ReadonlySet<number>, dLat1e7: number, dLon1e7: number) => void;
  single: (pos: L.LatLng) => void;
}): void {
  let sel: ReadonlySet<number> | null = null;
  let selfStart: L.LatLng | null = null;
  const others = new Map<number, L.LatLng>();
  marker.on('dragstart', () => {
    const s = o.selection();
    sel = s && s.has(idx) && s.size > 1 ? new Set(s) : null;
    selfStart = sel ? marker.getLatLng() : null;
    others.clear();
    for (const j of sel ?? []) {
      const m = j === idx ? undefined : o.markerFor(j);
      if (m) others.set(j, m.getLatLng());
    }
  });
  marker.on('drag', () => {
    if (!sel || !selfStart) return;
    const p = marker.getLatLng();
    const dLat = p.lat - selfStart.lat;
    const dLng = p.lng - selfStart.lng;
    for (const [j, s] of others) o.markerFor(j)?.setLatLng([s.lat + dLat, s.lng + dLng]);
  });
  marker.on('dragend', () => {
    const pos = marker.getLatLng();
    if (sel && selfStart) {
      o.group(sel, Math.round((pos.lat - selfStart.lat) * 1e7), Math.round((pos.lng - selfStart.lng) * 1e7));
    } else {
      o.single(pos);
    }
    sel = null;
    selfStart = null;
  });
}

/** `stack` counts the badges already at this source: each further one sits a row higher. */
export function jumpConnector(
  group: L.LayerGroup, src: L.LatLng, dst: L.LatLng, tooltip: string, repeat: string | number, stack: number,
): { line: L.Polyline; badge: L.Marker } {
  const line = L.polyline([src, dst], { color: '#8e44ad', weight: 3, dashArray: '8 4', opacity: 0.8 }).addTo(group);
  line.bindTooltip(tooltip, { sticky: true });
  const badge = L.marker(src, {
    icon: L.divIcon({
      className: 'mission-jump-badge',
      html: `↺${repeat}`,
      iconSize: [34, 18],
      iconAnchor: [-4, 64 + stack * 20],
    }),
    interactive: false,
    zIndexOffset: 1000,
  }).addTo(group);
  return { line, badge };
}

/** Index of the leg (points[s] → points[s + 1]) nearest to `at`, measured to the segment; -1 when `skip` leaves
 *  none. The first of equals wins. */
export function nearestLeg(points: L.LatLng[], at: L.LatLng, skip: (s: number) => boolean = () => false): number {
  let best = -1;
  let bestDist = Infinity;
  for (let s = 0; s < points.length - 1; s++) {
    if (skip(s)) continue;
    const d = segmentDistanceDeg(at, points[s], points[s + 1]);
    if (d < bestDist) { bestDist = d; best = s; }
  }
  return best;
}

/** A terrain-following leg as its sections (`legSectionRuns`, as in 3D) in alternating colours; `style.color` is
 *  replaced. Each section takes `onClick`. */
export function terrainLegLines(
  group: L.LayerGroup, a: L.LatLng, b: L.LatLng, style: L.PolylineOptions, onClick?: L.LeafletMouseEventHandlerFn,
): L.Polyline[] {
  interface P { ll: L.LatLng; d: number }
  const len = haversineDistance(a.lat, a.lng, b.lat, b.lng);
  const lerp = (p: P, q: P, t: number): P => ({
    ll: L.latLng(p.ll.lat + (q.ll.lat - p.ll.lat) * t, p.ll.lng + (q.ll.lng - p.ll.lng) * t), d: p.d + (q.d - p.d) * t,
  });
  return legSectionRuns<P>([{ ll: a, d: 0 }, { ll: b, d: len }], (p) => p.d, lerp).map((run, k) => {
    const line = L.polyline(run.map((p) => p.ll), { ...style, color: k % 2 ? TERRAIN_LEG_ALT_COLOR : MISSION_PATH_COLOR }).addTo(group);
    if (onClick) line.on('click', onClick);
    return line;
  });
}

export function startConnector(group: L.LayerGroup, from: L.LatLngExpression, to: L.LatLngExpression): L.Polyline {
  return L.polyline([from, to], { color: '#f39c12', weight: 2, opacity: 0.7, dashArray: '6 5' }).addTo(group);
}

/** Not interactive: the legs under it stay clickable for inserting waypoints. `approximate`: dashed. */
export function turnPreviewLines(group: L.LayerGroup, corners: CornerPath[], approximate: boolean): void {
  const dash = approximate ? { dashArray: '5 4' } : {};
  for (const c of corners) {
    const pts = c.points.map((p) => L.latLng(p.lat, p.lon));
    L.polyline(pts, { color: '#000', weight: 3.5, opacity: 0.35, interactive: false, ...dash }).addTo(group);
    L.polyline(pts, { color: '#ffffff', weight: 1.5, opacity: 0.9, interactive: false, ...dash }).addTo(group);
  }
}

/** Pans so `ll` lands where an editor opening upward from it has room. */
export function panToEditorTarget(map: L.Map, ll: L.LatLng): void {
  map.panBy(map.latLngToContainerPoint(ll).subtract(editorMarkerTarget(map)), { animate: true });
}

export interface LaunchMarker { render(m: StartMarker | null): void; remove(): void }

/** The "L" on the map itself, above the mission group. Movable only at the planned point: pinned at the
 *  vehicle, the drag would write a live position. */
export function launchMarker(map: L.Map, tooltip: () => string, onMoved: (p: L.LatLng) => void): LaunchMarker {
  let marker: L.Marker | undefined;
  function remove() {
    if (marker) { try { map.removeLayer(marker); } catch {} marker = undefined; }
  }
  function render(m: StartMarker | null) {
    if (!m) { remove(); return; }
    if (!marker) {
      marker = L.marker([m.lat, m.lon], { draggable: true, zIndexOffset: 500, icon: launchMarkerIcon() }).addTo(map);
      marker.bindTooltip(tooltip(), { direction: 'top', offset: [0, -20] });
      marker.on('dragend', () => {
        const p = marker?.getLatLng();
        if (p) onMoved(p);
      });
    } else {
      marker.setLatLng([m.lat, m.lon]);
    }
    if (m.movable) marker.dragging?.enable();
    else marker.dragging?.disable();
  }
  return { render, remove };
}

export interface BatchPopupSync {
  /** Follows the marker on every map move. */
  place(): void;
  /** After every layer render. */
  sync(): void;
}

/** Multi-selection in edit mode: the batch editor sits at the item picked last. Closed by hand, it stays
 *  shut until the selection changes. */
export function batchPopupSync(map: L.Map, owner: BatchOwner, o: {
  listPick: { pending: boolean };
  selection: () => Set<number>;
  editing: () => boolean;
  /** Checked after `editing` and the hidden 2D map, in this order. */
  blocked: () => boolean;
  markerFor: (idx: number) => L.Marker | undefined;
}): BatchPopupSync {
  let selKey = '';
  let batchIdx = -1;
  function place() {
    const r = batchEditOpen(owner) && o.markerFor(batchIdx)?.getElement()?.getBoundingClientRect();
    if (r) openBatchEdit(owner, { left: r.left, right: r.right, top: r.top });
  }
  function sync() {
    const listPick = o.listPick.pending;
    o.listPick.pending = false;
    const sel = [...o.selection()];
    // The 2D map stays mounted but hidden under the 3D view, which has no batch edit.
    const hidden = getComputedStyle(map.getContainer()).visibility === 'hidden';
    if (!o.editing() || hidden || o.blocked() || sel.length < 2) {
      selKey = '';
      closeBatchEdit(owner);
      return;
    }
    const key = sel.join(',');
    if (key === selKey) { place(); return; }
    selKey = key;
    batchIdx = sel[sel.length - 1];
    const marker = o.markerFor(batchIdx);
    if (!marker) return;
    if (listPick) panToEditorTarget(map, marker.getLatLng());
    const r = marker.getElement()?.getBoundingClientRect();
    if (r) openBatchEdit(owner, { left: r.left, right: r.right, top: r.top });
  }
  return { place, sync };
}
