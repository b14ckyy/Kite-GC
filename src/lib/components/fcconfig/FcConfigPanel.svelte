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
  import ParamsHeader from './ParamsHeader.svelte';
  import ParamsActions from './ParamsActions.svelte';
  import StatusHeader from './StatusHeader.svelte';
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
  /** Panel width (layout px) below which the tab column shows icons only. */
  const COMPACT_BELOW = 1100;
  let panelW = $state(0);
  const compact = $derived(panelW > 0 && panelW < COMPACT_BELOW);

  /** Follows the shell's width: the shell, not the device, decides (a narrow desktop window behaves alike). */
  function watchPanel(node: HTMLElement) {
    const shell = node.closest<HTMLElement>('.ps');
    if (!shell) return;
    const ro = new ResizeObserver(() => { panelW = shell.offsetWidth; });
    ro.observe(shell);
    return { destroy: () => ro.disconnect() };
  }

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
  {#if systemLabel}<span class="fcc-sys" title="{systemLabel} {version}">{systemLabel}{#if version}&nbsp;{version}{/if}</span>{/if}
  <div class="fcc-tools">
    {#if tab === 'parameters'}<ParamsHeader {compact} />{:else}<StatusHeader {compact} />{/if}
  </div>
{/snippet}

{#snippet actions()}
  <ParamsActions {compact} />
{/snippet}

{#snippet params()}
  <div style="display: contents" use:watchPanel>
    <TabColumn {items} value={tab} {compact} footer={actions} onchange={(id) => panelState.patch({ fcConfigTab: id as FcConfigTab })} />
  </div>
{/snippet}

{#snippet body()}
  {#if tab === 'parameters'}
    <ParamsTab />
  {:else}
    <FcStatusTab />
  {/if}
{/snippet}

<div class="fcc-host" class:compact style="display: contents">
  <PanelShell
    variant="fullscreen"
    title={$t('fcConfig.title')}
    {headerActions}
    {params}
    {body}
  />
</div>

<style>
  .fcc-host :global(.ps-params) {
    width: 180px;
    padding: 8px;
  }
  .fcc-host.compact :global(.ps-params) {
    width: auto;
    padding: 6px;
  }
  /* The header actions take the free width: the tab's controls sit right, the firmware chip gives way first. The
     header row is the width container the tab controls query (`fcchead`). */
  .fcc-host :global(.ps-head) { container: fcchead / inline-size; }
  .fcc-host :global(.ps-head .ps-title) { flex-shrink: 0; }
  .fcc-host :global(.ps-head-actions) {
    flex: 1 1 auto;
    min-width: 0;
  }
  .fcc-sys {
    flex: 0 1000 auto;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    padding: 1px 8px;
    border: 1px solid #555;
    border-radius: 10px;
    font-size: 11px;
    color: #b8b8b8;
  }
  @container fcchead (max-width: 619px) {
    .fcc-sys { display: none; }
  }
  .fcc-tools {
    flex: 0 1 auto;
    min-width: 0;
    margin-left: auto;
  }
  /* Phone, dev builds: the Debug button (+page, over the panels at the bottom-left) may cover the pinned actions
     of the compact column (62 … 113 px). Reserve its height only when the two overlap; without the button
     `--phone-debug-w` is unset and the reserve is 0. */
  :global(html.is-phone) .fcc-host.compact :global(.ps-params) {
    padding-bottom: calc(6px + clamp(0px, min(
      113px + var(--safe-left, 0px) - var(--phone-bottom-w, 0px) - 8px,
      var(--phone-bottom-w, 0px) + var(--phone-debug-w, -9999px) - 62px - var(--safe-left, 0px)
    ) * 999, 34px));
  }
</style>
