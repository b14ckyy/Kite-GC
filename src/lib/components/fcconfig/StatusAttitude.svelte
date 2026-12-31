<!--
  SPDX-License-Identifier: GPL-3.0-or-later
  Copyright (C) 2026 Marc Hoffmann (b14ckyy)
-->

<script lang="ts">
  // Live attitude and heading from the telemetry store: the 3D chase view (heading as number and compass), or the
  // 2D top view on mobile and when the 3D view fails.
  import { untrack } from 'svelte';
  import { t } from 'svelte-i18n';
  import StatusModel3d from './StatusModel3d.svelte';
  import StatusModel2d from './StatusModel2d.svelte';
  import { isMobile } from '$lib/platform';

  let { platformType, roll, pitch, heading }: { platformType: number; roll: number; pitch: number; heading: number } = $props();

  let failure = $state<string | null>(null);
  const reason2d = $derived(isMobile ? 'mobile' : failure);
  const use3d = $derived(reason2d === null);
  const fmt = (v: number) => `${v.toFixed(1)}°`;
  const hdg = $derived(((heading % 360) + 360) % 360);

  $effect(() => {
    const r = reason2d;
    untrack(() => {
      if (r === null) return;
      if (r === failure) console.warn(`[fc-status] attitude: 2D view, the 3D view failed: ${r}`);
      else console.info(`[fc-status] attitude: 2D view (${r})`);
    });
  });
</script>

<section class="sat">
  <h4 class="sat-head">{$t('fcConfig.status.attitude.title')}</h4>
  <div class="sat-view">
    {#if use3d}
      <StatusModel3d {platformType} {roll} {pitch} onfail={(r) => (failure = r)} />
      <div class="sat-compass" title="{$t('fcConfig.status.attitude.heading')} {Math.round(hdg)}°">
        <span class="sat-n">N</span>
        <span class="sat-needle" style="transform: rotate({hdg}deg)"></span>
      </div>
    {:else}
      <StatusModel2d {platformType} {roll} {pitch} {heading} />
    {/if}
  </div>
  <div class="sat-readout">
    <span>{$t('fcConfig.status.attitude.roll')}</span><b>{fmt(roll)}</b>
    <!-- INAV pitch − = nose up; shown with + = nose up. -->
    <span>{$t('fcConfig.status.attitude.pitch')}</span><b>{fmt(-pitch)}</b>
    <span>{$t('fcConfig.status.attitude.heading')}</span><b>{Math.round(hdg)}°</b>
  </div>
</section>

<style>
  .sat {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 10px 12px;
    border: 1px solid #3a3a3a;
    border-radius: 4px;
    background: rgba(0, 0, 0, 0.12);
    min-width: 0;
  }
  .sat-head {
    margin: 0;
    font-size: 11px;
    font-weight: 600;
    color: #37a8db;
    text-transform: uppercase;
    letter-spacing: 0.5px;
  }
  .sat-view {
    position: relative;
    aspect-ratio: 1;
    width: 100%;
    min-height: 220px;
  }
  /* The view takes no input: a touch pan over it scrolls the panel instead of landing on Cesium's canvas. */
  .sat-view :global(canvas) { pointer-events: none; }
  .sat-compass {
    position: absolute;
    top: 8px;
    right: 8px;
    width: 46px;
    height: 46px;
    border-radius: 50%;
    border: 2px solid #555;
    background: rgba(20, 20, 20, 0.7);
  }
  .sat-n {
    position: absolute;
    top: 1px;
    left: 50%;
    transform: translateX(-50%);
    font-size: 10px;
    font-weight: 700;
    color: #d40000;
  }
  .sat-needle {
    position: absolute;
    left: 50%;
    top: 50%;
    width: 3px;
    height: 18px;
    margin-left: -1.5px;
    margin-top: -18px;
    background: #37a8db;
    border-radius: 2px;
    transform-origin: 50% 100%;
  }
  .sat-readout {
    display: grid;
    grid-template-columns: repeat(3, auto 1fr);
    gap: 4px 8px;
    font-size: 12px;
    color: #949494;
    align-items: baseline;
  }
  .sat-readout b {
    color: #e0e0e0;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
  }
</style>
