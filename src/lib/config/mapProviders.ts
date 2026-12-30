// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// Map tile provider definitions for Leaflet
// The built-ins are free and keyless; keyed sources come from the provider catalog or the user online
// maps further down.

import { customLayerZoom, validateTileTemplate } from "$lib/helpers/tileTemplate";

export interface MapProvider {
  id: string;
  label: string;
  url: string;
  attribution: string;
  maxZoom: number;
  /** Highest zoom the server has real tiles for, when lower than maxZoom — the 2D map enlarges
   *  those tiles above it instead of requesting levels that do not exist. */
  maxNativeZoom?: number;
  /** Max zoom for CesiumJS 3D view — lower than maxZoom for providers with sparse high-zoom coverage */
  cesiumMaxZoom?: number;
  /** Optional overlay layer URLs rendered on top of the base layer (e.g. labels on satellite) */
  overlays?: { url: string; attribution: string; maxZoom: number; maxNativeZoom?: number; cesiumMaxZoom?: number }[];
  /** True when the base imagery is dark (satellite, dark theme) — used for UI contrast */
  dark?: boolean;
  /** Run over-zoom placeholder detection on this base layer (ESRI satellite
   *  returns a fixed blank tile instead of a 404 above the available zoom). */
  detectPlaceholders?: boolean;
  /** Set on a custom (local tile folder) map — see `src/lib/stores/customMaps.ts`. */
  custom?: CustomMapSpec;
  /** Tile pixel size, set on a user online map only (others are 256). `maxZoom` is then the highest
   *  URL level, not the highest map zoom. */
  tileSize?: UserTileSize;
}

/** A custom map: one folder under the custom-map root, holding XYZ tiles from `minZoom` to `maxZoom`
 *  (FILE levels — the folder names; the 2D map shows them shifted by the tile size, see
 *  `customLayerZoom`). */
export interface CustomMapSpec {
  /** Folder name (= label and the part after `custom:` in the provider id). */
  name: string;
  minZoom: number;
  maxZoom: number;
  /** Tile pixel size detected by the backend from one tile's header — one size for the whole map. */
  tileSize: UserTileSize;
}

export const MAP_PROVIDERS: MapProvider[] = [
  {
    id: "osm",
    label: "OpenStreetMap",
    url: "https://{s}.tile.openstreetmap.org/{z}/{x}/{y}.png",
    attribution:
      '&copy; <a href="https://www.openstreetmap.org/copyright">OpenStreetMap</a> contributors',
    maxZoom: 19,
  },
  {
    id: "esri-street",
    label: "ESRI World Street Map",
    url: "https://server.arcgisonline.com/ArcGIS/rest/services/World_Street_Map/MapServer/tile/{z}/{y}/{x}",
    attribution:
      '&copy; <a href="https://www.esri.com/">Esri</a> &mdash; Sources: Esri, DeLorme, NAVTEQ',
    maxZoom: 20,
    cesiumMaxZoom: 17,
  },
  {
    id: "esri-satellite",
    label: "ESRI World Imagery",
    url: "https://server.arcgisonline.com/ArcGIS/rest/services/World_Imagery/MapServer/tile/{z}/{y}/{x}",
    attribution:
      '&copy; <a href="https://www.esri.com/">Esri</a> &mdash; Sources: Esri, Maxar, Earthstar Geographics',
    maxZoom: 20,
    // 3D may use all 20 levels: placeholder detection falls back per region.
    cesiumMaxZoom: 20,
    dark: true,
    detectPlaceholders: true,
  },
  {
    id: "esri-hybrid",
    label: "ESRI Hybrid",
    url: "https://server.arcgisonline.com/ArcGIS/rest/services/World_Imagery/MapServer/tile/{z}/{y}/{x}",
    attribution:
      '&copy; <a href="https://www.esri.com/">Esri</a> &mdash; Sources: Esri, Maxar, Earthstar Geographics',
    maxZoom: 20,
    // 3D may use all 20 levels: placeholder detection falls back per region.
    cesiumMaxZoom: 20,
    dark: true,
    detectPlaceholders: true,
    // Labels go as deep in 3D as the imagery under them: a lower cap draws them enlarged over sharp tiles.
    overlays: [
      {
        url: "https://server.arcgisonline.com/ArcGIS/rest/services/Reference/World_Boundaries_and_Places/MapServer/tile/{z}/{y}/{x}",
        attribution: "",
        maxZoom: 20,
        cesiumMaxZoom: 20,
      },
      {
        url: "https://server.arcgisonline.com/ArcGIS/rest/services/Reference/World_Transportation/MapServer/tile/{z}/{y}/{x}",
        attribution: "",
        maxZoom: 20,
        cesiumMaxZoom: 20,
      },
    ],
  },
  {
    // Successor of the removed cartodb-dark (REPLACED_PROVIDER_IDS): CARTO's servers require an API key.
    id: "esri-dark",
    label: "ESRI Dark Gray",
    url: "https://server.arcgisonline.com/ArcGIS/rest/services/Canvas/World_Dark_Gray_Base/MapServer/tile/{z}/{y}/{x}",
    attribution:
      '&copy; <a href="https://www.esri.com/">Esri</a> &mdash; Sources: Esri, HERE, Garmin, &copy; OpenStreetMap contributors',
    // Real tiles end at z16; above that the server sends a "Map data not yet available" image.
    maxZoom: 20,
    maxNativeZoom: 16,
    cesiumMaxZoom: 16,
    dark: true,
    overlays: [
      {
        url: "https://server.arcgisonline.com/ArcGIS/rest/services/Canvas/World_Dark_Gray_Reference/MapServer/tile/{z}/{y}/{x}",
        attribution: "",
        maxZoom: 20,
        maxNativeZoom: 16,
        cesiumMaxZoom: 16,
      },
    ],
  },
];

