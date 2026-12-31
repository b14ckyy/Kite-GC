<!--
  SPDX-License-Identifier: GPL-3.0-or-later
  Copyright (C) 2026 Marc Hoffmann (b14ckyy)
-->

<script lang="ts">
  // Configured flight modes with the channel position that selects each; the active one highlighted.
  import { t } from 'svelte-i18n';
  import StatusCard from './StatusCard.svelte';
  import type { StatusModes } from '$lib/helpers/fcconfig/statusConfig';

  let { modes }: { modes: StatusModes } = $props();
</script>

<StatusCard title={$t('fcConfig.status.modes.title')}>
  {#if modes.channel !== null}
    <div class="stm-channel">
      {$t('fcConfig.status.modes.channel', { values: { ch: modes.channel } })}
      {#if modes.live !== null}<span class="stm-live">{modes.live} µs</span>{/if}
    </div>
  {/if}
  <ul class="stm-list">
    {#each modes.rows as r, i (i)}
      <li class:stm-active={r.active}>
        <span class="stm-name">{r.label}</span>
        {#if r.detail}<span class="stm-detail">{r.detail}</span>{/if}
      </li>
    {/each}
  </ul>
</StatusCard>

<style>
  .stm-channel {
    display: flex;
    gap: 8px;
    margin-bottom: 6px;
    font-size: 12px;
    color: #949494;
  }
  .stm-live { color: #e0e0e0; font-weight: 600; font-variant-numeric: tabular-nums; }
  .stm-list {
    display: flex;
    flex-direction: column;
    gap: 3px;
    margin: 0;
    padding: 0;
    list-style: none;
    font-size: 12px;
  }
  .stm-list li {
    display: flex;
    justify-content: space-between;
    gap: 10px;
    padding: 3px 6px;
    border: 1px solid transparent;
    border-radius: 3px;
    color: #e0e0e0;
  }
  .stm-detail { color: #949494; font-variant-numeric: tabular-nums; white-space: nowrap; }
  .stm-list li.stm-active {
    background: rgba(55, 168, 219, 0.16);
    border-color: rgba(55, 168, 219, 0.5);
  }
  .stm-active .stm-name { color: #37a8db; font-weight: 700; }
</style>
