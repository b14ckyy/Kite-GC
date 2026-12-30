<!--
  SPDX-License-Identifier: GPL-3.0-or-later
  Copyright (C) 2026 Marc Hoffmann (b14ckyy)
-->

<script lang="ts">
  // Settings → Map → Online provider catalog: the fetch switch, where the list came from, and one row per map
  // entry with its key and layer switches. The catalog's ADS-B feeds are switched in the Radar panel.
  import { t, locale } from 'svelte-i18n';
  import { openUrl } from '@tauri-apps/plugin-opener';
  import { settings } from '$lib/stores/settings';
  import {
    providerCatalog, catalogChoice, patchCatalogChoice, refreshProviderCatalog, setProviderCatalogEnabled,
    CATALOG_MAP_USE_LABEL,
  } from '$lib/stores/providerCatalog';
  import { catalogMapUse, catalogLayerOn, type CatalogMapSpec } from '$lib/config/mapProviders';
  import Button from '$lib/components/panel/Button.svelte';
  import Toggle from '$lib/components/panel/Toggle.svelte';

  const cat = $derived($providerCatalog);
  const cs = $derived($settings.catalog);
  /** The entry whose key / layer settings are unfolded. */
  let openId = $state<string | null>(null);

  const fmtTime = (ms: number) =>
    new Date(ms).toLocaleString($locale ?? undefined, { dateStyle: 'medium', timeStyle: 'short' });

  const sourceText = $derived.by(() => {
    const when = cat.fetchedAt != null ? fmtTime(cat.fetchedAt) : '';
    const head =
      cat.source === 'network' ? $t('settings.catalog.sourceNetwork', { values: { time: when } })
      : cat.source === 'cache' ? $t('settings.catalog.sourceCache', { values: { time: when } })
      : cat.source === 'frozen' ? $t('settings.catalog.sourceFrozen')
      : cat.loaded ? $t('settings.catalog.sourceNone') : '';
    return cat.updated ? `${head} · ${$t('settings.catalog.listDate', { values: { date: cat.updated } })}` : head;
  });

  function openLink(url: string) {
    void openUrl(url).catch((e) => console.warn('[catalog] opening a link failed:', e));
  }

  function saveKey(m: CatalogMapSpec, e: Event) {
    patchCatalogChoice(m.id, { key: (e.target as HTMLInputElement).value.trim() || undefined });
  }

  function setLayer(m: CatalogMapSpec, layerId: string, on: boolean) {
    patchCatalogChoice(m.id, { layers: { ...(catalogChoice(cs, m.id)?.layers ?? {}), [layerId]: on } });
  }
</script>

<div class="cat-line" title={$t('settings.catalog.fetchHint')}>
  <label class="cat-label" for="catalog-fetch">{$t('settings.catalog.fetch')}</label>
  <Toggle checked={cs.enabled} id="catalog-fetch" onchange={setProviderCatalogEnabled} />
</div>
<div class="cat-line">
  <span class="cat-status">{sourceText}</span>
  <Button variant="standard" size="sm" icon="refresh" disabled={cat.busy || !cs.enabled || cat.source === 'frozen'}
    onclick={() => void refreshProviderCatalog()}>
    {cat.busy ? $t('settings.catalog.refreshing') : $t('settings.catalog.refresh')}
  </Button>
