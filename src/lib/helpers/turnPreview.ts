// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// Corner geometry of the mission turn preview, in metres on an azimuthal plane around each waypoint (x east,
// y north). Knows no firmware: turnPreviewModels.ts picks the construction. Dev-Docs active/MISSION_TURN_PREVIEW.md.

import { bearing, destinationPoint, haversineDistance } from '$lib/utils/geo';

export interface GeoPoint { lat: number; lon: number }

export type CornerSpec =
  | { kind: 'none' }
  | { kind: 'fillet'; tangentM: number }
  | { kind: 'fillet'; radiusM: number }
  | { kind: 'flyOver'; radiusM: number; leadM?: number }
  | { kind: 'flyOverS' | 'flyInto'; radiusM: number }
  | { kind: 'flyAround'; loiterM: number; radiusM: number };

export type CornerKind = Exclude<CornerSpec['kind'], 'none'>;

export interface CornerPath {
  /** The construction drawn, after the fallbacks. */
  kind: CornerKind;
  wp: GeoPoint;
  /** From where the path leaves the inbound leg to where it rejoins the outbound leg or reaches the next point. */
  points: GeoPoint[];
  /** Radius of the turn arc (m); flyAround: of its exit turn. */
  radiusM: number;
  /** Where it leaves the inbound leg, metres before the waypoint: a fillet (by tangent length: after the half-leg
   *  cap) or a fly-over with a lead; null for the others. */
  tangentM: number | null;
  deltaDeg: number;
  /** Per point, from the heights of the route points around the corner (`cornerHeights`); null without them. */
  heights: number[] | null;
}

/** A point of the flown path; `corner` false: the path passes it without a turn of its own. `h`: its height in
 *  whatever frame the caller draws in, null where it has none. */
export interface TurnPathPoint extends GeoPoint { corner: boolean; h?: number | null }

const DEG = Math.PI / 180;
const ARC_STEP = 5 * DEG;
const MIN_TURN = 0.5 * DEG;
const SAME_POINT_M = 0.5;

interface V { x: number; y: number }
const add = (a: V, b: V): V => ({ x: a.x + b.x, y: a.y + b.y });
const sub = (a: V, b: V): V => ({ x: a.x - b.x, y: a.y - b.y });
const mul = (a: V, k: number): V => ({ x: a.x * k, y: a.y * k });
const dot = (a: V, b: V): number => a.x * b.x + a.y * b.y;
const cross = (a: V, b: V): number => a.x * b.y - a.y * b.x;
const len = (a: V): number => Math.hypot(a.x, a.y);
const left = (a: V): V => ({ x: -a.y, y: a.x });
const rot = (a: V, r: number): V => ({ x: a.x * Math.cos(r) - a.y * Math.sin(r), y: a.x * Math.sin(r) + a.y * Math.cos(r) });
const ang = (a: V): number => Math.atan2(a.y, a.x);
const clamp = (v: number, lo: number, hi: number): number => Math.min(hi, Math.max(lo, v));
const ORIGIN: V = { x: 0, y: 0 };

function toLocal(o: GeoPoint, p: GeoPoint): V {
  const d = haversineDistance(o.lat, o.lon, p.lat, p.lon);
  const b = bearing(o.lat, o.lon, p.lat, p.lon) * DEG;
  return { x: d * Math.sin(b), y: d * Math.cos(b) };
}

function toGeo(o: GeoPoint, v: V): GeoPoint {
  const d = len(v);
  if (d < 1e-9) return { lat: o.lat, lon: o.lon };
  return destinationPoint(o.lat, o.lon, Math.atan2(v.x, v.y) / DEG, d);
}

/** Inbound / outbound unit vectors, leg lengths, Δ (rad) and the turn sense `s` (+1 left, -1 right). */
interface Frame { n: V; uIn: V; uOut: V; lIn: number; lOut: number; delta: number; s: number }