/** Provider ids of earlier versions that no longer exist → their replacement. */
const REPLACED_PROVIDER_IDS: Record<string, string> = {
  "cartodb-dark": "esri-dark",
  opentopomap: "catalog:opentopomap",
};

/** The id to use for a stored provider id (maps removed providers to their replacement). */
export function currentProviderId(id: string): string {
  return Object.hasOwn(REPLACED_PROVIDER_IDS, id) ? REPLACED_PROVIDER_IDS[id] : id;
}

export const DEFAULT_PROVIDER_ID = "osm";

// ── Custom maps (dynamic entries, desktop only) ─────────────────────────────────────────────────
// The static list above never changes; the custom maps found in the custom-map folder are kept in
// this registry (filled by `stores/customMaps.ts` after each scan) and resolved by the same lookup.

/** Provider-id prefix of a custom map: `custom:<folder name>`. */
export const CUSTOM_PROVIDER_PREFIX = "custom:";
/** Pseudo URL scheme the tile loader routes to the local-file command instead of the network. */
export const CUSTOM_TILE_SCHEME = "custom://";

let customProviders: MapProvider[] = [];

export function isCustomProviderId(id: string): boolean {
  return id.startsWith(CUSTOM_PROVIDER_PREFIX);
}

/** Pseudo URL template of a custom map's tiles (the folder name is URI-encoded, so a `{`, `/` or `%`
 *  in it cannot collide with the placeholders or the path). */
export function customTileTemplate(name: string): string {
  return `${CUSTOM_TILE_SCHEME}${encodeURIComponent(name)}/{z}/{x}/{y}`;
}

/** True for a custom map's (template or filled-in) tile URL — local, never cached in IndexedDB. */
export function isCustomTileUrl(url: string): boolean {
  return url.startsWith(CUSTOM_TILE_SCHEME);
}

/** Parse a filled-in custom tile URL (`custom://<map>/<z>/<x>/<y>`); `null` if it is not one. */
export function parseCustomTileUrl(url: string): { map: string; z: number; x: number; y: number } | null {
  if (!url.startsWith(CUSTOM_TILE_SCHEME)) return null;
  const parts = url.slice(CUSTOM_TILE_SCHEME.length).split("/");
  if (parts.length !== 4) return null;
  const [z, x, y] = parts.slice(1).map((p) => (/^\d+$/.test(p) ? Number(p) : NaN));
  if (!Number.isInteger(z) || !Number.isInteger(x) || !Number.isInteger(y)) return null;
  let map: string;
  try { map = decodeURIComponent(parts[0]); } catch { return null; }
  return map ? { map, z, x, y } : null;
}

