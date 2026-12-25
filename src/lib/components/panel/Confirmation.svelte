<!--
  SPDX-License-Identifier: GPL-3.0-or-later
  Copyright (C) 2026 Marc Hoffmann (b14ckyy)
-->

<script lang="ts" module>
  export interface ConfirmationOption {
    label: string;
    value: string;
    variant?: 'standard' | 'data' | 'warning' | 'danger';
    side?: 'left' | 'right';
  }
</script>

<script lang="ts">
  // Confirmation dialog type on the Dialog shell (Dev-Docs active/UI_UNIFICATION.md). The text scrolls
  // past `maxHeight`; title, checkbox and buttons stay. Every button is the caller's, none is built in.
  import { t } from 'svelte-i18n';
  import Dialog from './Dialog.svelte';
  import Button from './Button.svelte';

  let {
    title,
    message,
    options = [],
    checkbox = undefined,
    blocking = true,
    maxWidth = 640,
    maxHeight = 260,
    onresult,
  }: {
    title: string;
    /** Plain text, line breaks kept. */
    message: string;
    /** Empty: a single OK (result 'ok'). */
    options?: ConfirmationOption[];
    checkbox?: { label: string; checked?: boolean };
    /** Only the buttons end it; off: Escape and a backdrop click end it with null. */
    blocking?: boolean;
    maxWidth?: number;
    maxHeight?: number;
    onresult: (value: string | null, checked: boolean) => void;
  } = $props();

  const MIN_WIDTH = 390;

  // svelte-ignore state_referenced_locally
  let checked = $state(checkbox?.checked ?? false);

  const left = $derived(options.filter((o) => o.side === 'left'));
  const right = $derived(options.filter((o) => o.side !== 'left'));

  function finish(value: string | null) {
    onresult(value, checked);
  }

  // Blocking still takes Escape, so the key does not reach the page behind the backdrop.
  const swallow = () => {};
</script>

<Dialog
  {title}
  width={Math.min(MIN_WIDTH, maxWidth)}
  {maxWidth}
  {maxHeight}
  titleAlign="center"
  framed={false}
  role="alertdialog"
  onclose={blocking ? swallow : () => finish(null)}
  closeOnBackdrop={!blocking}
>
  <div class="cf-text">{message}</div>
  {#snippet buttons()}
    {#if checkbox}
      <label class="cf-check">
        <input type="checkbox" bind:checked />
        <span>{checkbox.label}</span>
      </label>
    {/if}
    {#if options.length === 0}
      <Button variant="data" onclick={() => finish('ok')}>{$t('dialog.ok')}</Button>
    {:else}
      <div class="cf-row">
        {#if left.length}
          <div class="cf-group cf-left">
            {#each left as o}
              <Button variant={o.variant ?? 'standard'} onclick={() => finish(o.value)}>{o.label}</Button>
            {/each}
          </div>
        {/if}
        {#if right.length}
          <div class="cf-group cf-right">
            {#each right as o}
              <Button variant={o.variant ?? 'standard'} onclick={() => finish(o.value)}>{o.label}</Button>
            {/each}
          </div>
        {/if}
      </div>
    {/if}
  {/snippet}
</Dialog>

<style>
  .cf-text {
    font-size: 12px;
    line-height: 1.5;
    color: #bbb;
    white-space: pre-line;
  }

  /* A full-width item in the button row: outside the scroller, so it never scrolls away. */
  .cf-check {
    flex: 1 0 100%;
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 12px;
    color: #e0e0e0;
    cursor: pointer;
  }
  .cf-check input { margin: 0; accent-color: #37a8db; }

  /* Both sides start in the top row and wrap within themselves. A grid, not flex shrink: the right
     track keeps its full width until the left one is down to a single column. */
  .cf-row {
    flex: 1 1 100%;
    min-width: 0;
    display: grid;
    grid-template-columns: minmax(min-content, 1fr) auto;
    column-gap: 8px;
    align-items: start;
  }
  .cf-group {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
  .cf-left { grid-column: 1; }
  .cf-right {
    grid-column: 2;
    justify-content: flex-end;
  }
</style>
