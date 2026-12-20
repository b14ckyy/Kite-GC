<!--
  SPDX-License-Identifier: GPL-3.0-or-later
  Copyright (C) 2026 Marc Hoffmann (b14ckyy)
-->

<script lang="ts">
  // The shared fold-out section. Its content is rendered only while open: live content stays idle when closed.
  import type { Snippet } from 'svelte';

  let { title, open = $bindable(false), trailing = undefined, children = undefined }: {
    title: string;
    open?: boolean;
    /** After the title, e.g. a count or a short state. */
    trailing?: Snippet;
    children?: Snippet;
  } = $props();
</script>

<details class="fo" bind:open>
  <summary class="fo-head">
    <span class="fo-chevron" aria-hidden="true">▸</span>
    <span class="fo-title">{title}</span>
    {#if trailing}<span class="fo-trail">{@render trailing()}</span>{/if}
  </summary>
  {#if open && children}<div class="fo-body">{@render children()}</div>{/if}
</details>

<style>
  /* 2 px taller than the buttons around it (--ctl-h): without their sharp frame it reads smaller.
     --fo-head-h overrides it. */
  .fo-head {
    display: flex;
    align-items: center;
    gap: 8px;
    box-sizing: border-box;
    min-height: var(--fo-head-h, calc(var(--ctl-h, 28px) + 2px));
    padding: 0 10px;
    border: 1px solid #333;
    border-radius: 6px;
    background: rgba(255, 255, 255, 0.04);
    color: #37a8db;
    font-size: 12px;
    font-weight: 600;
    cursor: pointer;
    user-select: none;
    list-style: none;
  }
  .fo-head::-webkit-details-marker { display: none; }
  .fo-head:hover { border-color: #37a8db; }
  .fo-chevron {
    width: 16px;
    font-size: 20px;
    line-height: 1;
    text-align: center;
    transition: transform 0.15s;
  }
  .fo[open] > .fo-head > .fo-chevron { transform: rotate(90deg); }
  .fo-title {
    flex: 1;
    min-width: 0;
  }
  .fo-trail {
    color: #949494;
    font-variant-numeric: tabular-nums;
  }
  .fo-body {
    padding-top: 6px;
  }
</style>
