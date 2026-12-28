<!--
  SPDX-License-Identifier: GPL-3.0-or-later
  Copyright (C) 2026 Marc Hoffmann (b14ckyy)
-->

<!-- One frame for every system: only the protocol panel inside it is keyed on the system. -->
<script lang="ts">
  import { autopilotSystem } from '$lib/stores/autopilotContext';
  import MissionPanelFrame from './MissionPanelFrame.svelte';
  import InavMissionPanel from './InavMissionPanel.svelte';
  import ArduMissionPanel from './ArduMissionPanel.svelte';
</script>

<MissionPanelFrame>
  {#if $autopilotSystem === 'inav'}
    <InavMissionPanel />
  {:else}
    <ArduMissionPanel />
  {/if}
</MissionPanelFrame>
