// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// Visual styling for the Airspace Manager layers: airspace polygon colours (by OpenAIP type) + point
// marker icon HTML (obstacles incl. wind turbines, airports, RC fields). Shared by the 2D map (and
// later the 3D view + legend). See docs/active/AIRSPACE_MANAGER.md.

import type { Airspace, AeroPoint } from '$lib/stores/airspace';
import { haversineDistance } from '$lib/utils/geo';

export interface AirspacePathStyle {
  color: string;
  fillColor: string;
  fillOpacity: number;
  weight: number;
  dashArray?: string;
}

/** Polygon style for an airspace, grouped by OpenAIP `type` into a small palette. */
export function airspaceStyle(a: Airspace): AirspacePathStyle {
  const t = a.typeId;
  if (t === 3) return { color: '#d40000', fillColor: '#d40000', fillOpacity: 0.12, weight: 2, dashArray: '6 4' }; // Prohibited
  if (t === 1 || t === 2) return { color: '#e8740c', fillColor: '#e8740c', fillOpacity: 0.10, weight: 2, dashArray: '6 4' }; // Restricted / Danger
  if (t === 4 || t === 13 || t === 14 || t === 36) return { color: '#c0392b', fillColor: '#c0392b', fillOpacity: 0.08, weight: 2 }; // CTR / ATZ / MATZ
  if (t === 7 || t === 26 || t === 24 || t === 34 || t === 35) return { color: '#2e6fdb', fillColor: '#2e6fdb', fillOpacity: 0.07, weight: 1.6 }; // TMA / CTA / TIA / LTA / UTA
  if (t === 5 || t === 6) return { color: '#8e44ad', fillColor: '#8e44ad', fillOpacity: 0.06, weight: 1.6 }; // TMZ / RMZ
  if (t === 21 || t === 28) return { color: '#59aa29', fillColor: '#59aa29', fillOpacity: 0.06, weight: 1.4 }; // Gliding / sporting
  return { color: '#37a8db', fillColor: '#37a8db', fillOpacity: 0.05, weight: 1.2 };
}

// ── Point marker icons (inline-styled, self-contained divIcon HTML) ──
// Obstacles: subtle black silhouettes with a white outline (no coloured disc) — `paint-order:stroke`
// draws the white stroke behind the black fill so it reads as an outline, legible on dark *and* light
// tiles. Airports/RC keep a small coloured badge, colour-coded by category.

// White outline applied to all child shapes (stroke/paint-order inherit through the SVG).
const OUTLINE = 'paint-order:stroke;stroke:#fff;stroke-width:1.6;stroke-linejoin:round;';
/** Box of an obstacle icon on the 2D map, px: twice the badges, or the dark silhouette is lost on a satellite map. */
export const OBSTACLE_ICON_PX = 36;
const OBST_WRAP = `display:flex;align-items:center;justify-content:center;width:${OBSTACLE_ICON_PX}px;height:${OBSTACLE_ICON_PX}px;`;

const WIND_TURBINE_SVG =
  `<svg viewBox="0 0 24 24" width="34" height="34" fill="#161616" style="${OUTLINE}">` +
  '<rect x="11.2" y="10" width="1.6" height="12"/>' +
  '<g transform="translate(12 8.5)"><circle r="1.8"/>' +
  '<path d="M0 0 L0 -8 L1.7 -2 Z"/><path d="M0 0 L7 4 L2 1 Z"/><path d="M0 0 L-7 4 L-2 1 Z"/></g></svg>';
// Simple lattice mast/tower silhouette (chimney, building, tower, generic obstacle).
const TOWER_SVG =
  `<svg viewBox="0 0 16 16" width="30" height="30" fill="#161616" style="${OUTLINE}">` +
  '<path d="M8 1.5 L11 14 L5 14 Z"/></svg>';

const STAR_PATH = 'M12 2l2 7 7 3-7 1-2 8-2-8-7-1 7-3z'; // OpenAIP-style airport star glyph
const STAR = `<path d="${STAR_PATH}"/>`;
/** A small round badge: coloured fill, white border, the given inner content style. */
function badge(bg: string, inner: string, content: string): string {
  return (
    `<div style="width:18px;height:18px;display:flex;align-items:center;justify-content:center;` +
    `border-radius:50%;border:1.5px solid #fff;box-shadow:0 0 3px rgba(0,0,0,0.55);background:${bg};` +
    `${inner}">${content}</div>`
  );
}

