<!--
  SPDX-License-Identifier: GPL-3.0-or-later
  Copyright (C) 2026 Marc Hoffmann (b14ckyy)
-->

<script lang="ts">
  // Serial ports and what each is configured for; unused ports dimmed.
  import { t } from 'svelte-i18n';
  import StatusCard from './StatusCard.svelte';
  import type { StatusPort } from '$lib/helpers/fcconfig/statusConfig';

  let { ports }: { ports: StatusPort[] } = $props();
</script>

<StatusCard title={$t('fcConfig.status.ports.title')}>
  {#snippet tail()}
    {#each ports as p (p.label)}
      <span class="stc-label" class:stp-unused={!p.used}>{p.label}</span>
      <span class="stc-value" class:stp-unused={!p.used}>{p.value}</span>
    {/each}
  {/snippet}
</StatusCard>

<style>
  .stp-unused { opacity: 0.5; }
</style>