function frameOf(prev: GeoPoint, wp: GeoPoint, next: GeoPoint): Frame | null {
  const p = toLocal(wp, prev);
  const n = toLocal(wp, next);
  const lIn = len(p);
  const lOut = len(n);
  if (lIn < SAME_POINT_M || lOut < SAME_POINT_M) return null;
  const uIn = mul(p, -1 / lIn);
  const uOut = mul(n, 1 / lOut);
  const turn = Math.atan2(cross(uIn, uOut), dot(uIn, uOut));
  return { n, uIn, uOut, lIn, lOut, delta: Math.abs(turn), s: turn < 0 ? -1 : 1 };
}

/** Positive angle from a0 to a1 going round in `sense`. */
function sweepOf(a0: number, a1: number, sense: number): number {
  const d = (sense * (a1 - a0)) % (2 * Math.PI);
  const w = d < 0 ? d + 2 * Math.PI : d;
  return w > 2 * Math.PI - 1e-9 ? 0 : w;
}

/** Samples after the start point, the end point included. */
function arc(out: V[], c: V, r: number, a0: number, sweep: number, sense: number): void {
  const steps = Math.max(1, Math.ceil(sweep / ARC_STEP));
  for (let k = 1; k <= steps; k++) {
    const a = a0 + (sense * sweep * k) / steps;
    out.push({ x: c.x + r * Math.cos(a), y: c.y + r * Math.sin(a) });
  }
}

/** `cap`: a tangent length shrinks to half the shorter leg; a radius never does (no tighter turn than R), a corner
 *  that does not fit then fails `valid`. */
function fillet(f: Frame, tangentM: number, cap: boolean): { pts: V[]; r: number; t: number } | null {
  const tanHalf = Math.tan(f.delta / 2);
  const t = cap ? Math.min(tangentM, f.lIn / 2, f.lOut / 2) : tangentM;
  const r = t / tanHalf;
  if (!(r >= SAME_POINT_M) || !Number.isFinite(r)) return null;
  const a = mul(f.uIn, -t);
  const c = add(a, mul(left(f.uIn), f.s * r));
  const pts = [a];
  arc(pts, c, r, ang(sub(a, c)), f.delta, f.s);
  return { pts, r, t };
}

/** From `o` (the last point of `pts`) on heading `h`: a turn of radius `r` in the corner's sense, left where it
 *  points at the next waypoint, straight to it. False when that waypoint lies inside 1.05 r of the turn centre. */
function tangentExit(f: Frame, o: V, h: V, r: number, pts: V[]): boolean {
  const c = add(o, mul(left(h), f.s * r));
  const toNext = sub(f.n, c);
  const d = len(toNext);
  if (d < 1.05 * r) return false;
  const exitDir = rot(mul(toNext, 1 / d), -f.s * Math.acos(r / d));
  const a0 = ang(sub(o, c));
  arc(pts, c, r, a0, sweepOf(a0, ang(exitDir), f.s), f.s);
  pts.push(f.n);
  return true;
}

/** `leadM`: the turn starts that far before the waypoint on the inbound leg (capped at the leg). */
function flyOver(f: Frame, r: number, leadM: number): V[] | null {
  const o = mul(f.uIn, -Math.min(leadM, f.lIn));
  const pts = [o];
  return tangentExit(f, o, f.uIn, r, pts) ? pts : null;
}

/** Arc 1 past the leg course by γ, straight, arc 2 in the opposite sense onto the leg at least 2 r before the next
 *  waypoint; null otherwise. */
function flyOverS(f: Frame, r: number): V[] | null {
  const gamma = clamp(f.delta / 2, 20 * DEG, 45 * DEG);
  const turn1 = f.delta + gamma;
  const c1 = mul(left(f.uIn), f.s * r);
  const a0 = ang(sub(ORIGIN, c1));
  const a1 = a0 + f.s * turn1;
  const e1 = { x: c1.x + r * Math.cos(a1), y: c1.y + r * Math.sin(a1) };
  const h1 = rot(f.uIn, f.s * turn1);
  // Arc 2 ends at uOut·t2 on the leg; its start s2 = uOut·t2 + k lies on the straight from e1 along h1.
  const k = mul(sub(left(h1), left(f.uOut)), f.s * r);
  const t2 = -cross(h1, sub(k, e1)) / cross(h1, f.uOut);
  const s2 = add(mul(f.uOut, t2), k);
  if (!(t2 > 0) || t2 > f.lOut - 2 * r || dot(sub(s2, e1), h1) < 0) return null;
  const c2 = sub(mul(f.uOut, t2), mul(left(f.uOut), f.s * r));
  const pts = [ORIGIN];
  arc(pts, c1, r, a0, turn1, f.s);
  pts.push(s2);
  arc(pts, c2, r, ang(sub(s2, c2)), gamma, -f.s);
  return pts;
}

