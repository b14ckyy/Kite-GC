// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// Online provider catalog (Dev-Docs active/PROVIDER_CATALOG.md): the backend fetches, validates and caches
// the list; this store mirrors its maps into the provider registry as `catalog:<id>` and its ADS-B feeds
// into the radar config. The catalog never switches a feed on: only the user (or a Kite default) does.

import { derived, get, writable } from 'svelte/store';
import { invoke } from '@tauri-apps/api/core';
import { settings, type CatalogProviderSettings, type CatalogSettings } from '$lib/stores/settings';
import {
  CATALOG_PROVIDER_PREFIX,
  MAP_PROVIDERS,
  catalogMapUse,
  catalogProvider,
  setCatalogProviders,
  type CatalogMapSpec,
  type CatalogMapUse,
} from '$lib/config/mapProviders';

export type CatalogSource = 'network' | 'cache' | 'frozen' | 'none';

export interface CatalogAdsbSpec {
  id: string;
  name: string;
  url: string;
  format: string;
  /** This Kite decodes `format`. */
  supported: boolean;
  minPollSec: number | null;
  terms: string | null;
  status: 'online' | 'offline';
  note: string | null;
  replacedBy: string | null;
}

interface CatalogReply {
  source: CatalogSource;
  /** The file's own date, as written there. */
  updated: string | null;
  /** When Kite downloaded this copy (ms); null for a frozen copy or none. */
  fetchedAt: number | null;
  maps: CatalogMapSpec[];
  adsb: CatalogAdsbSpec[];
  /** Why the last fetch failed (English, from the backend). */
  error: string | null;
}

export interface ProviderCatalogState extends CatalogReply {
  /** The first answer has arrived: until then a persisted `catalog:` id waits instead of falling back. */
  loaded: boolean;
  busy: boolean;
}

export const providerCatalog = writable<ProviderCatalogState>({
  loaded: false,
  busy: false,
  source: 'none',
  updated: null,
  fetchedAt: null,
  maps: [],
  adsb: [],
  error: null,
});

/** Feeds on by default, keyed by catalog id — a Kite decision, never one of the file. */
const ADSB_DEFAULT_ON: ReadonlySet<string> = new Set(['adsb.fi']);

/** The stored state of one entry (own properties only: the ids come from a downloaded file). */
export function catalogChoice(cs: CatalogSettings, id: string): CatalogProviderSettings | undefined {
  return Object.hasOwn(cs.providers, id) ? cs.providers[id] : undefined;
}

/** i18n key of a map entry's state (Settings rows and the map selector). */
export const CATALOG_MAP_USE_LABEL: Record<CatalogMapUse, string> = {
  ok: 'settings.catalog.stateOk',
  offline: 'settings.catalog.stateOffline',
  needsKey: 'settings.catalog.stateNeedsKey',
  invalid: 'settings.catalog.stateInvalid',
};

export type CatalogFeedUse = 'ok' | 'offline' | 'unsupported';

export function catalogFeedUse(f: CatalogAdsbSpec): CatalogFeedUse {
  if (f.status !== 'online') return 'offline';
  return f.supported ? 'ok' : 'unsupported';
}

export function catalogFeedEnabled(f: CatalogAdsbSpec, cs: CatalogSettings): boolean {
  return catalogChoice(cs, f.id)?.enabled ?? ADSB_DEFAULT_ON.has(f.id);
}

type FetchMode = 'never' | 'due' | 'now';

async function load(fetch: FetchMode): Promise<void> {
  providerCatalog.update((s) => ({ ...s, busy: true }));
  try {
    const r = await invoke<CatalogReply>('provider_catalog_get', { fetch });
    // A failed fetch with no copy on disk must not empty a list that is in use.
    if (r.error && r.source === 'none') {
      providerCatalog.update((s) => ({ ...s, loaded: true, busy: false, error: r.error }));
    } else {
      providerCatalog.set({ ...r, loaded: true, busy: false });
    }
  } catch (e) {
    console.warn('[catalog] load failed:', e);
    providerCatalog.update((s) => ({ ...s, loaded: true, busy: false, error: e instanceof Error ? e.message : String(e) }));
  }
}

// One request at a time, so the last one asked for is the last one to land.
let chain: Promise<void> = Promise.resolve();
let firstLoad: Promise<void> | null = null;

function queue(fetch: FetchMode): Promise<void> {
  // Checked when its turn comes: the switch may have gone off while an earlier load was running.
  chain = chain.then(() => load(fetch === 'due' && !get(settings).catalog.enabled ? 'never' : fetch));
  return chain;
}

/** Serve the cached or frozen copy once, without network (no-op once loaded). */
export function ensureProviderCatalogLoaded(): Promise<void> {
  if (get(providerCatalog).loaded) return Promise.resolve();
  firstLoad ??= queue('never');
  return firstLoad;
}

/** App start (main window): the local copy first, then a fetch when the setting is on and one is due. */
export async function startProviderCatalog(): Promise<void> {
  await ensureProviderCatalogLoaded();
  if (get(settings).catalog.enabled) await queue('due');
}

/** Settings → Refresh. */
export function refreshProviderCatalog(): Promise<void> {
  return queue('now');
}

export function setProviderCatalogEnabled(on: boolean): void {
  settings.update((s) => ({ ...s, catalog: { ...s.catalog, enabled: on } }));
  if (on) void queue('due');
}

export function patchCatalogChoice(id: string, patch: Partial<CatalogProviderSettings>): void {
  settings.update((s) => {
    const prev = catalogChoice(s.catalog, id) ?? {};
    return { ...s, catalog: { ...s.catalog, providers: { ...s.catalog.providers, [id]: { ...prev, ...patch } } } };
  });
}

let syncedMaps: CatalogMapSpec[] | null = null;
let syncedSettings: CatalogSettings | null = null;

/** Mirror the usable maps into the provider registry. Idempotent per input, so `watchMapProvider` can
 *  call it before resolving an id whatever order the subscribers run in. */
export function syncCatalogRegistry(maps: CatalogMapSpec[], cs: CatalogSettings): void {
  if (maps === syncedMaps && cs === syncedSettings) return;
  syncedMaps = maps;
  syncedSettings = cs;
  // replacedBy only redirects an entry that is no longer online, and only to a map that exists.
  const redirects: Record<string, string> = {};
  for (const m of maps) {
    if (m.status === 'online' || !m.replacedBy) continue;
    const target = maps.some((x) => x.id === m.replacedBy)
      ? `${CATALOG_PROVIDER_PREFIX}${m.replacedBy}`
      : MAP_PROVIDERS.some((p) => p.id === m.replacedBy) ? m.replacedBy : null;
    if (target) redirects[`${CATALOG_PROVIDER_PREFIX}${m.id}`] = target;
  }
  const usable = maps.filter((m) => catalogMapUse(m, catalogChoice(cs, m.id)) === 'ok');
  setCatalogProviders(usable.map((m) => catalogProvider(m, catalogChoice(cs, m.id))), redirects);
}

providerCatalog.subscribe((c) => syncCatalogRegistry(c.maps, get(settings).catalog));
settings.subscribe((s) => syncCatalogRegistry(get(providerCatalog).maps, s.catalog));

/** The usable catalog feeds as radar online providers. Re-emits on every settings write: compare before acting. */
export const catalogAdsbFeeds = derived([providerCatalog, settings], ([c, s]) =>
  c.adsb
    .filter((f) => catalogFeedUse(f) === 'ok')
    .map((f) => ({ name: f.name, url: f.url, enabled: catalogFeedEnabled(f, s.catalog) })),
);
