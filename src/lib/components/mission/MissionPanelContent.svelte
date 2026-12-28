<!--
  SPDX-License-Identifier: GPL-3.0-or-later
  Copyright (C) 2026 Marc Hoffmann (b14ckyy)
-->

<!-- A protocol panel's content for the one MissionPanelFrame; renders nothing itself. Once another panel is shown,
     this one's status lines go nowhere and its dialogs resolve as cancelled. -->
<script lang="ts">
  import { onDestroy } from 'svelte';
  import type { DialogOptions } from '$lib/components/ConfirmDialog.svelte';
  import type { SaveUi } from '$lib/controllers/missionLibrarySave';
  import { missionFrameHost, type MissionFrameContent } from './MissionPanelFrame.svelte';

  const content: MissionFrameContent = $props();
  const host = missionFrameHost();
  // In init, not in an effect: at a system switch the frame must never render without content. The props
  // object is one stable proxy, so the frame reads through its getters.
  // svelte-ignore state_referenced_locally
  host.attach(content);
  onDestroy(() => host.detach(content));

  export function setStatus(text: string, ok = false) {
    if (host.shows(content)) host.setStatus(text, ok);
    else if (text) console.warn('[mission] status of a panel no longer shown:', text);
  }
  export function confirm(opts: DialogOptions): Promise<string | null> {
    return host.shows(content) ? host.saveUi.confirm(opts) : Promise.resolve(null);
  }
  export const saveUi: SaveUi = {
    confirm,
    askName: (defaultName) => host.shows(content) ? host.saveUi.askName(defaultName) : Promise.resolve(null),
  };
</script>
