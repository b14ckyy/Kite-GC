<!--
  SPDX-License-Identifier: GPL-3.0-or-later
  Copyright (C) 2026 Marc Hoffmann (b14ckyy)
-->

<script lang="ts">
  import { t } from 'svelte-i18n';
  import { invoke } from '@tauri-apps/api/core';
  import { convertAltitude, convertDistance, convertSpeed, convertTemperature, formatConverted } from '$lib/utils/units';
  import { formatDurationSec, formatFlightDateTime, flightTzLabel, flightDataSizes, type FlightDataSize, flightVideos, type FlightVideo, missionDbForFlight, flightLoggedWpCount, flightLinkMission, flightUnlinkMission, missionDbSave, missionDbFindByHash, missionDbGeocode, flightSetBatterySerial, batteryDbFindBySerial, batteryDbList, vehicleDbList, flightSetVehicle, getFlight } from '$lib/stores/flightlog';
  import type { Flight, LibraryMission, BatteryPack, Vehicle } from '$lib/stores/flightlogTypes';
  import type { InterfaceSettings } from '$lib/stores/settings';
  import { mission, missionFlags, loadedMissionId, markMissionSynced, filledMissionCount } from '$lib/stores/mission';
  import { arduMission, arduLoadedMissionId } from '$lib/stores/missionArdupilot';
  import { autopilotSystem } from '$lib/stores/autopilotContext';
  import { batteryManagerOpen, batteryManagerSelectedId, normalizeSerial, normalizeSerialInput, normalizeSerialList, serialTokens } from '$lib/stores/batteryManager';
  import { vehicleManagerOpen, vehicleManagerSelectedId, vehicleManagerCreatePrefill, normalizeCraftName, vehicleLibraryChanged } from '$lib/stores/vehicleManager';
  import FcUidChip from '../FcUidChip.svelte';
  import { vehiclePickLabel } from '$lib/controllers/vehicleLinkController';
  import { requestOpenMissionId } from '$lib/stores/missionManager';
  import { replayWpTotal } from '$lib/stores/navStatus';
  import { buildMissionInput } from '$lib/helpers/missionLibrary';
  import { buildArduMissionInput } from '$lib/helpers/missionLibraryArdu';
  import { compassPointKey } from '$lib/helpers/compassPoint';
  import { get } from 'svelte/store';
  import { videoState } from '$lib/stores/video';
  import { revealItemInDir } from '@tauri-apps/plugin-opener';
  import { isMobile } from '$lib/platform';
  import { locale } from 'svelte-i18n';
  import WeatherEditor from './WeatherEditor.svelte';
  import { weatherTempDisplayFromC, weatherWindDisplayFromMs, canonicalWeatherDescription } from '$lib/helpers/weather';
  import Button, { iconSvg } from '$lib/components/panel/Button.svelte';

  let {
    flight,
    trackCount,
    minimized = false,
    interfaceSettings,
    notes = $bindable(),
    weatherEditing = $bindable(),
    weatherTempC = $bindable(),
    weatherWindMs = $bindable(),
    weatherWindDir = $bindable(),
    weatherDesc = $bindable(),
    onSaveNotes,
    onSaveWeather,
    onSaveCraftName,
    onSavePlatformType,
    onSavePilot,
    onDeleteFlight,
    onExportTrack,
    blackboxFile = null,
    onDeleteBlackbox,
    dbPath,
    readOnly = false,
    onImportOpenedFlight = undefined,
    onDismissOpenedFlight = undefined,
  }: {
    flight: Flight;
    trackCount: number;
    minimized?: boolean;
    interfaceSettings: InterfaceSettings;
    notes: string;
    weatherEditing: boolean;
    weatherTempC: string;
    weatherWindMs: string;
    weatherWindDir: string;
    weatherDesc: string;
    onSaveNotes: () => void;
    onSaveWeather: () => void;
    onSaveCraftName: (name: string) => void;
    onSavePlatformType: (platformType: number) => void;
    onSavePilot: (pilotName: string, pilotId: string) => void;
    onDeleteFlight: () => void;
    onExportTrack: () => void;
    /** Stored original blackbox file (filename + size) for an inline delete button next to the
     *  Source line, or null when none is stored. */
    blackboxFile?: { filename: string; size_bytes: number } | null;
    onDeleteBlackbox?: () => void;
    /** Flight DB directory every lookup/link runs against (main DB, or the scratch dir of a log
     *  opened without import — Dev-Docs active/OPEN_LOG_WITHOUT_IMPORT.md). */
    dbPath: string;
    /** Opened-file mode: everything displays, nothing edits/links/deletes. */
    readOnly?: boolean;
    /** Opened-file mode actions on this one flight (shown instead of Save/Delete). */
    onImportOpenedFlight?: () => void;
    onDismissOpenedFlight?: () => void;
  } = $props();

  // Edit affordances exist only in the full (non-minimized) card and never in read-only mode.
  const editable = $derived(!minimized && !readOnly);

  /** Human-readable file size for the raw-log size badge. */
  function formatBytes(bytes: number): string {
    if (bytes < 1024) return `${bytes} B`;
    if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(0)} KB`;
    return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
  }

  // What the flight's rows take in the database; a linked pair shows both parts.
  let dataSizes = $state<FlightDataSize[]>([]);
  let videos = $state<FlightVideo[]>([]);
  // By id: saving notes or weather hands in a new flight object for the same flight.
  const flightId = $derived(flight.id);
  $effect(() => {
    const id = flightId;
    dataSizes = [];
    videos = [];
    if (minimized) return;
    void flightDataSizes(id, dbPath)
      .then((sizes) => { if (flightId === id) dataSizes = sizes; })
      .catch(() => {});
    void flightVideos(id, dbPath, get(videoState).recordDir)
      .then((list) => { if (flightId === id) videos = list; })
      .catch(() => {});
  });

  // The second try opens the folder itself, for a desktop without a "reveal" service.
  function showVideoFolder() {
    const path = videos.find((v) => v.exists && v.path)?.path;
    if (!path) return;
    void revealItemInDir(path)
      .catch(() => invoke('system_open_folder', { path }))
      .catch((e) => console.warn('[logbook] folder not opened', e));
  }

  function videoInfo(v: FlightVideo): string {
    const parts: string[] = [];
    if (v.duration_ms != null) parts.push(formatDurationSec(Math.round(v.duration_ms / 1000)));
    if (v.width && v.height) parts.push(`${v.width}×${v.height}`);
    if (v.codec) parts.push(v.codec === 'hevc' ? 'H.265' : v.codec === 'h264' ? 'H.264' : v.codec);
    if (v.file_size != null) parts.push(formatBytes(v.file_size));
    return parts.join(' · ');
  }

  let craftNameEditing = $state(false);
  let craftNameDraft = $state('');

  // ── Linked vehicle (the flight's stored `vehicle_id`) ──────────────
  let vehicles = $state<Vehicle[]>([]);              // library, for the name + the picker
  let linkedVehicleId = $state<number | null>(null); // local copy of flight.vehicle_id (survives a change)
  let vehicleEditing = $state(false);
  let vehicleBusy = $state(false);
  const linkedVehicle = $derived(vehicles.find((v) => v.id === linkedVehicleId) ?? null);
  const vehicleOptions = $derived([...vehicles].sort((a, b) => a.name.localeCompare(b.name, undefined, { numeric: true })));

  let pilotEditing = $state(false);
  let pilotNameDraft = $state('');
  let pilotIdDraft = $state('');

  // ── Linked mission (Phase 1b) ──────────────────────────────────────
  let linkedMission = $state<LibraryMission | null>(null);
  let loggedWpCount = $state<number | null>(null);
  let linkBusy = $state(false);

  // ── Linked battery (soft link by serial) ───────────────────────────
  let batterySerial = $state('');           // the flight's serial list (local copy, survives link/unlink)
  // One flight may link several packs (comma-separated). Each token resolved to a pack (or null = not
  // in library), rendered as its own chip.
  let batteryLinks = $state<{ serial: string; pack: BatteryPack | null }[]>([]);
  let batteryEditing = $state(false);
  let batterySerialDraft = $state('');
  let batteryBusy = $state(false);
  // Battery serial combobox (mirrors the End-Flight picker): library list + a per-token dropdown.
  let batteries = $state<BatteryPack[]>([]);
  let didLoadBatteries = false;
  let batteryListOpen = $state(false);
  const isBatteryArchived = (b: BatteryPack) => b.status === 'retired' || b.status === 'damaged';
  // The draft is a comma-separated list; the picker works on the *active* (last) token being typed.
  const batteryActiveToken = $derived(normalizeSerial(batterySerialDraft.split(',').pop() ?? ''));
  const batteryCommittedTokens = $derived(serialTokens(batterySerialDraft.split(',').slice(0, -1).join(',')));
  const batteryDropdown = $derived.by<BatteryPack[]>(() => {
    if (!batteryListOpen) return [];
    const q = batteryActiveToken.toLowerCase();
    // Hide retired/damaged packs and ones already added to this flight.
    const list = batteries.filter((b) => !isBatteryArchived(b) && !batteryCommittedTokens.includes(normalizeSerial(b.serial)));
    const matches = q
      ? list.filter((b) => b.serial.toLowerCase().includes(q) || (b.label ?? '').toLowerCase().includes(q))
      : list;
    return matches.slice(0, 8);
  });

  async function loadBatteries() {
    try {
      batteries = await batteryDbList(dbPath);
    } catch {
      batteries = [];
    }
  }

  function batteryOptMeta(b: BatteryPack): string {
    return [b.label, b.capacity_mah ? `${b.capacity_mah} mAh` : null, b.cell_count ? `${b.cell_count}S` : null]
      .filter(Boolean)
      .join(' · ');
  }

  // Pick a pack from the dropdown → complete the active token and leave a trailing ", " for the next.
  function pickBatterySerial(pickedSerial: string) {
    const prior = serialTokens(batterySerialDraft.split(',').slice(0, -1).join(','));
    prior.push(normalizeSerial(pickedSerial));
    batterySerialDraft = prior.join(', ') + ', ';
    batteryListOpen = true;
  }

  // Only a "real" map mission (with a provenance flag) can be linked: DB → directly, FILE/FC → save, then link.
  // ArduPilot/PX4 have no provenance flags yet → any loaded AP mission is linkable (saved to the library on link).
  let canLink = $derived(
    $autopilotSystem === 'inav'
      ? ($mission.waypoints.length > 0 && ($missionFlags.db || $missionFlags.file || $missionFlags.fc))
      : $arduMission.length > 0
  );

  /** WP count for display: the linked mission's, else the Blackbox-header fallback. */
  let missionWpCount = $derived(linkedMission?.wp_count ?? loggedWpCount);

  async function refreshLink(flightId: number) {
    try {
      linkedMission = await missionDbForFlight(flightId, dbPath);
      loggedWpCount = await flightLoggedWpCount(flightId, dbPath);
    } catch {
      linkedMission = null;
      loggedWpCount = null;
    }
  }

  // Refresh on flight change (the async writes happen after the await, so they are not
  // dependencies of this effect → no read/write loop).
  $effect(() => {
    void refreshLink(flight.id);
  });

  function defaultMissionName(): string {
    const d = new Date();
    const p = (n: number) => String(n).padStart(2, '0');
    return `New Mission - ${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())} ${p(d.getHours())}:${p(d.getMinutes())}`;
  }

  /** Link the currently map-loaded mission to this flight. DB mission → link directly;
   *  FILE/FC mission not yet in the library → save it first, then link. */
  async function linkMission() {
    if (linkBusy || !canLink) return;
    linkBusy = true;
    const lang = get(locale) ?? 'en';
    try {
      let missionId: number | null;
      if (get(autopilotSystem) === 'inav') {
        const flags = get(missionFlags);
        missionId = get(loadedMissionId);
        // With several tabs in use the loaded entry can be a set: a flight links the mission of the open tab.
        if (!(flags.db && missionId != null) || filledMissionCount() > 1) {
          const input = await buildMissionInput(get(mission).waypoints, { name: defaultMissionName() });
          missionId = await missionDbSave(input, dbPath);
          loadedMissionId.set(missionId);
          markMissionSynced('db');
          void missionDbGeocode(missionId, lang, dbPath).catch(() => {});
        }
      } else {
        const fmt = get(autopilotSystem) === 'px4' ? 'px4' : 'ardupilot';
        missionId = get(arduLoadedMissionId);
        if (missionId == null) {
          const input = await buildArduMissionInput(get(arduMission), { name: defaultMissionName(), format: fmt });
          const collide = await missionDbFindByHash(input.content_hash, dbPath);
          missionId = collide ? collide.id : await missionDbSave(input, dbPath);
          arduLoadedMissionId.set(missionId);
          if (!collide) void missionDbGeocode(missionId, lang, dbPath).catch(() => {});
        }
      }
      await flightLinkMission(flight.id, missionId, dbPath);
      await refreshLink(flight.id);
      replayWpTotal.set(linkedMission?.wp_count ?? loggedWpCount ?? null);
    } catch (e) {
      console.warn('[flight-detail] link mission failed', e);
    } finally {
      linkBusy = false;
    }
  }

  async function unlinkMission() {
    if (linkBusy) return;
    linkBusy = true;
    try {
      await flightUnlinkMission(flight.id, dbPath);
      await refreshLink(flight.id);
      replayWpTotal.set(loggedWpCount ?? null);
    } catch (e) {
      console.warn('[flight-detail] unlink mission failed', e);
    } finally {
      linkBusy = false;
    }
  }

  // Resolve the flight's (possibly multi-pack) serial list to library packs (null token = not in library).
  async function refreshBattery(serialList: string) {
    const tokens = serialTokens(serialList);
    if (!tokens.length) { batteryLinks = []; return; }
    const out: { serial: string; pack: BatteryPack | null }[] = [];
    for (const s of tokens) {
      let pack: BatteryPack | null = null;
      try { pack = await batteryDbFindBySerial(s, dbPath); } catch { pack = null; }
      out.push({ serial: s, pack });
    }
    batteryLinks = out;
  }

  // On flight change: take the serial from the flight and resolve the pack.
  $effect(() => {
    batterySerial = flight.battery_serial ?? '';
    batteryEditing = false;
    void refreshBattery(flight.battery_serial ?? '');
  });

  function startBatteryEdit() {
    batterySerialDraft = batterySerial;
    batteryEditing = true;
    batteryListOpen = true;
    if (!didLoadBatteries) { didLoadBatteries = true; void loadBatteries(); }
  }

  async function linkBattery() {
    if (batteryBusy) return;
    const serial = normalizeSerialList(batterySerialDraft); // comma-separated list (may be several packs)
    batteryBusy = true;
    try {
      await flightSetBatterySerial(flight.id, serial, dbPath);
      batterySerial = serial;
      batteryEditing = false;
      batteryListOpen = false;
      await refreshBattery(serial);
    } catch (e) {
      console.warn('[flight-detail] link battery failed', e);
    } finally {
      batteryBusy = false;
    }
  }

  // Jump to this pack in the Battery Manager (reverse of the battery's linked-flights jump) —
  // handy when a voltage issue in replay should lead straight to the pack's history.
  function openBattery(pack: BatteryPack) {
    batteryManagerSelectedId.set(pack.id);
    batteryManagerOpen.set(true);
  }

  // Jump to the linked mission in the Mission Manager (mission tab).
  function openMission() {
    if (!linkedMission) return;
    requestOpenMissionId.set(linkedMission.id);
  }

  async function unlinkBattery() {
    if (batteryBusy) return;
    batteryBusy = true;
    try {
      await flightSetBatterySerial(flight.id, '', dbPath);
      batterySerial = '';
      batteryLinks = [];
    } catch (e) {
      console.warn('[flight-detail] unlink battery failed', e);
    } finally {
      batteryBusy = false;
    }
  }

  // The vehicle library (names + picker).
  async function loadVehicles() {
    try {
      vehicles = await vehicleDbList(dbPath);
    } catch {
      vehicles = [];
    }
  }

  // On flight change: take its vehicle link and refresh the library.
  $effect(() => {
    linkedVehicleId = flight.vehicle_id ?? null;
    craftNameEditing = false;
    vehicleEditing = false;
    void loadVehicles();
  });

  // The library changed elsewhere (Vehicle Manager / UAV Info save or delete): refresh names and re-read this
  // flight's link. Also on mount — the `flight` prop reloads only on selection, so after a remount it may
  // predate a link change.
  let seenLibraryChange = -1;
  $effect(() => {
    const n = $vehicleLibraryChanged;
    if (n === seenLibraryChange) return;
    seenLibraryChange = n;
    const id = flight.id;
    void (async () => {
      await loadVehicles();
      try {
        const f = await getFlight(id, dbPath);
        if (f && f.id === flight.id) linkedVehicleId = f.vehicle_id ?? null;
      } catch {
        // keep the local link
      }
    })();
  });

  function startCraftNameEdit() {
    craftNameDraft = flight.craft_name ?? '';
    craftNameEditing = true;
  }

  // A correction of the recorded name only — the vehicle link is set separately below.
  function saveCraftName() {
    craftNameEditing = false;
    onSaveCraftName(normalizeCraftName(craftNameDraft));
  }

  function cancelCraftNameEdit() {
    craftNameEditing = false;
  }

  // Link the flight to another vehicle, or to none.
  async function changeVehicle(e: Event) {
    const raw = (e.currentTarget as HTMLSelectElement).value;
    const next = raw === '' ? null : Number(raw);
    vehicleEditing = false;
    if (next === linkedVehicleId) return;
    vehicleBusy = true;
    const id = flight.id;
    try {
      await flightSetVehicle(id, next, dbPath);
      if (flight.id === id) linkedVehicleId = next;
    } catch (err) {
      console.warn('[flight-detail] vehicle link failed', err);
    } finally {
      vehicleBusy = false;
    }
  }

  function startVehicleEdit() {
    vehicleEditing = true;
    void loadVehicles();
  }

  // Jump to the linked vehicle in the Vehicle Manager (reverse of the vehicle's linked-flights jump).
  function openVehicle() {
    if (!linkedVehicle) return;
    vehicleManagerSelectedId.set(linkedVehicle.id);
    vehicleManagerOpen.set(true);
  }

  // Open the Vehicle Manager's create form pre-filled from this flight (craft name, FC id); the flight
  // is linked to the new vehicle when it is saved.
  function createVehicleFromFlight() {
    vehicleEditing = false;
    vehicleManagerCreatePrefill.set({ craftName: flight.craft_name ?? '', fcUid: flight.fc_uid, flightId: flight.id, platformType: flight.platform_type });
    vehicleManagerOpen.set(true);
  }

  // ── Platform type (INAV mixer enum; manually editable, drives the map replay symbol) ──
  let platformEditing = $state(false);
  const PLATFORM_KEYS: Record<number, string> = {
    0: 'platform.multirotor', 1: 'platform.airplane', 2: 'platform.helicopter',
    3: 'platform.tricopter', 4: 'platform.rover', 5: 'platform.boat', 6: 'platform.other',
    7: 'platform.vtol', 255: 'platform.generic',
  };
  const PLATFORM_OPTIONS = [0, 1, 2, 3, 4, 5, 6, 7, 255];
  function platformLabel(type: number): string {
    return PLATFORM_KEYS[type] ? $t(PLATFORM_KEYS[type]) : $t('platform.unknown', { values: { type } });
  }
  function changePlatformType(e: Event) {
    const value = Number((e.currentTarget as HTMLSelectElement).value);
    platformEditing = false;
    if (value !== flight.platform_type) onSavePlatformType(value);
  }
  // Reset the editor when switching flights.
  $effect(() => { void flight.id; platformEditing = false; });

  function startPilotEdit() {
    pilotNameDraft = flight.pilot_name ?? '';
    pilotIdDraft = flight.pilot_id ?? '';
    pilotEditing = true;
  }

  function savePilot() {
    pilotEditing = false;
    onSavePilot(pilotNameDraft, pilotIdDraft);
  }

  function cancelPilotEdit() {
    pilotEditing = false;
  }

  function focusOnMount(node: HTMLElement) {
    node.focus();
  }

  // A click outside an open editor (`data-edit` scope) cancels it without saving. Judged at pointerdown, as a
  // picked dropdown entry unmounts before its click; the click itself rules out a touch scroll.
  let pressedOutside: string[] = [];
  $effect(() => {
    if (!platformEditing && !pilotEditing && !batteryEditing && !weatherEditing) return;
    const onDown = (e: PointerEvent) => {
      const el = e.target instanceof Element ? e.target : null;
      pressedOutside = ['type', 'pilot', 'battery', 'weather'].filter((k) => !el?.closest(`[data-edit="${k}"]`));
    };
    const onClick = (e: MouseEvent) => {
      const outside = pressedOutside;
      pressedOutside = [];
      if (e.detail === 0) return;
      if (outside.includes('type')) platformEditing = false;
      if (outside.includes('pilot')) pilotEditing = false;
      if (outside.includes('battery')) { batteryEditing = false; batteryListOpen = false; }
      if (outside.includes('weather')) cancelWeatherEdit();
    };
    document.addEventListener('pointerdown', onDown, true);
    document.addEventListener('click', onClick, true);
    return () => {
      document.removeEventListener('pointerdown', onDown, true);
      document.removeEventListener('click', onClick, true);
    };
  });

  function formatWeatherTemp(tempC: number | null | undefined): string {
    if (tempC == null) return '';
    const converted = convertTemperature(tempC, interfaceSettings.temperatureUnit);
    return `${converted.value.toFixed(1)} ${converted.unit}`;
  }

  function formatAltitudeMeters(valueM: number | null | undefined): string {
    if (valueM == null) return '—';
    return formatConverted(convertAltitude(valueM, interfaceSettings.altitudeUnit), 1);
  }

  function formatSpeedMs(valueMs: number | null | undefined): string {
    if (valueMs == null) return '—';
    return formatConverted(convertSpeed(valueMs, interfaceSettings.speedUnit), 1);
  }

  function formatDistanceMeters(valueM: number | null | undefined): string {
    if (valueM == null) return '—';
    const converted = convertDistance(valueM, interfaceSettings.distanceUnit);
    const digits = converted.unit === 'm' || converted.unit === 'ft' ? 0 : 1;
    return formatConverted(converted, digits);
  }

  function formatWindSpeedMs(valueMs: number | null | undefined): string {
    if (valueMs == null) return '';
    return formatConverted(convertSpeed(valueMs, interfaceSettings.speedUnit), 1);
  }

  function windDegToLabel(deg: number): string {
    return $t(compassPointKey(deg));
  }

  function formatFlightSource(source: string): string {
    if (source === 'blackbox') return $t('logbook.sourceBlackbox');
    if (source === 'both') return $t('logbook.sourceBoth');
    return $t('logbook.sourceLive');
  }

  // Leaving the weather editor without the check button drops the draft: back to the flight's values.
  function cancelWeatherEdit() {
    weatherEditing = false;
    if (!flight) return;
    weatherTempC = weatherTempDisplayFromC(flight.weather_temp_c != null ? String(flight.weather_temp_c) : '', interfaceSettings);
    weatherWindMs = weatherWindDisplayFromMs(flight.weather_wind_ms != null ? String(flight.weather_wind_ms) : '', interfaceSettings);
    weatherWindDir = flight.weather_wind_deg != null ? String(flight.weather_wind_deg) : '';
    weatherDesc = canonicalWeatherDescription(flight.weather_desc ?? '');
  }

  let tempUnitLabel = $derived(interfaceSettings.temperatureUnit === 'f' ? '°F' : '°C');
  let windUnitLabel = $derived(convertSpeed(1, interfaceSettings.speedUnit).unit);

  function autoResizeNotes(el: HTMLTextAreaElement, allowShrink = false) {
    const current = el.offsetHeight;
    el.style.height = 'auto';
    const minH = allowShrink ? 44 : Math.max(44, current);
    el.style.height = Math.max(minH, Math.min(el.scrollHeight, 140)) + 'px';
  }

  function notesAutoSize(el: HTMLTextAreaElement) {
    autoResizeNotes(el, true);
    return { update() { autoResizeNotes(el, true); } };
  }
</script>

<!-- Free-text fields: the grey pencil. A value picked from a list gets the Edit button. -->
{#snippet pencil(onclick: () => void, title: string)}
  <button class="edit-pencil" {onclick} {title} aria-label={title}>{@html iconSvg('edit')}</button>
{/snippet}

<div class="logbook-detail" class:logbook-detail-minimized={minimized}>
  <div class="fc-info-grid">
    <span class="fc-label">{$t('logbook.craft')}</span>
    <span class="fc-value craft-value-row">
      {#if craftNameEditing}
        <input
          class="craft-name-input"
          type="text"
          bind:value={craftNameDraft}
          onkeydown={(e: KeyboardEvent) => { if (e.key === 'Enter') saveCraftName(); if (e.key === 'Escape') cancelCraftNameEdit(); }}
          onblur={() => { if (craftNameEditing) saveCraftName(); }}
          use:focusOnMount
        />
      {:else}
        <span>{flight.craft_name || $t('logbook.unnamedCraft')}</span>
        {#if editable}{@render pencil(startCraftNameEdit, $t('logbook.editCraftName'))}{/if}
      {/if}
    </span>
    <span class="fc-label">{$t('logbook.vehicle')}</span>
    <span class="fc-value craft-value-row">
      {#if vehicleEditing}
        <!-- Closes when the focus leaves the pair. The create button keeps the focus on the select
             (macOS WebKit does not focus a clicked button), so the pair is still there when its click lands. -->
        <span class="craft-value-row" onfocusout={(e) => { if (!e.currentTarget.contains(e.relatedTarget as Node | null)) vehicleEditing = false; }}>
          <select class="platform-select" value={linkedVehicleId ?? ''} onchange={changeVehicle} disabled={vehicleBusy} use:focusOnMount>
            <option value="">{$t('logbook.vehicleNone')}</option>
            {#each vehicleOptions as v (v.id)}<option value={v.id}>{vehiclePickLabel(v)}</option>{/each}
          </select>
          <!-- svelte-ignore a11y_no_static_element_interactions -->
          <span class="keep-focus" onmousedown={(e) => e.preventDefault()}>
            <Button variant="compact" icon="add" onclick={createVehicleFromFlight} title={$t('logbook.createVehicleTip')}>{$t('logbook.createVehicle')}</Button>
          </span>
        </span>
      {:else}
        {#if linkedVehicle}
          <Button variant="compact" icon="drone" onclick={openVehicle} title={$t('logbook.openVehicle')}>{linkedVehicle.name}</Button>
        {:else}
          <span class="vehicle-none">{$t('logbook.notInLibrary')}</span>
        {/if}
        {#if editable}<Button variant="compact" icon="edit" onclick={startVehicleEdit} title={$t('logbook.editVehicle')} />{/if}
      {/if}
    </span>
    <span class="fc-label">{$t('logbook.type')}</span>
    <span class="fc-value craft-value-row" data-edit="type">
      {#if platformEditing}
        <select class="platform-select" onchange={changePlatformType} use:focusOnMount>
          {#each PLATFORM_OPTIONS as pt}
            <option value={pt} selected={pt === flight.platform_type}>{platformLabel(pt)}</option>
          {/each}
        </select>
      {:else}
        <span>{platformLabel(flight.platform_type)}</span>
        {#if editable}<Button variant="compact" icon="edit" onclick={() => (platformEditing = true)} title={$t('logbook.editType')} />{/if}
      {/if}
    </span>
    <span class="fc-label">{$t('logbook.pilot')}</span>
    <span class="fc-value craft-value-row" data-edit="pilot">
      {#if pilotEditing}
        <input
          class="craft-name-input"
          type="text"
          placeholder={$t('logbook.pilotNamePlaceholder')}
          bind:value={pilotNameDraft}
          onkeydown={(e: KeyboardEvent) => { if (e.key === 'Enter') savePilot(); if (e.key === 'Escape') cancelPilotEdit(); }}
          use:focusOnMount
        />
      {:else}
        <span>{flight.pilot_name || $t('logbook.pilotNone')}</span>
        {#if editable}{@render pencil(startPilotEdit, $t('logbook.editPilot'))}{/if}
      {/if}
    </span>
    <span class="fc-label">{$t('logbook.pilotId')}</span>
    <span class="fc-value craft-value-row" data-edit="pilot">
      {#if pilotEditing}
        <input
          class="craft-name-input"
          type="text"
          placeholder={$t('logbook.pilotIdPlaceholder')}
          bind:value={pilotIdDraft}
          onkeydown={(e: KeyboardEvent) => { if (e.key === 'Enter') savePilot(); if (e.key === 'Escape') cancelPilotEdit(); }}
        />
        <Button variant="compact" icon="check" onclick={savePilot} title={$t('logbook.savePilot')} />
      {:else}
        <span>{flight.pilot_id || '—'}</span>
      {/if}
    </span>
    <span class="fc-label">{$t('logbook.firmware')}</span>
    <span class="fc-value">{(flight.fc_variant || flight.fc_version) ? `${flight.fc_variant} ${flight.fc_version}`.trim() : $t('logbook.notAvailable')}</span>
    {#if flight.fc_uid}
      <span class="fc-label">{$t('logbook.fcUid')}</span>
      <span class="fc-value"><FcUidChip uid={flight.fc_uid} /></span>
    {/if}
    <span class="fc-label">{$t('logbook.protocol')}</span>
    <span class="fc-value">{flight.protocol || $t('logbook.notAvailable')}</span>
    <span class="fc-label">{$t('logbook.source')}</span>
    <span class="fc-value">
      {formatFlightSource(flight.source)}
      {#if !minimized}<span class="flight-id-tag">#{flight.id}</span>{/if}
      {#if flight.linked_flight_id} 🔗 #{flight.linked_flight_id}{/if}
      {#if !minimized}
        {#each dataSizes as s (s.flight_id)}
          <span class="raw-size" title={$t('logbook.dataSizeTip')}>{dataSizes.length > 1 ? `${formatFlightSource(s.source)} ` : ''}≈ {formatBytes(s.bytes)}</span>
        {/each}
      {/if}
      {#if !minimized && blackboxFile}
        <span class="raw-size" title={blackboxFile.filename}>{$t('logbook.rawFileSize', { values: { size: formatBytes(blackboxFile.size_bytes) } })}</span>
        {#if editable && onDeleteBlackbox}
          <span class="raw-del"><Button variant="danger" size="inline" icon="delete" onclick={onDeleteBlackbox} title={$t('logbook.deleteBlackboxTitle')}>{$t('logbook.rawFile')}</Button></span>
        {/if}
      {/if}
    </span>
    {#if videos.length}
      <span class="fc-label">{$t('logbook.video')}</span>
      <span class="fc-value video-list">
        {#each videos as v (v.id)}
          <span class="video-file" class:missing={!v.exists} title={v.exists ? (v.path ?? v.name) : $t('logbook.videoMissing', { values: { path: v.path ?? v.name } })}>
            {v.name}<span class="raw-size">{videoInfo(v)}</span>
          </span>
        {/each}
        {#if !isMobile && videos.some((v) => v.exists && v.path)}
          <span><Button variant="compact" icon="folder" onclick={showVideoFolder} title={$t('logbook.videoFolderTip')}>{$t('logbook.videoFolder')}</Button></span>
        {/if}
      </span>
    {/if}
    <span class="fc-label">{$t('logbook.mission')}</span>
    <span class="fc-value craft-value-row">
      {#if linkedMission}
        <Button variant="compact" onclick={openMission} title={$t('logbook.openMission')}>{linkedMission.name || $t('logbook.unnamedMission')}</Button>
      {:else}
        <span>{$t('logbook.missionNone')}</span>
      {/if}
      {#if editable}
        {#if linkedMission}
          <Button variant="warning" size="inline" icon="close" onclick={unlinkMission} disabled={linkBusy} title={$t('logbook.unlinkMission')} />
        {:else}
          <Button variant="compact" icon="link" onclick={linkMission} disabled={linkBusy || !canLink} title={canLink ? $t('logbook.linkMissionTip') : $t('logbook.linkMissionDisabledTip')}>{$t('logbook.linkMission')}</Button>
        {/if}
      {/if}
    </span>
    {#if missionWpCount != null}
      <span class="fc-label">{$t('logbook.missionWps')}</span>
      <span class="fc-value">{missionWpCount}</span>
    {/if}
    <span class="fc-label">{$t('logbook.battery')}</span>
    <span class="fc-value craft-value-row" data-edit="battery">
      {#if batteryEditing}
        <span class="craft-combo">
          <input
            class="craft-name-input"
            type="text"
            placeholder={$t('logbook.batterySerialPlaceholder')}
            value={batterySerialDraft}
            autocapitalize="characters"
            autocomplete="off"
            spellcheck="false"
            onfocus={() => (batteryListOpen = true)}
            oninput={(e) => { batterySerialDraft = normalizeSerialInput(e.currentTarget.value); batteryListOpen = true; }}
            onblur={() => setTimeout(() => (batteryListOpen = false), 150)}
            onkeydown={(e: KeyboardEvent) => { if (e.key === 'Enter') linkBattery(); if (e.key === 'Escape') { batteryEditing = false; batteryListOpen = false; } }}
            use:focusOnMount
          />
          {#if batteryListOpen && batteryDropdown.length > 0}
            <ul class="craft-dropdown">
              {#each batteryDropdown as b (b.id)}
                <li>
                  <button type="button" class="craft-opt" onmousedown={(e) => { e.preventDefault(); pickBatterySerial(b.serial); }}>
                    <span class="co-craft">{b.serial}</span>
                    {#if batteryOptMeta(b)}<span class="co-meta">{batteryOptMeta(b)}</span>{/if}
                  </button>
                </li>
              {/each}
            </ul>
          {/if}
        </span>
        <Button variant="compact" icon="check" onclick={linkBattery} disabled={batteryBusy} title={$t('logbook.batteryLinkSave')} />
      {:else if batteryLinks.length}
        {#each batteryLinks as link (link.serial)}
          {@const pack = link.pack}
          {#if pack}
            <Button variant="compact" onclick={() => openBattery(pack)} title={$t('logbook.openBattery')}>{pack.label || pack.serial}</Button>
          {:else}
            <span>{link.serial}</span>
            <span class="battery-missing">{$t('logbook.batteryNotInLibrary')}</span>
          {/if}
        {/each}
        {#if editable}
          <Button variant="compact" icon="edit" onclick={startBatteryEdit} title={$t('logbook.batteryEdit')} />
          <Button variant="warning" size="inline" icon="close" onclick={unlinkBattery} disabled={batteryBusy} title={$t('logbook.batteryUnlink')} />
        {/if}
      {:else}
        <span>{$t('logbook.missionNone')}</span>
        {#if editable}<Button variant="compact" icon="battery" onclick={startBatteryEdit} title={$t('logbook.linkBatteryTip')}>{$t('logbook.linkBattery')}</Button>{/if}
      {/if}
    </span>
    <span class="fc-label">{$t('logbook.started')}</span>
    <span class="fc-value">{formatFlightDateTime(flight.start_time, flight.utc_offset_min)} <span class="fc-tz">{flightTzLabel(flight.utc_offset_min)}</span></span>
    <span class="fc-label">{$t('logbook.duration')}</span>
    <span class="fc-value">{formatDurationSec(flight.duration_sec)}</span>
    <span class="fc-label">{$t('logbook.location')}</span>
    <span class="fc-value">{flight.location_name || $t('logbook.unknownLocation')}</span>
    <span class="fc-label">{$t('logbook.maxAlt')}</span>
    <span class="fc-value">{formatAltitudeMeters(flight.max_alt_m)}</span>
    <span class="fc-label">{$t('logbook.maxSpeed')}</span>
    <span class="fc-value">{formatSpeedMs(flight.max_speed_ms)}</span>
    <span class="fc-label">{$t('logbook.totalDistance')}</span>
    <span class="fc-value">{formatDistanceMeters(flight.total_distance_m)}</span>
    <span class="fc-label">{$t('logbook.maxDistance')}</span>
    <span class="fc-value">{formatDistanceMeters(flight.max_distance_m)}</span>
    <span class="fc-label">{$t('logbook.batteryUsed')}</span>
    <span class="fc-value">{flight.battery_used_mah ?? '—'} mAh</span>
    <span class="fc-label">{$t('logbook.trackPoints')}</span>
    <span class="fc-value">{trackCount}</span>
    <span class="fc-label">{$t('logbook.weather')}</span>
    <span class="fc-value" class:weather-value-row={!minimized} data-edit="weather">
      <span>
        {#if flight.weather_temp_c != null || flight.weather_desc}
          {formatWeatherTemp(flight.weather_temp_c)}
          {flight.weather_wind_ms != null ? ', ' + formatWindSpeedMs(flight.weather_wind_ms) : ''}
          {flight.weather_wind_deg != null ? ' ' + windDegToLabel(flight.weather_wind_deg) : ''}
          {flight.weather_desc ? ', ' + flight.weather_desc : ''}
        {:else}
          {$t('logbook.weatherUnavailable')}
        {/if}
      </span>
      {#if editable}
        <Button variant="compact" icon="edit" onclick={() => { if (weatherEditing) cancelWeatherEdit(); else weatherEditing = true; }} title={$t('logbook.editWeather')} />
        {#if weatherEditing}<Button variant="compact" icon="check" onclick={onSaveWeather} title={$t('logbook.saveWeather')} />{/if}
      {/if}
    </span>
  </div>

  {#if editable && weatherEditing}
    <div class="edit-scope" data-edit="weather">
      <WeatherEditor
        bind:weatherTempC
        bind:weatherWindMs
        bind:weatherWindDir
        bind:weatherDesc
        {tempUnitLabel}
        {windUnitLabel}
      />
    </div>
  {/if}

  <div class="setting-row setting-row-stack">
    <span class="setting-label">{$t('logbook.notes')}</span>
    <textarea
      class="setting-input notes-input notes-input-auto"
      rows="2"
      readonly={!editable}
      bind:value={notes}
      oninput={!editable ? undefined : (e: Event) => autoResizeNotes(e.target as HTMLTextAreaElement)}
      use:notesAutoSize
    ></textarea>
  </div>

  {#if !minimized}
    <!-- Save Notes on the left; Export Track + Delete are one group that wraps to a second row as a
         unit when the detail column is too narrow (phone) — the row never scrolls sideways. -->
    <div class="setting-row actions-row">
      {#if editable}<Button variant="standard" icon="save" onclick={onSaveNotes}>{$t('logbook.saveNotes')}</Button>{/if}
      {#if readOnly && onImportOpenedFlight}<Button variant="data" icon="import" onclick={onImportOpenedFlight}>{$t('logbook.importOpenedFlight')}</Button>{/if}
      <div class="actions-group">
        <Button variant="data" icon="export" onclick={onExportTrack}>{$t('logbook.exportTrack')}</Button>
        {#if editable}<Button variant="danger" icon="delete" onclick={onDeleteFlight} title={$t('logbook.deleteFlight')} />{/if}
        {#if readOnly && onDismissOpenedFlight}<Button variant="danger" icon="close" onclick={onDismissOpenedFlight}>{$t('logbook.dismissOpenedFlight')}</Button>{/if}
      </div>
    </div>
  {/if}
</div>

<style>
  .logbook-detail {
    border: 1px solid #555;
    border-radius: 4px;
    background: rgba(0, 0, 0, 0.12);
    padding: 10px;
    overflow: auto;
    max-height: 560px;
  }

  .logbook-detail-minimized {
    border: none;
    background: none;
    padding: 0;
  }

  .fc-info-grid {
    display: grid;
    grid-template-columns: auto 1fr;
    gap: 6px 10px;
    font-size: 12px;
  }

  .fc-label {
    color: #949494;
  }

  .fc-value {
    color: #e0e0e0;
    font-weight: 600;
  }

  .fc-tz {
    color: #949494;
    font-weight: 400;
    font-size: 0.85em;
  }

  .weather-value-row {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .craft-value-row {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .craft-name-input {
    background: rgba(255, 255, 255, 0.06);
    border: 1px solid rgba(55, 168, 219, 0.4);
    border-radius: 4px;
    color: #ccc;
    font-size: 12px;
    padding: 1px 6px;
    outline: none;
    width: 100%;
    min-width: 0;
  }

  .craft-name-input:focus {
    border-color: #37a8db;
  }

  .vehicle-none { color: #949494; font-weight: 400; }
  .edit-scope { display: contents; }
  .keep-focus { display: inline-flex; }

  /* Matches the app's dark form-control convention; color-scheme:dark keeps the native
     option popup dark too (it's rendered by the WebView outside the DOM). */
  .platform-select {
    height: 24px;
    padding: 0 6px;
    background: #434343;
    border: 1px solid #555;
    border-radius: 4px;
    color: #e0e0e0;
    font-size: 12px;
    font-family: inherit;
    outline: none;
    max-width: 100%;
    color-scheme: dark;
  }
  .platform-select:hover {
    border-color: rgba(55, 168, 219, 0.6);
  }
  .platform-select:focus {
    border-color: #37a8db;
  }

  .edit-pencil {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 18px;
    height: 16px;
    padding: 0;
    background: none;
    border: none;
    color: #777;
    cursor: pointer;
    flex-shrink: 0;
  }
  .edit-pencil :global(svg) {
    width: 13px;
    height: 13px;
  }
  .edit-pencil:hover {
    color: #37a8db;
  }

  .flight-id-tag {
    font-size: 10px;
    color: #777;
    margin-left: 2px;
  }

  /* Raw-log size badge + small inline delete button next to the Source line. */
  .raw-size {
    font-size: 10px;
    color: #949494;
    margin-left: 8px;
  }
  .video-list { display: flex; flex-direction: column; gap: 2px; }
  .video-file { overflow-wrap: anywhere; }
  .video-file.missing { color: #949494; text-decoration: line-through; }
  .raw-del { margin-left: 6px; }

  .battery-missing {
    font-size: 10px;
    color: #e0b050;
    font-weight: 400;
  }

  .setting-row {
    display: flex;
    justify-content: space-between;
    align-items: center;
    padding: 6px 0;
  }

  .setting-row-stack {
    flex-direction: column;
    align-items: stretch;
    gap: 6px;
  }
  .actions-row {
    flex-wrap: wrap;
    gap: 6px;
  }
  .actions-group {
    display: flex;
    align-items: center;
    gap: 6px;
    margin-left: auto;
  }

  .setting-label {
    font-size: 12px;
    color: #e0e0e0;
  }

  .setting-input {
    padding: 3px 6px;
    background: #434343;
    border: 1px solid #555;
    border-radius: 3px;
    color: #e0e0e0;
    font-size: 11px;
  }

  .notes-input {
    width: 100%;
    box-sizing: border-box;
    resize: vertical;
    min-height: 44px;
  }

  .notes-input-auto {
    overflow-y: auto;
    max-height: 140px;
  }

  .notes-input-auto[readonly] {
    resize: none;
    cursor: pointer;
    opacity: 0.85;
  }

</style>
