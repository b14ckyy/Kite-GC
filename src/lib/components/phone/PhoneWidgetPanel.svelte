<!--
  SPDX-License-Identifier: GPL-3.0-or-later
  Copyright (C) 2026 Marc Hoffmann (b14ckyy)
-->

<!-- PhoneWidgetPanel — the full-height glass widget column on the phone's right edge (Dev-Docs
     active/PHONE_UI.md D2/D6–D10): draws the packer's placements (helpers/phoneGridPacker.ts) on two snap
     pages. Edit mode and drag session are shared with the bottom slots (stores/phoneEdit.svelte.ts, B6). -->
<script lang="ts">
  import { t } from 'svelte-i18n';
  import { PHONE_GRID_ROWS, PHONE_GRID_PAGES, PHONE_GRID_PAD } from '$lib/config/phoneGrid';
  import {
    movePhoneWidget,
    movePhoneWidgetToBottom,
    packPhone,
    type PhoneBottomSlot,
    type PhoneWidgetsConfig,
  } from '$lib/controllers/phoneWidgetController';
  import { phoneEdit, phoneHitTests, dragSlotAt, claimTouch, sameTarget, type PhoneDragTarget } from '$lib/stores/phoneEdit.svelte';
  import WidgetRenderer from '$lib/components/WidgetRenderer.svelte';
  import type { TelemetryData } from '$lib/stores/telemetry';
  import type { InterfaceSettings } from '$lib/stores/settings';

  let {
    config,
    telem,
    interfaceSettings,
    onresize,
    onmove,
    onmovetobottom,
    widthPx = $bindable(0),
  }: {
    config: PhoneWidgetsConfig;
    telem: TelemetryData;
    interfaceSettings: InterfaceSettings;
    /** Edit mode: step the widget to its next size state. */
    onresize?: (id: string) => void;
    /** Edit mode: the user dropped the widget at (page, row, col). */
    onmove?: (id: string, page: number, row: number, col: number) => void;
    /** Edit mode: the user dropped the widget on a bottom slot. */
    onmovetobottom?: (id: string, slot: PhoneBottomSlot) => void;
    /** OUT: the panel's rendered width in css px. */
    widthPx?: number;
  } = $props();

  const PAD = PHONE_GRID_PAD;
  // Android's own long-press haptic fires at ~500 ms; arming later reads as "press longer than the
  // buzz" — so arm exactly there.
  const LONG_PRESS_MS = 500;
  const DRAG_SLOP_PX = 8;
  /** In edit mode a touch must HOLD this long before it picks the widget up; a quicker flick
   *  scrolls the pages instead (otherwise every touch grabs a widget and the pages are stuck). */
  const DRAG_HOLD_MS = 250;
  /** A flick must travel this far (css px) to flip the page. */
  const FLICK_PX = 40;
  const EDGE_FLIP_PX = 24;
  const EDGE_FLIP_MS = 500;
  /** The dragged widget flips the page when this share of its height hangs over the column's top or
   *  bottom edge. The finger alone is no measure: it holds the widget's centre, and a tall widget
   *  is half out of the column long before the finger reaches the edge. */
  const EDGE_OVERHANG = 0.3;
  /** How far (in slots) beside the column the finger still means the column. */
  const COLUMN_REACH = 0.5;

  let heightPx = $state(0);
  // Bounded by the VIEWPORT height, never by the measured box alone: the box must not be able to
  // feed back into the slot (a grid row that grows with the pages did exactly that once).
  const viewportH = $derived(typeof window === 'undefined' ? 0 : window.innerHeight);
  const pageH = $derived(Math.max(0, Math.min(heightPx, viewportH || heightPx) - 2 * PAD));
  const slot = $derived(Math.max(40, Math.floor(pageH / PHONE_GRID_ROWS)));

  // ── Edit mode + drag state (shared, stores/phoneEdit.svelte.ts) ──
  const editing = $derived(phoneEdit.editing);
  /** The widget being dragged — ours or the bottom bar's (previewed here either way). */
  const dragId = $derived(phoneEdit.drag?.id ?? null);
  const dragTarget = $derived(phoneEdit.drag?.target ?? null);
  const ownDrag = $derived(phoneEdit.drag?.owner === 'column');
  /** Offset from the ghost's top-left to the finger: half its size — the widget is centred under
   *  the finger on pickup, wherever it was touched. */
  let grabDx = 0;
  let grabDy = 0;
  /** Where the finger picked the widget up, and its last position. Until it has travelled the drag
   *  slop the target stays the widget's own place: centring a 2×2 under a finger that touched its
   *  upper or lower edge would otherwise move it a row at once, without any drag. */
  let pickX = 0;
  let pickY = 0;
  let lastX = 0;
  let lastY = 0;
  let travelled = false;

  // The layout on screen: the committed config, or — mid-drag — the preview of the hovered drop
  // (a drop on a bottom slot previews the column WITHOUT the widget; the same controller calls the
  // commit makes, so the preview is what the drop will give).
  const shownConfig = $derived.by(() => {
    if (!dragId || !dragTarget) return config;
    const next =
      dragTarget.kind === 'column'
        ? movePhoneWidget(config, dragId, dragTarget.page, dragTarget.row, dragTarget.col)
        : movePhoneWidgetToBottom(config, dragId, dragTarget.slot);
    return next ?? config;
  });
  const packed = $derived(packPhone(shownConfig));
  const cols = $derived(packed.cols);
  $effect(() => {
    const w = slot * cols + 2 * PAD + safeRight;
    if (w !== widthPx) widthPx = w;
  });

  const pages = $derived(Array.from({ length: PHONE_GRID_PAGES }, (_, p) => p));
  const onPage = (p: number) => packed.placements.filter((x) => x.page === p);

  let rootEl = $state<HTMLDivElement>();
  // The right padding holds the landscape safe area, so the column reports it too. A 180 degree flip
  // moves the cutout to the other side without a window resize: only the content box shows it.
  // Read a frame later: a write from the observer callback resizes this box inside the same pass.
  let safeRight = $state(0);
  $effect(() => {
    const el = rootEl;
    if (!el) return;
    const read = () => (safeRight = Math.max(0, parseFloat(getComputedStyle(el).paddingRight) - PAD));
    read();
    const observer = new ResizeObserver(() => requestAnimationFrame(read));
    observer.observe(el);
    return () => observer.disconnect();
  });
  // Current page for the dots: derived from the scroll position (snap → whole pages).
  let scroller = $state<HTMLDivElement>();
  let page = $state(0);
  function onScroll() {
    if (!scroller || pageH <= 0) return;
    page = Math.round(scroller.scrollTop / pageH);
    // The pages moved under a finger that may be holding still (edge flip): the cell under it is
    // another one now.
    const d = phoneEdit.drag;
    if (d && ownDrag) updateDrag(lastX, lastY);
    else if (d?.target?.kind === 'column') {
      // The bar's drag: its ghost is centred under the finger too.
      const cell = phoneHitTests.column?.(d.x + d.w / 2, d.y + d.h / 2);
      const c: PhoneDragTarget | null = cell ? { kind: 'column', ...cell } : null;
      if (c && !sameTarget(c, d.target)) d.target = c;
    }
  }
  function flipTo(p: number) {
    if (!scroller) return;
    const target = Math.max(0, Math.min(PHONE_GRID_PAGES - 1, p));
    scroller.scrollTo({ top: target * pageH, behavior: 'smooth' });
  }

  // ── Long-press to arm, drag to move ──
  let pressTimer: ReturnType<typeof setTimeout> | null = null;
  let pressId: string | null = null;
  let pressX = 0;
  let pressY = 0;
  /** Edit mode: a touch that moved before the hold elapsed is a page flick, tracked here. */
  let flickY: number | null = null;
  let edgeTimer: ReturnType<typeof setTimeout> | null = null;
  let edgeDir = 0;

  function clearPress() {
    if (pressTimer) clearTimeout(pressTimer);
    pressTimer = null;
    pressId = null;
  }
  // Published on the root for layers outside the panel: the swapped-in mini map goes touch-free
  // while a widget is being rearranged (+page CSS `html.phone-editing`).
  $effect(() => {
    document.documentElement.classList.toggle('phone-editing', editing);
    return () => document.documentElement.classList.remove('phone-editing');
  });
  // The bottom bar's drags land in our cells through this (only while the point is over the column).
  $effect(() => {
    phoneHitTests.column = (x, y) => {
      const r = rootEl?.getBoundingClientRect();
      const reach = slot * COLUMN_REACH;
      if (!r || x < r.left - reach || x > r.right + reach || y < r.top || y > r.bottom) return null;
      return cellAt(x, y);
    };
    return () => {
      phoneHitTests.column = null;
    };
  });
  function clearEdge() {
    if (edgeTimer) clearTimeout(edgeTimer);
    edgeTimer = null;
    edgeDir = 0;
  }

  /** Panel-relative pointer position → grid cell (page from the scroll offset). */
  function cellAt(clientX: number, clientY: number): { page: number; row: number; col: number } | null {
    if (!scroller || slot <= 0) return null;
    const r = scroller.getBoundingClientRect();
    const x = clientX - r.left;
    const y = clientY - r.top + scroller.scrollTop;
    const p = Math.max(0, Math.min(PHONE_GRID_PAGES - 1, Math.floor(y / pageH)));
    const row = Math.max(0, Math.min(PHONE_GRID_ROWS - 1, Math.floor((y - p * pageH) / slot)));
    const col = Math.max(0, Math.min(cols - 1, Math.floor(x / slot)));
    return { page: p, row, col };
  }

  /** The grid cell under a viewport point, looking THROUGH layers above the panel (the swapped-in
   *  mini map sits over its tile) — the tile's own pointerdown never fires then. */
  function cellElAt(x: number, y: number): HTMLElement | null {
    if (!rootEl) return null;
    return (
      (document.elementsFromPoint(x, y).find((el) => el.classList.contains('cell') && rootEl!.contains(el)) as
        | HTMLElement
        | undefined) ?? null
    );
  }

  function onCellPointerDown(e: PointerEvent, id: string) {
    if (e.button !== 0) return;
    // A second finger (pinch on the mini map) is never a press.
    if (!e.isPrimary) {
      clearPress();
      return;
    }
    pressX = e.clientX;
    pressY = e.clientY;
    if (editing) {
      // Already editing: hold DRAG_HOLD_MS to pick the widget up; moving earlier is a page flick
      // (the resize button stops propagation before we get here).
      pressId = id;
      pressTimer = setTimeout(() => {
        pressTimer = null;
        pressId = null;
        startDrag(e, id);
      }, DRAG_HOLD_MS);
      return;
    }
    // Arm the long-press; movement or release before it fires cancels it (scrolling the pages).
    pressId = id;
    pressTimer = setTimeout(() => {
      pressTimer = null;
      phoneEdit.editing = true;
      try {
        navigator.vibrate?.(30);
      } catch {
        /* no haptics */
      }
      startDrag(e, id);
    }, LONG_PRESS_MS);
  }

  function startDrag(e: PointerEvent, id: string) {
    if (e.pointerType === 'touch') claimTouch(e.target);
    const pl = packed.placements.find((p) => p.id === id);
    const w = (pl?.w ?? 1) * slot;
    const h = (pl?.h ?? 1) * slot;
    grabDx = w / 2;
    grabDy = h / 2;
    pickX = e.clientX;
    pickY = e.clientY;
    travelled = false;
    phoneEdit.drag = {
      id,
      owner: 'column',
      target: pl ? { kind: 'column', page: pl.page, row: pl.row, col: pl.col } : null,
      x: e.clientX - grabDx,
      y: e.clientY - grabDy,
      w,
      h,
      small: (pl?.w ?? 1) === 1,
    };
    console.log('[phoneGrid] drag start', id, Math.round(e.clientX), Math.round(e.clientY));
    updateDrag(e.clientX, e.clientY);
    // No pointer capture on purpose: the widget under the finger re-renders while the preview
    // re-packs, and a captured target that leaves the DOM takes the pointer stream with it. The
    // window listeners see every move/up anyway.
  }

  function updateDrag(clientX: number, clientY: number) {
    const d = phoneEdit.drag;
    if (!rootEl || !scroller || !d) return;
    d.x = clientX - grabDx;
    d.y = clientY - grabDy;
    lastX = clientX;
    lastY = clientY;
    if (!travelled) {
      if (Math.hypot(clientX - pickX, clientY - pickY) <= DRAG_SLOP_PX) return;
      travelled = true;
    }
    // A bottom slot under the finger wins; otherwise the cell under the centre of the widget's top-left slot
    // (the finger for a 1×1, half a slot up-left per extra slot; clamped to the grid). Further off the column
    // there is NO target: the preview shows the stored layout and a release drops nothing.
    const bottom = dragSlotAt(clientX, clientY);
    let c: PhoneDragTarget | null = bottom ? { kind: 'bottom', slot: bottom } : null;
    const rr = rootEl.getBoundingClientRect();
    const reach = slot * COLUMN_REACH;
    if (!c && clientX >= rr.left - reach && clientX <= rr.right + reach) {
      const under = cellAt(clientX - (d.w - slot) / 2, clientY - (d.h - slot) / 2);
      // The page is the FINGER's: a tall widget held at the top of page 2 has its upper half on
      // page 1, and stays a drop on page 2's first row.
      const finger = cellAt(clientX, clientY);
      c = under && finger ? { kind: 'column', page: finger.page, row: under.page < finger.page ? 0 : under.row, col: under.col } : null;
    }
    if (!sameTarget(c, d.target)) d.target = c;
  }

  // The page flips while the dragged widget hangs over the column's top/bottom edge (or the finger is at it),
  // only on its way through the column. Driven by the shared drag session, so a widget picked up in a bottom
  // slot turns the pages the same way.
  $effect(() => {
    const d = phoneEdit.drag;
    // (Not before the finger has travelled: a widget picked up at the column's edge and held still
    // is not on its way anywhere.)
    if (!d || !scroller || d.target?.kind !== 'column' || (d.owner === 'column' && !travelled)) {
      clearEdge();
      return;
    }
    const sr = scroller.getBoundingClientRect();
    const fingerY = d.y + d.h / 2; // the widget is centred under the finger on both surfaces
    const over = d.h * EDGE_OVERHANG;
    const up = fingerY < sr.top + EDGE_FLIP_PX || sr.top - d.y > over;
    const down = fingerY > sr.bottom - EDGE_FLIP_PX || d.y + d.h - sr.bottom > over;
    const dir = up ? -1 : down ? 1 : 0;
    if (dir === edgeDir) return;
    clearEdge();
    edgeDir = dir;
    if (dir !== 0) {
      edgeTimer = setTimeout(() => {
        flipTo(page + dir);
        edgeTimer = null;
        edgeDir = 0;
      }, EDGE_FLIP_MS);
    }
  });

  function endDrag(commit: boolean) {
    const d = phoneEdit.drag;
    console.log('[phoneGrid] drop', d?.id, $state.snapshot(d?.target), commit ? 'commit' : 'cancel');
    if (d?.target && commit) {
      if (d.target.kind === 'column') onmove?.(d.id, d.target.page, d.target.row, d.target.col);
      else onmovetobottom?.(d.id, d.target.slot);
    }
    phoneEdit.drag = null;
  }

  $effect(() => {
    const onMove = (e: PointerEvent) => {
      if (phoneEdit.drag) {
        if (ownDrag) updateDrag(e.clientX, e.clientY);
        return;
      }
      if (flickY != null) return; // page flick in progress — decided on release
      if (pressId && Math.hypot(e.clientX - pressX, e.clientY - pressY) > DRAG_SLOP_PX) {
        // Moved before the hold elapsed: not a pickup. In edit mode the cells block native scrolling, so the flick
        // becomes a page change — unless it started on the swapped-in mini map, where it zooms (Map.svelte).
        clearPress();
        if (editing) flickY = pressY;
      }
    };
    const onUp = (e: PointerEvent) => {
      clearPress();
      if (phoneEdit.drag) {
        if (ownDrag) endDrag(true);
        return;
      }
      if (flickY != null) {
        const dy = e.clientY - flickY;
        flickY = null;
        if (dy < -FLICK_PX) flipTo(page + 1);
        else if (dy > FLICK_PX) flipTo(page - 1);
      }
    };
    const onCancel = () => {
      clearPress();
      flickY = null;
      if (phoneEdit.drag && ownDrag) endDrag(false);
    };
    // Tap outside the panel → leave edit mode (capture phase). A touch on the swapped-in mini map (a layer OVER
    // a tile) is relayed to that tile as a press, so a long-press there still enters edit mode; in edit mode
    // the map layer is touch-free and the tile gets the events itself.
    const onDown = (e: PointerEvent) => {
      const target = e.target as HTMLElement | null;
      if (!editing && e.pointerType !== 'mouse' && target?.closest('.layer-map.in-frame')) {
        const cell = cellElAt(e.clientX, e.clientY);
        if (cell?.dataset.id) onCellPointerDown(e, cell.dataset.id);
        return;
      }
      // Both edit surfaces (the column and the bottom slots) carry data-phone-edit-zone.
      if (editing && !target?.closest('[data-phone-edit-zone]')) phoneEdit.editing = false;
    };
    // All in the CAPTURE phase: the mini map swallows pointer events on its container (zoom-only
    // map), which would otherwise hide a release from us — the relayed press then ran into its
    // long-press timer and a short tap on a waypoint popup opened edit mode.
    window.addEventListener('pointermove', onMove, true);
    window.addEventListener('pointerup', onUp, true);
    window.addEventListener('pointercancel', onCancel, true);
    window.addEventListener('pointerdown', onDown, true);
    return () => {
      window.removeEventListener('pointermove', onMove, true);
      window.removeEventListener('pointerup', onUp, true);
      window.removeEventListener('pointercancel', onCancel, true);
      window.removeEventListener('pointerdown', onDown, true);
      clearPress();
      clearEdge();
    };
  });
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
  class="pwp"
  class:editing
  data-phone-edit-zone
  bind:this={rootEl}
  bind:clientHeight={heightPx}
  style="--slot:{slot}px; --pad:{PAD}px; --cols:{cols}; --page-h:{pageH}px"
  oncontextmenu={(e) => e.preventDefault()}
