<!--
  SPDX-License-Identifier: GPL-3.0-or-later
  Copyright (C) 2027 Marc Hoffmann (b14ckyy)
-->

<!-- ConnectionHistory: button + drop-down with the recent links of the current transport (TCP or UDP).
     A pick fills host and port through `onPick`; it never connects. -->
<script lang="ts">
  import { t } from 'svelte-i18n';
  import { settings } from '$lib/stores/settings';
  import type { NetHistoryEntry, NetTransport } from '$lib/helpers/netHistory';
  import { escapeKey } from '$lib/actions/escapeKey';

  let {
    transport,
    hostEl,
    portEl,
    stacked = false,
    disabled = false,
    onPick,
  }: {
    transport: NetTransport;
    /** The row's host and port fields: the list's columns take their widths and, inline, sit under them. */
    hostEl?: HTMLElement;
    portEl?: HTMLElement;
    stacked?: boolean;
    disabled?: boolean;
    onPick: (entry: NetHistoryEntry) => void;
  } = $props();

  /** EDGE must match `.ch-pop` border + padding. */
  const EDGE = 5;
  const TAG_COL = 44;

  let open = $state(false);
  let rootEl = $state<HTMLDivElement | null>(null);
  let popEl = $state<HTMLDivElement | null>(null);

  const entries = $derived($settings.netHistory[transport] ?? []);
  const label = $derived($t('connection.recentConnections'));

  function close() {
    open = false;
  }

  $effect(() => {
    if (disabled) open = false;
  });

  function pick(e: NetHistoryEntry) {
    onPick(e);
    close();
  }

  /** Column widths from the real fields (layout px, the chrome is scaled). Inline, the bubble moves into the panels
   *  layer like MapSearch's (the title bar's layer stacks below the panels) and is placed in its logical px. */
  function placePop(node: HTMLDivElement) {
    const layer = stacked ? null : document.querySelector<HTMLElement>('.ui-scale.panels-layer');
    const place = () => {
      const h = hostEl?.getBoundingClientRect();
      const p = portEl?.getBoundingClientRect();
      let gap: number | null = null;
      if (hostEl && portEl && h && p && hostEl.offsetWidth) {
        // Negative when a narrow stacked row has wrapped the port field onto the next line.
        gap = Math.max(0, (p.left - h.right) / (h.width / hostEl.offsetWidth));
        node.style.setProperty('--ch-host-w', `${hostEl.offsetWidth}px`);
        node.style.setProperty('--ch-port-w', `${portEl.offsetWidth}px`);
        node.style.setProperty('--ch-gap', `${gap}px`);
      }
      if (!layer?.offsetWidth || !rootEl) return;
      const box = layer.getBoundingClientRect();
      const scale = box.width / layer.offsetWidth;
      const btn = rootEl.getBoundingClientRect();
      node.style.top = `${(Math.max(btn.bottom, h?.bottom ?? 0) - box.top) / scale + 6}px`;
      const left = h && gap !== null ? (h.left - box.left) / scale - EDGE - TAG_COL - gap : (btn.left - box.left) / scale;
      node.style.left = `${Math.max(4, left)}px`;
    };
    if (!layer) {
      place();
      return;
    }
    layer.appendChild(node);
    place();
    // The root's own box: its parent in the toolbar row is `display: contents` and never resizes.
    let anchor = rootEl?.parentElement ?? null;
    while (anchor && getComputedStyle(anchor).display === 'contents') anchor = anchor.parentElement;
    const ro = new ResizeObserver(place);
    if (anchor) ro.observe(anchor);
    window.addEventListener('resize', place);
    // node.remove(): a parent torn down around the open bubble leaves the moved node behind otherwise.
    return { destroy: () => { ro.disconnect(); window.removeEventListener('resize', place); node.remove(); } };
  }

  // Capture phase, as the phone popout's own outside-tap: a surface that stops propagation still closes it.
  $effect(() => {
    if (!open) return;
    const onDown = (e: PointerEvent) => {
      const target = e.target;
      if (!(target instanceof Node) || (!rootEl?.contains(target) && !popEl?.contains(target))) close();
    };
    window.addEventListener('pointerdown', onDown, true);
    return () => window.removeEventListener('pointerdown', onDown, true);
  });
</script>

