<!--
  SPDX-License-Identifier: GPL-3.0-or-later
  Copyright (C) 2026 Marc Hoffmann (b14ckyy)
-->

<!-- The dialogs of controllers/missionLoad.ts: the question before a load replaces an unsaved mission and the
     save flow behind its "Save to library". Mounted once at page level: a load can start with every panel closed. -->
<script lang="ts">
  import { onMount } from 'svelte';
  import { t } from 'svelte-i18n';
  import ConfirmDialog from '$lib/components/ConfirmDialog.svelte';
  import MissionSaveDialog from '$lib/components/mission/MissionSaveDialog.svelte';
  import Confirmation from '$lib/components/panel/Confirmation.svelte';
  import type { DialogOption } from '$lib/components/panel/DialogButtonRow.svelte';
  import { registerMissionDialogs, type ReplaceAnswer, type ReplaceSubject } from '$lib/controllers/missionDialogs';

  let confirmDialog: ReturnType<typeof ConfirmDialog>;
  let saveDialog: ReturnType<typeof MissionSaveDialog>;
  let asking = $state<{ subject: ReplaceSubject; resolve: (a: ReplaceAnswer) => void } | null>(null);

  const options = $derived<DialogOption[]>([
    { label: $t('dialog.cancel'), value: 'cancel', variant: 'standard', side: 'left' },
    { label: $t('mission.replaceDiscard'), value: 'discard', variant: 'warning' },
    { label: $t('mission.replaceSave'), value: 'save', variant: 'data' },
  ]);

  function askReplace(subject: ReplaceSubject): Promise<ReplaceAnswer> {
    // A question still open is displaced: its caller gets Cancel instead of waiting forever.
    asking?.resolve(null);
    return new Promise((resolve) => {
      asking = { subject, resolve };
    });
  }

  function messageFor(s: ReplaceSubject): string {
    if (s.hidden) {
      return $t('mission.replaceUnsavedHiddenMsg', { values: { system: s.hidden === 'inav' ? 'INAV' : 'ArduPilot / PX4' } });
    }
    return $t(s.several ? 'mission.replaceUnsavedAllMsg' : 'mission.replaceUnsavedMsg');
  }

  function answer(value: string | null) {
    const a = asking;
    asking = null;
    a?.resolve(value === 'discard' || value === 'save' ? value : null);
  }

  onMount(() => registerMissionDialogs({
    saveUi: {
      confirm: (opts) => confirmDialog.show(opts),
      askName: (defaultName) => saveDialog.show({ defaultName }),
    },
    askReplace,
  }));
</script>

{#if asking}
  <Confirmation
    title={$t('mission.replaceUnsavedTitle')}
    message={messageFor(asking.subject)}
    {options}
    onresult={answer}
  />
{/if}
<ConfirmDialog bind:this={confirmDialog} />
<MissionSaveDialog bind:this={saveDialog} />
