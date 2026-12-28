<!--
  SPDX-License-Identifier: GPL-3.0-or-later
  Copyright (C) 2026 Marc Hoffmann (b14ckyy)
-->

<!-- WpEditorStepper.svelte: a NumberStepper of the map's waypoint editor. A new `value` is not pushed into the
     field while its input has focus: the pilot's half-typed number wins. -->
<script lang="ts">
  import { untrack } from 'svelte';
  import NumberStepper from '$lib/components/NumberStepper.svelte';

  type Props = {
    value: number; min?: number; max?: number; step?: number; unit?: string; decimals?: number;
    /** A typed value within min / max and `decimals`, a ± / wheel step as stepped; an empty or non-numeric field
     *  commits nothing. False refuses it: the field shows `value` again. */
    oncommit: (value: number) => void | false;
  };
  let { value, min = -Infinity, max = Infinity, step = 1, unit = '', decimals, oncommit }: Props = $props();

  let wrap = $state<HTMLSpanElement | null>(null);
  // svelte-ignore state_referenced_locally
  let mirror = $state(value);

  $effect(() => {
    const v = value;
    untrack(() => {
      if (!wrap || document.activeElement !== wrap.querySelector('input')) mirror = v;
    });
  });

  function onchange(e: Event) {
    let v = mirror;
    if (e.target instanceof HTMLInputElement) {
      const raw = Number(e.target.value);
      if (e.target.value.trim() === '' || !Number.isFinite(raw)) { mirror = value; return; }
      const p = decimals === undefined ? null : 10 ** decimals;
      v = Math.min(max, Math.max(min, p === null ? raw : Math.round(raw * p) / p));
      // The field keeps showing what was stored, also where `value` does not change (a clamp to the old number).
      mirror = v;
    }
    if (oncommit(v) === false) mirror = value;
  }
</script>

<span class="wpe-ns" bind:this={wrap}>
  <NumberStepper bind:value={mirror} {min} {max} {step} {unit} {decimals} {onchange} />
</span>
