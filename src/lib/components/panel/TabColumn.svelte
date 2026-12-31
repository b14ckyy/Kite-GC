<!--
  SPDX-License-Identifier: GPL-3.0-or-later
  Copyright (C) 2026 Marc Hoffmann (b14ckyy)
-->

<script lang="ts" module>
  export interface TabColumnItem {
    id: string;
    label: string;
    /** Inline SVG markup, drawn in currentColor. */
    icon?: string;
  }
</script>

<script lang="ts">
  // Vertical category tabs of the panel kit, made for the fullscreen shell's left column (`params` slot).
  let {
    items,
    value,
    onchange,
  }: {
    items: TabColumnItem[];
    value: string;
    onchange: (id: string) => void;
  } = $props();
</script>

<div class="ktc" role="tablist" aria-orientation="vertical">
  {#each items as it (it.id)}
    <button
      type="button"
      role="tab"
      class="ktc-item"
      class:active={it.id === value}
      aria-selected={it.id === value}
      title={it.label}
      onclick={() => { if (it.id !== value) onchange(it.id); }}
    >
      {#if it.icon}<span class="ktc-icon">{@html it.icon}</span>{/if}
      <span class="ktc-label">{it.label}</span>
    </button>
  {/each}
</div>

<style>
  .ktc {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .ktc-item {
    position: relative;
    display: flex;
    align-items: center;
    gap: 8px;
    height: 32px;
    padding: 0 10px 0 12px;
    border: 1px solid transparent;
    border-radius: 4px;
    background: transparent;
    color: #bdbdbd;
    font-family: inherit;
    font-size: 12px;
    text-align: left;
    cursor: pointer;
    transition: background 0.15s, color 0.15s, border-color 0.15s;
  }
  .ktc-item:hover:not(.active) {
    background: rgba(255, 255, 255, 0.05);
    color: #e0e0e0;
  }
  .ktc-item.active {
    background: rgba(55, 168, 219, 0.16);
    border-color: rgba(55, 168, 219, 0.35);
    color: #37a8db;
    font-weight: 600;
  }
  /* The accent bar on the column side. */
  .ktc-item.active::before {
    content: '';
    position: absolute;
    left: 3px;
    top: 6px;
    bottom: 6px;
    width: 3px;
    border-radius: 2px;
    background: #37a8db;
  }
  .ktc-icon { display: inline-flex; flex-shrink: 0; }
  .ktc-icon :global(svg) { width: 16px; height: 16px; display: block; }
  .ktc-label {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
