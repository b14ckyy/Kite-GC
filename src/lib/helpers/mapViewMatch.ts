// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// Pure math of the seamless 2D ⇄ 3D switch: the 3D camera range that shows a Leaflet zoom at the same
// scale, and the camera pose around a ground point in that point's local east-north-up frame.

/** Longest wait for the hidden globe's tiles before the cross-fade starts anyway. */
export const MAP_SWITCH_PREROLL_MAX_MS = 1500;
/** Cross-fade between the 2D and the 3D layer. */
export const MAP_SWITCH_FADE_MS = 300;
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

/** Heading and pitch of a view direction given in east-north-up components; `up` decides the heading
 *  when the direction points straight down. */
export function orbitAngles(dir: Vec3, up: Vec3): { heading: number; pitch: number } {
  const [e, n, u] = dir;
  const pitch = Math.asin(Math.max(-1, Math.min(1, u)));
  const horiz = Math.hypot(e, n);
  const heading = horiz > 1e-6 ? Math.atan2(e, n) : Math.atan2(up[0], up[1]);
  return { heading, pitch };
}