/** Provider entry of a custom map (no attribution). 2D zoom reaches the higher of 20 and two zooms above the
 *  map's top native level (Leaflet scales the top level up, `maxNativeZoom`); 3D stops at the highest level
 *  that exists (Cesium levels are file levels; the tile size goes in as `tileWidth`/`tileHeight`). */
export function customProvider(spec: CustomMapSpec): MapProvider {
  return {
    id: `${CUSTOM_PROVIDER_PREFIX}${spec.name}`,
    label: spec.name,
    url: customTileTemplate(spec.name),
    attribution: "",
    maxZoom: customLayerZoom(spec.maxZoom, spec.tileSize).maxZoom,
    cesiumMaxZoom: spec.maxZoom,
    custom: spec,
  };
}

/** Replace the registered custom maps (called by the custom-map store after a scan). */
export function setCustomProviders(list: MapProvider[]): void {
  customProviders = list;
}

/** The registered custom maps, in folder-name order. */
export function getCustomProviders(): MapProvider[] {
  return customProviders;
}

// ── User online maps (dynamic entries, all platforms) ── URL templates the user added (Settings → Custom
// Online Provider), persisted in `settings.userMapProviders` and mirrored here by `stores/userMaps.ts`; tiles
// take the normal online path (backend `fetch_tile` + IndexedDB cache).

/** Provider-id prefix of a user online map: `user:<stable id>` (the id survives a rename). */
export const USER_PROVIDER_PREFIX = "user:";

/** A user online map as persisted in the settings. `url` is a Leaflet-style template; an API key is
 *  simply part of it — never log it (log the provider id / name instead). */
export interface UserMapSpec {
  /** Stable id, generated on creation (the part after `user:` in the provider id). */
  id: string;
  name: string;
  url: string;
  maxZoom: number;
  /** Plain text (escaped before it reaches the attribution control). '' = none. */
  attribution: string;
  /** Pixel size of one tile as the service delivers it. `maxZoom` stays the highest `{z}` in the URL;
   *  the 2D layer shifts its levels to fit (see `providerLayerOptions`). Older entries load as 256. */
  tileSize: UserTileSize;
}

/** Tile pixel sizes a user online map can declare. */
export const USER_TILE_SIZES = [128, 256, 512] as const;
export type UserTileSize = (typeof USER_TILE_SIZES)[number];

/** The supported tile size nearest to `n` on a log scale (100 → 128, 300 → 256, 400 → 512); 256 for
 *  anything that is not a positive number (an entry stored before the field existed). */
export function normalizeTileSize(n: unknown): UserTileSize {
  if (typeof n !== "number" || !Number.isFinite(n) || n <= 0) return 256;
  const exp = Math.max(7, Math.min(9, Math.round(Math.log2(n))));
  return (1 << exp) as UserTileSize;
}

let userProviders: MapProvider[] = [];

export function isUserProviderId(id: string): boolean {
  return id.startsWith(USER_PROVIDER_PREFIX);
}

export function userProviderId(spec: UserMapSpec): string {
  return `${USER_PROVIDER_PREFIX}${spec.id}`;
}

function escapeHtml(s: string): string {
  return s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
}

/** Build the provider entry of a user online map. The attribution is the user's plain text — Leaflet
 *  and Cesium render credits as HTML, so it is escaped. */
export function userProvider(spec: UserMapSpec): MapProvider {
  return {
    id: userProviderId(spec),
    label: spec.name,
    url: spec.url,
    attribution: escapeHtml(spec.attribution),
    maxZoom: spec.maxZoom,
    tileSize: spec.tileSize,
  };
}

/** Replace the registered user online maps (called by the user-map store on every list change). */
export function setUserProviders(list: MapProvider[]): void {
  userProviders = list;
}

// ── Provider catalog (dynamic entries, all platforms) ── maps from the online catalog, mirrored here by
// `stores/providerCatalog.ts`; only usable entries are registered, so an offline or keyless one falls back.

/** Provider-id prefix of a catalog map: `catalog:<entry id>`. */
export const CATALOG_PROVIDER_PREFIX = "catalog:";

export interface CatalogLayerSpec {
  id: string;
  name: string;
  url: string;
  attribution: string;
  default: boolean;
}