</div>
{#if cat.source === 'frozen'}<p class="cat-hint">{$t('settings.catalog.frozenHint')}</p>{/if}
{#if cat.error}<span class="cat-err">{$t('settings.catalog.fetchError', { values: { error: cat.error } })}</span>{/if}

{#each cat.maps as m (m.id)}
  {@const choice = catalogChoice(cs, m.id)}
  {@const use = catalogMapUse(m, choice)}
  {@const terms = m.terms}
  {@const keyHelp = m.keyHelp}
  {@const expandable = m.status === 'online' && (m.needsKey || m.layers.length > 0)}
  {@const replacement = m.status === 'online' ? null : cat.maps.find((x) => x.id === m.replacedBy)}
  <div class="cat-row" class:cat-off={use === 'offline'}>
    <div class="cat-head">
      <div class="cat-text">
        <span class="cat-name">{m.name}</span>
        {#if m.region}<span class="cat-sub">{m.region}</span>{/if}
      </div>
      {#if terms}
        <button type="button" class="cat-link" onclick={() => openLink(terms)}>{$t('settings.catalog.terms')}</button>
      {/if}
      <span class="cat-state cat-state-{use}">{$t(CATALOG_MAP_USE_LABEL[use])}</span>
      {#if expandable}
        <Button variant="standard" size="sm" icon="settings" active={openId === m.id}
          title={$t('settings.catalog.details')} onclick={() => (openId = openId === m.id ? null : m.id)} />
      {/if}
    </div>
    {#if use === 'offline' && (m.note || replacement)}
      <span class="cat-note">
        {m.note ?? ''}{#if replacement}{m.note ? ' · ' : ''}{$t('settings.catalog.replacedBy', { values: { name: replacement.name } })}{/if}
      </span>
    {/if}
    {#if expandable && openId === m.id}
      {#if m.needsKey}
        <div class="cat-line">
          <label class="cat-label" for="catalog-key-{m.id}">{$t('settings.catalog.key')}</label>
          <input id="catalog-key-{m.id}" class="cat-input" type="password" autocomplete="off"
            placeholder={$t('settings.catalog.keyPlaceholder')} value={choice?.key ?? ''} onchange={(e) => saveKey(m, e)} />
        </div>
        <p class="cat-hint">
          {$t('settings.catalog.keyHint')}
          {#if keyHelp}<button type="button" class="cat-link" onclick={() => openLink(keyHelp)}>{$t('settings.catalog.getKey')}</button>{/if}
        </p>
      {/if}
      {#each m.layers as l (l.id)}
        <div class="cat-line cat-indent">
          <label class="cat-label" for="catalog-layer-{m.id}-{l.id}">{l.name}</label>
          <Toggle checked={catalogLayerOn(l, choice)} id="catalog-layer-{m.id}-{l.id}" onchange={(c) => setLayer(m, l.id, c)} />
        </div>
      {/each}
    {/if}
  </div>
{/each}

<style>
  .cat-line { display: flex; justify-content: space-between; align-items: center; gap: 8px; padding: 6px 0; }
  .cat-indent { padding-left: 16px; }
  .cat-label { font-size: 12px; color: #e0e0e0; }
  .cat-status { flex: 1; min-width: 0; font-size: 11px; color: #949494; overflow: hidden; text-overflow: ellipsis; }
  .cat-hint { font-size: 11px; color: #9a9a9a; line-height: 1.45; margin: 4px 0 0 0; }
  .cat-err { font-size: 11px; color: #d40000; }
  .cat-input {
    flex: 1;
    min-width: 0;
    max-width: 220px;
    height: 28px;
    padding: 0 8px;
    background: #434343;
    border: 1px solid #555;
    border-radius: 4px;
    color: #e0e0e0;
    font-size: 12px;
  }

  /* Rows as in the custom online provider list. */
  .cat-row { display: flex; flex-direction: column; padding: 4px 2px; border-bottom: 1px solid #272727; }
  .cat-row:last-child { border-bottom: none; }
  .cat-head { display: flex; align-items: center; gap: 6px; min-height: 36px; }
  .cat-text { flex: 1; min-width: 0; display: flex; flex-direction: column; }
  .cat-name, .cat-sub { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .cat-name { font-size: 13px; color: #e0e0e0; }
  .cat-sub { font-size: 11px; color: #949494; }
  .cat-off .cat-name, .cat-off .cat-sub { opacity: 0.45; }
  .cat-note { font-size: 11px; color: #949494; font-style: italic; padding-bottom: 2px; }
  .cat-link {
    background: none;
    border: none;
    padding: 0;
    color: #37a8db;
    font-size: 11px;
    cursor: pointer;
    font-family: inherit;
  }
  .cat-link:hover { text-decoration: underline; }
  .cat-state { flex-shrink: 0; font-size: 11px; color: #949494; }
  .cat-state-ok { color: #59aa29; }
  .cat-state-needsKey, .cat-state-invalid { color: #e8a317; }
</style>
