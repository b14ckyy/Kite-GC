<!--
  SPDX-License-Identifier: GPL-3.0-or-later
  Copyright (C) 2026 Marc Hoffmann (b14ckyy)
-->

<script lang="ts" module>
  import type { Vehicle, VehicleResolution } from '$lib/stores/flightlogTypes';

  export interface EndFlightStats {
    durationSec: number | null;
    maxAltM: number | null;
    maxSpeedMs: number | null;
    maxDistM: number | null;
    totalDistM: number | null;
    batteryUsedMah: number | null;
    locationName?: string | null;
  }
  export interface EndFlightResult {
    batterySerial: string;
    notes: string;
    linkMission: boolean;
    discard?: boolean;
    /** The library vehicle the user left selected (null = none) — only with an `identity`. */
    vehicle?: Vehicle | null;
    /** How the flight's identity resolved when the dialog opened (null: not resolved). */
    resolution?: VehicleResolution | null;
  }
  /** The identity the flight is stored with (craft name, FC hardware id). */
  export interface EndFlightIdentity { craftName: string; fcUid: string | null; }
  export interface EndFlightOptions {
    stats: EndFlightStats;
    /** Recorded to the DB → show the editable battery/notes/mission section. */
    recorded: boolean;
    /** The loaded mission is NOT FC-synced → offer to link it (confirmation). FC-synced
     *  missions are linked automatically by the caller and need no prompt. */
    missionConfirm?: boolean;
    /** Recorded flight's identity → show its resolved library vehicle with a picker. */
    identity?: EndFlightIdentity;
  }
</script>

