<!--
  SPDX-License-Identifier: GPL-3.0-or-later
  Copyright (C) 2026 Marc Hoffmann (b14ckyy)
-->

<!-- ConnectionControls — protocol / transport / device selection + Connect, one markup for the desktop Toolbar
     (inline or on its second row) and the phone's Connection popout (`stacked`, PHONE_UI.md D1). All selections
     are bindables owned by +page. -->
<script lang="ts">
  import { t } from 'svelte-i18n';
  import Button from '$lib/components/panel/Button.svelte';
  import SegmentedToggle from '$lib/components/panel/SegmentedToggle.svelte';
  import ConnectionStatusBox from '$lib/components/ConnectionStatusBox.svelte';
  import ConnectProgress from '$lib/components/ConnectProgress.svelte';
  import ConnectionHistory from '$lib/components/ConnectionHistory.svelte';
  import type { NetHistoryEntry } from '$lib/helpers/netHistory';
  import { hasSerialPorts } from '$lib/platform';
  import { settings } from '$lib/stores/settings';
  import { defaultNetPort } from '$lib/stores/connection';
  import { serialPortClaims, claimOf, ownerLabel } from '$lib/helpers/radarPorts';
  import type { PortInfo, BleDeviceInfo, TransportType, ProtocolType } from '$lib/stores/connection';
  import type { TelemetryData } from '$lib/stores/telemetry';

  let {
    telem,
    ports,
    bleDeviceList = [],
    isBleScanning = false,
    connStatus,
    isConnecting,
    selectedTransport = $bindable(),
    selectedProtocol = $bindable(),
    selectedPort = $bindable(),
    selectedBaud = $bindable(),
    tcpHost = $bindable(),
    tcpPort = $bindable(),
    portIsAuto = $bindable(true),
    selectedBleDevice = $bindable(),
    baudRates,
    onConnect,
    onRescanBle,
    stacked = false,
  }: {
    telem: TelemetryData;
    ports: PortInfo[];
    bleDeviceList?: BleDeviceInfo[];
    isBleScanning?: boolean;
    connStatus: string;
    isConnecting: boolean;
    selectedTransport: TransportType;
    selectedProtocol: ProtocolType;
    selectedPort: string;
    selectedBaud: number;
    tcpHost: string;
    tcpPort: number;
    /** False once the pilot has typed a port: Kite then stops moving it with the selection. Lives in
     *  +page so both instances of these controls (toolbar and phone popout) share one answer. */
    portIsAuto?: boolean;
    selectedBleDevice: string;
    baudRates: number[];
    onConnect: () => void;
    /** Trigger a fresh bounded BLE scan window — called when the device dropdown is opened. */
    onRescanBle?: () => void;
    /** Two rows (phone popout, link manager) instead of one inline run; the caller shows the connect progress. */
    stacked?: boolean;
  } = $props();

  // ── Bluetooth SPP port custom names ────────────────────────────────
  // Outgoing BT SPP ports (tagged `bluetooth-spp` by the backend) get no useful OS descriptor, so the
  // user can rename them; the name is stored per COM path in settings and appended to "COMx".
  function portLabel(p: PortInfo): string {
    // The backend labels a built-in UART with its bare path; the translated description is added here.
    if (p.port_type === 'internal-uart') return `${p.path} — ${$t('connection.internalUart')}`;
    if (p.port_type !== 'bluetooth-spp') return p.label;
    const name = $settings.btPortNames[p.path];
    return name ? `${p.path} — ${name}` : `${p.path} — ${$t('connection.bluetooth')}`;
  }
  const selectedIsBtSpp = $derived(
    ports.some((p) => p.path === selectedPort && p.port_type === 'bluetooth-spp'),
  );

  // ── Serial ports held by a running radar source ────────────────────
  // Shown disabled with the source's name. A claimed port that is already selected stays selected with
  // the note — never changed behind the pilot's back.
  const radarClaims = $derived(serialPortClaims($settings.radar, { activeOnly: true }));
  function radarClaimNote(path: string): string | null {
    const owner = claimOf(radarClaims, path);
    return owner ? $t('connection.portUsedByRadar', { values: { who: ownerLabel(owner, $t) } }) : null;
  }

  let editingBt = $state(false);
  let btNameDraft = $state('');

  function openBtEdit() {
    btNameDraft = $settings.btPortNames[selectedPort] ?? '';
    editingBt = true;
  }
  function saveBtName() {
    const name = btNameDraft.trim();
    settings.update((s) => {
      const map = { ...s.btPortNames };
      if (name) map[selectedPort] = name;
      else delete map[selectedPort];
      return { ...s, btPortNames: map };
    });
    editingBt = false;
  }
  // Close the editor when the selection changes (or leaves BT SPP / serial).
  $effect(() => {
    void selectedPort;
    void selectedTransport;
    editingBt = false;
  });

  // ── Network port defaults ── the standard port depends on protocol AND transport (`defaultNetPort`). Whether
  // the port may be moved is tracked in `portIsAuto`, not guessed from the number: 5760 is ArduPilot SITL's port
  // and a deliberate choice for an MSP bridge alike.
  /** Hand the port back to Kite when the typed value is the standard one for the current selection — the way
   *  back to auto, also for an older profile stored on a transport-only default. */
  function notePortEdit(typed: number) {
    portIsAuto = typed === defaultNetPort(selectedProtocol, selectedTransport);
  }

  /** Move the port to the default for the current selection, unless the pilot typed one. */
  function redefaultPort() {
    if (!portIsAuto) return;
    const next = defaultNetPort(selectedProtocol, selectedTransport);
    if (next) tcpPort = next;
  }

  let hostEl = $state<HTMLInputElement>();
  let portEl = $state<HTMLInputElement>();

  /** A picked port is the pilot's even when it is a standard one: the same address serves another protocol next. */
  function pickRecent(e: NetHistoryEntry) {
    tcpHost = e.host;
    tcpPort = e.port;
    portIsAuto = false;
  }
