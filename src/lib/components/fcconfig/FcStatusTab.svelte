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
  import StatusCard from './StatusCard.svelte';
  import StatusHead from './StatusHead.svelte';
  import StatusArming from './StatusArming.svelte';
  import StatusSensors from './StatusSensors.svelte';
  import StatusPorts from './StatusPorts.svelte';
  import StatusModes from './StatusModes.svelte';
  import StatusAttitude from './StatusAttitude.svelte';
  import WriteResultBanners from './WriteResultBanners.svelte';
  import { connection } from '$lib/stores/connection';
  import { telemetry } from '$lib/stores/telemetry';
  import { prearmReason } from '$lib/stores/statusText';
  import { activeVehicle, activeVehicleId } from '$lib/stores/vehicles';
  import { arduVehicleClass } from '$lib/stores/missionArdupilot';
  import { fcConfigSystem, fcParamMeta, fcParamsLock } from '$lib/stores/fcConfig';
  import { fcStatusLive } from '$lib/stores/fcStatus';
  import { inavLiveDirect, inavLiveTunnel, statusView } from '$lib/helpers/fcconfig/status';
  import { startFcStatus, type StatusFeed } from '$lib/controllers/fcStatus';

  const sys = $derived($fcConfigSystem);
  const feed = $derived<StatusFeed | null>(!sys ? null : sys !== 'inav' ? 'mav' : $connection.mspTunnel ? 'poll' : 'direct');
  const cls = $derived(sys === 'ardupilot' ? $arduVehicleClass : null);

  // Not reactive on purpose: the first count seen after the page opened, per vehicle.
  let i2cBase: number | null = null;
  let i2cBaseOf: string | null = null;
  function baseline(inav: { i2cErrors: number | null } | null, vid: string | null) {
    if (i2cBaseOf !== vid) [i2cBase, i2cBaseOf] = [null, vid];
    if (i2cBase === null && inav?.i2cErrors != null) i2cBase = inav.i2cErrors;
    return i2cBase;
  }

  $effect(() => {
    const s = sys;
    const f = feed;
    const c = cls;
    const vid = $activeVehicleId;
    if (!s || !f || !vid) return;
    return untrack(() => startFcStatus(s, f, c));
  });

  // Each view reads only its own feed: INAV over the tunnel must not follow the tunnel's MAVLink telemetry.
  const view = $derived.by(() => {
    if (!sys) return null;
    const live = $fcStatusLive;
    const meta = $fcParamMeta.byName;
    const base = { system: sys, live, cls, meta };
    const withInav = (inav: ReturnType<typeof inavLiveDirect>) =>
      statusView({ ...base, inav, i2cBaseline: baseline(inav, $activeVehicleId), telem: null, prearm: null, fcInfo: null }, $t);
    if (feed === 'poll') return withInav(inavLiveTunnel(live.inavPoll, live.inavConfig));
    if (feed === 'direct') return withInav(inavLiveDirect($telemetry, live.inavSys));
    return statusView({ ...base, inav: null, telem: $telemetry, prearm: $prearmReason, fcInfo: $connection.fcInfo }, $t);
  });

  const waiting = $derived(feed === 'poll' && !$fcStatusLive.inavPoll && !$fcStatusLive.error && $fcParamsLock === null);
</script>

<div class="fst">
  {#if $fcParamsLock === 'connecting'}
    <Banner variant="info" text={$t('fcConfig.status.lockConnecting')} />
  {:else if $fcParamsLock === 'rc'}
    <Banner variant="warn" text={$t('fcConfig.status.lockRc')} />
  {:else if feed === 'poll' && $fcStatusLive.error}
    <Banner variant="warn" text={$t('fcConfig.status.pollFailed')} />
  {:else if waiting}
    <Banner variant="info" text={$t('fcConfig.status.reading')} />
  {/if}
  <WriteResultBanners armedHint />

  <!-- `order` places each card in the single-column layout; in the column layouts it follows the markup. -->
  <div class="fst-main">
    <!-- Two independent stacks, no shared rows; the long Flight modes card sets the split. -->
    <div class="fst-col fst-col1">
      <div style:order="1"><StatusHead conn={$connection} vehicle={$activeVehicle} /></div>
      {#if view?.sensors}<div style:order="4"><StatusSensors sensors={view.sensors} /></div>{/if}
      {#if view?.system}<div style:order="5"><StatusCard title={$t('fcConfig.status.system.title')} rows={view.system} /></div>{/if}
      {#if view?.battery}<div style:order="6"><StatusCard title={$t('fcConfig.status.battery.title')} rows={view.battery} /></div>{/if}
      {#if view?.gps}<div style:order="7"><StatusCard title={$t('fcConfig.status.gps.title')} rows={view.gps} /></div>{/if}
      {#if view?.storage}<div style:order="8"><StatusCard title={$t('fcConfig.status.storage.title')} rows={view.storage} /></div>{/if}
    </div>
    <div class="fst-col fst-col2">
      {#if view?.arming}<div style:order="2"><StatusArming arming={view.arming} /></div>{/if}
      {#if view?.modes}<div style:order="9"><StatusModes modes={view.modes} /></div>{/if}
      {#if view?.ports}<div style:order="10"><StatusPorts ports={view.ports} /></div>{/if}
    </div>
    <div class="fst-side" style:order="3">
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
  /* The layout follows the tab's own width (container `fst`), not the device. */
  .fst {
    display: flex;
    flex-direction: column;
    gap: 10px;
    min-height: 0;
    container: fst / inline-size;
  }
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
    min-width: 0;
  }

  @container fst (max-width: 799px) {
    .fst-main {
      grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
      grid-template-rows: auto 1fr;
    }
    .fst-col1 { grid-column: 1; grid-row: 1 / span 2; }
    .fst-side { grid-column: 2; grid-row: 1; position: static; }
    .fst-col2 { grid-column: 2; grid-row: 2; }
    /* A moderate view instead of a square the column's width. */
    .fst-side :global(.sat-view) { aspect-ratio: auto; height: 200px; min-height: 0; }
  }

  @container fst (max-width: 559px) {
    .fst-main {
      display: flex;
      flex-direction: column;
      align-items: stretch;
    }
    .fst-col { display: contents; }
    .fst-side :global(.sat-view) { height: 170px; }
  }
</style>
