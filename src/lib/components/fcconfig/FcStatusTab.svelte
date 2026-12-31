<!--
  SPDX-License-Identifier: GPL-3.0-or-later
  Copyright (C) 2026 Marc Hoffmann (b14ckyy)
-->

<script lang="ts">
  // Live FC overview, one layout for every system (helpers/fcconfig/status.ts). Mounted only while on screen: its
  // data starts and stops with it.
  import { untrack } from 'svelte';
  import { t } from 'svelte-i18n';
  import Banner from '$lib/components/panel/Banner.svelte';
  import StatusCard from './StatusCard.svelte';
  import StatusHead from './StatusHead.svelte';
  import StatusArming from './StatusArming.svelte';
  import StatusSensors from './StatusSensors.svelte';
  import { connection } from '$lib/stores/connection';
  import { telemetry } from '$lib/stores/telemetry';
  import { prearmReason } from '$lib/stores/statusText';
  import { activeVehicle, activeVehicleId } from '$lib/stores/vehicles';
  import { fcConfigSystem, fcParamsLock } from '$lib/stores/fcConfig';
  import { fcStatusLive } from '$lib/stores/fcStatus';
  import { helperFor } from '$lib/helpers/fcconfig/system';
  import { statusView } from '$lib/helpers/fcconfig/status';
  import { startFcStatus } from '$lib/controllers/fcStatus';

  $effect(() => {
    const sys = $fcConfigSystem;
    const vid = $activeVehicleId;
    if (!sys || !vid) return;
    return untrack(() => startFcStatus(sys));
  });

  const sys = $derived($fcConfigSystem);
  const polled = $derived(sys ? helperFor(sys).status.source === 'msp' : false);
  // INAV reads no telemetry here, so its view does not rebuild at the telemetry rate.
  const view = $derived.by(() => {
    if (!sys) return null;
    const live = $fcStatusLive;
    if (polled) return statusView({ system: sys, live, telem: null, prearm: null, fcInfo: null }, $t);
    return statusView({ system: sys, live, telem: $telemetry, prearm: $prearmReason, fcInfo: $connection.fcInfo }, $t);
  });
  const waiting = $derived(polled && !$fcStatusLive.inav && !$fcStatusLive.error && $fcParamsLock === null);
</script>

<div class="fst">
  {#if polled && ($fcParamsLock !== null || $fcStatusLive.error || waiting)}
    <div class="fst-banners">
      {#if $fcParamsLock === 'connecting'}
        <Banner variant="info" text={$t('fcConfig.status.lockConnecting')} />
      {:else if $fcParamsLock === 'rc'}
        <Banner variant="warn" text={$t('fcConfig.status.lockRc')} />
      {:else if $fcStatusLive.error}
        <Banner variant="warn" text={$t('fcConfig.status.pollFailed')} />
      {:else if waiting}
        <Banner variant="info" text={$t('fcConfig.status.reading')} />
      {/if}
    </div>
  {/if}

  <div class="fst-grid">
    <StatusHead conn={$connection} vehicle={$activeVehicle} />
    {#if view?.arming}<StatusArming arming={view.arming} />{/if}
    {#if view?.sensors}<StatusSensors sensors={view.sensors} />{/if}
    {#if view?.system}<StatusCard title={$t('fcConfig.status.system.title')} rows={view.system} />{/if}
    {#if view?.battery}<StatusCard title={$t('fcConfig.status.battery.title')} rows={view.battery} />{/if}
    {#if view?.gps}<StatusCard title={$t('fcConfig.status.gps.title')} rows={view.gps} />{/if}
    {#if view?.storage}<StatusCard title={$t('fcConfig.status.storage.title')} rows={view.storage} />{/if}
  </div>
</div>

<style>
  .fst {
    display: flex;
    flex-direction: column;
    gap: 10px;
    min-height: 0;
  }
  .fst-banners {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .fst-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(280px, 1fr));
    gap: 10px;
    align-items: start;
  }
</style>
