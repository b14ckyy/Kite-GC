<!--
  SPDX-License-Identifier: GPL-3.0-or-later
  Copyright (C) 2026 Marc Hoffmann (b14ckyy)
-->

<script lang="ts" module>
  import type { WpDetailLine } from '$lib/helpers/missionWpDetails';

  export interface WpDetail {
    title: string;
    lines: WpDetailLine[];
    /** View mode: the pencil that opens this item's editor on the map; null where there is none. */
    pencil: { active: boolean; disabled: boolean; title: string; onclick: () => void } | null;
  }
</script>

<script lang="ts">
  // The selected item's values under the mission list.
  import { t } from 'svelte-i18n';
  import Button from '$lib/components/panel/Button.svelte';

  let { detail, editing }: { detail: WpDetail; editing: boolean } = $props();
</script>

<!-- No internal scroll: the PanelShell footer is pinned and the column scrolls as a last resort. -->
<div class="wp-detail">
  <div class="detail-header">
    {detail.title}
    {#if detail.pencil}
      <Button variant="mode" icon="edit" active={detail.pencil.active} disabled={detail.pencil.disabled} title={detail.pencil.title}
        onclick={detail.pencil.onclick} />
    {/if}
  </div>
  {#each detail.lines as p}
    <div class="detail-row"><span class="detail-label">{p.label}</span><span class="detail-value">{p.value}</span></div>
  {/each}
  {#if editing}<div class="detail-hint">{$t('mission.clickMarkerHint')}</div>{/if}
</div>

<style>
  .wp-detail { padding: 6px 8px; border: 1px solid #333; border-radius: 4px; background: #1e1e1e; }
  .detail-header { display: flex; align-items: center; justify-content: space-between; gap: 6px; font-weight: bold; font-size: 13px; color: #37a8db; margin-bottom: 4px; padding-bottom: 3px; border-bottom: 1px solid #333; }
  .detail-row { display: flex; justify-content: space-between; padding: 1px 0; font-size: 12px; }
  .detail-label { color: #888; font-size: 11px; }
  .detail-value { color: #ccc; font-size: 12px; }
  .detail-hint { color: #37a8db; font-size: 11px; text-align: center; margin-top: 4px; font-style: italic; }
</style>
