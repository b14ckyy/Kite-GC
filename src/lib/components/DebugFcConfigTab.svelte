<!-- SPDX-License-Identifier: GPL-3.0-or-later -->
<!-- Copyright (C) 2026 Marc Hoffmann (b14ckyy) -->
<!-- Debug Monitor tab: the FC Config parameter list and the INAV row loader (by index, by name fallback). -->
<script lang="ts">
  import { fcConfigDebug, emptyFcConfigDebug } from '$lib/stores/fcConfigDebug';
  import { fcParamMeta, fcParams, fcParamsLock } from '$lib/stores/fcConfig';

  const d = $derived($fcConfigDebug);
  const st = $derived($fcParams);
  const rows = $derived([
    ['System', st.system ?? '—'],
    ['Vehicle', st.vehicleId ?? '—'],
    ['List source', st.source ?? '—'],
    ['Started', st.started ? 'yes' : 'no'],
    ['Rows loaded / total', `${st.entries.size} / ${st.names.length}`],
    ['Complete', st.complete ? 'yes' : 'no'],
    ['Running read', st.load ? `${st.load.kind} ${st.load.done}/${st.load.total}` : '—'],
    ['Metadata', `${$fcParamMeta.status}${$fcParamMeta.set ? ` (${$fcParamMeta.set.version}${$fcParamMeta.set.exact ? '' : ', neighbour'})` : ''}`],
    ['Lock', $fcParamsLock ?? 'none'],
    ['FC setting count (PG list)', d.fcTotal == null ? 'not asked' : d.fcTotal === 0 ? 'unknown' : String(d.fcTotal)],
    ['Pumps started', String(d.pumps)],
    ['Rounds', String(d.rounds)],
    ['Range reads / indexes', `${d.rangeReads} / ${d.rangeIndexes}`],
    ['Name reads / names', `${d.nameReads} / ${d.nameCount}`],
    ['Rows removed as absent', String(d.removedAbsent)],
    ['Last error', d.lastError ?? st.error ?? '—'],
  ]);
</script>

<div class="fcd">
  {#each rows as [k, v] (k)}
    <span class="fcd-k">{k}</span><span class="fcd-v">{v}</span>
  {/each}
  <button class="fcd-reset" onclick={() => fcConfigDebug.set({ ...emptyFcConfigDebug(), fcTotal: d.fcTotal })}>Reset counters</button>
</div>

<style>
  .fcd {
    display: grid;
    grid-template-columns: max-content 1fr;
    gap: 3px 14px;
    padding: 8px 12px;
    font-size: 11px;
    overflow-y: auto;
  }
  .fcd-k { color: #949494; font-weight: 600; }
  .fcd-v { color: #e0e0e0; font-variant-numeric: tabular-nums; }
  .fcd-reset {
    grid-column: 1 / -1;
    justify-self: start;
    margin-top: 6px;
    padding: 2px 10px;
    background: #434343;
    border: 1px solid #555;
    border-radius: 4px;
    color: #ccc;
    font-size: 11px;
    cursor: pointer;
  }
</style>
