<!--
  SPDX-License-Identifier: GPL-3.0-or-later
  Copyright (C) 2026 Marc Hoffmann (b14ckyy)
-->

<!-- ArduMissionPanel.svelte
     ArduPilot / PX4 mission planner on the panel framework (docs/active/PANEL_FRAMEWORK.md): a
     `compact` PanelShell. Single mission (no multi-mission tabs).
-->
<script lang="ts">
  import { onDestroy } from 'svelte';
  import { get } from 'svelte/store';
  import { open } from '$lib/helpers/fileDialog';
  import { invoke } from '@tauri-apps/api/core';
  import { t, locale } from 'svelte-i18n';
  import {
    arduMission, arduSelectedWpIndex, arduSelectedWpIndices, arduEditMode,
    arduMissionClear, arduSelectWpSingle, arduToggleWpSelection, arduSelectWpRange,
    arduClearWpSelection, arduRemoveSelectedWps, arduSelectAllWps, arduMoveGroup, groupArduMission, markArduMissionSynced,
    arduMissionFlags, arduMissionModified, uploadArduMissionToFc, clearArduFcMission,
    arduUndo, arduRedo, arduCanUndo, arduCanRedo,
    arduVehicleClass, setArduVehicleClass,
    MAV_FRAME_GLOBAL, MAV_FRAME_GLOBAL_TERRAIN_ALT,
    serializeWaypointFile, arduFileHome, parseArduMissionFile,
    type ArduWaypoint,
    arduTempEditWp, arduWpListPick,
  } from '$lib/stores/missionArdupilot';
  import { missionTransfer } from '$lib/stores/missionTransfer';
  import { cmdName, cmdShort, cmdHasLocation, cmdParams, paramValue, cmdValidForVehicle, cmdValidForPx4, enumLabel, type VehicleClass } from '$lib/helpers/arduCommandCatalog';
  import { openFilters } from '$lib/helpers/fileFilters';
  import { exportFile } from '$lib/helpers/exportFile';
  import { requestMapAccess } from '$lib/stores/panelYield';
  import { arduWpDetailLines } from '$lib/helpers/missionWpDetails';
  import { focusWaypointOnMap } from '$lib/stores/mapCamera';
  import { connection, linkIsArduPilot } from '$lib/stores/connection';
  import { settings } from '$lib/stores/settings';
  import { activeVehicleId } from '$lib/stores/vehicles';
  import { autopilotSystem, type AutopilotSystem } from '$lib/stores/autopilotContext';
  import { missionManagerOpen } from '$lib/stores/missionManager';
  import { computeArduMissionStats } from '$lib/helpers/missionLibraryArdu';
  import { editorFor } from '$lib/stores/missionEditor';
  import { saveToLibrary, saveStatusKey, type SaveUi } from '$lib/controllers/missionLibrarySave';
  import { downloadToMap, loadMavFileToMap } from '$lib/controllers/missionLoad';
  import { arduPosContext, arduItemPos, locatedAtZero } from '$lib/helpers/arduTakeoffAnchor';
  import { px4RequirementUnmet, type Px4RequirementGap } from '$lib/helpers/px4MissionRequirement';
  import { px4TakeoffLandReq, isArmed } from '$lib/controllers/vehicleControl';
  import { telemetry } from '$lib/stores/telemetry';
  import { arduTakeoffAnchor, arduTakeoffFallback } from '$lib/stores/arduTakeoffAnchor';
  import { arduClimbOut } from '$lib/stores/startPoint';
  import { convertAltitude, convertDistance, formatConverted } from '$lib/utils/units';
  import PanelShell from '$lib/components/panel/PanelShell.svelte';
  import Button from '$lib/components/panel/Button.svelte';
  import ProgressBar from '$lib/components/panel/ProgressBar.svelte';
  import AutopilotSelect from '$lib/components/mission/AutopilotSelect.svelte';
  import ConfirmDialog from '$lib/components/ConfirmDialog.svelte';
  import MissionSaveDialog from '$lib/components/mission/MissionSaveDialog.svelte';
  import MissionManager from '$lib/components/mission/MissionManager.svelte';

  let currentMission  = $state<ArduWaypoint[]>(get(arduMission));
  let currentSelIdx   = $state<number>(get(arduSelectedWpIndex));
  let currentSel      = $state<Set<number>>(get(arduSelectedWpIndices));
  let selAnchor       = -1;
  let currentEditing  = $state<boolean>(get(arduEditMode));
  let currentConn     = $state(get(connection));
  let statusMessage   = $state('');
  // A result that worked is confirmed in green, a refusal or failure in amber.
  let statusOk = $state(false);
  function setStatus(text: string, ok = false) {
    statusOk = ok;
    statusMessage = text;
  }
  let confirmDialog: ReturnType<typeof ConfirmDialog>;
  let missionSaveDialog: ReturnType<typeof MissionSaveDialog>;
  // Auto-clear the transient status line after 10s — persistent state is shown by the flags.
  $effect(() => {
    if (!statusMessage) return;
    const id = setTimeout(() => { statusMessage = ''; }, 10000);
    return () => clearTimeout(id);
  });

  let currentVehicle  = $state<VehicleClass>(get(arduVehicleClass));
  let currentSystem   = $state<AutopilotSystem>(get(autopilotSystem));

  // Survey pattern generator (shared with INAV; the panel only renders it + the entry button).
  let showPatternPanel = $state(false);
  function togglePattern() {
    if (showPatternPanel) {
      import('$lib/stores/surveyPattern.svelte').then(m => { m.exitPatternMode(); showPatternPanel = false; });
    } else {
      import('$lib/stores/surveyPattern.svelte').then(m => { m.enterPatternMode('rectangle'); showPatternPanel = true; requestMapAccess(); });
    }
  }
  // Leaving edit mode closes the pattern panel (mirror the INAV panel).
  $effect(() => {
    if (!currentEditing && showPatternPanel) {
      showPatternPanel = false;
      import('$lib/stores/surveyPattern.svelte').then(m => m.exitPatternMode());
    }
  });

  // Keyboard: Ctrl+Z = undo, Ctrl+Y / Ctrl+Shift+Z = redo. Edit-mode only, not while in the pattern
  // panel, and not while a text field is focused (so native input undo keeps working). Mirrors INAV.
  function onKeydown(e: KeyboardEvent) {
    if (!currentEditing || showPatternPanel) return;
    if (!(e.ctrlKey || e.metaKey)) return;
    const tgt = e.target as HTMLElement | null;
    const tag = tgt?.tagName;
    if (tag === 'INPUT' || tag === 'TEXTAREA' || tgt?.isContentEditable) return;
    const k = e.key.toLowerCase();
    if (k === 'z' && !e.shiftKey) { e.preventDefault(); arduUndo(); }
    else if ((k === 'z' && e.shiftKey) || k === 'y') { e.preventDefault(); arduRedo(); }
    else if (k === 'a') { e.preventDefault(); arduSelectAllWps(); } // then drag any marker = move the whole mission
  }

  // List drag-reorder (edit mode): drag an anchor row onto another; the whole group (the location
  // command + its modifiers) lands before or after the target group depending on the drop half.
  let dragFromIdx = $state(-1);
  let dropAtIdx = $state(-1);
  let dropAfter = $state(false);
  function onRowDragStart(e: DragEvent, idx: number) {
    if (!currentEditing) { e.preventDefault(); return; }
    dragFromIdx = idx;
    if (e.dataTransfer) { e.dataTransfer.effectAllowed = 'move'; e.dataTransfer.setData('text/plain', String(idx)); }
  }
  function onRowDragOver(e: DragEvent, idx: number) {
    if (dragFromIdx < 0) return;
    e.preventDefault();
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    dropAfter = e.clientY > r.top + r.height / 2;
    dropAtIdx = idx;
    if (e.dataTransfer) e.dataTransfer.dropEffect = 'move';
  }
  function onRowDrop(e: DragEvent, idx: number) {
    e.preventDefault();
    if (dragFromIdx >= 0 && dragFromIdx !== idx) arduMoveGroup(dragFromIdx, idx, dropAfter);
    onRowDragEnd();
  }
  function onRowDragEnd() { dragFromIdx = -1; dropAtIdx = -1; }

  const unsubMission  = arduMission.subscribe(m => { currentMission = m; });
  const unsubSelIdx   = arduSelectedWpIndex.subscribe(i => { currentSelIdx = i; });
  const unsubSel      = arduSelectedWpIndices.subscribe(s => { currentSel = s; });
  const unsubEditMode = arduEditMode.subscribe(e => {
    currentEditing = e;
    if (!e) arduClearWpSelection(); // multi-select is edit-mode only
  });
  const unsubConn     = connection.subscribe(c => { currentConn = c; });
  const unsubVehicle  = arduVehicleClass.subscribe(v => { currentVehicle = v; });
  // The pattern mode ends at every system switch; edit mode, which would close the panel, stays inside the family.
  const unsubSystem   = autopilotSystem.subscribe(s => { if (s !== currentSystem) showPatternPanel = false; currentSystem = s; });

  // Vehicle-class selector (ArduPilot only; PX4 uses the same panel but has no class palette yet).
  // Offline it is selectable; while connected it is locked to the detected FC.
  const VEHICLE_OPTIONS: { value: VehicleClass; key: string }[] = [
    { value: 'plane', key: 'arduMission.vehiclePlane' },
    { value: 'copter', key: 'arduMission.vehicleCopter' },
    { value: 'quadplane', key: 'arduMission.vehicleQuadplane' },
    { value: 'rover', key: 'arduMission.vehicleRover' },
    { value: 'boat', key: 'arduMission.vehicleBoat' },
    { value: 'sub', key: 'arduMission.vehicleSub' },
  ];
  const showVehicleSelect = $derived(currentSystem === 'ardupilot');
  const vehicleLocked = $derived(currentConn.status === 'connected');
  // Soft-warning is vehicle-class aware. ArduPilot's class is operator-chosen (meaningful offline too);
  // PX4 has no class selector, so its class is only known once connected → warn only then. PX4 also
  // flags commands the firmware doesn't support at all (would be rejected at upload).
  const vehicleWarnActive = $derived(currentSystem === 'ardupilot' || currentConn.status === 'connected');
  function cmdInvalid(cmd: number): boolean {
    if (!vehicleWarnActive) return false;
    return currentSystem === 'px4'
      ? !cmdValidForPx4(cmd, currentVehicle)
      : !cmdValidForVehicle(cmd, currentVehicle);
  }
  const invalidCount = $derived(currentMission.filter((w) => cmdInvalid(w.command)).length);
  const px4ItemAtZero = $derived(currentSystem === 'px4' && currentMission.some(locatedAtZero));

  // FC transfers need a MAVLink link to ArduPilot/PX4 — not an INAV MSP-over-MAVLink link.
  const isMavlinkConnected = $derived(linkIsArduPilot(currentConn));
  // PX4 accepts a clear in its mission mode and then loiters; ArduPilot refuses it there itself.
  const px4ClearLocked = $derived(currentSystem === 'px4' && $isArmed && $telemetry.flightMode.primary === 'mission');
  const fcClearTitle = $derived(!isMavlinkConnected ? $t('mission.notConnected') : px4ClearLocked ? $t('mission.fcClearPx4Locked') : $t('mission.fcClear'));

  const PX4_REQ_KEY: Record<Px4RequirementGap, string> = {
    takeoff: 'arduMission.px4NeedsTakeoff',
    landing: 'arduMission.px4NeedsLanding',
    both: 'arduMission.px4NeedsTakeoffAndLanding',
    pair: 'arduMission.px4NeedsPair',
  };
  const px4ReqGap = $derived(currentSystem === 'px4' && isMavlinkConnected ? px4RequirementUnmet($px4TakeoffLandReq, currentMission) : null);

  onDestroy(() => { unsubMission(); unsubSelIdx(); unsubSel(); unsubEditMode(); unsubConn(); unsubVehicle(); unsubSystem(); });

  async function handleSaveFile() {
    try {
      let written: ArduWaypoint[] = [];
      const path = await exportFile({
        title: $t('mission.saveMissionTitle'),
        name: 'mission.waypoints',
        filters: [{ name: 'Waypoints', extensions: ['waypoints'] }],
        write: (p) => {
          const wps = get(arduMission);
          written = wps;
          return invoke<void>('write_text_file', { path: p, content: serializeWaypointFile(wps, arduFileHome(wps)) });
        },
      });
      if (!path) return;
      markArduMissionSynced('file', written);
      setStatus($t('mission.missionSaved'), true);
    } catch (e) {
      setStatus($t('mission.saveFailed', { values: { error: String(e) } }));
    }
  }

  async function handleOpenFile() {
    try {
      const path = await open({
        title: $t('mission.openMissionTitle'),
        multiple: false,
        // .plan = QGroundControl's JSON plan (the only format QGC saves — the PX4 ecosystem's
        // mission files); .waypoints/.txt = the QGC WPL 110 text format (Mission Planner et al).
        filters: openFilters('Missions', ['waypoints', 'txt', 'plan']),
      });
      if (!path) return;
      const file = parseArduMissionFile(await invoke<string>('read_text_file', { path }));
      if (!(await loadMavFileToMap(file))) return;
      setStatus($t('mission.loaded', { values: { count: file.wps.length } }), true);
    } catch (e) {
      setStatus($t('mission.openFailed', { values: { error: String(e) } }));
    }
  }

  // No DOM drop zone here: with Tauri's dragDropEnabled the WebView never receives DOM drop
  // events — file drops arrive as the native `tauri://drag-drop` event, routed in +page.svelte
  // (mission files import from anywhere over the app).

  const saveUi: SaveUi = {
    confirm: (opts) => confirmDialog.show(opts),
    askName: (defaultName) => missionSaveDialog.show({ defaultName }),
  };

  async function handleSaveToLibrary() {
    const target = editorFor('ardupilot').libraryTarget('screen');
    if (target.empty) return;
    try {
      const { status } = await saveToLibrary(target, saveUi, get(settings).flightLogDbPath, get(locale) ?? 'en');
      const key = saveStatusKey(status);
      if (key) setStatus($t(key), true);
    } catch (e) {
      setStatus($t('mission.saveLibFailed', { values: { error: String(e) } }));
    }
  }

  async function handleClear() {
    if (currentMission.length === 0) return;
    // Same confirm as the INAV panel — a clear wipes the whole plan (undoable with Ctrl+Z).
    const ans = await confirmDialog.show({
      title: $t('mission.clearConfirmTitle'),
      message: $t('mission.clearConfirmMsg'),
      buttons: [{ label: $t('mission.clearConfirmYes'), value: 'clear', danger: true }],
    });
    if (ans !== 'clear') return;
    arduMissionClear();
    setStatus($t('mission.missionCleared'), true);
  }
  // List selection (mirrors the INAV panel). Plain click = single; Ctrl/⌘ = toggle; Shift = range; a tap
  // on the number badge toggles. Multi-select gestures are edit-mode only.
  function onRowClick(e: MouseEvent, i: number) {
    if (currentEditing && e.shiftKey && selAnchor >= 0) {
      arduWpListPick.pending = true;
      arduSelectWpRange(selAnchor, i);
    } else if (currentEditing && (e.ctrlKey || e.metaKey)) {
      arduWpListPick.pending = true;
      arduToggleWpSelection(i);
      selAnchor = i;
    } else if (!currentEditing && currentSelIdx === i) {
      arduClearWpSelection();
    } else {
      arduSelectWpSingle(i);
      selAnchor = i;
      // The waypoint's editor opens at its marker and brings it into view itself.
      if (currentEditing) requestMapAccess();
      else focusRowOnMap(i);
    }
  }
  /** A row without a position of its own (modifier) stands for the waypoint of its group; an ArduPilot
   *  take-off is where the map shows it. */
  function focusRowOnMap(i: number, source: 'list' | 'edit' = 'list') {
    const anchorIdx = groups.find((g) => g.modifiers.some((m) => m.idx === i))?.anchorIdx;
    const p = arduItemPos(currentMission, i, posCtx)
      ?? (anchorIdx !== undefined ? arduItemPos(currentMission, anchorIdx, posCtx) : null);
    if (p) focusWaypointOnMap(p.lat, p.lon, source);
  }
  function onBadgeClick(e: MouseEvent, i: number) {
    e.stopPropagation();
    if (currentEditing) { arduWpListPick.pending = true; arduToggleWpSelection(i); }
    else if (currentSelIdx === i) arduClearWpSelection();
    else { arduSelectWpSingle(i); focusRowOnMap(i); }
    selAnchor = i;
  }
  function removeSelected() { if (currentSel.size > 0) arduRemoveSelectedWps(); }

  async function handleFcDownload() {
    setStatus('');
    try {
      // An empty download shows neither badge nor count: say that the FC holds nothing.
      if ((await downloadToMap(currentSystem)) === 0) setStatus($t('mission.fcEmpty'));
    } catch (e) {
      setStatus($t('mission.downloadFailed', { values: { error: String(e) } }));
    }
  }

  async function handleFcUpload() {
    const wps = get(arduMission);
    const vehicleId = get(activeVehicleId);
    if (wps.length === 0) { setStatus($t('mission.noWpToUpload')); return; }
    // Commands the connected vehicle type doesn't support get rejected or silently skipped by the FC —
    // say so before sending rather than after.
    const invalid = wps.filter((w) => cmdInvalid(w.command)).length;
    if (invalid > 0) {
      const ans = await confirmDialog.show({
        title: $t('mission.uploadInvalidTitle'),
        message: $t('mission.uploadInvalidMsg', { values: { count: String(invalid) } }),
        buttons: [{ label: $t('mission.uploadInvalidYes'), value: 'upload', danger: true }],
      });
      // Another vehicle became active under the question: this plan is not its plan.
      if (ans !== 'upload' || get(activeVehicleId) !== vehicleId) return;
    }
    setStatus('');
    try {
      await uploadArduMissionToFc(wps, vehicleId);
    } catch (e) {
      setStatus($t('mission.uploadFailed', { values: { error: String(e) } }));
    }
  }

  async function handleFcClear() {
    const vehicleId = get(activeVehicleId);
    const ans = await confirmDialog.show({
      title: $t('mission.fcClear'),
      message: $t('mission.fcClearMsg'),
      buttons: [{ label: $t('mission.fcClearYes'), value: 'clear', danger: true }],
    });
    // The vehicle or its mode may have changed under the question.
    if (ans !== 'clear' || get(activeVehicleId) !== vehicleId) return;
    if (px4ClearLocked) { setStatus($t('mission.fcClearPx4Locked')); return; }
    setStatus('');
    try {
      await clearArduFcMission(vehicleId);
      setStatus($t('mission.fcCleared'), true);
    } catch (e) {
      setStatus($t('mission.fcClearFailed', { values: { error: String(e) } }));
    }
  }

  // INAV-style grouped list: each location (NAV) command is a primary row; its trailing non-location
  // commands are its modifiers (indented sub-rows, numbered — ArduPilot numbers every item).
  let groups = $derived(groupArduMission(currentMission));
  // Where the map shows each item (stats, list focus).
  const posCtx = $derived(arduPosContext(currentSystem, currentMission, $arduTakeoffAnchor, $arduTakeoffFallback, $arduClimbOut));

  function frameLabel(frame: number): string {
    if (frame === MAV_FRAME_GLOBAL) return 'AMSL';
    if (frame === MAV_FRAME_GLOBAL_TERRAIN_ALT) return 'TRN';
    return 'REL';
  }

  // Time only when WP speeds are set (see helper).
  const stats = $derived(computeArduMissionStats(currentMission, posCtx));
  function fmtDist(m: number): string {
    return formatConverted(convertDistance(m, $settings.interface.distanceUnit), m >= 1000 ? 2 : 0);
  }
  function fmtAltDelta(m: number): string {
    const a = convertAltitude(m, $settings.interface.altitudeUnit);
    return `${Math.round(a.value)}${a.unit}`;
  }
  function fmtDuration(s: number): string {
    const total = Math.round(s);
    const h = Math.floor(total / 3600);
    const m = Math.floor((total % 3600) / 60);
    const sec = total % 60;
    if (h > 0) return `${h}h ${String(m).padStart(2, '0')}m`;
    if (m > 0) return `${m}m ${String(sec).padStart(2, '0')}s`;
    return `${sec}s`;
  }
  const estTimeText = $derived.by(() => {
    if (stats.estTimeS === null) return null;
    return `${stats.hasUnlimitedHold ? '≥ ' : ''}${fmtDuration(stats.estTimeS)}`;
  });

  function formatAltShort(wp: ArduWaypoint): string {
    return cmdHasLocation(wp.command) ? `${wp.alt.toFixed(0)}m ${frameLabel(wp.frame)}` : '—';
  }

  /** Catalog-driven one-line param summary (enum labels / value+unit; non-zero numbers only). */
  function paramSummary(wp: ArduWaypoint): string {
    const params = cmdParams(wp.command, currentSystem === 'px4' ? 'px4' : 'ardupilot', currentVehicle);
    if (!params) return '';
    const vals = [wp.param1, wp.param2, wp.param3, wp.param4, wp.lat, wp.lon, wp.alt];
    const parts: string[] = [];
    for (const pidx of [1, 2, 3, 4, 5, 6, 7] as const) {
      const spec = params[pidx];
      if (!spec) continue;
      if (spec.advanced) continue;
      const v = paramValue(spec, vals[pidx - 1]);
      if (spec.enumStrings && spec.enumValues) parts.push(enumLabel(spec, v));
      else if (v !== 0) parts.push(`${v}${spec.units ?? ''}`);
    }
    return parts.slice(0, 3).join(' · ');
  }

