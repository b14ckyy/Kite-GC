<!--
  SPDX-License-Identifier: GPL-3.0-or-later
  Copyright (C) 2026 Marc Hoffmann (b14ckyy)
-->

<script lang="ts">
  // Autopilot-system picker for the mission panel headers (INAV / ArduPilot / PX4). Shared by both
  // mission editors so the control lives in one place. A 3-way SegmentedToggle (we only have three
  // systems); read-only (dimmed) while connected — the system is then fixed to the detected FC.
  import { t } from 'svelte-i18n';
  import { get } from 'svelte/store';
  import { onDestroy } from 'svelte';
  import { autopilotSystem, autopilotLocked, setAutopilotSystem, type AutopilotSystem } from '$lib/stores/autopilotContext';
  import { arduMission } from '$lib/stores/missionArdupilot';
  import { pushLocalStatus } from '$lib/stores/statusText';
  import { arduTakeoffPositions, firstTakeoffPos } from '$lib/helpers/arduTakeoffAnchor';
  import SegmentedToggle, { type SegOption } from '$lib/components/panel/SegmentedToggle.svelte';

  let system = $state<AutopilotSystem>(get(autopilotSystem));
  let locked = $state<boolean>(get(autopilotLocked));
  const unsubSystem = autopilotSystem.subscribe((s) => { system = s; });
  const unsubLocked = autopilotLocked.subscribe((l) => { locked = l; });
  onDestroy(() => { unsubSystem(); unsubLocked(); });

  /** STATUSTEXT warning severity — passes the default "Warning" toast filter (an info line would not). */
  const SEVERITY_WARNING = 4;

  function pick(next: AutopilotSystem) {
    const from = system;
    setAutopilotSystem(next);
    // The mission stays: a take-off placed for ArduPilot (which ignores its position) is flown to on PX4.
    if (from !== 'ardupilot' || get(autopilotSystem) !== 'px4') return;
    if (firstTakeoffPos(arduTakeoffPositions(get(arduMission), null))?.kind === 'stored') {
      pushLocalStatus(SEVERITY_WARNING, $t('mission.px4TakeoffHint'));
    }
  }

  const OPTIONS: SegOption[] = [
    { value: 'inav', label: 'INAV' },
    { value: 'ardupilot', label: 'ArduPilot' },
    { value: 'px4', label: 'PX4' },
  ];
</script>

<div title={locked ? $t('mission.autopilotLocked') : $t('mission.autopilotSystem')}>
  <SegmentedToggle
    options={OPTIONS}
    value={system}
    disabled={locked}
    onchange={(v) => pick(v as AutopilotSystem)}
  />
</div>
