// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// The custom map layers (KML / KMZ) on the 3D map: per layer group a few batched primitives and one billboard
// collection, never one per shape. Follows the same store lifecycle as CustomShapesLayer.svelte.

import * as Cesium from 'cesium';
import {
  mapLayers, loadLayerShapes, layerIconUrl,
  type AltRef, type Coord, type LayerInfo, type LayerShape, type LayerShapes, type Rgba, type ShapeStyle,
} from '$lib/stores/mapLayers';
import { settings } from '$lib/stores/settings';

export interface CustomLayers3dHost {
  /** Ellipsoid − MSL of the scene; 0 while unknown. */
  geoidOffset(): number;
  /** Derives the scene's geoid offset unless known; resolves true once it is. */
  ensureGeoid(lat: number, lon: number): Promise<boolean>;
}

export interface CustomLayers3d {
  /** The scene's geoid offset was replaced: MSL shapes placed with the old one are rebuilt now. */
  geoidChanged(): void;
  destroy(): void;
}

// Kept in step with CustomShapesLayer.svelte.
const NEUTRAL: Rgba = [224, 224, 224, 230];
const DEFAULT_WIDTH = 1.5;
const DEFAULT_FILL_ALPHA = 0.12;
const ICON_PX = 20;
const ICON_MIN_PX = 16;
const ICON_MAX_PX = 28;
const DOT_RADIUS = 3.5;
const MANY_POINTS = 100;

/** The points of a layer with more than MANY_POINTS show only within this camera distance. */
const POINT_FAR_M = 50_000;
/** Points this close to the camera are never cut by the terrain. */
const POINT_NO_DEPTH_M = 3_000;
/** Shapes turned into geometry between two yields to the event loop. */
const CHUNK = 500;
const GEOID_TOLERANCE_M = 1;
const LEVEL_TOLERANCE_M = 1;

const FACE_VF = Cesium.PerInstanceColorAppearance.VERTEX_FORMAT;
const LINE_VF = Cesium.PolylineColorAppearance.VERTEX_FORMAT;

interface GroupParts {
  faces: Cesium.GeometryInstance[];
  lines: Cesium.GeometryInstance[];
  groundFaces: Cesium.GeometryInstance[];
  groundLines: Cesium.GeometryInstance[];
  points: Cesium.Billboard.ConstructorOptions[];
}

interface GroupPrims {
  main: Cesium.PrimitiveCollection;
  ground: Cesium.PrimitiveCollection;
}

interface Built {
  rev: number;
  /** In `scene.primitives`; the ground-clamped parts sit in `groundRoot` in `scene.groundPrimitives`. */
  root: Cesium.PrimitiveCollection;
  groundRoot: Cesium.PrimitiveCollection;
  /** Key -1 = the shapes outside every group. */
  groups: Map<number, GroupPrims>;
  /** Geoid offset the MSL shapes were placed with; null without MSL shapes. */
  geoid: number | null;
  /** Placed on terrain samples: a new terrain provider rebuilds it. */
  usesGround: boolean;
}

const dotImages = new Map<string, string>();

function dotImage(color: string): string {
  let url = dotImages.get(color);
  if (url) return url;
  const size = Math.ceil(DOT_RADIUS * 2 + 2);
  const canvas = document.createElement('canvas');
  canvas.width = canvas.height = size;
  const ctx = canvas.getContext('2d');
  if (ctx) {
    ctx.beginPath();
    ctx.arc(size / 2, size / 2, DOT_RADIUS, 0, Math.PI * 2);
    ctx.fillStyle = color;
    ctx.fill();
    ctx.lineWidth = 1;
    ctx.strokeStyle = 'rgba(30,30,30,0.8)';
    ctx.stroke();
  }
  url = canvas.toDataURL();
  dotImages.set(color, url);
  return url;
}

const css = (c: Rgba) => `rgb(${c[0]},${c[1]},${c[2]})`;
const clamp = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, v));
const yieldTask = () => new Promise<void>((resolve) => setTimeout(resolve, 0));

