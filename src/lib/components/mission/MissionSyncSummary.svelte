<!--
  SPDX-License-Identifier: GPL-3.0-or-later
  Copyright (C) 2026 Marc Hoffmann (b14ckyy)
-->

<script lang="ts">
  // The waypoint count under the mission list and where the mission on screen is held (FC / file / library).
  import { t } from 'svelte-i18n';
  import { hasNoSource, type SyncFlag, type SyncStates } from '$lib/helpers/missionProvenance';

  let { label, states }: { label: string; states: SyncStates } = $props();

  const BADGES: { flag: SyncFlag; label: string; tip: string; changedTip: string }[] = [
    { flag: 'fc', label: 'mission.provFc', tip: 'mission.provFcTip', changedTip: 'mission.provFcChangedTip' },
    { flag: 'file', label: 'mission.provFile', tip: 'mission.provFileTip', changedTip: 'mission.provFileChangedTip' },
    { flag: 'db', label: 'mission.provDb', tip: 'mission.provDbTip', changedTip: 'mission.provDbChangedTip' },
  ];
</script>

<div class="mission-summary">
  {label}
  {#if hasNoSource(states)}<span class="dirty-badge">{$t('mission.modified')}</span>{/if}
  {#each BADGES as b (b.flag)}
    {#if states[b.flag] !== 'none'}
      {@const changed = states[b.flag] === 'changed'}
      <span class="prov-badge prov-{b.flag}" class:changed title={$t(changed ? b.changedTip : b.tip)}>{$t(b.label)}</span>
    {/if}
  {/each}
</div>

<style>
  .mission-summary { display: flex; align-items: center; justify-content: center; gap: 4px; padding: 3px; font-size: 12px; color: #888; flex-wrap: wrap; }
  .dirty-badge { background: #f39c12; color: #1a1a1a; padding: 1px 6px; border-radius: 8px; font-size: 11px; font-weight: bold; }
  /* The border takes a pixel of the padding: solid and dashed badges keep the plain badge's size. */
  .prov-badge { color: #fff; background: var(--prov); border: 1px solid var(--prov); padding: 0 5px; border-radius: 8px; font-size: 11px; font-weight: bold; }
  .prov-badge.changed { color: var(--prov); background: transparent; border-style: dashed; }
  .prov-fc { --prov: #37a8db; }
  .prov-file { --prov: #6c7a89; }
  .prov-db { --prov: #59aa29; }
</style>
