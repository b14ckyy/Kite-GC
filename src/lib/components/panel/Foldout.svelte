<!--
  SPDX-License-Identifier: GPL-3.0-or-later
  Copyright (C) 2026 Marc Hoffmann (b14ckyy)
-->

<script lang="ts">
  // The shared fold-out section. Its content is rendered only while open: live content stays idle when closed.
  import type { Snippet } from 'svelte';

  let { title, open = $bindable(false), trailing = undefined, actions = undefined, children = undefined }: {
    title: string;
    open?: boolean;
    /** After the title, e.g. a count or a short state. */
    trailing?: Snippet;
    /** Controls at the right end of the head, laid over it outside the summary: a click on them never folds.
     *  The title is then cut to one line. */
    actions?: Snippet;
    children?: Snippet;
  } = $props();

  let actionsW = $state(0);
</script>

{#snippet details()}
  <details class="fo" bind:open>
    <summary class="fo-head" style:padding-right={actions ? `${actionsW + 18}px` : undefined}>
      <span class="fo-chevron" aria-hidden="true">▸</span>
      <span class="fo-title" title={actions ? title : undefined}>{title}</span>
      {#if trailing}<span class="fo-trail">{@render trailing()}</span>{/if}
    </summary>
    {#if open && children}<div class="fo-body">{@render children()}</div>{/if}
  </details>
{/snippet}

{#if actions}
  <div class="fo-wrap">
    {@render details()}
    <div class="fo-actions" bind:clientWidth={actionsW}>{@render actions()}</div>
  </div>
{:else}
  {@render details()}
{/if}

<style>
  /* 2 px taller than the buttons around it (--ctl-h): without their sharp frame it reads smaller. */
  .fo-head {
    display: flex;
    align-items: center;
    gap: 8px;
    box-sizing: border-box;
    min-height: calc(var(--ctl-h, 28px) + 2px);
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
  .fo-wrap {
    position: relative;
  }
  .fo-wrap .fo-title {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .fo-actions {
    position: absolute;
    top: 0;
    right: 11px;
    height: calc(var(--ctl-h, 28px) + 2px);
    display: flex;
    align-items: center;
    gap: 8px;
  }
</style>
