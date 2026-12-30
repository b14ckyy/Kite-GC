// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// Drawn heights during the 2D ⇄ 3D switch: everything at an absolute height sinks onto the flattened terrain's
// plane and grows back with it (one matrix, `heightSquashMatrix`). Every `getValue` of a `SwitchPosition` gets the
// lowered value meanwhile; code that needs the real position reads `rawPosition`.

import * as Cesium from 'cesium';
import { heightSquashMatrix } from '$lib/helpers/mapViewMatch';

type Squashable = Cesium.Primitive | Cesium.PolylineCollection;

const state = {
  active: false,
  growth: 1,
  p0: new Cesium.Cartesian3(),
  up: new Cesium.Cartesian3(),
  matrix: Cesium.Matrix4.clone(Cesium.Matrix4.IDENTITY),
};
let scene: Cesium.Scene | null = null;
let offPreRender: Cesium.Event.RemoveCallback | null = null;
const touched = new Set<Squashable>();

/** Entity position the switch lowers while it runs: billboards, labels, points and models only, never on an
 *  entity with geometry (a static geometry would bake the lowered value). Models need
 *  `enableVerticalExaggeration: false`, or Cesium lowers them a second time. */
export class SwitchPosition extends Cesium.ConstantPositionProperty {
  override getValueInReferenceFrame(time: Cesium.JulianDate, referenceFrame: Cesium.ReferenceFrame, result?: Cesium.Cartesian3): Cesium.Cartesian3 {
    const v = super.getValueInReferenceFrame(time, referenceFrame, result);
    if (!state.active || !v || referenceFrame !== Cesium.ReferenceFrame.FIXED) return v;
    return Cesium.Matrix4.multiplyByPoint(state.matrix, v, v);
  }

  raw(time: Cesium.JulianDate | undefined): Cesium.Cartesian3 | undefined {
    return super.getValueInReferenceFrame(time ?? Cesium.JulianDate.now(), Cesium.ReferenceFrame.FIXED);
  }
}

/** An entity's position as the app knows it; a line drawn from it is lowered by its own collection. */
export function rawPosition(entity: Cesium.Entity | undefined, time: Cesium.JulianDate | undefined): Cesium.Cartesian3 | undefined {
  const p = entity?.position;
  return p instanceof SwitchPosition ? p.raw(time) : p?.getValue(time);
}

function updateMatrix() {
  const { p0, up } = state;
  Cesium.Matrix4.fromArray(heightSquashMatrix([p0.x, p0.y, p0.z], [up.x, up.y, up.z], state.growth), 0, state.matrix);
}

/** Starts (or re-plants) the squash on the plane through `pivot` normal to its up; the growth is kept. */
export function beginHeightSquash(s: Cesium.Scene, pivot: Cesium.Cartesian3) {
  if (scene !== s) {
    endHeightSquash();
    scene = s;
    offPreRender = s.preRender.addEventListener(squashPrimitives);
  }
  Cesium.Cartesian3.clone(pivot, state.p0);
  Cesium.Ellipsoid.WGS84.geodeticSurfaceNormal(pivot, state.up);
  state.active = true;
  updateMatrix();
}

/** The terrain growth (0 flat, 1 real); takes effect in the next frame together with the terrain's own. */
export function setHeightSquash(growth: number) {
  if (!state.active) return;
  state.growth = growth;
  updateMatrix();
}

/** Where a point at its real position is drawn under the running squash (a copy of it when none runs). */
export function squashedPoint(p: Cesium.Cartesian3, result = new Cesium.Cartesian3()): Cesium.Cartesian3 {
  return state.active ? Cesium.Matrix4.multiplyByPoint(state.matrix, p, result) : Cesium.Cartesian3.clone(p, result);
}

/** Every drawn height back to the real one; safe to call when no squash runs. */
export function endHeightSquash() {
  state.active = false;
  state.growth = 1;
  Cesium.Matrix4.clone(Cesium.Matrix4.IDENTITY, state.matrix);
  offPreRender?.();
  offPreRender = null;
  for (const p of touched) if (!p.isDestroyed()) Cesium.Matrix4.clone(Cesium.Matrix4.IDENTITY, p.modelMatrix);
  touched.clear();
  if (scene && !scene.isDestroyed()) scene.requestRender();
  scene = null;
}

// preRender: after the entity batches were updated, before any primitive draws, so a batch shown this frame is
// lowered in it. An unready asynchronous Primitive is left alone: its worker result would overwrite the matrix.
function squashPrimitives() {
  if (scene && state.active) walk(scene.primitives);
}

function walk(c: Cesium.PrimitiveCollection) {
  for (let i = 0; i < c.length; i++) {
    const p: unknown = c.get(i);
    if (p instanceof Cesium.PrimitiveCollection) walk(p);
    else if (p instanceof Cesium.PolylineCollection || (p instanceof Cesium.Primitive && (p.ready || !p.asynchronous))) squash(p);
  }
}

function squash(p: Squashable) {
  if (!touched.has(p)) {
    if (!Cesium.Matrix4.equals(p.modelMatrix, Cesium.Matrix4.IDENTITY)) return; // a local frame of its own
    touched.add(p);
  }
  Cesium.Matrix4.clone(state.matrix, p.modelMatrix);
}