/** Counter arc tangent to the inbound leg, main arc ending at the waypoint on the outbound course; the circles
 *  touch. Null when the counter arc would start before the previous waypoint. */
function flyInto(f: Frame, r: number): V[] | null {
  const sinD = Math.sin(f.delta);
  const a = r * (sinD + Math.sqrt(sinD * sinD + 2 * (1 - Math.cos(f.delta))));
  if (a > f.lIn) return null;
  const start = mul(f.uIn, -a);
  const cc = sub(start, mul(left(f.uIn), f.s * r));
  const cm = mul(left(f.uOut), f.s * r);
  const m = mul(add(cc, cm), 0.5);
  const pts = [start];
  const ac = ang(sub(start, cc));
  arc(pts, cc, r, ac, sweepOf(ac, ang(sub(m, cc)), -f.s), -f.s);
  const am = ang(sub(m, cm));
  arc(pts, cm, r, am, sweepOf(am, ang(sub(ORIGIN, cm)), f.s), f.s);
  return pts;
}

/** Circle of `loiterM` through the waypoint, centre on the inside bisector, from where it crosses the inbound leg;
 *  then a tangent exit of `r` from the waypoint on course inbound + Δ/2. */
function flyAround(f: Frame, loiterM: number, r: number): V[] | null {
  const bis = sub(f.uOut, f.uIn);
  const bl = len(bis);
  if (bl < 1e-9) return null;
  const cf = mul(bis, loiterM / bl);
  const start = mul(f.uIn, -2 * loiterM * Math.sin(f.delta / 2));
  const pts = [start];
  const a0 = ang(sub(start, cf));
  arc(pts, cf, loiterM, a0, sweepOf(a0, ang(sub(ORIGIN, cf)), f.s), f.s);
  return tangentExit(f, ORIGIN, rot(f.uIn, (f.s * f.delta) / 2), r, pts) ? pts : null;
}

function build(f: Frame, spec: CornerSpec): { kind: CornerKind; pts: V[]; r: number; t?: number } | null {
  switch (spec.kind) {
    case 'none':
      return null;
    case 'fillet': {
      const byTangent = 'tangentM' in spec;
      const res = fillet(f, byTangent ? spec.tangentM : spec.radiusM * Math.tan(f.delta / 2), byTangent);
      return res && { kind: 'fillet', pts: res.pts, r: res.r, t: res.t };
    }
    case 'flyOver': {
      const lead = Math.min(spec.leadM ?? 0, f.lIn);
      const pts = flyOver(f, spec.radiusM, lead);
      return pts && { kind: 'flyOver', pts, r: spec.radiusM, t: lead > 0 ? lead : undefined };
    }
    case 'flyOverS': {
      const pts = flyOverS(f, spec.radiusM);
      return pts ? { kind: 'flyOverS', pts, r: spec.radiusM } : build(f, { kind: 'flyOver', radiusM: spec.radiusM });
    }
    case 'flyInto': {
      const pts = flyInto(f, spec.radiusM);
      return pts ? { kind: 'flyInto', pts, r: spec.radiusM } : build(f, { kind: 'flyOver', radiusM: spec.radiusM });
    }
    case 'flyAround': {
      const pts = flyAround(f, spec.loiterM, spec.radiusM);
      return pts && { kind: 'flyAround', pts, r: spec.radiusM };
    }
  }
}

/** A path must not start before the previous waypoint nor end beyond the next one. */
function valid(f: Frame, pts: V[]): boolean {
  if (pts.length < 2 || pts.some((p) => !Number.isFinite(p.x) || !Number.isFinite(p.y))) return false;
  const tol = 0.01;
  return -dot(pts[0], f.uIn) <= f.lIn + tol && dot(pts[pts.length - 1], f.uOut) <= f.lOut + tol;
}