>
  <!-- The glass is its OWN layer under the tiles and opts into the native sink's hole (data-nv-clip): a
       clip-path also removes an element from hit-testing inside the cut, so clipping the panel root would let
       touches on the video tile fall through to the map. The tiles stay unclipped. -->
  <div class="glass" data-nv-clip></div>
  <div class="pages" class:dragging={!!dragId} bind:this={scroller} onscroll={onScroll}>
    {#each pages as p (p)}
      <div class="page">
        {#each onPage(p) as pl (pl.id)}
          <!-- svelte-ignore a11y_no_static_element_interactions -->
          <div
            class="cell"
            data-id={pl.id}
            class:lifted={pl.id === dragId}
            style="left:{pl.col * slot}px; top:{pl.row * slot}px; width:{pl.w * slot}px; height:{pl.h * slot}px;"
            onpointerdown={(e) => onCellPointerDown(e, pl.id)}
          >
            <WidgetRenderer
              id={pl.id}
              {telem}
              {interfaceSettings}
              sizePx={pl.h * slot}
              wPx={pl.w * slot}
              hPx={pl.h * slot}
              small={pl.w === 1}
              {editing}
            />
            {#if editing}
              <div class="edit-frame"></div>
              <button
                class="resize-btn"
                type="button"
                title={$t('widgets.resize')}
                aria-label={$t('widgets.resize')}
                onpointerdown={(e) => e.stopPropagation()}
                onclick={() => onresize?.(pl.id)}
              >
                <svg viewBox="0 0 24 24" aria-hidden="true">
                  <rect x="3" y="3" width="18" height="18" rx="1.5" />
                  <rect x="6" y="11" width="9" height="7" rx="1" />
                </svg>
              </button>
            {/if}
          </div>
        {/each}
      </div>
    {/each}
  </div>

  <!-- The drag ghost is drawn at the root (PhoneDragGhost): this panel clips its overflow, and a
       widget on its way to a bottom slot leaves the column. -->

  {#if PHONE_GRID_PAGES > 1}
    <div class="dots" aria-hidden="true">
      {#each pages as p (p)}
        <span class="dot" class:on={p === page} title={$t('widgets.phonePage', { values: { n: p + 1 } })}></span>
      {/each}
    </div>
  {/if}
</div>

<style>
  .pwp {
    position: relative;
    height: 100%;
    box-sizing: border-box;
    padding: var(--pad) calc(var(--pad) + var(--safe-right, 0px)) var(--pad) var(--pad);
    pointer-events: auto;
    overflow: hidden;
    user-select: none;
    -webkit-user-select: none;
    -webkit-touch-callout: none;
  }
  .glass {
    position: absolute;
    inset: 0;
    z-index: 0;
    background: rgba(30, 30, 30, 0.75);
    backdrop-filter: var(--glass-blur, blur(6px));
    -webkit-backdrop-filter: var(--glass-blur, blur(6px));
    border-left: 1px solid rgba(255, 255, 255, 0.08);
    pointer-events: none;
  }
  .pwp.editing .glass {
    border-left-color: rgba(55, 168, 219, 0.6);
  }

  /* Vertical page scroller with snap — one page = the usable height. While a widget is dragged
     the finger must not scroll the pages (the edge-hover flips them instead). */
  .pages {
    position: relative;
    z-index: 1;
    height: 100%;
    overflow-y: auto;
    overflow-x: hidden;
    scroll-snap-type: y mandatory;
    scrollbar-width: none;
    touch-action: pan-y;
  }
  .pages.dragging {
    overflow-y: hidden;
    touch-action: none;
  }
  .pages::-webkit-scrollbar {
    display: none;
  }
  .page {
    position: relative;
    height: var(--page-h);
    width: calc(var(--slot) * var(--cols));
    scroll-snap-align: start;
  }

  .cell {
    position: absolute;
    box-sizing: border-box;
    display: flex;
    align-items: center;
    justify-content: center;
    overflow: hidden;
    transition: left 0.15s ease, top 0.15s ease;
  }
  .pwp.editing .cell {
    touch-action: none; /* the finger drags the widget, not the page */
  }
  .cell.lifted {
    opacity: 0.25; /* the ghost shows it; the faded cell marks the preview slot */
  }

  /* The panel IS the glass (D6): strip the widgets' own card surface so they sit edge to edge
     without seams or rounded corners. The round instruments keep their instrument disc. */
  .cell :global(.widget-card) {
    background: transparent;
    backdrop-filter: none;
    -webkit-backdrop-filter: none;
    border-color: transparent;
    border-radius: 0;
    box-shadow: none;
  }

  .edit-frame {
    position: absolute;
    inset: 2px;
    border: 1px dashed rgba(55, 168, 219, 0.7);
    pointer-events: none;
  }
  .resize-btn {
    position: absolute;
    right: 4px;
    bottom: 4px;
    width: 26px;
    height: 26px;
    padding: 3px;
    z-index: 30;
    display: flex;
    align-items: center;
    justify-content: center;
    border: 1px solid rgba(55, 168, 219, 0.6);
    border-radius: 6px;
    background: rgba(30, 30, 30, 0.85);
    color: #37a8db;
    cursor: pointer;
    touch-action: manipulation;
  }
  .resize-btn svg {
    width: 100%;
    height: 100%;
    fill: none;
    stroke: currentColor;
    stroke-width: 2;
    stroke-linejoin: round;
  }

  .dots {
    position: absolute;
    left: 0;
    right: var(--safe-right, 0px);
    bottom: 2px;
    display: flex;
    justify-content: center;
    gap: 6px;
    pointer-events: none;
  }
  .dot {
    width: 5px;
    height: 5px;
    border-radius: 50%;
    background: rgba(255, 255, 255, 0.25);
  }
  .dot.on {
    background: #37a8db;
  }
</style>