/** Airport category colour by OpenAIP `type`: intl=red, airport=blue, airfield=green, heliport=slate, closed=grey. */
export function airportColor(typeId: number | null): string {
  if (typeId === 4 || typeId === 7) return '#5b6b7a'; // heliport (mil) / heliport
  if (typeId === 3) return '#d40000'; // international
  if (typeId === 0 || typeId === 5 || typeId === 9) return '#2e6fdb'; // airport / military aerodrome / IFR
  if (typeId === 8) return '#7a7a7a'; // closed
  return '#59aa29'; // small airfields / glider / ultralight / strips / water / altiport
}

/** Airport marker as an SVG data-URI for the 3D billboard — same badge as 2D (disc + star, or "H" for
 *  heliports), so the 2D map and the globe markers look identical. */
export function airportBillboard(typeId: number | null): string {
  const heli = typeId === 4 || typeId === 7;
  const inner = heli
    ? '<text x="20" y="28" font-family="Segoe UI,Tahoma,sans-serif" font-size="22" font-weight="800" fill="#fff" text-anchor="middle">H</text>'
    : `<g transform="translate(8 8)" fill="#fff"><path d="${STAR_PATH}"/></g>`;
  const svg =
    '<svg xmlns="http://www.w3.org/2000/svg" width="40" height="40" viewBox="0 0 40 40">' +
    `<circle cx="20" cy="20" r="15" fill="${airportColor(typeId)}" stroke="#fff" stroke-width="3"/>${inner}</svg>`;
  return 'data:image/svg+xml;base64,' + btoa(svg);
}

/** RC / model airfield marker for the 3D billboard: the 2D map's green "RC" badge. */
export function rcAirfieldBillboard(): string {
  const svg =
    '<svg xmlns="http://www.w3.org/2000/svg" width="40" height="40" viewBox="0 0 40 40">' +
    '<circle cx="20" cy="20" r="15" fill="#59aa29" stroke="#fff" stroke-width="3"/>' +
    '<text x="20" y="25.5" font-family="Segoe UI,Tahoma,sans-serif" font-size="15" font-weight="700" fill="#fff" text-anchor="middle">RC</text></svg>';
  return 'data:image/svg+xml;base64,' + btoa(svg);
}

/** Airport badge colour-coded by OpenAIP `type`: intl=red, airport=blue, airfield=green, heliport="H". */
function airportIconHtml(p: AeroPoint): string {
  if (p.typeId === 4 || p.typeId === 7) // Heliport → white "H"
    return badge('#5b6b7a', 'font-size:12px;font-weight:800;color:#fff;line-height:1;', 'H');
  const star = `<svg viewBox="0 0 24 24" width="12" height="12" fill="#fff">${STAR}</svg>`;
  return badge(airportColor(p.typeId), 'color:#fff;', star);
}

/** divIcon HTML for an aero point feature. */
export function aeroPointIconHtml(p: AeroPoint): string {
  if (p.kind === 'obstacle') {
    const glyph = p.subtype === 'Wind Turbine' ? WIND_TURBINE_SVG : TOWER_SVG;
    return `<div style="${OBST_WRAP}">${glyph}</div>`;
  }
  if (p.kind === 'airport') return airportIconHtml(p);
  // RC / model airfield → green "RC" badge
  return badge('#59aa29', 'font-size:9px;font-weight:700;color:#fff;line-height:1;', 'RC');
}

// ── Point-in-polygon (for the 2D click → "all airspaces here" list) ──
export function pointInRing(lat: number, lon: number, ring: readonly (readonly number[])[]): boolean {
  // Ray casting; ring vertices are [lon, lat] → x = lon, y = lat.
  let inside = false;
  for (let i = 0, j = ring.length - 1; i < ring.length; j = i++) {
    const xi = ring[i][0], yi = ring[i][1];
    const xj = ring[j][0], yj = ring[j][1];
    if ((yi > lat) !== (yj > lat) && lon < ((xj - xi) * (lat - yi)) / (yj - yi) + xi) inside = !inside;
  }
  return inside;
}

