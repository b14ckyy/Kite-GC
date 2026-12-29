// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// Custom map layers (KML / KMZ): the backend's layer list, the shapes per map view and the embedded
// icons. Mirrors `src-tauri/src/map_layers/` (layers.rs, model.rs).

import { writable, get } from 'svelte/store';
import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import type { DialogOptions } from '$lib/components/ConfirmDialog.svelte';
import { requestMapFocus } from '$lib/stores/mapFocus';
import type { TrackKmlExtras } from '$lib/stores/flightlogTypes';

export type Rgba = [number, number, number, number];
/** `[lon, lat, alt_m]`. */
export type Coord = [number, number, number];

export interface ShapeStyle {
  /** `null` = the file did not say; the map applies Kite's default. */
  line: Rgba | null;
  width: number | null;
  fill: Rgba | null;
  fillOn: boolean;
  outlineOn: boolean;
  /** Index into `LayerShapes.icons`. */
  icon: number | null;
  iconColor: Rgba | null;
  iconScale: number;
  iconHidden: boolean;
}

/** Rings as written in the file: closure is not guaranteed. */
export type Geometry =
  | { type: 'point'; pos: Coord }
  | { type: 'line'; pts: Coord[] }
  | { type: 'area'; outer: Coord[]; holes: Coord[][] };

export type AltRef = 'ground' | 'agl' | 'msl';
/** `noArea`: (almost) no extent in plan view, e.g. a vertical wall; `duplicate`: same outline as an earlier area. */
export type PlanFlag = 'normal' | 'noArea' | 'duplicate';

export interface LayerShape {
  /** Index into `LayerInfo.groups`; null for a shape outside every group (only the layer switch applies). */
  group: number | null;
  /** '' at the document root. */
  folder: string;
  name: string;
  /** Plain text from the file: never put into the DOM as HTML. */
  text: string;
  style: number;
  geom: Geometry;
  alt: AltRef;
  extrude: boolean;
  plan: PlanFlag;
}

export interface LayerShapes {
  id: string;
  styles: ShapeStyle[];
  icons: { mime: string }[];
  groups: number;
  shapes: LayerShape[];
}

export interface GroupInfo {
  name: string;
  d2: boolean;
  d3: boolean;
  shapes: number;
}

export interface ImportReport {
  points: number;
  lines: number;
  areas: number;
  folders: number;
  icons: number;
  noArea: number;
  duplicates: number;
  droppedVertices: number;
  droppedGeometries: number;
  /** Sorted by kind; unknown elements as `element:<localName>`, the overflow as `element:*`. */
  ignored: [string, number][];
}

export type LayerKind = 'custom' | 'temp' | 'agent';

export interface LayerInfo {
  id: string;
  kind: LayerKind;
  name: string;
  sourceName: string;
  d2: boolean;
  d3: boolean;
  groups: GroupInfo[];
  points: number;
  lines: number;
  areas: number;
  /** `[min_lon, min_lat, max_lon, max_lat]`. */
  bounds: [number, number, number, number] | null;
  report: ImportReport | null;
  error: string | null;
  /** Changes when the content of the slot is replaced (temporary / agent layer); 0 for a stored layer. */
  rev: number;
}

export type MapView = '2d' | '3d';

const shapeCache = new Map<string, { rev: number; shapes: Promise<LayerShapes> }>();
const iconCache = new Map<string, { id: string; rev: number; url: Promise<string | null> }>();

function pruneCaches(list: LayerInfo[]): void {
  const revs = new Map(list.map((l) => [l.id, l.rev]));
  for (const [key, entry] of shapeCache) {
    if (revs.get(key.slice(0, key.lastIndexOf('|'))) !== entry.rev) shapeCache.delete(key);
  }
  for (const [key, entry] of iconCache) {
    if (revs.get(entry.id) === entry.rev) continue;
    iconCache.delete(key);
    void entry.url.then((u) => { if (u) URL.revokeObjectURL(u); });
  }
}

// The answer of the newest call wins: events can follow each other faster than the list comes back.
let listSeq = 0;

export async function refreshMapLayers(): Promise<void> {
  const seq = ++listSeq;
  try {
    const list = await invoke<LayerInfo[]>('map_layers_list');
    if (seq !== listSeq) return;
    pruneCaches(list);
    mapLayers.set(list);
  } catch (e) {
    console.warn('[map-layers] listing failed:', e);
  }
}

/** Listens and lists while anything is subscribed. */
export const mapLayers = writable<LayerInfo[]>([], () => {
  let unlisten: UnlistenFn | null = null;
  let stopped = false;
  void listen<string>('map-layers-changed', () => { void refreshMapLayers(); })
    .then((u) => { if (stopped) u(); else unlisten = u; })
    .catch((e) => console.warn('[map-layers] event listen failed:', e));
  void refreshMapLayers();
  return () => {
    stopped = true;
    unlisten?.();
  };
});

