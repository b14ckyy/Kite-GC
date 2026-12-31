<!--
  SPDX-License-Identifier: GPL-3.0-or-later
  Copyright (C) 2026 Marc Hoffmann (b14ckyy)
-->

<script lang="ts">
  // The full parameter list of the active vehicle. Opening it reads nothing from the FC: the first load is
  // the user's (Dev-Docs active/FC_CONFIG.md).
  import { untrack } from 'svelte';
  import { t } from 'svelte-i18n';
  import Button from '$lib/components/panel/Button.svelte';
  import ProgressBar from '$lib/components/panel/ProgressBar.svelte';
  import ParamsBanners from './ParamsBanners.svelte';
  import ParamList from './ParamList.svelte';
  import { fcConfigSystem, fcParamMeta, fcParams, fcParamsFiltered, fcParamsLock, fcParamsView, fcWriteSession } from '$lib/stores/fcConfig';
  import { activeVehicleId } from '$lib/stores/vehicles';
  import { initFcParams, startLoad } from '$lib/controllers/fcConfig';

  $effect(() => {
    void $activeVehicleId;
    void $fcConfigSystem;
    untrack(() => initFcParams());
  });

  const st = $derived($fcParams);
  const filtered = $derived($fcParamsFiltered.names);

  const waitingForMeta = $derived(st.system === 'inav' && !st.source && $fcParamMeta.status === 'loading');
</script>

<div class="ptab">
  <ParamsBanners />

  {#if st.names.length > 0}
    {#if filtered.length > 0}
      <ParamList names={filtered} resetKey={$fcParamsView.search} />
    {:else}
      <div class="ptab-state">{$t('fcConfig.params.noMatch')}</div>
    {/if}
  {:else if st.load}
    <div class="ptab-state"></div>
  {:else}
    <div class="ptab-state">
      <p class="ptab-hint">{$t('fcConfig.params.emptyHint')}</p>
      {#if waitingForMeta}<div class="ptab-wait"><ProgressBar label={$t('fcConfig.params.loadingMeta')} /></div>{/if}
      {#if st.error}<p class="ptab-error">{$t('fcConfig.params.loadFailed', { values: { reason: st.error } })}</p>{/if}
      <Button variant="data" icon="download" disabled={$fcParamsLock != null || $fcWriteSession.setAll != null || (st.started && waitingForMeta)} onclick={startLoad}>
        {$t('fcConfig.params.loadStart')}
      </Button>
    </div>
  {/if}
</div>

<style>
  /* The width container the banners, list and rows query (`ptab`): the tab's width decides, not the device. */
  .ptab {
    display: flex;
    flex-direction: column;
    gap: 8px;
    height: 100%;
    min-height: 0;
    container: ptab / inline-size;
  }
  .ptab-state {
    display: flex;
    flex: 1;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 12px;
    color: #949494;
    font-size: 12px;
  }
  .ptab-hint { margin: 0; max-width: 460px; text-align: center; line-height: 1.45; }
  .ptab-error { margin: 0; color: #f5c77a; }
  .ptab-wait { width: 260px; }
</style>
