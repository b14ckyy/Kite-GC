<!--
  SPDX-License-Identifier: GPL-3.0-or-later
  Copyright (C) 2026 Marc Hoffmann (b14ckyy)
-->

<script lang="ts">
  // Identity of the connected FC and the link it is reached over; from the connect handshake, no FC traffic.
  import { t } from 'svelte-i18n';
  import StatusCard from './StatusCard.svelte';
  import FcUidChip from '$lib/components/FcUidChip.svelte';
  import type { ConnectionInfo } from '$lib/stores/connection';
  import type { VehicleSummary } from '$lib/stores/vehicles';
  import { platformLabel, type StatusRow } from '$lib/helpers/fcconfig/status';

  let { conn, vehicle }: { conn: ConnectionInfo; vehicle: VehicleSummary | null } = $props();

  const info = $derived(conn.fcInfo);
  // A vehicle met on a shared link has its own variant, version and id; the link's FC info is its primary's.
  const own = $derived(vehicle && !vehicle.primary ? vehicle : null);
  const variant = $derived(own ? own.fcVariant : info?.fc_variant ?? '');
  const version = $derived(own ? own.fcVersion ?? '' : info?.fc_version ?? '');
  const uid = $derived(own ? own.fcUid : info?.fc_uid ?? null);

  const link = $derived.by(() => {
    const proto = conn.mspTunnel ? $t('uavInfo.mspTunnel') : conn.protocolType === 'msp' ? 'MSP' : 'MAVLink';
    const transport = conn.transportType === 'serial' ? $t('fcConfig.status.head.serial') : conn.transportType.toUpperCase();
    return `${proto} · ${transport}`;
  });

  const rows = $derived<StatusRow[]>([
    { label: $t('fcConfig.status.head.firmware'), value: `${variant} ${version}`.trim() || null },
    // A MAVLink handshake fills the board with a placeholder.
    { label: $t('fcConfig.status.head.board'), value: info && info.board_id && info.board_id !== 'MAVLink' ? info.board_id : null },
    { label: $t('fcConfig.status.head.craft'), value: info?.craft_name.trim() || null },
    { label: $t('fcConfig.status.head.type'), value: info ? platformLabel(info.platform_type, $t) : null },
    { label: $t('fcConfig.status.head.link'), value: link },
  ]);
</script>

<StatusCard title={$t('fcConfig.status.head.title')} {rows}>
  {#snippet tail()}
    <span class="stc-label">{$t('fcConfig.status.head.uid')}</span>
    <span class="stc-value">{#if uid}<FcUidChip {uid} />{:else}—{/if}</span>
  {/snippet}
</StatusCard>