</script>

{#snippet toolbar()}
  <div class="miss-toolbar">
    <Button variant="mode" active={currentEditing} icon="edit" onclick={() => arduEditMode.update(v => !v)} title={$t('mission.toggleEdit')}>
      {currentEditing ? $t('mission.editing') : $t('mission.edit')}
    </Button>
    {#if currentEditing}
      <Button variant="mode" active={showPatternPanel} icon="map" onclick={togglePattern}>{$t('survey.pattern')}</Button>
    {/if}
    {#if !currentEditing}
      <Button variant="standard" icon="library" onclick={() => missionManagerOpen.set(true)} title={$t('mission.missionManager')}>
        {$t('mission.manager')}
      </Button>
    {/if}
    <div class="tb-spacer"></div>
    {#if showVehicleSelect}
      <select
        class="ap-vehicle-select"
        value={currentVehicle}
        disabled={vehicleLocked}
        title={vehicleLocked ? $t('arduMission.vehicleLocked') : $t('arduMission.vehicleClass')}
        onchange={(e) => setArduVehicleClass((e.target as HTMLSelectElement).value as VehicleClass)}
      >
        {#each VEHICLE_OPTIONS as o}
          <option value={o.value}>{$t(o.key)}</option>
        {/each}
      </select>
    {/if}
    {#if currentEditing && currentSel.size > 0}
      <Button variant="danger" icon="close" onclick={removeSelected} title={$t('mission.removeWp')} />
    {/if}
    <Button variant="danger" icon="delete" onclick={handleClear} title={$t('mission.clearMission')} />
  </div>
{/snippet}

{#snippet body()}
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="miss-dropzone">
    {#if px4ItemAtZero}<div class="top-warn">{$t('arduMission.itemAtZero')}</div>{/if}
    {#if invalidCount > 0}<div class="top-warn">⚠ {$t('arduMission.cmdInvalidCount', { values: { count: invalidCount } })}</div>{/if}
    {#if px4ReqGap}<div class="top-warn">⚠ {$t(PX4_REQ_KEY[px4ReqGap])}</div>{/if}
    {#if showPatternPanel}
      {#await import('./SurveyPatternPanel.svelte')}
        <div class="wp-empty">{$t('survey.loading')}</div>
      {:then { default: SurveyPatternPanel }}
        <SurveyPatternPanel ongenerate={() => { showPatternPanel = false; }} />
      {:catch error}
        <div class="wp-empty">⚠ {String(error)}</div>
      {/await}
    {:else if currentMission.length === 0}
      <div class="wp-empty">{currentEditing ? $t('mission.emptyEdit') : $t('mission.emptyView')}</div>
    {:else}
      <table class="wp-table">
        <thead>
          <tr>
            <th class="col-num">{$t('mission.colNumber')}</th>
            <th class="col-type">{$t('mission.colType')}</th>
            <th class="col-alt">{$t('mission.colAlt')}</th>
            <th class="col-param">{$t('mission.colParam')}</th>
          </tr>
        </thead>
        <tbody>
          {#each groups as g}
            {#if g.anchor}
              <tr class="wp-row" class:selected={currentSel.has(g.anchorIdx)}
                  class:drop-before={dropAtIdx === g.anchorIdx && !dropAfter && dragFromIdx !== g.anchorIdx}
                  class:drop-after={dropAtIdx === g.anchorIdx && dropAfter && dragFromIdx !== g.anchorIdx}
                  class:dragging={dragFromIdx === g.anchorIdx}
                  draggable={currentEditing}
                  ondragstart={(e) => onRowDragStart(e, g.anchorIdx)}
                  ondragover={(e) => onRowDragOver(e, g.anchorIdx)}
                  ondrop={(e) => onRowDrop(e, g.anchorIdx)}
                  ondragend={onRowDragEnd}
                  onclick={(e) => onRowClick(e, g.anchorIdx)}>
                <!-- svelte-ignore a11y_click_events_have_key_events -->
                <!-- svelte-ignore a11y_no_static_element_interactions -->
                <td class="col-num"><span class="wp-num-badge" onclick={(e) => onBadgeClick(e, g.anchorIdx)}>{g.anchorIdx + 1}</span></td>
                <td class="col-type">
                  {cmdShort(g.anchor.command)}
                  {#if cmdInvalid(g.anchor.command)}<span class="wp-warn" title={$t('arduMission.cmdInvalidForVehicle')}>⚠</span>{/if}
                </td>
                <td class="col-alt">{formatAltShort(g.anchor)}</td>
                <td class="col-param">{paramSummary(g.anchor)}</td>
              </tr>
            {/if}
            {#each g.modifiers as m}
              <tr class="wp-row wp-mod-row" class:selected={currentSel.has(m.idx)} onclick={(e) => onRowClick(e, m.idx)}>
                <!-- svelte-ignore a11y_click_events_have_key_events -->
                <!-- svelte-ignore a11y_no_static_element_interactions -->
                <td class="col-num"><span class="wp-num-badge mod" onclick={(e) => onBadgeClick(e, m.idx)}>{m.idx + 1}</span></td>
                <td class="col-type">
                  {cmdShort(m.wp.command)}
                  {#if cmdInvalid(m.wp.command)}<span class="wp-warn" title={$t('arduMission.cmdInvalidForVehicle')}>⚠</span>{/if}
                </td>
                <td class="col-alt">—</td>
                <td class="col-param">{paramSummary(m.wp)}</td>
              </tr>
            {/each}
          {/each}
        </tbody>
      </table>
      {#if currentEditing}
        <div class="wp-empty wp-hint">{$t('mission.dragReorderHint')} · {$t('mission.selectAllHint')}</div>
      {/if}
    {/if}
  </div>
{/snippet}

{#snippet footer()}
  <div class="miss-footer">
    {#if currentSelIdx >= 0 && currentSelIdx < currentMission.length}
      {@const wp = currentMission[currentSelIdx]}
      <div class="wp-detail">
        <div class="detail-header">
          WP {currentSelIdx + 1} — {cmdName(wp.command)}
          {#if !currentEditing && groups.some((g) => g.anchor && (g.anchorIdx === currentSelIdx || g.modifiers.some((m) => m.idx === currentSelIdx)))}
            <Button variant="mode" icon="edit" active={$arduTempEditWp === currentSelIdx} title={$t('mission.editWpTemp')}
              onclick={() => { const on = $arduTempEditWp !== currentSelIdx; arduTempEditWp.set(on ? currentSelIdx : null); if (on) { requestMapAccess(); focusRowOnMap(currentSelIdx, 'edit'); } }} />
          {/if}
        </div>
        {#each arduWpDetailLines(wp, $t, currentSystem === 'px4' ? 'px4' : 'ardupilot', currentVehicle) as p}
          <div class="detail-row"><span class="detail-label">{p.label}</span><span class="detail-value">{p.value}</span></div>
        {/each}
        {#if currentEditing}<div class="detail-hint">{$t('mission.clickMarkerHint')}</div>{/if}
      </div>
    {/if}

    <div class="ctrl-row">
      <Button variant="data" icon="download" full disabled={!isMavlinkConnected || !!$missionTransfer} title={isMavlinkConnected ? '' : $t('mission.notConnected')} onclick={handleFcDownload}>{$t('mission.fcDownload')}</Button>
      <Button variant="data" icon="upload" full disabled={!isMavlinkConnected || !!$missionTransfer} title={isMavlinkConnected ? '' : $t('mission.notConnected')} onclick={handleFcUpload}>{$t('mission.fcUpload')}</Button>
      <span class="sq-btn"><Button variant="danger" icon="delete" disabled={!isMavlinkConnected || !!$missionTransfer || px4ClearLocked} title={fcClearTitle} onclick={handleFcClear} /></span>
    </div>
    <div class="ctrl-row">
      <Button variant="data" icon="library" full disabled={currentMission.length === 0} onclick={handleSaveToLibrary}>{$t('mission.saveToLibrary')}</Button>
    </div>
    <div class="ctrl-row">
      <Button variant="standard" icon="folder" full onclick={handleOpenFile}>{$t('mission.open')}</Button>
      <Button variant="standard" icon="save" full onclick={handleSaveFile}>{$t('mission.save')}</Button>
    </div>

    {#if stats.geoCount >= 2 || $missionTransfer || statusMessage}
      <div class="mission-slot">
        {#if stats.geoCount >= 2}
          <div class="mission-stats" class:covered={!!$missionTransfer || !!statusMessage}>
            <span class="stat" title={$t('mission.statDistance')}>⤢ {fmtDist(stats.legDistanceM)}</span>
            {#if stats.hasInfiniteJump}<span class="stat" title={$t('mission.infiniteRepeatTip')}>↻∞</span>{/if}
            <span class="stat" title={$t('mission.statClimbDescent')}>↑{fmtAltDelta(stats.climbM)} ↓{fmtAltDelta(stats.descentM)}</span>
            {#if estTimeText}
              <span class="stat" title={$t('mission.statTime')}>⏱ {estTimeText}</span>
            {/if}
          </div>
        {/if}
        {#if statusMessage && !$missionTransfer}<div class="mission-status" class:ok={statusOk}>{statusMessage}</div>{/if}
        {#if $missionTransfer}
          <div class="mission-progress">
            <ProgressBar
              value={$missionTransfer.total > 0 ? ($missionTransfer.current / $missionTransfer.total) * 100 : null}
              label={$t($missionTransfer.clearing ? 'mission.clearing' : $missionTransfer.kind === 'download' ? 'mission.downloading' : 'mission.uploading')}
              counter={$missionTransfer.total > 0 ? `${$missionTransfer.current} / ${$missionTransfer.total}` : ''}
            />
          </div>
        {/if}
      </div>
    {/if}
    {#if currentMission.length > 0}
      <div class="mission-summary">
        {currentMission.length} WPs
        {#if $arduMissionModified}<span class="dirty-badge">{$t('mission.modified')}</span>{/if}
        {#if $arduMissionFlags.fc}<span class="prov-badge prov-fc" title={$t('mission.provFcTip')}>{$t('mission.provFc')}</span>{/if}
        {#if $arduMissionFlags.file}<span class="prov-badge prov-file" title={$t('mission.provFileTip')}>{$t('mission.provFile')}</span>{/if}
        {#if $arduMissionFlags.db}<span class="prov-badge prov-db" title={$t('mission.provDbTip')}>{$t('mission.provDb')}</span>{/if}
      </div>
    {/if}
  </div>
{/snippet}

{#if $missionManagerOpen}
  <MissionManager onBack={() => missionManagerOpen.set(false)} />
{:else}
  <div class="amv2">
    <PanelShell variant="compact" title={$t('nav.mission')} {toolbar} {body} {footer}>
      {#snippet headerActions()}
        <!-- In the title row: the vehicle select and the delete buttons fill the toolbar row while editing. -->
        {#if currentEditing && !showPatternPanel}
          <Button variant="standard" icon="undo" disabled={!$arduCanUndo} onclick={() => arduUndo()} title={$t('mission.undo')} />
          <Button variant="standard" icon="redo" disabled={!$arduCanRedo} onclick={() => arduRedo()} title={$t('mission.redo')} />
        {/if}
        <AutopilotSelect />
      {/snippet}
    </PanelShell>
  </div>
{/if}

<svelte:window onkeydown={onKeydown} />

<ConfirmDialog bind:this={confirmDialog} />
<MissionSaveDialog bind:this={missionSaveDialog} />

<style>
  .miss-toolbar { display: flex; align-items: center; gap: 6px; flex-wrap: wrap; width: 100%; }
  .tb-spacer { flex: 1; }
  /* Vehicle-class dropdown — matches the framework form-control height (28px). */
  .ap-vehicle-select {
    height: 28px;
    padding: 0 6px;
    background: #434343;
    border: 1px solid #555;
    border-radius: 4px;
    color: #e0e0e0;
    font-size: 12px;
    cursor: pointer;
  }
  .ap-vehicle-select:disabled { opacity: 0.55; cursor: not-allowed; color: #f39c12; }

  .miss-dropzone { position: relative; min-height: 100%; }
  /* Same look as the INAV panel's geozone warnings above its list. */
  .top-warn { padding: 4px 8px; font-size: 11.5px; font-weight: 600; border-radius: 4px; margin-bottom: 4px; background: rgba(245, 166, 35, 0.16); color: #f5a623; border: 1px solid rgba(245, 166, 35, 0.45); }

  .wp-empty { padding: 16px; text-align: center; color: #888; font-size: 13px; }
  .wp-table { width: 100%; border-collapse: collapse; font-size: 12px; }
  .wp-table thead { position: sticky; top: 0; z-index: 1; }
  .wp-table th { background: #1e1e1e; color: #888; font-weight: 600; font-size: 11px; text-transform: uppercase; padding: 4px 5px; text-align: left; border-bottom: 1px solid #444; }
  .wp-row { cursor: pointer; border-bottom: 1px solid #2a2a2a; color: #ccc; }
  .wp-row:hover { background: #2a2a2a; }
  .wp-row.selected { background: #1a3a5c; color: #fff; }
  .wp-row.dragging { opacity: 0.45; }
  .wp-row.drop-before td { box-shadow: inset 0 2px 0 #37a8db; }
  .wp-row.drop-after td { box-shadow: inset 0 -2px 0 #37a8db; }
  .wp-hint { padding: 8px 6px 2px; font-size: 11px; text-align: left; line-height: 1.4; }
  .wp-row td { padding: 4px 5px; white-space: nowrap; }
  .col-num { width: 30px; text-align: center; }
  .col-type { width: 40px; }
  .col-alt { width: 72px; color: #8bc34a; }
  .col-param { color: #aaa; }
  .wp-num-badge { display: inline-flex; align-items: center; justify-content: center; width: 22px; height: 22px; border-radius: 50%; background: #37a8db; color: #fff; font-size: 10px; font-weight: bold; }
  /* Modifier sub-rows: indented + smaller, like INAV modifier waypoints, but numbered. */
  .wp-mod-row td { font-size: 11px; color: #aaa; }
  .wp-mod-row .col-num { padding-left: 14px; }
  .wp-num-badge.mod { width: 17px; height: 17px; font-size: 9px; background: #5a6b75; }

  .miss-footer { width: 100%; display: flex; flex-direction: column; gap: 4px; }
  /* No internal scroll: the PanelShell footer is pinned and the column scrolls as a last resort, so a
     full WP's params show without a spurious inner scrollbar (the detail is bounded — a handful of rows). */
  .wp-detail { padding: 6px 8px; border: 1px solid #333; border-radius: 4px; background: #1e1e1e; }
  .detail-header { display: flex; align-items: center; justify-content: space-between; gap: 6px; font-weight: bold; font-size: 13px; color: #37a8db; margin-bottom: 4px; padding-bottom: 3px; border-bottom: 1px solid #333; }
  .detail-row { display: flex; justify-content: space-between; padding: 1px 0; font-size: 12px; }
  .detail-label { color: #888; font-size: 11px; }
  .detail-value { color: #ccc; font-size: 12px; }
  .detail-hint { color: #37a8db; font-size: 11px; text-align: center; margin-top: 4px; font-style: italic; }
  .ctrl-row { display: flex; gap: 4px; }
  .sq-btn { display: flex; flex: none; }
  .sq-btn :global(.kbtn) { aspect-ratio: 1; padding: 0; }
  .mission-status {
    margin: 0 6px; padding: 3px 8px; font-size: 12px; text-align: center; border-radius: 4px;
    color: #f5b041; background: rgba(243, 156, 18, 0.14); border: 1px solid rgba(243, 156, 18, 0.5);
  }
  .mission-status.ok { color: #8fd45f; background: rgba(89, 170, 41, 0.16); border-color: rgba(89, 170, 41, 0.55); }
  /* One grid cell for the stats, the status banner and the bar: they cover the stats instead of adding a row. */
  .mission-slot { display: grid; align-items: center; min-height: 26px; }
  .mission-slot > .mission-stats, .mission-slot > .mission-progress, .mission-slot > .mission-status { grid-area: 1 / 1; }
  .mission-stats.covered { visibility: hidden; }
  .mission-progress { padding: 0 6px; }
  .mission-stats { display: flex; align-items: center; justify-content: center; gap: 12px; padding: 4px 3px 0; font-size: 12px; color: #9ad0e8; flex-wrap: wrap; font-variant-numeric: tabular-nums; }
  .mission-stats .stat { white-space: nowrap; cursor: default; }
  .mission-summary { display: flex; align-items: center; justify-content: center; gap: 4px; padding: 3px; font-size: 12px; color: #888; flex-wrap: wrap; }
  .dirty-badge { background: #f39c12; color: #1a1a1a; padding: 1px 6px; border-radius: 8px; font-size: 11px; font-weight: bold; }
  .prov-badge { color: #fff; padding: 1px 6px; border-radius: 8px; font-size: 11px; font-weight: bold; }
  .prov-fc { background: #37a8db; }
  .prov-file { background: #6c7a89; }
  .prov-db { background: #59aa29; }
  .wp-warn { color: #f39c12; margin-left: 3px; cursor: help; }
</style>
