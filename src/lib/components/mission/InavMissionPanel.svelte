<!--
  SPDX-License-Identifier: GPL-3.0-or-later
  Copyright (C) 2026 Marc Hoffmann (b14ckyy)
-->

<!-- INAV mission planner on the shared MissionPanelFrame: multi-mission tabs, the EEPROM row and INAV's locks. -->
<script lang="ts">
  import { onDestroy } from 'svelte';
  import {
    mission, selectedWpIndex, selectedWpIndices, editMode,
    selectWpSingle, toggleWpSelection, selectWpRange, clearWpSelection, selectAllWps, removeSelectedWps,
    missionUpload, missionClearFc, missionMoveGroup,
    missionSaveFile,
    activeMissionIndex, missionCount,
    switchMission, addMission, removeMission, totalWpCount,
    canUndo, canRedo, undo, redo,
    MAX_MISSIONS, MAX_WAYPOINTS_TOTAL,
    type Waypoint, type Mission, WpAction, WP_ACTION_KEYS,
    hasLocation, isModifier, missionFlags, missionModified, toDeg,
    filledMissionCount,
    tempEditWp, wpListPick,
  } from '$lib/stores/mission';
  import { transferRunning } from '$lib/stores/missionTransfer';
  import { geozoneMissionResult } from '$lib/stores/geozone';
  import Button from '$lib/components/panel/Button.svelte';
  import MissionPanelFrame, { type ListSelection, type TransferButtons } from './MissionPanelFrame.svelte';
  import WpRow, { type RowCtl } from './WpRow.svelte';
  import type { WpDetail } from './WpDetailCard.svelte';
  import { aglTerrainGaps, aglTerrainGapsActive } from '$lib/stores/missionTerrain';
  import { jumpErrors, jumpErrorsActive } from '$lib/stores/missionJumps';
  import { computeMissionStats } from '$lib/helpers/missionLibrary';
  import { editorFor } from '$lib/stores/missionEditor';
  import { saveToLibrary, saveStatusKey } from '$lib/controllers/missionLibrarySave';
  import { downloadToMap, loadInavFileToMap } from '$lib/controllers/missionLoad';
  import { locale } from 'svelte-i18n';
  import {
    isFlyByHome, findPreviousGeoWp, jumpTargetDisplayNum, buildDisplayNumbers, findMissionEndIndex, inavEditorOwner,
  } from '$lib/helpers/missionGeometry';
  import { focusWaypointOnMap } from '$lib/stores/mapCamera';
  import { anyCase } from '$lib/helpers/fileFilters';
  import { exportFile } from '$lib/helpers/exportFile';
  import { requestMapAccess } from '$lib/stores/panelYield';
  import { connection, hasMsp } from '$lib/stores/connection';
  import { telemetry, type TelemetryData } from '$lib/stores/telemetry';
  import { get } from 'svelte/store';
  import { settings } from '$lib/stores/settings';
  import type { InterfaceSettings } from '$lib/stores/settings';
  import { convertAltitude, convertSpeed } from '$lib/utils/units';
  import { inavWpDetailLines } from '$lib/helpers/missionWpDetails';
  import { open } from '$lib/helpers/fileDialog';
  import { t } from 'svelte-i18n';

  let currentMission = $state<Mission>(get(mission));
  let currentSelIdx = $state<number>(get(selectedWpIndex));
  let currentSel = $state<Set<number>>(get(selectedWpIndices));
  let currentEditing = $state<boolean>(get(editMode));
  let currentMissionIdx = $state<number>(get(activeMissionIndex));
  let currentMissionCount = $state<number>(get(missionCount));
  let canUndoNow = $state<boolean>(get(canUndo));
  let canRedoNow = $state<boolean>(get(canRedo));

  const unsubMission = mission.subscribe(m => { currentMission = m; });
  const unsubSelIdx = selectedWpIndex.subscribe(i => { currentSelIdx = i; });
  const unsubSel = selectedWpIndices.subscribe(s => { currentSel = s; });
  const unsubEditMode = editMode.subscribe(e => {
    currentEditing = e;
    if (!e) clearWpSelection(); // multi-select is edit-mode only
  });
  const unsubMissionIdx = activeMissionIndex.subscribe(i => { currentMissionIdx = i; });
  const unsubMissionCount = missionCount.subscribe(c => { currentMissionCount = c; });
  const unsubCanUndo = canUndo.subscribe(v => { canUndoNow = v; });
  const unsubCanRedo = canRedo.subscribe(v => { canRedoNow = v; });

  onDestroy(() => { unsubMission(); unsubSelIdx(); unsubSel(); unsubEditMode(); unsubTelem(); unsubMissionIdx(); unsubMissionCount(); unsubCanUndo(); unsubCanRedo(); });

  let frame: ReturnType<typeof MissionPanelFrame>;
  const setStatus = (text: string, ok = false) => frame.setStatus(text, ok);

  const selection: ListSelection = {
    listPick: wpListPick,
    single: selectWpSingle,
    toggle: toggleWpSelection,
    range: selectWpRange,
    clear: clearWpSelection,
    all: selectAllWps,
  };

  // An AGL waypoint without terrain data cannot be converted for the FC or a `.mission` file.
  const terrainLocked = $derived($aglTerrainGaps.length > 0);
  const terrainLockText = $derived.by(() => {
    const g = $aglTerrainGaps[0];
    if (!g) return '';
    const where = $missionCount > 1 ? `${$t('mission.missionN', { values: { index: String(g.mission) } })}: ` : '';
    return `${where}${$t('mission.noTerrainWp', { values: { number: String(g.shown) } })}\n${$t('mission.noTerrainLock')}`;
  });
  // A jump INAV would not arm with locks the FC upload, not the files: it can be corrected later.
  const jumpErrorText = (e: { shown: number; kind: 'target' | 'self' }) =>
    $t(e.kind === 'self' ? 'mission.jumpSelf' : 'mission.jumpNoTarget', { values: { number: String(e.shown) } });
  const jumpLocked = $derived($jumpErrors.length > 0);
  const jumpLockText = $derived.by(() => {
    const e = $jumpErrors[0];
    if (!e) return '';
    const where = $missionCount > 1 ? `${$t('mission.missionN', { values: { index: String(e.mission) } })}: ` : '';
    return `${where}${jumpErrorText(e)}\n${$t('mission.jumpLock')}`;
  });
  const uploadLocked = $derived(terrainLocked || jumpLocked);
  const uploadLockText = $derived(terrainLocked ? terrainLockText : jumpLockText);
  let currentTelem = $state<TelemetryData>(get(telemetry));
  const unsubTelem = telemetry.subscribe(t => { currentTelem = t; });

  const ARMING_FLAG_ARMED = 2;

  /** FC transfers need MSP (direct or MSP over MAVLink). Returns the status line to show when the link
   *  can't do them, else null. */
  function noMspReason(): string | null {
    if (get(hasMsp)) return null;
    return get(connection)?.status === 'connected' ? $t('mission.noMspLink') : $t('mission.notConnected');
  }

  const noMspText = $derived($hasMsp ? '' : $connection.status === 'connected' ? $t('mission.noMspLink') : $t('mission.notConnected'));

  // Safe Home Manager button: only with a live INAV link that supports the autoland/safehome config
  // (≥7.1). Safehome display works on older INAV, but editing (this panel) is gated to ≥7.1.
  const showSafehomeBtn = $derived($hasMsp && !!$connection.fcInfo?.features?.autoland_config);

  function isArmed(): boolean {
    return currentTelem.lastUpdate > 0 && (currentTelem.armingFlags & (1 << ARMING_FLAG_ARMED)) !== 0;
  }

  const FLIGHT_MODE_NAV_WP = 1 << 11;

  // INAV ignores MSP_SET_WP in these states and still acks it: 8.0+ while the waypoint mode is on, older while armed.
  const flightLockText = $derived.by(() => {
    if (!isArmed()) return '';
    if (($connection.fcInfo?.features?.version.major ?? 8) < 8) return $t('mission.uploadArmedLocked');
    return (currentTelem.flightModeFlags & FLIGHT_MODE_NAV_WP) !== 0 ? $t('mission.uploadWpModeLocked') : '';
  });

  async function handleDownload() {
    const noMsp = noMspReason();
    if (noMsp) { setStatus(noMsp); return; }
    setStatus('');
    try {
      if ((await downloadToMap('inav')) === 0) setStatus($t('mission.fcEmpty'));
    } catch (e) {
      setStatus($t('mission.downloadFailed', { values: { error: String(e) } }));
    }
  }

  async function handleUpload() {
    const noMsp = noMspReason();
    if (noMsp) { setStatus(noMsp); return; }
    setStatus('');
    try {
      await missionUpload(false);
    } catch (e) {
      setStatus($t('mission.uploadFailed', { values: { error: String(e) } }));
    }
  }

  async function handleFcClear() {
    const ans = await frame.confirm({
      title: $t('mission.fcClear'),
      message: $t('mission.fcClearMsgInav'),
      buttons: [{ label: $t('mission.fcClearYes'), value: 'clear', danger: true }],
    });
    if (ans !== 'clear') return;
    const noMsp = noMspReason();
    if (noMsp || flightLockText) { setStatus(noMsp ?? flightLockText); return; }
    setStatus('');
    try {
      await missionClearFc();
      setStatus($t('mission.fcClearedInav'), true);
    } catch (e) {
      setStatus($t('mission.fcClearFailed', { values: { error: String(e) } }));
    }
  }

  async function handleEepromSave() {
    const noMsp = noMspReason();
    if (noMsp || isArmed()) { setStatus(isArmed() ? $t('mission.eepromSaveArmedMsg') : (noMsp ?? '')); return; }
    setStatus('');
    try {
      await missionUpload(true);
    } catch (e) {
      setStatus($t('mission.eepromSaveFailed', { values: { error: String(e) } }));
    }
  }

  async function handleEepromLoad() {
    const noMsp = noMspReason();
    if (noMsp) { setStatus(noMsp); return; }
    setStatus('');
    try {
      if ((await downloadToMap('inav', { eeprom: true })) === 0) setStatus($t('mission.fcEmpty'));
    } catch (e) {
      setStatus($t('mission.eepromLoadFailed', { values: { error: String(e) } }));
    }
  }

  async function handleSaveFile() {
    try {
      const path = await exportFile({
        title: $t('mission.saveMissionTitle'),
        name: 'mission.mission',
        filters: [{ name: 'Mission', extensions: ['mission'] }],
        write: (p) => missionSaveFile(p),
      });
      if (!path) return;
      setStatus($t('mission.missionSaved'), true);
    } catch (e) {
      setStatus($t('mission.saveFailed', { values: { error: String(e) } }));
    }
  }

  /** With several filled tabs the user picks this tab or the whole set. */
  async function handleSaveToLibrary() {
    const tabFilled = currentMission.waypoints.length > 0;
    const filled = filledMissionCount();
    if (filled === 0) return;
    try {
      // Captured before the question: what it names by index and count is what gets saved.
      const tab = editorFor('inav').libraryTarget('screen');
      let target = tab;
      if (filled > 1) {
        const set = editorFor('inav').libraryTarget('all');
        const ans = await frame.confirm({
          title: $t('mission.saveLibTitle'),
          message: $t('mission.saveLibScopeMsg', { values: { count: String(filled), index: String(currentMissionIdx) } }),
          buttons: [
            ...(tabFilled ? [{ label: $t('mission.saveLibScopeOne', { values: { index: String(currentMissionIdx) } }), value: 'one' }] : []),
            { label: $t('mission.saveLibScopeAll', { values: { count: String(filled) } }), value: 'all', primary: true },
          ],
        });
        if (ans == null) return;
        if (ans === 'all') target = set;
      }
      if (target.empty) return;
      const { status } = await saveToLibrary(target, frame.saveUi, get(settings).flightLogDbPath, get(locale) ?? 'en');
      const key = saveStatusKey(status);
      if (key) setStatus($t(key), true);
    } catch (e) {
      setStatus($t('mission.saveLibFailed', { values: { error: String(e) } }));
    }
  }

  async function handleOpenFile() {
    try {
      const path = await open({ title: $t('mission.openMissionTitle'), multiple: false, filters: [{ name: 'Mission', extensions: anyCase(['mission']) }] });
      if (!path) return;
      if (get(transferRunning)) { setStatus($t('mission.transferLocked')); return; } // started under the file dialog
      const wps = await loadInavFileToMap(path);
      if (!wps) return;
      setStatus($t('mission.loaded', { values: { count: wps.length } }), true);
    } catch (e) {
      setStatus($t('mission.openFailed', { values: { error: String(e) } }));
    }
  }

  // No DOM drop zone here: with Tauri's dragDropEnabled the WebView never receives DOM drop
  // events — file drops arrive as the native `tauri://drag-drop` event, routed in +page.svelte
  // (mission files import from anywhere over the app).

  async function handleClear() {
    if (currentMission.waypoints.length > 0) {
      const ans = await frame.confirm({
        title: $t('mission.clearConfirmTitle'),
        message: $t('mission.clearConfirmMsg'),
        buttons: [{ label: $t('mission.clearConfirmYes'), value: 'clear', danger: true }],
      });
      if (ans !== 'clear') return;
    }
    if (get(transferRunning)) { setStatus($t('mission.transferLocked')); return; } // started under the question
    await removeMission(currentMissionIdx);
    setStatus($t('mission.missionCleared'), true);
  }

  /** A row without a position of its own (modifier) stands for the waypoint it belongs to. */
  function focusRowOnMap(i: number, source: 'list' | 'edit' = 'list') {
    const wps = currentMission.waypoints;
    const wp = wps[i] && hasLocation(wps[i].action) ? wps[i] : findPreviousGeoWp(wps, i);
    if (wp && (wp.lat !== 0 || wp.lon !== 0)) focusWaypointOnMap(toDeg(wp.lat), toDeg(wp.lon), source);
  }
  async function removeSelected() { if (currentSel.size > 0) await removeSelectedWps(); }

  const IFACE_FALLBACK: InterfaceSettings = {
    speedUnit: 'kmh', altitudeUnit: 'm', distanceUnit: 'metric', verticalSpeedUnit: 'ms', temperatureUnit: 'c',
  };
  const iface = $derived($settings.interface ?? IFACE_FALLBACK);
  /** Waypoint speed (cm/s internal) in the user's speed unit. */
  function fmtSpeed(cms: number): string {
    const s = convertSpeed(cms / 100, iface.speedUnit);
    return `${s.value.toFixed(1)} ${s.unit}`;
  }

  function formatAltShort(wp: Waypoint): string {
    const m = wp.alt_mode ?? ((wp.p3 & 1) ? 1 : 0);
    const ref = m === 2 ? 'AGL' : m === 1 ? 'AMSL' : 'REL';
    const a = convertAltitude(wp.altitude / 100, iface.altitudeUnit);
    return `${Math.round(a.value)}${a.unit} ${ref}`;
  }

  function formatParam(wp: Waypoint): string {
    switch (wp.action) {
      case WpAction.PosholdTime: return `${wp.p1}s`;
      case WpAction.Jump:        return `→${jumpTargetDisplayNum(currentMission.waypoints, wp.p1) || '?'} ×${wp.p2 === -1 ? '∞' : wp.p2}`;
      case WpAction.SetHead:     return wp.p1 === -1 ? 'Free' : `${wp.p1}°`;
      case WpAction.Waypoint:
      case WpAction.Land:        return wp.p1 > 0 ? fmtSpeed(wp.p1) : '';
      default:                   return '';
    }
  }

  function shortType(action: WpAction): string {
    switch (action) {
      case WpAction.Waypoint:    return 'WPT';
      case WpAction.PosholdUnlim: return 'PH∞';
      case WpAction.PosholdTime:  return 'PHT';
      case WpAction.Rth:         return 'RTH';
      case WpAction.SetPoi:      return 'POI';
      case WpAction.Jump:        return 'JMP';
      case WpAction.SetHead:     return 'HDG';
      case WpAction.Land:        return 'LND';
      default:                   return '?';
    }
  }

  const displayNums = $derived(buildDisplayNumbers(currentMission.waypoints));
  const missionEndIdx = $derived(findMissionEndIndex(currentMission.waypoints));
  const greyedAt = (i: number) => missionEndIdx >= 0 && i > missionEndIdx;

  const stats = $derived(computeMissionStats(currentMission.waypoints));

  const transfer = $derived<TransferButtons>({
    download: { disabled: !$hasMsp, title: noMspText, onclick: handleDownload },
    upload: { disabled: !$hasMsp || uploadLocked || !!flightLockText, title: noMspText || flightLockText || uploadLockText, onclick: handleUpload },
    clear: { disabled: !$hasMsp || !!flightLockText, title: noMspText || flightLockText || $t('mission.fcClear'), onclick: handleFcClear },
  });

  // The pencil opens the map editor of the waypoint the selected row belongs to (a modifier: its waypoint's).
  const detail = $derived.by<WpDetail | null>(() => {
    const i = currentSelIdx;
    const wps = currentMission.waypoints;
    if (i < 0 || i >= wps.length) return null;
    const wp = wps[i];
    const pencilOn = !currentEditing && inavEditorOwner(wps, i) >= 0 && !greyedAt(i);
    return {
      title: `${isModifier(wp.action) ? '' : `WP ${displayNums.get(i) ?? ''} — `}${isFlyByHome(wp) ? $t('mission.flagFbh') : $t(WP_ACTION_KEYS[wp.action])}`,
      lines: inavWpDetailLines(wp, $t, iface, wps),
      pencil: pencilOn ? {
        active: $tempEditWp === i,
        disabled: $transferRunning,
        title: $transferRunning ? $t('mission.transferLocked') : $t('mission.editWpTemp'),
        onclick: () => { const on = $tempEditWp !== i; tempEditWp.set(on ? i : null); if (on) { requestMapAccess(); focusRowOnMap(i, 'edit'); } },
      } : null,
    };
  });

  const summaryLabel = $derived(currentMissionCount > 1
    ? $t('mission.summarySet', { values: { index: currentMissionIdx, count: currentMission.waypoints.length, total: $totalWpCount, max: MAX_WAYPOINTS_TOTAL } })
    : $t('mission.summaryCountMax', { values: { count: currentMission.waypoints.length, max: MAX_WAYPOINTS_TOTAL } }));
