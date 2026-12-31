<!--
  SPDX-License-Identifier: GPL-3.0-or-later
  Copyright (C) 2026 Marc Hoffmann (b14ckyy)
-->

<script lang="ts">
  // State banners above the parameter list: access lock, armed, reboot, write results, metadata, a pending first load.
  import { t } from 'svelte-i18n';
  import Banner from '$lib/components/panel/Banner.svelte';
  import WriteResultBanners from './WriteResultBanners.svelte';
  import { fcMetaNoticeDismissed, fcParamMeta, fcParams, fcParamsLock, fcParamsView, fcWriteSession } from '$lib/stores/fcConfig';
  import { telemetry } from '$lib/stores/telemetry';
  import { isArmed } from '$lib/helpers/arming';
  import { helperFor } from '$lib/helpers/fcconfig/system';
  import { dismissNeighbourNotice, reload, retryMeta, startLoad } from '$lib/controllers/fcConfig';

  const st = $derived($fcParams);
  const helper = $derived(st.system ? helperFor(st.system) : null);
  const armed = $derived(isArmed($telemetry.armingFlags));
  const meta = $derived($fcParamMeta);
  const metaErrorKey = $derived(
    meta.error === 'offline' ? 'fcConfig.banner.metaOffline'
      : meta.error === 'not_found' ? 'fcConfig.banner.metaNotFound'
      : 'fcConfig.banner.metaUnavailable',
  );
  const busy = $derived(st.load != null || $fcParamsLock != null);
  const neighbourKey = $derived(`${st.vehicleId ?? ''}|${meta.set?.version ?? ''}`);
</script>

<div class="pbn">
  {#if $fcParamsLock === 'connecting'}
    <Banner variant="info" text={$t('fcConfig.banner.connecting')} />
  {:else if $fcParamsLock === 'rc'}
    <Banner variant="warn" text={$t('fcConfig.banner.rcActive')} />
  {/if}
  {#if st.error && st.names.length > 0}
    <Banner variant="warn" text={$t('fcConfig.params.loadFailed', { values: { reason: st.error } })} />
  {/if}
  {#if armed && helper}
    <Banner variant="warn" text={$t(helper.armedBannerKey)} />
  {/if}
  {#if $fcWriteSession.rebootNeeded}
    <Banner variant="warn" text={$t('fcConfig.banner.reboot')} />
  {/if}
  <WriteResultBanners />
  {#if meta.status === 'error'}
    <Banner variant="info" text={$t(metaErrorKey)} actionLabel={$t('fcConfig.banner.retry')} actionDisabled={$fcParamsLock != null} onaction={() => retryMeta(true)} />
  {:else if meta.status === 'ok' && meta.set && !meta.set.exact && !$fcMetaNoticeDismissed.has(neighbourKey)}
    <Banner
      variant="warn"
      text={$t('fcConfig.banner.metaNeighbour')}
      actionLabel={$t('fcConfig.banner.refresh')}
      actionDisabled={$fcParamsLock != null}
      onaction={() => retryMeta(true)}
      dismissLabel={$t('fcConfig.banner.dismiss')}
      ondismiss={() => dismissNeighbourNotice(neighbourKey)}
    />
  {/if}
  {#if st.source === 'meta' && !st.started}
    <Banner variant="info" text={$t('fcConfig.banner.lazyStart')} actionLabel={$t('fcConfig.params.loadStart')} actionDisabled={busy} onaction={startLoad} />
  {:else if $fcParamsView.nonDefaultOnly && st.source === 'meta' && !st.complete}
    <Banner variant="info" text={$t('fcConfig.banner.nonDefaultPartial')} actionLabel={$t('fcConfig.params.loadAll')} actionDisabled={busy} onaction={reload} />
  {/if}
</div>

<style>
  .pbn {
    display: flex;
    flex-direction: column;
    gap: 6px;
    flex-shrink: 0;
  }
  .pbn:empty { display: none; }
  /* Narrow tab: one line per banner, the action stays; the full text is the title. */
  @container ptab (max-width: 759px) {
    .pbn :global(.kbn-text) {
      overflow: hidden;
      text-overflow: ellipsis;
      white-space: nowrap;
    }
  }
</style>
