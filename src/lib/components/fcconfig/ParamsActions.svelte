<!--
  SPDX-License-Identifier: GPL-3.0-or-later
  Copyright (C) 2026 Marc Hoffmann (b14ckyy)
-->

<script lang="ts">
  // Set All and (INAV) Save to EEPROM, pinned under the tab column on every FC Config tab. The progress rides on
  // the Set All button, "not saved" is a state of the Save button; results show as banners (WriteResultBanners).
  import { t } from 'svelte-i18n';
  import Button from '$lib/components/panel/Button.svelte';
  import { fcConfigSystem, fcParamEdits, fcParamRows, fcParams, fcParamsLock, fcWriteSession } from '$lib/stores/fcConfig';
  import { telemetry } from '$lib/stores/telemetry';
  import { isArmed } from '$lib/helpers/arming';
  import { helperFor } from '$lib/helpers/fcconfig/system';
  import { saveEeprom, sendAll } from '$lib/controllers/fcConfig';

  let { compact = false }: { compact?: boolean } = $props();

  const session = $derived($fcWriteSession);
  const pending = $derived($fcParamEdits.size);
  const hasSave = $derived($fcConfigSystem ? helperFor($fcConfigSystem).hasSave : false);
  const armed = $derived(isArmed($telemetry.armingFlags));
  const locked = $derived($fcParams.load != null || $fcParamsLock != null);
  const anySending = $derived([...$fcParamRows.values()].some((r) => r.sending));
  const setAllBlocked = $derived(pending === 0 || locked || session.setAll != null);
  const saveBlocked = $derived(armed || locked || session.saving || session.setAll != null || anySending);

  const setAllLabel = $derived($t('fcConfig.footer.setAll', { values: { count: pending } }));
  const progress = $derived(
    session.setAll ? $t('fcConfig.params.progress', { values: { done: session.setAll.done, total: session.setAll.total } }) : '',
  );
  const saveLabel = $derived($t('fcConfig.footer.saveEeprom'));
  const saveTitle = $derived(armed ? $t('fcConfig.footer.saveArmed') : session.unsaved ? $t('fcConfig.footer.unsaved') : saveLabel);
</script>

<div class="pa" class:compact>
  <span class="pa-btn" title={progress || setAllLabel}>
    <Button variant="data" icon="upload" full={!compact} disabled={setAllBlocked} title={compact ? setAllLabel : ''} onclick={() => void sendAll()}>
      {#if !compact}{progress || setAllLabel}{/if}
    </Button>
    {#if compact && (session.setAll || pending > 0)}
      <span class="pa-badge">{session.setAll ? `${session.setAll.done}/${session.setAll.total}` : pending}</span>
    {/if}
  </span>
  {#if hasSave}
    <span class="pa-btn" title={saveTitle}>
      <Button variant={session.unsaved ? 'warning' : 'data'} icon="save" full={!compact} disabled={saveBlocked} title={compact ? saveTitle : ''} onclick={() => void saveEeprom()}>
        {#if !compact}{saveLabel}{/if}
      </Button>
      {#if session.unsaved}<span class="pa-dot" aria-hidden="true"></span>{/if}
    </span>
  {/if}
</div>

<style>
  .pa {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .pa-btn {
    position: relative;
    display: flex;
  }
  /* Icons only: squares the size of the compact tab items. */
  .pa.compact .pa-btn :global(.kbtn) {
    width: 38px;
    height: 38px;
    min-height: 38px;
    padding: 0;
  }
  .pa.compact .pa-btn :global(.kbtn-icon svg) { width: 18px; height: 18px; }
  .pa-badge {
    position: absolute;
    top: -5px;
    right: -5px;
    min-width: 16px;
    height: 16px;
    padding: 0 4px;
    border-radius: 8px;
    background: #37a8db;
    color: #10232d;
    font-size: 10px;
    font-weight: 700;
    line-height: 16px;
    text-align: center;
    font-variant-numeric: tabular-nums;
    pointer-events: none;
  }
  .pa-dot {
    position: absolute;
    top: -3px;
    right: -3px;
    width: 9px;
    height: 9px;
    border-radius: 50%;
    background: #f39c12;
    box-shadow: 0 0 0 2px rgba(40, 40, 40, 0.96);
    pointer-events: none;
  }
</style>
