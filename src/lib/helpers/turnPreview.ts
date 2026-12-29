// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// Corner geometry of the mission turn preview, in metres on an azimuthal plane around each waypoint (x east,
// y north). Knows no firmware: turnPreviewModels.ts picks the construction. Dev-Docs active/MISSION_TURN_PREVIEW.md.

import { bearing, destinationPoint, haversineDistance } from '$lib/utils/geo';

export interface GeoPoint { lat: number; lon: number }

export type CornerSpec =
  | { kind: 'none' }
  | { kind: 'fillet'; radiusM: number }
  | { kind: 'flyOver' | 'flyOverS'; radiusM: number; leadM?: number }
  | { kind: 'flyInto'; radiusM: number }
  | { kind: 'flyAround'; loiterM: number; radiusM: number; track?: boolean }
  | LineCaptureSpec;

/** A line follower onto the outbound leg, integrated from `leadM` before the waypoint at constant speed: lateral
 *  acceleration `gainPerS · V · sin(Nu)` limited to `accelMaxMs2`, Nu from the L1 law with look-ahead `lookAheadM`. */
export interface LineCaptureSpec {
  kind: 'lineCapture'; leadM: number; speedMs: number; lookAheadM: number; gainPerS: number; accelMaxMs2: number;
}

export type CornerKind = Exclude<CornerSpec['kind'], 'none'>;