/** null when nothing would be visible. */
function rgba(c: Rgba, alpha: number): Cesium.Color | null {
  return alpha > 0 ? Cesium.Color.fromBytes(c[0], c[1], c[2], 255).withAlpha(alpha) : null;
}
function lineColor(s: ShapeStyle): Cesium.Color | null {
  const c = s.line ?? NEUTRAL;
  return rgba(c, c[3] / 255);
}
function fillColor(s: ShapeStyle): Cesium.Color | null {
  return rgba(s.fill ?? s.line ?? NEUTRAL, s.fill ? s.fill[3] / 255 : DEFAULT_FILL_ALPHA);
}
const lineWidth = (s: ShapeStyle) => clamp(s.width ?? DEFAULT_WIDTH, 1, 6);

function instance(geometry: Cesium.GeometryInstance['geometry'] | Cesium.GeometryFactory, color: Cesium.Color) {
  return new Cesium.GeometryInstance({ geometry, attributes: { color: Cesium.ColorGeometryInstanceAttribute.fromColor(color) } });
}

function centreOf(pts: Coord[]): [number, number] {
  let w = Infinity, s = Infinity, e = -Infinity, n = -Infinity;
  for (const p of pts) {
    if (p[0] < w) w = p[0];
    if (p[0] > e) e = p[0];
    if (p[1] < s) s = p[1];
    if (p[1] > n) n = p[1];
  }
  return [(w + e) / 2, (s + n) / 2];
}

/** The common height of every vertex, or null when they differ by more than LEVEL_TOLERANCE_M. */
function levelOf(rings: Coord[][], h: (p: Coord) => number): number | null {
  const h0 = h(rings[0][0]);
  for (const r of rings) for (const c of r) if (Math.abs(h(c) - h0) > LEVEL_TOLERANCE_M) return null;
  return h0;
}

/** Without a closing duplicate (ground polylines close themselves with `loop`). */
function openRing(ring: Coord[]): Coord[] {
  const a = ring[0], b = ring[ring.length - 1];
  return ring.length > 1 && a[0] === b[0] && a[1] === b[1] && a[2] === b[2] ? ring.slice(0, -1) : ring;
}

/** Billboards have no allowPicking: without a pick pass a click on a point stays a click on the bare globe. */
function skipPickPass(c: Cesium.BillboardCollection) {
  const p = c as unknown as { update(fs: { passes: { pick: boolean } }): void };
  const update = p.update.bind(p);
  p.update = (fs) => { if (!fs.passes.pick) update(fs); };
}

/** A geometry Cesium's worker rejects makes `update` throw on every frame, which stops the whole render
 *  loop: such a primitive is left alone instead. */
function guard<T extends object>(prim: T): T {
  const p = prim as unknown as { update(fs: unknown): void };
  const update = p.update.bind(p);
  let failed = false;
  p.update = (fs) => {
    if (failed) return;
    try {
      update(fs);
    } catch (e) {
      failed = true;
      console.warn('[map-layers] a 3D primitive could not be built:', e);
    }
  };
  return prim;
}

