<!--
  SPDX-License-Identifier: GPL-3.0-or-later
  Copyright (C) 2026 Marc Hoffmann (b14ckyy)
-->

<!-- WpEditorRow.svelte: a label + control row of the map's waypoint editor (styles: MissionLayer.svelte). -->
<script lang="ts">
  import type { Snippet } from 'svelte';

  type Props = { label: string; tooltip?: string; unit?: string; class?: string; children: Snippet };
  let { label, tooltip, unit, class: cls = '', children }: Props = $props();
</script>

<div class="wpe-row {cls}">
  <!-- svelte-ignore a11y_label_has_associated_control -->
  <label>{label}{#if tooltip}{' '}<span class="wpe-info" title={tooltip}>ⓘ</span>{/if}</label>
  {@render children()}
  {#if unit}<span class="wpe-unit">{unit}</span>{/if}
</div>
