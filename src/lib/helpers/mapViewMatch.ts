// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// Pure math of the seamless 2D ⇄ 3D switch: the 3D camera range that shows a Leaflet zoom at the same
// scale, and the camera pose around a ground point in that point's local east-north-up frame.

/** Longest wait for the hidden globe's tiles before the 3D layer shows anyway. */
export const MAP_SWITCH_PREROLL_MAX_MS = 1000;
/** Camera tilt and terrain growth (3D side), and the swing back to top-down. */
export const MAP_SWITCH_TILT_MS = 900;

/** What the 2D map shows: the point at its visual centre, the zoom, and the bearing at the top of the screen. */
export type MapView2d = { lat: number; lon: number; zoom: number; bearingDeg: number };

// Web Mercator ground resolution at zoom 0 on the equator, for 256 px tiles (Leaflet's CSS pixels).
const MERCATOR_MPP_Z0 = 156543.03392;

export function metersPerPixel(latDeg: number, zoom: number): number {
  return (MERCATOR_MPP_Z0 * Math.cos((latDeg * Math.PI) / 180)) / Math.pow(2, zoom);
}

/** Distance from a perspective camera to the ground point it looks at for the scale of `zoom` there;
 *  `viewHeightPx` and `fovyRad` are the 3D canvas height (CSS px) and its vertical field of view. */
export function rangeForZoom(latDeg: number, zoom: number, viewHeightPx: number, fovyRad: number): number {
  return (metersPerPixel(latDeg, zoom) * viewHeightPx) / (2 * Math.tan(fovyRad / 2));
}

/** The (fractional) zoom whose scale a camera `rangeM` away from the ground shows; inverse of `rangeForZoom`. */
export function zoomForRange(latDeg: number, rangeM: number, viewHeightPx: number, fovyRad: number): number {
  const mpp = (2 * rangeM * Math.tan(fovyRad / 2)) / viewHeightPx;
  return Math.log2((MERCATOR_MPP_Z0 * Math.cos((latDeg * Math.PI) / 180)) / mpp);
}

export function easeInOutCubic(t: number): number {
  return t < 0.5 ? 4 * t * t * t : 1 - Math.pow(-2 * t + 2, 3) / 2;
}

/** Angle interpolation (radians) along the shorter way round. */
export function lerpAngleRad(a: number, b: number, t: number): number {
  const d = Math.atan2(Math.sin(b - a), Math.cos(b - a));
  return a + d * t;
}

type Vec3 = [number, number, number];

/** View direction and screen-up of a camera with `heading` (clockwise from north) and `pitch` (negative
 *  = down), roll 0, in east-north-up components. At pitch −90° the up vector still carries the heading. */
export function orbitAxes(heading: number, pitch: number): { dir: Vec3; up: Vec3 } {
  const sh = Math.sin(heading), ch = Math.cos(heading), sp = Math.sin(pitch), cp = Math.cos(pitch);
  return { dir: [sh * cp, ch * cp, sp], up: [-sh * sp, -ch * sp, cp] };
}

/** Lowest growth the drawn heights take: Cesium inverts model matrices, a zero scale throws in the render loop. */
export const MAP_SWITCH_MIN_GROWTH = 1e-3;

/** Column-major 4×4 that brings every point to `growth` of its height above the plane through `p0` normal to
 *  the unit `up`: p' = p − (1 − k)·((p − p0)·up)·up, exactly the identity at growth 1. */
export function heightSquashMatrix(p0: Vec3, up: Vec3, growth: number): number[] {
  const s = 1 - Math.max(MAP_SWITCH_MIN_GROWTH, Math.min(1, growth));
  const [x, y, z] = up;
  const d = s * (p0[0] * x + p0[1] * y + p0[2] * z);
  return [
    1 - s * x * x, -s * y * x, -s * z * x, 0,
    -s * x * y, 1 - s * y * y, -s * z * y, 0,
    -s * x * z, -s * y * z, 1 - s * z * z, 0,
    d * x, d * y, d * z, 1,
  ];
}

/** Heading and pitch of a view direction given in east-north-up components; `up` decides the heading
 *  when the direction points straight down. */
export function orbitAngles(dir: Vec3, up: Vec3): { heading: number; pitch: number } {
  const [e, n, u] = dir;
  const pitch = Math.asin(Math.max(-1, Math.min(1, u)));
  const horiz = Math.hypot(e, n);
  const heading = horiz > 1e-6 ? Math.atan2(e, n) : Math.atan2(up[0], up[1]);
  return { heading, pitch };
}