/** True if the point falls inside any of the airspace's outer rings. */
export function airspaceContainsPoint(a: Airspace, lat: number, lon: number): boolean {
  for (const ring of a.outlines) if (pointInRing(lat, lon, ring)) return true;
  return false;
}

/** Inside the outline and between the limits: a limit over ground is held against `altAglM`, the others (FL
 *  included) against MSL; a height that is not known does not rule it out, nor does a missing ceiling. */
export function airspaceContainsAt(
  a: Airspace, lat: number, lon: number, altMslM: number | null, altAglM: number | null,
): boolean {
  if (!airspaceContainsPoint(a, lat, lon)) return false;
  const alt = (datum: string) => (datum === 'gnd' ? altAglM : altMslM);
  const floor = alt(a.lower.datum);
  if (a.lower.valueM > 0 && floor != null && floor < a.lower.valueM) return false;
  const ceiling = alt(a.upper.datum);
  return a.upper.valueM <= 0 || ceiling == null || ceiling <= a.upper.valueM;
}

/** Distance (m) from a point to the nearest edge of the airspace's outline, also from inside. The edge is
 *  found in local equirectangular metres, the distance to it measured on the sphere. */
export function airspaceBoundaryM(a: Airspace, lat: number, lon: number): number {
  const mLat = 111320;
  const mLon = Math.max(1, 111320 * Math.cos((lat * Math.PI) / 180));
  const x = (vlon: number) => ((((vlon - lon) % 360) + 540) % 360 - 180) * mLon;
  let best = Number.POSITIVE_INFINITY, bx = 0, by = 0;
  for (const ring of a.outlines) {
    if (ring.length === 0) continue;
    const last = ring[ring.length - 1];
    let ax = x(last[0]), ay = (last[1] - lat) * mLat;
    for (const [vlon, vlat] of ring) {
      const cx = x(vlon), cy = (vlat - lat) * mLat;
      const ex = cx - ax, ey = cy - ay, len2 = ex * ex + ey * ey;
      const t = len2 > 0 ? Math.max(0, Math.min(1, -(ax * ex + ay * ey) / len2)) : 0;
      const px = ax + t * ex, py = ay + t * ey, d2 = px * px + py * py;
      if (d2 < best) { best = d2; bx = px; by = py; }
      ax = cx; ay = cy;
    }
  }
  return best === Number.POSITIVE_INFINITY ? best : haversineDistance(lat, lon, lat + by / mLat, lon + bx / mLon);
}

// Types that cover everything and restrict nothing: airways, ACC / VFR / FIS sectors, and "Other" without a class.
const NO_HINT_TYPES = new Set([15, 27, 32, 33]);
/** Whether being inside this airspace is worth a hint to the pilot. */
export function airspaceGivesHint(a: Airspace): boolean {
  if (isAirspaceHidden(a) || NO_HINT_TYPES.has(a.typeId)) return false;
  return a.typeId !== 0 || CLASSIFIED_ICAO.has(a.icaoClassName);
}

// ── Click-list relevance ─────────────────────────────────────────────
// Unclassified airspace (FIR/UIR, FIS/ACC sectors, classless airways) is effectively free-to-use for
// UAVs — pure clutter when a *classified* airspace covers the same spot. Drop it in that case, but
// never drop no-fly / mandatory zones (Restricted/Danger/Prohibited, TMZ, RMZ, …) even when classless.
const CLASSIFIED_ICAO = new Set(['A', 'B', 'C', 'D', 'E', 'F', 'G']);
const ALWAYS_SHOW_TYPES = new Set([1, 2, 3, 5, 6, 12, 17, 18, 19, 36]); // R/D/P · TMZ · RMZ · ADIZ · Alert · Warning · Protected · MCTR

/** Worth keeping even when classified airspaces overlap (has an ICAO class, or is a no-fly/mandatory type). */
export function airspaceIsRelevant(a: Airspace): boolean {
  return CLASSIFIED_ICAO.has(a.icaoClassName) || ALWAYS_SHOW_TYPES.has(a.typeId);
}

