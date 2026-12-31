<!--
  SPDX-License-Identifier: GPL-3.0-or-later
  Copyright (C) 2026 Marc Hoffmann (b14ckyy)
-->

<script lang="ts">
  // One-line notice of the panel kit inside a panel's field (state of the data, a lock, a pending step), with
  // an optional action button and an optional close button on the right.
  import type { Snippet } from 'svelte';
  import Button, { iconSvg } from './Button.svelte';

  let {
    variant = 'info',
    text = '',
    actionLabel = '',
    actionDisabled = false,
    onaction = undefined,
    ondismiss = undefined,
    dismissLabel = '',
    children = undefined,
  }: {
    variant?: 'info' | 'warn' | 'ok';
    text?: string;
    actionLabel?: string;
    actionDisabled?: boolean;
    onaction?: () => void;
    ondismiss?: () => void;
    /** Title and aria-label of the close button. */
    dismissLabel?: string;
    /** Replaces `text`. */
    children?: Snippet;
  } = $props();

  const icon = $derived(variant === 'warn' ? 'warning' : variant === 'ok' ? 'check' : 'info');
</script>

<div class="kbn kbn-{variant}" role="status">
  <span class="kbn-icon">{@html iconSvg(icon)}</span>
  <span class="kbn-text" title={text || undefined}>{#if children}{@render children()}{:else}{text}{/if}</span>
  {#if actionLabel && onaction}
    <Button size="sm" variant={variant === 'warn' ? 'warning' : 'standard'} disabled={actionDisabled} onclick={onaction}>{actionLabel}</Button>
  {/if}
  {#if ondismiss}
    <button type="button" class="kbn-close" title={dismissLabel} aria-label={dismissLabel} onclick={ondismiss}>{@html iconSvg('close')}</button>
  {/if}
</div>

<style>
  .kbn {
    display: flex;
    align-items: center;
    gap: 8px;
    min-height: 32px;
    padding: 4px 6px 4px 10px;
    border: 1px solid;
    border-radius: 4px;
    font-size: 12px;
    line-height: 1.35;
  }
  .kbn-icon { display: inline-flex; flex-shrink: 0; }
  .kbn-icon :global(svg) { width: 15px; height: 15px; display: block; }
  .kbn-text { flex: 1; min-width: 0; }
  .kbn-close {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
    width: 24px;
    height: 24px;
    padding: 0;
    border: none;
    border-radius: 4px;
    background: none;
    color: inherit;
    opacity: 0.7;
    cursor: pointer;
  }
  .kbn-close:hover { opacity: 1; background: rgba(255, 255, 255, 0.08); }
  .kbn-close :global(svg) { width: 14px; height: 14px; display: block; }

  .kbn-info {
    background: rgba(55, 168, 219, 0.1);
    border-color: rgba(55, 168, 219, 0.4);
    color: #b9dff2;
  }
  .kbn-info .kbn-icon { color: #37a8db; }
  .kbn-warn {
    background: rgba(243, 156, 18, 0.12);
    border-color: rgba(243, 156, 18, 0.5);
    color: #f5c77a;
  }
  .kbn-warn .kbn-icon { color: #f39c12; }
  .kbn-ok {
    background: rgba(89, 170, 41, 0.12);
    border-color: rgba(89, 170, 41, 0.5);
    color: #b7e09c;
  }
  .kbn-ok .kbn-icon { color: #59aa29; }
</style>
