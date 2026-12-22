// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// Airspace Manager (aeronautical data) frontend store: the backend `aero_fetch` snapshot and the load
// status the panel shows. See Dev-Docs active/AIRSPACE_MANAGER.md.

import { writable } from 'svelte/store';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';

// ── Types (mirror the Rust `AeroData`) ──────────────────────────────
export interface AltLimit {
  valueM: number;
  datum: string; // "gnd" | "msl" | "std"
  label: string; // "FL90", "1600 ft MSL", "0 GND"
}
export interface Airspace {
  id: string;
  name: string;
  typeId: number;
  typeName: string;
  icaoClass: number;
  icaoClassName: string;
  lower: AltLimit;
  upper: AltLimit;
  /** Outer ring(s), each a list of `[lon, lat]`. */
  outlines: [number, number][][];
}
export interface AeroPoint {
  id: string;
  kind: 'obstacle' | 'airport' | 'rc';
  /** Raw OpenAIP type id (obstacle/airport); null for RC. */
  typeId: number | null;
  subtype: string;
  name: string;
  lat: number;
  lon: number;
  elevationM: number | null;
  heightM: number | null;
  extra: Record<string, string>;
}
export interface AeroData {
  airspaces: Airspace[];
  obstacles: AeroPoint[];
  airports: AeroPoint[];
  rcAirfields: AeroPoint[];
}

export interface AeroCacheStats {
  /** Countries with stored data on disk, sorted. */
  countries: string[];
  airspaces: number;
  obstacles: number;
  airports: number;
  rcAirfields: number;
  total: number;
  diskBytes: number;
  diskFiles: number;
  ageMs: number;
}

/** Why the backend has no (or only part of the) data; mirrors the Rust `AeroIssue`. */
export type AeroIssue = 'keyRejected' | 'rateLimited' | 'offline' | 'noCountry' | 'failed';
/** `aero-progress` event: sent before every OpenAIP page request; `pages` is 0 until the first answer. */
export interface AeroProgress {
  country: string;
  layer: 'airspaces' | 'obstacles' | 'airports' | 'rc';
  page: number;
  pages: number;
}
interface AeroFetchResult {
  data: AeroData;
  countries: string[];
  issue: AeroIssue | null;
  /** Equal revisions of one request carry the same data. */
  revision: number;
}
/** `aero-interim` event: the data the device already holds, sent before the download of a request starts. */
interface AeroInterim {
  requestId: number;
  revision: number;
  data: AeroData;
}
export interface AeroStatus {
  loading: AeroProgress | null;
  issue: AeroIssue | null;
}

const EMPTY: AeroData = { airspaces: [], obstacles: [], airports: [], rcAirfields: [] };

export const aeroData = writable<AeroData>({ ...EMPTY });
export const aeroCacheStats = writable<AeroCacheStats | null>(null);
export const aeroStatus = writable<AeroStatus>({ loading: null, issue: null });

/** A large airport fits the view, a small airfield stays recognisable. */
export const AERO_POINT_ZOOM = 14;

/** What the shown map moves to: a point (`zoom` absent = keep the zoom, at least 11) or a whole airspace.
 *  Every request is a new object, so asking for the same target again moves the map again. */
export type AeroFocus =
  | { kind: 'point'; lat: number; lon: number; zoom?: number }
  | { kind: 'airspace'; id: string };
export const aeroFocus = writable<AeroFocus | null>(null);
export function focusAero(lat: number, lon: number, zoom?: number): void {
  aeroFocus.set({ kind: 'point', lat, lon, zoom });
}

/** Id of the airspace highlighted on the 2D and 3D map (panel list or map popup), null = none. */
export const aeroSelected = writable<string | null>(null);
/** Selects an airspace and has the shown map bring it into view; null clears the selection. */
export function selectAirspace(id: string | null): void {
  aeroSelected.set(id);
  if (id != null) aeroFocus.set({ kind: 'airspace', id });
}

