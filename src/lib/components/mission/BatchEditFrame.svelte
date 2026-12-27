<!--
  SPDX-License-Identifier: GPL-3.0-or-later
  Copyright (C) 2026 Marc Hoffmann (b14ckyy)
-->

<script lang="ts">
  // Shell of the batch edit popups: placement at the anchor, the close rules, header and Apply. The protocol
  // popup supplies the rows, the field load and what Apply does.
  import { untrack, type Snippet } from 'svelte';
  import { get } from 'svelte/store';
  import { t } from 'svelte-i18n';
  import { batchEdit, closeBatchEdit, type BatchOwner } from '$lib/stores/batchEdit';
  import { autopilotSystem } from '$lib/stores/autopilotContext';

  let { owner, selKey, count, busy, onload, onapply, children }: {
    owner: BatchOwner;
    /** Identity of the selection: a change while open reloads the fields, value edits keep them. */
    selKey: string;
    count: number;
    busy: boolean;
    onload: () => void;
    onapply: () => void;
    children: Snippet;
  } = $props();

  const anchor = $derived($batchEdit?.owner === owner ? $batchEdit : null);
  const close = () => closeBatchEdit(owner);

  let loadedKey = '';
  $effect(() => {
    const key = anchor ? selKey : '';
    if (key && key !== loadedKey) untrack(onload);
    loadedKey = key;
  });

  // Leaving edit mode clears the selection.
  $effect(() => {
    if (anchor && count === 0) close();
  });

  // The selection belongs to the editor of the system it was made on.
  let lastSystem = get(autopilotSystem); // plain (not $state) → the effect only tracks the store
  $effect(() => {
    const s = $autopilotSystem;
    if (s !== lastSystem) { lastSystem = s; close(); }
  });

  // Click / tap outside closes it, except on the map and the waypoint table: picks there change the
  // selection, and the layer moves or closes the popup with it.
  let popupEl: HTMLDivElement | undefined = $state();
  function onWinPointerDown(e: PointerEvent) {
    if (!anchor) return;
    if (popupEl && e.target instanceof Node && popupEl.contains(e.target)) return;
    if (e.target instanceof Element && e.target.closest('.leaflet-container, .wp-row')) return;
    close();
  }

  // Right of the marker, or left of it where the window ends.
  let popW = $state(0);
  let popH = $state(0);
  const pos = $derived.by(() => {
    const a = anchor;
    if (!a) return { x: 0, y: 0 };
    const x = a.right + 8 + popW > window.innerWidth ? a.left - 8 - popW : a.right + 8;
    return { x: Math.max(0, Math.min(x, window.innerWidth - popW)), y: Math.max(0, Math.min(a.top, window.innerHeight - popH)) };
  });
</script>

<svelte:window
  onkeydown={(e) => { if (e.key === 'Escape') close(); }}
  onpointerdown={onWinPointerDown}
/>

{#if anchor}
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="batch-popup ctl-flight" bind:this={popupEl} bind:offsetWidth={popW} bind:offsetHeight={popH} style="left:{pos.x}px; top:{pos.y}px;">
    <div class="bp-header">
      <span class="bp-title">{$t('mission.batchEdit')} · {count}</span>
      <button class="bp-x" onclick={close} title={$t('video.close')}>✕</button>
    </div>

    {@render children()}

    <div class="bp-actions">
      <button class="bp-apply" onclick={onapply} disabled={busy}>{$t('batch.apply')}</button>
    </div>
  </div>
{/if}

<style>
  /* Mix of side-panel frame + widget background, like the context menu. */
  .batch-popup {
    position: fixed;
    z-index: 1900;
    width: 290px;
    padding: 8px;
    background: rgba(30, 30, 30, 0.82);
    backdrop-filter: var(--panel-blur, blur(10px));
    -webkit-backdrop-filter: var(--panel-blur, blur(10px));
    border: 1px solid rgba(55, 168, 219, 0.35);
    border-radius: 8px;
    box-shadow: 0 6px 24px rgba(0, 0, 0, 0.5);
    color: #e0e0e0;
    font-size: 12px;
  }
  .bp-header {
    display: flex;
    align-items: center;
    margin-bottom: 8px;
    padding-bottom: 6px;
    border-bottom: 1px solid #444;
  }
  /* Wide enough that the value never collides with the unit (km/h), the same on every row. */
  .batch-popup :global(.ns-input) {
    width: 70px;
    padding-right: 30px;
  }
  .bp-title {
    flex: 1;
    font-weight: 600;
    color: #37a8db;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    font-size: 11px;
  }
  .bp-x {
    width: 18px;
    height: 18px;
    border: none;
    background: transparent;
    color: #aaa;
    cursor: pointer;
    border-radius: 3px;
  }
  .bp-x:hover {
    background: rgba(255, 255, 255, 0.12);
    color: #fff;
  }
  .bp-actions {
    display: flex;
    justify-content: flex-end;
    margin-top: 8px;
    padding-top: 8px;
    border-top: 1px solid #444;
  }
  .bp-apply {
    box-sizing: border-box;
    height: var(--ctl-h);
    background: rgba(55, 168, 219, 0.18);
    color: #cfe8f5;
    border: 1px solid rgba(55, 168, 219, 0.5);
    border-radius: 5px;
    padding: 0 14px;
    font-weight: 600;
    cursor: pointer;
  }
  .bp-apply:hover {
    background: rgba(55, 168, 219, 0.3);
  }
  .bp-apply:disabled {
    opacity: 0.5;
    cursor: default;
  }
</style>
