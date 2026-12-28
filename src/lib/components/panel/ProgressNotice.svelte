<!--
  SPDX-License-Identifier: GPL-3.0-or-later
  Copyright (C) 2026 Marc Hoffmann (b14ckyy)
-->

<script lang="ts">
  // Progress notice (Dev-Docs active/UI_UNIFICATION.md): title, counter, bar. No buttons: the caller removes
  // it when the work is done. Declare it outside a PanelShell: a blurred ancestor traps `fixed`.
  import { modalLayer } from '$lib/actions/modalLayer';
  import { onMount } from 'svelte';
  import { escapeKey } from '$lib/actions/escapeKey';
  import ProgressBar from './ProgressBar.svelte';

  let {
    title,
    value = null,
    counter = '',
    blocking = false,
    inline = false,
    width = 380,
  }: {
    title: string;
    /** Percent, 0 to 100. null: a wave instead of a bar. */
    value?: number | null;
    /** Free text between title and bar, e.g. "3 of 12 flights". */
    counter?: string;
    /** Centred on a dimmed backdrop that takes every click and key. Off: at the top edge of the screen. */
    blocking?: boolean;
    /** Not blocking and placed by the caller's own layout (below the replay player). */
    inline?: boolean;
    width?: number;
  } = $props();

  let box = $state<HTMLDivElement | null>(null);

  // The focus leaves the control that started the work, so Enter cannot start it twice.
  onMount(() => {
    if (blocking) box?.focus();
  });

  const swallow = () => {};

  function trapTab(e: KeyboardEvent) {
    if (blocking && e.key === 'Tab') e.preventDefault();
  }
</script>

<svelte:window onkeydown={trapTab} />

{#snippet notice()}
  <div class="kpn-box" style:width={`min(${width}px, 100%)`} role="status" aria-live="polite" tabindex="-1" bind:this={box}>
    <div class="kpn-title">{title}</div>
    {#if counter}<div class="kpn-counter">{counter}</div>{/if}
    <ProgressBar {value} size="md" />
  </div>
{/snippet}

{#if blocking}
  <div class="kpn-backdrop" use:modalLayer use:escapeKey={swallow}>{@render notice()}</div>
{:else if inline}
  {@render notice()}
{:else}
  <div class="kpn-top">{@render notice()}</div>
{/if}

<style>
  .kpn-backdrop {
    position: fixed;
    inset: 0;
    z-index: 10000;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 8px;
    background: rgba(0, 0, 0, 0.55);
  }

  /* Below the toolbar, centred; takes no clicks beside the box. */
  .kpn-top {
    position: fixed;
    top: calc(var(--toolbar-h, 53px) + 8px);
    left: 0;
    right: 0;
    z-index: 600;
    display: flex;
    justify-content: center;
    padding: 0 8px;
    pointer-events: none;
  }

  .kpn-box {
    box-sizing: border-box;
    padding: 8px 14px 12px;
    border-radius: 8px;
    background: rgba(30, 30, 30, 0.92);
    box-shadow: 0 4px 16px rgba(0, 0, 0, 0.55);
    color: #e0e0e0;
    font-family: 'Segoe UI', Tahoma, sans-serif;
    pointer-events: auto;
  }
  .kpn-box:focus { outline: none; }

  .kpn-title {
    font-size: 13px;
    font-weight: 700;
  }
  .kpn-counter {
    margin-top: 2px;
    font-size: 12px;
    text-align: center;
    color: #bbb;
    font-variant-numeric: tabular-nums;
  }
  .kpn-box :global(.kpb) { margin-top: 8px; }
</style>
