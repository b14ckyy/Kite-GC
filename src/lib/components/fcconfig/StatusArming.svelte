<!--
  SPDX-License-Identifier: GPL-3.0-or-later
  Copyright (C) 2026 Marc Hoffmann (b14ckyy)
-->

<script lang="ts">
  // Ready to arm or not, and every blocker the FC reports.
  import { t } from 'svelte-i18n';
  import StatusCard from './StatusCard.svelte';
  import type { StatusArming } from '$lib/helpers/fcconfig/status';

  let { arming }: { arming: StatusArming } = $props();

  const label = $derived(
    arming.level === 'armed' ? $t('arming.armed') : arming.level === 'ready' ? $t('arming.readyHint') : $t('arming.notReady'),
  );
</script>

<StatusCard title={$t('fcConfig.status.arming.title')}>
  <div class="sta-state sta-{arming.level}"><span class="sta-dot"></span>{label}</div>
  {#if arming.blockers.length}
    <ul class="sta-list">
      {#each arming.blockers as b, i (i)}<li>{b}</li>{/each}
    </ul>
  {/if}
</StatusCard>

<style>
  .sta-state {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 13px;
    font-weight: 700;
  }
  .sta-dot { width: 9px; height: 9px; border-radius: 50%; flex-shrink: 0; }
  .sta-ready { color: #7ec850; }
  .sta-ready .sta-dot { background: #59aa29; }
  .sta-armed { color: #f0b443; }
  .sta-armed .sta-dot { background: #e8a317; }
  .sta-notReady { color: #ff6b6b; }
  .sta-notReady .sta-dot { background: #d40000; }
  .sta-list {
    margin: 8px 0 0 0;
    padding-left: 18px;
    font-size: 12px;
    line-height: 1.5;
    color: #e0e0e0;
  }
</style>
