<!--
  SPDX-License-Identifier: GPL-3.0-or-later
  Copyright (C) 2026 Marc Hoffmann (b14ckyy)
-->

<script lang="ts">
  // Bitmask dropdown: the closed field shows the number, the list a checkbox per bit. The list is `fixed` so the
  // scrolling parameter list does not clip it; its coordinates are in the nearest containing block's px.
  let {
    value,
    bits,
    width = 32,
    signed = false,
    disabled = false,
    onchange,
  }: {
    value: number;
    bits: { bit: number; label: string }[];
    /** Bits of the parameter's type: a signed value with the top bit set is negative. */
    width?: 8 | 16 | 32;
    signed?: boolean;
    disabled?: boolean;
    onchange: (value: number) => void;
  } = $props();

  const span = $derived(2 ** width);
  const unsigned = $derived(signed && value < 0 ? value + span : value);

  let open = $state(false);
  let btn = $state<HTMLButtonElement>();
  let pop = $state<HTMLDivElement>();
  let pos = $state({ left: 0, top: 0, width: 0, up: false });

  const LIST_MAX_H = 260;

  /** Blur, transform, filter or will-change make an ancestor the containing block of `fixed` descendants. */
  function fixedContainer(el: HTMLElement): HTMLElement | null {
    for (let p = el.parentElement; p; p = p.parentElement) {
      const cs = getComputedStyle(p);
      const blur = cs.getPropertyValue('backdrop-filter') || cs.getPropertyValue('-webkit-backdrop-filter');
      if (cs.transform !== 'none' || cs.filter !== 'none' || (blur && blur !== 'none') || /transform|filter/.test(cs.willChange)) return p;
    }
    return null;
  }

  function place(): void {
    if (!btn) return;
    const r = btn.getBoundingClientRect();
    const box = fixedContainer(btn);
    const cr = box?.getBoundingClientRect() ?? { left: 0, top: 0, width: innerWidth, height: innerHeight };
    const scale = box && box.offsetWidth ? cr.width / box.offsetWidth : 1;
    const ox = box?.clientLeft ?? 0;
    const oy = box?.clientTop ?? 0;
    const below = (cr.top + cr.height - r.bottom) / scale;
    const above = (r.top - cr.top) / scale;
    const up = below < LIST_MAX_H && above > below;
    pos = {
      left: (r.left - cr.left) / scale - ox,
      top: up ? (r.top - cr.top) / scale - oy - 2 : (r.bottom - cr.top) / scale - oy + 2,
      width: r.width / scale,
      up,
    };
  }

  function toggleOpen(): void {
    if (open) { open = false; return; }
    place();
    open = true;
  }

  function has(bit: number): boolean {
    return Math.floor(unsigned / 2 ** bit) % 2 === 1;
  }

  function flip(bit: number): void {
    const m = 2 ** bit;
    const u = has(bit) ? unsigned - m : unsigned + m;
    onchange(signed && u >= span / 2 ? u - span : u);
  }

  $effect(() => {
    if (!open) return;
    const inside = (t: EventTarget | null) => t instanceof Node && (!!pop?.contains(t) || !!btn?.contains(t));
    const onDown = (e: PointerEvent) => { if (!inside(e.target)) open = false; };
    const onKey = (e: KeyboardEvent) => { if (e.key === 'Escape') open = false; };
    const onScroll = (e: Event) => { if (!inside(e.target)) open = false; };
    const onResize = () => { open = false; };
    window.addEventListener('pointerdown', onDown, true);
    window.addEventListener('keydown', onKey);
    window.addEventListener('scroll', onScroll, true);
    window.addEventListener('resize', onResize);
    return () => {
      window.removeEventListener('pointerdown', onDown, true);
      window.removeEventListener('keydown', onKey);
      window.removeEventListener('scroll', onScroll, true);
      window.removeEventListener('resize', onResize);
    };
  });

  $effect(() => {
    if (disabled) open = false;
  });
</script>

<button type="button" class="bm-field" class:open bind:this={btn} {disabled} onclick={toggleOpen}>
  <span class="bm-value">{value}</span>
  <span class="bm-caret" aria-hidden="true">▾</span>
</button>
{#if open}
  <div
    class="bm-pop"
    class:up={pos.up}
    bind:this={pop}
    style:left="{pos.left}px"
    style:top="{pos.top}px"
    style:min-width="{Math.max(pos.width, 200)}px"
    style:max-height="{LIST_MAX_H}px"
  >
    {#each bits as b (b.bit)}
      <label class="bm-item">
        <input type="checkbox" checked={has(b.bit)} onchange={() => flip(b.bit)} />
        <span class="bm-bit">{b.bit}</span>
        <span class="bm-label">{b.label}</span>
      </label>
    {/each}
  </div>
{/if}

<style>
  .bm-field {
    display: inline-flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
    width: 122px;
    height: var(--ctl-h, 28px);
    padding: 0 8px;
    background: #434343;
    border: 1px solid #555;
    border-radius: 4px;
    color: #e0e0e0;
    font-family: inherit;
    font-size: 12px;
    cursor: pointer;
  }
  .bm-field:disabled { opacity: 0.5; cursor: default; }
  .bm-field.open, .bm-field:focus-visible { border-color: #37a8db; outline: none; }
  .bm-value { font-variant-numeric: tabular-nums; }
  .bm-caret { color: #949494; font-size: 10px; }

  .bm-pop {
    position: fixed;
    z-index: 30;
    overflow-y: auto;
    padding: 4px;
    background: #2e2e2e;
    border: 1px solid #37a8db;
    border-radius: 4px;
    box-shadow: 0 6px 20px rgba(0, 0, 0, 0.5);
  }
  .bm-pop.up { transform: translateY(-100%); }
  .bm-item {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 3px 6px;
    border-radius: 3px;
    font-size: 12px;
    color: #ddd;
    cursor: pointer;
  }
  .bm-item:hover { background: rgba(55, 168, 219, 0.14); }
  .bm-item input { accent-color: #37a8db; margin: 0; }
  .bm-bit {
    min-width: 18px;
    color: #949494;
    font-variant-numeric: tabular-nums;
    text-align: right;
  }
  .bm-label { white-space: nowrap; }
</style>