<script lang="ts">
  import Toggle from '$lib/components/panel/Toggle.svelte';
  import Dialog from '$lib/components/panel/Dialog.svelte';
  import { t } from 'svelte-i18n';
  import { get } from 'svelte/store';
  import type { InterfaceSettings } from '$lib/stores/settings';
  import { settings } from '$lib/stores/settings';
  import { convertAltitude, convertSpeed, convertDistance, formatConverted } from '$lib/utils/units';
  import { formatDurationSec, batteryDbList, vehicleDbList, vehicleDbResolve } from '$lib/stores/flightlog';
  import { normalizeSerial, normalizeSerialInput, serialTokens, normalizeSerialList } from '$lib/stores/batteryManager';
  import type { BatteryPack } from '$lib/stores/flightlogTypes';
  import { vehiclePickLabel } from '$lib/controllers/vehicleLinkController';
  import { hardwareUid } from '$lib/helpers/fcUid';

  let { interfaceSettings }: { interfaceSettings: InterfaceSettings } = $props();

  let open = $state(false);
  let stats = $state<EndFlightStats | null>(null);
  let recorded = $state(false);
  let missionConfirm = $state(false);
  let serial = $state('');
  let notes = $state('');
  let linkMission = $state(false);
  let confirmingDiscard = $state(false);
  let confirmingArchived = $state(false);
  let resolver: ((v: EndFlightResult | null) => void) | null = null;

  // Library vehicle of the flight: resolved from its identity (FC id first, craft name as fallback),
  // correctable with the picker; applied to the committed flight by the caller.
  let identity = $state<EndFlightIdentity | null>(null);
  let vehicles = $state<Vehicle[]>([]);
  let resolution = $state<VehicleResolution | null>(null);
  let vehicleId = $state<number | null>(null);
  const vehicleOptions = $derived([...vehicles].sort((a, b) => a.name.localeCompare(b.name, undefined, { numeric: true })));
  const chosenVehicle = $derived(vehicles.find((v) => v.id === vehicleId) ?? null);
  // Shown under the picker: how the pick relates to the flight's identity.
  const vehicleHint = $derived.by((): string => {
    if (!identity || !resolution) return '';
    const resolvedId = resolution.vehicle?.id ?? null;
    if (vehicleId == null) {
      if (resolvedId != null) return '';
      // Only a flight with a craft name or an FC id gets the "create a vehicle" offer after saving.
      const identified = identity.craftName.trim() !== '' || hardwareUid(identity.fcUid) != null;
      return identified ? $t('endFlight.vehicleUnmatched') : $t('endFlight.vehicleUnmatchedNoId');
    }
    if (vehicleId === resolvedId) {
      if (resolution?.uid_conflict) return $t('endFlight.vehicleConflictHint');
      return resolution?.matched_by === 'uid' ? $t('endFlight.vehicleMatchedUid') : $t('endFlight.vehicleMatchedCraft');
    }
    return '';
  });


  let vehicleLoadSeq = 0;
  async function loadVehicle(ident: EndFlightIdentity, seq: number) {
    const dbPath = get(settings).flightLogDbPath;
    try {
      const [list, res] = await Promise.all([
        vehicleDbList(dbPath),
        vehicleDbResolve(ident.fcUid, ident.craftName, dbPath),
      ]);
      if (seq !== vehicleLoadSeq) return; // another flight's dialog meanwhile
      vehicles = list;
      resolution = res;
      vehicleId = res.vehicle?.id ?? null;
    } catch (e) {
      console.warn('[end-flight] vehicle lookup failed', e);
    }
  }

  // Battery serial combobox: filter text + a dropdown of existing packs. The typed value is what's
  // saved; if it matches no pack the caller offers to create one (see +page onRecordingEnded).
  let batteries = $state<BatteryPack[]>([]);
  let listOpen = $state(false);

  // The list sits in the dialog's scroll field, which clips it: it opens toward the side with more room,
  // capped to that room. Rects are in screen px, the layer is scaled by a transform: hence `k`.
  let comboEl = $state<HTMLDivElement | null>(null);
  let listUp = $state(false);
  let listMax = $state(120);
  $effect(() => {
    if (!listOpen || filteredBatteries.length === 0 || !comboEl) return;
    let field = comboEl.parentElement;
    while (field && !/auto|scroll/.test(getComputedStyle(field).overflowY)) field = field.parentElement;
    if (!field) return;
    const f = field.getBoundingClientRect();
    const c = comboEl.getBoundingClientRect();
    const k = f.height > 0 ? field.offsetHeight / f.height : 1;
    // 16: list margin, padding and border plus the field's border, with a little slack.
    const below = (f.bottom - c.bottom) * k - 16;
    const above = (c.top - f.top) * k - 16;
    const need = Math.min(120, comboEl.querySelector('ul')?.scrollHeight ?? 120);
    const up = below < need && above > below;
    listUp = up;
    listMax = Math.max(28, Math.min(120, up ? above : below));
  });

  // `serial` is a comma-separated list (one flight may link several packs). It's kept input-normalized
  // (upper alnum + the separators) live. The picker operates on the *active* (last) token being typed;
  // the tokens before it are already committed.
  const isArchived = (b: BatteryPack) => b.status === 'retired' || b.status === 'damaged';
  const activeToken = $derived(normalizeSerial(serial.split(',').pop() ?? '')); // segment being typed
  const committedTokens = $derived(serialTokens(serial.split(',').slice(0, -1).join(','))); // already added
  const selectedTokens = $derived(serialTokens(serial)); // all tokens (for archived check)
  const filteredBatteries = $derived.by(() => {
    const q = activeToken.toLowerCase();
    // Hide retired/damaged packs and ones already added to this flight. (You can still link an archived
    // pack by typing its exact serial, with a confirmation, but it isn't offered as a normal choice.)
    const list = batteries.filter((b) => !isArchived(b) && !committedTokens.includes(normalizeSerial(b.serial)));
    const matches = q
      ? list.filter((b) => b.serial.toLowerCase().includes(q) || (b.label ?? '').toLowerCase().includes(q))
      : list;
    return matches.slice(0, 8);
  });
  const serialIsNew = $derived(
    activeToken.length > 0 && !batteries.some((b) => normalizeSerial(b.serial) === activeToken),
  );
  // A retired/damaged pack among the selected tokens — link is allowed but must be confirmed
  // (could be an accidental serial reuse).
  const archivedMatch = $derived(
    selectedTokens.length
      ? (batteries.find((b) => selectedTokens.includes(normalizeSerial(b.serial)) && isArchived(b)) ?? null)
      : null,
  );

  // Pick a pack from the dropdown → complete the active token and leave a trailing ", " so the next
  // pack can be typed/picked straight away.
  function pickSerial(pickedSerial: string) {
    const prior = serialTokens(serial.split(',').slice(0, -1).join(','));
    prior.push(normalizeSerial(pickedSerial));
    serial = prior.join(', ') + ', ';
    listOpen = true;
  }
  // Re-arm the confirmation whenever the serial changes.
  $effect(() => {
    void serial;
    confirmingArchived = false;
  });

  function batteryMeta(b: BatteryPack): string {
    return [b.label, b.capacity_mah ? `${b.capacity_mah} mAh` : null, b.cell_count ? `${b.cell_count}S` : null]
      .filter(Boolean)
      .join(' · ');
  }

  async function loadBatteries() {
    try {
      batteries = await batteryDbList(get(settings).flightLogDbPath);
    } catch {
      batteries = [];
    }
  }

  // A `show()` while the dialog is open waits for it to settle instead of replacing its pending result
  // (§5e M3) — the page's flight-dialog queue normally keeps them apart already.
  const waiting: (() => void)[] = [];

  export function show(opts: EndFlightOptions): Promise<EndFlightResult | null> {
    if (open || resolver) {
      return new Promise((resolve) => { waiting.push(() => { void present(opts).then(resolve); }); });
    }
    return present(opts);
  }

  function present(opts: EndFlightOptions): Promise<EndFlightResult | null> {
    stats = opts.stats;
    recorded = opts.recorded;
    missionConfirm = opts.missionConfirm ?? false;
    serial = '';
    notes = '';
    linkMission = false; // unverified mission → opt-in
    confirmingDiscard = false;
    confirmingArchived = false;
    listOpen = false;
    batteries = [];
    identity = opts.recorded ? (opts.identity ?? null) : null;
    vehicles = [];
    resolution = null;
    vehicleId = null;
    if (opts.recorded) void loadBatteries();
    const seq = ++vehicleLoadSeq;
    if (identity) void loadVehicle(identity, seq);
    open = true;
    return new Promise((resolve) => { resolver = resolve; });
  }

  /** Force-close without a result (e.g. on re-arm — the flight is already saved). */
  export function close() { settle(null); }

  function settle(v: EndFlightResult | null) {
    if (!open) return;
    open = false;
    confirmingDiscard = false;
    confirmingArchived = false;
    if (resolver) { resolver(v); resolver = null; }
    waiting.shift()?.();
  }
  function save() {
    // Linking to a retired/damaged pack needs an explicit confirm (possible accidental serial reuse).
    if (archivedMatch && !confirmingArchived) { confirmingArchived = true; return; }
    settle({
      batterySerial: normalizeSerialList(serial),
      notes: notes.trim(),
      linkMission: missionConfirm && linkMission,
      vehicle: identity ? chosenVehicle : undefined,
      resolution: identity ? resolution : undefined,
    });
  }
  function confirmDiscard() { settle({ batterySerial: '', notes: '', linkMission: false, discard: true }); }

  let ui = $derived(interfaceSettings);
  function fmtAlt(m: number | null | undefined): string { return m == null ? '—' : formatConverted(convertAltitude(m, ui.altitudeUnit), 1); }
  function fmtSpeed(m: number | null | undefined): string { return m == null ? '—' : formatConverted(convertSpeed(m, ui.speedUnit), 1); }
  function fmtDist(m: number | null | undefined): string { return m == null ? '—' : formatConverted(convertDistance(m, ui.distanceUnit), m < 1000 ? 0 : 1); }
