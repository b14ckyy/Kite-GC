<!--
  SPDX-License-Identifier: GPL-3.0-or-later
  Copyright (C) 2026 Marc Hoffmann (b14ckyy)
-->

<script lang="ts" module>
  /** The fold state of the entry looked at last, so it survives a jump to one of its flights and back. */
  let remembered: { key: string; open: boolean; expanded: string[] } | null = null;

  export function forgetLinkedFlightsView() {
    remembered = null;
  }
</script>

<script lang="ts">
  // The flights linked to a library entry (vehicle, battery, mission): the newest few as rows, and all
  // of them in a fold-out, grouped by `levels` (outermost first) with the newest group and flight on top.
  import { untrack } from 'svelte';
  import { t } from 'svelte-i18n';
  import type { FlightSummary } from '$lib/stores/flightlogTypes';
  import Foldout from '$lib/components/panel/Foldout.svelte';
  import { withoutPairPartners } from '$lib/helpers/flightlogHelpers';
  import FlightRow from './FlightRow.svelte';

  type Level = 'location' | 'craft';

  let { flights, levels, stateKey, craftLabel = undefined, rowTitle = '', emptyText, onopen }: {
    flights: FlightSummary[];
    levels: Level[];
    /** Names the entry (e.g. `vehicle:12`): the fold state is kept per entry. */
    stateKey: string;
    /** The aircraft a flight groups under; without it the recorded craft name. */
    craftLabel?: (f: FlightSummary) => string | null;
    rowTitle?: string;
    emptyText: string;
    onopen: (id: number) => void;
  } = $props();

  const RECENT = 5;

  type Group = { key: string; label: string; count: number; groups: Group[]; flights: FlightSummary[] };

  const shown = $derived(withoutPairPartners(flights));
  const newestFirst = $derived([...shown].sort((a, b) => (a.start_time < b.start_time ? 1 : a.start_time > b.start_time ? -1 : 0)));

  function labelOf(f: FlightSummary, level: Level): string {
    if (level === 'location') return f.location_name || $t('logbook.unknownLocation');
    return craftLabel?.(f) || f.craft_name || $t('logbook.unnamedCraft');
  }

  /** `list` is newest first, so groups come out in the order of their newest flight. */
  function group(list: FlightSummary[], depth: number, path: string): Group[] {
    const level = levels[depth];
    const byLabel = new Map<string, FlightSummary[]>();
    for (const f of list) {
      const label = labelOf(f, level);
      const bucket = byLabel.get(label);
      if (bucket) bucket.push(f);
      else byLabel.set(label, [f]);
    }
    return [...byLabel].map(([label, members]) => {
      const key = `${path}\u0000${label}`;
      const last = depth === levels.length - 1;
      return { key, label, count: members.length, groups: last ? [] : group(members, depth + 1, key), flights: last ? members : [] };
    });
  }

  const tree = $derived(group(newestFirst, 0, ''));

  let open = $state(false);
  let expanded = $state<Set<string>>(new Set());
  // Another entry's list arrives folded, with its groups closed; the one looked at last as it was left.
  $effect(() => {
    const key = stateKey;
    untrack(() => {
      const kept = remembered?.key === key ? remembered : null;
      open = kept?.open ?? false;
      expanded = new Set(kept?.expanded ?? []);
    });
  });
  $effect(() => {
    const state = { open, expanded: [...expanded] };
    untrack(() => (remembered = { key: stateKey, ...state }));
  });
  function toggle(key: string) {
    const next = new Set(expanded);
    if (!next.delete(key)) next.add(key);
    expanded = next;
  }

  /** The list takes wheel and finger only while the scroll area shows all of it, fills it, or is
   *  scrolled to its end; until then they move the area. */
  function scrollWhenInView(node: HTMLElement) {
    let host: HTMLElement | null = node.parentElement;
    while (host && !/(auto|scroll)/.test(getComputedStyle(host).overflowY)) host = host.parentElement;
    if (!host) return;
    const area = host;
    const check = () => {
      const box = node.getBoundingClientRect();
      const view = area.getBoundingClientRect();
      const inView = box.top >= view.top - 1 && box.bottom <= view.bottom + 1;
      const fills = box.top <= view.top && box.bottom >= view.bottom;
      const atEnd = area.scrollHeight - area.clientHeight - area.scrollTop <= 2 && box.bottom <= view.bottom + 1;
      node.classList.toggle('lf-held', !inView && !fills && !atEnd);
    };
    check();
    area.addEventListener('scroll', check, { passive: true });
    const ro = new ResizeObserver(check);
    ro.observe(node);
    ro.observe(area);
    return { destroy: () => { area.removeEventListener('scroll', check); ro.disconnect(); } };
  }
