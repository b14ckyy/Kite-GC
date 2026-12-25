<!--
  SPDX-License-Identifier: GPL-3.0-or-later
  Copyright (C) 2026 Marc Hoffmann (b14ckyy)
-->

<script lang="ts">
  // Connect progress frame (stores/connection `connectProgress`): one bar per phase. `floating` hangs it
  // right-aligned under the element it is declared in, moved into the panels layer: the title bar's
  // layer stacks below the panels.
  import { t } from 'svelte-i18n';
  import ProgressBar from '$lib/components/panel/ProgressBar.svelte';
  import { connectProgress, type ConnectPhase } from '$lib/stores/connection';

  let {
    floating = false,
  }: {
    /** Off: inline, the full width of the parent. */
    floating?: boolean;
  } = $props();

  const LABELS: Record<ConnectPhase, string> = {
    link: 'connection.progressLink',
    handshake: 'connection.progressHandshake',
    config: 'connection.progressConfig',
  };

  const p = $derived($connectProgress);

  /** Placed from the anchor's rect in the layer's logical px, below the bar the anchor sits in (its
   *  offset parent); re-placed on every progress change, as the title bar re-flows while connecting. */
  function floatBelowAnchor(node: HTMLDivElement, _progress: unknown) {
    const anchor = node.parentElement;
    const layer = document.querySelector<HTMLElement>('.ui-scale.panels-layer');
    if (!floating || !anchor || !layer) return;
    const place = () => {
      if (!anchor.isConnected || !layer.offsetWidth) return;
      const btn = anchor.getBoundingClientRect();
      const bar = (anchor.offsetParent ?? anchor).getBoundingClientRect();
      const box = layer.getBoundingClientRect();
      const scale = box.width / layer.offsetWidth;
      node.style.top = `${(bar.bottom - box.top) / scale + 6}px`;
      node.style.right = `${(box.right - btn.right) / scale}px`;
    };
    layer.appendChild(node);
    place();
    const ro = new ResizeObserver(place);
    ro.observe(anchor);
    window.addEventListener('resize', place);
    // node.remove(): a parent torn down around the moved node leaves it behind otherwise.
    return {
      update: place,
      destroy: () => { ro.disconnect(); window.removeEventListener('resize', place); node.remove(); },
    };
  }
</script>

{#if p}
  <div class="cpg" class:floating use:floatBelowAnchor={p}>
    <ProgressBar
      size="sm"
      label={$t(LABELS[p.phase])}
      value={p.total > 0 ? (p.current / p.total) * 100 : null}
      counter={p.total > 0 ? `${p.current} / ${p.total}` : ''}
    />
  </div>
{/if}

<style>
  .cpg {
    box-sizing: border-box;
    padding: 6px 8px;
    border: 1px solid #555;
    border-radius: 4px;
    background: rgba(30, 30, 30, 0.92);
  }
  /* Over the panels (150 / 160), under the dialogs. Before the move (no panels layer): below the anchor.
     No pointer events: the layer gives them to its direct children, and this only informs. */
  .cpg.floating {
    pointer-events: none;
    position: absolute;
    top: calc(100% + 6px);
    right: 0;
    z-index: 600;
    width: 220px;
  }
</style>