</script>

{#if open && stats}
  <!-- No onclose: neither Escape nor a stray click next to it may lose the just-recorded flight. -->
  <Dialog title={$t('endFlight.title')} width={510}>
    <div class="fc-info-grid">
      <span class="fc-label">{$t('logbook.duration')}</span><span class="fc-value">{formatDurationSec(stats.durationSec)}</span>
      <span class="fc-label">{$t('logbook.totalDistance')}</span><span class="fc-value">{fmtDist(stats.totalDistM)}</span>
      <span class="fc-label">{$t('logbook.maxAlt')}</span><span class="fc-value">{fmtAlt(stats.maxAltM)}</span>
      <span class="fc-label">{$t('logbook.maxSpeed')}</span><span class="fc-value">{fmtSpeed(stats.maxSpeedMs)}</span>
      <span class="fc-label">{$t('logbook.maxDistance')}</span><span class="fc-value">{fmtDist(stats.maxDistM)}</span>
      <span class="fc-label">{$t('logbook.batteryUsed')}</span><span class="fc-value">{stats.batteryUsedMah ?? '—'} mAh</span>
      {#if stats.locationName}
        <span class="fc-label">{$t('logbook.location')}</span><span class="fc-value">{stats.locationName}</span>
      {/if}
    </div>

    {#if recorded}
      <div class="ef-divider"></div>
      {#if identity}
        <label class="fld">
          <span class="fld-label">{$t('endFlight.vehicle')}</span>
          <select class="fld-input" bind:value={vehicleId}>
            <option value={null}>{$t('endFlight.vehicleNone')}</option>
            {#each vehicleOptions as v (v.id)}<option value={v.id}>{vehiclePickLabel(v)}</option>{/each}
          </select>
          {#if vehicleHint}<span class="vehicle-hint" class:vehicle-hint-warn={resolution?.uid_conflict && vehicleId === resolution?.vehicle?.id}>{vehicleHint}</span>{/if}
        </label>
      {/if}
      <label class="fld">
        <span class="fld-label">{$t('endFlight.battery')}</span>
        <div class="battery-combo" bind:this={comboEl}>
          <!-- svelte-ignore a11y_autofocus -->
          <input
            class="fld-input"
            type="text"
            placeholder={$t('endFlight.batteryHint')}
            value={serial}
            autofocus
            autocapitalize="characters"
            autocomplete="off"
            spellcheck="false"
            onfocus={() => (listOpen = true)}
            oninput={(e) => { serial = normalizeSerialInput(e.currentTarget.value); listOpen = true; }}
            onblur={() => setTimeout(() => (listOpen = false), 120)}
          />
          {#if listOpen && filteredBatteries.length > 0}
            <ul class="battery-dropdown" class:battery-dropdown-up={listUp} style:max-height={`${listMax}px`}>
              {#each filteredBatteries as b (b.id)}
                <li>
                  <button type="button" class="battery-opt" onmousedown={(e) => { e.preventDefault(); pickSerial(b.serial); }}>
                    <span class="bo-serial">{b.serial}</span>
                    {#if batteryMeta(b)}<span class="bo-meta">{batteryMeta(b)}</span>{/if}
                  </button>
                </li>
              {/each}
            </ul>
          {/if}
        </div>
        {#if serialIsNew}<span class="battery-new-hint">{$t('endFlight.batteryNewHint')}</span>{/if}
      </label>
      <label class="fld">
        <span class="fld-label">{$t('logbook.notes')}</span>
        <textarea class="fld-input fld-area" rows="2" bind:value={notes}></textarea>
      </label>
      {#if missionConfirm}
        <div class="ef-check">
          <Toggle bind:checked={linkMission} id="ef-link-mission" />
          <label for="ef-link-mission">{$t('endFlight.linkMission')}</label>
        </div>
      {/if}
    {:else}
      <div class="ef-note">{$t('endFlight.notRecordedHint')}</div>
    {/if}

    {#snippet buttons()}
      {#if !recorded}
        <button class="dialog-btn dialog-btn-primary" onclick={() => settle(null)}>{$t('endFlight.close')}</button>
      {:else if confirmingArchived && archivedMatch}
        <div class="ef-discard-warn">
          {$t('endFlight.batteryArchivedWarn', { values: { status: $t(`batteryMgr.statusVal.${archivedMatch.status}`) } })}
        </div>
        <button class="dialog-btn" onclick={() => (confirmingArchived = false)}>{$t('endFlight.cancel')}</button>
        <button class="dialog-btn dialog-btn-danger" onclick={save}>{$t('endFlight.batteryArchivedYes')}</button>
      {:else if confirmingDiscard}
        <div class="ef-discard-warn">{$t('endFlight.discardConfirm')}</div>
        <button class="dialog-btn" onclick={() => (confirmingDiscard = false)}>{$t('endFlight.cancel')}</button>
        <button class="dialog-btn dialog-btn-danger" onclick={confirmDiscard}>{$t('endFlight.discardConfirmYes')}</button>
      {:else}
        <button class="dialog-btn dialog-btn-danger" onclick={() => (confirmingDiscard = true)}>{$t('endFlight.discard')}</button>
        <span class="kdlg-spacer"></span>
        <button class="dialog-btn dialog-btn-primary" onclick={save}>{$t('endFlight.save')}</button>
      {/if}
    {/snippet}
  </Dialog>
{/if}

<style>
  .fc-info-grid { display: grid; grid-template-columns: auto minmax(0, 1fr); gap: 6px 14px; font-size: 13px; }
  .fc-label { color: #949494; }
  .fc-value { color: #e0e0e0; font-weight: 600; }

  .ef-divider { height: 1px; background: #3a3a3a; margin: 14px 0 12px; }
  .ef-note { font-size: 12px; color: #949494; margin: 12px 0 0; }

  .fld { display: block; margin-bottom: 12px; }
  .fld:last-child { margin-bottom: 0; }
  .fld-label { display: block; font-size: 11px; font-weight: 600; color: #949494; text-transform: uppercase; letter-spacing: 0.04em; margin-bottom: 4px; }
  .fld-input { box-sizing: border-box; width: 100%; height: 28px; padding: 0 8px; font-size: 12px; color: #e0e0e0; background: #434343; border: 1px solid #555; border-radius: 4px; font-family: 'Segoe UI', Tahoma, sans-serif; }
  .fld-input:focus { outline: none; border-color: #37a8db; }
  .fld-area { height: auto; padding: 5px 8px; resize: vertical; }

  .battery-combo { position: relative; }
  .battery-dropdown {
    position: absolute; top: 100%; left: 0; right: 0; z-index: 10;
    margin: 2px 0 0; padding: 4px; list-style: none;
    overflow-y: auto;
    background: #262626; border: 1px solid #444; border-radius: 4px;
    box-shadow: 0 6px 18px rgba(0, 0, 0, 0.5);
  }
  .battery-dropdown-up { top: auto; bottom: 100%; margin: 0 0 2px; }
  .battery-opt {
    display: flex; align-items: baseline; gap: 8px; width: 100%;
    padding: 5px 8px; border: none; border-radius: 3px; background: transparent;
    color: #e0e0e0; font-size: 12px; text-align: left; cursor: pointer;
  }
  .battery-opt:hover { background: rgba(55, 168, 219, 0.18); }
  .bo-serial { font-weight: 600; }
  .bo-meta { color: #949494; font-size: 11px; }
  .battery-new-hint { display: block; margin-top: 4px; font-size: 11px; color: #37a8db; }
  .vehicle-hint { display: block; margin-top: 4px; font-size: 11px; color: #949494; }
  .vehicle-hint-warn { color: #e0b050; }

  .ef-check { display: flex; align-items: center; gap: 10px; font-size: 12px; color: #e0e0e0; margin: 4px 0 2px; }
  .ef-check label { cursor: pointer; }

  .ef-discard-warn { font-size: 12px; color: #f0b0b0; background: rgba(212, 0, 0, 0.12); border: 1px solid rgba(212, 0, 0, 0.4); border-radius: 4px; padding: 8px 10px; flex: 1 0 100%; box-sizing: border-box; }

  .dialog-btn { height: 28px; padding: 0 14px; font-size: 12px; font-weight: 600; border-radius: 4px; border: 1px solid #555; background: #434343; color: #e0e0e0; cursor: pointer; transition: background 0.15s; }
  .dialog-btn:hover { background: #505050; }
  .dialog-btn-primary { background: #1a6b94; border-color: #2590c8; color: #fff; }
  .dialog-btn-primary:hover { background: #237fae; }
  .dialog-btn-danger { background: #5a1414; border-color: #d40000; color: #f3c5c5; }
  .dialog-btn-danger:hover { background: #7a1a1a; }
</style>
