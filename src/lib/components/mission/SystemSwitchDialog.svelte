<!--
  SPDX-License-Identifier: GPL-3.0-or-later
  Copyright (C) 2026 Marc Hoffmann (b14ckyy)
-->

<!-- Asks what happens to the planner's mission when the autopilot system changes. Mounted at page level:
     a connect to another system has to ask with every panel closed. -->
<script lang="ts">
  import { get } from 'svelte/store';
  import { t } from 'svelte-i18n';
  import {
    pendingSystemSwitch, confirmSystemSwitch, cancelSystemSwitch, type AutopilotSystem,
  } from '$lib/stores/autopilotContext';
  import { connection } from '$lib/stores/connection';
  import { disconnectFC } from '$lib/controllers/connectionController';
  import { modalLayer } from '$lib/actions/modalLayer';

  function systemLabel(system: AutopilotSystem): string {
    if (system === 'ardupilot') return 'ArduPilot';
    if (system === 'px4') return 'PX4';
    return 'INAV';
  }

  async function handleCancelSwitch() {
    const req = get(pendingSystemSwitch);
    cancelSystemSwitch();
    if (req?.trigger === 'connection') await disconnectFC(get(connection).baudRate);
  }
</script>

{#if $pendingSystemSwitch}
  {@const req = $pendingSystemSwitch}
  <div class="switch-overlay" use:modalLayer>
    <div class="switch-dialog">
      <div class="switch-title">{$t('mission.systemSwitchTitle')}</div>
      {#if req.trigger === 'connection'}
        <p class="switch-body">
          {$t('mission.systemSwitchConnectBody', { values: { from: systemLabel(req.from), to: systemLabel(req.to) } })}
        </p>
        <div class="switch-actions">
          <button class="btn-switch-keep" onclick={() => confirmSystemSwitch('keep')}>{$t('mission.switchKeep')}</button>
          <button class="btn-switch-confirm" onclick={() => confirmSystemSwitch('clear')}>{$t('mission.switchClear')}</button>
          <button class="btn-switch-cancel" onclick={handleCancelSwitch}>{$t('mission.systemSwitchDisconnect')}</button>
        </div>
      {:else}
        <p class="switch-body">
          {$t('mission.systemSwitchChooseBody', { values: { from: systemLabel(req.from), to: systemLabel(req.to) } })}
        </p>
        <!-- No conversion between mission types here: an offline switch is Keep / Clear / Cancel. -->
        <div class="switch-actions">
          <button class="btn-switch-keep" onclick={() => confirmSystemSwitch('keep')}>{$t('mission.switchKeep')}</button>
          <button class="btn-switch-confirm" onclick={() => confirmSystemSwitch('clear')}>{$t('mission.switchClear')}</button>
          <button class="btn-switch-cancel" onclick={handleCancelSwitch}>{$t('mission.systemSwitchCancel')}</button>
        </div>
      {/if}
    </div>
  </div>
{/if}

<style>
  .switch-overlay {
    position: fixed;
    inset: 0;
    background: rgba(0, 0, 0, 0.6);
    display: flex;
    align-items: center;
    justify-content: center;
    z-index: 1000;
  }
  .switch-dialog {
    background: #2e2e2e;
    border: 1px solid #37a8db;
    border-radius: 6px;
    padding: 16px;
    max-width: 314px;
    width: 90%;
  }
  .switch-title { font-size: 14px; font-weight: bold; color: #37a8db; margin-bottom: 8px; }
  .switch-body { font-size: 12px; color: #ccc; margin: 0 0 12px; line-height: 1.5; }
  .switch-actions { display: flex; flex-direction: column; gap: 6px; }
  .btn-switch-confirm { width: 100%; padding: 7px; background: #c0392b; border: none; border-radius: 4px; color: #fff; font-size: 13px; font-weight: 600; cursor: pointer; }
  .btn-switch-confirm:hover { background: #e74c3c; }
  .btn-switch-keep { width: 100%; padding: 7px; background: #2a3a2a; border: 1px solid #4caf50; border-radius: 4px; color: #81c784; font-size: 13px; cursor: pointer; }
  .btn-switch-keep:hover { background: #4caf50; color: #fff; }
  .btn-switch-cancel { width: 100%; padding: 7px; background: #333; border: 1px solid #555; border-radius: 4px; color: #ccc; font-size: 13px; cursor: pointer; }
  .btn-switch-cancel:hover { background: #444; }
</style>