/** Information regions (FIR / UIR) blanket whole countries — never drawn as filled polygons (2D + 3D). */
export function isAirspaceHidden(a: Airspace): boolean {
  return a.typeId === 10 || a.typeId === 11;
}

// ── Zoom-density management ─────────────────────────────────────────
// Each feature appears from a minimum Leaflet zoom (≈ 2 world · 6 country · 8 region · 11 area · 13 local);
// a large airspace above the ground drops out again once it dwarfs the view (Map.svelte updateAirspace).

// Airspaces grouped into importance tiers by OpenAIP `type`.
const AIRSPACE_TIER_A = new Set([1, 2, 3, 4, 7, 12, 26, 36]); // Prohibited/Restricted/Danger/CTR/TMA/ADIZ/CTA/MCTR
const AIRSPACE_TIER_B = new Set([5, 6, 13, 14, 17, 18, 19, 23, 24, 25]); // RMZ/TMZ/ATZ/MATZ/Alert/Warning/Protected/TIZ/TIA/MTA

// A floor above the ground but within a UAV's reach (raw metres, any datum) puts an airspace in the
// overview whatever its type; one from the ground keeps its type's tier.
const AIRSPACE_LOW_FLOOR_M = 1000;

export function airspaceMinZoom(a: Airspace): number {
  const t = a.typeId;
  if (t === 10 || t === 11) return 6; // FIR / UIR — huge
  if (AIRSPACE_TIER_A.has(t)) return 7;
  if (a.lower.valueM > 0 && a.lower.valueM <= AIRSPACE_LOW_FLOOR_M) return 7;
  if (AIRSPACE_TIER_B.has(t)) return 9;
  return 11; // gliding / sporting / VFR-FIS sectors / airways / etc. from the ground or a high floor
}

/** Airspaces that hold their zoom rule at any size: the ones that reach the ground, and the no-fly types. */
export function airspaceKeepsZoomRule(a: Airspace): boolean {
  return a.lower.valueM <= 0 || a.typeId === 1 || a.typeId === 2 || a.typeId === 3;
}

const extentKm = new WeakMap<Airspace, number>();
/** Longer side of the airspace's bounding box, km. */
export function airspaceExtentKm(a: Airspace): number {
  const known = extentKm.get(a);
  if (known != null) return known;
  let s = 90, n = -90, w = 180, e = -180;
  for (const ring of a.outlines) for (const [lon, lat] of ring) {
    if (lat < s) s = lat;
    if (lat > n) n = lat;
    if (lon < w) w = lon;
    if (lon > e) e = lon;
  }
  const km = Math.max((n - s) * 111.32, (e - w) * 111.32 * Math.cos((((s + n) / 2) * Math.PI) / 180));
  extentKm.set(a, km);
  return km;
}

export function airportMinZoom(p: AeroPoint): number {
  switch (p.typeId) {
    case 3: return 6; // International
    case 0: case 9: case 5: return 8; // Airport / IFR / Military aerodrome
    case 2: case 7: case 4: return 9; // Airfield civil / Heliport / Heliport military
    default: return 11; // glider / ultralight / water / strips / altiport / closed
  }
}

export const RC_MIN_ZOOM = 12;
const OBSTACLE_MIN_ZOOM = 12;
const OBSTACLE_TALL_MIN_ZOOM = 10; // height ≥ 150 m (e.g. tall masts) — show a bit earlier

export function obstacleMinZoom(p: AeroPoint): number {
  return p.heightM != null && p.heightM >= 150 ? OBSTACLE_TALL_MIN_ZOOM : OBSTACLE_MIN_ZOOM;
}

/** Short info line for a point feature (popup / nearby list). */
export function aeroPointInfo(p: AeroPoint): string {
  const parts: string[] = [];
  if (p.kind === 'obstacle') parts.push(p.heightM != null ? `${Math.round(p.heightM)} m AGL` : 'height n/a');
  if (p.subtype) parts.push(p.subtype);
  if (p.kind === 'obstacle' && p.extra.operator) parts.push(p.extra.operator);
  if (p.kind === 'rc' && p.extra.permittedAltitude) parts.push(`max ${p.extra.permittedAltitude} m`);
  if (p.kind === 'rc' && p.extra.operator) parts.push(p.extra.operator);
  return parts.join(' · ');
}