<div class="ch-root" class:stacked bind:this={rootEl}>
  <button
    class="ch-btn"
    class:active={open}
    {disabled}
    onclick={() => (open = !open)}
    title={label}
    aria-label={label}
    aria-expanded={open}
  >
    <!-- clock with a counter-clockwise arrow -->
    <svg viewBox="0 0 24 24" aria-hidden="true">
      <path d="M4.5 12a7.5 7.5 0 1 0 2.2-5.3" />
      <path d="M6.7 2.9v3.8h3.8" />
      <path d="M12 8v4l2.8 1.8" />
    </svg>
  </button>
  {#if open}
    <div
      class="ch-pop"
      class:stacked
      bind:this={popEl}
      use:placePop
      use:escapeKey={close}
      style:--ch-tag="{TAG_COL}px"
      role="group"
      aria-label={label}
    >
      {#if entries.length === 0}
        <div class="ch-status" role="status">{$t('connection.noRecentConnections')}</div>
      {:else}
        {#each entries as e (`${e.host}:${e.port}`)}
          <button class="ch-row" onclick={() => pick(e)} title="{e.host}:{e.port}">
            <span class="ch-tag">{e.tag ?? ''}</span>
            <span class="ch-host">{e.host}</span>
            <span class="ch-port">{e.port}</span>
          </button>
        {/each}
      {/if}
    </div>
  {/if}
</div>

<style>
  .ch-root {
    position: relative;
    display: flex;
    flex: none;
  }
  /* Stacked: the list hangs below the whole form (`.cc-stacked` is its containing block), not over row 2. */
  .ch-root.stacked {
    position: static;
  }

  .ch-btn {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 28px;
    height: 28px;
    box-sizing: border-box;
    padding: 0;
    background: #434343;
    border: 1px solid #555;
    border-radius: 4px;
    color: #cfcfcf;
    cursor: pointer;
    transition: background-color 0.2s, color 0.2s, border-color 0.2s;
  }
  .ch-btn:disabled {
    opacity: 0.5;
    cursor: default;
  }
  .ch-btn:hover:not(:disabled) {
    background: rgba(55, 168, 219, 0.18);
    color: #e0e0e0;
  }
  .ch-btn.active {
    background: rgba(55, 168, 219, 0.22);
    border-color: #37a8db;
    color: #37a8db;
  }
  .ch-btn svg {
    display: block;
    width: 16px;
    height: 16px;
    fill: none;
    stroke: currentColor;
    stroke-width: 2;
    stroke-linecap: round;
    stroke-linejoin: round;
  }

  /* Border + padding = EDGE in the script. */
  .ch-pop {
    position: absolute;
    top: calc(100% + 6px);
    left: 0;
    z-index: 1200;
    box-sizing: content-box;
    width: calc(var(--ch-tag) + var(--ch-host-w, 150px) + var(--ch-port-w, 72px) + 2 * var(--ch-gap, 4px));
    padding: 4px;
    background: rgba(46, 46, 46, 0.96);
    border: 1px solid rgba(55, 168, 219, 0.45);
    border-radius: 6px;
    box-shadow: 0 6px 20px rgba(0, 0, 0, 0.45);
    color: #cfcfcf;
    font-size: 12px;
    text-align: left;
    cursor: default;
  }
  .ch-pop.stacked {
    z-index: 10;
  }

  .ch-status {
    padding: 6px 9px;
    color: #949494;
  }

  .ch-row {
    display: grid;
    grid-template-columns: var(--ch-tag) var(--ch-host-w, 150px) var(--ch-port-w, 72px);
    column-gap: var(--ch-gap, 4px);
    align-items: center;
    width: 100%;
    box-sizing: border-box;
    min-height: 26px;
    padding: 0;
    background: transparent;
    border: 0;
    border-radius: 4px;
    color: #e0e0e0;
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  .ch-row:hover,
  .ch-row:focus-visible {
    background: rgba(55, 168, 219, 0.18);
    outline: none;
  }
  .ch-tag {
    padding-left: 6px;
    color: #949494;
    font-size: 10px;
    font-weight: 600;
    letter-spacing: 0.04em;
  }
  /* 9 px = the fields' border + padding, so the text lines up with what they show. */
  .ch-host,
  .ch-port {
    min-width: 0;
    padding: 0 9px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
