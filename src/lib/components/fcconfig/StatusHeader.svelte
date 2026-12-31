<!--
  SPDX-License-Identifier: GPL-3.0-or-later
  Copyright (C) 2026 Marc Hoffmann (b14ckyy)
-->

<script lang="ts">
  // The Status tab's controls in the panel header: the configuration read state and its refresh. `compact`: icon only.
  import { t } from 'svelte-i18n';
  import Button from '$lib/components/panel/Button.svelte';
  import { fcParamsLock } from '$lib/stores/fcConfig';
  import { fcStatusLive } from '$lib/stores/fcStatus';
  import { refreshFcStatus } from '$lib/controllers/fcStatus';

  let { compact = false }: { compact?: boolean } = $props();

  const busy = $derived($fcStatusLive.staticState === 'waiting' || $fcStatusLive.staticState === 'loading');
  const failed = $derived($fcStatusLive.staticState === 'error');
</script>

<div class="sh" class:compact>
  {#if busy}<span class="sh-note" title={$t('fcConfig.status.readingConfig')}>{$t('fcConfig.status.readingConfig')}</span>{/if}
  {#if failed}<span class="sh-note sh-warn" title={$t('fcConfig.status.configFailed')}>{$t('fcConfig.status.configFailed')}</span>{/if}
  <Button icon="refresh" disabled={busy || $fcParamsLock !== null} title={$t('fcConfig.status.refreshHint')} onclick={refreshFcStatus}>
    {#if !compact}{$t('fcConfig.status.refresh')}{/if}
  </Button>
</div>

<style>
  .sh {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: 10px;
    min-width: 0;
    font-size: 12px;
    font-weight: 400;
  }
  .sh-note {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: #949494;
  }
  .sh-warn { color: #f5c77a; }
  .sh.compact :global(.kbtn) { width: var(--ctl-h, 28px); padding: 0; flex-shrink: 0; }
</style>
