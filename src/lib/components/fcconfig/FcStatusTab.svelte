<!--
  SPDX-License-Identifier: GPL-3.0-or-later
  Copyright (C) 2026 Marc Hoffmann (b14ckyy)
-->

<script lang="ts">
  // Live FC overview, one layout for every system (helpers/fcconfig/status.ts): cards left, the attitude model right.
  // Mounted only while on screen: its data starts and stops with it.
  import { untrack } from 'svelte';
  import { t } from 'svelte-i18n';
  import Banner from '$lib/components/panel/Banner.svelte';
  import Button from '$lib/components/panel/Button.svelte';
  import StatusCard from './StatusCard.svelte';
  import StatusHead from './StatusHead.svelte';
  import StatusArming from './StatusArming.svelte';
  import StatusSensors from './StatusSensors.svelte';
  import StatusPorts from './StatusPorts.svelte';
  import StatusModes from './StatusModes.svelte';
  import StatusAttitude from './StatusAttitude.svelte';
  import { connection } from '$lib/stores/connection';
  import { telemetry } from '$lib/stores/telemetry';
  import { prearmReason } from '$lib/stores/statusText';
  import { activeVehicle, activeVehicleId } from '$lib/stores/vehicles';
  import { arduVehicleClass } from '$lib/stores/missionArdupilot';
  import { fcConfigSystem, fcParamMeta, fcParamsLock } from '$lib/stores/fcConfig';
  import { fcStatusLive } from '$lib/stores/fcStatus';
  import { inavLiveDirect, inavLiveTunnel, statusView } from '$lib/helpers/fcconfig/status';
  import { refreshFcStatus, startFcStatus, type StatusFeed } from '$lib/controllers/fcStatus';

  const sys = $derived($fcConfigSystem);
  const feed = $derived<StatusFeed | null>(!sys ? null : sys !== 'inav' ? 'mav' : $connection.mspTunnel ? 'poll' : 'direct');
  const cls = $derived(sys === 'ardupilot' ? $arduVehicleClass : null);

  // Not reactive on purpose: the first count seen after the page opened.
  let i2cBase: number | null = null;
  function baseline(inav: { i2cErrors: number | null } | null) {
    if (i2cBase === null && inav?.i2cErrors != null) i2cBase = inav.i2cErrors;
    return i2cBase;
  }

  $effect(() => {
    const s = sys;
    const f = feed;
    const c = cls;
    const vid = $activeVehicleId;
    if (!s || !f || !vid) return;
    i2cBase = null;
    return untrack(() => startFcStatus(s, f, c));
  });

  // Each view reads only its own feed: INAV over the tunnel must not follow the tunnel's MAVLink telemetry.
  const view = $derived.by(() => {
    if (!sys) return null;
    const live = $fcStatusLive;
    const meta = $fcParamMeta.byName;
    const base = { system: sys, live, cls, meta };
    const withInav = (inav: ReturnType<typeof inavLiveDirect>) =>
      statusView({ ...base, inav, i2cBaseline: baseline(inav), telem: null, prearm: null, fcInfo: null }, $t);
    if (feed === 'poll') return withInav(inavLiveTunnel(live.inavPoll, live.inavConfig));
    if (feed === 'direct') return withInav(inavLiveDirect($telemetry, live.inavSys));
    return statusView({ ...base, inav: null, telem: $telemetry, prearm: $prearmReason, fcInfo: $connection.fcInfo }, $t);
  });

  const staticBusy = $derived($fcStatusLive.staticState === 'waiting' || $fcStatusLive.staticState === 'loading');
  const waiting = $derived(feed === 'poll' && !$fcStatusLive.inavPoll && !$fcStatusLive.error && $fcParamsLock === null);
</script>

<div class="fst">
  <div class="fst-bar">
    {#if staticBusy}<span class="fst-note">{$t('fcConfig.status.readingConfig')}</span>{/if}
    {#if $fcStatusLive.staticState === 'error'}<span class="fst-note fst-warn">{$t('fcConfig.status.configFailed')}</span>{/if}
    <Button size="sm" icon="refresh" disabled={staticBusy || $fcParamsLock !== null} title={$t('fcConfig.status.refreshHint')} onclick={refreshFcStatus}>
      {$t('fcConfig.status.refresh')}
    </Button>
  </div>

  {#if $fcParamsLock === 'connecting'}
    <Banner variant="info" text={$t('fcConfig.status.lockConnecting')} />
  {:else if $fcParamsLock === 'rc'}
    <Banner variant="warn" text={$t('fcConfig.status.lockRc')} />
  {:else if feed === 'poll' && $fcStatusLive.error}
    <Banner variant="warn" text={$t('fcConfig.status.pollFailed')} />
  {:else if waiting}
    <Banner variant="info" text={$t('fcConfig.status.reading')} />
  {/if}

  <div class="fst-main">
    <!-- Two independent stacks, no shared rows; the long Flight modes card sets the split. -->
    <div class="fst-col">
      <StatusHead conn={$connection} vehicle={$activeVehicle} />
      {#if view?.sensors}<StatusSensors sensors={view.sensors} />{/if}
      {#if view?.system}<StatusCard title={$t('fcConfig.status.system.title')} rows={view.system} />{/if}
      {#if view?.battery}<StatusCard title={$t('fcConfig.status.battery.title')} rows={view.battery} />{/if}
      {#if view?.gps}<StatusCard title={$t('fcConfig.status.gps.title')} rows={view.gps} />{/if}
      {#if view?.storage}<StatusCard title={$t('fcConfig.status.storage.title')} rows={view.storage} />{/if}
    </div>
    <div class="fst-col">
      {#if view?.arming}<StatusArming arming={view.arming} />{/if}
      {#if view?.modes}<StatusModes modes={view.modes} />{/if}
      {#if view?.ports}<StatusPorts ports={view.ports} />{/if}
    </div>
    <div class="fst-side">
      <StatusAttitude
        platformType={$connection.fcInfo?.platform_type ?? 255}
        roll={$telemetry.roll}
        pitch={$telemetry.pitch}
        heading={$telemetry.yaw}
      />
    </div>
  </div>
</div>

<style>
  .fst {
    display: flex;
    flex-direction: column;
    gap: 10px;
    min-height: 0;
  }
  .fst-bar {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: 10px;
    font-size: 12px;
  }
  .fst-note { color: #949494; }
  .fst-warn { color: #f5c77a; }
  .fst-main {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1fr) minmax(300px, 1.1fr);
    gap: 10px;
    align-items: start;
  }
  .fst-col {
    display: flex;
    flex-direction: column;
    gap: 10px;
    min-width: 0;
  }
  .fst-side {
    position: sticky;
    top: 0;
  }
</style>