export interface CornerPath {
  /** The construction drawn, after the fallbacks. */
  kind: CornerKind;
  wp: GeoPoint;
  /** From where the path leaves the inbound leg to where it rejoins the outbound leg, reaches the next point or, for a
   *  line capture, that point's abeam line. */
  points: GeoPoint[];
  /** Radius of the turn arc (m); flyAround: of its exit turn; lineCapture: the tightest one flown. */
  radiusM: number;
  /** Where it leaves the inbound leg, metres before the waypoint (fillet, fly-over with a lead, line capture); null
   *  for the others. */
  leadM: number | null;
  /** lineCapture: how far the path swings beyond the outbound leg (m); null for the others. */
  overshootM: number | null;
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

/** Never tighter than `r` on short legs: a corner that does not fit fails `valid`. */
function fillet(f: Frame, r: number): { pts: V[]; r: number; t: number } | null {
  const t = r * Math.tan(f.delta / 2);
  if (!(r >= SAME_POINT_M) || !Number.isFinite(t)) return null;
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

/** From `o` (last point of `pts`) on heading `h`: arc 1 to an intercept course γ = clamp(remaining / 2, 20°, 45°) off
 *  the leg course (past it from outside the leg, short of it from inside), straight, arc 2 onto the leg at least 2 r
 *  before the next waypoint. False, `pts` untouched, where that does not fit. */
function sExit(f: Frame, o: V, h: V, r: number, pts: V[]): boolean {
  const remaining = sweepOf(ang(h), ang(f.uOut), f.s);
  const gamma = clamp(remaining / 2, 20 * DEG, 45 * DEG);
  const c1 = add(o, mul(left(h), f.s * r));
  const a0 = ang(sub(o, c1));
  const aligned = { x: c1.x + r * Math.cos(a0 + f.s * remaining), y: c1.y + r * Math.sin(a0 + f.s * remaining) };
  const inside = f.s * cross(f.uOut, aligned) > 0;
  const turn1 = inside ? remaining - gamma : remaining + gamma;
  const sense2 = inside ? f.s : -f.s;
  if (turn1 < 0) return false;
  const a1 = a0 + f.s * turn1;
  const e1 = { x: c1.x + r * Math.cos(a1), y: c1.y + r * Math.sin(a1) };
  const h1 = rot(h, f.s * turn1);
  // Arc 2 ends at uOut·t2 on the leg; its start s2 = uOut·t2 + k lies on the straight from e1 along h1.
  const k = mul(sub(left(h1), left(f.uOut)), -sense2 * r);
  const t2 = -cross(h1, sub(k, e1)) / cross(h1, f.uOut);
  const s2 = add(mul(f.uOut, t2), k);
  if (!(t2 > 0) || t2 > f.lOut - 2 * r || dot(sub(s2, e1), h1) < 0) return false;
  const c2 = add(mul(f.uOut, t2), mul(left(f.uOut), sense2 * r));
  arc(pts, c1, r, a0, turn1, f.s);
  pts.push(s2);
  arc(pts, c2, r, ang(sub(s2, c2)), gamma, sense2);
  return true;
}

/** `track`: onto the leg (`sExit`), else, or where that does not fit, straight at the next waypoint (`tangentExit`).
 *  Returns the form drawn, null when neither fits. */
function exitTurn(f: Frame, o: V, h: V, r: number, track: boolean, pts: V[]): 'leg' | 'next' | null {
  if (track && sExit(f, o, h, r, pts)) return 'leg';
  return tangentExit(f, o, h, r, pts) ? 'next' : null;
}

/** `leadM`: the turn starts that far before the waypoint on the inbound leg (capped at the leg). */
function flyOver(f: Frame, r: number, leadM: number, track: boolean): { pts: V[]; exit: 'leg' | 'next' } | null {
  const o = mul(f.uIn, -Math.min(leadM, f.lIn));
  const pts = [o];
  const exit = exitTurn(f, o, f.uIn, r, track, pts);
  return exit ? { pts, exit } : null;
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
 *  then the exit turn of `r` from the waypoint on course inbound + Δ/2. */
function flyAround(f: Frame, loiterM: number, r: number, track: boolean): { pts: V[]; exit: 'leg' | 'next' } | null {
  const bis = sub(f.uOut, f.uIn);
  const bl = len(bis);
  if (bl < 1e-9) return null;
  const cf = mul(bis, loiterM / bl);
  const start = mul(f.uIn, -2 * loiterM * Math.sin(f.delta / 2));
  const pts = [start];
  const a0 = ang(sub(start, cf));
  arc(pts, cf, loiterM, a0, sweepOf(a0, ang(sub(ORIGIN, cf)), f.s), f.s);
  const exit = exitTurn(f, ORIGIN, rot(f.uIn, (f.s * f.delta) / 2), r, track, pts);
  return exit ? { pts, exit } : null;
}

const LC_STEP_M = 2;
const LC_MAX_PATH_M = 3000;
const SIN_45 = Math.SQRT1_2;

/** Ends on the leg (|xt| < 1 m, course within 2°), at the next waypoint's abeam line, or after LC_MAX_PATH_M.
 *  Sign convention: xt > 0 left of the outbound line; Nu > 0 turns left (counter-clockwise). */
function lineCapture(f: Frame, sp: LineCaptureSpec): { pts: V[]; r: number; t: number; overshoot: number } | null {
  const v = sp.speedMs;
  const l1 = sp.lookAheadM;
  if (!(v > 0) || !(l1 > 0) || !(sp.accelMaxMs2 > 0) || !(sp.gainPerS > 0)) return null;
  const lead = clamp(sp.leadM, 0, f.lIn);
  // Euler steps longer than a quarter of the look-ahead zigzag instead of settling.
  const step = clamp(l1 / 4, 0.25, LC_STEP_M);
  let p = mul(f.uIn, -lead);
  let hdg = ang(f.uIn);
  const pts = [p];
  let keptHdg = hdg;
  let keptDist = 0;
  let maxAcc = 0;
  let overshoot = 0;
  for (let travelled = 0; travelled < LC_MAX_PATH_M; travelled += step) {
    const dir = { x: Math.cos(hdg), y: Math.sin(hdg) };
    const xt = cross(f.uOut, p);
    const nu2 = Math.atan2(cross(dir, f.uOut), dot(dir, f.uOut));
    if (Math.abs(xt) < 1 && Math.abs(nu2) < 2 * DEG) break;
    const nu1 = Math.asin(clamp(xt / l1, -SIN_45, SIN_45));
    const nu = clamp(nu2 - nu1, -Math.PI / 2, Math.PI / 2);
    const acc = clamp(sp.gainPerS * v * Math.sin(nu), -sp.accelMaxMs2, sp.accelMaxMs2);
    maxAcc = Math.max(maxAcc, Math.abs(acc));
    const nextP = add(p, mul(dir, step));
    hdg += (acc / v) * (step / v);
    const a0 = dot(p, f.uOut);
    const a1 = dot(nextP, f.uOut);
    if (a0 < f.lOut && a1 >= f.lOut) {
      pts.push(add(p, mul(sub(nextP, p), (f.lOut - a0) / (a1 - a0))));
      return { pts, r: maxAcc > 0 ? (v * v) / maxAcc : Infinity, t: lead, overshoot };
    }
    p = nextP;
    overshoot = Math.max(overshoot, -f.s * cross(f.uOut, p));
    keptDist += step;
    if (Math.abs(hdg - keptHdg) >= 5 * DEG || keptDist >= 20) { pts.push(p); keptHdg = hdg; keptDist = 0; }
  }
  if (pts[pts.length - 1] !== p) pts.push(p);
  return { pts, r: maxAcc > 0 ? (v * v) / maxAcc : Infinity, t: lead, overshoot };
}

/** Distance from `p` to the segment from the origin along `u` for `l` metres. */
function segDist(p: V, u: V, l: number): number {
  const a = clamp(dot(p, u), 0, l);
  return len(sub(p, mul(u, a)));
}

/** A leading part on the inbound leg and a trailing part on the outbound leg (within 1 m) only repeat the legs and
 *  are cut, the join points kept. Null when nothing leaves that band. */
function trimToLegs(f: Frame, pts: V[]): V[] | null {
  const onIn = (p: V) => segDist(p, mul(f.uIn, -1), f.lIn) <= 1;
  const onOut = (p: V) => segDist(p, f.uOut, f.lOut) <= 1;
  if (pts.every((p) => onIn(p) || onOut(p))) return null;
  let first = 0;
  if (onIn(pts[0])) while (first + 1 < pts.length && onIn(pts[first + 1])) first++;
  let last = pts.length - 1;
  if (onOut(pts[last])) while (last - 1 > first && onOut(pts[last - 1])) last--;
  const out = pts.slice(first, last + 1);
  return out.length >= 2 ? out : null;
}

function build(f: Frame, spec: CornerSpec): { kind: CornerKind; pts: V[]; r: number; t?: number; overshoot?: number } | null {
  switch (spec.kind) {
    case 'none':
      return null;
    case 'fillet': {
      const res = fillet(f, spec.radiusM);
      return res && { kind: 'fillet', pts: res.pts, r: res.r, t: res.t };
    }
    case 'flyOver':
    case 'flyOverS': {
      const lead = Math.min(spec.leadM ?? 0, f.lIn);
      const res = flyOver(f, spec.radiusM, lead, spec.kind === 'flyOverS');
      if (!res) return null;
      // Only a straight to the next waypoint can trail along the leg.
      const pts = res.exit === 'leg' ? res.pts : trimToLegs(f, res.pts);
      return pts && { kind: res.exit === 'leg' ? 'flyOverS' : 'flyOver', pts, r: spec.radiusM, t: lead > 0 ? lead : undefined };
    }
    case 'lineCapture': {
      const res = lineCapture(f, spec);
      const trimmed = res && trimToLegs(f, res.pts);
      return res && trimmed && { kind: 'lineCapture', pts: trimmed, r: res.r, t: res.t, overshoot: res.overshoot };
    }
    case 'flyInto': {
      const pts = flyInto(f, spec.radiusM);
      return pts ? { kind: 'flyInto', pts, r: spec.radiusM } : build(f, { kind: 'flyOver', radiusM: spec.radiusM });
    }
    case 'flyAround': {
      const res = flyAround(f, spec.loiterM, spec.radiusM, spec.track ?? false);
      const pts = res && (res.exit === 'leg' ? res.pts : trimToLegs(f, res.pts));
      return pts && { kind: 'flyAround', pts, r: spec.radiusM };
    }
  }
}

/** A path must not start before the previous waypoint nor end beyond the next one (a line capture is clipped at
 *  that waypoint's abeam line instead). */
function valid(f: Frame, kind: CornerKind, pts: V[]): boolean {
  if (pts.length < 2 || pts.some((p) => !Number.isFinite(p.x) || !Number.isFinite(p.y))) return false;
  const tol = 0.01;
  return -dot(pts[0], f.uIn) <= f.lIn + tol && (kind === 'lineCapture' || dot(pts[pts.length - 1], f.uOut) <= f.lOut + tol);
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
  if (!res || !valid(f, res.kind, res.pts)) return null;
  return {
    kind: res.kind, wp: { lat: wp.lat, lon: wp.lon }, points: res.pts.map((p) => toGeo(wp, p)), radiusM: res.r,
    leadM: res.t ?? null, overshootM: res.overshoot ?? null, deltaDeg: f.delta / DEG, heights: null,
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