/** A catalog map entry as the backend validated it (https only, known placeholders, zoom ranges). */
export interface CatalogMapSpec {
  id: string;
  name: string;
  url: string;
  /** Plain text, escaped before it reaches the attribution control. */
  attribution: string;
  terms: string | null;
  region: string | null;
  maxZoom: number;
  maxNativeZoom: number | null;
  cesiumMaxZoom: number | null;
  tileSize: UserTileSize;
  dark: boolean;
  needsKey: boolean;
  keyHelp: string | null;
  layers: CatalogLayerSpec[];
  status: "online" | "offline";
  note: string | null;
  replacedBy: string | null;
}

/** The user's stored state of one catalog map. The key ends up in tile URLs: never log it. */
export interface CatalogMapChoice {
  key?: string;
  layers?: Record<string, boolean>;
}

export type CatalogMapUse = "ok" | "offline" | "needsKey" | "invalid";

let catalogProviders: MapProvider[] = [];
let catalogRedirects: Record<string, string> = {};

export function isCatalogProviderId(id: string): boolean {
  return id.startsWith(CATALOG_PROVIDER_PREFIX);
}

function fillKey(template: string, key: string): string {
  return template.split("{key}").join(encodeURIComponent(key));
}

/** Whether an entry can be selected; `invalid` = its template with the key filled in would break the map. */
export function catalogMapUse(spec: CatalogMapSpec, choice: CatalogMapChoice | undefined): CatalogMapUse {
  if (spec.status !== "online") return "offline";
  const key = choice?.key ?? "";
  if (spec.needsKey && !key) return "needsKey";
  return validateTileTemplate(fillKey(spec.url, key)) === null ? "ok" : "invalid";
}

export function catalogLayerOn(layer: CatalogLayerSpec, choice: CatalogMapChoice | undefined): boolean {
  const stored = choice?.layers;
  return stored && Object.hasOwn(stored, layer.id) ? stored[layer.id] : layer.default;
}

/** Provider entry of a usable catalog map: key filled in, the enabled layers as overlays. A tile size
 *  other than 256 takes the user-map level shift (`providerLayerOptions`). */
export function catalogProvider(spec: CatalogMapSpec, choice: CatalogMapChoice | undefined): MapProvider {
  const key = choice?.key ?? "";
  const zoom = {
    maxZoom: spec.maxZoom,
    maxNativeZoom: spec.maxNativeZoom ?? undefined,
    cesiumMaxZoom: spec.cesiumMaxZoom ?? undefined,
  };
  const overlays = spec.layers
    .filter((l) => catalogLayerOn(l, choice))
    .map((l) => ({ url: fillKey(l.url, key), attribution: escapeHtml(l.attribution), ...zoom }))
    .filter((o) => validateTileTemplate(o.url) === null);
  return {
    id: `${CATALOG_PROVIDER_PREFIX}${spec.id}`,
    label: spec.name,
    url: fillKey(spec.url, key),
    attribution: escapeHtml(spec.attribution),
    ...zoom,
    dark: spec.dark || undefined,
    overlays: overlays.length > 0 ? overlays : undefined,
    tileSize: spec.tileSize !== 256 ? spec.tileSize : undefined,
  };
}

/** Replace the registered catalog maps and the redirects of replaced entries (`catalog:<id>` → id). */
export function setCatalogProviders(list: MapProvider[], redirects: Record<string, string>): void {
  catalogProviders = list;
  catalogRedirects = redirects;
}

/** Resolve a provider id — built-in, user online map, catalog or custom. An unknown id (e.g. a custom map
 *  whose folder is gone, a deleted user map, an offline catalog entry) falls back to the first built-in. */
export function getProviderById(id: string): MapProvider {
  let current = currentProviderId(id);
  // Bounded: a replacedBy loop in the file must not hang the lookup.
  for (let hop = 0; hop < 4 && Object.hasOwn(catalogRedirects, current); hop++) current = catalogRedirects[current];
  return (
    MAP_PROVIDERS.find((p) => p.id === current) ??
    userProviders.find((p) => p.id === current) ??
    catalogProviders.find((p) => p.id === current) ??
    customProviders.find((p) => p.id === current) ??
    MAP_PROVIDERS[0]
  );
}