/** Shapes of one layer for a map view, cached until the layer goes or its content changes. Switches are not
 *  applied: the map shows or hides groups itself. */
export function loadLayerShapes(id: string, view: MapView): Promise<LayerShapes> {
  const key = `${id}|${view}`;
  const rev = get(mapLayers).find((l) => l.id === id)?.rev;
  const have = shapeCache.get(key);
  if (have && have.rev === rev) return have.shapes;
  const shapes = invoke<LayerShapes>('map_layers_shapes', { id, view });
  if (rev !== undefined) {
    const entry = { rev, shapes };
    shapeCache.set(key, entry);
    shapes.catch(() => { if (shapeCache.get(key) === entry) shapeCache.delete(key); });
  }
  return shapes;
}

/** Object URL of an embedded icon, fetched once per layer content; null when it cannot be read. */
export function layerIconUrl(id: string, index: number, mime: string): Promise<string | null> {
  const rev = get(mapLayers).find((l) => l.id === id)?.rev ?? -1;
  const key = `${id}|${rev}|${index}`;
  const have = iconCache.get(key);
  if (have) return have.url;
  const url = invoke<ArrayBuffer>('map_layers_icon', { id, index })
    .then((bytes) => URL.createObjectURL(new Blob([bytes], { type: mime })))
    .catch((e) => {
      console.warn(`[map-layers] icon ${index} of ${id} failed:`, e);
      return null;
    });
  iconCache.set(key, { id, rev, url });
  return url;
}

/** Imports a picked file into Kite's layer folder. Throws the backend's message. */
export async function importLayer(src: string): Promise<LayerInfo> {
  const info = await invoke<LayerInfo>('map_layers_import', { src });
  void refreshMapLayers();
  return info;
}

export async function deleteLayer(id: string): Promise<void> {
  await invoke('map_layers_delete', { id });
  void refreshMapLayers();
}

/** The layer switch with `group` null, else that group's. Shown at once; a refused change is listed back. */
export async function setLayerVisible(id: string, group: number | null, d2: boolean, d3: boolean): Promise<void> {
  listSeq++; // a listing already on its way must not switch it back
  mapLayers.update((list) => list.map((l) => {
    if (l.id !== id) return l;
    if (group === null) return { ...l, d2, d3 };
    return { ...l, groups: l.groups.map((g, i) => (i === group ? { ...g, d2, d3 } : g)) };
  }));
  try {
    await invoke('map_layers_set_visible', { id, group, d2, d3 });
  } finally {
    void refreshMapLayers();
  }
}

export const TEMP_LAYER_ID = 'temp';

export function hasTempLayer(): boolean {
  return get(mapLayers).some((l) => l.id === TEMP_LAYER_ID);
}

/** Loads a picked file as the temporary layer (RAM only); `add` combines it with what the layer holds.
 *  Throws the backend's message. */
export async function openTempLayer(src: string, add = false): Promise<LayerInfo> {
  const info = await invoke<LayerInfo>('map_layers_open_temp', { src, add });
  void refreshMapLayers();
  return info;
}

/** A logbook flight's track as the temporary layer, or added to it; the maps frame the track. Throws the
 *  backend's message. */
export async function flightToTempLayer(flightId: number, dbPath: string, add: boolean, kml?: TrackKmlExtras): Promise<LayerInfo> {
  const res = await invoke<{ layer: LayerInfo; bounds: [number, number, number, number] | null }>(
    'map_layers_flight_temp', { flightId, dbPath: dbPath || undefined, add, kml },
  );
  void refreshMapLayers();
  if (res.bounds) {
    const [w, s, e, n] = res.bounds;
    requestMapFocus({ source: 'layer', bounds: res.bounds, lat: (s + n) / 2, lon: (w + e) / 2 });
  }
  return res.layer;
}

export type TempLayerMode = 'replace' | 'add';

/** Asks replace or add only while the temporary layer has content; null = cancelled. */
export async function askTempLayerMode(
  show: (opts: DialogOptions) => Promise<string | null>,
  tr: (key: string) => string,
): Promise<TempLayerMode | null> {
  if (!hasTempLayer()) return 'replace';
  const ans = await show({
    title: tr('mapLayers.tempOpenTitle'),
    message: tr('mapLayers.tempOpenMsg'),
    buttons: [
      { label: tr('mapLayers.tempReplace'), value: 'replace', warning: true },
      { label: tr('mapLayers.tempAdd'), value: 'add', primary: true },
    ],
  });
  return ans === 'replace' || ans === 'add' ? ans : null;
}

export async function clearTempLayer(): Promise<void> {
  await invoke('map_layers_clear_temp');
  void refreshMapLayers();
}
