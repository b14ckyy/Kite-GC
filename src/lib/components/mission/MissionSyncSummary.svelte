<!--
  SPDX-License-Identifier: GPL-3.0-or-later
  Copyright (C) 2026 Marc Hoffmann (b14ckyy)
-->

<script lang="ts">
  // The waypoint count under the mission list and where the mission on screen is held (FC / file / library).
  import { t } from 'svelte-i18n';
  import type { SyncFlags } from '$lib/helpers/missionProvenance';

  let { label, modified, flags }: { label: string; modified: boolean; flags: SyncFlags } = $props();
</script>

<div class="mission-summary">
  {label}
  {#if modified}<span class="dirty-badge">{$t('mission.modified')}</span>{/if}
  {#if flags.fc}<span class="prov-badge prov-fc" title={$t('mission.provFcTip')}>{$t('mission.provFc')}</span>{/if}
  {#if flags.file}<span class="prov-badge prov-file" title={$t('mission.provFileTip')}>{$t('mission.provFile')}</span>{/if}
  {#if flags.db}<span class="prov-badge prov-db" title={$t('mission.provDbTip')}>{$t('mission.provDb')}</span>{/if}
</div>

<style>
  .mission-summary { display: flex; align-items: center; justify-content: center; gap: 4px; padding: 3px; font-size: 12px; color: #888; flex-wrap: wrap; }
  .dirty-badge { background: #f39c12; color: #1a1a1a; padding: 1px 6px; border-radius: 8px; font-size: 11px; font-weight: bold; }
  .prov-badge { color: #fff; padding: 1px 6px; border-radius: 8px; font-size: 11px; font-weight: bold; }
  .prov-fc { background: #37a8db; }
  .prov-file { background: #6c7a89; }
  .prov-db { background: #59aa29; }
</style>
