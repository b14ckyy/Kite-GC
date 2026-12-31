<!--
  SPDX-License-Identifier: GPL-3.0-or-later
  Copyright (C) 2026 Marc Hoffmann (b14ckyy)
-->

<script lang="ts">
  // The outcome of the last Set All and of the last EEPROM save, one closable line each; the next write clears them.
  import { t } from 'svelte-i18n';
  import Banner from '$lib/components/panel/Banner.svelte';
  import { fcWriteSession } from '$lib/stores/fcConfig';
  import { dismissWriteResult } from '$lib/controllers/fcConfig';

  const session = $derived($fcWriteSession);
  const saveKey = $derived(
    session.saveResult === 'ok' ? 'fcConfig.footer.saved'
      : session.saveResult === 'refused_armed' ? 'fcConfig.footer.saveRefusedArmed'
      : session.saveResult ? 'fcConfig.footer.saveFailed' : '',
  );
</script>

{#if session.summary}
  <Banner
    variant={session.summary.failed > 0 ? 'warn' : 'ok'}
    text={$t('fcConfig.footer.summary', { values: { ok: session.summary.ok, failed: session.summary.failed } })}
    dismissLabel={$t('fcConfig.banner.dismiss')}
    ondismiss={() => dismissWriteResult('summary')}
  />
{/if}
{#if saveKey}
  <Banner
    variant={session.saveResult === 'ok' ? 'ok' : 'warn'}
    text={$t(saveKey, { values: { reason: session.saveResult ?? '' } })}
    dismissLabel={$t('fcConfig.banner.dismiss')}
    ondismiss={() => dismissWriteResult('save')}
  />
{/if}
