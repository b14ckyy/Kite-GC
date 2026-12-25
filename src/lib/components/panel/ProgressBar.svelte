<!--
  SPDX-License-Identifier: GPL-3.0-or-later
  Copyright (C) 2026 Marc Hoffmann (b14ckyy)
-->

<script lang="ts">
  // Progress bar of the panel kit, for a panel row or a small frame: a filled bar with `value`, a wave
  // running through the track for work that cannot be counted.
  let {
    value = null,
    label = '',
    counter = '',
    size = 'sm',
  }: {
    /** Percent, 0 to 100. null: no countable progress. */
    value?: number | null;
    label?: string;
    /** Free text on the right of the label, e.g. "3 of 12". */
    counter?: string;
    size?: 'sm' | 'md';
  } = $props();

  const pct = $derived(value == null ? null : Math.max(0, Math.min(100, value)));
</script>

<div class="kpb kpb-{size}">
  {#if label || counter}
    <div class="kpb-head">
      <span class="kpb-label">{label}</span>
      <span class="kpb-counter">{counter}</span>
    </div>
  {/if}
  <div
    class="kpb-track"
    role="progressbar"
    aria-valuemin={0}
    aria-valuemax={100}
    aria-valuenow={pct ?? undefined}
    aria-label={label || undefined}
  >
    {#if pct == null}
      <div class="kpb-wave"></div>
    {:else}
      <div class="kpb-fill" style:width="{pct}%"></div>
    {/if}
  </div>
</div>

<style>
  .kpb {
    width: 100%;
    font-family: 'Segoe UI', Tahoma, sans-serif;
  }
  .kpb-head {
    display: flex;
    justify-content: space-between;
    align-items: baseline;
    gap: 8px;
    margin-bottom: 3px;
    font-size: 11px;
    color: #bbb;
  }
  .kpb-counter {
    flex: none;
    color: #e0e0e0;
    font-variant-numeric: tabular-nums;
  }

  .kpb-track {
    position: relative;
    height: 6px;
    border-radius: 999px;
    background: #1b1b1b;
    box-shadow: inset 0 0 0 1px #444;
    overflow: hidden;
  }
  .kpb-md .kpb-track { height: 10px; }

  .kpb-fill {
    height: 100%;
    border-radius: 999px;
    background: #37a8db;
    transition: width 0.2s linear;
  }

  /* Transform only, so the compositor moves it: 40 % wide, from fully left of the track to fully right. */
  .kpb-wave {
    width: 40%;
    height: 100%;
    background: linear-gradient(90deg, transparent, #37a8db, transparent);
    animation: kpb-run 1.4s linear infinite;
    will-change: transform;
  }
  @keyframes kpb-run {
    from { transform: translateX(-100%); }
    to { transform: translateX(250%); }
  }
</style>
