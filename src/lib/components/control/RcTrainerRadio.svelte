<!-- SPDX-License-Identifier: GPL-3.0-or-later -->
<!-- Copyright (C) 2026 Marc Hoffmann (b14ckyy) -->
<!-- The FrSky radios remembered as Bluetooth trainer inputs of RC control: add, status, remove. -->
<script lang="ts">
  import { invoke } from '@tauri-apps/api/core';
  import { t } from 'svelte-i18n';
  import { settings } from '$lib/stores/settings';
  import type { BleDeviceInfo } from '$lib/stores/connection';
  import { trainerStatus, trainerForeign, rememberTrainer, forgetTrainer } from '$lib/stores/trainer';
  import Button, { iconSvg } from '$lib/components/panel/Button.svelte';

  let { disabled = false }: { disabled?: boolean } = $props();

  let found = $state<BleDeviceInfo[]>([]);
  let scanning = $state(false);
  let scanned = $state(false);
  let error = $state('');

  const radios = $derived($settings.rcControl.trainerRadios ?? []);
  const candidates = $derived(found.filter((d) => !radios.some((r) => r.id === d.id)));
  const LINK_STATES = ['connecting', 'waiting', 'streaming', 'stalled'];

  /** State key of one radio's row: its link state, "foreign" after telemetry, else searching. */
  function stateOf(id: string): string {
    const s = $trainerStatus;
    if (s && s.device_id === id && LINK_STATES.includes(s.state)) return s.state;
    return $trainerForeign.includes(id) ? 'foreign' : 'searching';
  }

  async function scan() {
    scanning = true;
    error = '';
    try {
      found = await invoke<BleDeviceInfo[]>('scan_ble_devices');
      scanned = true;
    } catch (e) {
      error = String(e);
    } finally {
      scanning = false;
    }
  }
</script>

<div class="trainer">
  <div class="head">{$t('rc.trainer.title')}</div>
  {#if radios.length}
    <div class="list">
      {#each radios as radio (radio.id)}
        {@const key = stateOf(radio.id)}
        <div class="row">
          <span class="name">{radio.name}</span>
          <span class="state state-{key}">
            {$t(`rc.trainer.state.${key}`, { values: { count: $trainerStatus?.channels.length ?? 0 } })}
          </span>
          <Button variant="danger" icon="delete" onclick={() => forgetTrainer(radio.id)} {disabled} title={$t('rc.trainer.remove')} />
        </div>
      {/each}
    </div>
  {:else}
    <div class="hint">{$t('rc.trainer.hint')}</div>
  {/if}
  <div class="line">
    <Button icon="refresh" onclick={scan} disabled={scanning || disabled}>
      {scanning ? $t('rc.trainer.scanning') : $t('rc.trainer.scan')}
    </Button>
    {#if error}<span class="state state-stalled">{error}</span>{/if}
    {#if scanned && !scanning && candidates.length === 0}<span class="state">{$t('rc.trainer.none')}</span>{/if}
  </div>
  {#if candidates.length}
    <div class="list">
      {#each candidates as dev (dev.id)}
        <button class="row dev" onclick={() => rememberTrainer({ id: dev.id, name: dev.name.trim() })} {disabled}>
          <span class="name">{dev.name}</span>
          <span class="state">{dev.rssi ?? '—'} dBm</span>
          <span class="add" aria-hidden="true">{@html iconSvg('add')}</span>
        </button>
      {/each}
    </div>
  {/if}
</div>

<style>
  .trainer {
    width: 100%;
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin-top: 2px;
    padding: 8px;
    border: 1px solid #444;
    border-radius: 4px;
    background: rgba(255, 255, 255, 0.03);
    font-size: 12px;
  }
  .head { color: #949494; font-size: 11px; font-weight: 600; }
  .hint { color: #949494; font-size: 11px; }
  .line { display: flex; align-items: center; gap: 8px; }
  .list {
    display: flex;
    flex-direction: column;
    border: 1px solid #272727;
    border-radius: 4px;
    background: #262626;
  }
  .row {
    display: flex;
    align-items: center;
    gap: 8px;
    min-height: 36px;
    padding: 4px 4px 4px 10px;
    border-bottom: 1px solid #272727;
  }
  .row:last-child { border-bottom: none; }
  .name { color: #e0e0e0; font-weight: 600; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .state { color: #949494; font-size: 11px; flex: 1; min-width: 0; }
  .state-streaming { color: #59aa29; }
  .state-stalled, .state-foreign { color: #f5a623; }
  .dev {
    width: 100%;
    padding-right: 10px;
    background: none;
    border: none;
    border-bottom: 1px solid #272727;
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  .dev:last-child { border-bottom: none; }
  .dev:hover:not(:disabled) { background: rgba(55, 168, 219, 0.12); }
  .dev:disabled { opacity: 0.6; cursor: default; }
  .add { display: inline-flex; color: #949494; }
  .add :global(svg) { width: 14px; height: 14px; display: block; }
  .dev:hover:not(:disabled) .add { color: #37a8db; }
</style>
