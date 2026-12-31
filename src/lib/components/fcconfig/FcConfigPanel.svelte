<!--
  SPDX-License-Identifier: GPL-3.0-or-later
  Copyright (C) 2026 Marc Hoffmann (b14ckyy)
-->

<script lang="ts">
  // FC Config: fullscreen panel with category tabs on the left, the active vehicle only. Parameter traffic
  // stops when the Parameters tab is left (Dev-Docs active/FC_CONFIG.md).
  import { onDestroy, untrack } from 'svelte';
  import { t } from 'svelte-i18n';
  import PanelShell from '$lib/components/panel/PanelShell.svelte';
  import TabColumn, { type TabColumnItem } from '$lib/components/panel/TabColumn.svelte';
  import FcStatusTab from './FcStatusTab.svelte';
  import ParamsTab from './ParamsTab.svelte';
  import ParamsFooter from './ParamsFooter.svelte';
  import { panelState, type FcConfigTab } from '$lib/stores/panelState';
  import { fcConfigSystem } from '$lib/stores/fcConfig';
  import { activeVehicle } from '$lib/stores/vehicles';
  import { connection } from '$lib/stores/connection';
  import { helperFor } from '$lib/helpers/fcconfig/system';
  import { resumeFcParams, startFcConfig, suspendFcParams } from '$lib/controllers/fcConfig';

  startFcConfig();

  const ICON_STATUS = '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M3 12h4l2.5-6 5 12 2.5-6h4"/></svg>';
  const ICON_PARAMS = '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><path d="M4 6h9M17 6h3M4 12h3M11 12h9M4 18h11M19 18h1"/><circle cx="15" cy="6" r="2"/><circle cx="9" cy="12" r="2"/><circle cx="17" cy="18" r="2"/></svg>';

  const tab = $derived($panelState.fcConfigTab);
  const items = $derived<TabColumnItem[]>([
    { id: 'status', label: $t('fcConfig.tabs.status'), icon: ICON_STATUS },
    { id: 'parameters', label: $t('fcConfig.tabs.parameters'), icon: ICON_PARAMS },
  ]);
  const systemLabel = $derived($fcConfigSystem ? $t(helperFor($fcConfigSystem).labelKey) : '');
  const version = $derived($activeVehicle?.fcVersion ?? $connection.fcInfo?.fc_version ?? '');

  // A slid-out panel stays mounted and keeps its transfers; only another tab or unmounting stops them.
  $effect(() => {
    const onScreen = tab === 'parameters';
    untrack(() => (onScreen ? resumeFcParams() : suspendFcParams()));
  });
  onDestroy(suspendFcParams);
</script>

{#snippet headerActions()}
  {#if systemLabel}<span class="fcc-sys">{systemLabel}{#if version}&nbsp;{version}{/if}</span>{/if}
{/snippet}

{#snippet params()}
  <TabColumn {items} value={tab} onchange={(id) => panelState.patch({ fcConfigTab: id as FcConfigTab })} />
{/snippet}

{#snippet body()}
  {#if tab === 'parameters'}
    <ParamsTab />
  {:else}
    <FcStatusTab />
  {/if}
{/snippet}

{#snippet footer()}
  <ParamsFooter />
{/snippet}

<div class="fcc-host" style="display: contents">
  <PanelShell
    variant="fullscreen"
    title={$t('fcConfig.title')}
    {headerActions}
    {params}
    {body}
    footer={tab === 'parameters' ? footer : undefined}
  />
</div>

<style>
  .fcc-host :global(.ps-params) {
    width: 180px;
    padding: 8px;
  }
  .fcc-sys {
    padding: 1px 8px;
    border: 1px solid #555;
    border-radius: 10px;
    font-size: 11px;
    color: #b8b8b8;
  }
</style>
