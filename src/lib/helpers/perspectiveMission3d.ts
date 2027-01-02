// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2027 Marc Hoffmann (b14ckyy)

// The mission in perspective for a Cesium view through the aircraft camera: world-size teardrops and leg ribbons
// that fade towards the camera. Plain Cesium, no Svelte or stores (Dev-Docs active/VIDEO_AUGMENTED.md).

import * as Cesium from 'cesium';
import { teardropNumberSpec } from './missionIconPrimitives';

export interface PerspectiveWaypoint {
  position: Cesium.Cartesian3;
  num: number;
}

export interface PerspectiveMission {
  /** Replaces the drawn mission; an empty list clears it. The same numbers in the same order only move. */
  set(points: PerspectiveWaypoint[]): void;
  /** Sizes and fades for the current camera; call after every camera move. */
  update(camera: Cesium.Camera): void;
  destroy(): void;
}

const TEARDROP_HEIGHT_M = 30;
const DOT_PX = 6;
/** Teardrop height on screen from which its own number is legible and the label goes. */
const LABEL_HIDE_PX = 36;
/** Share of the picture height above which a teardrop fades. */
const FADE_SHARE = 0.1;
const MIN_ALPHA = 0.25;
const RIBBON_HALF_WIDTH_M = 2.5;
const LEG_FADE_M = 200;
const FLOOR_WIDTH_PX = 1.5;
/** The teardrop can fill the picture: raster it well above its 2D size. */
const TEARDROP_RASTER = 4;

const ORANGE_CSS = '#ffa500';
const ORANGE = Cesium.Color.fromCssColorString(ORANGE_CSS);
const TEARDROP_COLOR = { fill: ORANGE_CSS, stroke: '#8a5200' };

// Alpha by the eye distance of the fragment: eye depth from gl_FragCoord.w (perspective w = −z_eye), x / y from
// the symmetric frustum. Works for triangles and Cesium's screen-space polylines alike.
const FADE_SOURCE = `
czm_material czm_getMaterial(czm_materialInput materialInput) {
  czm_material m = czm_getDefaultMaterial(materialInput);
  float depth = 1.0 / gl_FragCoord.w;
  vec2 ndc = (gl_FragCoord.xy - czm_viewport.xy) / czm_viewport.zw * 2.0 - 1.0;
  vec2 tanHalf = vec2(czm_frustumPlanes.w, czm_frustumPlanes.x) / czm_currentFrustum.x;
  float dist = length(vec3(ndc * tanHalf * depth, depth));
  m.diffuse = fadeColor.rgb;
  m.alpha = fadeColor.a * mix(minAlpha, 1.0, clamp(dist / fadeDistance, 0.0, 1.0));
  return m;
}`;

function fadeMaterial(): Cesium.Material {
  return new Cesium.Material({
    translucent: true,
    fabric: {
      // A fixed type: without one every material lands in Cesium's material cache under its own id.
      type: 'KiteEyeFade',
      uniforms: { fadeColor: ORANGE, fadeDistance: LEG_FADE_M, minAlpha: MIN_ALPHA },
      source: FADE_SOURCE,
    },
  });
}

const imageCache = new Map<number, string>();
function teardropImage(num: number): string {
  let uri = imageCache.get(num);
  if (!uri) {
    const spec = teardropNumberSpec(num, TEARDROP_COLOR);
    const svg = spec.svg.replace(
      `width="${spec.width}" height="${spec.height}"`,
      `width="${spec.width * TEARDROP_RASTER}" height="${spec.height * TEARDROP_RASTER}"`,
    );
    uri = 'data:image/svg+xml,' + encodeURIComponent(svg);
    imageCache.set(num, uri);
  }
  return uri;
}
const TEARDROP_ASPECT = (() => {
  const s = teardropNumberSpec(0, TEARDROP_COLOR);
  return s.width / s.height;
})();