// Per-layer 2D/3D visibility now lives in the persisted settings store (`settings.airspace.layers`,
// type `AeroLayers`) so it survives a restart — see $lib/stores/settings.ts.
// `geozones` (INAV) and `fence` (ArduPilot/PX4) are FC config layers (not OpenAIP data) but share the
// panel's 2D/3D toggle grid, so they live in the same key union (and in `AeroLayers`). They are
// deliberately NOT in `ALL_AERO_LAYERS`, which drives the OpenAIP fetch loops.
export type AeroLayerKey = 'airspaces' | 'geozones' | 'fence' | 'rally' | 'obstacles' | 'airports' | 'rc';

/** Layer keys to fetch (the backend understands airspaces/obstacles/airports/rc). */
export const ALL_AERO_LAYERS: AeroLayerKey[] = ['airspaces', 'obstacles', 'airports', 'rc'];

/** Bumped to make the page ask again although reference and key are unchanged. */
export const aeroRetry = writable(0);
// A little over the backend's two minutes before it asks OpenAIP again.
const RETRY_AFTER_MS = 125_000;

export interface AeroCentre { lat: number; lon: number }

/** Debug Monitor (dev builds only): one airspace the 2D map leaves out. */
export interface AeroDebugRow {
  name: string;
  type: string;
  floor: string;
  ceiling: string;
  extentKm: number;
  minZoom: number;
}
/** Debug Monitor (dev builds only): what decided the last 2D airspace draw; null = overlay off. */
export interface AeroDebug {
  zoom: number;
  /** Visible map width; `scale` is the heading-up correction already in it. */
  viewKm: number;
  scale: number;
  sizeLimitKm: number;
  layerOn: boolean;
  loaded: number;
  drawn: number;
  byType: number;
  byZoom: number;
  bySize: number;
  zoomRows: AeroDebugRow[];
  sizeRows: AeroDebugRow[];
}
export const aeroDebug = writable<AeroDebug | null>(null);
/** Debug Monitor (dev builds only): centres of the last request and of the data on the maps. */
export interface AeroDebugFetch {
  requested: { centre: AeroCentre; extra: AeroCentre | null } | null;
  applied: { centre: AeroCentre; extra: AeroCentre | null } | null;
}
export const aeroDebugFetch = writable<AeroDebugFetch>({ requested: null, applied: null });
/** Debug Monitor (dev builds only): the heights the "inside this airspace" hint is judged with. */
export interface AeroDebugUav {
  lat: number; lon: number; altMslM: number | null; altAglM: number | null;
  groundM: number | null; aglFromTerrain: boolean;
}
export const aeroDebugUav = writable<AeroDebugUav | null>(null);
/** Debug Monitor (dev builds only): the last 3D airspace build and the orbit camera's remembered view. */
export interface AeroDebug3d {
  /** Airspaces in range of the reference or containing it, before the cap. */
  candidates: number;
  drawn: number;
  capped: number;
  selected: 'none' | 'drawn' | 'not drawn';
  orbitRangeCapM: number;
  orbitViewRemembered: boolean;
}
export const aeroDebug3d = writable<AeroDebug3d>({
  candidates: 0, drawn: 0, capped: 0, selected: 'none', orbitRangeCapM: 0, orbitViewRemembered: false,
});

let eventListeners: Promise<unknown> | null = null;
const requestCentres = new Map<number, { centre: AeroCentre; extra: AeroCentre | null }>();
let inFlight = 0;
// `aero-interim` reaches every page load of the app: a random start keeps a reloaded page's ids apart.
let lastSeq = Math.floor(Math.random() * 1_000_000) * 1000;
let appliedSeq = 0;
// Newest request whose interim was applied: an older request's answer must not replace it.
let interimSeq = 0;
let interimRevision = -1;

/** Fetch the requested layers around a reference, plus around `extra` when given (the union). A first
 *  load of a country can take minutes; a call that resolves after a newer one is dropped, so the map
 *  always shows the latest reference. */
