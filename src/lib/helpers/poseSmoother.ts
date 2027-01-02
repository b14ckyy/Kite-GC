// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2027 Marc Hoffmann (b14ckyy)

// Glides a pose between telemetry samples: position, altitude and attitude each re-base only when their value
// changes, over the median of their recent change intervals, always from the displayed state. Far jumps snap.

import * as Cesium from 'cesium';
import { requestFrame, cancelFrame } from './frameLimiter';

export interface PoseSmoother {
  /** A new sample; `alt` is the ellipsoid height. */
  push(lat: number, lon: number, alt: number, quat: Cesium.Quaternion): void;
  /** Applies the displayed pose again (a setting changed, no new sample). */
  refresh(): void;
  reset(): void;
}

const MIN_S = 0.05, MAX_S = 1.5, SNAP_M = 25, POS_EPS_M = 0.05, LEAD = 1.12, BUF = 8;
// A small and slow change after a long gap is estimator drift on a standing aircraft: a short glide that
// stays out of the interval history.
const JITTER_M = 0.5, JITTER_MPS = 0.25, JITTER_RAD = 0.5 * Math.PI / 180, JITTER_RADPS = Math.PI / 180, JITTER_GLIDE_S = 0.25;

const lerp = (a: number, b: number, t: number) => a + (b - a) * t;
const median = (a: number[]) => {
  const s = [...a].sort((x, y) => x - y);
  const m = s.length >> 1;
  return s.length % 2 ? s[m] : (s[m - 1] + s[m]) / 2;
};
const nextInterval = (buf: number[], dt: number) => {
  buf.push(dt);
  if (buf.length > BUF) buf.shift();
  return Math.min(MAX_S, Math.max(MIN_S, median(buf) * LEAD));
};
const isJitter = (change: number, maxChange: number, maxRate: number, gap: number, interval: number) =>
  change < maxChange && gap > 2 * interval && change / gap < maxRate;
const cart = (lat: number, lon: number, alt: number) => Cesium.Cartesian3.fromDegrees(lon, lat, alt);

export function createPoseSmoother(apply: (pos: Cesium.Cartesian3, quat: Cesium.Quaternion) => void): PoseSmoother {
  let raf = 0;
  let has = false;
  let fromLat = 0, fromLon = 0, fromAlt = 0, toLat = 0, toLon = 0, toAlt = 0;
  // The altitude has its own clock: live it arrives in its own messages.
  let pT0 = 0, pInt = 0.2, vT0 = 0, vInt = 0.2;
  let aFrom = new Cesium.Quaternion(), aTo = new Cesium.Quaternion();
  let aT0 = 0, aInt = 0.1;
  const pBuf: number[] = [], vBuf: number[] = [], aBuf: number[] = [];

  function show(now: number): boolean {
    const pf = Math.min(1, ((now - pT0) / 1000) / pInt);
    const vf = Math.min(1, ((now - vT0) / 1000) / vInt);
    const af = Math.min(1, ((now - aT0) / 1000) / aInt);
    apply(
      cart(lerp(fromLat, toLat, pf), lerp(fromLon, toLon, pf), lerp(fromAlt, toAlt, vf)),
      Cesium.Quaternion.slerp(aFrom, aTo, af, new Cesium.Quaternion()),
    );
    return pf < 1 || vf < 1 || af < 1;
  }

  function tick() {
    raf = 0;
    if (has && show(performance.now())) raf = requestFrame(tick);
  }

  function push(lat: number, lon: number, alt: number, quat: Cesium.Quaternion) {
    const now = performance.now();
    if (!has || Cesium.Cartesian3.distance(cart(toLat, toLon, toAlt), cart(lat, lon, alt)) > SNAP_M) {
      if (raf) { cancelFrame(raf); raf = 0; }
      fromLat = toLat = lat; fromLon = toLon = lon; fromAlt = toAlt = alt;
      Cesium.Quaternion.clone(quat, aFrom);
      Cesium.Quaternion.clone(quat, aTo);
      pT0 = vT0 = aT0 = now;
      pBuf.length = 0; vBuf.length = 0; aBuf.length = 0;
      has = true;
      show(now);
      return;
    }
    let moved = false;
    const pDist = Cesium.Cartesian3.distance(cart(toLat, toLon, toAlt), cart(lat, lon, toAlt));
    if (pDist > POS_EPS_M) {
      moved = true;
      const gap = (now - pT0) / 1000;
      const f = Math.min(1, gap / pInt);
      fromLat = lerp(fromLat, toLat, f); fromLon = lerp(fromLon, toLon, f);
      toLat = lat; toLon = lon;
      pInt = isJitter(pDist, JITTER_M, JITTER_MPS, gap, pInt) ? Math.min(pInt, JITTER_GLIDE_S) : nextInterval(pBuf, gap);
      pT0 = now;
    }
    const vDist = Math.abs(alt - toAlt);
    if (vDist > POS_EPS_M) {
      moved = true;
      const gap = (now - vT0) / 1000;
      fromAlt = lerp(fromAlt, toAlt, Math.min(1, gap / vInt));
      toAlt = alt;
      vInt = isJitter(vDist, JITTER_M, JITTER_MPS, gap, vInt) ? Math.min(vInt, JITTER_GLIDE_S) : nextInterval(vBuf, gap);
      vT0 = now;
    }
    if (!Cesium.Quaternion.equalsEpsilon(aTo, quat, 1e-5)) {
      moved = true;
      const gap = (now - aT0) / 1000;
      const turned = 2 * Math.acos(Math.min(1, Math.abs(Cesium.Quaternion.dot(aTo, quat))));
      aFrom = Cesium.Quaternion.slerp(aFrom, aTo, Math.min(1, gap / aInt), new Cesium.Quaternion());
      Cesium.Quaternion.clone(quat, aTo);
      aInt = isJitter(turned, JITTER_RAD, JITTER_RADPS, gap, aInt) ? Math.min(aInt, JITTER_GLIDE_S) : nextInterval(aBuf, gap);
      aT0 = now;
    }
    // A sample that moved nothing draws nothing.
    if (moved && !raf) raf = requestFrame(tick);
  }

  function refresh() {
    if (has) show(performance.now());
  }

  function reset() {
    if (raf) cancelFrame(raf);
    raf = 0;
    has = false;
    pInt = 0.2; vInt = 0.2; aInt = 0.1;
    pBuf.length = 0; vBuf.length = 0; aBuf.length = 0;
  }

  return { push, refresh, reset };
}