</script>

{#snippet notices()}
  {#if $geozoneMissionResult.active}
    {#if $geozoneMissionResult.nfzLaunchInside}
      <div class="gz-warn gz-warn-red">{$t('geozone.warnNfzLaunch')}</div>
    {/if}
    {#if $geozoneMissionResult.nfzPathViolated}
      <div class="gz-warn gz-warn-amber">{$t('geozone.warnNfzPath')}</div>
    {/if}
    {#if $geozoneMissionResult.inclusiveActive && $geozoneMissionResult.inclusiveViolated}
      <div class="gz-warn gz-warn-amber">{$t('geozone.warnInclusion')}</div>
    {/if}
  {/if}
{/snippet}

<!-- A transfer writes the tabs when it ends (upload: the open one): a switch under it would mix them. -->
{#snippet tabs()}
  <div class="mission-tabs">
    {#each Array.from({length: currentMissionCount}, (_, i) => i + 1) as n}
      <button class="mission-tab" class:active={currentMissionIdx === n} disabled={$transferRunning} onclick={() => switchMission(n)}>{n}</button>
    {/each}
    {#if currentMissionCount < MAX_MISSIONS}
      <button class="mission-tab mission-tab-add" disabled={$transferRunning} onclick={() => { const idx = addMission(); if (idx > 0) switchMission(idx); }}
        title={$transferRunning ? $t('mission.transferLocked') : $t('mission.addMission')}>+</button>
    {/if}
  </div>
{/snippet}

{#snippet rows(ctl: RowCtl)}
  {#each currentMission.waypoints as wp, i}
    {#if isFlyByHome(wp)}
      <WpRow idx={i} {ctl} selected={currentSel.has(i)} greyed={greyedAt(i)} kind="inav-mod"
        badge={String(displayNums.get(i) ?? '')} badgeKind="fbh" type={`↳ ${$t('mission.flagFbh')}`}
        alt={formatAltShort(wp)} altWarn={$aglTerrainGapsActive.has(i + 1)} param={`→ ${$t('mission.home')}`} />
    {:else if isModifier(wp.action)}
      {@const jumpError = $jumpErrorsActive.get(i + 1)}
      <WpRow idx={i} {ctl} selected={currentSel.has(i)} greyed={greyedAt(i)} kind="inav-mod"
        type={`↳ ${shortType(wp.action)}`} alt="—" param={formatParam(wp)} paramWarn={jumpError ? jumpErrorText(jumpError) : ''} />
    {:else}
      <WpRow idx={i} {ctl} handle selected={currentSel.has(i)} greyed={greyedAt(i)}
        badge={String(displayNums.get(i) ?? '')} type={shortType(wp.action)}
        alt={hasLocation(wp.action) ? formatAltShort(wp) : '—'} altWarn={$aglTerrainGapsActive.has(i + 1)} param={formatParam(wp)} />
    {/if}
  {/each}
{/snippet}

{#snippet eepromRow()}
  <div class="ctrl-row">
    <Button variant="warning" icon="download" full disabled={!$hasMsp || $transferRunning} title={noMspText} onclick={handleEepromLoad}>{$t('mission.eepromLoad')}</Button>
    <Button variant="warning" icon="save" full disabled={!$hasMsp || $transferRunning || isArmed() || uploadLocked} title={noMspText ? noMspText : uploadLocked ? uploadLockText : isArmed() ? $t('mission.eepromSaveArmed') : $t('mission.eepromSaveTooltip')} onclick={handleEepromSave}>{$t('mission.eepromSave')}</Button>
  </div>
{/snippet}

{#snippet lockNotes()}
  {#if terrainLocked}<div class="terrain-lock">{terrainLockText}</div>{/if}
  {#if jumpLocked}<div class="terrain-lock">{jumpLockText}</div>{/if}
{/snippet}

<MissionPanelFrame bind:this={frame}
  editing={currentEditing} ontoggleedit={() => editMode.update(v => !v)}
  canUndo={canUndoNow} canRedo={canRedoNow} onundo={() => undo()} onredo={() => redo()}
  {selection} primary={currentSelIdx} selectionSize={currentSel.size} onremoveselected={removeSelected}
  focusRow={(i) => focusRowOnMap(i)} onreorder={(from, to, after) => { void missionMoveGroup(from, to, after); }}
  onclear={handleClear}
  empty={currentMission.waypoints.length === 0}
  hint={`${$t('mission.dragReorderHint')} · ${$t('mission.selectAllListHint')}`}
  safehomeButton={showSafehomeBtn} safehomeView
  {detail} {transfer}
  libraryDisabled={$totalWpCount === 0} onsavelibrary={handleSaveToLibrary}
  onopenfile={handleOpenFile} onsavefile={handleSaveFile}
  saveFileDisabled={$aglTerrainGapsActive.size > 0} saveFileTitle={$aglTerrainGapsActive.size > 0 ? terrainLockText : ''}
  {stats}
  summary={currentMission.waypoints.length > 0 ? { label: summaryLabel, modified: $missionModified, flags: $missionFlags } : null}
  {notices} {tabs} {rows} {eepromRow} {lockNotes} />

<style>
  /* Geozone safety-check warnings (above the mission tabs/WP list). */
  .gz-warn { padding: 4px 8px; font-size: 11.5px; font-weight: 600; border-radius: 4px; margin-bottom: 4px; }
  .gz-warn-red { background: rgba(212, 0, 0, 0.18); color: #ff6b6b; border: 1px solid rgba(212, 0, 0, 0.5); }
  .gz-warn-amber { background: rgba(245, 166, 35, 0.16); color: #f5a623; border: 1px solid rgba(245, 166, 35, 0.45); }

  .mission-tabs { display: flex; border-bottom: 1px solid #444; background: #1a1a1a; border-radius: 4px 4px 0 0; margin-bottom: 4px; }
  .mission-tab { flex: 1; padding: 4px 0; border: none; background: transparent; color: #666; cursor: pointer; font-size: 11px; font-weight: 600; text-align: center; transition: all 0.15s; border-right: 1px solid #333; }
  .mission-tab:last-child { border-right: none; }
  .mission-tab:hover:not(.active) { color: #aaa; background: #252525; }
  .mission-tab.active { color: #37a8db; background: #1e2e3e; border-bottom: 2px solid #37a8db; }
  .mission-tab-add { min-width: 32px; flex: none; font-size: 14px; font-weight: bold; color: #555; }
  .mission-tab-add:hover { color: #37a8db !important; background: #1e2e3e; }

  .ctrl-row { display: flex; gap: 4px; }
  .terrain-lock { padding: 3px 6px; font-size: 11px; color: #f39c12; text-align: center; white-space: pre-line; }
</style>
