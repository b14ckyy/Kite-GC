<!--
  SPDX-License-Identifier: GPL-3.0-or-later
  Copyright (C) 2026 Marc Hoffmann (b14ckyy)
-->

<script lang="ts">
  // Windowed parameter list (up to ~5000 rows): fixed collapsed height, one expanded row of measured height.
  // Rows are placed with `top`, never a transform: a transform would trap the bitmask dropdown's `fixed` list.
  import { untrack } from 'svelte';
  import { t } from 'svelte-i18n';
  import ParamRow from './ParamRow.svelte';
  import { fcParamEdits, fcParamMeta, fcParamRows, fcParams, fcParamsLock, fcWriteSession } from '$lib/stores/fcConfig';
  import { requestValues, revertEdit, sendOne, setEdit } from '$lib/controllers/fcConfig';
  import { helperFor } from '$lib/helpers/fcconfig/system';

  let {
    names,
    resetKey = '',
  }: {
    names: string[];
    /** A change scrolls back to the top (new search). */
    resetKey?: string;
  } = $props();

  const ROW_H = 36;
  const OVERSCAN = 6;

  let scroller = $state<HTMLDivElement>();
  let scrollTop = $state(0);
  let viewH = $state(0);
  let expanded = $state<string | null>(null);
  let expandedH = $state(ROW_H);

  const expIdx = $derived(expanded ? names.indexOf(expanded) : -1);
  const extra = $derived(expIdx >= 0 ? Math.max(0, expandedH - ROW_H) : 0);
  const totalH = $derived(names.length * ROW_H + extra);

  function topOf(i: number): number {
    return i * ROW_H + (expIdx >= 0 && i > expIdx ? extra : 0);
  }

  function indexAt(y: number): number {
    if (expIdx < 0 || y < (expIdx + 1) * ROW_H) return Math.floor(y / ROW_H);
    if (y < expIdx * ROW_H + ROW_H + extra) return expIdx;
    return expIdx + 1 + Math.floor((y - expIdx * ROW_H - ROW_H - extra) / ROW_H);
  }

  const top = $derived(Math.max(0, Math.min(scrollTop, totalH - viewH)));
  const first = $derived(Math.max(0, indexAt(top) - OVERSCAN));
  const last = $derived(Math.min(names.length - 1, indexAt(top + viewH) + OVERSCAN));
  const windowNames = $derived(names.slice(first, last + 1));

  $effect(() => {
    const w = windowNames;
    untrack(() => requestValues(w));
  });

  $effect(() => {
    void resetKey;
    untrack(() => { if (scroller) scroller.scrollTop = 0; });
  });

  const writeLocked = $derived($fcParams.load != null || $fcWriteSession.setAll != null || $fcParamsLock != null);
  const enforceRange = $derived($fcParams.system ? helperFor($fcParams.system).enforceRange : true);
  // Not while a read error is shown: nothing reads then until the banner's retry or a scroll.
  const valueWaiting = $derived($fcParams.started && $fcParams.source === 'meta' && $fcParamsLock == null && !$fcParams.error);

  function measure(node: HTMLElement, name: string) {
    let current = name;
    const ro = new ResizeObserver(() => {
      if (current === expanded) expandedH = node.offsetHeight;
    });
    ro.observe(node);
    return {
      update(n: string) { current = n; },
      destroy() { ro.disconnect(); },
    };
  }

  function toggle(name: string): void {
    expanded = expanded === name ? null : name;
  }
</script>

<div class="pl">
  <div class="pl-head">
    <span>{$t('fcConfig.params.col.name')}</span>
    <span>{$t('fcConfig.params.col.value')}</span>
    <span></span>
    <span>{$t('fcConfig.params.col.range')}</span>
    <span>{$t('fcConfig.params.col.description')}</span>
  </div>
  <div class="pl-scroll" bind:this={scroller} bind:clientHeight={viewH} onscroll={() => { if (scroller) scrollTop = scroller.scrollTop; }}>
    <div class="pl-inner" style:height="{totalH}px">
      {#each windowNames as name, k (name)}
        <div class="pl-slot" style:top="{topOf(first + k)}px" use:measure={name}>
          <ParamRow
            {name}
            entry={$fcParams.entries.get(name) ?? null}
            meta={$fcParamMeta.byName.get(name) ?? null}
            edit={$fcParamEdits.get(name) ?? null}
            row={$fcParamRows.get(name) ?? null}
            expanded={name === expanded}
            {writeLocked}
            {valueWaiting}
            {enforceRange}
            ontoggle={() => toggle(name)}
            onedit={(v) => setEdit(name, v)}
            onset={() => sendOne(name)}
            onrevert={() => revertEdit(name)}
          />
        </div>
      {/each}
    </div>
  </div>
</div>

<style>
  .pl {
    --pr-h: 36px;
    --pr-cols: minmax(150px, 1.1fr) 230px 104px minmax(110px, 0.7fr) minmax(0, 2fr);
    --pr-detail-indent: 14px;
    display: flex;
    flex-direction: column;
    flex: 1;
    min-height: 0;
    border: 1px solid #555;
    border-radius: 4px;
    background: rgba(0, 0, 0, 0.12);
    overflow: hidden;
  }
  .pl-head {
    display: grid;
    grid-template-columns: var(--pr-cols);
    column-gap: 10px;
    flex-shrink: 0;
    padding: 6px 8px 6px 8px;
    border-bottom: 1px solid #444;
    font-size: 11px;
    font-weight: 600;
    color: #949494;
    text-transform: uppercase;
    letter-spacing: 0.4px;
    /* Keeps the header columns over the row columns: the list below carries a scrollbar. */
    scrollbar-gutter: stable;
    overflow: hidden;
  }
  .pl-scroll {
    position: relative;
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    scrollbar-gutter: stable;
  }
  .pl-inner { position: relative; }
  .pl-slot {
    position: absolute;
    left: 0;
    right: 0;
  }
  /* Narrow tab (container `ptab`): range and description move into the expanded row; the collapsed row keeps `--pr-h`. */
  @container ptab (max-width: 759px) {
    .pl {
      --pr-cols: minmax(0, 1fr) 164px 88px;
      --pr-detail-indent: 8px;
    }
    .pl-head { column-gap: 6px; }
    .pl-head > span:nth-child(n + 4) { display: none; }
  }
</style>
