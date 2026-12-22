<!--
  SPDX-License-Identifier: GPL-3.0-or-later
  Copyright (C) 2026 Marc Hoffmann (b14ckyy)
-->

<!-- CustomShapesLayer — the custom map layers (KML / KMZ) on the 2D map, one Leaflet group per layer group.
     Non-interactive: Map.svelte's click list asks `hitTest` for the shapes under a click. -->
<script module lang="ts">
  export interface CustomHit {
    color: string;
    /** Text from the file: into the DOM as text only. */
    name: string;
    folder: string;
    text: string;
    layer: string;
  }
</script>

<script lang="ts">
  import { onDestroy, onMount } from 'svelte';
  import L from 'leaflet';
  import { pointInRing } from '$lib/helpers/airspaceStyle';
  import { settings } from '$lib/stores/settings';
  import {
    mapLayers, loadLayerShapes, layerIconUrl,
    type Coord, type LayerInfo, type LayerShape, type LayerShapes, type Rgba, type ShapeStyle,
  } from '$lib/stores/mapLayers';

  interface Props { map: L.Map; }
  let { map }: Props = $props();

  // Above the tiles, below every overlay of Kite's own (overlay pane 400, geozone violations 395).
  const SHAPE_PANE = 'kiteCustomShapes';
  const POINT_PANE = 'kiteCustomPoints';
  const PANE_Z: [string, string][] = [[SHAPE_PANE, '350'], [POINT_PANE, '351']];

  const NEUTRAL: Rgba = [224, 224, 224, 230];
  const DEFAULT_WIDTH = 1.5;
  const DEFAULT_FILL_ALPHA = 0.12;
  const ICON_PX = 20;
  const ICON_MIN_PX = 16;
  const ICON_MAX_PX = 28;
  const DOT_RADIUS = 3.5;
  /** A layer with more points than this shows them only from POINT_MIN_ZOOM up. */
  const MANY_POINTS = 100;
  const POINT_MIN_ZOOM = 9;
  const HIT_PX = 8;

  function ensurePanes() {
    for (const [name, z] of PANE_Z) {
      if (map.getPane(name)) continue;
      const pane = map.createPane(name);
      pane.style.zIndex = z;
      pane.style.pointerEvents = 'none';
    }
  }
  const shapeRenderer = L.canvas({ pane: SHAPE_PANE });
  const pointRenderer = L.canvas({ pane: POINT_PANE });

  type HitKind = 'area' | 'line' | 'point';
  interface HitShape {
    kind: HitKind;
    shape: LayerShape;
    color: string;
    /** `[west, south, east, north]`. */
    bbox: [number, number, number, number];
    /** Pick radius in px (points: at least half the icon). */
    radiusPx: number;
  }
  interface GroupLayers {
    paths: L.LayerGroup;
    points: L.LayerGroup;
    hits: HitShape[];
    on: boolean;
  }
  interface Built {
    rev: number;
    name: string;
    root: L.LayerGroup;
    /** Key -1 = the shapes outside every group. */
    groups: Map<number, GroupLayers>;
    manyPoints: boolean;
  }

  const built = new Map<string, Built>();
  /** Layer id → content revision whose build is running or failed. */
  const started = new Map<string, number>();
  let list: LayerInfo[] = [];
  /** The Airspace Manager's master switch: off, no layer is drawn (its panel is the only place to switch one). */
  let managerOn = false;
  let destroyed = false;

  const css = (c: Rgba) => `rgb(${c[0]},${c[1]},${c[2]})`;
  const alpha = (c: Rgba) => c[3] / 255;
  const clamp = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, v));
  const latLng = (c: Coord): L.LatLngTuple => [c[1], c[0]];

  function bboxOf(pts: Coord[]): [number, number, number, number] {
    let w = Infinity, s = Infinity, e = -Infinity, n = -Infinity;
    for (const p of pts) {
      if (p[0] < w) w = p[0];
      if (p[0] > e) e = p[0];
      if (p[1] < s) s = p[1];
      if (p[1] > n) n = p[1];
    }
    return [w, s, e, n];
  }

  function pathStyle(s: ShapeStyle, area: boolean): L.PathOptions {
    const line = s.line ?? NEUTRAL;
    return {
      interactive: false,
      stroke: !area || s.outlineOn,
      color: css(line),
      opacity: alpha(line),
      weight: clamp(s.width ?? DEFAULT_WIDTH, 1, 6),
      fill: area && s.fillOn,
      fillColor: css(s.fill ?? line),
      fillOpacity: s.fill ? alpha(s.fill) : DEFAULT_FILL_ALPHA,
    };
  }

  function groupLayers(groups: Map<number, GroupLayers>, key: number): GroupLayers {
    let g = groups.get(key);
    if (!g) {
      g = { paths: L.layerGroup(), points: L.layerGroup(), hits: [], on: false };
      groups.set(key, g);
    }
    return g;
  }

  /** Embedded icons the points use, as object URLs; an icon that does not load falls back to the dot. */
  async function iconUrls(id: string, data: LayerShapes): Promise<Map<number, string>> {
    const wanted = new Set<number>();
    for (const sh of data.shapes) {
      const st = data.styles[sh.style];
      if (sh.geom.type === 'point' && st?.icon != null && !st.iconHidden && data.icons[st.icon]) wanted.add(st.icon);
    }
    const urls = new Map<number, string>();
    await Promise.all([...wanted].map(async (i) => {
      const url = await layerIconUrl(id, i, data.icons[i].mime);
      if (url) urls.set(i, url);
    }));
    return urls;
  }

  function construct(info: LayerInfo, data: LayerShapes, icons: Map<number, string>): Built {
    const groups = new Map<number, GroupLayers>();
    let points = 0;
    // Areas first, then lines: one canvas draws in insertion order.
    for (const pass of ['area', 'line'] as const) {
      for (const sh of data.shapes) {
        if (sh.geom.type !== pass) continue;
        const st = data.styles[sh.style] ?? data.styles[0];
        if (!st) continue;
        const g = groupLayers(groups, sh.group ?? -1);
        const opts = { ...pathStyle(st, pass === 'area'), renderer: shapeRenderer };
        if (sh.geom.type === 'area') {
          if (!st.outlineOn && !st.fillOn) continue;
          const rings = [sh.geom.outer, ...sh.geom.holes].map((r) => r.map(latLng));
          g.paths.addLayer(L.polygon(rings, opts));
          const c = st.outlineOn && st.line ? st.line : st.fill ?? st.line ?? NEUTRAL;
          g.hits.push({ kind: 'area', shape: sh, color: css(c), bbox: bboxOf(sh.geom.outer), radiusPx: 0 });
        } else if (sh.geom.type === 'line') {
          g.paths.addLayer(L.polyline(sh.geom.pts.map(latLng), opts));
          g.hits.push({ kind: 'line', shape: sh, color: css(st.line ?? NEUTRAL), bbox: bboxOf(sh.geom.pts), radiusPx: HIT_PX });
        }
      }
    }
    for (const sh of data.shapes) {
      if (sh.geom.type !== 'point') continue;
      const st = data.styles[sh.style] ?? data.styles[0];
      if (!st) continue;
      points++;
      const g = groupLayers(groups, sh.group ?? -1);
      const pos = latLng(sh.geom.pos);
      const url = st.icon != null && !st.iconHidden ? icons.get(st.icon) : undefined;
      const color = css(st.iconColor ?? st.line ?? NEUTRAL);
      let radiusPx = HIT_PX;
      if (url) {
        const px = Math.round(clamp(ICON_PX * st.iconScale, ICON_MIN_PX, ICON_MAX_PX));
        const icon = L.icon({ iconUrl: url, iconSize: [px, px], iconAnchor: [px / 2, px / 2], className: 'kite-layer-icon' });
        g.points.addLayer(L.marker(pos, { icon, pane: POINT_PANE, interactive: false, keyboard: false }));
        radiusPx = Math.max(HIT_PX, px / 2);
      } else {
        g.points.addLayer(L.circleMarker(pos, {
          renderer: pointRenderer, interactive: false, radius: DOT_RADIUS,
          stroke: true, color: '#1e1e1e', weight: 1, opacity: 0.8,
          fill: true, fillColor: color, fillOpacity: 1,
        }));
      }
      const [lon, lat] = sh.geom.pos;
      g.hits.push({ kind: 'point', shape: sh, color, bbox: [lon, lat, lon, lat], radiusPx });
    }
    const root = L.layerGroup();
    return { rev: info.rev, name: info.name || info.sourceName, root, groups, manyPoints: points > MANY_POINTS };
  }

  function pointsShown(b: Built): boolean {
    return !b.manyPoints || map.getZoom() >= POINT_MIN_ZOOM;
  }

  /** Puts each group on or off the layer's root as its switch says; the points also follow the zoom. */
  function applySwitches(b: Built, info: LayerInfo) {
    const showPoints = pointsShown(b);
    for (const [key, g] of b.groups) {
      const on = key < 0 || (info.groups[key]?.d2 ?? true);
      g.on = on;
      if (on) b.root.addLayer(g.paths);
      else b.root.removeLayer(g.paths);
      if (on && showPoints) b.root.addLayer(g.points);
      else b.root.removeLayer(g.points);
    }
  }

  async function build(info: LayerInfo) {
    started.set(info.id, info.rev);
    try {
      const data = await loadLayerShapes(info.id, '2d');
      const icons = await iconUrls(info.id, data);
      const now = list.find((l) => l.id === info.id);
      if (destroyed || !managerOn || started.get(info.id) !== info.rev || !now || now.rev !== info.rev || !now.d2 || built.has(info.id)) {
        if (started.get(info.id) === info.rev) started.delete(info.id);
        return;
      }
      const b = construct(now, data, icons);
      started.delete(info.id);
      built.set(info.id, b);
      applySwitches(b, now);
      ensurePanes();
      b.root.addTo(map);
    } catch (e) {
      // Stays marked as started: the same content is asked for again only after a switch-off or a change.
      console.warn(`[map-layers] 2D build of ${info.id} failed:`, e);
    }
  }

  function sync() {
    const want = new Map(list.filter((l) => managerOn && l.d2 && !l.error).map((l) => [l.id, l]));
    for (const [id, b] of built) {
      const l = want.get(id);
      if (l && l.rev === b.rev) continue;
      b.root.remove();
      built.delete(id);
    }
    for (const id of [...started.keys()]) {
      if (want.get(id)?.rev !== started.get(id)) started.delete(id);
    }
    for (const l of want.values()) {
      const b = built.get(l.id);
      if (b) applySwitches(b, l);
      else if (!started.has(l.id)) void build(l);
    }
  }

  function onZoomEnd() {
    for (const [id, b] of built) {
      if (!b.manyPoints) continue;
      const l = list.find((x) => x.id === id);
      if (l) applySwitches(b, l);
    }
  }

  function segmentDistPx(p: L.Point, a: L.Point, b: L.Point): number {
    const dx = b.x - a.x, dy = b.y - a.y;
    const len2 = dx * dx + dy * dy;
    const t = len2 > 0 ? clamp(((p.x - a.x) * dx + (p.y - a.y) * dy) / len2, 0, 1) : 0;
    return Math.hypot(p.x - (a.x + t * dx), p.y - (a.y + t * dy));
  }

  function hits(h: HitShape, ll: L.LatLng, click: L.Point, padLon: number, padLat: number): boolean {
    const [w, s, e, n] = h.bbox;
    const g = h.shape.geom;
    if (g.type === 'area') {
      if (ll.lng < w || ll.lng > e || ll.lat < s || ll.lat > n) return false;
      return pointInRing(ll.lat, ll.lng, g.outer) && !g.holes.some((r) => pointInRing(ll.lat, ll.lng, r));
    }
    const k = h.radiusPx / HIT_PX;
    if (ll.lng < w - padLon * k || ll.lng > e + padLon * k || ll.lat < s - padLat * k || ll.lat > n + padLat * k) return false;
    if (g.type === 'point') return click.distanceTo(map.latLngToLayerPoint(latLng(g.pos))) <= h.radiusPx;
    let prev: L.Point | null = null;
    for (const c of g.pts) {
      const pt = map.latLngToLayerPoint(latLng(c));
      if (prev && segmentDistPx(click, prev, pt) <= h.radiusPx) return true;
      prev = pt;
    }
    return false;
  }

  /** The drawn shapes under a map click, in layer order; identical rows (same name, text and layer) once. */
  export function hitTest(ll: L.LatLng): CustomHit[] {
    const out: CustomHit[] = [];
    if (built.size === 0) return out;
    const click = map.latLngToLayerPoint(ll);
    const cp = map.latLngToContainerPoint(ll);
    const a = map.containerPointToLatLng([cp.x - HIT_PX, cp.y - HIT_PX]);
    const b = map.containerPointToLatLng([cp.x + HIT_PX, cp.y + HIT_PX]);
    const padLon = Math.abs(b.lng - a.lng) / 2;
    const padLat = Math.abs(b.lat - a.lat) / 2;
    const seen = new Set<string>();
    for (const l of list) {
      const layer = built.get(l.id);
      if (!layer) continue;
      const showPoints = pointsShown(layer);
      for (const g of layer.groups.values()) {
        if (!g.on) continue;
        for (const h of g.hits) {
          if (h.kind === 'point' && !showPoints) continue;
          if (!hits(h, ll, click, padLon, padLat)) continue;
          const sh = h.shape;
          const key = `${l.id}\u0000${sh.name || sh.folder}\u0000${sh.text}`;
          if (seen.has(key)) continue;
          seen.add(key);
          out.push({ color: h.color, name: sh.name, folder: sh.folder, text: sh.text, layer: layer.name });
        }
      }
    }
    return out;
  }

  const unsubSettings = settings.subscribe((s) => {
    if (s.airspace.enabled === managerOn) return;
    managerOn = s.airspace.enabled;
    sync();
  });
  const unsub = mapLayers.subscribe((l) => {
    list = l;
    sync();
  });

  onMount(() => {
    const m = map;
    m.on('zoomend', onZoomEnd);
    return () => m.off('zoomend', onZoomEnd);
  });

  onDestroy(() => {
    destroyed = true;
    unsub();
    unsubSettings();
    for (const b of built.values()) b.root.remove();
    built.clear();
    shapeRenderer.remove();
    pointRenderer.remove();
  });
</script>

<style>
  :global(.kite-layer-icon) {
    object-fit: contain;
  }
</style>
