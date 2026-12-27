<!--
  SPDX-License-Identifier: GPL-3.0-or-later
  Copyright (C) 2026 Marc Hoffmann (b14ckyy)
-->

<script lang="ts" module>
  /** Drag-reorder of one table: a group's head row onto another's; the drop half picks before or after. */
  export class RowDrag {
    from = $state(-1);
    at = $state(-1);
    after = $state(false);
    readonly enabled: () => boolean;
    readonly move: (from: number, to: number, after: boolean) => void;

    constructor(enabled: () => boolean, move: (from: number, to: number, after: boolean) => void) {
      this.enabled = enabled;
      this.move = move;
    }

    start(e: DragEvent, idx: number) {
      if (!this.enabled()) { e.preventDefault(); return; }
      this.from = idx;
      if (e.dataTransfer) { e.dataTransfer.effectAllowed = 'move'; e.dataTransfer.setData('text/plain', String(idx)); }
    }
    over(e: DragEvent, idx: number) {
      if (this.from < 0) return;
      e.preventDefault();
      const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
      this.after = e.clientY > r.top + r.height / 2;
      this.at = idx;
      if (e.dataTransfer) e.dataTransfer.dropEffect = 'move';
    }
    drop(e: DragEvent, idx: number) {
      e.preventDefault();
      if (this.from >= 0 && this.from !== idx && this.enabled()) this.move(this.from, idx, this.after);
      this.end();
    }
    end() {
      this.from = -1;
      this.at = -1;
    }
  }

  /** What the frame hands its rows. */
  export interface RowCtl {
    click(e: MouseEvent, i: number): void;
    badge(e: MouseEvent, i: number): void;
    /** null: this table has no reorder. */
    drag: RowDrag | null;
  }
</script>

<script lang="ts">
  // One mission list row. A component, not a snippet of the protocol panel, so its look lives here; the class
  // `wp-row` on the root is what the batch popups treat as "not outside".
  let {
    idx, ctl, handle = false, selected, greyed = false, kind = 'main', badge = null, badgeKind = 'main',
    type, typeWarn = '', alt, altWarn = false, param, paramWarn = '',
  }: {
    /** Item index: the click and the drop target. */
    idx: number;
    ctl: RowCtl;
    /** Head of a group: drag handle and drop target. */
    handle?: boolean;
    selected: boolean;
    greyed?: boolean;
    /** INAV modifiers carry no number; ArduPilot numbers every item. */
    kind?: 'main' | 'inav-mod' | 'ardu-mod';
    badge?: string | null;
    badgeKind?: 'main' | 'fbh' | 'mod';
    type: string;
    /** Set: a warning sign after the type, this as its tooltip. */
    typeWarn?: string;
    alt: string;
    altWarn?: boolean;
    param: string;
    /** Set: the param in amber with a warning sign, this as its tooltip. */
    paramWarn?: string;
  } = $props();

  const drag = $derived(handle ? ctl.drag : null);
</script>

<tr class="wp-row" class:selected class:greyed class:inav-mod={kind === 'inav-mod'} class:ardu-mod={kind === 'ardu-mod'}
    class:drop-before={!!drag && drag.at === idx && !drag.after && drag.from !== idx}
    class:drop-after={!!drag && drag.at === idx && drag.after && drag.from !== idx}
    class:dragging={!!drag && drag.from === idx}
    draggable={!!drag && drag.enabled()}
    ondragstart={drag ? (e) => drag.start(e, idx) : undefined}
    ondragover={drag ? (e) => drag.over(e, idx) : undefined}
    ondrop={drag ? (e) => drag.drop(e, idx) : undefined}
    ondragend={drag ? () => drag.end() : undefined}
    onclick={(e) => ctl.click(e, idx)}>
  <!-- svelte-ignore a11y_click_events_have_key_events -->
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <td class="col-num">{#if badge != null}<span class="wp-num-badge" class:fbh={badgeKind === 'fbh'} class:mod={badgeKind === 'mod'} onclick={(e) => ctl.badge(e, idx)}>{badge}</span>{/if}</td>
  <td class="col-type">{type}{#if typeWarn}<span class="wp-warn" title={typeWarn}>⚠</span>{/if}</td>
  <td class="col-alt" class:no-terrain={altWarn}>{alt}</td>
  {#if paramWarn}
    <td class="col-param param-warn" title={paramWarn}>{param} ⚠</td>
  {:else}
    <td class="col-param">{param}</td>
  {/if}
</tr>

<style>
  .wp-row { cursor: pointer; border-bottom: 1px solid #2a2a2a; color: #ccc; }
  .wp-row:hover { background: #2a2a2a; }
  .wp-row.selected { background: #1a3a5c; color: #fff; }
  .wp-row.greyed { opacity: 0.35; }
  .wp-row.greyed .col-alt, .wp-row.greyed .col-type, .wp-row.greyed .wp-num-badge { filter: grayscale(100%); }
  .wp-row.dragging { opacity: 0.45; }
  .wp-row.drop-before td { box-shadow: inset 0 2px 0 #37a8db; }
  .wp-row.drop-after td { box-shadow: inset 0 -2px 0 #37a8db; }
  .wp-row td { padding: 4px 5px; white-space: nowrap; }
  .col-num { width: 30px; text-align: center; }
  .col-type { width: 40px; }
  .col-alt { width: 72px; color: #8bc34a; }
  .col-param { color: #aaa; }
  .col-alt.no-terrain { color: #f39c12; font-weight: 600; }
  .col-param.param-warn { color: #f39c12; font-weight: 600; cursor: help; }
  .wp-num-badge { display: inline-flex; align-items: center; justify-content: center; width: 22px; height: 22px; border-radius: 50%; background: #37a8db; color: #fff; font-size: 10px; font-weight: bold; }
  .wp-num-badge.fbh { background: #e67e22; }
  .wp-warn { color: #f39c12; margin-left: 3px; cursor: help; }
  .wp-row.inav-mod { color: #999; font-style: italic; }
  .wp-row.inav-mod .col-type { color: #e67e22; font-style: italic; }
  .wp-row.ardu-mod td { font-size: 11px; color: #aaa; }
  .wp-row.ardu-mod .col-num { padding-left: 14px; }
  .wp-num-badge.mod { width: 17px; height: 17px; font-size: 9px; background: #5a6b75; }
</style>