</script>

{#snippet groupBlock(g: Group)}
  <div class="lf-group">
    <button class="lf-head" onclick={() => toggle(g.key)}>
      <span class="lf-caret">{expanded.has(g.key) ? '▾' : '▸'}</span>
      <span class="lf-label">{g.label}</span>
      <span class="lf-count">{g.count}</span>
    </button>
    {#if expanded.has(g.key)}
      <div class="lf-items">
        {#each g.groups as sub (sub.key)}{@render groupBlock(sub)}{/each}
        {#each g.flights as f (f.id)}
          <FlightRow flight={f} title={rowTitle} onclick={() => onopen(f.id)} />
        {/each}
      </div>
    {/if}
  </div>
{/snippet}

<div class="lf-heading">{$t('logbook.lastFlights')}</div>
{#each newestFirst.slice(0, RECENT) as f (f.id)}
  <FlightRow flight={f} title={rowTitle} onclick={() => onopen(f.id)} />
{/each}
{#if shown.length === 0}
  <div class="lf-none">{emptyText}</div>
{:else}
  <Foldout title={$t('logbook.allFlights')} bind:open>
    {#snippet trailing()}{shown.length}{/snippet}
    <div class="lf-all" use:scrollWhenInView>
      {#each tree as g (g.key)}{@render groupBlock(g)}{/each}
    </div>
  </Foldout>
{/if}

<style>
  .lf-heading {
    margin: 8px 0 6px;
    font-size: 11px;
    font-weight: 600;
    color: #37a8db;
    text-transform: uppercase;
    letter-spacing: 0.5px;
  }
  .lf-none { padding: 4px 0; font-size: 12px; color: #777; }
  /* About eight flight rows show, the rest scrolls inside. */
  .lf-all {
    max-height: 392px;
    overflow-y: auto;
    scrollbar-gutter: stable;
    padding-right: 2px;
  }
  .lf-all:global(.lf-held) { overflow-y: hidden; }
  /* WebKit sizes an empty gutter by the system bar, not by the `sb-legacy` bar: the bar stays on there,
     and the held list pays its width as padding. */
  :global(html.sb-legacy) .lf-all { overflow-y: scroll; scrollbar-gutter: auto; }
  :global(html.sb-legacy) .lf-all:global(.lf-held) { overflow-y: hidden; padding-right: calc(2px + var(--sb-w)); }
  .lf-group { margin-bottom: 4px; }
  .lf-head {
    display: grid;
    grid-template-columns: 14px minmax(0, 1fr) auto;
    align-items: center;
    gap: 6px;
    width: 100%;
    box-sizing: border-box;
    padding: 7px;
    background: #353535;
    border: 1px solid #555;
    border-radius: 4px;
    color: #ddd;
    font: inherit;
    font-size: 12px;
    font-weight: 600;
    text-align: left;
    cursor: pointer;
  }
  .lf-head:hover { border-color: #37a8db; }
  .lf-caret { color: #9cc6d9; font-size: 11px; line-height: 1; }
  .lf-label { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .lf-count {
    padding: 1px 6px;
    font-size: 10px;
    color: #8fb4c5;
    background: rgba(55, 168, 219, 0.12);
    border: 1px solid rgba(55, 168, 219, 0.32);
    border-radius: 999px;
  }
  .lf-items { margin: 4px 0 0 12px; }
</style>
