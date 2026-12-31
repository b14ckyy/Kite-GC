<!--
  SPDX-License-Identifier: GPL-3.0-or-later
  Copyright (C) 2026 Marc Hoffmann (b14ckyy)
-->

<script lang="ts">
  // Write state shown on every FC Config tab: the last Set All and EEPROM save (closable, the next write clears them),
  // a pending reboot, and with `armedHint` why Save waits (armed with unsaved values).
  import { t } from 'svelte-i18n';
  import Banner from '$lib/components/panel/Banner.svelte';
  import { fcConfigSystem, fcWriteSession } from '$lib/stores/fcConfig';
  import { telemetry } from '$lib/stores/telemetry';
  import { isArmed } from '$lib/helpers/arming';
  import { helperFor } from '$lib/helpers/fcconfig/system';
  import { dismissWriteResult } from '$lib/controllers/fcConfig';

  let { armedHint = false }: { armedHint?: boolean } = $props();

  const session = $derived($fcWriteSession);
  const helper = $derived($fcConfigSystem ? helperFor($fcConfigSystem) : null);
  const saveWaits = $derived(armedHint && !!helper?.hasSave && session.unsaved && isArmed($telemetry.armingFlags));
  const saveKey = $derived(
    session.saveResult === 'ok' ? 'fcConfig.footer.saved'
      : session.saveResult === 'refused_armed' ? 'fcConfig.footer.saveRefusedArmed'
      : session.saveResult ? 'fcConfig.footer.saveFailed' : '',
  );
</script>

{#if session.rebootNeeded}
  <Banner variant="warn" text={$t('fcConfig.banner.reboot')} />
{/if}
{#if saveWaits && helper}
  <Banner variant="warn" text={$t(helper.armedBannerKey)} />
{/if}
{#if session.summary}
  {@const { ok, failed, left } = session.summary}
  <Banner
    variant={failed > 0 || left > 0 ? 'warn' : 'ok'}
    text={left > 0
      ? $t('fcConfig.footer.summaryLeft', { values: { ok, failed, left } })
      : $t('fcConfig.footer.summary', { values: { ok, failed } })}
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
