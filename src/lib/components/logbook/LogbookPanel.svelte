<!--
  SPDX-License-Identifier: GPL-3.0-or-later
  Copyright (C) 2026 Marc Hoffmann (b14ckyy)
-->

<script lang="ts">
  // Flight Logbook on the panel framework (docs/active/PANEL_FRAMEWORK.md), three variants: info (flight card),
  // compact (flight or battery list), advanced (list + FlightDetail 1:2; the Battery Manager uses it as one wide
  // column with its own split).
  import { untrack } from 'svelte';
  import { t } from 'svelte-i18n';
  import { get } from 'svelte/store';
  import { settings, type InterfaceSettings } from '$lib/stores/settings';
  import {
    buildFlightTree,
    formatDurationSec,
    formatFlightDateTime,
    flightTzLabel,
    type BlackboxImportProgress,
    type BlackboxFileInfo,
    type Flight,
    type FlightSummary,
    type FlightTree,
    type LogbookSortMode,
    vehicleDbList,
  } from '$lib/stores/flightlog';
  import PanelShell, { type PanelVariant } from '$lib/components/panel/PanelShell.svelte';
  import Button from '$lib/components/panel/Button.svelte';
  import { flightListMarker } from './FlightRow.svelte';
  import { convertDistance, formatConverted } from '$lib/utils/units';
  import { longPress } from '$lib/actions/longPress';
  import FlightDetail from './FlightDetail.svelte';
  import BatteryManager from './BatteryManager.svelte';
  import { batteryManagerOpen } from '$lib/stores/batteryManager';
  import VehicleManager from './VehicleManager.svelte';
  import { vehicleManagerOpen, vehicleLibraryChanged } from '$lib/stores/vehicleManager';
  import { isMobile } from '$lib/platform';

  let {
    flightLoggingEnabled,
    dbIncompatible = null,
    logbookMinimized,
    logbookLoading,
    blackboxImporting,
    blackboxImportProgress,
    flightSummaries,
    selectedFlight,
    selectedFlightId,
    selectedFlightTrackCount,
    interfaceSettings = { speedUnit: 'kmh', altitudeUnit: 'm', distanceUnit: 'metric', verticalSpeedUnit: 'ms', temperatureUnit: 'c' },
    selectedFlightNotes = $bindable(),
    weatherTempC = $bindable(),
    weatherWindMs = $bindable(),
    weatherWindDir = $bindable(),
    weatherDesc = $bindable(),
    weatherEditing = $bindable(),
    onExpand,
    onLoadLogbook,
    onImport,
    onSelectFlight,
    onSaveNotes,
    onSaveWeather,
    onSaveCraftName,
    onSavePlatformType,
    onSavePilot,
    onDeleteFlight,
    onExportFlights,
    onDeleteFlights,
    onExportBlackbox,
    onDeleteBlackbox,
    blackboxFileInfo = null,
    onExportTrack,
    dbPath,
    fileMode = null,
    canOpenLog = false,
    onOpenLog = () => {},
    onImportOpened = () => {},
    onCloseOpened = () => {},
    onImportOpenedFlight = (_id: number) => {},
    onDismissOpenedFlight = (_id: number) => {},
  }: {
    flightLoggingEnabled: boolean;
    /** Set when the flight DB was written by a NEWER Kite (the `db-newer:` open error) — the
     *  logbook is disabled until a matching Kite version is installed; the raw error rides
     *  along as the technical detail line. */
    dbIncompatible?: string | null;
    logbookMinimized: boolean;
    logbookLoading: boolean;
    blackboxImporting: boolean;
    blackboxImportProgress: BlackboxImportProgress | null;
    flightSummaries: FlightSummary[];
    selectedFlight: Flight | null;
    selectedFlightId: number | null;
    selectedFlightTrackCount: number;
    interfaceSettings?: InterfaceSettings;
    selectedFlightNotes: string;
    weatherTempC: string;
    weatherWindMs: string;
    weatherWindDir: string;
    weatherDesc: string;
    weatherEditing: boolean;
    onExpand?: () => void;
    onLoadLogbook: () => void;
    onImport: () => void;
    onSelectFlight: (id: number) => void;
    onSaveNotes: () => void;
    onSaveWeather: () => void;
    onSaveCraftName: (name: string) => void;
    onSavePlatformType: (platformType: number) => void;
    onSavePilot: (pilotName: string, pilotId: string) => void;
    onDeleteFlight: () => void;
    onExportFlights: (ids: number[]) => void;
    onDeleteFlights: (ids: number[]) => void;
    onExportBlackbox: () => void;
    onDeleteBlackbox: () => void;
    /** The selected flight's stored original blackbox file (filename + size), or null — accurate BLOB
     *  presence supplied by the parent. Gates the export button + the inline delete button/size. */
    blackboxFileInfo?: BlackboxFileInfo | null;
    onExportTrack: () => void;
    /** Flight DB directory the detail view's lookups run against (main DB, or the scratch dir of an
     *  opened file). */
    dbPath: string;
    /** A log opened WITHOUT import (Dev-Docs active/OPEN_LOG_WITHOUT_IMPORT.md): the panel shows
     *  that file's flights read-only, with Import-into-logbook / Close instead of the normal
     *  import/export groups. */
    fileMode?: { fileNames: string[] } | null;
    /** Desktop only — the Open button (mobile stores no originals and cannot run the decoder). */
    canOpenLog?: boolean;
    onOpenLog?: () => void;
    onImportOpened?: () => void;
    onCloseOpened?: () => void;
    /** Detail-view actions on ONE opened flight: real import of just that one / dismiss it. */
    onImportOpenedFlight?: (id: number) => void;
    onDismissOpenedFlight?: (id: number) => void;
  } = $props();

  // Panel title in opened-file mode: the one file name, or "N files".
  const fileModeTitle = $derived(
    fileMode
      ? fileMode.fileNames.length === 1
        ? fileMode.fileNames[0]
        : $t('logbook.openedFiles', { values: { count: fileMode.fileNames.length } })
      : $t('logbook.title'),
  );

  const SORT_MODES: LogbookSortMode[] = [
    'aircraft-location-date', 'location-date-aircraft', 'date-location-aircraft', 'aircraft-date-location',
  ];
  const storedSortMode = get(settings).logbookSortMode;
  const initialSortMode = SORT_MODES.includes(storedSortMode) ? storedSortMode : SORT_MODES[0];
  let logbookSortMode = $state<LogbookSortMode>(initialSortMode);
  let logbookTreeOpenTop = $state<Set<string>>(new Set());
  let logbookTreeOpenSecond = $state<Set<string>>(new Set());
  let prevLogbookSortMode = $state<LogbookSortMode>(initialSortMode);
  let searchQuery = $state('');
  // Ticks survive a changed search; ids of flights that are gone do not count.
  let selectMode = $state(false);
  let tickedIds = $state<Set<number>>(new Set());
  const multiSelectedIds = $derived.by<Set<number>>(() => {
    if (fileMode) return new Set<number>();
    const known = new Set(flightSummaries.map((f) => f.id));
    return new Set([...tickedIds].filter((id) => known.has(id)));
  });
  const selecting = $derived(selectMode && !fileMode);

  const hasMultiSelection = $derived(multiSelectedIds.size > 0);

  function setSelectMode(on: boolean) {
    selectMode = on;
    if (!on) tickedIds = new Set();
  }

  function setTicked(ids: number[], on: boolean) {
    const next = new Set(multiSelectedIds);
    for (const id of ids) {
      if (on) next.add(id);
      else next.delete(id);
    }
    tickedIds = next;
  }

  function handleFlightClick(id: number, event: MouseEvent) {
    if (fileMode) {
      onSelectFlight(id);
    } else if (selectMode || event.ctrlKey || event.metaKey) {
      selectMode = true;
      setTicked([id], !multiSelectedIds.has(id));
    } else {
      onSelectFlight(id);
    }
  }

  function handleFlightLongPress(id: number) {
    if (fileMode) return;
    selectMode = true;
    setTicked([id], true);
  }

  function isMultiSelected(id: number): boolean {
    return multiSelectedIds.has(id);
  }

  type TickState = 'none' | 'some' | 'all';
  function tickState(ids: number[]): TickState {
    const n = ids.filter((id) => multiSelectedIds.has(id)).length;
    return n === 0 ? 'none' : n === ids.length ? 'all' : 'some';
  }

  function toggleTicked(ids: number[]) {
    setTicked(ids, tickState(ids) !== 'all');
  }

  const hasBlackboxFile = $derived(
    selectedFlight != null && !hasMultiSelection && blackboxFileInfo != null
  );

  // null until the first read, so the tree waits instead of listing every flight as unknown; not read while
  // the Vehicle Manager is open (closing it reads again). Never without flights: at start that would open
  // the database on the main thread ahead of the schema upgrade.
  let vehicleNames = $state<Map<number, string> | null>(null);
  let vehicleNamesPath: string | null = null;
  $effect(() => {
    void $vehicleLibraryChanged;
    if (flightSummaries.length === 0 || $vehicleManagerOpen) return;
    const path = dbPath;
    if (path !== vehicleNamesPath) vehicleNames = null;
    vehicleNamesPath = path;
    void vehicleDbList(path)
      .then((list) => { if (path === dbPath) vehicleNames = new Map(list.map((v) => [v.id, v.name])); })
      .catch((e) => {
        console.warn('[logbook] vehicle names failed', e);
        if (path === dbPath && vehicleNames === null) vehicleNames = new Map();
      });
  });

  // Closing the Vehicle Manager or a library change elsewhere (end-of-flight dialog, UAV Info) can relink flights.
  let vehicleManagerWasOpen = false;
  let seenLibraryChange = get(vehicleLibraryChanged);
  $effect(() => {
    const open = $vehicleManagerOpen;
    const n = $vehicleLibraryChanged;
    const reload = (vehicleManagerWasOpen && !open) || n !== seenLibraryChange;
    vehicleManagerWasOpen = open;
    seenLibraryChange = n;
    if (reload) untrack(() => onLoadLogbook());
  });

  const filteredSummaries = $derived.by<FlightSummary[]>(() => {
    const q = searchQuery.trim().toLowerCase();
    if (!q) return flightSummaries;
    // "#170" finds exactly that flight; a bare number matches the flight id as well as the text fields.
    const idQuery = /^#?\d+$/.test(q) ? Number(q.replace('#', '')) : null;
    if (idQuery != null && q.startsWith('#')) return flightSummaries.filter((f) => f.id === idQuery);
    return flightSummaries.filter((f) => {
      if (f.id === idQuery) return true;
      const craft = (f.craft_name || '').toLowerCase();
      const vehicle = (f.vehicle_id != null ? vehicleNames?.get(f.vehicle_id) ?? '' : '').toLowerCase();
      const location = (f.location_name || '').toLowerCase();
      const date = (f.start_time || '').toLowerCase();
      const notes = (f.notes || '').toLowerCase();
      return craft.includes(q) || vehicle.includes(q) || location.includes(q) || date.includes(q) || notes.includes(q);
    });
  });

  const flightTree = $derived<FlightTree>(
    buildFlightTree(vehicleNames ? filteredSummaries : [], logbookSortMode, {
      vehicleNames: vehicleNames ?? new Map(),
      unknownAircraft: $t('logbook.unknownAircraft'),
      unknownLocation: $t('logbook.unknownLocation'),
    }),
  );

  // Shell variant for the flight view (the battery library is its own panel — BatteryManager).
  const fullView = $derived(selectedFlight != null && !selecting);
  const minimizedInfo = $derived(flightLoggingEnabled && logbookMinimized && selectedFlight != null);
  const flightDetailColumn = $derived(fullView);
  const variant = $derived<PanelVariant>(
    minimizedInfo ? 'info' : (fullView ? 'advanced' : 'compact')
  );

  // When a flight becomes selected (e.g. jumped to from a battery's linked-flights list), expand
  // the tree groups that contain it so the highlighted row is actually visible. Reads the open
  // sets untracked so it only fires on selection/tree changes, not when the user toggles a group.
  $effect(() => {
    const fid = selectedFlightId;
    const tree = flightTree;
    if (fid == null) return;
    let topId: string | null = null;
    let secondId: string | null = null;
    for (const top of tree.groups) {
      for (const second of top.children) {
        if (second.flights.some((f) => f.id === fid)) {
          topId = treeTopId(top.key);
          secondId = treeSecondId(top.key, second.key);
          break;
        }
      }
      if (topId) break;
    }
    if (!topId || !secondId) return;
    const tId = topId, sId = secondId;
    untrack(() => {
      if (!logbookTreeOpenTop.has(tId)) {
        const n = new Set(logbookTreeOpenTop); n.add(tId); logbookTreeOpenTop = n;
      }
      if (!logbookTreeOpenSecond.has(sId)) {
        const n = new Set(logbookTreeOpenSecond); n.add(sId); logbookTreeOpenSecond = n;
      }
    });
  });

  $effect(() => {
    if (prevLogbookSortMode === logbookSortMode) return;
    prevLogbookSortMode = logbookSortMode;
    settings.patch({ logbookSortMode });
    logbookTreeOpenTop = new Set();
    logbookTreeOpenSecond = new Set();
  });

  function treeTopId(topKey: string): string {
    return `${logbookSortMode}::${topKey}`;
  }

  function treeSecondId(topKey: string, secondKey: string): string {
    return `${treeTopId(topKey)}::${secondKey}`;
  }

  function isTopOpen(topKey: string): boolean {
    return logbookTreeOpenTop.has(treeTopId(topKey));
  }

  function isSecondOpen(topKey: string, secondKey: string): boolean {
    return logbookTreeOpenSecond.has(treeSecondId(topKey, secondKey));
  }

  function toggleTop(topKey: string) {
    const id = treeTopId(topKey);
    const nextTop = new Set(logbookTreeOpenTop);
    const nextSecond = new Set(logbookTreeOpenSecond);
    if (nextTop.has(id)) {
      nextTop.delete(id);
      for (const secondId of nextSecond) {
        if (secondId.startsWith(`${id}::`)) {
          nextSecond.delete(secondId);
        }
      }
    } else {
      nextTop.add(id);
    }
    logbookTreeOpenTop = nextTop;
    logbookTreeOpenSecond = nextSecond;
  }

  function toggleSecond(topKey: string, secondKey: string) {
    const id = treeSecondId(topKey, secondKey);
    const next = new Set(logbookTreeOpenSecond);
    if (next.has(id)) {
      next.delete(id);
    } else {
      next.add(id);
    }
    logbookTreeOpenSecond = next;
  }

  // Scroll the selected flight row into view (e.g. after jumping from a battery / its group was
  // just auto-expanded). `block: 'nearest'` is a no-op when it's already visible.
  function revealSelected(node: HTMLElement, isSel: boolean) {
    if (isSel) node.scrollIntoView({ block: 'nearest' });
    return { update(s: boolean) { if (s) node.scrollIntoView({ block: 'nearest' }); } };
  }

  // Per-group aggregate distance (unit-aware), for the tree-header stats.
  function fmtGroupDist(m: number): string {
    const c = convertDistance(m, interfaceSettings.distanceUnit);
    return formatConverted(c, c.unit === 'm' || c.unit === 'ft' ? 0 : 1);
  }
