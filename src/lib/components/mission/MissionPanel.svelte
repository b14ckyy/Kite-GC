<!--
  SPDX-License-Identifier: GPL-3.0-or-later
  Copyright (C) 2026 Marc Hoffmann (b14ckyy)
-->

<!-- Thin switcher: the INAV or the ArduPilot sub-panel, each with its own PanelShell. -->
<script lang="ts">
  import { autopilotSystem } from '$lib/stores/autopilotContext';
  import InavMissionPanel from './InavMissionPanel.svelte';
  import ArduMissionPanel from './ArduMissionPanel.svelte';
</script>

{#if $autopilotSystem === 'inav'}
  <InavMissionPanel />
{:else}
  <ArduMissionPanel />
{/if}
