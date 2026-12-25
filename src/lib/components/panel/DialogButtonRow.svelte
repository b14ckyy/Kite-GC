<!--
  SPDX-License-Identifier: GPL-3.0-or-later
  Copyright (C) 2026 Marc Hoffmann (b14ckyy)
-->

<script lang="ts" module>
  import type { ButtonIcon } from './Button.svelte';

  export interface DialogOption {
    label: string;
    value: string;
    variant?: 'standard' | 'data' | 'warning' | 'danger';
    side?: 'left' | 'right';
    icon?: ButtonIcon;
    disabled?: boolean;
  }
</script>

<script lang="ts">
  // Button row of the dialog types, for a Dialog's `buttons` snippet. Every button is the caller's: none is
  // built in, none is mandatory.
  import Button from './Button.svelte';

  let { options, onpick }: { options: DialogOption[]; onpick: (value: string) => void } = $props();

  const left = $derived(options.filter((o) => o.side === 'left'));
  const right = $derived(options.filter((o) => o.side !== 'left'));
</script>

{#snippet group(items: DialogOption[])}
  {#each items as o}
    <Button variant={o.variant ?? 'standard'} icon={o.icon} disabled={o.disabled} onclick={() => onpick(o.value)}>
      {o.label}
    </Button>
  {/each}
{/snippet}

<div class="dbr-row">
  {#if left.length}<div class="dbr-group dbr-left">{@render group(left)}</div>{/if}
  {#if right.length}<div class="dbr-group dbr-right">{@render group(right)}</div>{/if}
</div>

<style>
  /* Both sides start in the top row and wrap within themselves. A grid, not flex shrink: the right
     track keeps its full width until the left one is down to a single column. */
  .dbr-row {
    flex: 1 1 100%;
    min-width: 0;
    display: grid;
    grid-template-columns: minmax(min-content, 1fr) auto;
    column-gap: 8px;
    align-items: start;
  }
  .dbr-group {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
  .dbr-left { grid-column: 1; }
  .dbr-right {
    grid-column: 2;
    justify-content: flex-end;
  }
</style>
