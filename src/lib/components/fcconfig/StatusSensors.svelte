<!--
  SPDX-License-Identifier: GPL-3.0-or-later
  Copyright (C) 2026 Marc Hoffmann (b14ckyy)
-->

<script lang="ts">
  // Every sensor the system knows as a tile with its configured type, colours as in the toolbar's sensor bar;
  // grey = not present.
  import { t } from 'svelte-i18n';
  import StatusCard from './StatusCard.svelte';
  import type { StatusSensor } from '$lib/helpers/fcconfig/status';

  let { sensors }: { sensors: StatusSensor[] } = $props();
</script>

<StatusCard title={$t('fcConfig.status.sensor.title')}>
  <div class="sts-grid">
    {#each sensors as s (s.key)}
      <div class="sts-tile sts-{s.tone}" title="{s.label}: {s.state}{s.type ? ` · ${s.type}` : ''}">
        <span class="sts-name">{s.label}</span>
        <span class="sts-state">{s.state}</span>
        {#if s.type}<span class="sts-type">{s.type}</span>{/if}
      </div>
    {/each}
  </div>
</StatusCard>

<style>
  .sts-grid {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 6px;
  }
  .sts-tile {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 2px;
    padding: 6px 4px;
    border: 1px solid #3a3a3a;
    border-radius: 4px;
    background: #434343 linear-gradient(to bottom, transparent, rgba(0, 0, 0, 0.45));
    min-width: 0;
  }
  .sts-name { font-size: 11px; font-weight: 700; }
  .sts-state,
  .sts-type {
    font-size: 10px;
    color: #b8b8b8;
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .sts-type { color: #8fc6e0; }
  .sts-none { opacity: 0.55; }
  .sts-none .sts-name { color: #6a6a6a; }
  .sts-ok .sts-name { color: #59aa29; }
  .sts-warn .sts-name { color: #f5a623; }
  .sts-fault .sts-name { color: #d40000; }
  .sts-fault { border-color: rgba(212, 0, 0, 0.45); }
</style>
