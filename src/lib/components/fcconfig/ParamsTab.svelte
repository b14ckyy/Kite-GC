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
  import ParamsToolbar from './ParamsToolbar.svelte';
  import ParamsBanners from './ParamsBanners.svelte';
  import ParamList from './ParamList.svelte';
  import { fcConfigSystem, fcParamEdits, fcParamMeta, fcParams, fcParamsLock, fcParamsView } from '$lib/stores/fcConfig';
  import { activeVehicleId } from '$lib/stores/vehicles';
  import { initFcParams, startLoad } from '$lib/controllers/fcConfig';
  import { isNonDefault } from '$lib/helpers/fcconfig/params';

  $effect(() => {
    void $activeVehicleId;
    void $fcConfigSystem;
    untrack(() => initFcParams());
  });

  const st = $derived($fcParams);
  const byName = $derived($fcParamMeta.byName);

  /** Lower-case search text per name; rebuilt with the list or the metadata only. */
  const haystack = $derived.by(() => {
    const m = new Map<string, string>();
    for (const n of st.names) {
      const meta = byName.get(n);
      m.set(n, `${n} ${meta?.displayName ?? ''} ${meta?.description ?? ''}`.toLowerCase());
    }
    return m;
  });

  const defaultsKnown = $derived(st.names.some((n) => st.entries.get(n)?.default != null || byName.get(n)?.default != null));

  const filtered = $derived.by(() => {
    const v = $fcParamsView;
    const edits = $fcParamEdits;
    const q = v.search.trim().toLowerCase();
    const nonDefault = v.nonDefaultOnly && defaultsKnown;
    if (!q && !v.modifiedOnly && !nonDefault) return st.names;
    return st.names.filter((n) => {
      if (v.modifiedOnly && !edits.has(n)) return false;
      if (nonDefault && isNonDefault(st.entries.get(n) ?? null, byName.get(n) ?? null) !== true) return false;
      return !q || (haystack.get(n) ?? n.toLowerCase()).includes(q);
    });
  });

  const waitingForMeta = $derived(st.system === 'inav' && !st.source && $fcParamMeta.status === 'loading');
</script>

<div class="ptab">
  <ParamsToolbar shown={filtered.length} {defaultsKnown} />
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
      <Button variant="data" icon="download" disabled={$fcParamsLock != null || (st.started && waitingForMeta)} onclick={startLoad}>
        {$t('fcConfig.params.loadStart')}
      </Button>
    </div>
  {/if}
</div>

<style>
  .ptab {
    display: flex;
    flex-direction: column;
    gap: 8px;
    height: 100%;
    min-height: 0;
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
