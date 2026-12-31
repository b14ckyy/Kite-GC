<!--
  SPDX-License-Identifier: GPL-3.0-or-later
  Copyright (C) 2026 Marc Hoffmann (b14ckyy)
-->

<script lang="ts">
  // One card of the Status tab: heading, label / value rows, and free content. `tail` adds cells to the row grid
  // (its spans use the global `stc-label` / `stc-value` classes).
  import type { Snippet } from 'svelte';
  import type { StatusRow } from '$lib/helpers/fcconfig/status';

  let {
    title,
    rows = undefined,
    tail = undefined,
    children = undefined,
  }: { title: string; rows?: StatusRow[]; tail?: Snippet; children?: Snippet } = $props();
</script>

<section class="stc">
  <h4 class="stc-head">{title}</h4>
  {#if rows || tail}
    <div class="stc-grid">
      {#each rows ?? [] as r (r.label)}
        <span class="stc-label">{r.label}</span>
        <span class="stc-value stc-{r.tone ?? 'plain'}">{r.value ?? '—'}</span>
      {/each}
      {#if tail}{@render tail()}{/if}
    </div>
  {/if}
  {#if children}{@render children()}{/if}
</section>

<style>
  .stc {
    min-width: 0;
    padding: 10px 12px;
    border: 1px solid #3a3a3a;
    border-radius: 4px;
    background: rgba(0, 0, 0, 0.12);
  }
  .stc-head {
    margin: 0 0 8px 0;
    font-size: 11px;
    font-weight: 600;
    color: #37a8db;
    text-transform: uppercase;
    letter-spacing: 0.5px;
  }
  .stc-grid {
    display: grid;
    grid-template-columns: auto 1fr;
    gap: 6px 12px;
    font-size: 12px;
    align-items: center;
  }
  .stc-grid :global(.stc-label) { color: #949494; }
  .stc-grid :global(.stc-value) {
    min-width: 0;
    color: #e0e0e0;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
    overflow-wrap: anywhere;
  }
  .stc-grid .stc-ok { color: #59aa29; }
  .stc-grid .stc-warn { color: #f5a623; }
  .stc-grid .stc-fault { color: #ff6b6b; }
</style>
