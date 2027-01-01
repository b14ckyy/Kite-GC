<!--
  SPDX-License-Identifier: GPL-3.0-or-later
  Copyright (C) 2026 Marc Hoffmann (b14ckyy)
-->

<script lang="ts">
  // Settings: a `compact` PanelShell (docs/active/PANEL_FRAMEWORK.md) with a tab switcher (Interface / Map /
  // Data) in the toolbar. Most hints are tooltips; only a few are shown as text (`.cesium-hint`).
  import { invoke } from '@tauri-apps/api/core';
  import { t, locale } from 'svelte-i18n';
  import { SUPPORTED_LOCALES } from '$lib/i18n';
  import {
    MAP_PROVIDERS, CATALOG_PROVIDER_PREFIX, catalogMapUse, getProviderById, isCatalogProviderId, isCustomProviderId,
    userProviderId,
  } from '$lib/config/mapProviders';
  import { providerCatalog, catalogChoice, CATALOG_MAP_USE_LABEL } from '$lib/stores/providerCatalog';
  import ProviderCatalogSettings from '$lib/components/ProviderCatalogSettings.svelte';
  import { settings } from '$lib/stores/settings';
  import { aeroCacheStats, refreshAeroCacheStats, clearAeroCache } from '$lib/stores/airspace';
  import { formatBackupSize, type DbBackupInfo } from '$lib/controllers/dbBackupPrompt';
  import { connection } from '$lib/stores/connection';
  import { autoLowBandwidthLinks } from '$lib/controllers/telemetryLevelNotice';
  import UserMapsDialog from '$lib/components/UserMapsDialog.svelte';
  import {
    customMaps, ensureCustomMapsLoaded, chooseCustomMapsFolder, resetCustomMapsFolder, rescanCustomMaps,
    focusCustomMap, customMapName,
  } from '$lib/stores/customMaps';
  import { WIDGET_DEFS } from '$lib/config/widgetRegistry';
  import { DEFAULT_RADAR, DEFAULT_AIRSPACE, DEFAULT_RC_CONTROL, DEFAULT_UPDATE_CHECK, DEFAULT_TELEMETRY_API, DEFAULT_DETAIL_3D } from '$lib/stores/settings';
  import { panelState, type SettingsTab } from '$lib/stores/panelState';
  import { resetGcsManual, gcsManuallySet } from '$lib/stores/gcsLocation';
  import type { AppSettings, InterfaceSettings, RadarSettings, GcsMode, Detail3D, AirspaceSettings, AirspaceProvider, SystemMessagesLevel, LogLevel, RcControlSettings, TelemetryApiSettings, UpdateCheckSettings, UpdateCheckMode, DefaultProtocol, MavlinkTelemetryLevel } from '$lib/stores/settings';
  import { revealItemInDir } from '@tauri-apps/plugin-opener';
  import { isAndroid, isMobile, hasDbCompact, hasCustomMaps, hasRcControl } from '$lib/platform';
  import { updatesSupported, updateKind } from '$lib/controllers/updateCheck';
  import { blackboxDecoderVersion, blackboxLegacyMode, downloadBlackboxDecode } from '$lib/stores/flightlog';
  import type { TileCacheStats } from '$lib/cache/tileCache';
  import NumberStepper from '$lib/components/NumberStepper.svelte';
  import UnitStepper from '$lib/components/UnitStepper.svelte';
  import PanelShell from '$lib/components/panel/PanelShell.svelte';
  import Button from '$lib/components/panel/Button.svelte';
  import Toggle from '$lib/components/panel/Toggle.svelte';
  import SegmentedToggle from '$lib/components/panel/SegmentedToggle.svelte';
  import AboutDialog from '$lib/components/AboutDialog.svelte';
  import LogFilePicker, { type LogFileInfo } from '$lib/components/LogFilePicker.svelte';

  let aboutOpen = $state(false);

  let {
    localeValue = 'en',
    uiScale = 1,
    stayAwake = false,
    mapProvider = 'osm',
    mapCacheMaxMB = 200,
    cacheStats = { usedBytes: 0, maxBytes: 0, tileCount: 0 },
    cesiumIonToken = '',
    altitudeCurtain3D = false,
    realLighting3D = false,
    buildings3D = false,
    logReplayTime = false,
    nightMode2D = 'off',
    lowPower3D = 'auto',
    detail3D = DEFAULT_DETAIL_3D,
    gcsMode = 'manual',
    userLocation = null,
    defaultProtocol = 'last',
    attitudeRateHz = 5,
    positionRateHz = 2,
    airspeedEnabled = true,
    windEnabled = false,
    directionLines = true,
    turnPreview = true,
    mavlinkTelemetryLevel = 'standard',
    mavlinkContext = false,
    flightLoggingEnabled = false,
    flightRecordingEnabled = false,
    flightLogRawEnabled = false,
    flightLogRawAlways = false,
    flightLogDbPath = '',
    defaultFlightLogPath = '',
    flightLogRawPath = '',
    defaultRawLogPath = '',
    defaultWpAltitudeM = 50,
    defaultPhTimeSec = 30,
    warnAltitudeM = 120,
    batteryAlertPct = 30,
    systemMessages = 'warning',
    systemMessageSound = true,
    logLevel = 'warning',
    interfaceSettings = { speedUnit: 'kmh', altitudeUnit: 'm', distanceUnit: 'metric', verticalSpeedUnit: 'ms', temperatureUnit: 'c' },
    radar = DEFAULT_RADAR,
    airspace = DEFAULT_AIRSPACE,
    rcControl = DEFAULT_RC_CONTROL,
    telemetryApi = DEFAULT_TELEMETRY_API,
    updateCheck = DEFAULT_UPDATE_CHECK,
    isWidgetActive = (_widgetId: string) => false,
    getWidgetPanelLabel = (_widgetId: string) => '',
    onPatch = (_patch: Partial<AppSettings>) => {},
    onSetCacheMaxMB = (_maxMB: number) => {},
    onClearCache = () => {},
    onChooseFlightLogPath = () => {},
    onResetFlightLogPath = () => {},
    onCompactDb = () => {},
    onExportDatabase = () => {},
    onImportDatabase = () => {},
    onExportAllFlights = () => {},
    onRemoveOriginalLogs = async (_count: number, _sizeBytes: number) => {},
    onChooseRawLogPath = () => {},
    onResetRawLogPath = () => {},
    onToggleWidget = (_widgetId: string) => {},
    onGeoCheck = () => {},
  }: {
    localeValue?: string;
    uiScale?: number;
    stayAwake?: boolean;
    mapProvider?: string;
    mapCacheMaxMB?: number;
    cacheStats?: TileCacheStats;
    cesiumIonToken?: string;
    altitudeCurtain3D?: boolean;
    realLighting3D?: boolean;
    buildings3D?: boolean;
    logReplayTime?: boolean;
    nightMode2D?: 'off' | 'auto' | 'on';
    lowPower3D?: 'off' | 'on' | 'auto';
    detail3D?: Detail3D;
    gcsMode?: GcsMode;
    userLocation?: { lat: number; lon: number } | null;
    defaultProtocol?: DefaultProtocol;
    attitudeRateHz?: number;
    positionRateHz?: number;
    airspeedEnabled?: boolean;
    windEnabled?: boolean;
    directionLines?: boolean;
    turnPreview?: boolean;
    mavlinkTelemetryLevel?: MavlinkTelemetryLevel;
    /** The connected link, or the protocol picked for the next connect, is MAVLink. */
    mavlinkContext?: boolean;
    flightLoggingEnabled?: boolean;
    flightRecordingEnabled?: boolean;
    flightLogRawEnabled?: boolean;
    flightLogRawAlways?: boolean;
    flightLogDbPath?: string;
    defaultFlightLogPath?: string;
    flightLogRawPath?: string;
    defaultRawLogPath?: string;
    defaultWpAltitudeM?: number;
    defaultPhTimeSec?: number;
    warnAltitudeM?: number;
    batteryAlertPct?: number;
    systemMessages?: SystemMessagesLevel;
    systemMessageSound?: boolean;
    logLevel?: LogLevel;
    interfaceSettings?: InterfaceSettings;
    radar?: RadarSettings;
    airspace?: AirspaceSettings;
    rcControl?: RcControlSettings;
    telemetryApi?: TelemetryApiSettings;
    updateCheck?: UpdateCheckSettings;
    isWidgetActive?: (widgetId: string) => boolean;
    getWidgetPanelLabel?: (widgetId: string) => string;
    onPatch?: (patch: Partial<AppSettings>) => void;
    onSetCacheMaxMB?: (maxMB: number) => void;
    onClearCache?: () => void;
    onChooseFlightLogPath?: () => void;
    onResetFlightLogPath?: () => void;
    onCompactDb?: () => void | Promise<void>;
    onExportDatabase?: () => void;
    onImportDatabase?: () => void;
    onExportAllFlights?: () => void;
    onRemoveOriginalLogs?: (count: number, sizeBytes: number) => Promise<void>;
    onChooseRawLogPath?: () => void;
    onResetRawLogPath?: () => void;
    onToggleWidget?: (widgetId: string) => void;
    onGeoCheck?: () => void;
  } = $props();

  // Active tab persists across panel switches + restart (panelState store).
  const tab = $derived($panelState.settingsTab);

  const DEV = import.meta.env.DEV;

  /** Human size: GB for ≥1 GiB, else MB. Used for both cache readouts. */
  function fmtSize(bytes: number): string {
    if (bytes >= 1024 ** 3) return `${(bytes / 1024 ** 3).toFixed(1)} GB`;
    return `${(bytes / 1024 ** 2).toFixed(0)} MB`;
  }

  // Terrain cache (Copernicus DEM tiles on disk) — unbounded, so we only show size + a clear button.
  let terrainCache = $state<{ bytes: number; count: number }>({ bytes: 0, count: 0 });
  async function loadTerrainCache() {
    try {
      terrainCache = await invoke<{ bytes: number; count: number }>('terrain_cache_stats');
    } catch { /* backend unavailable — leave at zero */ }
  }
  async function clearTerrainCache() {
    try { await invoke('terrain_cache_clear'); } catch { /* non-critical */ }
    await loadTerrainCache();
  }

  // blackbox_decode — only used under the legacy switch (KITE_BLACKBOX_LEGACY=1); INAV logs are
  // decoded by the built-in decoder otherwise, and the row stays hidden. In legacy mode show its
  // version so the user can tell whether it needs updating, and offer a one-click download/update.
  let bbLegacy = $state(false);
  let bbVersion = $state<string | null>(null);
  let bbBusy = $state(false);
  let bbError = $state('');
  async function loadBbVersion() {
    try { bbLegacy = await blackboxLegacyMode(); } catch { bbLegacy = false; }
    if (!bbLegacy) return;
    try { bbVersion = await blackboxDecoderVersion(); } catch { bbVersion = null; }
  }
  async function updateBbDecoder() {
    bbBusy = true;
    bbError = '';
    try {
      await downloadBlackboxDecode();
      await loadBbVersion();
    } catch (e) {
      bbError = String(e);
    } finally {
      bbBusy = false;
    }
  }

  // Reveal the diagnostic log file in the OS file manager. The path is also shown as text: a minimal desktop
  // may have no FileManager1 service and no xdg-open, so "reveal" can't work — and this is the screen a stuck
  // user is sent to, so it must never fail silently.
  let logPath = $state<string | null>(null);
  let logOpenError = $state('');

  async function loadLogPath(): Promise<void> {
    try {
      logPath = await invoke<string | null>('get_log_path');
    } catch {
      logPath = null;
    }
  }
  void loadLogPath();

  async function openLogFolder() {
    logOpenError = '';
    if (!logPath) await loadLogPath();
    const p = logPath;
    if (!p) {
      logOpenError = $t('settings.logUnavailable');
      return;
    }
    try {
      await revealItemInDir(p);
      return;
    } catch (e) {
      console.warn('[settings] revealItemInDir failed', e);
    }
    // Second try: the folder itself, which a file manager opens also where "reveal" isn't wired up.
    try {
      await invoke('system_open_folder', { path: p });
      return;
    } catch (e) {
      console.warn('[settings] system_open_folder failed', e);
      logOpenError = e instanceof Error ? e.message : String(e);
    }
  }
  let logFiles = $state<LogFileInfo[]>([]);
  let showLogPicker = $state(false);

  /** Share the diagnostics log through the system sheet — Android's replacement for "open folder" (the
   *  app-private path is unreachable). The needed day-file is often yesterday's, so the user picks one. */
  async function shareLogFile() {
    logOpenError = '';
    if (!logPath) await loadLogPath();
    if (!logPath) {
      logOpenError = $t('settings.logUnavailable');
      return;
    }
    try {
      logFiles = await invoke<LogFileInfo[]>('list_log_files');
      showLogPicker = true;
    } catch (e) {
      logOpenError = e instanceof Error ? e.message : String(e);
    }
  }

  async function sharePickedLog(path: string) {
    showLogPicker = false;
    logOpenError = '';
    try {
      await invoke('share_file', { path, mime: 'text/plain' });
    } catch (e) {
      logOpenError = e instanceof Error ? e.message : String(e);
    }
  }

  $effect(() => {
    if (tab === 'map') { void loadTerrainCache(); void refreshAeroCacheStats(); }
    // No decoder row on mobile (see below) — nothing to load a version for.
    if (tab === 'data' && !isMobile) void loadBbVersion();
  });

  /** Patch the nested radar settings (onPatch merges shallowly, so pass the whole radar object). */
  function patchRadar(partial: Partial<RadarSettings>) {
    onPatch({ radar: { ...radar, ...partial } });
  }
  function patchRcControl(partial: Partial<RcControlSettings>) {
    onPatch({ rcControl: { ...rcControl, ...partial } });
  }
  /** Patch the nested Telemetry API settings (whole object, onPatch merges shallowly). */
  function patchTelemetryApi(partial: Partial<TelemetryApiSettings>) {
    onPatch({ telemetryApi: { ...telemetryApi, ...partial } });
  }
  // Live status of the API server (endpoints, client count, bind error) — polled while it is enabled.
  type ApiStatus = { running: boolean; tcpEndpoint: string | null; httpEndpoint: string | null; udpEndpoint: string | null; clients: number; error: string | null };
  let apiStatus = $state<ApiStatus | null>(null);
  $effect(() => {
    if (!telemetryApi.enabled) { apiStatus = null; return; }
    let alive = true;
    const poll = async () => {
      try { const st = await invoke<ApiStatus>('telemetry_api_status'); if (alive) apiStatus = st; }
      catch (e) { console.warn('[telemetry-api] status failed:', e); }
    };
    void poll();
    const id = setInterval(() => void poll(), 2000);
    return () => { alive = false; clearInterval(id); };
  });
  function patchAirspace(partial: Partial<AirspaceSettings>) {
    onPatch({ airspace: { ...airspace, ...partial } });
  }

  function handleLocaleChange(event: Event) {
    const value = (event.target as HTMLSelectElement).value;
    locale.set(value);
    onPatch({ locale: value });
  }
  function handleUiScaleChange(event: Event) {
    onPatch({ uiScale: Number((event.target as HTMLSelectElement).value) });
  }

  // A link records into, and finishes its flight in, the database it was opened with.
  let dbFolderLocked = $derived($connection.status !== 'disconnected');

  // ── Pre-migration DB backup (Dev-Docs archive/DB_MIGRATIONS.md) ──
  let dbBackup = $state<DbBackupInfo | null>(null);
  // The folder the row was loaded for: Delete must hit the backup that is shown, also when the folder
  // changed while the row was on screen.
  let dbBackupFor = '';
  async function loadDbBackup(): Promise<void> {
    const dbPath = flightLogDbPath;
    try {
      dbBackup = await invoke<DbBackupInfo | null>('flightlog_backup_info', { dbPath });
    } catch {
      dbBackup = null;
    }
    dbBackupFor = dbPath;
  }
  $effect(() => { void loadDbBackup(); });
  let dbSizeBytes = $state<number | null>(null);
  async function loadDbSize(): Promise<void> {
    const state = await invoke<{ exists: boolean; size_bytes: number }>('flightlog_folder_state', { dbPath: flightLogDbPath }).catch(() => null);
    dbSizeBytes = state?.exists ? state.size_bytes : null;
  }
  $effect(() => { void loadDbSize(); });

  // Mobile: original log files only arrive with a database imported from a desktop.
  let originalLogs = $state<{ count: number; size_bytes: number } | null>(null);
  async function loadOriginalLogs(): Promise<void> {
    if (!isMobile) return;
    originalLogs = await invoke<{ count: number; size_bytes: number }>('flightlog_original_logs_info', { dbPath: flightLogDbPath }).catch(() => null);
  }
  $effect(() => { void loadOriginalLogs(); });
  async function removeOriginalLogs(): Promise<void> {
    if (!originalLogs) return;
    await onRemoveOriginalLogs(originalLogs.count, originalLogs.size_bytes);
    await loadOriginalLogs();
    void loadDbSize();
  }

  async function deleteDbBackup(): Promise<void> {
    try {
      await invoke('flightlog_backup_delete', { dbPath: dbBackupFor });
    } catch {
      /* refresh below shows the truth either way */
    }
    await loadDbBackup();
  }
  function handleMapProviderChange(event: Event) {
    onPatch({ mapProvider: (event.target as HTMLSelectElement).value });
  }

  // ── Custom maps (desktop only, `hasCustomMaps`) ──
  // The selector (Interface tab) lists them last, after the built-in and the online user maps; the
  // folder row lives in the Map tab's Providers group.
  if (hasCustomMaps) void ensureCustomMapsLoaded();
  /** What the selector shows: the provider the maps really use — a custom map whose folder is gone
   *  falls back like any unknown id. A custom or catalog id waits for the first listing instead of flashing it. */
  const providerSelectValue = $derived.by(() => {
    const listed = $customMaps;
    const catalog = $providerCatalog;
    // A deleted user online map or an unusable catalog entry falls back too: re-resolve after every list
    // change. The registries are current by then — their stores' subscribers (registered at import) run
    // inside the store write itself, before this derived is re-read.
    void $settings.userMapProviders;
    void $settings.catalog;
    if (!listed.loaded && isCustomProviderId(mapProvider)) return mapProvider;
    if (!catalog.loaded && isCatalogProviderId(mapProvider)) return mapProvider;
    return getProviderById(mapProvider).id;
  });
  let userMapsOpen = $state(false);
  const activeCustomMap = $derived.by(() => {
    void $customMaps; // re-resolve after every listing
    return customMapName(mapProvider);
  });
  // Before the first listing the default folder is not known yet — show nothing rather than
  // "not available".
  const customMapsPathShown = $derived(
    $settings.customMapsPath ||
      $customMaps.defaultRoot ||
      ($customMaps.loaded ? $t('settings.defaultPathUnknown') : ''),
  );
  let customRescanBusy = $state(false);
  /** Result of the last "Show map area" when it could not jump: no tiles, or a failed scan. */
  let customAreaProblem = $state<'empty' | 'error' | null>(null);
  async function rescanCustomMapsClick() {
    customRescanBusy = true;
    customAreaProblem = null;
    try { await rescanCustomMaps(); } finally { customRescanBusy = false; }
  }
  // A message about the previous map must not stay under a newly selected one.
  $effect(() => {
    void activeCustomMap;
    customAreaProblem = null;
  });
  async function showCustomMapArea() {
    const name = activeCustomMap;
    if (!name) return;
    const r = await focusCustomMap(name);
    // A late answer must not land under a map selected meanwhile; a re-listing cancels silently.
    if (activeCustomMap !== name) return;
    customAreaProblem = r === 'empty' || r === 'error' ? r : null;
  }
  function handleCacheSizeChange(event: Event) {
    const value = Number((event.target as HTMLSelectElement).value);
    onPatch({ mapCacheMaxMB: value });
    onSetCacheMaxMB(value);
  }
  // Full leaves the MAVLink rates to the FC; the airspeed switch still decides the speed widget's readout.
  const fullRates = $derived(mavlinkContext && mavlinkTelemetryLevel === 'full');
  const autoLowBandwidth = $derived($autoLowBandwidthLinks.size > 0);
  function handleTelemetryLevelChange(event: Event) {
    onPatch({ mavlinkTelemetryLevel: (event.target as HTMLSelectElement).value as MavlinkTelemetryLevel });
  }
  function handleAttitudeRateChange(event: Event) {
    onPatch({ attitudeRateHz: Number((event.target as HTMLSelectElement).value) });
  }
  function handlePositionRateChange(event: Event) {
    onPatch({ positionRateHz: Number((event.target as HTMLSelectElement).value) });
  }

  // Stepper-backed mission/alert settings (metric internal, unit-aware display).
  // svelte-ignore state_referenced_locally
  let wpAlt = $state(defaultWpAltitudeM);
  // svelte-ignore state_referenced_locally
  let phTime = $state(defaultPhTimeSec);
  // svelte-ignore state_referenced_locally
  let warnAlt = $state(warnAltitudeM);
  // svelte-ignore state_referenced_locally
  let batAlert = $state(batteryAlertPct);
  function onWpAltChange() { onPatch({ defaultWpAltitudeM: Math.max(1, wpAlt) }); }
  function onPhTimeChange() { onPatch({ defaultPhTimeSec: Math.max(1, Math.round(phTime)) }); }
  function onWarnAltChange() { onPatch({ warnAltitudeM: Math.max(0, warnAlt) }); }
  function onBatAlertChange() { onPatch({ batteryAlertPct: Math.max(0, Math.min(100, Math.round(batAlert))) }); }

  function patchIface(p: Partial<InterfaceSettings>) {
    onPatch({ interface: { ...interfaceSettings, ...p } });
  }

  // Raw flight logs are gated on recording; the row is force-on + disabled when logging is off
  // but recording is on (raw is the only sink then).
  const rawForced = $derived(!flightLoggingEnabled && flightRecordingEnabled);