/** Course change at `wp` (deg, 0..180), null when a leg has no length. */
export function courseChangeDeg(prev: GeoPoint, wp: GeoPoint, next: GeoPoint): number | null {
  const f = frameOf(prev, wp, next);
  return f ? f.delta / DEG : null;
}

/** The drawn corner at `wp`, null for a plain corner. */
export function cornerPath(prev: GeoPoint, wp: GeoPoint, next: GeoPoint, spec: CornerSpec): CornerPath | null {
  const f = frameOf(prev, wp, next);
  return f ? cornerOf(f, wp, spec) : null;
}

function cornerOf(f: Frame, wp: GeoPoint, spec: CornerSpec): CornerPath | null {
  if (f.delta < MIN_TURN) return null;
  const res = build(f, spec);
  if (!res || !valid(f, res.pts)) return null;
  return {
    kind: res.kind, wp: { lat: wp.lat, lon: wp.lon }, points: res.pts.map((p) => toGeo(wp, p)), radiusM: res.r,
    tangentM: res.t ?? null, deltaDeg: f.delta / DEG, heights: null,
  };
}

export interface HeightPoint extends GeoPoint { h: number }

/** Start on the inbound leg and end on the outbound leg take the leg's height there (linear by ground distance);
 *  the points between run linearly along the polyline. */
export function cornerHeights(points: GeoPoint[], prev: HeightPoint, wp: HeightPoint, next: HeightPoint): number[] {
  const d = (a: GeoPoint, b: GeoPoint) => haversineDistance(a.lat, a.lon, b.lat, b.lon);
  const onLeg = (a: HeightPoint, b: HeightPoint, p: GeoPoint) => {
    const l = d(a, b);
    return l > 0 ? a.h + (b.h - a.h) * clamp(d(a, p) / l, 0, 1) : b.h;
  };
  const h0 = onLeg(prev, wp, points[0]);
  const h1 = onLeg(wp, next, points[points.length - 1]);
  const cum = [0];
  for (let k = 1; k < points.length; k++) cum.push(cum[k - 1] + d(points[k - 1], points[k]));
  const total = cum[cum.length - 1];
  return cum.map((c) => (total > 0 ? h0 + ((h1 - h0) * c) / total : h1));
}

const hasHeight = (p: TurnPathPoint): p is TurnPathPoint & { h: number } => typeof p.h === 'number' && Number.isFinite(p.h);

/** Every corner of `runs` (each a continuous piece of the flown path), a corner flown several times once. Points
 *  closer than half a metre to the one before are left out. */
export function previewCorners<T extends TurnPathPoint>(
  runs: T[][], specFor: (p: T, deltaDeg: number) => CornerSpec,
): (CornerPath & { at: T })[] {
  const out: (CornerPath & { at: T })[] = [];
  const seen = new Set<string>();
  const key = (p: GeoPoint) => `${p.lat.toFixed(7)},${p.lon.toFixed(7)}`;
  for (const raw of runs) {
    const run: T[] = [];
    for (const p of raw) {
      const last = run[run.length - 1];
      if (!last || haversineDistance(last.lat, last.lon, p.lat, p.lon) >= SAME_POINT_M) run.push(p);
    }
    for (let i = 1; i < run.length - 1; i++) {
      const p = run[i];
      if (!p.corner) continue;
      const id = `${key(run[i - 1])}|${key(p)}|${key(run[i + 1])}`;
      if (seen.has(id)) continue;
      seen.add(id);
      const prev = run[i - 1];
      const next = run[i + 1];
      const f = frameOf(prev, p, next);
      if (!f || f.delta < MIN_TURN) continue;
      const path = cornerOf(f, p, specFor(p, f.delta / DEG));
      if (!path) continue;
      if (hasHeight(prev) && hasHeight(p) && hasHeight(next)) path.heights = cornerHeights(path.points, prev, p, next);
      out.push({ ...path, at: p });
    }
  }
  return out;
}
