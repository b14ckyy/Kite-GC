<!--
  SPDX-License-Identifier: GPL-3.0-or-later
  Copyright (C) 2026 Marc Hoffmann (b14ckyy)
-->

<script lang="ts">
  // The value field of one parameter row, chosen by `editorFor`. Every change goes out through `onedit`.
  import { untrack } from 'svelte';
  import { t } from 'svelte-i18n';
  import NumberStepper from '$lib/components/NumberStepper.svelte';
  import Toggle from '$lib/components/panel/Toggle.svelte';
  import BitmaskSelect from './BitmaskSelect.svelte';
  import { fmtNum, makeValue, numOf, type EditorSpec } from '$lib/helpers/fcconfig/params';
  import type { ParamKind, ParamValue } from '$lib/types/fcParams';

  let {
    kind,
    spec,
    value,
    disabled = false,
    onedit,
  }: {
    kind: ParamKind;
    spec: EditorSpec;
    value: ParamValue;
    disabled?: boolean;
    onedit: (value: ParamValue) => void;
  } = $props();

  const BIT_WIDTH: Record<ParamKind, 8 | 16 | 32> = { u8: 8, i8: 8, u16: 16, i16: 16, u32: 32, i32: 32, float: 32, text: 32 };

  const n = $derived(numOf(value) ?? 0);
  const text = $derived(value.type === 'text' ? value.value : '');
  const known = $derived(spec.type !== 'select' || spec.options.some((o) => o.value === n));

  // The stepper's buttons fire a synthetic change: it works on this mirror, which follows the value.
  let num = $state(0);
  $effect(() => {
    const v = n;
    untrack(() => { num = v; });
  });

  function commitNum(): void {
    if (Number.isFinite(num)) onedit(makeValue(kind, num));
  }
</script>

{#if spec.type === 'select'}
  <select class="pe-select" {disabled} value={String(n)} onchange={(e) => onedit(makeValue(kind, Number(e.currentTarget.value)))}>
    {#if !known}<option value={String(n)}>{$t('fcConfig.params.valueUnknown', { values: { value: fmtNum(n) } })}</option>{/if}
    {#each spec.options as o (o.value)}
      <option value={String(o.value)}>{o.label}</option>
    {/each}
  </select>
{:else if spec.type === 'toggle'}
  <Toggle checked={n === spec.on} {disabled} onchange={(c) => onedit(makeValue(kind, c ? spec.on : spec.off))} />
{:else if spec.type === 'bitmask'}
  <BitmaskSelect value={n} bits={spec.bits} width={BIT_WIDTH[kind]} signed={kind.startsWith('i')} {disabled} onchange={(v) => onedit(makeValue(kind, v))} />
{:else if spec.type === 'int'}
  <NumberStepper bind:value={num} min={spec.min} max={spec.max} step={spec.step} decimals={0} {disabled} onchange={commitNum} />
{:else if spec.type === 'float'}
  <NumberStepper bind:value={num} min={spec.min} max={spec.max} step={spec.step} decimals={spec.decimals} {disabled} onchange={commitNum} />
{:else}
  <input
    type="text"
    class="pe-text"
    value={text}
    maxlength={spec.maxLength ?? undefined}
    {disabled}
    oninput={(e) => onedit({ type: 'text', value: e.currentTarget.value })}
  />
{/if}

<style>
  .pe-select,
  .pe-text {
    width: 100%;
    max-width: 190px;
    height: var(--ctl-h, 28px);
    padding: 0 8px;
    background: #434343;
    border: 1px solid #555;
    border-radius: 4px;
    color: #e0e0e0;
    font-family: inherit;
    font-size: 12px;
    color-scheme: dark;
  }
  .pe-select:focus,
  .pe-text:focus { border-color: #37a8db; outline: none; }
  .pe-select:disabled,
  .pe-text:disabled { opacity: 0.5; }
</style>
