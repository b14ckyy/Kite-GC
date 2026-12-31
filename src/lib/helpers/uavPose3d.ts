// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// Attitude → Cesium orientation and the camera key light for the UAV models, as the 3D map uses them (Map3D keeps
// its own copy of both).

import * as Cesium from 'cesium';

// Explicit body axes in local ENU (permuting HPR slots breaks at high bank). INAV pitch − = nose up, roll + = right
// wing down. Model frame after glTF Y-up → Z-up: nose = +X, up = +Z, left = +Y.
const PITCH_SIGN = -1;
const ROLL_SIGN = 1;

export function uavOrientation(position: Cesium.Cartesian3, headingDeg: number, pitchDeg: number, rollDeg: number): Cesium.Quaternion {
  const h = Cesium.Math.toRadians(headingDeg);
  const th = Cesium.Math.toRadians(PITCH_SIGN * pitchDeg);
  const ph = Cesium.Math.toRadians(ROLL_SIGN * rollDeg);
  const ch = Math.cos(h), sh = Math.sin(h), ct = Math.cos(th), st = Math.sin(th), cp = Math.cos(ph), sp = Math.sin(ph);
  const enu = Cesium.Transforms.eastNorthUpToFixedFrame(position);
  const c = new Cesium.Cartesian4();
  const E = Cesium.Matrix4.getColumn(enu, 0, c); const ex = E.x, ey = E.y, ez = E.z;
  const N = Cesium.Matrix4.getColumn(enu, 1, c); const nx = N.x, ny = N.y, nz = N.z;
  const U = Cesium.Matrix4.getColumn(enu, 2, c); const ux = U.x, uy = U.y, uz = U.z;
  const comb = (a: number, b: number, d: number) => new Cesium.Cartesian3(a * ex + b * nx + d * ux, a * ey + b * ny + d * uy, a * ez + b * nz + d * uz);
  const nose = comb(ct * sh, ct * ch, st);
  const right = comb(cp * ch + sp * st * sh, -cp * sh + sp * st * ch, -sp * ct);
  const up = comb(sp * ch - cp * st * sh, -sp * sh - cp * st * ch, cp * ct);
  const left = Cesium.Cartesian3.negate(right, new Cesium.Cartesian3());
  const m = new Cesium.Matrix3(nose.x, left.x, up.x, nose.y, left.y, up.y, nose.z, left.z, up.z);
  return Cesium.Quaternion.fromRotationMatrix(m, new Cesium.Quaternion());
}

const KEY_LIGHT_DOWN = 0.7;
const KEY_LIGHT_SIDE = 0.4;
/** Share of its colour a face turned fully away from the key light keeps. */
const KEY_LIGHT_AMBIENT = 0.3;

/** A camera key light (above-left of the view axis) instead of the sun, in eye space. */
export function modelKeyLightShader(): Cesium.CustomShader {
  const len = Math.hypot(KEY_LIGHT_SIDE, KEY_LIGHT_DOWN, 1);
  const g = (n: number) => n.toFixed(4);
  const toLight = `vec3(${g(-KEY_LIGHT_SIDE / len)}, ${g(KEY_LIGHT_DOWN / len)}, ${g(1 / len)})`;
  return new Cesium.CustomShader({
    lightingModel: Cesium.LightingModel.UNLIT,
    fragmentShaderText: `
      void fragmentMain(FragmentInput fsInput, inout czm_modelMaterial material) {
        float lit = max(dot(normalize(fsInput.attributes.normalEC), ${toLight}), 0.0);
        material.diffuse *= ${g(KEY_LIGHT_AMBIENT)} + ${g(1 - KEY_LIGHT_AMBIENT)} * lit;
      }
    `,
  });
}
