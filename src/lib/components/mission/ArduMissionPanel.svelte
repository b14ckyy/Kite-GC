<!--
  SPDX-License-Identifier: GPL-3.0-or-later
  Copyright (C) 2026 Marc Hoffmann (b14ckyy)
-->

<!-- ArduPilot / PX4 mission planner on the shared MissionPanelFrame: one mission, grouped rows, the vehicle class. -->
<script lang="ts">
  import { onDestroy } from 'svelte';
  import { get } from 'svelte/store';
  import { open } from '$lib/helpers/fileDialog';
  import { invoke } from '@tauri-apps/api/core';
  import { t, locale } from 'svelte-i18n';
  import {
    arduMission, arduSelectedWpIndex, arduSelectedWpIndices, arduEditMode,
    arduMissionClear, arduSelectWpSingle, arduToggleWpSelection, arduSelectWpRange,
    arduClearWpSelection, arduRemoveSelectedWps, arduSelectAllWps, groupArduMission, markArduMissionSynced,
    arduMissionFlags, arduMissionModified, uploadArduMissionToFc, clearArduFcMission,
    arduUndo, arduRedo, arduCanUndo, arduCanRedo,
    arduVehicleClass, setArduVehicleClass,
    serializeWaypointFile, arduFileHome, parseArduMissionFile,
    type ArduWaypoint,
    arduTempEditWp, arduWpListPick,
  } from '$lib/stores/missionArdupilot';
  import { transferRunning } from '$lib/stores/missionTransfer';
  import { cmdName, cmdShort, cmdHasLocation, cmdParams, paramValue, paramDisplay, paramUnit, cmdValidForVehicle, cmdValidForPx4, enumLabel, type VehicleClass } from '$lib/helpers/arduCommandCatalog';
  import { openFilters } from '$lib/helpers/fileFilters';
  import { exportFile } from '$lib/helpers/exportFile';
  import { requestMapAccess } from '$lib/stores/panelYield';
  import { arduWpDetailLines, arduAltShort } from '$lib/helpers/missionWpDetails';
  import { focusWaypointOnMap } from '$lib/stores/mapCamera';
  import { connection, linkIsArduPilot } from '$lib/stores/connection';
  import { settings } from '$lib/stores/settings';
  import { activeVehicleId } from '$lib/stores/vehicles';
  import { autopilotSystem, type AutopilotSystem } from '$lib/stores/autopilotContext';
  import { computeArduMissionStats } from '$lib/helpers/missionLibraryArdu';
  import { editorFor } from '$lib/stores/missionEditor';
  import { saveToLibrary, saveStatusKey } from '$lib/controllers/missionLibrarySave';
  import { downloadToMap, loadMavFileToMap } from '$lib/controllers/missionLoad';
  import { arduPosContext, arduItemPos, locatedAtZero } from '$lib/helpers/arduTakeoffAnchor';
  import { px4RequirementUnmet, type Px4RequirementGap } from '$lib/helpers/px4MissionRequirement';
  import { px4TakeoffLandReq, isArmed } from '$lib/controllers/vehicleControl';
  import { telemetry } from '$lib/stores/telemetry';
  import { arduTakeoffAnchor, arduTakeoffFallback } from '$lib/stores/arduTakeoffAnchor';
  import { arduClimbOut } from '$lib/stores/startPoint';
  import type { ListSelection, TransferButtons } from './MissionPanelFrame.svelte';
  import MissionPanelContent from './MissionPanelContent.svelte';
  import WpRow, { type RowCtl } from './WpRow.svelte';
  import type { WpDetail } from './WpDetailCard.svelte';
  import { arduRefLabel, isArduTerrainFrame } from '$lib/helpers/arduAltRef';
  import { resolveArduAgl } from '$lib/helpers/arduAglResolve';
  import { arduAglTerrainGaps } from '$lib/stores/arduMissionTerrain';

  let currentMission  = $state<ArduWaypoint[]>(get(arduMission));
  let currentSelIdx   = $state<number>(get(arduSelectedWpIndex));
  let currentSel      = $state<Set<number>>(get(arduSelectedWpIndices));
  let currentEditing  = $state<boolean>(get(arduEditMode));
  let currentConn     = $state(get(connection));

  let frame: ReturnType<typeof MissionPanelContent>;
  const setStatus = (text: string, ok = false) => frame?.setStatus(text, ok);

  let currentVehicle  = $state<VehicleClass>(get(arduVehicleClass));
  let currentSystem   = $state<AutopilotSystem>(get(autopilotSystem));

  const selection: ListSelection = {
    listPick: arduWpListPick,
    single: arduSelectWpSingle,
    toggle: arduToggleWpSelection,
    range: arduSelectWpRange,
    clear: arduClearWpSelection,
    all: arduSelectAllWps, // then drag any marker = move the whole mission
  };

  const unsubMission  = arduMission.subscribe(m => { currentMission = m; });
  const unsubSelIdx   = arduSelectedWpIndex.subscribe(i => { currentSelIdx = i; });
  const unsubSel      = arduSelectedWpIndices.subscribe(s => { currentSel = s; });
  const unsubEditMode = arduEditMode.subscribe(e => {
    currentEditing = e;
    if (!e) arduClearWpSelection(); // multi-select is edit-mode only
  });
  const unsubConn     = connection.subscribe(c => { currentConn = c; });
  const unsubVehicle  = arduVehicleClass.subscribe(v => { currentVehicle = v; });
  const unsubSystem   = autopilotSystem.subscribe(s => { currentSystem = s; });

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

  // An AGL item without terrain data cannot be resolved for the FC or a `.waypoints` file.
  const terrainGaps = $derived(new Set($arduAglTerrainGaps));
  const terrainLocked = $derived($arduAglTerrainGaps.length > 0);
  const terrainLockText = $derived(terrainLocked
    ? `${$t('mission.noTerrainWp', { values: { number: String($arduAglTerrainGaps[0]) } })}\n${$t('mission.noTerrainLockMav')}`
    : '');
  // The firmware's terrain frame: Kite serves no terrain data to the FC.
  const terrainFrameUsed = $derived(currentMission.some(isArduTerrainFrame));
  const terrainFrameText = $derived(currentSystem === 'px4'
    ? $t('arduMission.terrainFramePx4')
    : `${$t('arduMission.terrainFrameArdu')}${currentVehicle === 'plane' ? ` ${$t('arduMission.terrainFramePlane')}` : ''}`);

  onDestroy(() => { unsubMission(); unsubSelIdx(); unsubSel(); unsubEditMode(); unsubConn(); unsubVehicle(); unsubSystem(); });

  async function handleSaveFile() {
    try {
      let written: ArduWaypoint[] = [];
      const path = await exportFile({
        title: $t('mission.saveMissionTitle'),
        name: 'mission.waypoints',
        filters: [{ name: 'Waypoints', extensions: ['waypoints'] }],
        write: async (p) => {
          const wps = get(arduMission);
          const r = await resolveArduAgl(wps, posCtx);
          if (r.missing != null) throw new Error($t('mission.noTerrainWp', { values: { number: String(r.missing) } }));
          written = wps;
          await invoke<void>('write_text_file', { path: p, content: serializeWaypointFile(r.wps, arduFileHome(r.wps)) });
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
      if (get(transferRunning)) { setStatus($t('mission.transferLocked')); return; } // started under the file dialog
      const file = parseArduMissionFile(await invoke<string>('read_text_file', { path }));
      if (!(await loadMavFileToMap(file))) return;
      setStatus($t('mission.loaded', { values: { count: file.wps.length } }), true);
    } catch (e) {
      setStatus($t('mission.openFailed', { values: { error: String(e) } }));
    }
  }

  // Mission files dropped on the app arrive as Tauri's native `tauri://drag-drop` (routed in +page.svelte): no file drop zone here.

  async function handleSaveToLibrary() {
    const target = editorFor('ardupilot').libraryTarget('screen');
    if (target.empty) return;
    try {
      const { status } = await saveToLibrary(target, frame.saveUi, get(settings).flightLogDbPath, get(locale) ?? 'en');
      const key = saveStatusKey(status);
      if (key) setStatus($t(key), true);
    } catch (e) {
      setStatus($t('mission.saveLibFailed', { values: { error: String(e) } }));
    }
  }

  async function handleClear() {
    if (currentMission.length === 0) return;
    const ans = await frame.confirm({
      title: $t('mission.clearConfirmTitle'),
      message: $t('mission.clearConfirmMsg'),
      buttons: [{ label: $t('mission.clearConfirmYes'), value: 'clear', danger: true }],
    });
    if (ans !== 'clear') return;
    if (get(transferRunning)) { setStatus($t('mission.transferLocked')); return; } // started under the question
    arduMissionClear();
    setStatus($t('mission.missionCleared'), true);
  }

  /** A row without a position of its own (modifier) stands for the waypoint of its group; an ArduPilot
   *  take-off is where the map shows it. */
  function focusRowOnMap(i: number, source: 'list' | 'edit' = 'list') {
    const anchorIdx = groups.find((g) => g.modifiers.some((m) => m.idx === i))?.anchorIdx;
    const p = arduItemPos(currentMission, i, posCtx)
      ?? (anchorIdx !== undefined ? arduItemPos(currentMission, anchorIdx, posCtx) : null);
    if (p) focusWaypointOnMap(p.lat, p.lon, source);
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
    // Placed as this plan is shown now: the question below can outlast an edit.
    const ctx = arduPosContext(currentSystem, wps, $arduTakeoffAnchor, $arduTakeoffFallback, $arduClimbOut);
    // Commands the connected vehicle type doesn't support get rejected or silently skipped by the FC —
    // say so before sending rather than after.
    const invalid = wps.filter((w) => cmdInvalid(w.command)).length;
    if (invalid > 0) {
      const ans = await frame.confirm({
        title: $t('mission.uploadInvalidTitle'),
        message: $t('mission.uploadInvalidMsg', { values: { count: String(invalid) } }),
        buttons: [{ label: $t('mission.uploadInvalidYes'), value: 'upload', danger: true }],
      });
      // Another vehicle became active under the question: this plan is not its plan.
      if (ans !== 'upload' || get(activeVehicleId) !== vehicleId) return;
    }
    setStatus('');
    try {
      await uploadArduMissionToFc(wps, vehicleId, ctx);
    } catch (e) {
      setStatus($t('mission.uploadFailed', { values: { error: String(e) } }));
    }
  }

  async function handleFcClear() {
    const vehicleId = get(activeVehicleId);
    const ans = await frame.confirm({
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
  // Where the map shows each item: stats, list focus, and the ground AGL items are resolved over.
  const posCtx = $derived(arduPosContext(currentSystem, currentMission, $arduTakeoffAnchor, $arduTakeoffFallback, $arduClimbOut));

  // Time only when WP speeds are set (see helper).
  const stats = $derived(computeArduMissionStats(currentMission, posCtx));

  const units = $derived($settings.interface);
  function formatAltShort(wp: ArduWaypoint): string {
    return cmdHasLocation(wp.command) ? `${arduAltShort(wp.alt, units)} ${arduRefLabel(wp)}` : '—';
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
      else if (v !== 0) parts.push(`${paramDisplay(spec, v, units)}${paramUnit(spec, units) ?? ''}`);
    }
    return parts.slice(0, 3).join(' · ');
  }

  const transfer = $derived<TransferButtons>({
    download: { disabled: !isMavlinkConnected, title: isMavlinkConnected ? '' : $t('mission.notConnected'), onclick: handleFcDownload },
    upload: { disabled: !isMavlinkConnected || terrainLocked, title: !isMavlinkConnected ? $t('mission.notConnected') : terrainLockText, onclick: handleFcUpload },
    clear: { disabled: !isMavlinkConnected || px4ClearLocked, title: fcClearTitle, onclick: handleFcClear },
  });

  const detail = $derived.by<WpDetail | null>(() => {
    const i = currentSelIdx;
    if (i < 0 || i >= currentMission.length) return null;
    const wp = currentMission[i];
    const pencilOn = !currentEditing && groups.some((g) => g.anchor && (g.anchorIdx === i || g.modifiers.some((m) => m.idx === i)));
    return {
      title: `WP ${i + 1} — ${cmdName(wp.command)}`,
      lines: arduWpDetailLines(wp, $t, currentSystem === 'px4' ? 'px4' : 'ardupilot', currentVehicle, units),
      pencil: pencilOn ? {
        active: $arduTempEditWp === i,
        disabled: $transferRunning,
        title: $transferRunning ? $t('mission.transferLocked') : $t('mission.editWpTemp'),
        onclick: () => { const on = $arduTempEditWp !== i; arduTempEditWp.set(on ? i : null); if (on) { requestMapAccess(); focusRowOnMap(i, 'edit'); } },
      } : null,
    };
  });
</script>

{#snippet toolbarEnd()}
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
{/snippet}

{#snippet notices()}
  {#if px4ItemAtZero}<div class="top-warn">{$t('arduMission.itemAtZero')}</div>{/if}
  {#if invalidCount > 0}<div class="top-warn">⚠ {$t('arduMission.cmdInvalidCount', { values: { count: invalidCount } })}</div>{/if}
  {#if px4ReqGap}<div class="top-warn">⚠ {$t(PX4_REQ_KEY[px4ReqGap])}</div>{/if}
  {#if terrainFrameUsed}<div class="top-warn">⚠ {terrainFrameText}</div>{/if}
{/snippet}

{#snippet rows(ctl: RowCtl)}
  {#each groups as g}
    {#if g.anchor}
      <WpRow idx={g.anchorIdx} {ctl} selected={currentSel.has(g.anchorIdx)}
        badge={String(g.anchorIdx + 1)} type={cmdShort(g.anchor.command)}
        typeWarn={cmdInvalid(g.anchor.command) ? $t('arduMission.cmdInvalidForVehicle') : ''}
        alt={formatAltShort(g.anchor)} altWarn={terrainGaps.has(g.anchorIdx + 1)} param={paramSummary(g.anchor)} />
    {/if}
    {#each g.modifiers as m}
      <WpRow idx={m.idx} {ctl} selected={currentSel.has(m.idx)} kind="ardu-mod"
        badge={String(m.idx + 1)} badgeKind="mod" type={cmdShort(m.wp.command)}
        typeWarn={cmdInvalid(m.wp.command) ? $t('arduMission.cmdInvalidForVehicle') : ''}
        alt="—" param={paramSummary(m.wp)} />
    {/each}
  {/each}
{/snippet}

{#snippet lockNotes()}
  {#if terrainLocked}<div class="terrain-lock">{terrainLockText}</div>{/if}
{/snippet}

<MissionPanelContent bind:this={frame}
  editing={currentEditing} ontoggleedit={() => arduEditMode.update(v => !v)}
  canUndo={$arduCanUndo} canRedo={$arduCanRedo} onundo={() => arduUndo()} onredo={() => arduRedo()}
  {selection} primary={currentSelIdx} selectionSize={currentSel.size} onremoveselected={removeSelected}
  focusRow={(i) => focusRowOnMap(i)}
  onclear={handleClear} clearDisabled={currentMission.length === 0}
  empty={currentMission.length === 0}
  hint={$t('mission.selectAllHint')}
  patternKey={currentSystem}
  {detail} {transfer}
  libraryDisabled={currentMission.length === 0} onsavelibrary={handleSaveToLibrary}
  onopenfile={handleOpenFile} onsavefile={handleSaveFile}
  saveFileDisabled={terrainLocked} saveFileTitle={terrainLockText}
  {stats}
  summary={currentMission.length > 0 ? { label: $t('mission.summaryCount', { values: { count: currentMission.length } }), modified: $arduMissionModified, flags: $arduMissionFlags } : null}
  {toolbarEnd} {notices} {rows} {lockNotes} />

<style>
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

  .terrain-lock { padding: 3px 6px; font-size: 11px; color: #f39c12; text-align: center; white-space: pre-line; }
  /* Same look as the INAV panel's geozone warnings above its list. */
  .top-warn { padding: 4px 8px; font-size: 11.5px; font-weight: 600; border-radius: 4px; margin-bottom: 4px; background: rgba(245, 166, 35, 0.16); color: #f5a623; border: 1px solid rgba(245, 166, 35, 0.45); }
</style>