</script>

<!-- Protocol selector + transport type + recent network links (row 1 when stacked). -->
{#snippet protocolAndTransport()}
  <!-- The passive "Telemetry" mode is listen-only (auto-detect). -->
  <SegmentedToggle
    options={[{ value: 'msp', label: 'MSP' }, { value: 'mavlink', label: 'MAVLink' }, { value: 'telemetry', label: 'Telemetry' }]}
    value={selectedProtocol}
    onchange={(v) => { selectedProtocol = v as ProtocolType; redefaultPort(); }}
  />

  <!-- Both selectors re-default the network port: a port the pilot typed is left alone. -->
  <select class="tb-select transport-select" bind:value={selectedTransport}
    onchange={redefaultPort}
  >
    <!-- Serial is a capability, not a form factor: desktop and Android (USB host / OTG) have
         it, iOS does not. BLE and TCP/UDP exist everywhere. -->
    {#if hasSerialPorts}
      <option value="serial">Serial</option>
    {/if}
    <option value="tcp">TCP</option>
    <option value="udp">UDP</option>
    <option value="ble">BLE</option>
  </select>
  {#if selectedTransport === 'tcp' || selectedTransport === 'udp'}
    <ConnectionHistory
      transport={selectedTransport}
      {hostEl}
      {portEl}
      {stacked}
      disabled={isConnecting}
      onPick={pickRecent}
    />
  {/if}
{/snippet}

<!-- The transport-specific selection (row 2 when stacked). -->
{#snippet selection()}
  {#if selectedTransport === 'serial'}
    <select class="tb-select port-select" bind:value={selectedPort}>
      {#if ports.length === 0}
        <option value="">{$t('connection.noPortsFound')}</option>
      {:else}
        {#each ports as port}
          {@const radarNote = radarClaimNote(port.path)}
          <option value={port.path} disabled={!!radarNote && port.path !== selectedPort}>{portLabel(port)}{radarNote ? ` (${radarNote})` : ''}</option>
        {/each}
      {/if}
    </select>
    {#if selectedIsBtSpp}
      {#if editingBt}
        <input
          class="tb-input bt-name-input"
          type="text"
          bind:value={btNameDraft}
          placeholder={$t('connection.btNamePlaceholder')}
          onkeydown={(e) => {
            if (e.key === 'Enter') saveBtName();
            else if (e.key === 'Escape') (editingBt = false);
          }}
        />
        <button class="bt-edit" onclick={saveBtName} title={$t('connection.btNameSave')}>✓</button>
        <button class="bt-edit" onclick={() => (editingBt = false)} title={$t('connection.btNameCancel')}>✕</button>
      {:else}
        <button class="bt-edit" onclick={openBtEdit} title={$t('connection.renameBtPort')}>✎</button>
      {/if}
    {/if}
    <select class="tb-select baud-select" bind:value={selectedBaud}>
      {#each baudRates as baud}
        <option value={baud}>{baud}</option>
      {/each}
    </select>
  {:else if selectedTransport === 'tcp' || selectedTransport === 'udp'}
    <!-- Blank = this machine (the connect paths send 127.0.0.1): a hint, not pre-filled text, which
         would have to be deleted first on a touch screen. -->
    <input
      bind:this={hostEl}
      class="tb-input host-input"
      type="text"
      bind:value={tcpHost}
      placeholder={$t('connection.hostPlaceholder')}
    />
    <!-- Typing here makes the port the pilot's and the selectors stop moving it, unless what was
         typed is the standard port for the current selection, which hands it back to Kite. -->
    <input
      bind:this={portEl}
      class="tb-input port-input"
      type="number"
      bind:value={tcpPort}
      oninput={(e) => notePortEdit(Number((e.currentTarget as HTMLInputElement).value))}
      placeholder={$t('connection.portPlaceholder')}
      min="1"
      max="65535"
    />
  {:else if selectedTransport === 'ble'}
    <select class="tb-select ble-select" bind:value={selectedBleDevice}
      onmousedown={() => onRescanBle?.()} onfocus={() => onRescanBle?.()}>
      {#if bleDeviceList.length === 0}
        <option value="">{isBleScanning ? $t('connection.bleScanning') : $t('connection.noBleDevices')}</option>
      {:else}
        {#each bleDeviceList as device}
          <option value={device.id}>
            {device.name} ({device.profile}{device.rssi != null ? `, ${device.rssi} dBm` : ''})
          </option>
        {/each}
      {/if}
    </select>
  {/if}
{/snippet}

{#snippet connectButton()}
  {#if !isConnecting && connStatus === "connected"}
    <ConnectionStatusBox {telem} />
  {/if}
  <!-- One element across the three states: the title bar's progress frame hangs below it. -->
  <span class="cc-btn">
    {#if isConnecting}
      <Button variant="warning" disabled>{$t('connection.connecting')}</Button>
    {:else if connStatus === "connected"}
      <Button variant="danger" onclick={onConnect}>{$t('connection.disconnect')}</Button>
    {:else}
      <Button variant="data" onclick={onConnect}>{$t('connection.connect')}</Button>
    {/if}
    <!-- The phone popout shows its own inline; the stacked fleet form shows none. -->
    {#if !stacked}<ConnectProgress floating />{/if}
  </span>
{/snippet}

{#if stacked}
  <div class="cc-stacked">
    {#if connStatus !== "connected"}
      <div class="cc-row">{@render protocolAndTransport()}</div>
    {/if}
    <div class="cc-row">
      {#if connStatus !== "connected"}{@render selection()}{/if}
      {@render connectButton()}
    </div>
  </div>
{:else}
  <!-- Inline: `display: contents`, so the controls lay out as direct flex children of the caller's
       row (the Toolbar measures and wraps them itself). -->
  <div class="cc-inline">
    {#if connStatus !== "connected"}
      {@render protocolAndTransport()}
      {@render selection()}
    {/if}
    {@render connectButton()}
  </div>
{/if}

<style>
  .cc-inline {
    display: contents;
  }

  /* Positioned: the recent-links list hangs below the whole stacked form. */
  .cc-stacked {
    position: relative;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .cc-row {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }

  .cc-btn {
    position: relative;
    display: flex;
  }

  /* Unified toolbar form controls — match the control-library height (28px), so selects, inputs,
     the SegmentedToggle and the <Button> all align on one line (see docs/active/PANEL_FRAMEWORK.md). */
  .tb-select,
  .tb-input {
    height: 28px;
    box-sizing: border-box;
    padding: 0 8px;
    background: #434343;
    border: 1px solid #555;
    border-radius: 4px;
    color: #e0e0e0;
    font-size: 12px;
  }

  /* Fixed widths + ellipsis so long device names never stretch the bar. */
  .transport-select { width: 90px; }
  .baud-select { width: 92px; }
  .port-select {
    width: 180px;
    text-overflow: ellipsis;
  }
  .ble-select {
    width: 220px;
    text-overflow: ellipsis;
  }
  .host-input { width: 150px; }
  .port-input { width: 72px; }
  .bt-name-input { width: 130px; }

  /* Small square icon button for the Bluetooth-port rename (✎ / ✓ / ✕). */
  .bt-edit {
    height: 28px;
    width: 28px;
    box-sizing: border-box;
    padding: 0;
    background: #434343;
    border: 1px solid #555;
    border-radius: 4px;
    color: #cfcfcf;
    font-size: 13px;
    cursor: pointer;
    transition: background-color 0.2s, color 0.2s, border-color 0.2s;
  }
  .bt-edit:hover {
    background: rgba(55, 168, 219, 0.18);
    color: #37a8db;
    border-color: #37a8db;
  }

  /* Drop the native number spinner — the up/down arrows are clutter in the toolbar. */
  .port-input {
    appearance: textfield;
    -moz-appearance: textfield;
  }
  .port-input::-webkit-inner-spin-button,
  .port-input::-webkit-outer-spin-button {
    -webkit-appearance: none;
    margin: 0;
  }

  .tb-input::placeholder {
    color: #777;
  }
</style>