export function createCustomLayers3d(viewer: Cesium.Viewer, host: CustomLayers3dHost): CustomLayers3d {
  const scene = viewer.scene;
  // Without them 'ground' shapes stand on one terrain sample each, like 'agl' 0.
  const groundOk = Cesium.GroundPrimitive.isSupported(scene) && Cesium.GroundPrimitive.supportsMaterials(scene)
    && Cesium.GroundPolylinePrimitive.isSupported(scene);
  const farPoints = new Cesium.DistanceDisplayCondition(0, POINT_FAR_M);

  const built = new Map<string, Built>();
  /** Layer id → the build running (or failed) for that content; a newer token supersedes it. */
  const started = new Map<string, { rev: number; token: number }>();
  let tokens = 0;
  let list: LayerInfo[] = [];
  /** The Airspace Manager's master switch: off, no layer is drawn (its panel is the only place to switch one). */
  let managerOn = false;
  let destroyed = false;

  const clampsToGround = (alt: AltRef) => alt === 'ground' && groundOk;

  function needsGround(sh: LayerShape): boolean {
    const g = sh.geom;
    if (g.type === 'point' || clampsToGround(sh.alt)) return false;
    if (sh.alt !== 'msl') return true;
    return sh.extrude && !(g.type === 'area' && sh.plan === 'noArea');
  }

  /** Ellipsoid height of a vertex; `base` is the terrain under the shape. */
  function heightOf(alt: AltRef, base: number, geoid: number): (p: Coord) => number {
    if (alt === 'msl') return (p) => p[2] + geoid;
    if (alt === 'agl') return (p) => base + p[2];
    return () => base;
  }

  function isCurrent(id: string, token: number): boolean {
    const s = started.get(id);
    const now = list.find((l) => l.id === id);
    return !destroyed && managerOn && s?.token === token && !!now && now.rev === s.rev && now.d3 && !now.error && !built.has(id);
  }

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

  /** One terrain height per shape that needs one, at its bounding-box centre; 0 (the ellipsoid) otherwise. */
  async function groundHeights(data: LayerShapes): Promise<{ heights: Float64Array; usesGround: boolean }> {
    const heights = new Float64Array(data.shapes.length);
    const idx: number[] = [];
    const cartos: Cesium.Cartographic[] = [];
    data.shapes.forEach((sh, i) => {
      if (!needsGround(sh)) return;
      const [lon, lat] = centreOf(sh.geom.type === 'area' ? sh.geom.outer : sh.geom.type === 'line' ? sh.geom.pts : [sh.geom.pos]);
      idx.push(i);
      cartos.push(Cesium.Cartographic.fromDegrees(lon, lat));
    });
    if (cartos.length === 0) return { heights, usesGround: false };
    const tp = scene.terrainProvider;
    if (tp && !(tp instanceof Cesium.EllipsoidTerrainProvider)) {
      try {
        const sampled = await Cesium.sampleTerrainMostDetailed(tp, cartos);
        sampled.forEach((c, k) => { if (isFinite(c.height)) heights[idx[k]] = c.height; });
      } catch (e) {
        console.warn('[map-layers] 3D terrain sample failed:', e);
      }
    }
    return { heights, usesGround: true };
  }

  function partsOf(parts: Map<number, GroupParts>, key: number): GroupParts {
    let p = parts.get(key);
    if (!p) {
      p = { faces: [], lines: [], groundFaces: [], groundLines: [], points: [] };
      parts.set(key, p);
    }
    return p;
  }

  function addArea(p: GroupParts, sh: LayerShape, st: ShapeStyle, base: number, geoid: number) {
    if (sh.geom.type !== 'area' || sh.geom.outer.length < 3) return;
    const { outer, holes } = sh.geom;
    const fill = st.fillOn ? fillColor(st) : null;
    const line = st.outlineOn ? lineColor(st) : null;
    const width = lineWidth(st);
    const wall = sh.plan === 'noArea';
    if (clampsToGround(sh.alt)) {
      const flat = (r: Coord[]) => r.map((c) => Cesium.Cartesian3.fromDegrees(c[0], c[1]));
      if (fill && !wall) {
        const hierarchy = new Cesium.PolygonHierarchy(flat(outer), holes.map((h) => new Cesium.PolygonHierarchy(flat(h))));
        p.groundFaces.push(instance(new Cesium.PolygonGeometry({ polygonHierarchy: hierarchy }), fill));
      }
      if (line) {
        for (const r of [outer, ...holes]) {
          p.groundLines.push(instance(new Cesium.GroundPolylineGeometry({ positions: flat(openRing(r)), width, loop: true }), line));
        }
      }
      return;
    }
    const h = heightOf(sh.alt, base, geoid);
    const at = (r: Coord[]) => r.map((c) => Cesium.Cartesian3.fromDegrees(c[0], c[1], h(c)));
    if (fill) {
      const tree = (pos: (r: Coord[]) => Cesium.Cartesian3[]) =>
        new Cesium.PolygonHierarchy(pos(outer), holes.map((r) => new Cesium.PolygonHierarchy(pos(r))));
      const extrudedHeight = sh.extrude ? base : undefined;
      const level = wall ? null : levelOf([outer, ...holes], h);
      let geometry: Cesium.CoplanarPolygonGeometry | Cesium.PolygonGeometry;
      if (wall) {
        // A vertical face has no plan view to triangulate in: PolygonGeometry drops it.
        geometry = new Cesium.CoplanarPolygonGeometry({ polygonHierarchy: tree(at), vertexFormat: FACE_VF });
      } else if (level !== null) {
        // Per-position heights skip the subdivision: a wide face would cut straight through the earth's curve.
        const flat = (r: Coord[]) => r.map((c) => Cesium.Cartesian3.fromDegrees(c[0], c[1]));
        geometry = new Cesium.PolygonGeometry({
          polygonHierarchy: tree(flat), height: level, extrudedHeight, closeBottom: !sh.extrude, vertexFormat: FACE_VF,
        });
      } else {
        geometry = new Cesium.PolygonGeometry({
          polygonHierarchy: tree(at), perPositionHeight: true, extrudedHeight, closeBottom: !sh.extrude, vertexFormat: FACE_VF,
        });
      }
      p.faces.push(instance(geometry, fill));
    }
    // A filled wall's edges are the floor and ceiling rings; outlining every wall quad draws a cage.
    if (line && !(wall && fill)) {
      for (const r of [outer, ...holes]) {
        const ring = openRing(r);
        p.lines.push(instance(new Cesium.PolylineGeometry({
          positions: at([...ring, ring[0]]), width, vertexFormat: LINE_VF, arcType: Cesium.ArcType.GEODESIC,
        }), line));
      }
    }
  }

  function addLine(p: GroupParts, sh: LayerShape, st: ShapeStyle, base: number, geoid: number) {
    if (sh.geom.type !== 'line' || sh.geom.pts.length < 2) return;
    const pts = sh.geom.pts;
    const line = lineColor(st);
    const width = lineWidth(st);
    if (clampsToGround(sh.alt)) {
      if (line) {
        const positions = pts.map((c) => Cesium.Cartesian3.fromDegrees(c[0], c[1]));
        p.groundLines.push(instance(new Cesium.GroundPolylineGeometry({ positions, width }), line));
      }
      return;
    }
    const h = heightOf(sh.alt, base, geoid);
    if (line) {
      const positions = pts.map((c) => Cesium.Cartesian3.fromDegrees(c[0], c[1], h(c)));
      p.lines.push(instance(new Cesium.PolylineGeometry({ positions, width, vertexFormat: LINE_VF, arcType: Cesium.ArcType.GEODESIC }), line));
    }
    const fill = sh.extrude && st.fillOn ? fillColor(st) : null;
    if (fill) {
      p.faces.push(instance(new Cesium.WallGeometry({
        positions: pts.map((c) => Cesium.Cartesian3.fromDegrees(c[0], c[1])),
        maximumHeights: pts.map(h), minimumHeights: pts.map(() => base), vertexFormat: FACE_VF,
      }), fill));
    }
  }

  function addPoint(p: GroupParts, sh: LayerShape, st: ShapeStyle, icons: Map<number, string>, geoid: number, many: boolean) {
    if (sh.geom.type !== 'point') return;
    const [lon, lat, alt] = sh.geom.pos;
    const url = st.icon != null && !st.iconHidden ? icons.get(st.icon) : undefined;
    const px = url ? Math.round(clamp(ICON_PX * st.iconScale, ICON_MIN_PX, ICON_MAX_PX)) : Math.ceil(DOT_RADIUS * 2 + 2);
    const ref = sh.alt === 'ground' ? Cesium.HeightReference.CLAMP_TO_GROUND
      : sh.alt === 'agl' ? Cesium.HeightReference.RELATIVE_TO_GROUND : Cesium.HeightReference.NONE;
    const height = sh.alt === 'ground' ? 0 : sh.alt === 'agl' ? alt : alt + geoid;
    p.points.push({
      position: Cesium.Cartesian3.fromDegrees(lon, lat, height),
      image: url ?? dotImage(css(st.iconColor ?? st.line ?? NEUTRAL)),
      width: px, height: px,
      heightReference: ref,
      distanceDisplayCondition: many ? farPoints : undefined,
      disableDepthTestDistance: POINT_NO_DEPTH_M,
    });
  }

  /** Geometry descriptions per group, in chunks; null once the build is superseded. */
  async function construct(
    id: string, token: number, data: LayerShapes, icons: Map<number, string>, geoid: number, ground: Float64Array,
  ): Promise<Map<number, GroupParts> | null> {
    const parts = new Map<number, GroupParts>();
    const many = data.shapes.filter((s) => s.geom.type === 'point').length > MANY_POINTS;
    for (let i = 0; i < data.shapes.length; i++) {
      if (i > 0 && i % CHUNK === 0) {
        await yieldTask();
        if (!isCurrent(id, token)) return null;
      }
      const sh = data.shapes[i];
      const st = data.styles[sh.style] ?? data.styles[0];
      if (!st) continue;
      const p = partsOf(parts, sh.group ?? -1);
      if (sh.geom.type === 'area') addArea(p, sh, st, ground[i], geoid);
      else if (sh.geom.type === 'line') addLine(p, sh, st, ground[i], geoid);
      else addPoint(p, sh, st, icons, geoid, many);
    }
    return parts;
  }

  function assemble(info: LayerInfo, parts: Map<number, GroupParts>, geoid: number | null, usesGround: boolean): Built {
    const root = new Cesium.PrimitiveCollection();
    const groundRoot = new Cesium.PrimitiveCollection();
    const groups = new Map<number, GroupPrims>();
    // Picking off throughout: a click on a shape counts as one on the bare globe.
    for (const [key, p] of parts) {
      const main = new Cesium.PrimitiveCollection();
      const ground = new Cesium.PrimitiveCollection();
      if (p.faces.length) {
        main.add(guard(new Cesium.Primitive({
          geometryInstances: p.faces,
          appearance: new Cesium.PerInstanceColorAppearance({ translucent: true, closed: false }),
          allowPicking: false,
        })));
      }
      if (p.lines.length) {
        main.add(guard(new Cesium.Primitive({
          geometryInstances: p.lines,
          appearance: new Cesium.PolylineColorAppearance({ translucent: true }),
          allowPicking: false,
        })));
      }
      if (p.points.length) {
        const billboards = new Cesium.BillboardCollection({ scene });
        skipPickPass(billboards);
        for (const o of p.points) billboards.add(o);
        main.add(billboards);
      }
      if (p.groundFaces.length) {
        ground.add(guard(new Cesium.GroundPrimitive({
          geometryInstances: p.groundFaces, allowPicking: false, classificationType: Cesium.ClassificationType.TERRAIN,
        })));
      }
      if (p.groundLines.length) {
        ground.add(guard(new Cesium.GroundPolylinePrimitive({
          geometryInstances: p.groundLines, appearance: new Cesium.PolylineColorAppearance(),
          allowPicking: false, classificationType: Cesium.ClassificationType.TERRAIN,
        })));
      }
      root.add(main);
      groundRoot.add(ground);
      groups.set(key, { main, ground });
    }
    return { rev: info.rev, root, groundRoot, groups, geoid, usesGround };
  }

  function applySwitches(b: Built, info: LayerInfo) {
    for (const [key, g] of b.groups) {
      const on = key < 0 || (info.groups[key]?.d3 ?? true);
      g.main.show = on;
      g.ground.show = on;
    }
  }

  function drop(id: string, b: Built) {
    built.delete(id);
    scene.primitives.remove(b.root); // destroys the collection and everything in it
    scene.groundPrimitives.remove(b.groundRoot);
  }

  async function build(info: LayerInfo) {
    const token = ++tokens;
    started.set(info.id, { rev: info.rev, token });
    const forget = () => { if (started.get(info.id)?.token === token) started.delete(info.id); };
    try {
      const data = await loadLayerShapes(info.id, '3d');
      const icons = await iconUrls(info.id, data);
      if (!isCurrent(info.id, token)) { forget(); return; }
      let geoid: number | null = null;
      if (data.shapes.some((s) => s.alt === 'msl')) {
        const cam = viewer.camera.positionCartographic;
        await host.ensureGeoid(Cesium.Math.toDegrees(cam.latitude), Cesium.Math.toDegrees(cam.longitude));
        geoid = host.geoidOffset();
        if (!isCurrent(info.id, token)) { forget(); return; }
      }
      const { heights, usesGround } = await groundHeights(data);
      if (groundOk && data.shapes.some((s) => s.alt === 'ground' && s.geom.type !== 'point')) {
        await Cesium.GroundPrimitive.initializeTerrainHeights();
      }
      if (!isCurrent(info.id, token)) { forget(); return; }
      const parts = await construct(info.id, token, data, icons, geoid ?? 0, heights);
      const now = list.find((l) => l.id === info.id);
      if (!parts || !now || !isCurrent(info.id, token)) { forget(); return; }
      const b = assemble(now, parts, geoid, usesGround);
      started.delete(info.id);
      built.set(info.id, b);
      applySwitches(b, now);
      scene.primitives.add(b.root);
      scene.groundPrimitives.add(b.groundRoot);
      scene.requestRender();
      // The offset may have been replaced while this build ran, and checkGeoid only walks what is built.
      if (geoid !== null && Math.abs(geoid - host.geoidOffset()) > GEOID_TOLERANCE_M) checkGeoid();
    } catch (e) {
      // Stays marked as started: the same content is asked for again only after a switch-off or a change.
      console.warn(`[map-layers] 3D build of ${info.id} failed:`, e);
    }
  }

  function sync() {
    if (destroyed) return;
    const want = new Map(list.filter((l) => managerOn && l.d3 && !l.error).map((l) => [l.id, l]));
    for (const [id, b] of built) {
      const l = want.get(id);
      if (!l || l.rev !== b.rev) drop(id, b);
    }
    for (const [id, s] of [...started]) {
      if (want.get(id)?.rev !== s.rev) started.delete(id);
    }
    for (const l of want.values()) {
      const b = built.get(l.id);
      if (b) applySwitches(b, l);
      else if (!started.has(l.id)) void build(l);
    }
    scene.requestRender();
  }

  /** Called when the scene's offset is replaced, and on every camera stop: an offset that became known after a
   *  source switch replaces none and arrives only here. */
  function checkGeoid() {
    const g = host.geoidOffset();
    let stale = false;
    for (const [id, b] of built) {
      if (b.geoid === null || Math.abs(b.geoid - g) <= GEOID_TOLERANCE_M) continue;
      console.log(`[map-layers] 3D layer ${id}: geoid offset ${b.geoid.toFixed(1)} -> ${g.toFixed(1)} m, rebuilding`);
      drop(id, b);
      stale = true;
    }
    if (stale) sync();
  }

  // Raised inside the provider setter, also with no provider while a new one loads. A billboard collection
  // destroyed in that dispatch still gets its own listener called and throws, which aborts the terrain switch.
  function onTerrainChanged() {
    if (!scene.terrainProvider) return;
    queueMicrotask(() => {
      if (destroyed) return;
      // MSL shapes too, unless the ellipsoid came: a world terrain's offset becomes known later and replaces none.
      const flat = scene.terrainProvider instanceof Cesium.EllipsoidTerrainProvider;
      for (const [id, b] of built) if (b.usesGround || (b.geoid !== null && !flat)) drop(id, b);
      started.clear(); // builds in flight sampled an earlier terrain or none
      sync();
    });
  }

  const offMove = viewer.camera.moveEnd.addEventListener(checkGeoid);
  const offTerrain = scene.terrainProviderChanged.addEventListener(onTerrainChanged);
  const unsubSettings = settings.subscribe((s) => {
    if (s.airspace.enabled === managerOn) return;
    managerOn = s.airspace.enabled;
    sync();
  });
  const unsub = mapLayers.subscribe((l) => {
    list = l;
    sync();
  });

  return {
    geoidChanged: checkGeoid,
    destroy() {
      destroyed = true;
      unsub();
      unsubSettings();
      offMove();
      offTerrain();
      if (!viewer.isDestroyed()) {
        for (const [id, b] of built) drop(id, b);
        scene.requestRender();
      }
      built.clear();
      started.clear();
    },
  };
}