export async function fetchAero(
  provider: string, apiKey: string, lat: number, lon: number, radiusKm: number, layers: string[],
  extra: AeroCentre | null = null,
): Promise<void> {
  // Events and the command's answer travel separately; a straggler must not revive a finished load.
  eventListeners ??= Promise.all([
    listen<AeroProgress>('aero-progress', (e) => {
      if (inFlight > 0) aeroStatus.update((s) => ({ ...s, loading: e.payload }));
    }),
    listen<AeroInterim>('aero-interim', (e) => {
      const id = e.payload.requestId;
      if (!requestCentres.has(id) || id <= appliedSeq || id <= interimSeq) return;
      interimSeq = id;
      interimRevision = e.payload.revision;
      const c = requestCentres.get(id);
      if (import.meta.env.DEV && c) aeroDebugFetch.update((d) => ({ ...d, applied: c }));
      aeroData.set(e.payload.data);
    }),
  ]).catch((e) => { eventListeners = null; console.warn('aero event listen failed:', e); });
  await eventListeners;
  const seq = ++lastSeq;
  inFlight++;
  const centres = { centre: { lat, lon }, extra };
  requestCentres.set(seq, centres);
  if (import.meta.env.DEV) aeroDebugFetch.update((d) => ({ ...d, requested: centres }));
  try {
    const r = await invoke<AeroFetchResult>('aero_fetch', {
      provider, apiKey, lat, lon, radiusKm, layers, extraLat: extra?.lat ?? null, extraLon: extra?.lon ?? null,
      requestId: seq,
    });
    if (seq > appliedSeq && seq >= interimSeq) {
      appliedSeq = seq;
      if (import.meta.env.DEV) aeroDebugFetch.update((d) => ({ ...d, applied: centres }));
      // A failed download answers with what the interim event already put on the maps.
      if (seq !== interimSeq || r.revision !== interimRevision) aeroData.set(r.data);
      aeroStatus.update((s) => ({ ...s, issue: r.issue }));
      if (r.issue === 'offline' || r.issue === 'rateLimited' || r.issue === 'failed') {
        setTimeout(() => { if (seq === lastSeq) aeroRetry.update((n) => n + 1); }, RETRY_AFTER_MS);
      }
    }
    void refreshAeroCacheStats();
  } catch (e) {
    console.warn('aero_fetch failed:', e);
    if (seq > appliedSeq) {
      appliedSeq = seq;
      aeroStatus.update((s) => ({ ...s, issue: 'failed' }));
    }
  } finally {
    requestCentres.delete(seq);
    if (--inFlight === 0) aeroStatus.update((s) => ({ ...s, loading: null }));
  }
}

/** Takes the data off the maps (overlay or provider switched off); a load still running is dropped. */
export function resetAero(): void {
  appliedSeq = lastSeq;
  if (import.meta.env.DEV) aeroDebugFetch.set({ requested: null, applied: null });
  aeroData.set({ ...EMPTY });
  aeroSelected.set(null);
  aeroStatus.update((s) => ({ ...s, issue: null }));
}

export async function refreshAeroCacheStats(): Promise<void> {
  try { aeroCacheStats.set(await invoke<AeroCacheStats>('aero_cache_stats')); } catch { /* ignore */ }
}

/** Empties RAM and the disk cache (a running load stops first), then has the page load again. */
export async function clearAeroCache(): Promise<void> {
  // Calls started while the clear waits for a running page are newer than it and must still apply.
  const cut = lastSeq;
  try { await invoke('aero_cache_clear'); } catch { /* ignore */ }
  appliedSeq = Math.max(appliedSeq, cut);
  aeroData.set({ ...EMPTY });
  aeroStatus.set({ loading: null, issue: null });
  void refreshAeroCacheStats();
  aeroRetry.update((n) => n + 1);
}
