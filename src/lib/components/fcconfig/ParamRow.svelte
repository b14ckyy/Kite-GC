<!--
  SPDX-License-Identifier: GPL-3.0-or-later
  Copyright (C) 2026 Marc Hoffmann (b14ckyy)
-->

<script lang="ts">
  // One parameter row: name · value · action cell · range · description. The collapsed line has the list's
  // fixed row height (`--pr-h`); only the expanded row grows. A click outside the editor and action cell expands it.
  import { t } from 'svelte-i18n';
  import Button from '$lib/components/panel/Button.svelte';
  import ParamEditor from './ParamEditor.svelte';
  import { defaultOf, editorFor, firstLine, optionsOf, outsideRange, rangeText, valueLabel } from '$lib/helpers/fcconfig/params';
  import type { FcParamRowState } from '$lib/stores/fcConfig';
  import type { ParamEntry, ParamMeta, ParamValue } from '$lib/types/fcParams';

  let {
    name,
    entry,
    meta,
    edit,
    row,
    expanded,
    writeLocked,
    valueWaiting,
    enforceRange,
    ontoggle,
    onedit,
    onset,
    onrevert,
  }: {
    name: string;
    entry: ParamEntry | null;
    meta: ParamMeta | null;
    edit: ParamValue | null;
    row: FcParamRowState | null;
    expanded: boolean;
    /** Set is unavailable (a full read or Set All runs, or the panel is locked). */
    writeLocked: boolean;
    /** No value yet, and it is being fetched (the placeholder animates). */
    valueWaiting: boolean;
    /** false: min / max are advisory, a value outside them only gets a hint. */
    enforceRange: boolean;
    ontoggle: () => void;
    onedit: (value: ParamValue) => void;
    onset: () => void;
    onrevert: () => void;
  } = $props();

  /** Above this many options the expanded row lists them. */
  const LEGEND_MIN = 8;

  const spec = $derived(entry ? editorFor(entry, meta, enforceRange) : null);
  const value = $derived(edit ?? entry?.value ?? null);
  const dirty = $derived(edit != null);
  const sending = $derived(row?.sending ?? false);
  const error = $derived(row?.error ?? null);
  const errorKind = $derived(
    !error ? null
      : error.startsWith('rejected') ? 'rejected'
      : ['timeout', 'invalid_value', 'unsupported', 'not_connected', 'refused_armed'].includes(error) ? error
      : 'other',
  );
  const errorDetail = $derived.by(() => {
    if (!errorKind || !error) return '';
    if (errorKind === 'rejected') {
      const v = entry ? valueLabel(entry.value, spec) : '';
      return $t('fcConfig.params.errorDetail.rejected', { values: { value: v } });
    }
    if (errorKind === 'other') return $t('fcConfig.params.errorDetail.other', { values: { reason: error } });
    // ArduPilot carries integers as f32: above 2^24 not every value exists there.
    const n = edit?.type === 'int' ? edit.value : null;
    if (errorKind === 'invalid_value' && !enforceRange && n != null && Math.abs(n) > 16777216 && Math.fround(n) !== n) {
      return $t('fcConfig.params.errorDetail.notExact');
    }
    return $t(`fcConfig.params.errorDetail.${errorKind}`);
  });

  const units = $derived(meta?.units ?? '');
  const range = $derived(rangeText(entry, meta, spec));
  const outside = $derived(!enforceRange && (spec?.type === 'int' || spec?.type === 'float') && outsideRange(value, entry, meta));
  const outsideDetail = $derived(outside ? $t('fcConfig.params.outOfRangeDetail', { values: { range: range ?? '' } }) : '');
  const def = $derived(defaultOf(entry, meta));
  const defText = $derived(def ? valueLabel(def, spec) : null);
  const desc = $derived(meta?.description ?? '');
  const legend = $derived.by(() => {
    if (spec?.type === 'bitmask') return spec.bits.map((b) => ({ key: String(b.bit), label: b.label }));
    const opts = spec?.type === 'select' ? spec.options : optionsOf(entry, meta);
    return opts && opts.length >= LEGEND_MIN ? opts.map((o) => ({ key: String(o.value), label: o.label })) : [];
  });

  function onRowClick(e: MouseEvent): void {
    const el = e.target as HTMLElement | null;
    if (el?.closest('.pr-editor, .pr-action, .pr-details')) return;
    ontoggle();
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions, a11y_click_events_have_key_events -->
<div class="pr" class:expanded class:dirty class:err={!!error} onclick={onRowClick}>
  <div class="pr-line">
    <button type="button" class="pr-name" aria-expanded={expanded} title={name}>
      <span class="pr-raw">{name}</span>
      {#if meta?.displayName && meta.displayName !== name}<span class="pr-display">{meta.displayName}</span>{/if}
    </button>

    <div class="pr-editor">
      {#if entry && spec && value}
        <ParamEditor kind={entry.kind} {spec} {value} disabled={sending || !!meta?.readOnly} {onedit} />
        {#if units && (spec.type === 'int' || spec.type === 'float')}<span class="pr-unit">{units}</span>{/if}
        {#if outside}<span class="pr-range-warn" title={outsideDetail}>{$t('fcConfig.params.outOfRange')}</span>{/if}
      {:else}
        <span class="pr-placeholder" class:waiting={valueWaiting} title={$t('fcConfig.params.notLoaded')}></span>
      {/if}
    </div>

    <div class="pr-action">
      {#if sending}
        <span class="pr-spinner" title={$t('fcConfig.params.sending')}></span>
      {:else if dirty}
        {#if error}<span class="pr-err-dot" title={errorDetail}>!</span>{/if}
        <Button size="sm" variant="data" disabled={writeLocked} title={$t('fcConfig.params.setTitle')} onclick={onset}>{$t('fcConfig.params.set')}</Button>
        <Button size="sm" variant="standard" icon="undo" title={$t('fcConfig.params.revert')} onclick={onrevert} />
      {:else if errorKind}
        <span class="pr-err" title={errorDetail}>{$t(`fcConfig.params.error.${errorKind}`)}</span>
      {/if}
    </div>

    <div class="pr-range">
      {#if range}<span>{range}{#if units}&nbsp;{units}{/if}</span>{/if}
      {#if defText != null}<span class="pr-def">{$t('fcConfig.params.default', { values: { value: defText } })}</span>{/if}
    </div>

    <div class="pr-desc">{firstLine(desc)}</div>
  </div>

  {#if expanded}
    <div class="pr-details">
      {#if range || defText != null}
        <p class="pr-details-range">
          {#if range}<span>{range}{#if units}&nbsp;{units}{/if}</span>{/if}
          {#if defText != null}<span>{$t('fcConfig.params.default', { values: { value: defText } })}</span>{/if}
        </p>
      {/if}
      {#if errorDetail}<p class="pr-detail-err">{errorDetail}</p>{/if}
      {#if outsideDetail}<p class="pr-detail-err">{outsideDetail}</p>{/if}
      <p class="pr-full">{desc || $t('fcConfig.params.noDescription')}</p>
      <div class="pr-tags">
        {#if units}<span class="pr-tag">{$t('fcConfig.params.units', { values: { units } })}</span>{/if}
        {#if meta?.rebootRequired}<span class="pr-tag warn">{$t('fcConfig.params.rebootRequired')}</span>{/if}
        {#if meta?.readOnly}<span class="pr-tag">{$t('fcConfig.params.readOnly')}</span>{/if}
      </div>
      {#if legend.length}
        <div class="pr-legend">
          {#each legend as l (l.key)}
            <span class="pr-lk">{l.key}</span><span class="pr-lv">{l.label}</span>
          {/each}
        </div>
      {/if}
    </div>
  {/if}
</div>

<style>
  .pr {
    border-bottom: 1px solid rgba(255, 255, 255, 0.05);
    border-left: 2px solid transparent;
    cursor: pointer;
  }
  .pr:hover { background: rgba(255, 255, 255, 0.025); }
  .pr.dirty { border-left-color: #37a8db; }
  .pr.err { border-left-color: #f39c12; }
  .pr.expanded { background: rgba(55, 168, 219, 0.06); }

  .pr-line {
    display: grid;
    grid-template-columns: var(--pr-cols);
    align-items: center;
    column-gap: 10px;
    height: calc(var(--pr-h) - 1px);
    padding: 0 8px 0 6px;
  }

  .pr-name {
    display: flex;
    flex-direction: column;
    justify-content: center;
    min-width: 0;
    overflow: hidden;
    height: 100%;
    padding: 0;
    border: none;
    background: none;
    color: inherit;
    text-align: left;
    cursor: pointer;
    font: inherit;
  }
  .pr-name:focus-visible { outline: 1px solid #37a8db; outline-offset: -1px; }
  .pr-raw,
  .pr-display {
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .pr-raw {
    font-family: Consolas, 'Cascadia Mono', 'DejaVu Sans Mono', monospace;
    font-size: 12px;
    color: #e6e6e6;
  }
  .pr-display { font-size: 10.5px; color: #949494; }

  .pr-editor {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
    cursor: default;
  }
  .pr-unit { font-size: 11px; color: #949494; white-space: nowrap; }
  .pr-range-warn {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 10.5px;
    color: #f39c12;
  }
  .pr-placeholder {
    width: 120px;
    height: 18px;
    border-radius: 3px;
    background: rgba(255, 255, 255, 0.05);
  }
  /* Opacity only: the compositor runs it, however many rows wait. */
  .pr-placeholder.waiting {
    background: rgba(255, 255, 255, 0.1);
    animation: pr-pulse 1.4s ease-in-out infinite alternate;
  }
  @keyframes pr-pulse {
    from { opacity: 0.35; }
    to { opacity: 1; }
  }

  .pr-action {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: 4px;
    min-width: 0;
    cursor: default;
  }
  .pr-err {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 11px;
    font-weight: 600;
    color: #f39c12;
  }
  .pr-err-dot {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 16px;
    height: 16px;
    border-radius: 50%;
    background: rgba(243, 156, 18, 0.2);
    color: #f39c12;
    font-size: 11px;
    font-weight: 700;
  }
  .pr-spinner {
    width: 14px;
    height: 14px;
    margin-right: 8px;
    border: 2px solid rgba(55, 168, 219, 0.3);
    border-top-color: #37a8db;
    border-radius: 50%;
    animation: pr-spin 0.8s linear infinite;
  }
  @keyframes pr-spin { to { transform: rotate(360deg); } }

  .pr-range {
    display: flex;
    flex-direction: column;
    justify-content: center;
    min-width: 0;
    font-size: 11px;
    color: #949494;
    font-variant-numeric: tabular-nums;
  }
  .pr-range > span {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .pr-def { color: #7d7d7d; }

  .pr-desc {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 12px;
    color: #b8b8b8;
  }

  .pr-details {
    padding: 2px 12px 10px var(--pr-detail-indent, 12px);
    font-size: 12px;
    color: #cfcfcf;
    cursor: default;
  }
  .pr-full {
    margin: 0 0 6px;
    white-space: pre-line;
    line-height: 1.45;
  }
  .pr-detail-err {
    margin: 0 0 6px;
    color: #f5c77a;
  }
  .pr-tags { display: flex; flex-wrap: wrap; gap: 6px; }
  .pr-tag {
    padding: 1px 8px;
    border: 1px solid #555;
    border-radius: 10px;
    font-size: 11px;
    color: #b8b8b8;
  }
  .pr-tag.warn { border-color: rgba(243, 156, 18, 0.6); color: #f5c77a; }
  .pr-legend {
    display: grid;
    grid-template-columns: max-content 1fr;
    gap: 2px 10px;
    margin-top: 8px;
    max-width: 640px;
    font-size: 11.5px;
  }
  .pr-lk { color: #949494; text-align: right; font-variant-numeric: tabular-nums; }
  .pr-lv { color: #d0d0d0; }
  .pr-details-range { display: none; }

  /* Narrow tab (container `ptab`, columns from ParamList): range and description only in the expanded row. */
  @container ptab (max-width: 759px) {
    .pr-line { column-gap: 6px; }
    .pr-range,
    .pr-desc { display: none; }
    .pr-editor { overflow: hidden; }
    .pr-editor :global(.pe-select),
    .pr-editor :global(.pe-text) { max-width: 100%; }
    .pr-unit { min-width: 0; overflow: hidden; text-overflow: ellipsis; }
    /* The hint text has no room next to the editor: a marker, the text stays the title and the expanded row's. */
    .pr-range-warn { flex-shrink: 0; font-size: 0; }
    .pr-range-warn::before { content: '!'; font-size: 12px; font-weight: 700; }
    .pr-details-range {
      display: flex;
      flex-wrap: wrap;
      gap: 4px 14px;
      margin: 0 0 6px;
      color: #949494;
      font-size: 11.5px;
      font-variant-numeric: tabular-nums;
    }
  }
</style>