</script>

{#snippet leftGroup()}
  <div class="tb-left">
    <Button variant="standard" icon="drone" onclick={() => vehicleManagerOpen.set(true)}>{$t('vehicleMgr.toVehicles')}</Button>
    <Button variant="standard" icon="battery" onclick={() => batteryManagerOpen.set(true)}>{$t('batteryMgr.toBatteries')}</Button>
  </div>
{/snippet}

{#snippet importGroup()}
  <div class="tb-right">
    {#if fileMode}
      <!-- Opened-file mode: the real import runs the standard parser from the raw file into the
           main DB (duplicate check + linking apply there), Close discards the scratch store. -->
      <Button variant="data" icon="import" disabled={blackboxImporting || !!dbIncompatible} onclick={onImportOpened}>
        {blackboxImporting ? $t('logbook.importing') : $t('logbook.importOpened')}
      </Button>
      <Button variant="standard" icon="close" disabled={blackboxImporting} onclick={onCloseOpened}>
        {$t('logbook.closeOpened')}
      </Button>
    {:else}
      {#if canOpenLog}
        <Button variant="standard" icon="folder" disabled={blackboxImporting || !!dbIncompatible} onclick={onOpenLog} title={$t('logbook.openLogTip')}>
          {$t('logbook.openLog')}
        </Button>
      {/if}
      <!-- Every format imports on every platform (parsed in-process; see LOG_IMPORT_EXTS in helpers/fileDrop). -->
      <Button variant="data" icon="import" disabled={blackboxImporting || !!dbIncompatible} onclick={onImport}>
        {blackboxImporting ? $t('logbook.importing') : $t('logbook.import')}
      </Button>
    {/if}
  </div>
{/snippet}

{#snippet sortSelect()}
  <select class="setting-select" bind:value={logbookSortMode} title={$t('logbook.sortMode')} aria-label={$t('logbook.sortMode')}>
    <option value="aircraft-location-date">{$t('logbook.sortAircraftLocationDate')}</option>
    <option value="location-date-aircraft">{$t('logbook.sortLocationDateAircraft')}</option>
    <option value="date-location-aircraft">{$t('logbook.sortDateLocationAircraft')}</option>
    <option value="aircraft-date-location">{$t('logbook.sortAircraftDateLocation')}</option>
  </select>
{/snippet}

{#snippet mainToolbar()}
  <div class="lbv2-toolstack">
    <div class="setting-row">
      <input
        type="text"
        class="setting-input logbook-search-input"
        placeholder={$t('logbook.searchPlaceholder')}
        bind:value={searchQuery}
      />
      {#if searchQuery}
        <button class="logbook-search-clear" onclick={() => searchQuery = ''} title={$t('logbook.searchClear')}>✕</button>
      {/if}
      {#if !fileMode && flightLoggingEnabled && !dbIncompatible && flightSummaries.length > 0}
        <Button variant="mode" icon="check" active={selecting} title={$t('logbook.selectTip')} onclick={() => setSelectMode(!selectMode)}>
          {selecting ? $t('logbook.selectDone') : $t('logbook.select')}
        </Button>
      {/if}
    </div>

    {#if selecting}
      <div class="logbook-toolbtns">
        <div class="tb-left">
          <Button variant="standard" onclick={() => setTicked(filteredSummaries.map((f) => f.id), true)}>{$t('logbook.selectAll')}</Button>
          <Button variant="standard" disabled={!hasMultiSelection} onclick={() => { tickedIds = new Set(); }}>{$t('logbook.selectNone')}</Button>
        </div>
        <div class="tb-right">
          <Button variant="danger" icon="delete" disabled={!hasMultiSelection} onclick={() => onDeleteFlights([...multiSelectedIds])}>
            {$t('logbook.selectDelete')}{#if hasMultiSelection} ({multiSelectedIds.size}){/if}
          </Button>
          <Button variant="data" icon="export" disabled={!hasMultiSelection} onclick={() => onExportFlights([...multiSelectedIds])}>
            {$t('logbook.exportKflight')}{#if hasMultiSelection} ({multiSelectedIds.size}){/if}
          </Button>
        </div>
      </div>
    {:else}
      <div class="logbook-toolbtns">
        {@render leftGroup()}
        {@render importGroup()}
      </div>
    {/if}
  </div>
{/snippet}

{#snippet tickBox(state: TickState)}
  <span class="lb-tick" class:on={state === 'all'} class:some={state === 'some'}>
    {#if state === 'all'}✓{:else if state === 'some'}–{/if}
  </span>
{/snippet}

<!-- An opened file edits nothing: Dismiss takes the delete's place at the far right. -->
{#snippet detailActions()}
  {#if fileMode}
    <Button variant="data" icon="export" onclick={onExportTrack}>{$t('logbook.exportTrack')}</Button>
    <Button variant="danger" icon="close" onclick={() => { if (selectedFlight) onDismissOpenedFlight(selectedFlight.id); }}>{$t('logbook.dismissOpenedFlight')}</Button>
  {:else}
    <!-- A mobile database never stores the original log, so there is nothing to export. -->
    {#if !isMobile}
      <Button variant="data" icon="export" disabled={!hasBlackboxFile} onclick={onExportBlackbox}>
        {$t('logbook.exportBlackbox')}
      </Button>
    {/if}
    <Button variant="data" icon="export" disabled={selectedFlightId == null} onclick={() => { if (selectedFlightId != null) onExportFlights([selectedFlightId]); }}>
      {$t('logbook.exportKflight')}
    </Button>
    <Button variant="data" icon="export" onclick={onExportTrack}>{$t('logbook.exportTrack')}</Button>
    <Button variant="danger" icon="delete" onclick={onDeleteFlight} title={$t('logbook.deleteFlight')} />
  {/if}
{/snippet}

{#snippet mainBody()}
  {#if dbIncompatible}
    <!-- The flight DB is from a NEWER Kite (downgrade guard, `db-newer:` marker) — nothing is
         read or written until a matching version is installed; the file stays untouched. -->
    <div class="panel-empty">
      <span class="panel-empty-icon">⊘</span>
      <span>{$t('logbook.dbNewer')}</span>
      <span class="db-newer-detail">{dbIncompatible}</span>
    </div>
  {:else if !flightLoggingEnabled}
    <div class="panel-empty">
      <span class="panel-empty-icon">⊘</span>
      <span>{$t('logbook.disabled')}</span>
    </div>
  {:else}
    {#if blackboxImportProgress}
      <div class="logbook-progress">
        <div class="logbook-progress-head">
          <span>{$t('logbook.importProgress')}</span>
          <span>{blackboxImportProgress.progress}%</span>
        </div>
        <div class="logbook-progress-bar">
          <div class="logbook-progress-fill" style={`width: ${blackboxImportProgress.progress}%`}></div>
        </div>
        <div class="logbook-progress-message">{blackboxImportProgress.message}</div>
      </div>
    {/if}

    {#if flightSummaries.length === 0}
      <div class="panel-empty">
        <span class="panel-empty-icon">🗂</span>
        <span>{$t('logbook.empty')}</span>
      </div>
    {:else if filteredSummaries.length === 0}
      <div class="panel-empty">
        <span class="panel-empty-icon">🔍</span>
        <span>{$t('logbook.noResults')}</span>
      </div>
    {:else}
      <div class="logbook-list">
        {#each flightTree.groups as top}
          {@const topIds = top.children.flatMap((c) => c.flights.map((f) => f.id))}
          <div class="logbook-tree-node">
            <div class="logbook-tree-head">
              {#if selecting}
                <button class="lb-group-tick" title={$t('logbook.selectGroup')} onclick={() => toggleTicked(topIds)}>
                  {@render tickBox(tickState(topIds))}
                </button>
              {/if}
              <button class="logbook-tree-toggle logbook-tree-toggle-top" onclick={() => toggleTop(top.key)}>
                <span class="logbook-tree-caret">{isTopOpen(top.key) ? '▾' : '▸'}</span>
                <span class="logbook-tree-label">{top.label}</span>
                <span class="logbook-tree-stats">{formatDurationSec(top.sum_duration_sec)}{#if top.sum_distance_m > 0} · {fmtGroupDist(top.sum_distance_m)}{/if}</span>
                <span class="logbook-tree-count">{top.flight_count}</span>
              </button>
            </div>

            {#if isTopOpen(top.key)}
              <div class="logbook-tree-children">
                {#each top.children as second}
                  {@const secondIds = second.flights.map((f) => f.id)}
                  <div class="logbook-tree-node">
                    <div class="logbook-tree-head logbook-tree-head-second">
                      {#if selecting}
                        <button class="lb-group-tick" title={$t('logbook.selectGroup')} onclick={() => toggleTicked(secondIds)}>
                          {@render tickBox(tickState(secondIds))}
                        </button>
                      {/if}
                      <button class="logbook-tree-toggle logbook-tree-toggle-second" onclick={() => toggleSecond(top.key, second.key)}>
                        <span class="logbook-tree-caret">{isSecondOpen(top.key, second.key) ? '▾' : '▸'}</span>
                        <span class="logbook-tree-label">{second.label}</span>
                        <span class="logbook-tree-stats">{formatDurationSec(second.sum_duration_sec)}{#if second.sum_distance_m > 0} · {fmtGroupDist(second.sum_distance_m)}{/if}</span>
                        <span class="logbook-tree-count">{second.flights.length}</span>
                      </button>
                    </div>

                    {#if isSecondOpen(top.key, second.key)}
                      <div class="logbook-tree-flights">
                        {#each second.flights as f}
                          <button
                            class="logbook-item"
                            class:selected={selectedFlightId === f.id && !hasMultiSelection}
                            class:multi-selected={isMultiSelected(f.id)}
                            class:ticking={selecting}
                            onclick={(e) => handleFlightClick(f.id, e)}
                            use:longPress={() => handleFlightLongPress(f.id)}
                            use:revealSelected={selectedFlightId === f.id && !hasMultiSelection}
                          >
                            {#if selecting}{@render tickBox(isMultiSelected(f.id) ? 'all' : 'none')}{/if}
                            <div class="logbook-item-text">
                              <div class="logbook-item-title">{flightListMarker(f)}{formatFlightDateTime(f.start_time, f.utc_offset_min)} <span class="logbook-item-tz">{flightTzLabel(f.utc_offset_min)}</span> <span class="logbook-item-id">#{f.id}</span></div>
                              <div class="logbook-item-meta">
                                <span>{f.craft_name || $t('logbook.unnamedCraft')}</span>
                                <span>{f.location_name || $t('logbook.unknownLocation')}</span>
                                <span>{formatDurationSec(f.duration_sec)}</span>
                              </div>
                            </div>
                          </button>
                        {/each}
                      </div>
                    {/if}
                  </div>
                {/each}
              </div>
            {/if}
          </div>
        {/each}
      </div>
    {/if}
  {/if}
{/snippet}

{#snippet infoBody()}
  <!-- svelte-ignore a11y_click_events_have_key_events -->
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="lbv2-mini" onclick={() => onExpand?.()}>
    {#if selectedFlight}
      <FlightDetail
        flight={selectedFlight}
        trackCount={selectedFlightTrackCount}
        minimized={true}
        {interfaceSettings}
        bind:notes={selectedFlightNotes}
        bind:weatherEditing
        bind:weatherTempC
        bind:weatherWindMs
        bind:weatherWindDir
        bind:weatherDesc
        {onSaveNotes}
        {onSaveWeather}
        {onSaveCraftName}
        {onSavePlatformType}
        {onSavePilot}
        {dbPath}
        readOnly={fileMode != null}
      />
    {/if}
  </div>
{/snippet}

{#snippet flightDetail()}
  <div class="lbv2-detailwrap">
    {#if selectedFlight}
      <FlightDetail
        flight={selectedFlight}
        trackCount={selectedFlightTrackCount}
        {interfaceSettings}
        bind:notes={selectedFlightNotes}
        bind:weatherEditing
        bind:weatherTempC
        bind:weatherWindMs
        bind:weatherWindDir
        bind:weatherDesc
        {onSaveNotes}
        {onSaveWeather}
        {onSaveCraftName}
        {onSavePlatformType}
        {onSavePilot}
        blackboxFile={hasMultiSelection ? null : blackboxFileInfo}
        {onDeleteBlackbox}
        {dbPath}
        onVehicleChanged={onLoadLogbook}
        readOnly={fileMode != null}
        onImportOpenedFlight={() => onImportOpenedFlight(selectedFlight.id)}
      />
    {/if}
  </div>
{/snippet}

{#if $vehicleManagerOpen}
  <VehicleManager onBack={() => vehicleManagerOpen.set(false)} />
{:else if $batteryManagerOpen}
  <BatteryManager onBack={() => batteryManagerOpen.set(false)} />
{:else}
  <div class="lbv2">
    <PanelShell
      {variant}
      title={fileModeTitle}
      headerActions={variant === 'info' ? undefined : sortSelect}
      body={variant === 'info' ? infoBody : mainBody}
      toolbar={variant === 'info' ? undefined : mainToolbar}
      detail={flightDetailColumn ? flightDetail : undefined}
      detailActions={flightDetailColumn ? detailActions : undefined}
    />
  </div>
{/if}

<style>
  /* The shell + its embedded list/detail/subviews are all reachable from this wrapper, so the
     few cross-component frame overrides below stay scoped to this panel. */

  /* The tree list sits directly in the shell's framed field → drop its own frame/max-height. */
  .lbv2 :global(.logbook-list) {
    max-height: none;
    border: none;
    background: none;
    padding: 0;
    overflow: visible;
  }
  /* FlightDetail brings its own frame; the shell field already frames the detail column. */
  .lbv2 :global(.logbook-detail) {
    border: none;
    background: none;
    padding: 0;
    max-height: none;
    overflow: visible;
  }

  .lbv2-mini {
    cursor: pointer;
  }
  .lbv2-detailwrap {
    height: 100%;
  }

  .panel-empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 8px;
    padding: 32px 0;
    color: #555;
    font-size: 12px;
  }

  .panel-empty-icon {
    font-size: 28px;
    opacity: 0.4;
  }

  /* Technical detail under the db-newer notice (the raw open error, incl. both versions). */
  .db-newer-detail {
    color: #777;
    font-size: 10px;
    max-width: 90%;
    text-align: center;
    word-break: break-word;
  }

  .logbook-search-input {
    flex: 1;
    min-width: 0;
  }

  .logbook-search-clear {
    background: none;
    border: none;
    color: #777;
    cursor: pointer;
    font-size: 13px;
    padding: 2px 4px;
    line-height: 1;
    flex-shrink: 0;
  }

  .logbook-search-clear:hover {
    color: #e0e0e0;
  }

  /* The toolbar slot is a flex row; stack our rows (sort · search · buttons) full-width so each
     fills the panel and aligns with the list field below. */
  .lbv2-toolstack {
    display: flex;
    flex-direction: column;
    gap: 6px;
    width: 100%;
  }

  /* Toolbar button row — left group + import/export, wraps gracefully at narrow widths. */
  .logbook-toolbtns {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 6px;
  }
  .tb-left { display: flex; align-items: center; gap: 6px; flex-wrap: wrap; }
  .tb-right { display: flex; align-items: center; gap: 6px; flex-wrap: wrap; justify-content: flex-end; }

  .setting-row {
    display: flex;
    justify-content: space-between;
    align-items: center;
    flex-wrap: wrap;
    gap: 6px;
  }

  /* Form controls match the md button height (28px) so toolbars align cleanly (no vertical jog). */
  .setting-select {
    height: 28px;
    padding: 0 8px;
    background: #434343;
    border: 1px solid #555;
    border-radius: 4px;
    color: #e0e0e0;
    font-size: 12px;
    min-width: 70px;
  }

  .setting-input {
    height: 28px;
    padding: 0 8px;
    background: #434343;
    border: 1px solid #555;
    border-radius: 4px;
    color: #e0e0e0;
    font-size: 12px;
  }

  .logbook-tree-node {
    margin-bottom: 4px;
  }

  .logbook-tree-toggle {
    width: 100%;
    text-align: left;
    border: 1px solid #555;
    border-radius: 4px;
    background: #353535;
    color: #ddd;
    cursor: pointer;
    display: grid;
    grid-template-columns: 14px minmax(0, 1fr) auto auto;
    align-items: center;
    gap: 6px;
    padding: 7px 7px;
  }

  .logbook-tree-toggle:hover {
    border-color: #37a8db;
  }

  .logbook-tree-toggle-top {
    font-size: 12px;
    font-weight: 600;
  }

  .logbook-tree-toggle-second {
    font-size: 11px;
    background: #303030;
  }

  .logbook-tree-head {
    display: flex;
    align-items: stretch;
    gap: 4px;
  }
  .logbook-tree-head .logbook-tree-toggle {
    flex: 1;
    min-width: 0;
  }
  .logbook-tree-head-second {
    margin-top: 4px;
    margin-left: 12px;
  }

  /* Wide enough for a finger; the box inside stays small. */
  .lb-group-tick {
    flex: 0 0 30px;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 0;
    border: 1px solid #555;
    border-radius: 4px;
    background: #303030;
    cursor: pointer;
  }
  .lb-group-tick:hover {
    border-color: #37a8db;
  }

  .lb-tick {
    flex: 0 0 16px;
    width: 16px;
    height: 16px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    border: 1px solid #777;
    border-radius: 3px;
    background: #2e2e2e;
    color: #fff;
    font-size: 12px;
    font-weight: 700;
    line-height: 1;
  }
  .lb-tick.on,
  .lb-tick.some {
    border-color: #37a8db;
    background: #37a8db;
  }

  .logbook-tree-children {
    margin-top: 3px;
  }

  .logbook-tree-flights {
    margin-top: 4px;
    margin-left: 24px;
    width: calc(100% - 24px);
  }

  .logbook-tree-caret {
    color: #9cc6d9;
    font-size: 11px;
    line-height: 1;
  }

  .logbook-tree-label {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .logbook-tree-stats {
    font-size: 10px;
    color: #8a9aa3;
    white-space: nowrap;
    font-variant-numeric: tabular-nums;
  }

  .logbook-tree-count {
    font-size: 10px;
    color: #8fb4c5;
    background: rgba(55, 168, 219, 0.12);
    border: 1px solid rgba(55, 168, 219, 0.32);
    border-radius: 999px;
    padding: 1px 6px;
  }

  .logbook-item {
    width: 100%;
    text-align: left;
    border: 1px solid #555;
    border-radius: 4px;
    background: #383838;
    color: #ddd;
    margin-bottom: 4px;
    padding: 8px 6px;
    cursor: pointer;
  }

  .logbook-item.ticking {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .logbook-item-text {
    min-width: 0;
  }

  .logbook-item:hover {
    border-color: #37a8db;
  }

  .logbook-item.selected {
    border-color: #37a8db;
    background: rgba(55, 168, 219, 0.18);
  }

  .logbook-item.multi-selected {
    border-color: #37a8db;
    background: rgba(55, 168, 219, 0.12);
    outline: 1px solid rgba(55, 168, 219, 0.4);
    outline-offset: -1px;
  }

  .logbook-item-title {
    font-size: 12px;
    color: #fff;
    font-weight: 600;
  }

  .logbook-item-id {
    font-size: 10px;
    font-weight: 400;
    color: #777;
    margin-left: 4px;
  }

  .logbook-item-tz {
    font-size: 10px;
    font-weight: 400;
    color: #949494;
    margin-left: 2px;
  }

  .logbook-item-meta {
    margin-top: 2px;
    display: flex;
    flex-wrap: wrap;
    gap: 4px 10px;
    font-size: 10px;
    color: #aaa;
  }

  .logbook-progress {
    border: 1px solid rgba(55, 168, 219, 0.35);
    border-radius: 6px;
    background: rgba(55, 168, 219, 0.08);
    padding: 8px;
    margin-bottom: 10px;
  }

  .logbook-progress-head {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 8px;
  }

  .logbook-progress-bar {
    margin-top: 6px;
    height: 8px;
    background: rgba(255, 255, 255, 0.08);
    border-radius: 999px;
    overflow: hidden;
  }

  .logbook-progress-fill {
    height: 100%;
    background: linear-gradient(90deg, #2d8ab8, #37a8db);
    transition: width 0.2s ease;
  }

  .logbook-progress-message {
    margin-top: 6px;
    font-size: 11px;
    color: #b8c7cf;
  }
</style>
