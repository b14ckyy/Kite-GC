<!--
  SPDX-License-Identifier: GPL-3.0-or-later
  Copyright (C) 2026 Marc Hoffmann (b14ckyy)
-->

<script lang="ts">
  // Footer of the Parameters tab: Set All with its progress and summary; INAV adds the EEPROM save.
  import { t } from 'svelte-i18n';
  import Button from '$lib/components/panel/Button.svelte';
  import ProgressBar from '$lib/components/panel/ProgressBar.svelte';
  import { fcParamEdits, fcParamRows, fcParams, fcParamsLock, fcWriteSession } from '$lib/stores/fcConfig';
  import { telemetry } from '$lib/stores/telemetry';
  import { isArmed } from '$lib/helpers/arming';
  import { helperFor } from '$lib/helpers/fcconfig/system';
  import { saveEeprom, sendAll } from '$lib/controllers/fcConfig';

  const st = $derived($fcParams);
  const session = $derived($fcWriteSession);
  const pending = $derived($fcParamEdits.size);
  const hasSave = $derived(st.system ? helperFor(st.system).hasSave : false);
  const armed = $derived(isArmed($telemetry.armingFlags));
  const locked = $derived(st.load != null || $fcParamsLock != null);
  const anySending = $derived([...$fcParamRows.values()].some((r) => r.sending));
  const saveBlocked = $derived(armed || locked || session.saving || session.setAll != null || anySending);
  const saveKey = $derived(
    session.saveResult === 'ok' ? 'fcConfig.footer.saved'
      : session.saveResult === 'refused_armed' ? 'fcConfig.footer.saveRefusedArmed'
      : session.saveResult ? 'fcConfig.footer.saveFailed' : '',
  );
</script>

<div class="pft">
  <Button variant="data" icon="upload" disabled={pending === 0 || locked || session.setAll != null} onclick={() => void sendAll()}>
    {$t('fcConfig.footer.setAll', { values: { count: pending } })}
  </Button>

  {#if session.setAll}
    <div class="pft-progress">
      <ProgressBar
        value={(session.setAll.done / session.setAll.total) * 100}
        counter={$t('fcConfig.params.progress', { values: { done: session.setAll.done, total: session.setAll.total } })}
      />
    </div>
  {:else if session.summary}
    <span class="pft-summary" class:warn={session.summary.failed > 0}>
      {$t('fcConfig.footer.summary', { values: { ok: session.summary.ok, failed: session.summary.failed } })}
    </span>
  {/if}

  <span class="pft-spacer"></span>

  {#if hasSave}
    {#if session.unsaved}<span class="pft-unsaved">{$t('fcConfig.footer.unsaved')}</span>{/if}
    {#if saveKey}
      <span class="pft-save-result" class:warn={session.saveResult !== 'ok'}>
        {$t(saveKey, { values: { reason: session.saveResult ?? '' } })}
      </span>
    {/if}
    <span title={armed ? $t('fcConfig.footer.saveArmed') : ''}>
      <Button variant="data" icon="save" disabled={saveBlocked} onclick={() => void saveEeprom()}>{$t('fcConfig.footer.saveEeprom')}</Button>
    </span>
  {/if}
</div>

<style>
  .pft {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 8px 12px;
    font-size: 12px;
  }
  .pft-progress { width: 220px; }
  .pft-summary { color: #b7e09c; }
  .pft-summary.warn,
  .pft-save-result.warn,
  .pft-unsaved { color: #f39c12; }
  .pft-save-result { color: #b7e09c; }
  .pft-spacer { flex: 1; }
</style>