/** One flat quad per leg, horizontal across the leg and following its slope. */
function ribbonGeometry(pts: Cesium.Cartesian3[]): Cesium.Geometry | null {
  const pos: number[] = [];
  const nor: number[] = [];
  const idx: number[] = [];
  const d = new Cesium.Cartesian3(), mid = new Cesium.Cartesian3(), up = new Cesium.Cartesian3();
  const side = new Cesium.Cartesian3(), n = new Cesium.Cartesian3();
  for (let i = 0; i + 1 < pts.length; i++) {
    const a = pts[i], b = pts[i + 1];
    Cesium.Cartesian3.subtract(b, a, d);
    Cesium.Cartesian3.midpoint(a, b, mid);
    Cesium.Ellipsoid.WGS84.geodeticSurfaceNormal(mid, up);
    Cesium.Cartesian3.cross(d, up, side);
    const len = Cesium.Cartesian3.magnitude(side);
    // A vertical leg has no horizontal across-direction: its floor line alone.
    if (len < 1e-3) continue;
    Cesium.Cartesian3.multiplyByScalar(side, RIBBON_HALF_WIDTH_M / len, side);
    Cesium.Cartesian3.normalize(Cesium.Cartesian3.cross(side, d, n), n);
    const base = pos.length / 3;
    for (const [p, s] of [[a, 1], [a, -1], [b, 1], [b, -1]] as const) {
      pos.push(p.x + s * side.x, p.y + s * side.y, p.z + s * side.z);
      nor.push(n.x, n.y, n.z);
    }
    idx.push(base, base + 1, base + 2, base + 1, base + 3, base + 2);
  }
  if (!idx.length) return null;
  const attributes = new Cesium.GeometryAttributes();
  attributes.position = new Cesium.GeometryAttribute({
    componentDatatype: Cesium.ComponentDatatype.DOUBLE,
    componentsPerAttribute: 3,
    values: new Float64Array(pos),
  });
  attributes.normal = new Cesium.GeometryAttribute({
    componentDatatype: Cesium.ComponentDatatype.FLOAT,
    componentsPerAttribute: 3,
    values: new Float32Array(nor),
  });
  return new Cesium.Geometry({
    attributes,
    indices: pos.length / 3 > 65535 ? new Uint32Array(idx) : new Uint16Array(idx),
    primitiveType: Cesium.PrimitiveType.TRIANGLES,
    boundingSphere: Cesium.BoundingSphere.fromVertices(pos),
  });
}

interface Marker {
  position: Cesium.Cartesian3;
  num: number;
  teardrop: Cesium.Billboard;
  dot: Cesium.PointPrimitive;
  label: Cesium.Label;
}

