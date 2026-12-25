<!--
  SPDX-License-Identifier: GPL-3.0-or-later
  Copyright (C) 2026 Marc Hoffmann (b14ckyy)
-->

<script lang="ts">
  // Form dialog type on the Dialog shell (Dev-Docs active/UI_UNIFICATION.md): a framed field for the
  // caller's form, which scrolls, and one button row. What stands in the field is the caller's.
  import type { Snippet } from 'svelte';
  import Dialog from './Dialog.svelte';
  import DialogButtonRow, { type DialogOption } from './DialogButtonRow.svelte';

  let {
    title,
    options,
    tall = false,
    blocking = true,
    width = undefined,
    maxHeight = undefined,
    children,
    onresult,
  }: {
    title: string;
    options: DialogOption[];
    /** No height limit of its own, only the layer's: for a form that may grow. */
    tall?: boolean;
    /** Only the buttons end it; off: Escape and a backdrop click end it with null. */
    blocking?: boolean;
    /** px; default 640, tall 680. */
    width?: number;
    /** px, for the whole box; default 450. Ignored when `tall`. */
    maxHeight?: number;
    children: Snippet;
    onresult: (value: string | null) => void;
  } = $props();

  // Blocking still takes Escape, so the key does not reach the page behind the backdrop.
  const swallow = () => {};
</script>

<Dialog
  {title}
  width={width ?? (tall ? 680 : 640)}
  maxHeight={tall ? undefined : (maxHeight ?? 450)}
  onclose={blocking ? swallow : () => onresult(null)}
  closeOnBackdrop={!blocking}
>
  {@render children()}
  {#snippet buttons()}
    <DialogButtonRow {options} onpick={onresult} />
  {/snippet}
</Dialog>
