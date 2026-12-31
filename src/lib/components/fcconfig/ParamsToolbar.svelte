<!--
  SPDX-License-Identifier: GPL-3.0-or-later
  Copyright (C) 2026 Marc Hoffmann (b14ckyy)
-->

<script lang="ts">
  // Search, filter switches, count and the read buttons of the Parameters tab; the read progress below them.
  import { t } from 'svelte-i18n';
  import Button from '$lib/components/panel/Button.svelte';
  import Toggle from '$lib/components/panel/Toggle.svelte';
  import ProgressBar from '$lib/components/panel/ProgressBar.svelte';
  import { fcParams, fcParamsLock, fcParamsView } from '$lib/stores/fcConfig';
  import { cancelLoad, reload } from '$lib/controllers/fcConfig';
  import { helperFor } from '$lib/helpers/fcconfig/system';

  let {
    shown,
    defaultsKnown,
  }: {
    shown: number;
    defaultsKnown: boolean;
  } = $props();

  const st = $derived($fcParams);
  const lazy = $derived(st.system ? helperFor(st.system).load === 'lazy' : false);
  const load = $derived(st.load);
  const pct = $derived(load && load.total > 0 ? (load.done / load.total) * 100 : null);
</script>

<div class="ptb">
  <div class="ptb-search">
    <input
      type="text"
      class="ptb-input"
      placeholder={$t('fcConfig.params.search')}
      value={$fcParamsView.search}
      oninput={(e) => fcParamsView.update((v) => ({ ...v, search: e.currentTarget.value }))}
    />
    {#if $fcParamsView.search}
      <button type="button" class="ptb-clear" title={$t('fcConfig.params.searchClear')} onclick={() => fcParamsView.update((v) => ({ ...v, search: '' }))}>✕</button>
    {/if}
  </div>

  <div class="ptb-switch">
    <Toggle checked={$fcParamsView.modifiedOnly} onchange={(c) => fcParamsView.update((v) => ({ ...v, modifiedOnly: c }))} />
    <span>{$t('fcConfig.params.modifiedOnly')}</span>
  </div>
  {#if defaultsKnown}
    <div class="ptb-switch">
      <Toggle checked={$fcParamsView.nonDefaultOnly} onchange={(c) => fcParamsView.update((v) => ({ ...v, nonDefaultOnly: c }))} />
      <span>{$t('fcConfig.params.nonDefaultOnly')}</span>
    </div>
  {/if}

  <span class="ptb-count">{$t('fcConfig.params.count', { values: { shown, total: st.names.length } })}</span>
  <span class="ptb-spacer"></span>

  {#if st.names.length > 0 && !load}
    <Button variant="data" icon={lazy && !st.complete ? 'download' : 'refresh'} disabled={$fcParamsLock != null} onclick={reload}>
      {lazy && !st.complete ? $t('fcConfig.params.loadAll') : $t('fcConfig.params.reload')}
    </Button>
  {/if}
</div>

{#if load}
  <div class="ptb-progress">
    <ProgressBar
      value={pct}
      label={$t('fcConfig.params.loading')}
      counter={load.total > 0 ? $t('fcConfig.params.progress', { values: { done: load.done, total: load.total } }) : ''}
    />
    <Button size="sm" variant="standard" icon="close" onclick={cancelLoad}>{$t('fcConfig.params.cancel')}</Button>
  </div>
{/if}

<style>
  .ptb {
    display: flex;
    align-items: center;
    gap: 14px;
    flex-wrap: wrap;
    flex-shrink: 0;
  }
  .ptb-search {
    display: flex;
    align-items: center;
    gap: 4px;
    width: 280px;
  }
  .ptb-input {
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
  .ptb-input:focus { border-color: #37a8db; outline: none; }
  .ptb-clear {
    background: none;
    border: none;
    color: #777;
    cursor: pointer;
    font-size: 13px;
    padding: 2px 4px;
    line-height: 1;
  }
  .ptb-clear:hover { color: #e0e0e0; }
  .ptb-switch {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 12px;
    color: #cfcfcf;
  }
  .ptb-count {
    font-size: 12px;
    color: #949494;
    font-variant-numeric: tabular-nums;
  }
  .ptb-spacer { flex: 1; }
  .ptb-progress {
    display: flex;
    align-items: flex-end;
    gap: 10px;
    flex-shrink: 0;
  }
  .ptb-progress > :global(.kpb) { flex: 1; }
</style>