export function createPerspectiveMission(viewer: Cesium.Viewer): PerspectiveMission {
  const scene = viewer.scene;
  const root = scene.primitives.add(new Cesium.PrimitiveCollection()) as Cesium.PrimitiveCollection;
  const legs = root.add(new Cesium.PrimitiveCollection()) as Cesium.PrimitiveCollection;
  const billboards = root.add(new Cesium.BillboardCollection({ scene })) as Cesium.BillboardCollection;
  const dots = root.add(new Cesium.PointPrimitiveCollection()) as Cesium.PointPrimitiveCollection;
  const labels = root.add(new Cesium.LabelCollection({ scene })) as Cesium.LabelCollection;
  let markers: Marker[] = [];
  let settleTimer: ReturnType<typeof setTimeout> | undefined;
  const scratchV = new Cesium.Cartesian3();
  const scratchC = new Cesium.Color();
  const scratchO = new Cesium.Cartesian2();

  // The teardrop images load after the frame that added them, and nothing renders on its own in request mode.
  function settle(tries: number) {
    clearTimeout(settleTimer);
    if (scene.isDestroyed()) return;
    scene.requestRender();
    if (tries > 0) settleTimer = setTimeout(() => settle(tries - 1), 150);
  }

  // A re-added teardrop is missing for the frames its image takes to load: the same list only moves.
  function set(points: PerspectiveWaypoint[]) {
    if (points.length === markers.length && points.every((p, i) => p.num === markers[i].num)) {
      let moved = false;
      points.forEach((p, i) => {
        const m = markers[i];
        if (Cesium.Cartesian3.equals(m.position, p.position)) return;
        moved = true;
        m.position = p.position;
        m.teardrop.position = p.position;
        m.dot.position = p.position;
        m.label.position = p.position;
      });
      if (moved) buildLegs(points.map((p) => p.position));
      update(viewer.camera);
      return;
    }
    billboards.removeAll();
    dots.removeAll();
    labels.removeAll();
    markers = [];
    for (const p of points) {
      markers.push({
        position: p.position,
        num: p.num,
        teardrop: billboards.add({
          position: p.position,
          image: teardropImage(p.num),
          sizeInMeters: true,
          width: TEARDROP_HEIGHT_M * TEARDROP_ASPECT,
          height: TEARDROP_HEIGHT_M,
          verticalOrigin: Cesium.VerticalOrigin.BOTTOM,
          horizontalOrigin: Cesium.HorizontalOrigin.CENTER,
        }),
        dot: dots.add({
          position: p.position,
          pixelSize: DOT_PX,
          color: ORANGE,
          outlineColor: Cesium.Color.BLACK,
          outlineWidth: 1.5,
        }),
        label: labels.add({
          position: p.position,
          text: String(p.num),
          font: '600 13px "Segoe UI", sans-serif',
          fillColor: Cesium.Color.WHITE,
          outlineColor: Cesium.Color.BLACK,
          outlineWidth: 3,
          style: Cesium.LabelStyle.FILL_AND_OUTLINE,
          verticalOrigin: Cesium.VerticalOrigin.BOTTOM,
          horizontalOrigin: Cesium.HorizontalOrigin.CENTER,
          pixelOffset: new Cesium.Cartesian2(0, -(DOT_PX / 2 + 4)),
        }),
      });
    }
    buildLegs(points.map((p) => p.position));
    update(viewer.camera);
    settle(6);
  }

  function buildLegs(carts: Cesium.Cartesian3[]) {
    legs.removeAll();
    if (carts.length >= 2) {
      const ribbon = ribbonGeometry(carts);
      if (ribbon) {
        legs.add(new Cesium.Primitive({
          geometryInstances: new Cesium.GeometryInstance({ geometry: ribbon }),
          appearance: new Cesium.MaterialAppearance({
            material: fadeMaterial(),
            materialSupport: Cesium.MaterialAppearance.MaterialSupport.BASIC,
            flat: true,
            faceForward: true,
            translucent: true,
            closed: false,
          }),
          asynchronous: false,
          compressVertices: false,
        }));
      }
      legs.add(new Cesium.Primitive({
        geometryInstances: new Cesium.GeometryInstance({
          geometry: new Cesium.PolylineGeometry({
            positions: carts,
            width: FLOOR_WIDTH_PX,
            arcType: Cesium.ArcType.NONE,
            vertexFormat: Cesium.PolylineMaterialAppearance.VERTEX_FORMAT,
          }),
        }),
        appearance: new Cesium.PolylineMaterialAppearance({ material: fadeMaterial(), translucent: true }),
        asynchronous: false,
      }));
    }
  }

  // Size on screen by the eye depth (what a billboard in metres is scaled by), not the straight distance.
  function update(camera: Cesium.Camera) {
    const f = camera.frustum;
    if (!(f instanceof Cesium.PerspectiveFrustum) || !markers.length) return;
    const fovy = f.fovy;
    const canvasH = scene.canvas.clientHeight;
    if (fovy === undefined || !Number.isFinite(fovy) || canvasH <= 0) return;
    const span = 2 * Math.tan(fovy / 2);
    const fadeDepth = TEARDROP_HEIGHT_M / (FADE_SHARE * span);
    for (const m of markers) {
      const depth = Cesium.Cartesian3.dot(Cesium.Cartesian3.subtract(m.position, camera.positionWC, scratchV), camera.directionWC);
      const px = depth > 0 ? (TEARDROP_HEIGHT_M / (depth * span)) * canvasH : Infinity;
      const alpha = MIN_ALPHA + (1 - MIN_ALPHA) * Math.min(1, Math.max(0, depth / fadeDepth));
      m.teardrop.color = Cesium.Color.fromAlpha(Cesium.Color.WHITE, alpha, scratchC);
      m.dot.show = px <= DOT_PX;
      m.label.show = px < LABEL_HIDE_PX;
      if (m.label.show) m.label.pixelOffset = Cesium.Cartesian2.fromElements(0, -(Math.max(DOT_PX / 2, px) + 4), scratchO);
    }
  }

  function destroy() {
    clearTimeout(settleTimer);
    markers = [];
    if (!scene.isDestroyed() && !root.isDestroyed()) scene.primitives.remove(root);
  }

  return { set, update, destroy };
}
