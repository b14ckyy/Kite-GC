<!--
  SPDX-License-Identifier: GPL-3.0-or-later
  Copyright (C) 2026 Marc Hoffmann (b14ckyy)
-->

<script lang="ts">
  // Modal dialog of the panel kit: fixed title, scrolling body, button row outside the scroller.
  // Declare it outside a PanelShell (or move it with helpers/outOfPanel): a blurred ancestor traps `fixed`.
  import { onMount, type Snippet } from 'svelte';
  import { escapeKey } from '$lib/actions/escapeKey';

  let {
    title,
    width,
    maxWidth = undefined,
    maxHeight = undefined,
    titleAlign = 'left',
    onclose = undefined,
    closeOnBackdrop = false,
    framed = true,
    role = 'dialog',
    zIndex = 9999,
    children,
    buttons = undefined,
  }: {
    /** Empty: no title row. */
    title: string;
    /** px; the box is `min(width, 100%)` of the backdrop (with `maxWidth`: its minimum). */
    width: number;
    /** px; set: the box sizes to its content, from `width` up to this. */
    maxWidth?: number;
    /** px; a cap inside the layer limit; above it the body scrolls. */
    maxHeight?: number;
    titleAlign?: 'left' | 'center';
    /** Escape and (with `closeOnBackdrop`) a backdrop click. Absent: Escape is left alone. */
    onclose?: () => void;
    closeOnBackdrop?: boolean;
    /** false: the body scrolls without frame and padding (for a body with its own framed list). */
    framed?: boolean;
    role?: 'dialog' | 'alertdialog';
    zIndex?: number;
    children: Snippet;
    buttons?: Snippet;
  } = $props();

  const uid = $props.id();
  let box = $state<HTMLDivElement | null>(null);
  let downOnBackdrop = false;

  /** Gives the box the focus, e.g. when the focused control inside went away. */
  export function focus() {
    box?.focus();
  }

  onMount(() => {
    // A macrotask: `autofocus` (a microtask) and focus actions inside the body go first.
    const id = setTimeout(() => {
      if (box && !box.contains(document.activeElement)) box.focus();
    });
    return () => clearTimeout(id);
  });

  // escapeKey swallows the key, so it is registered only while there is an onclose.
  function escape(node: HTMLElement, fn: (() => void) | undefined) {
    let reg = fn ? escapeKey(node, fn) : null;
    return {
      update(next: (() => void) | undefined) {
        if (next && reg) reg.update(next);
        else if (next) reg = escapeKey(node, next);
        else {
          reg?.destroy();
          reg = null;
        }
      },
      destroy() {
        reg?.destroy();
      },
    };
  }

  function onBackdropClick(e: MouseEvent) {
    // Both ends on the backdrop: a text selection dragged out of the box is no close.
    if (closeOnBackdrop && downOnBackdrop && e.target === e.currentTarget) onclose?.();
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions, a11y_click_events_have_key_events -->
<div
  class="kdlg-backdrop"
  style:z-index={zIndex}
  use:escape={onclose}
  onpointerdown={(e) => (downOnBackdrop = e.target === e.currentTarget)}
  onclick={onBackdropClick}
>
  <div
    class="kdlg-box"
    {role}
    aria-modal="true"
    aria-labelledby={title ? `${uid}-title` : undefined}
    tabindex="-1"
    class:kdlg-capped={maxHeight !== undefined}
    style:width={maxWidth !== undefined ? 'fit-content' : `min(${width}px, 100%)`}
    style:min-width={maxWidth !== undefined ? `min(${width}px, 100%)` : undefined}
    style:max-width={maxWidth !== undefined ? `min(${maxWidth}px, 100%)` : undefined}
    style:--kdlg-max-h={maxHeight !== undefined ? `${maxHeight}px` : undefined}
    bind:this={box}
  >
    {#if title}<div class="kdlg-title" class:kdlg-title-center={titleAlign === 'center'} id={`${uid}-title`}>{title}</div>{/if}
    <div class="kdlg-body" class:kdlg-framed={framed}>{@render children()}</div>
    {#if buttons}<div class="kdlg-buttons">{@render buttons()}</div>{/if}
  </div>
</div>

<style>
  .kdlg-backdrop {
    position: fixed;
    inset: 0;
    background: rgba(0, 0, 0, 0.55);
    display: flex;
    align-items: center;
    justify-content: center;
    container-type: size;
  }

  /* Only the body scrolls (app.html's `overflow-y: auto` is overruled); 90 % keeps some page visible.
     Whole pixels with the backdrop's parity keep height and centred top integral: between pixel rows a
     repaint (hover) shifts parts of the scroll field by one row. */
  .kdlg-box {
    display: flex;
    flex-direction: column;
    min-height: 0;
    max-height: 90%;
    max-height: calc(round(down, 90cqh, 2px) + mod(100cqh, 2px));
    overflow: hidden;
    background: #2e2e2e;
    border: 1px solid rgba(55, 168, 219, 0.45);
    border-radius: 8px;
    box-shadow: 0 8px 32px rgba(0, 0, 0, 0.5);
    padding: 16px 18px 14px;
    color: #e0e0e0;
    font-family: 'Segoe UI', Tahoma, sans-serif;
  }
  .kdlg-box:focus { outline: none; }
  /* Same parity rounding, never above the cap. */
  .kdlg-box.kdlg-capped {
    max-height: min(90%, var(--kdlg-max-h));
    max-height: calc(round(down, min(90cqh, var(--kdlg-max-h)) - mod(100cqh, 2px), 2px) + mod(100cqh, 2px));
  }

  .kdlg-title {
    flex: 0 0 auto;
    font-size: 14px;
    font-weight: 700;
    color: #e0e0e0;
    margin-bottom: 10px;
  }
  .kdlg-title-center { text-align: center; }

  .kdlg-body {
    flex: 0 1 auto;
    min-height: 0;
    overflow-y: auto;
    overscroll-behavior: contain;
  }
  /* Same frame as PanelShell's .ps-field. */
  .kdlg-framed {
    border: 1px solid #555;
    border-radius: 4px;
    background: rgba(0, 0, 0, 0.12);
    overflow-y: var(--sb-oy, auto);
    scrollbar-gutter: var(--sb-gutter, stable both-edges);
    padding: 6px max(0px, calc(8px - var(--sb-w, 0px)));
    padding-left: calc(max(0px, 8px - var(--sb-w, 0px)) + var(--sb-mirror, 0) * var(--sb-w, 0px));
  }

  .kdlg-buttons {
    flex: 0 0 auto;
    display: flex;
    justify-content: flex-end;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
    margin-top: 12px;
  }
  /* A `<span class="kdlg-spacer">` in the row pushes the buttons before it to the left. */
  .kdlg-buttons :global(.kdlg-spacer) { flex: 1 1 auto; }
</style>