</script>

{#snippet toolbar()}
  <div class="settabs">
    <SegmentedToggle
      full
      options={[
        { value: 'interface', label: $t('settings.interface') },
        { value: 'map', label: $t('settings.map') },
        { value: 'data', label: $t('settings.tabData') },
      ]}
      value={tab}
      onchange={(v) => panelState.patch({ settingsTab: v as SettingsTab })}
    />
  </div>
{/snippet}

{#snippet body()}
  {#if tab === 'interface'}
    <!-- ── Display ───────────────────────────────────── -->
    <div class="s-group">
      <h4 class="s-head">{$t('settings.groupDisplay')}</h4>
      <div class="s-row">
        <label class="s-label" for="map-provider">{$t('settings.tileProvider')}</label>
        <select id="map-provider" class="s-select" value={providerSelectValue} onchange={handleMapProviderChange}>
          {#each MAP_PROVIDERS as p}<option value={p.id}>{p.label}</option>{/each}
          {#if $settings.userMapProviders.length > 0}
            <optgroup label={$t('settings.userMaps.group')}>
              {#each $settings.userMapProviders as m (m.id)}<option value={userProviderId(m)}>{m.name}</option>{/each}
            </optgroup>
          {/if}
          {#if $providerCatalog.maps.length > 0}
            <!-- An entry that cannot be used (offline, no key yet) is listed, not selectable. -->
            <optgroup label={$t('settings.catalog.selectGroup')}>
              {#each $providerCatalog.maps as m (m.id)}
                {@const use = catalogMapUse(m, catalogChoice($settings.catalog, m.id))}
                <option value={`${CATALOG_PROVIDER_PREFIX}${m.id}`} disabled={use !== 'ok'} title={m.note ?? ''}>
                  {use === 'ok' ? m.name : $t('settings.catalog.optionUnavailable', { values: { name: m.name, state: $t(CATALOG_MAP_USE_LABEL[use]) } })}
                </option>
              {/each}
            </optgroup>
          {/if}
          {#if hasCustomMaps && $customMaps.providers.length > 0}
            <!-- ▦ marks a custom (local tile folder) map; a <select> option can hold text only. -->
            <optgroup label={$t('settings.customMaps')}>
              {#each $customMaps.providers as p}<option value={p.id}>▦ {p.label}</option>{/each}
            </optgroup>
          {/if}
        </select>
      </div>
      <div class="s-row">
        <label class="s-label" for="night-mode">{$t('settings.nightMode')}</label>
        <select id="night-mode" class="s-select" value={nightMode2D} onchange={(e) => onPatch({ nightMode2D: (e.target as HTMLSelectElement).value as 'off' | 'auto' | 'on' })}>
          <option value="off">{$t('settings.nightModeOff')}</option>
          <option value="auto">{$t('settings.nightModeAuto')}</option>
          <option value="on">{$t('settings.nightModeOn')}</option>
        </select>
      </div>
      <div class="s-row">
        <label class="s-label" for="low-power-3d">{$t('settings.lowPower3D')}</label>
        <select id="low-power-3d" class="s-select" value={lowPower3D} onchange={(e) => onPatch({ lowPower3D: (e.target as HTMLSelectElement).value as 'off' | 'on' | 'auto' })}>
          <option value="off">{$t('settings.lowPower3DOff')}</option>
          <option value="on">{$t('settings.lowPower3DOn')}</option>
          <option value="auto">{$t('settings.lowPower3DAuto')}</option>
        </select>
      </div>
      <div class="s-row">
        <span class="s-label">{$t('settings.userLocation')}</span>
        <div class="s-loc">
          <span class="s-loc-coords">
            {userLocation ? `${userLocation.lat.toFixed(2)}°, ${userLocation.lon.toFixed(2)}°` : $t('settings.locationNone')}
          </span>
          <Button variant="standard" size="sm" icon="refresh" onclick={onGeoCheck} title={$t('settings.detectLocationHint')}>{$t('settings.detectLocation')}</Button>
        </div>
      </div>
      <div class="s-row">
        <label class="s-label" for="gcs-mode">{$t('settings.gcsLocation')}</label>
        <div class="s-loc">
          {#if gcsMode === 'manual'}
            <Button variant="standard" size="sm" icon="refresh" disabled={!$gcsManuallySet} onclick={resetGcsManual} title={$t('settings.gcsResetHint')}>{$t('settings.gcsReset')}</Button>
          {/if}
          <select id="gcs-mode" class="s-select" value={gcsMode} onchange={(e) => onPatch({ gcsMode: (e.target as HTMLSelectElement).value as GcsMode })}>
            <option value="off">{$t('settings.gcsOff')}</option>
            <option value="manual">{$t('settings.gcsManual')}</option>
            <option value="continuous">{$t('settings.gcsContinuous')}</option>
          </select>
        </div>
      </div>
    </div>

    <!-- ── Widgets ───────────────────────────────────── -->
    <div class="s-group">
      <h4 class="s-head">{$t('settings.hudWidgets')}</h4>
      {#each WIDGET_DEFS as wdef}
        <div class="s-row">
          <span class="s-label">{$t(wdef.labelKey)}</span>
          <div class="widget-toggle-group">
            <span class="widget-panel-indicator">{getWidgetPanelLabel(wdef.id)}</span>
            <Toggle checked={isWidgetActive(wdef.id)} onchange={() => onToggleWidget(wdef.id)} />
          </div>
        </div>
      {/each}
    </div>

    <!-- ── Units ─────────────────────────────────────── -->
    <div class="s-group">
      <h4 class="s-head">{$t('settings.units')}</h4>
      <div class="s-row">
        <label class="s-label" for="speed-unit">{$t('settings.speedUnit')}</label>
        <select id="speed-unit" class="s-select" value={interfaceSettings.speedUnit} onchange={(e) => patchIface({ speedUnit: (e.target as HTMLSelectElement).value as InterfaceSettings['speedUnit'] })}>
          <option value="kmh">km/h</option>
          <option value="mph">mi/h</option>
          <option value="ms">m/s</option>
          <option value="fts">ft/s</option>
          <option value="kt">kt</option>
        </select>
      </div>
      <div class="s-row">
        <label class="s-label" for="altitude-unit">{$t('settings.altitudeUnit')}</label>
        <select id="altitude-unit" class="s-select" value={interfaceSettings.altitudeUnit} onchange={(e) => patchIface({ altitudeUnit: (e.target as HTMLSelectElement).value as InterfaceSettings['altitudeUnit'] })}>
          <option value="m">m</option>
          <option value="ft">ft</option>
        </select>
      </div>
      <div class="s-row">
        <label class="s-label" for="distance-unit">{$t('settings.distanceUnit')}</label>
        <select id="distance-unit" class="s-select" value={interfaceSettings.distanceUnit} onchange={(e) => patchIface({ distanceUnit: (e.target as HTMLSelectElement).value as InterfaceSettings['distanceUnit'] })}>
          <option value="metric">m / km</option>
          <option value="imperial">ft / mi</option>
        </select>
      </div>
      <div class="s-row">
        <label class="s-label" for="vertical-speed-unit">{$t('settings.verticalSpeedUnit')}</label>
        <select id="vertical-speed-unit" class="s-select" value={interfaceSettings.verticalSpeedUnit} onchange={(e) => patchIface({ verticalSpeedUnit: (e.target as HTMLSelectElement).value as InterfaceSettings['verticalSpeedUnit'] })}>
          <option value="ms">m/s</option>
          <option value="fts">ft/s</option>
        </select>
      </div>
      <div class="s-row">
        <label class="s-label" for="temperature-unit">{$t('settings.temperatureUnit')}</label>
        <select id="temperature-unit" class="s-select" value={interfaceSettings.temperatureUnit} onchange={(e) => patchIface({ temperatureUnit: (e.target as HTMLSelectElement).value as InterfaceSettings['temperatureUnit'] })}>
          <option value="c">°C</option>
          <option value="f">°F</option>
        </select>
      </div>
    </div>

    <!-- ── Alerts ────────────────────────────────────── -->
    <div class="s-group">
      <h4 class="s-head">{$t('settings.alerts')}</h4>
      <div class="s-row">
        <span class="s-label">{$t('settings.altitude')}</span>
        <UnitStepper bind:value={warnAlt} kind="altitude" settings={interfaceSettings} min={0} max={5000} step={10} decimals={0} onchange={onWarnAltChange} />
      </div>
      <div class="s-row">
        <span class="s-label">{$t('settings.batteryAlert')}</span>
        <NumberStepper bind:value={batAlert} min={0} max={100} step={5} decimals={0} unit="%" onchange={onBatAlertChange} />
      </div>
      <div class="s-row">
        <span class="s-label">{$t('settings.systemMessages')}</span>
        <select id="system-messages" class="s-select" value={systemMessages}
          onchange={(e) => onPatch({ systemMessages: (e.target as HTMLSelectElement).value as SystemMessagesLevel })}>
          <option value="off">{$t('settings.sysMsgOff')}</option>
          <option value="error">{$t('settings.sysMsgError')}</option>
          <option value="warning">{$t('settings.sysMsgWarning')}</option>
          <option value="all">{$t('settings.sysMsgAll')}</option>
          <option value="debug">{$t('settings.sysMsgDebug')}</option>
        </select>
      </div>
      <div class="s-row">
        <span class="s-label">{$t('settings.systemMessageSound')}</span>
        <Toggle checked={systemMessageSound} onchange={(c) => onPatch({ systemMessageSound: c })} />
      </div>
    </div>

    <!-- ── UI ────────────────────────────────────────── -->
    <div class="s-group">
      <h4 class="s-head">{$t('settings.groupUi')}</h4>
      <div class="s-row">
        <label class="s-label" for="lang-select">{$t('settings.language')}</label>
        <select id="lang-select" class="s-select" value={localeValue} onchange={handleLocaleChange}>
          {#each SUPPORTED_LOCALES as loc}<option value={loc.code}>{loc.label}</option>{/each}
        </select>
      </div>
      <div class="s-row">
        <label class="s-label" for="ui-scale">{$t('settings.uiScale')}</label>
        <select id="ui-scale" class="s-select" value={uiScale} onchange={handleUiScaleChange}>
          <option value={1}>100%</option>
          <option value={1.25}>125%</option>
          <option value={1.5}>150%</option>
        </select>
      </div>
      <div class="s-row" title={$t('settings.stayAwakeHint')}>
        <label class="s-label" for="stay-awake">{$t('settings.stayAwake')}</label>
        <Toggle checked={stayAwake} id="stay-awake" onchange={(c) => onPatch({ stayAwake: c })} />
      </div>
      <!-- Which protocol the connection bar starts on. "Last used" is the historic behaviour and
           stays the default; a fixed choice overrides the stored one on every launch. -->
      <div class="s-row" title={$t('settings.defaultProtocolHint')}>
        <label class="s-label" for="default-protocol">{$t('settings.defaultProtocol')}</label>
        <select id="default-protocol" class="s-select" value={defaultProtocol}
          onchange={(e) => onPatch({ defaultProtocol: (e.target as HTMLSelectElement).value as DefaultProtocol })}>
          <option value="last">{$t('settings.defaultProtocolLast')}</option>
          <option value="msp">MSP</option>
          <option value="mavlink">MAVLink</option>
          <option value="telemetry">Telemetry</option>
        </select>
      </div>
    </div>

    <!-- ── Updates ───────────────────────────────────── -->
    {#if updatesSupported}
    <div class="s-group">
      <h4 class="s-head">{$t('settings.updates')}</h4>
      {#if $updateKind === 'store'}
        <!-- A store installation: the store decides the version, so the channel choice is an on/off switch. -->
        <div class="s-row">
          <label class="s-label" for="update-check">{$t('settings.updateCheck')}</label>
          <Toggle checked={updateCheck.mode !== 'disabled'} id="update-check"
            onchange={(c) => onPatch({ updateCheck: { ...updateCheck, mode: c ? 'release' : 'disabled' } })} />
        </div>
        <p class="cesium-hint">{$t('settings.updateHintStore')}</p>
      {:else}
        <div class="s-row">
          <span class="s-label">{$t('settings.updateCheck')}</span>
          <select id="update-check" class="s-select" value={updateCheck.mode}
            onchange={(e) => onPatch({ updateCheck: { ...updateCheck, mode: (e.target as HTMLSelectElement).value as UpdateCheckMode } })}>
            <option value="disabled">{$t('settings.updateDisabled')}</option>
            <option value="release">{$t('settings.updateRelease')}</option>
            <option value="patch">{$t('settings.updatePatch')}</option>
            <option value="prerelease">{$t('settings.updatePrerelease')}</option>
          </select>
        </div>
        <p class="cesium-hint">{$updateKind === 'sideload' ? $t('settings.updateHintSideload') : $t('settings.updateHint')}</p>
      {/if}
    </div>
    {/if}
  {:else if tab === 'map'}
    <!-- ── 3D view ───────────────────────────────────── -->
    <div class="s-group">
      <h4 class="s-head">{$t('settings.group3dView')}</h4>
      <div class="s-row">
        <label class="s-label" for="altitude-curtain">{$t('settings.altitudeCurtain')}</label>
        <Toggle checked={altitudeCurtain3D} id="altitude-curtain" onchange={(c) => onPatch({ altitudeCurtain3D: c })} />
      </div>
      <!-- Buildings come from Cesium Ion (the same account as World Terrain), so the toggle is dead
           without a token — disabled rather than hidden, so it is discoverable and explains itself. -->
      <div class="s-row">
        <label class="s-label" for="buildings-3d" class:s-label-disabled={!cesiumIonToken}>{$t('settings.buildings3D')}</label>
        <Toggle checked={!!cesiumIonToken && buildings3D} disabled={!cesiumIonToken} id="buildings-3d" onchange={(c) => onPatch({ buildings3D: c })} />
      </div>
      <div class="s-row">
        <label class="s-label" for="real-lighting">{$t('settings.realLighting')}</label>
        <Toggle checked={realLighting3D} id="real-lighting" onchange={(c) => onPatch({ realLighting3D: c })} />
      </div>
      <div class="s-row">
        <label class="s-label" for="log-replay-time" class:s-label-disabled={!realLighting3D}>{$t('settings.logReplayTime')}</label>
        <Toggle checked={realLighting3D && logReplayTime} disabled={!realLighting3D} id="log-replay-time" onchange={(c) => onPatch({ logReplayTime: c })} />
      </div>
      <div class="s-row" title={$t('settings.detail3DHint')}>
        <label class="s-label" for="detail-3d">{$t('settings.detail3D')}</label>
        <select id="detail-3d" class="s-select" value={detail3D} onchange={(e) => onPatch({ detail3D: (e.target as HTMLSelectElement).value as Detail3D })}>
          <option value="low">{$t('settings.detail3DLow')}</option>
          <option value="medium">{$t('settings.detail3DMedium')}</option>
          <option value="high">{$t('settings.detail3DHigh')}</option>
        </select>
      </div>
    </div>

    <!-- ── Mission Control ───────────────────────────── -->
    <div class="s-group">
      <h4 class="s-head">{$t('settings.missionControl')}</h4>
      <div class="s-row">
        <span class="s-label">{$t('settings.defaultWpAlt')}</span>
        <UnitStepper bind:value={wpAlt} kind="altitude" settings={interfaceSettings} min={1} max={1000} step={5} decimals={0} onchange={onWpAltChange} />
      </div>
      <div class="s-row">
        <span class="s-label">{$t('settings.defaultPhTime')}</span>
        <NumberStepper bind:value={phTime} min={1} max={600} step={1} decimals={0} unit="s" onchange={onPhTimeChange} />
      </div>
      <div class="s-row" title={$t('settings.turnPreviewHint')}>
        <label class="s-label" for="turn-preview-toggle">{$t('settings.turnPreview')}</label>
        <Toggle checked={turnPreview} id="turn-preview-toggle" onchange={(c) => onPatch({ turnPreview: c })} />
      </div>
    </div>

    <!-- ── Providers ─────────────────────────────────── -->
    <div class="s-group">
      <h4 class="s-head">{$t('settings.groupProviders')}</h4>
      {#if hasCustomMaps}
        <div class="s-row s-row-stack">
          <span class="s-label" title={$t('settings.customMapsHint')}>{$t('settings.customMapsLocation')}</span>
          <div class="path-picker-row">
            <input class="s-input path-input" type="text" readonly value={customMapsPathShown} title={customMapsPathShown} />
            <Button variant="standard" size="sm" onclick={chooseCustomMapsFolder}>{$t('settings.choose')}</Button>
            <Button variant="standard" size="sm" disabled={!$settings.customMapsPath} onclick={resetCustomMapsFolder}>{$t('settings.useDefault')}</Button>
          </div>
          <div class="path-picker-row">
            <span class="s-loc-coords custom-maps-status">
              {$customMaps.scanning || customRescanBusy
                ? $t('settings.customMapsScanning')
                : $t('settings.customMapsCount', { values: { count: $customMaps.maps.length } })}
            </span>
            {#if activeCustomMap}
              <Button variant="standard" size="sm" icon="map" onclick={showCustomMapArea} title={$t('settings.customMapsShowAreaHint')}>{$t('settings.customMapsShowArea')}</Button>
            {/if}
            <Button variant="standard" size="sm" icon="refresh" disabled={customRescanBusy} onclick={rescanCustomMapsClick} title={$t('settings.customMapsRescanHint')}>{$t('settings.customMapsRescan')}</Button>
          </div>
          {#if $customMaps.error}<span class="s-err">{$customMaps.error}</span>{/if}
          {#if customAreaProblem === 'empty'}<span class="s-err">{$t('settings.customMapsNoArea')}</span>{/if}
          {#if customAreaProblem === 'error'}<span class="s-err">{$t('settings.customMapsScanFailed')}</span>{/if}
        </div>
      {/if}
      <div class="s-row">
        <span class="s-label" title={$t('settings.userMaps.rowHint')}>{$t('settings.userMaps.row')}</span>
        <div class="s-loc">
          <span class="s-loc-coords">{$t('settings.userMaps.count', { values: { count: $settings.userMapProviders.length } })}</span>
          <Button variant="standard" size="sm" icon="edit" onclick={() => (userMapsOpen = true)}>{$t('settings.userMaps.manage')}</Button>
        </div>
      </div>
      <div class="s-row">
        <label class="s-label" for="cesium-ion-token">Cesium Ion Token</label>
        <input
          id="cesium-ion-token"
          class="s-input"
          type="password"
          placeholder="(optional)"
          value={cesiumIonToken}
          onchange={(e) => onPatch({ cesiumIonToken: (e.target as HTMLInputElement).value.trim() })}
        />
      </div>
      <p class="cesium-hint">
        {$t('settings.cesiumHintPre')} <a href="https://ion.cesium.com/signup" target="_blank" rel="noopener">ion.cesium.com</a> {$t('settings.cesiumHintPost')}
      </p>
      <!-- Airspace Manager (aeronautical data) — global toggle + provider + key; rest lives in the panel. -->
      <div class="s-row">
        <span class="s-label">{$t('settings.airspaceManager')}</span>
        <Toggle checked={airspace.enabled} id="airspace-enabled" onchange={(c) => patchAirspace({ enabled: c })} />
      </div>
      {#if airspace.enabled}
        <div class="s-row">
          <label class="s-label" for="airspace-provider">{$t('settings.airspaceProvider')}</label>
          <select id="airspace-provider" class="s-select" value={airspace.provider} onchange={(e) => patchAirspace({ provider: (e.target as HTMLSelectElement).value as AirspaceProvider })}>
            <option value="none">{$t('settings.airspaceProviderNone')}</option>
            <option value="openaip">OpenAIP</option>
          </select>
        </div>
        {#if airspace.provider === 'openaip'}
          <div class="s-row">
            <label class="s-label" for="airspace-key">{$t('settings.airspaceApiKey')}</label>
            <input
              id="airspace-key"
              class="s-input"
              type="password"
              placeholder="(OpenAIP API key)"
              value={airspace.apiKey}
              onchange={(e) => patchAirspace({ apiKey: (e.target as HTMLInputElement).value.trim() })}
            />
          </div>
          <p class="cesium-hint">
            {$t('settings.airspaceHintPre')} <a href="https://www.openaip.net/" target="_blank" rel="noopener">openaip.net</a> {$t('settings.airspaceHintPost')}
          </p>
        {/if}
      {/if}
    </div>

    <!-- ── Online provider catalog ───────────────────── -->
    <div class="s-group">
      <h4 class="s-head">{$t('settings.catalog.group')}</h4>
      <ProviderCatalogSettings />
    </div>

    <!-- ── Cache ─────────────────────────────────────── -->
    <div class="s-group">
      <h4 class="s-head">{$t('settings.groupCache')}</h4>
      <div class="s-row">
        <label class="s-label" for="map-cache">{$t('settings.tileCache')}</label>
        <select id="map-cache" class="s-select" value={mapCacheMaxMB} onchange={handleCacheSizeChange}>
          <option value={0}>{$t('settings.noCache')}</option>
          <option value={100}>100 MB</option>
          <option value={200}>200 MB</option>
          <option value={500}>500 MB</option>
          <option value={1000}>1 GB</option>
          <option value={2000}>2 GB</option>
          <option value={5000}>5 GB</option>
        </select>
      </div>
      {#if mapCacheMaxMB > 0}
        <div class="cache-bar-container">
          <div class="cache-bar-track">
            <div
              class="cache-bar-fill"
              class:cache-bar-warning={cacheStats.maxBytes > 0 && cacheStats.usedBytes / cacheStats.maxBytes > 0.85}
              style="width: {cacheStats.maxBytes > 0 ? Math.min(100, cacheStats.usedBytes / cacheStats.maxBytes * 100).toFixed(1) : 0}%"
            ></div>
          </div>
          <span class="cache-bar-label">
            {fmtSize(cacheStats.usedBytes)} / {fmtSize(mapCacheMaxMB * 1024 * 1024)} · {cacheStats.tileCount} tiles
          </span>
          <Button variant="standard" size="sm" onclick={onClearCache} title={$t('settings.clear')}>{$t('settings.clear')}</Button>
        </div>
      {/if}

      <!-- Terrain (Copernicus DEM) cache — unbounded on disk; size readout + clear only. -->
      <div class="s-row">
        <span class="s-label">{$t('settings.terrainCache')}</span>
        <div class="cache-inline">
          <span class="cache-bar-label">{fmtSize(terrainCache.bytes)} · {terrainCache.count} tiles</span>
          <Button variant="standard" size="sm" onclick={clearTerrainCache} title={$t('settings.clear')}>{$t('settings.clear')}</Button>
        </div>
      </div>

      <!-- OpenAIP data per country (Airspace Manager): refreshed after 7 days, so size readout + clear only. -->
      <div class="s-row">
        <span class="s-label">{$t('settings.airspaceCache')}</span>
        <div class="cache-inline">
          <span class="cache-bar-label">{fmtSize($aeroCacheStats?.diskBytes ?? 0)}{$aeroCacheStats?.countries.length ? ` · ${$aeroCacheStats.countries.join(', ')}` : ''}</span>
          <Button variant="standard" size="sm" onclick={clearAeroCache} title={$t('settings.clear')}>{$t('settings.clear')}</Button>
        </div>
      </div>
    </div>
  {:else}
    <!-- ── Telemetry ─────────────────────────────────── -->
    <div class="s-group">
      <h4 class="s-head">{$t('settings.telemetry')}</h4>
      <div class="s-row" title={$t('settings.mavlinkTelemetryLevelHint')}>
        <label class="s-label" for="mav-telem-level">{$t('settings.mavlinkTelemetryLevel')}</label>
        <div class="s-level">
          {#if autoLowBandwidth && mavlinkTelemetryLevel === 'standard'}
            <span class="s-level-auto">{$t('settings.telemetryLevelAuto')}</span>
          {/if}
          <select id="mav-telem-level" class="s-select" value={mavlinkTelemetryLevel} onchange={handleTelemetryLevelChange}>
            <option value="full">{$t('settings.telemetryLevelFull')}</option>
            <option value="standard">{$t('settings.telemetryLevelStandard')}</option>
            <option value="low">{$t('settings.telemetryLevelLow')}</option>
          </select>
        </div>
      </div>
      <!-- Shared with MSP: greyed out only where Full leaves the rates to the FC. -->
      <div class="s-row" class:s-inactive={fullRates} title={fullRates ? $t('settings.telemetryLevelNoEffect') : undefined}>
        <label class="s-label" for="attitude-rate">{$t('settings.attitude')}</label>
        <select id="attitude-rate" class="s-select" value={attitudeRateHz} disabled={fullRates} onchange={handleAttitudeRateChange}>
          <option value={1}>1 Hz</option>
          <option value={2}>2 Hz</option>
          <option value={3}>3 Hz</option>
          <option value={5}>5 Hz</option>
        </select>
      </div>
      <div class="s-row" class:s-inactive={fullRates} title={fullRates ? $t('settings.telemetryLevelNoEffect') : undefined}>
        <label class="s-label" for="position-rate">{$t('settings.gpsPosition')}</label>
        <select id="position-rate" class="s-select" value={positionRateHz} disabled={fullRates} onchange={handlePositionRateChange}>
          <option value={1}>1 Hz</option>
          <option value={2}>2 Hz</option>
          <option value={3}>3 Hz</option>
          <option value={5}>5 Hz</option>
        </select>
      </div>
      <div class="s-row">
        <label class="s-label" for="airspeed-toggle">{$t('settings.airspeed')}</label>
        <Toggle checked={airspeedEnabled} id="airspeed-toggle" onchange={(c) => onPatch({ airspeedEnabled: c })} />
      </div>
      <div class="s-row" title={fullRates ? $t('settings.telemetryLevelNoEffect') : $t('settings.windHint')}>
        <!-- The Toggle dims itself when disabled: only the label here. -->
        <label class="s-label" class:s-inactive={fullRates} for="wind-toggle">{$t('settings.wind')}</label>
        <Toggle checked={windEnabled} id="wind-toggle" disabled={fullRates} onchange={(c) => onPatch({ windEnabled: c })} />
      </div>
      <div class="s-row" title={$t('settings.directionLinesHint')}>
        <label class="s-label" for="direction-lines-toggle">{$t('settings.directionLines')}</label>
        <Toggle checked={directionLines} id="direction-lines-toggle" onchange={(c) => onPatch({ directionLines: c })} />
      </div>

      <!-- Telemetry API: read-only live telemetry for external programs (Dev-Docs active/TELEMETRY_API.md).
           Backend-served so it also runs on the phone; fixed ports, loopback unless "on the network". -->
      <div class="s-row" title={$t('settings.telemetryApiHint')}>
        <label class="s-label" for="telemetry-api-enabled">{$t('settings.telemetryApi')}</label>
        <Toggle checked={telemetryApi.enabled} id="telemetry-api-enabled" onchange={(c) => patchTelemetryApi({ enabled: c })} />
      </div>
      <div class="s-row s-indent" class:s-disabled={!telemetryApi.enabled}>
        <label class="s-label" for="telemetry-api-tcp">{$t('settings.telemetryApiTcp')}</label>
        <Toggle checked={telemetryApi.tcp} id="telemetry-api-tcp" disabled={!telemetryApi.enabled} onchange={(c) => patchTelemetryApi({ tcp: c })} />
      </div>
      <div class="s-row s-indent" class:s-disabled={!telemetryApi.enabled}>
        <label class="s-label" for="telemetry-api-http">{$t('settings.telemetryApiHttp')}</label>
        <Toggle checked={telemetryApi.http} id="telemetry-api-http" disabled={!telemetryApi.enabled} onchange={(c) => patchTelemetryApi({ http: c })} />
      </div>
      <div class="s-row s-indent" class:s-disabled={!telemetryApi.enabled}>
        <label class="s-label" for="telemetry-api-udp">{$t('settings.telemetryApiUdp')}</label>
        <Toggle checked={telemetryApi.udp} id="telemetry-api-udp" disabled={!telemetryApi.enabled} onchange={(c) => patchTelemetryApi({ udp: c })} />
      </div>
      <div class="s-row s-indent" class:s-disabled={!telemetryApi.enabled} title={$t('settings.telemetryApiLanHint')}>
        <label class="s-label" for="telemetry-api-lan">{$t('settings.telemetryApiLan')}</label>
        <Toggle checked={telemetryApi.lan} id="telemetry-api-lan" disabled={!telemetryApi.enabled} onchange={(c) => patchTelemetryApi({ lan: c })} />
      </div>
      <div class="s-row s-indent" class:s-disabled={!telemetryApi.enabled}>
        <label class="s-label" for="telemetry-api-rate">{$t('settings.telemetryApiRate')}</label>
        <select id="telemetry-api-rate" class="s-select" value={telemetryApi.rateHz} disabled={!telemetryApi.enabled} onchange={(e) => patchTelemetryApi({ rateHz: Number((e.target as HTMLSelectElement).value) })}>
          <option value={1}>1 Hz</option>
          <option value={2}>2 Hz</option>
          <option value={5}>5 Hz</option>
          <option value={10}>10 Hz</option>
        </select>
      </div>
      {#if telemetryApi.enabled}
        <div class="s-row s-indent api-status" class:api-error={!!apiStatus?.error}>
          {#if apiStatus?.error}
            <span class="s-hint">{$t('settings.telemetryApiError', { values: { error: apiStatus.error } })}</span>
          {:else if apiStatus?.running}
            <span class="s-hint">
              {[apiStatus.tcpEndpoint && `tcp://${apiStatus.tcpEndpoint}`, apiStatus.httpEndpoint && `http://${apiStatus.httpEndpoint}/api/v1/telemetry`, apiStatus.udpEndpoint && `udp://${apiStatus.udpEndpoint}`].filter(Boolean).join(' · ')}
              · {$t('settings.telemetryApiClients', { values: { n: apiStatus.clients } })}
            </span>
          {:else}
            <span class="s-hint">{$t('settings.telemetryApiStarting')}</span>
          {/if}
        </div>
      {/if}

      <!-- Radar (foreign-vehicle tracking) — master + per-system enables. -->
      <div class="s-row">
        <label class="s-label" for="radar-enabled">{$t('settings.radarTracking')}</label>
        <Toggle checked={radar.enabled} id="radar-enabled" onchange={(c) => patchRadar({ enabled: c })} />
      </div>
      <div class="s-row s-indent" class:s-disabled={!radar.enabled}>
        <label class="s-label" for="radar-adsb">{$t('settings.radarAdsb')}</label>
        <Toggle checked={radar.adsb.enabled} id="radar-adsb" disabled={!radar.enabled} onchange={(c) => patchRadar({ adsb: { ...radar.adsb, enabled: c } })} />
      </div>
      <div class="s-row s-indent" class:s-disabled={!radar.enabled}>
        <label class="s-label" for="radar-ff">{$t('settings.radarFormationFlight')}</label>
        <Toggle checked={radar.formationFlight.enabled} id="radar-ff" disabled={!radar.enabled} onchange={(c) => patchRadar({ formationFlight: { ...radar.formationFlight, enabled: c } })} />
      </div>
      <!-- Radio Telemetry radar system parked for now (feature cut; may return). Kept the store/type so
           it can be re-enabled by un-commenting this row + the RadarPanel group entry. -->
      <!-- <div class="s-row s-indent" class:s-disabled={!radar.enabled}>
        <label class="s-label" for="radar-radio">{$t('settings.radarRadio')}</label>
        <Toggle checked={radar.radio.enabled} id="radar-radio" disabled={!radar.enabled} onchange={(c) => patchRadar({ radio: { enabled: c } })} />
      </div> -->
      {#if DEV}
        <div class="s-row s-indent" class:s-disabled={!radar.enabled}>
          <label class="s-label" for="radar-sim">{$t('settings.radarSimDev')}</label>
          <Toggle checked={radar.sim} id="radar-sim" disabled={!radar.enabled} onchange={(c) => patchRadar({ sim: c })} />
        </div>
      {/if}

      <!-- RC Control (INAV RC over MSP) — master switch for the RC nav-rail tab. Desktop only
           (`hasRcControl`). -->
      {#if hasRcControl}
        <div class="s-row">
          <label class="s-label" for="rc-control-enabled">{$t('settings.rcControl')}</label>
          <Toggle checked={rcControl.enabled} id="rc-control-enabled" onchange={(c) => patchRcControl({ enabled: c })} />
        </div>
      {/if}
      <div class="s-row">
        <label class="s-label" for="fc-config-enabled">{$t('settings.fcConfig')}</label>
        <Toggle checked={$settings.fcConfigEnabled} id="fc-config-enabled" onchange={(c) => onPatch({ fcConfigEnabled: c })} />
      </div>
    </div>

    <!-- ── Flight Logbook ────────────────────────────── -->
    <div class="s-group">
      <h4 class="s-head">{$t('settings.flightLogging')}</h4>
      <div class="s-row">
        <label class="s-label" for="flightlog-enabled">{$t('settings.enableFlightLogging')}</label>
        <Toggle checked={flightLoggingEnabled} id="flightlog-enabled" onchange={(c) => onPatch({ flightLoggingEnabled: c })} />
      </div>
      <div class="s-row">
        <label class="s-label" for="flightrecord-enabled">{$t('settings.enableFlightRecording')}</label>
        <Toggle checked={flightRecordingEnabled} id="flightrecord-enabled" onchange={(c) => { onPatch({ flightRecordingEnabled: c }); if (!c) onPatch({ flightLogRawEnabled: false }); }} />
      </div>
      <div class="s-row" class:s-disabled={!flightRecordingEnabled || rawForced}>
        <label class="s-label" for="flightlog-raw">{$t('settings.rawFlightLogs')}</label>
        <Toggle checked={flightLogRawEnabled || rawForced} id="flightlog-raw" disabled={!flightRecordingEnabled || rawForced} onchange={(c) => onPatch({ flightLogRawEnabled: c })} />
      </div>
      <div class="s-row" class:s-disabled={!flightRecordingEnabled}>
        <label class="s-label" for="flightlog-raw-always">{$t('settings.continuousRawLogging')}</label>
        <Toggle checked={flightLogRawAlways} id="flightlog-raw-always" disabled={!flightRecordingEnabled} onchange={(c) => onPatch({ flightLogRawAlways: c })} />
      </div>
      <div class="s-row" title={$t('settings.flightWeatherRecordingHint')}>
        <label class="s-label" for="flightlog-weather">{$t('settings.flightWeatherRecording')}</label>
        <Toggle checked={$settings.flightWeatherRecording} id="flightlog-weather" onchange={(c) => onPatch({ flightWeatherRecording: c })} />
      </div>
      <div class="s-row" title={$t('settings.flightAutoLocationHint')}>
        <label class="s-label" for="flightlog-auto-location">{$t('settings.flightAutoLocation')}</label>
        <Toggle checked={$settings.flightAutoLocation} id="flightlog-auto-location" onchange={(c) => onPatch({ flightAutoLocation: c })} />
      </div>
      <!-- Mobile: the database lives in app storage only; it leaves and returns as a file. -->
      {#if !isMobile}
        <div class="s-row s-row-stack">
          <span class="s-label">{$t('settings.flightLogDbPath')}</span>
          <div class="path-picker-row">
            <input class="s-input path-input" type="text" readonly value={flightLogDbPath || defaultFlightLogPath || $t('settings.defaultPathUnknown')} />
            <Button variant="standard" size="sm" disabled={dbFolderLocked} title={dbFolderLocked ? $t('settings.dbFolderLockedHint') : undefined} onclick={onChooseFlightLogPath}>{$t('settings.choose')}</Button>
            <Button variant="standard" size="sm" disabled={dbFolderLocked} title={dbFolderLocked ? $t('settings.dbFolderLockedHint') : undefined} onclick={onResetFlightLogPath}>{$t('settings.useDefault')}</Button>
          </div>
        </div>
      {/if}
      <div class="s-row">
        <span class="s-label" title={$t('settings.dbTransfer.exportDbHint')}>{$t('settings.dbTransfer.exportDb')}</span>
        <Button variant="standard" size="sm" disabled={dbFolderLocked} title={dbFolderLocked ? $t('settings.dbTransfer.lockedHint') : $t('settings.dbTransfer.exportDbHint')} onclick={onExportDatabase}>{$t('settings.dbTransfer.exportBtn')}</Button>
      </div>
      {#if isMobile}
        <div class="s-row">
          <span class="s-label" title={$t('settings.dbTransfer.importDbHint')}>{$t('settings.dbTransfer.importDb')}</span>
          <Button variant="standard" size="sm" disabled={dbFolderLocked} title={dbFolderLocked ? $t('settings.dbTransfer.lockedHint') : $t('settings.dbTransfer.importDbHint')} onclick={onImportDatabase}>{$t('settings.dbTransfer.importBtn')}</Button>
        </div>
      {/if}
      <div class="s-row">
        <span class="s-label" title={$t('settings.dbTransfer.exportFlightsHint')}>{$t('settings.dbTransfer.exportFlights')}</span>
        <Button variant="standard" size="sm" title={$t('settings.dbTransfer.exportFlightsHint')} onclick={onExportAllFlights}>{$t('settings.dbTransfer.exportBtn')}</Button>
      </div>
      <!-- Desktop only — see `hasDbCompact`. -->
      {#if hasDbCompact}
        <div class="s-row">
          <span class="s-label" title={$t('settings.compactDbHint')}>{$t('settings.compactDb')}</span>
          <Button variant="standard" size="sm" onclick={async () => { await onCompactDb(); void loadDbSize(); }} title={$t('settings.compactDbHint')}>{$t('settings.compactDbBtn')}</Button>
        </div>
      {/if}
      {#if dbSizeBytes != null}
        <div class="s-row">
          <span class="s-label">{$t('settings.dbSize')}</span>
          <span class="s-readout">{formatBackupSize(dbSizeBytes)}</span>
        </div>
      {/if}
      {#if dbBackup}
        <div class="s-row" title={dbBackup.path}>
          <span class="s-label" title={$t('settings.dbBackupHint')}>
            {$t('settings.dbBackup')} · {formatBackupSize(dbBackup.size_bytes)}
          </span>
          <Button variant="standard" size="sm" onclick={deleteDbBackup} title={$t('settings.dbBackupHint')}>
            {$t('settings.dbBackupDelete')}
          </Button>
        </div>
      {/if}
      {#if originalLogs && originalLogs.count > 0}
        <div class="s-row">
          <span class="s-label" title={$t('settings.dbTransfer.originalLogsHint')}>
            {$t('settings.dbTransfer.originalLogs')} · {formatBackupSize(originalLogs.size_bytes)}
          </span>
          <Button variant="standard" size="sm" disabled={dbFolderLocked} title={dbFolderLocked ? $t('settings.dbTransfer.lockedHint') : $t('settings.dbTransfer.originalLogsHint')} onclick={removeOriginalLogs}>
            {$t('settings.dbTransfer.originalLogsRemove')}
          </Button>
        </div>
      {/if}
      <div class="s-row s-row-stack">
        <span class="s-label">{$t('settings.rawLogPath')}</span>
        <div class="path-picker-row">
          <input class="s-input path-input" type="text" readonly value={flightLogRawPath || defaultRawLogPath || $t('settings.defaultPathUnknown')} />
          <Button variant="standard" size="sm" onclick={onChooseRawLogPath}>{$t('settings.choose')}</Button>
          <Button variant="standard" size="sm" onclick={onResetRawLogPath}>{$t('settings.useDefault')}</Button>
        </div>
      </div>
      <!-- Desktop only: blackbox_decode is a separate native executable, and both mobile systems
           forbid executing a downloaded binary (the backend refuses too — decoder_impossible in
           flightlog/decoder.rs — this just spares the user a row that could never work). -->
      {#if !isMobile && bbLegacy}
        <div class="s-row s-row-stack">
          <span class="s-label">{$t('settings.blackboxDecoder')}</span>
          <div class="path-picker-row">
            <span class="s-readout">{bbVersion ?? $t('settings.bbDecoderMissing')}</span>
            <Button variant="standard" size="sm" disabled={bbBusy} onclick={updateBbDecoder}>
              {bbBusy ? $t('settings.bbDecoderBusy') : bbVersion ? $t('settings.bbDecoderUpdate') : $t('settings.bbDecoderDownload')}
            </Button>
          </div>
          {#if bbError}<span class="s-err">{bbError}</span>{/if}
        </div>
      {/if}
    </div>

    <!-- ── Diagnostics ───────────────────────────────── -->
    <div class="s-group">
      <h4 class="s-head">{$t('settings.diagnostics')}</h4>
      <div class="s-row">
        <span class="s-label">{$t('settings.logLevel')}</span>
        <select id="log-level" class="s-select" value={logLevel}
          onchange={(e) => onPatch({ logLevel: (e.target as HTMLSelectElement).value as LogLevel })}>
          <option value="off">{$t('settings.logOff')}</option>
          <option value="error">{$t('settings.logError')}</option>
          <option value="warning">{$t('settings.logWarning')}</option>
          <option value="debug">{$t('settings.logDebug')}</option>
        </select>
      </div>
      <div class="s-row">
        <span class="s-label">{$t('settings.logFolder')}</span>
        {#if isAndroid}
          <!-- App-private path — no file manager can reach it, so "open" is useless there. -->
          <Button variant="standard" size="sm" onclick={shareLogFile}>{$t('settings.shareLog')}</Button>
        {:else}
          <Button variant="standard" size="sm" onclick={openLogFolder}>{$t('settings.openLogFolder')}</Button>
        {/if}
      </div>
      {#if logPath}
        <!-- Always visible: if nothing can open it, the user can still reach the file by hand. -->
        <p class="log-path">{logPath}</p>
      {/if}
      {#if logOpenError}
        <p class="s-err">{logOpenError}</p>
      {/if}
    </div>
  {/if}
{/snippet}

{#snippet headerActions()}
  <Button variant="standard" icon="info" onclick={() => (aboutOpen = true)}>{$t('about.button')}</Button>
{/snippet}

<div class="spv2">
  <PanelShell variant="compact" title={$t('nav.settings')} {toolbar} {body} {headerActions} />
</div>

<AboutDialog bind:open={aboutOpen} />
<!-- Sibling of the shell like AboutDialog: the shell's backdrop-filter makes it the containing
     block for fixed descendants and its overflow: hidden would clip them to the panel box; out
     here the overlay covers the whole panels layer. -->
{#if showLogPicker}
  <LogFilePicker files={logFiles} onPick={sharePickedLog} onClose={() => (showLogPicker = false)} />
{/if}
{#if userMapsOpen}
  <UserMapsDialog onClose={() => (userMapsOpen = false)} />
{/if}

<style>
  .settabs { width: 100%; }
  .settabs :global(.seg) { display: flex; width: 100%; }

  .s-group { padding-top: 2px; }
  .s-group + .s-group { border-top: 1px solid #373737; margin-top: 10px; padding-top: 8px; }

  .s-head {
    margin: 0 0 6px 0;
    font-size: 11px;
    font-weight: 600;
    color: #37a8db;
    text-transform: uppercase;
    letter-spacing: 0.5px;
  }

  .s-row {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 8px;
    padding: 6px 0;
  }
  .s-row-stack { flex-direction: column; align-items: stretch; gap: 6px; }
  .s-disabled { opacity: 0.4; pointer-events: none; }
  /* Disabled controls whose row keeps its tooltip. */
  .s-inactive { opacity: 0.4; }
  .s-level { display: flex; align-items: center; gap: 8px; }
  .s-level-auto { color: #f5a623; font-size: 11px; white-space: nowrap; }
  .s-indent { padding-left: 16px; }

  .s-label { font-size: 12px; color: #e0e0e0; }
  .s-err { font-size: 11px; color: #d40000; }
  /* Selectable so the path can be copied when nothing on the system can open it. */
  .log-path {
    font-size: 11px;
    color: #949494;
    margin: -4px 0 0;
    word-break: break-all;
    user-select: text;
  }
  /* Read-only value display (not an input) — matches the locked-field look without being editable. */
  .s-readout {
    flex: 1 1 auto;
    min-width: 0;
    display: flex;
    align-items: center;
    height: 28px;
    padding: 0 8px;
    background: #2a2a2a;
    border: 1px solid #3a3a3a;
    border-radius: 4px;
    color: #cfcfcf;
    font-size: 12px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .s-label-disabled { opacity: 0.45; }
  .s-loc { display: flex; align-items: center; gap: 8px; }
  .s-loc-coords { font-size: 11px; color: #949494; font-variant-numeric: tabular-nums; white-space: nowrap; }

  /* Form controls match the md button height (28px) — consistent with the rest of the framework. */
  .s-select,
  .s-input {
    height: 28px;
    padding: 0 8px;
    background: #434343;
    border: 1px solid #555;
    border-radius: 4px;
    color: #e0e0e0;
    font-size: 12px;
  }
  .s-select { min-width: 80px; }

  .path-picker-row { display: flex; gap: 6px; align-items: center; }
  .custom-maps-status { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; }
  .path-input { flex: 1; min-width: 0; }

  /* Inline hint text (Cesium token, airspace key, update check) — bumped up a touch so it's actually readable. */
  .cesium-hint {
    font-size: 11px;
    color: #9a9a9a;
    line-height: 1.45;
    margin: 4px 0 0 0;
  }
  .cesium-hint a { color: #37a8db; }

  .cache-bar-container { display: flex; align-items: center; gap: 6px; padding: 4px 0 2px 0; }
  .cache-bar-track { flex: 1; height: 6px; background: #333; border-radius: 3px; overflow: hidden; }
  .cache-bar-fill { height: 100%; background: #37a8db; border-radius: 3px; transition: width 0.3s ease; }
  .cache-bar-fill.cache-bar-warning { background: #e8a317; }
  .cache-bar-label { font-size: 9px; color: #888; white-space: nowrap; }
  .cache-inline { display: flex; align-items: center; gap: 8px; }

  .widget-toggle-group { display: flex; align-items: center; gap: 8px; }
  .widget-panel-indicator { font-size: 9px; color: #888; min-width: 38px; text-align: right; }
  .api-status { flex-wrap: wrap; }
  .api-status .s-hint { font-family: Consolas, 'Courier New', monospace; font-size: 0.78em; color: #949494; word-break: break-all; }
  .api-status.api-error .s-hint { color: #d40000; }
</style>
