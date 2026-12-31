<!--
  SPDX-License-Identifier: GPL-3.0-or-later
  Copyright (C) 2026 Marc Hoffmann (b14ckyy)
-->

<script lang="ts">
  // The Parameters tab's controls in the panel header: search, filters and the read button; while a read
  // runs, its progress and Cancel take the button's place. `compact`: icon-only read buttons.
  import { t } from 'svelte-i18n';
  import Button from '$lib/components/panel/Button.svelte';
  import ProgressBar from '$lib/components/panel/ProgressBar.svelte';
  import { fcParams, fcParamsFiltered, fcParamsLock, fcParamsView } from '$lib/stores/fcConfig';
  import { cancelLoad, reload } from '$lib/controllers/fcConfig';
  import { helperFor } from '$lib/helpers/fcconfig/system';

  let { compact = false }: { compact?: boolean } = $props();

  const st = $derived($fcParams);
  const filtered = $derived($fcParamsFiltered);
  const lazy = $derived(st.system ? helperFor(st.system).load === 'lazy' : false);
  const load = $derived(st.load);
  const pct = $derived(load && load.total > 0 ? (load.done / load.total) * 100 : null);
  const counter = $derived(load && load.total > 0 ? $t('fcConfig.params.progress', { values: { done: load.done, total: load.total } }) : '');
  const readLabel = $derived(lazy && !st.complete ? $t('fcConfig.params.loadAll') : $t('fcConfig.params.reload'));

  function toggleModified(): void {
    fcParamsView.update((v) => ({ ...v, modifiedOnly: !v.modifiedOnly }));
  }
  function toggleNonDefault(): void {
    fcParamsView.update((v) => ({ ...v, nonDefaultOnly: !v.nonDefaultOnly }));
  }
</script>

<div class="ph" class:compact>
  <div class="ph-search">
    <input
      type="text"
      class="ph-input"
      placeholder={$t('fcConfig.params.search')}
      value={$fcParamsView.search}
      oninput={(e) => fcParamsView.update((v) => ({ ...v, search: e.currentTarget.value }))}
    />
    {#if $fcParamsView.search}
      <button type="button" class="ph-clear" title={$t('fcConfig.params.searchClear')} onclick={() => fcParamsView.update((v) => ({ ...v, search: '' }))}>✕</button>
    {/if}
  </div>

  <Button variant="mode" active={$fcParamsView.modifiedOnly} pressed={$fcParamsView.modifiedOnly} title={$t('fcConfig.params.unsentTitle')} onclick={toggleModified}>
    {$t('fcConfig.params.unsent')}
  </Button>
  {#if filtered.defaultsKnown}
    <Button variant="mode" active={$fcParamsView.nonDefaultOnly} pressed={$fcParamsView.nonDefaultOnly} title={$t('fcConfig.params.nonDefaultTitle')} onclick={toggleNonDefault}>
      {$t('fcConfig.params.nonDefault')}
    </Button>
  {/if}

  {#if load}
    <div class="ph-progress">
      <ProgressBar value={pct} label={compact ? '' : $t('fcConfig.params.loading')} {counter} />
    </div>
    <Button size="sm" variant="standard" icon="close" title={$t('fcConfig.params.cancel')} onclick={cancelLoad}>
      {#if !compact}{$t('fcConfig.params.cancel')}{/if}
    </Button>
  {:else}
    {#if st.names.length > 0}
      <span class="ph-read">
        <Button variant="data" icon={lazy && !st.complete ? 'download' : 'refresh'} title={readLabel} disabled={$fcParamsLock != null} onclick={reload}>
          {#if !compact}{readLabel}{/if}
        </Button>
      </span>
    {/if}
  {/if}
</div>

<style>
  .ph {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: 12px;
    min-width: 0;
  }
  .ph.compact { gap: 6px; }
  /* Never shrunk or wrapped: the filters and the read button stay whole; the search field gives way. */
  .ph > :global(.kbtn) { flex-shrink: 0; }
  .ph-search {
    display: flex;
    align-items: center;
    gap: 2px;
    flex: 0 1 240px;
    min-width: 90px;
  }
  .ph-input {
    flex: 1;
    min-width: 0;
    height: var(--ctl-h, 28px);
    padding: 0 8px;
    background: #434343;
    border: 1px solid #555;
    border-radius: 4px;
    color: #e0e0e0;
    font-family: inherit;
    font-size: 12px;
  }
  .ph-input:focus { border-color: #37a8db; outline: none; }
  .ph-clear {
    background: none;
    border: none;
    color: #777;
    cursor: pointer;
    font-size: 13px;
    padding: 2px 4px;
    line-height: 1;
  }
  .ph-clear:hover { color: #e0e0e0; }
  .ph-read { display: flex; flex-shrink: 0; }
  .ph.compact .ph-read :global(.kbtn) { width: var(--ctl-h, 28px); padding: 0; }
  .ph-progress { flex: 0 1 180px; min-width: 70px; }
  .ph.compact .ph-progress { flex-basis: 90px; }
</style>
