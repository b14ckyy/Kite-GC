<!--
  SPDX-License-Identifier: GPL-3.0-or-later
  Copyright (C) 2026 Marc Hoffmann (b14ckyy)
-->

<script lang="ts" module>
  export interface TransferButton {
    /** The protocol's own reasons; a running transfer disables every button anyway. */
    disabled: boolean;
    title: string;
    onclick: () => void;
  }
</script>

<script lang="ts">
  // The FC transfer row and the one grid cell under the panel's rows that holds the stats, the status banner
  // and the transfer bar: banner and bar cover the stats instead of adding a row.
  import type { Snippet } from 'svelte';
  import { t } from 'svelte-i18n';
  import { missionTransfer, type MissionTransfer } from '$lib/stores/missionTransfer';
  import { cancelTerrainSync } from '$lib/controllers/terrainSync';
  import { settings, type InterfaceSettings } from '$lib/stores/settings';
  import { convertAltitude, convertDistance, formatConverted } from '$lib/utils/units';
  import type { MissionStats } from '$lib/helpers/missionLibrary';
  import Button from '$lib/components/panel/Button.svelte';
  import ProgressBar from '$lib/components/panel/ProgressBar.svelte';

  let { download, upload, clear, showRows, stats, status, statusOk, children }: {
    download: TransferButton;
    upload: TransferButton;
    clear: TransferButton;
    /** false: the transfer row and `children` are hidden, the cell stays. */
    showRows: boolean;
    /** null: no stats line. */
    stats: MissionStats | null;
    status: string;
    statusOk: boolean;
    /** The rows between the transfer row and the cell. */
    children?: Snippet;
  } = $props();

  const IFACE_FALLBACK: InterfaceSettings = {
    speedUnit: 'kmh', altitudeUnit: 'm', distanceUnit: 'metric', verticalSpeedUnit: 'ms', temperatureUnit: 'c',
  };
  const LABEL_KEY: Record<MissionTransfer['kind'] | 'clear', string> = {
    download: 'mission.downloading', upload: 'mission.uploading', clear: 'mission.clearing', terrain: 'mission.terrainSyncing',
  };

  const iface = $derived($settings.interface ?? IFACE_FALLBACK);
  const showStats = $derived(!!stats && stats.geoCount >= 2);

  function fmtDist(m: number): string {
    return formatConverted(convertDistance(m, iface.distanceUnit), m >= 1000 ? 2 : 0);
  }
  function fmtAltDelta(m: number): string {
    const a = convertAltitude(m, iface.altitudeUnit);
    return `${Math.round(a.value)}${a.unit}`;
  }
  function fmtDuration(s: number): string {
    const total = Math.round(s);
    const h = Math.floor(total / 3600);
    const m = Math.floor((total % 3600) / 60);
    const sec = total % 60;
    if (h > 0) return `${h}h ${String(m).padStart(2, '0')}m`;
    if (m > 0) return `${m}m ${String(sec).padStart(2, '0')}s`;
    return `${sec}s`;
  }
  const estTimeText = $derived.by(() => {
    if (!stats || stats.estTimeS === null) return null;
    return `${stats.hasUnlimitedHold ? '≥ ' : ''}${fmtDuration(stats.estTimeS)}`;
  });
</script>

{#if showRows}
  <div class="ctrl-row">
    <Button variant="data" icon="download" full disabled={download.disabled || !!$missionTransfer} title={download.title} onclick={download.onclick}>{$t('mission.fcDownload')}</Button>
    <div class="up-cell">
      <Button variant="data" icon="upload" full disabled={upload.disabled || !!$missionTransfer} title={upload.title} onclick={upload.onclick}>{$t('mission.fcUpload')}</Button>
      <span class="sq-btn"><Button variant="danger" icon="delete" disabled={clear.disabled || !!$missionTransfer} title={clear.title} onclick={clear.onclick} /></span>
    </div>
  </div>
  {@render children?.()}
{/if}

{#if showStats || $missionTransfer || status}
  <div class="mission-slot">
    {#if showStats && stats}
      <div class="mission-stats" class:covered={!!$missionTransfer || !!status}>
        <span class="stat" title={$t('mission.statDistance')}>⤢ {fmtDist(stats.legDistanceM)}</span>
        {#if stats.hasInfiniteJump}<span class="stat" title={$t('mission.infiniteRepeatTip')}>↻∞</span>{/if}
        {#if stats.climbM !== null && stats.descentM !== null}
          <span class="stat" title={$t('mission.statClimbDescent')}>↑{fmtAltDelta(stats.climbM)} ↓{fmtAltDelta(stats.descentM)}</span>
        {/if}
        {#if estTimeText}
          <span class="stat" title={$t('mission.statTime')}>⏱ {estTimeText}</span>
        {/if}
      </div>
    {/if}
    {#if status && !$missionTransfer}<div class="mission-status" class:ok={statusOk}>{status}</div>{/if}
    {#if $missionTransfer}
      <div class="mission-progress">
        <div class="bar">
          <ProgressBar
            value={$missionTransfer.total > 0 ? ($missionTransfer.current / $missionTransfer.total) * 100 : null}
            label={$t(LABEL_KEY[$missionTransfer.clearing ? 'clear' : $missionTransfer.kind])}
            counter={$missionTransfer.total > 0 ? `${$missionTransfer.current} / ${$missionTransfer.total}` : ''}
          />
        </div>
        {#if $missionTransfer.kind === 'terrain'}
          <span class="sq-btn"><Button variant="standard" icon="close" title={$t('dialog.cancel')} onclick={cancelTerrainSync} /></span>
        {/if}
      </div>
    {/if}
  </div>
{/if}

<style>
  /* Two equal halves like the rows below: the clear button takes its room from the upload half. */
  .ctrl-row { display: grid; grid-template-columns: minmax(0, 1fr) minmax(0, 1fr); gap: 4px; }
  .up-cell { display: flex; gap: 4px; min-width: 0; }
  .sq-btn { display: flex; flex: none; }
  .sq-btn :global(.kbtn) { aspect-ratio: 1; padding: 0; }
  .mission-status {
    margin: 0 6px; padding: 3px 8px; font-size: 12px; text-align: center; border-radius: 4px;
    color: #f5b041; background: rgba(243, 156, 18, 0.14); border: 1px solid rgba(243, 156, 18, 0.5);
  }
  .mission-status.ok { color: #8fd45f; background: rgba(89, 170, 41, 0.16); border-color: rgba(89, 170, 41, 0.55); }
  .mission-slot { display: grid; align-items: center; min-height: 26px; }
  .mission-slot > .mission-stats, .mission-slot > .mission-progress, .mission-slot > .mission-status { grid-area: 1 / 1; }
  .mission-stats.covered { visibility: hidden; }
  .mission-progress { padding: 0 6px; display: flex; align-items: center; gap: 4px; }
  .mission-progress .bar { flex: 1; min-width: 0; }
  .mission-stats { display: flex; align-items: center; justify-content: center; gap: 12px; padding: 4px 3px 0; font-size: 12px; color: #9ad0e8; flex-wrap: wrap; font-variant-numeric: tabular-nums; }
  .mission-stats .stat { white-space: nowrap; cursor: default; }
</style>
