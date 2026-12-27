<!--
  SPDX-License-Identifier: GPL-3.0-or-later
  Copyright (C) 2026 Marc Hoffmann (b14ckyy)
-->

<script lang="ts" module>
  /** The altitude reference switch: acts on click; on a mixed selection it shows "mixed" until one is set. */
  export interface BatchRef {
    text: string;
    mixed: boolean;
    title: string;
    disabled: boolean;
    onclick: () => void;
  }
</script>

<script lang="ts">
  // One field row of a batch edit popup: label, the control, optionally the reference switch and a warning line.
  import type { Snippet } from 'svelte';
  import { t } from 'svelte-i18n';

  let { label, ref, warn = '', children }: {
    label: string;
    ref?: BatchRef;
    warn?: string;
    children: Snippet;
  } = $props();
</script>

<div class="bp-row">
  <span class="bp-label">{label}</span>
  {@render children()}
  {#if ref}
    <button class="bp-toggle" onclick={ref.onclick} disabled={ref.disabled} title={ref.title}>
      {ref.mixed ? $t('batch.mixed') : ref.text}
    </button>
  {/if}
</div>
{#if warn}
  <div class="bp-warn">{warn}</div>
{/if}

<style>
  .bp-row {
    display: flex;
    align-items: center;
    gap: 6px;
    margin-bottom: 6px;
  }
  .bp-label {
    width: 46px;
    color: #999;
    flex-shrink: 0;
  }
  .bp-toggle {
    box-sizing: border-box;
    height: var(--ctl-h);
    flex-shrink: 0;
    min-width: 46px;
    background: #333;
    color: #cfe8f5;
    border: 1px solid rgba(55, 168, 219, 0.4);
    border-radius: 4px;
    padding: 0 6px;
    font-size: 11px;
    cursor: pointer;
  }
  .bp-toggle:disabled {
    opacity: 0.5;
    cursor: default;
  }
  .bp-warn {
    color: #f1c40f;
    font-size: 10.5px;
    line-height: 1.25;
    margin: -2px 0 6px;
  }
</style>
