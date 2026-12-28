<!--
  SPDX-License-Identifier: GPL-3.0-or-later
  Copyright (C) 2026 Marc Hoffmann (b14ckyy)
-->

<!-- ArduMissionLayer.svelte
     Renders ArduPilot mission waypoints on the Leaflet map and the catalog-driven editor popup.
     Location (NAV) commands are markers; non-location commands are shown as INAV-style modifiers
     under their preceding waypoint. The editable fields come entirely from arduCommandCatalog.
     Usage: <ArduMissionLayer {map} />
-->
<script lang="ts">
  import { onDestroy, untrack } from 'svelte';
  import L from 'leaflet';
  import { get } from 'svelte/store';
  import { parseDegreesField } from '$lib/helpers/coordinateParse';
  import { wrapLng } from '$lib/utils/geo';
  import { requestMapAccess } from '$lib/stores/panelYield';
  import { focusWaypointOnMap } from '$lib/stores/mapCamera';
  import { t } from 'svelte-i18n';
  import {
    arduMission, arduSelectedWpIndex, arduSelectedWpIndices, arduEditMode, arduVehicleClass,
    arduSelectWpSingle, arduToggleWpSelection, arduClearWpSelection,
    arduUpdateWp, arduRemoveWp, arduAddWp, arduReplaceWps, arduTranslateWps, arduLaunchPoint,
    groupArduMission, groupEndIndex, moveArduGroup, type ArduGroup,
    MAV_CMD_NAV_WAYPOINT,
    MAV_FRAME_GLOBAL_RELATIVE_ALT,
    type ArduWaypoint, arduTempEditWp, arduWpListPick,
  } from '$lib/stores/missionArdupilot';
  import { batchEditOpen, openBatchEdit, closeBatchEdit } from '$lib/stores/batchEdit';
  import { activeSurveyPattern } from '$lib/stores/surveyPattern.svelte';
  import { transferRunning } from '$lib/stores/missionTransfer';
  import {
    CMD,
    cmdDef, cmdName, cmdRawName, cmdHasLocation, cmdStandaloneCoordinate, cmdIsLoiter, cmdIsTakeoff,
    cmdDefaultParams, cmdDefaultCoordParams, locationCommandsByCategory, modifierCommandsByCategory,
    cmdParams, paramValue, enumLabel, paramDisplay, paramFromDisplay, paramDisplayRange, paramUnit,
    type ParamSpec, type ParamIndex, type VehicleClass, type Firmware,
  } from '$lib/helpers/arduCommandCatalog';
  import { convertAltitude, displayKind, fromDisplayKind } from '$lib/utils/units';
  import { autopilotSystem, type AutopilotSystem } from '$lib/stores/autopilotContext';
  import { fcLoiterRadius } from '$lib/controllers/vehicleControl';
  import { showMission, replayActive } from '$lib/stores/missionView';
  import { arduWpDetailLines, arduAltShort } from '$lib/helpers/missionWpDetails';
  import {
    newPopupState, renderEditorPopup, closeEditorPopup, deferWhileStepping,
    numInputHtml, enumSelectHtml, paramRow, canonicalLabel, actionsHtml, modifierSection,
    addModifierSelect, disablePopupPropagation, editorMarkerTarget,
  } from '$lib/helpers/missionEditorPopup.svelte';
  import { iconForArduWp, arduTakeoffStandInSpec } from '$lib/helpers/missionIconsArdupilot';
  import { MISSION_PATH_COLOR, divIconFromSpec, launchMarkerIcon } from '$lib/helpers/missionIconPrimitives';
  import { settings } from '$lib/stores/settings';
  import { homePosition, type HomePosition } from '$lib/stores/home';
  import { activeWpNumber } from '$lib/stores/navStatus';
  import { arduTakeoffAnchor, arduTakeoffFallback } from '$lib/stores/arduTakeoffAnchor';
  import { startMarker, arduClimbOut } from '$lib/stores/startPoint';
  import type { StartMarker } from '$lib/helpers/startPoint';
  import { convertArduAltM } from '$lib/helpers/altConvert';
  import { arduAltRef, arduRefLabel, takeoffAltFloor, withArduRef } from '$lib/helpers/arduAltRef';
  import { arduHasGround, nextArduRefChecked } from '$lib/helpers/arduAglResolve';
  import { arduAglTerrainGaps } from '$lib/stores/arduMissionTerrain';
  import { arduPosContext, arduMarkerPos, arduPosSource, isClimbOutTakeoff, locatedAtZero, type ArduPosContext, type ClimbOutInput, type ArduTakeoffAnchor, type ArduTakeoffFallback } from '$lib/helpers/arduTakeoffAnchor';

  interface Props { map: L.Map; }
  let { map }: Props = $props();

  // Tracked by the render effect: the editor fields are read back in the unit they show. A derived, so
  // the map-state writes into `settings` on every pan do not redraw.
  const units = $derived($settings.interface);

  let currentWps     = $state<ArduWaypoint[]>(get(arduMission));
  let currentSelIdx  = $state<number>(get(arduSelectedWpIndex));
  let currentSelSet  = $state<Set<number>>(get(arduSelectedWpIndices));
  let currentEditing = $state<boolean>(get(arduEditMode));
  let currentHome    = $state<HomePosition>(get(homePosition));
  let currentVehicle = $state<VehicleClass>(get(arduVehicleClass));
  // Not reactive state: the active waypoint is one CSS class on its marker and is toggled in place.
  // A re-render for it would take every marker off the map for a frame.
  let currentActiveWp = get(activeWpNumber);
  let currentSystem  = $state<AutopilotSystem>(get(autopilotSystem));
  const firmware = $derived<Firmware>(currentSystem === 'px4' ? 'px4' : 'ardupilot');
  let currentShowMission  = $state<boolean>(get(showMission));
  let currentReplayActive = $state<boolean>(get(replayActive));

  const unsubMission  = arduMission.subscribe(wps => { currentWps = wps; });
  const unsubSelIdx   = arduSelectedWpIndex.subscribe(i => { currentSelIdx = i; });
  const unsubSelSet   = arduSelectedWpIndices.subscribe(s => { currentSelSet = s; });
  const unsubEditMode = arduEditMode.subscribe(e => { currentEditing = e; });
  const unsubHome     = homePosition.subscribe(h => { currentHome = h; });
  const unsubVehicle  = arduVehicleClass.subscribe(v => { currentVehicle = v; });
  const unsubSystem   = autopilotSystem.subscribe(s => { currentSystem = s; });
  const unsubShowMission  = showMission.subscribe(v => { currentShowMission = v; });
  const unsubReplayActive = replayActive.subscribe(v => { currentReplayActive = v; });
  /** In a replay the mission follows the player's "Mission" toggle; outside one it is always shown. */
  const missionHidden = () => currentReplayActive && !currentShowMission;

  // svelte-ignore state_referenced_locally
  const missionGroup = L.layerGroup().addTo(map);
  // Location markers by mission index for the current render — a group drag moves the other selected
  // markers live through this map before the store commit on dragend.
  const markersByIdx = new Map<number, L.Marker>();
  function markActiveWp() {
    for (const [i, marker] of markersByIdx) {
      marker.getElement()?.classList.toggle('mission-wp-active', currentActiveWp > 0 && i + 1 === currentActiveWp);
    }
  }
  // Subscribed down here: the store calls back at once, and that needs the marker map.
  const unsubActiveWp = activeWpNumber.subscribe(v => { currentActiveWp = v; markActiveWp(); });

  // AGL items without terrain data get a ring, toggled in place like the active waypoint.
  let noTerrainItems = new Set<number>();
  function markNoTerrain() {
    for (const [i, marker] of markersByIdx) marker.getElement()?.classList.toggle('mission-wp-noterrain', noTerrainItems.has(i + 1));
  }
  const unsubNoTerrain = arduAglTerrainGaps.subscribe(v => { noTerrainItems = new Set(v); markNoTerrain(); });
  // Shared editor-popup lifecycle (content-signature redraw guard lives in the framework module).
  const popupState = newPopupState();
  // Which "Advanced" param sections are expanded, keyed per section ('primary' / 'mod-<idx>'). Persisted
  // here (not just in the DOM) so a value edit — which rebuilds the popup HTML — keeps them open.
  const expandedAdv = new Set<string>();

  // The live take-off anchor (ArduPilot): a change of kind re-renders, a move only shifts the layers drawn
  // at it — a re-render per position update would take every marker off the map for a frame.
  let currentAnchor: ArduTakeoffAnchor | null = null;
  let lastAnchorKind = 'none';
  let anchorKind = $state('none');
  const anchorBound = {
    markers: [] as (L.Marker | L.Circle)[],
    lines: [] as { line: L.Polyline; ends: [boolean, boolean] }[],
    fp: [] as L.LatLng[], fpSlots: [] as number[], popup: false,
  };
  let draggedMarker: L.Marker | null = null;
  function moveAnchorInPlace() {
    if (!currentAnchor) return;
    const ll = L.latLng(currentAnchor.lat, currentAnchor.lon);
    // A marker under the pointer stays there: its dragend writes where it is.
    for (const m of anchorBound.markers) if (m !== draggedMarker) m.setLatLng(ll);
    for (const { line, ends } of anchorBound.lines) {
      const [a, b] = line.getLatLngs() as L.LatLng[];
      line.setLatLngs([ends[0] ? ll : a, ends[1] ? ll : b]);
    }
    for (const k of anchorBound.fpSlots) anchorBound.fp[k] = ll;
    if (anchorBound.popup && popupState.popup) { popupState.popup.setLatLng(ll); popupState.latLng = ll; }
  }
  const unsubAnchor = arduTakeoffAnchor.subscribe(a => {
    currentAnchor = a;
    const kind = a?.kind ?? 'none';
    if (kind === lastAnchorKind) { moveAnchorInPlace(); return; }
    lastAnchorKind = kind;
    anchorKind = kind;
  });

  // Planned start point: places an ArduPilot first take-off (via the fallback); where none stands for it (PX4
  // always) it is the "L" of INAV's layer (stores/startPoint.ts). A drag moves the point, not the mission.
  let currentFallback = $state<ArduTakeoffFallback>(get(arduTakeoffFallback));
  let currentStartMarker = $state<StartMarker | null>(null);
  let launchMarker: L.Marker | undefined;
  /** Movable only at the planned point: pinned at the vehicle, the drag would write a live position. */
  function renderLaunchMarker() {
    const lp = currentStartMarker;
    if (!lp) {
      if (launchMarker) { map.removeLayer(launchMarker); launchMarker = undefined; }
      return;
    }
    if (launchMarker) launchMarker.setLatLng([lp.lat, lp.lon]);
    else {
      launchMarker = L.marker([lp.lat, lp.lon], { draggable: true, zIndexOffset: 500, icon: launchMarkerIcon() }).addTo(map);
      launchMarker.bindTooltip($t('missionLayer.launchReference'), { direction: 'top', offset: [0, -20] });
      launchMarker.on('dragend', () => {
        const p = launchMarker?.getLatLng();
        if (p) arduLaunchPoint.set({ lat: p.lat, lon: wrapLng(p.lng) });
      });
    }
    if (lp.movable) launchMarker.dragging?.enable();
    else launchMarker.dragging?.disable();
  }
  const unsubFallback = arduTakeoffFallback.subscribe(f => { currentFallback = f; });
  const unsubLaunch = startMarker.subscribe(m => { currentStartMarker = m; renderLaunchMarker(); });
  let currentClimbOut = $state<ClimbOutInput | null>(null);
  const unsubClimbOut = arduClimbOut.subscribe(c => { currentClimbOut = c; });

  /** Speed is no per-WP field in ArduPilot (DO_CHANGE_SPEED), so the edit-mode label leads with altitude. */
  function arduParamLabelHtml(wp: ArduWaypoint, vehicle: VehicleClass): string {
    const lines = [`${arduAltShort(wp.alt, units)} ${arduRefLabel(wp)}`];
    const params = cmdParams(wp.command, firmware, vehicle);
    if (params) {
      const vals = [wp.param1, wp.param2, wp.param3, wp.param4];
      const parts: string[] = [];
      for (const pidx of [1, 2, 3, 4] as const) {
        const spec = params[pidx];
        if (!spec || spec.advanced) continue;
        const v = paramValue(spec, vals[pidx - 1]);
        if (spec.enumStrings && spec.enumValues) parts.push(enumLabel(spec, v));
        else if (v !== 0) parts.push(`${paramDisplay(spec, v, units)}${paramUnit(spec, units) ?? ''}`);
      }
      if (parts.length) lines.push(parts.slice(0, 2).join(' · '));
    }
    return `<div class="wp-param-label">${lines.join('<br>')}</div>`;
  }

  function createParamLabel(latLng: L.LatLng, html: string): L.Marker {
    return L.marker(latLng, {
      icon: L.divIcon({ className: 'wp-param-label-wrapper', html, iconSize: [1, 1], iconAnchor: [-12, 10] }),
      interactive: false,
    });
  }

  // ── Catalog-driven editor HTML ──────────────────────────────────────

  function paramFieldHtml(spec: ParamSpec, value: number, dataAttr: string): string {
    if (spec.enumStrings && spec.enumValues) {
      const options = spec.enumValues.map((v, i) => [v, spec.enumStrings![i]] as [number, string]);
      return enumSelectHtml(dataAttr, options, value);
    }
    const step = spec.decimals && spec.decimals > 0 ? Math.pow(10, -spec.decimals) : 1;
    // The range is rounded inward, the value to the nearest: at a limit the field must not sit outside it.
    const range = paramDisplayRange(spec, units);
    const shown = Math.min(range.max ?? Infinity, Math.max(range.min ?? -Infinity, paramDisplay(spec, value, units)));
    return numInputHtml(dataAttr, shown, { step, ...range, decimals: spec.decimals ?? 0, unit: paramUnit(spec, units) });
  }

  function paramRowsHtml(wp: ArduWaypoint, vehicle: VehicleClass, target: 'primary' | 'mod', modIdx = -1): string {
    const params = cmdParams(wp.command, firmware, vehicle);
    if (!params) return '';
    let normal = '';
    let advanced = '';
    for (const pidx of [1, 2, 3, 4, 5, 6, 7] as ParamIndex[]) {
      const spec = params[pidx];
      if (!spec) continue;
      // params 5/6/7 are stored in x/y/z (lat/lon/alt) — read them raw for non-coordinate commands.
      const value = paramValue(spec, pidx <= 4
        ? [wp.param1, wp.param2, wp.param3, wp.param4][pidx - 1]
        : [wp.lat, wp.lon, wp.alt][pidx - 5]);
      const dataAttr = target === 'primary'
        ? `data-target="primary" data-pidx="${pidx}"`
        : `data-target="mod" data-modidx="${modIdx}" data-pidx="${pidx}"`;
      const isEnum = !!(spec.enumStrings && spec.enumValues);
      const row = paramRow(spec.label, paramFieldHtml(spec, value, dataAttr), { unit: isEnum ? spec.units : undefined, tooltip: spec.tooltip });
      if (spec.advanced) advanced += row; else normal += row;
    }
    if (advanced) {
      const key = target === 'primary' ? 'primary' : `mod-${modIdx}`;
      const open = expandedAdv.has(key);
      normal += `<button type="button" class="wpe-adv-toggle" data-advtoggle data-advkey="${key}">${open ? '▴' : '▾'} ${$t('missionLayer.advanced')}</button>`
        + `<div class="wpe-adv-body" data-advbody${open ? '' : ' hidden'}>${advanced}</div>`;
    }
    return normal;
  }

  function categorizedOptions(
    groups: { category: string; cmds: { id: number; friendlyName: string }[] }[],
    selected: number,
  ): string {
    return groups.map(g =>
      `<optgroup label="${g.category}">`
      + g.cmds.map(c => `<option value="${c.id}"${c.id === selected ? ' selected' : ''}>${c.friendlyName}</option>`).join('')
      + `</optgroup>`,
    ).join('');
  }

  function primaryCmdSelectHtml(cmd: number, vehicle: VehicleClass): string {
    const groups = locationCommandsByCategory(vehicle, firmware);
    let opts = categorizedOptions(groups, cmd);
    // Keep an out-of-catalog / non-location current command selectable so it round-trips.
    if (!groups.some(g => g.cmds.some(c => c.id === cmd))) {
      opts = `<option value="${cmd}" selected>${cmdName(cmd)}</option>` + opts;
    }
    return `<select data-field="cmdType" class="wpe-cmd-select">${opts}</select>`;
  }

  function addModSelectHtml(vehicle: VehicleClass): string {
    const groups = modifierCommandsByCategory(vehicle, firmware);
    const opts = `<option value="" selected disabled>${$t('missionLayer.addModifier')}</option>`
      + categorizedOptions(groups, -1);
    return addModifierSelect(opts);
  }

  /** Leading modifiers that belong to no waypoint stay first: the first movable group has an anchor. */
  const firstMovableGroup = (groups: ArduGroup[]) => groups.findIndex(g => g.anchor !== null);

  function buildGroupEditorHtml(group: ArduGroup, groupPos: number, firstPos: number, groupCount: number, vehicle: VehicleClass): string {
    const wp = group.anchor!;
    const idx = group.anchorIdx;
    const def = cmdDef(wp.command);
    const displayNum = idx + 1;

    let html = `<div class="wp-editor-popup wp-editor-popup-ardu ctl-flight">`;
    html += `<div class="wpe-header"><span class="wpe-num">WP${displayNum}</span>${primaryCmdSelectHtml(wp.command, vehicle)}</div>`;
    html += `<div class="wpe-canonical-line"><span class="wpe-canonical">${cmdRawName(wp.command)}</span></div>`;

    if (def?.specifiesCoordinate) {
      html += `<div class="wpe-row"><label>${$t('missionLayer.alt')}</label>`
        // Negative is a waypoint below home (a launch from a hill); a take-off keeps a height above 0 (PX4 rejects it, Plane ends it at once).
        + numInputHtml('data-field="alt"', displayKind(wp.alt, 'altitude', units, 0), { step: 1, min: def.isTakeoff ? 1 : undefined, decimals: 0, unit: convertAltitude(0, units.altitudeUnit).unit })
        + `<button data-field="frameToggle" class="wpe-toggle">${arduRefLabel(wp)}</button></div>`;
      // ArduPilot ignores a take-off's coordinates: no fields. PX4 flies to them, 0/0 too.
      if (!def.isTakeoff || currentSystem !== 'ardupilot') {
        const latDeg = (wp.lat / 1e7).toFixed(7);
        const lonDeg = (wp.lon / 1e7).toFixed(7);
        html += `<div class="wpe-row"><label>${$t('missionLayer.lat')}</label><input type="text" data-field="lat" value="${latDeg}" class="wpe-coord-input"/></div>`;
        html += `<div class="wpe-row"><label>${$t('missionLayer.lon')}</label><input type="text" data-field="lon" value="${lonDeg}" class="wpe-coord-input"/></div>`;
      }
    }

    html += paramRowsHtml(wp, vehicle, 'primary');

    // Modifiers (non-location commands attached to this waypoint), INAV-style — numbered (ArduPilot
    // numbers every mission item).
    for (const m of group.modifiers) {
      const def2 = cmdDef(m.wp.command);
      const applies = def2?.appliesTo === 'next' ? ` <span class="wpe-applies">${$t('missionLayer.appliesNext')}</span>` : '';
      const header = `${m.idx + 1} ${canonicalLabel(cmdName(m.wp.command), cmdRawName(m.wp.command))}${applies}`;
      html += modifierSection(header, paramRowsHtml(m.wp, vehicle, 'mod', m.idx), `data-modremove="${m.idx}"`, $t('missionLayer.removeModifier'));
    }

    html += addModSelectHtml(vehicle);
    html += actionsHtml({
      disableUp: groupPos <= firstPos, disableDown: groupPos >= groupCount - 1,
      upTitle: $t('missionLayer.moveUp'), downTitle: $t('missionLayer.moveDown'), removeTitle: $t('missionLayer.removeWp'),
    });
    html += `</div>`;
    return html;
  }

  function setParam(targetIdx: number, pidx: number, value: number) {
    const cur = get(arduMission)[targetIdx];
    if (!cur) return;
    const patch = { ...cur };
    if (pidx === 1) patch.param1 = value;
    else if (pidx === 2) patch.param2 = value;
    else if (pidx === 3) patch.param3 = value;
    else if (pidx === 4) patch.param4 = value;
    else if (pidx === 5) patch.lat = value; // params 5/6/7 = x/y/z
    else if (pidx === 6) patch.lon = value;
    else patch.alt = value;
    arduUpdateWp(targetIdx, patch);
  }

  function moveGroup(group: ArduGroup, dir: -1 | 1) {
    const wps = get(arduMission);
    const groups = groupArduMission(wps);
    const gi = groups.findIndex(g => g.anchorIdx === group.anchorIdx);
    if (gi < 0 || gi + dir < firstMovableGroup(groups) || gi + dir >= groups.length) return;
    const next = moveArduGroup(wps, gi, dir < 0 ? gi - 1 : gi + 2);
    if (next === wps) return;
    const anchor = groups[gi].anchor;
    arduReplaceWps(next);
    reselect(anchor ? next.indexOf(anchor) : -1);
  }

  /** The store drops `arduTempEditWp` when the primary changes, so a view-mode editor is re-opened after it. */
  function reselect(i: number, edit: () => void = () => {}) {
    const temp = get(arduTempEditWp) !== null;
    edit();
    if (i >= 0) arduSelectWpSingle(i); else arduClearWpSelection();
    if (temp) arduTempEditWp.set(i);
  }

  /** The toggle says why AGL is missing from its cycle, and shows an AGL altitude that cannot be resolved. */
  function flagRefToggle(btn: HTMLButtonElement | null, idx: number) {
    const wps = get(arduMission);
    const w = wps[idx];
    if (!btn || !w || cmdIsTakeoff(w.command)) return;
    const ctx = arduPosContext(currentSystem, wps, currentAnchor, currentFallback, currentClimbOut);
    void arduHasGround(wps, idx, ctx).then((ok) => {
      if (ok) return;
      const agl = arduAltRef(w) === 'agl';
      btn.title = $t(agl ? 'missionLayer.aglLocked' : 'missionLayer.aglNoTerrain');
      if (agl) btn.classList.add('wpe-toggle-warn');
    });
  }

  function attachGroupEditorEvents(popup: L.Popup, group: ArduGroup) {
    const el = popup.getElement();
    if (!el) return;
    const idx = group.anchorIdx;
    const wp = () => get(arduMission)[idx];

    (el.querySelector('select[data-field="cmdType"]') as HTMLSelectElement | null)?.addEventListener('change', async (e) => {
      const newCmd = Number((e.target as HTMLSelectElement).value);
      const wps = get(arduMission);
      const cur = wps[idx]; if (!cur) return;
      let next: ArduWaypoint = { ...cur, command: newCmd, ...cmdDefaultParams(newCmd, firmware, currentVehicle) };
      // A take-off is never above the ground at the item: it goes to REL, at the same height where the terrain allows.
      const ref = arduAltRef(cur);
      if (cmdIsTakeoff(newCmd) && (ref === 'agl' || ref === 'trn')) {
        const ctx = arduPosContext(currentSystem, wps, currentAnchor, currentFallback, currentClimbOut);
        const relAlt = await convertArduAltM(wps, idx, 'rel', ctx);
        if (relAlt == null && ref === 'agl') {
          // Without ground at the item it keeps AGL and cannot become a take-off; with it, AMSL needs no start ground.
          const amsl = await convertArduAltM(wps, idx, 'amsl', ctx);
          if (amsl == null) { (e.target as HTMLSelectElement).value = String(cur.command); return; }
          next = withArduRef(next, 'amsl', amsl);
        } else {
          next = withArduRef(next, 'rel', relAlt ?? cur.alt);
        }
        if (wp() !== cur) return;
      }
      arduUpdateWp(idx, { ...next, alt: takeoffAltFloor(next, next.alt, units) });
    });

    (el.querySelector('input[data-field="alt"]') as HTMLInputElement | null)?.addEventListener('change', (e) => {
      const cur = wp(); if (!cur) return;
      arduUpdateWp(idx, { ...cur, alt: takeoffAltFloor(cur, fromDisplayKind(Number((e.target as HTMLInputElement).value), 'altitude', units), units) });
    });

    // Keeps the height. Without a ground reference the number stays; an AGL item without ground keeps AGL (TRN
    // included: from there the number would leave unconverted), one whose start lacks it goes to AMSL.
    const refToggle = el.querySelector('button[data-field="frameToggle"]') as HTMLButtonElement | null;
    refToggle?.addEventListener('click', async () => {
      const wps = get(arduMission);
      const cur = wps[idx]; if (!cur) return;
      const ctx = arduPosContext(currentSystem, wps, currentAnchor, currentFallback, currentClimbOut);
      if (arduAltRef(cur) === 'agl' && !(await arduHasGround(wps, idx, ctx))) return;
      let ref = await nextArduRefChecked(wps, [idx], arduAltRef(cur), firmware, ctx);
      let conv = await convertArduAltM(wps, idx, ref, ctx);
      if (conv == null && arduAltRef(cur) === 'agl') {
        // The ground at the start may be the missing one: AMSL needs only the item's.
        ref = 'amsl';
        conv = await convertArduAltM(wps, idx, ref, ctx);
        if (conv == null) return;
      }
      // Changed while the elevations were read: the converted number is stale.
      if (wp() !== cur) return;
      arduUpdateWp(idx, withArduRef(cur, ref, takeoffAltFloor(cur, conv ?? cur.alt, units)));
    });
    flagRefToggle(refToggle, idx);

    const latInput = el.querySelector('input[data-field="lat"]') as HTMLInputElement | null;
    const lonInput = el.querySelector('input[data-field="lon"]') as HTMLInputElement | null;
    function applyCoordChange() {
      const newLat = parseDegreesField(latInput?.value ?? '', 90);
      const newLon = parseDegreesField(lonInput?.value ?? '', 180);
      if (isNaN(newLat) || isNaN(newLon)) return;
      const cur = wp(); if (!cur) return;
      arduUpdateWp(idx, { ...cur, lat: Math.round(newLat * 1e7), lon: Math.round(newLon * 1e7) });
      map.panTo(L.latLng(newLat, newLon));
    }
    latInput?.addEventListener('change', applyCoordChange);
    lonInput?.addEventListener('change', applyCoordChange);

    el.querySelectorAll('[data-pidx]').forEach((node) => {
      node.addEventListener('change', () => {
        const n = node as HTMLInputElement | HTMLSelectElement;
        const pidx = Number(n.dataset.pidx);
        const targetIdx = n.dataset.target === 'mod' ? Number(n.dataset.modidx) : idx;
        const target = get(arduMission)[targetIdx];
        const spec = target ? cmdParams(target.command, firmware, currentVehicle)?.[pidx as ParamIndex] : undefined;
        setParam(targetIdx, pidx, spec ? paramFromDisplay(spec, Number(n.value), units) : Number(n.value));
      });
    });

    el.querySelectorAll('button[data-modremove]').forEach((btn) => {
      btn.addEventListener('click', () => {
        const removed = Number((btn as HTMLElement).dataset.modremove);
        reselect(removed < idx ? idx - 1 : idx, () => arduRemoveWp(removed));
      });
    });

    (el.querySelector('select[data-field="addMod"]') as HTMLSelectElement | null)?.addEventListener('change', (e) => {
      const newCmd = Number((e.target as HTMLSelectElement).value);
      if (!newCmd) return;
      const cur = wp();
      const standalone = cmdStandaloneCoordinate(newCmd);
      const coord = cmdDefaultCoordParams(newCmd); // params 5/6/7 defaults (data-in-x/y/z commands)
      const mod: ArduWaypoint = {
        command: newCmd, frame: MAV_FRAME_GLOBAL_RELATIVE_ALT, ...cmdDefaultParams(newCmd, firmware, currentVehicle),
        lat: standalone && cur ? cur.lat : (coord.x ?? 0),
        lon: standalone && cur ? cur.lon : (coord.y ?? 0),
        alt: coord.z ?? 0, autocontinue: true,
      };
      // A JUMP_TAG marks the waypoint being edited as the jump target, so it must go BEFORE the anchor
      // (the FC resumes at the next nav waypoint after the tag = this waypoint). All other modifiers
      // act on / gate from this waypoint, so they trail it.
      const leading = newCmd === CMD.JUMP_TAG;
      const at = leading ? group.anchorIdx : groupEndIndex(group);
      const updated = [...get(arduMission)];
      updated.splice(at, 0, mod);
      arduReplaceWps(updated);
      // Inserting before the anchor shifts it down one; keep the editor on the same waypoint.
      reselect(leading ? idx + 1 : idx);
    });

    // Advanced-params expander(s): toggle the sibling body AND remember the state in `expandedAdv`, so a
    // subsequent value edit (which rebuilds the popup HTML) re-renders the section already open.
    el.querySelectorAll('[data-advtoggle]').forEach((btn) => {
      btn.addEventListener('click', (e) => {
        e.preventDefault(); e.stopPropagation();
        const b = btn as HTMLElement;
        const body = b.nextElementSibling as HTMLElement | null;
        if (!body) return;
        const key = b.dataset.advkey ?? 'primary';
        const show = body.hasAttribute('hidden');
        if (show) { body.removeAttribute('hidden'); expandedAdv.add(key); }
        else { body.setAttribute('hidden', ''); expandedAdv.delete(key); }
        b.textContent = `${show ? '▴' : '▾'} ${$t('missionLayer.advanced')}`;
      });
    });

    el.querySelector('button[data-action="moveUp"]')?.addEventListener('click', () => moveGroup(group, -1));
    el.querySelector('button[data-action="moveDown"]')?.addEventListener('click', () => moveGroup(group, 1));
    el.querySelector('button[data-action="remove"]')?.addEventListener('click', () => {
      const drop = new Set([group.anchorIdx, ...group.modifiers.map(m => m.idx)]);
      arduReplaceWps(get(arduMission).filter((_, i) => !drop.has(i)));
      // The whole set: a stale index would draw the item that moves up into it as selected.
      arduClearWpSelection();
    });

    disablePopupPropagation(el);
  }

  /** A location item without a position (ArduPilot, 0/0, nothing located before it) keeps a marker at 0°/0°:
   *  its editor opens only from a marker. It is no point of the path. */
  function wpDisplayLatLng(i: number, wps: ArduWaypoint[], ctx: ArduPosContext): L.LatLng | null {
    const p = arduMarkerPos(wps, i, ctx);
    if (p) return L.latLng(p.lat, p.lon);
    return cmdHasLocation(wps[i].command) && !cmdIsTakeoff(wps[i].command) ? L.latLng(0, 0) : null;
  }

  function findPrevLocationIdx(wps: ArduWaypoint[], fromIndex: number): number {
    for (let i = fromIndex - 1; i >= 0; i--) {
      if (cmdHasLocation(wps[i].command)) return i;
    }
    return -1;
  }

  /** First location waypoint at or after `fromIndex` (the visual target of a jump that lands on a
   *  non-location item such as a Jump Tag). */
  function findNextLocationIdx(wps: ArduWaypoint[], fromIndex: number): number {
    for (let i = Math.max(0, fromIndex); i < wps.length; i++) {
      if (cmdHasLocation(wps[i].command)) return i;
    }
    return -1;
  }

  /** Resolve where a jump points, as a mission-item index: DO_JUMP targets an absolute item number
   *  (param1, 1-based); DO_JUMP_TAG targets the JUMP_TAG item whose id matches param1. -1 if none. */
  function jumpTargetIdx(wps: ArduWaypoint[], jump: ArduWaypoint): number {
    if (jump.command === CMD.DO_JUMP) return Math.round(jump.param1) - 1;
    if (jump.command === CMD.DO_JUMP_TAG) {
      const tag = Math.round(jump.param1);
      return wps.findIndex((w) => w.command === CMD.JUMP_TAG && Math.round(w.param1) === tag);
    }
    return -1;
  }

  // ── Render ──────────────────────────────────────────────────────────

  /** While the pattern generator is open or a transfer runs the mission stays visible (the pattern attaches to
   *  it) but takes no edit: no drag / popup / path-insert / map-add / batch edit. */
  const editLocked = () => activeSurveyPattern.isActive || $transferRunning;

  function renderMission(wps: ArduWaypoint[], selIdx: number, editing: boolean, home: HomePosition, vehicle: VehicleClass, activeWp: number, anchor: ArduTakeoffAnchor | null) {
    const groups = groupArduMission(wps);
    const selGroup = groups.find(g => g.anchorIdx === selIdx || g.modifiers.some(m => m.idx === selIdx)) ?? null;

    missionGroup.clearLayers(); // markers/lines only — the editor popup is a separate map layer
    markersByIdx.clear();
    anchorBound.markers = []; anchorBound.lines = []; anchorBound.fpSlots = []; anchorBound.popup = false;
    if (wps.length === 0 || missionHidden()) { closeEditorPopup(map, popupState); return; }
    const ctx = arduPosContext(currentSystem, wps, anchor, currentFallback, currentClimbOut);
    const tk = ctx.takeoffs;
    const atAnchor = new Set<number>();
    if (tk) {
      for (let i = 0; i < wps.length; i++) {
        const s = arduPosSource(wps, i, ctx);
        const k = s >= 0 ? tk.get(s)?.kind : undefined;
        if (k === 'standIn' || k === 'home') atAnchor.add(i);
      }
    }
    const anchored = (idx: number) => atAnchor.has(idx);
    const locked = editLocked();

    const fpPositions: L.LatLng[] = [];
    const fpWpIndices: number[] = [];
    // Count of jump badges already placed per source waypoint, so multiple jumps stack instead of overlap.
    const jumpBadgesBySource = new Map<number, number>();

    for (let i = 0; i < wps.length; i++) {
      const wp = wps[i];
      const hasLoc = cmdHasLocation(wp.command);
      const standalone = cmdStandaloneCoordinate(wp.command);
      const displayNum = i + 1;

      if (hasLoc || standalone) {
        const isTakeoff = cmdIsTakeoff(wp.command);
        const latLng = wpDisplayLatLng(i, wps, ctx);
        if (!latLng) continue;
        const tkKind = tk && isTakeoff ? tk.get(i)?.kind : undefined;

        // Shown at the item before it: under that item's marker, which keeps the clicks and the drag.
        const stacked = hasLoc && !isTakeoff && arduPosSource(wps, i, ctx) !== i;
        if (hasLoc && arduMarkerPos(wps, i, ctx)) {
          // PX4 plane: the take-off is reached by height alone (`ClimbOutInput`), the path starts at the start.
          const climbOut = isClimbOutTakeoff(i, ctx);
          const start = climbOut ? ctx.climbOut?.start : null;
          const pathLl = climbOut ? (start ? L.latLng(start.lat, start.lon) : null) : latLng;
          if (pathLl) {
            if (anchored(i)) anchorBound.fpSlots.push(fpPositions.length);
            fpPositions.push(pathLl); fpWpIndices.push(i);
          }
          if (start && !locatedAtZero(wp)) {
            L.polyline([[start.lat, start.lon], latLng], { color: MISSION_PATH_COLOR, weight: 2, opacity: 0.8, dashArray: '4 6', interactive: false })
              .addTo(missionGroup);
          }
        }
        // Armed or a replay start: the "H" stands for the take-off (the jump block below never applies here).
        if (tkKind === 'home') continue;

        // ArduPilot: a first take-off without a live anchor (offline, or connected without a position) is the start
        // point and movable outside edit mode too, like the launch marker. Anything else in edit mode. Never while
        // editing is locked.
        const startPoint = tkKind === 'stored' || tkKind === 'planned' || tkKind === 'centroid';
        const movable = !(home.set && home.source === 'replay');
        const draggable = !locked && (tkKind !== undefined ? startPoint && (editing || movable) : editing);
        const inSel = currentSelSet.has(i); // any selected → red icon (matches the INAV layer)
        const marker = L.marker(latLng, {
          icon: tkKind === 'standIn'
            ? divIconFromSpec(arduTakeoffStandInSpec(inSel), activeWp > 0 && displayNum === activeWp)
            : iconForArduWp(wp, displayNum, inSel, activeWp > 0 && displayNum === activeWp),
          draggable,
          zIndexOffset: stacked ? -1000 : 0,
          title: `WP${displayNum}: ${cmdName(wp.command)}`,
        }).addTo(missionGroup);
        markersByIdx.set(i, marker);
        if (anchored(i)) anchorBound.markers.push(marker);

        // A plain tap in edit mode toggles the selection (touch-friendly, no modifier key; mirrors the INAV layer).
        marker.on('click', () => {
          if (editing) arduToggleWpSelection(i);
          else if (currentSelIdx === i) arduClearWpSelection();
          else { arduSelectWpSingle(i); const p = marker.getLatLng(); focusWaypointOnMap(p.lat, p.lng, 'marker'); }
        });
        if (draggable) {
          // A drag of a multi-selected marker moves the whole selection in one undo step (Ctrl+A, then drag =
          // the whole mission).
          let groupStart: Map<number, L.LatLng> | null = null;
          let selfStart: L.LatLng | null = null;
          marker.on('dragstart', () => {
            draggedMarker = marker;
            const sel = get(arduSelectedWpIndices);
            if (editing && sel.has(i) && sel.size > 1) {
              selfStart = marker.getLatLng();
              groupStart = new Map();
              for (const j of sel) {
                if (j === i) continue;
                const m = markersByIdx.get(j);
                if (m) groupStart.set(j, m.getLatLng());
              }
            } else {
              groupStart = null;
              selfStart = null;
            }
          });
          marker.on('drag', () => {
            if (!groupStart || !selfStart) return;
            const p = marker.getLatLng();
            const dLat = p.lat - selfStart.lat;
            const dLng = p.lng - selfStart.lng;
            for (const [j, s] of groupStart) markersByIdx.get(j)?.setLatLng([s.lat + dLat, s.lng + dLng]);
          });
          marker.on('dragend', () => {
            draggedMarker = null;
            const pos = marker.getLatLng();
            if (groupStart && selfStart) {
              const dLat = Math.round((pos.lat - selfStart.lat) * 1e7);
              const dLon = Math.round((pos.lng - selfStart.lng) * 1e7);
              arduTranslateWps(new Set(get(arduSelectedWpIndices)), dLat, dLon);
              groupStart = null;
              selfStart = null;
              return;
            }
            // ArduPilot does not fly to it: the drag moves the start point, the mission stays as it is.
            if (startPoint) { arduLaunchPoint.set({ lat: pos.lat, lon: wrapLng(pos.lng) }); return; }
            const cur = get(arduMission)[i];
            if (cur) arduUpdateWp(i, { ...cur, lat: Math.round(pos.lat * 1e7), lon: Math.round(wrapLng(pos.lng) * 1e7) });
          });
        }

        // Radius in param3, param2 for NAV_LOITER_TO_ALT. ArduPilot keeps only the direction of a timed
        // loiter and flies its own loiter radius: drawn while `fcLoiterRadius` is known (read at connect).
        const radiusIdx = wp.command === CMD.NAV_LOITER_TO_ALT ? 2 : 3;
        const signOnly = !!cmdParams(wp.command, firmware, vehicle)?.[radiusIdx]?.sign;
        const loiterRadius = signOnly ? (get(fcLoiterRadius) ?? 0) : (radiusIdx === 2 ? wp.param2 : wp.param3);
        if (cmdIsLoiter(wp.command) && loiterRadius > 0) {
          const ring = L.circle(latLng, {
            radius: Math.abs(loiterRadius),
            color: '#f39c12', weight: 1.5, fill: false, opacity: 0.5, dashArray: '4 4',
          }).addTo(missionGroup);
          if (anchored(i)) anchorBound.markers.push(ring);
        }

        if (!editing) {
          // Hover (view mode): list every parameter — shared with the panel footer so they never drift.
          const detail = arduWpDetailLines(wp, $t, firmware, vehicle, units).map((l) => `${l.label}: ${l.value}`).join('<br>');
          marker.bindTooltip(
            `<b>WP${displayNum} ${cmdName(wp.command)}</b>${detail ? '<br>' + detail : ''}`,
            { direction: 'top', offset: L.point(0, -20) },
          );
        }

        // Not on the selected WP: its editor popup shows the same values.
        if (editing && hasLoc && i !== selIdx) {
          const label = createParamLabel(latLng, arduParamLabelHtml(wp, vehicle)).addTo(missionGroup);
          if (anchored(i)) anchorBound.markers.push(label);
        }
      }

      // Jump connector line — DO_JUMP (→ absolute item) and DO_JUMP_TAG (→ matching Jump Tag). Both
      // draw from the jump's preceding waypoint to the first location at/after the resolved target.
      if ((wp.command === CMD.DO_JUMP || wp.command === CMD.DO_JUMP_TAG) && wp.param1 > 0) {
        const targetIdx = jumpTargetIdx(wps, wp);
        const targetLocIdx = targetIdx >= 0 ? findNextLocationIdx(wps, targetIdx) : -1;
        const prevLocIdx = findPrevLocationIdx(wps, i);
        const src = prevLocIdx >= 0 ? wpDisplayLatLng(prevLocIdx, wps, ctx) : null;
        const dst = targetLocIdx >= 0 ? wpDisplayLatLng(targetLocIdx, wps, ctx) : null;
        if (src && dst) {
          const repeat = wp.param2 < 0 ? '∞' : wp.param2;
          const label = wp.command === CMD.DO_JUMP
            ? `Jump → WP${wp.param1} ×${repeat}`
            : `Jump → Tag ${wp.param1} ×${repeat}`;
          const jumpLine = L.polyline([src, dst], { color: '#8e44ad', weight: 3, dashArray: '8 4', opacity: 0.8 })
            .addTo(missionGroup)
            .bindTooltip(label, { sticky: true });
          if (anchored(prevLocIdx) || anchored(targetLocIdx)) {
            anchorBound.lines.push({ line: jumpLine, ends: [anchored(prevLocIdx), anchored(targetLocIdx)] });
          }
          // Repeat-count badge on the source waypoint marker — ArduPilot otherwise shows no count.
          // Stacked upward when a waypoint has several jumps so the pills don't overlap.
          const stack = jumpBadgesBySource.get(prevLocIdx) ?? 0;
          const badge = L.marker(src, {
            icon: L.divIcon({
              className: 'mission-jump-badge',
              html: `↺${repeat}`,
              iconSize: [34, 18],
              iconAnchor: [-4, 64 + stack * 20],
            }),
            interactive: false,
            zIndexOffset: 1000,
          }).addTo(missionGroup);
          if (anchored(prevLocIdx)) anchorBound.markers.push(badge);
          jumpBadgesBySource.set(prevLocIdx, stack + 1);
        }
      }
    }

    if (fpPositions.length > 1) {
      const insertOnPath = (e: L.LeafletMouseEvent) => {
        L.DomEvent.stopPropagation(e);
        let bestInsertIdx = wps.length;
        let bestDist = Infinity;
        for (let s = 0; s < fpPositions.length - 1; s++) {
          const mid = L.latLng((fpPositions[s].lat + fpPositions[s + 1].lat) / 2, (fpPositions[s].lng + fpPositions[s + 1].lng) / 2);
          const d = e.latlng.distanceTo(mid);
          if (d < bestDist) { bestDist = d; bestInsertIdx = fpWpIndices[s + 1] ?? wps.length; }
        }
        const updated = [...wps];
        updated.splice(bestInsertIdx, 0, newWaypointAt(e.latlng));
        arduReplaceWps(updated);
        arduSelectWpSingle(bestInsertIdx);
      };

      // A take-off end is an estimate, except a PX4 plane's: there the path starts at the start reference.
      const looseEnd = (k: number) => cmdIsTakeoff(wps[k]?.command) && !isClimbOutTakeoff(k, ctx);
      for (let s = 0; s < fpPositions.length - 1; s++) {
        const loose = looseEnd(fpWpIndices[s]) || looseEnd(fpWpIndices[s + 1]);
        const leg = L.polyline([fpPositions[s], fpPositions[s + 1]], {
          color: MISSION_PATH_COLOR, weight: editing ? 6 : 3, opacity: 0.7,
          ...(loose ? { dashArray: '8 6' } : {}),
        }).addTo(missionGroup);
        if (editing && !locked) leg.on('click', insertOnPath);
        const ends: [boolean, boolean] = [anchored(fpWpIndices[s]), anchored(fpWpIndices[s + 1])];
        if (ends[0] || ends[1]) anchorBound.lines.push({ line: leg, ends });
      }
    }
    anchorBound.fp = fpPositions;
    markNoTerrain();
    // Planned start → first location (orange dashed, as on INAV).
    if (currentStartMarker && fpPositions.length > 0) {
      L.polyline([[currentStartMarker.lat, currentStartMarker.lon], fpPositions[0]], { color: '#f39c12', weight: 2, opacity: 0.7, dashArray: '6 5' })
        .addTo(missionGroup);
    }

    // Editor popup for the selected group, anchored on its primary waypoint; in view mode only after the
    // panel's pencil.
    const popupOn = editing || (selIdx >= 0 && $arduTempEditWp === selIdx);
    const anchorLatLng = popupOn && selGroup?.anchor ? wpDisplayLatLng(selGroup.anchorIdx, wps, ctx) : null;
    if (popupOn && !locked && selGroup?.anchor && anchorLatLng) {
      const g = selGroup;
      anchorBound.popup = anchored(g.anchorIdx);
      renderEditorPopup(
        map, popupState, g.anchorIdx, anchorLatLng,
        buildGroupEditorHtml(g, groups.indexOf(g), firstMovableGroup(groups), groups.length, vehicle),
        (popup) => attachGroupEditorEvents(popup, g),
        {
          // Leaflet's autoPan only fits the popup into the map container, which spans the full
          // window under the panels — the WP ends up behind the mission panel. Off, like the INAV
          // layer, and centred in the visible area ourselves on popup creation only.
          popupOptions: { maxWidth: 310, minWidth: 230, autoPan: false },
          onCreate: (_popup, ll) => {
            map.panBy(map.latLngToContainerPoint(ll).subtract(editorMarkerTarget(map)), { animate: true });
          },
        },
      );
    } else {
      closeEditorPopup(map, popupState);
    }
  }

  function newWaypointAt(latlng: L.LatLng): ArduWaypoint {
    return {
      command: MAV_CMD_NAV_WAYPOINT, frame: MAV_FRAME_GLOBAL_RELATIVE_ALT,
      param1: 0, param2: 0, param3: 0, param4: 0,
      lat: Math.round(latlng.lat * 1e7), lon: Math.round(wrapLng(latlng.lng) * 1e7),
      alt: get(settings).defaultWpAltitudeM, autocontinue: true,
    };
  }

  /** The marker of item `idx`, or of the waypoint a modifier belongs to. */
  function markerForIdx(idx: number): L.Marker | undefined {
    for (let i = idx; i >= 0; i--) if (markersByIdx.has(i)) return markersByIdx.get(i);
    return undefined;
  }

  // Multi-selection in edit mode: the batch editor sits at the item picked last. Closed by hand, it stays
  // shut until the selection changes.
  let batchSelKey = '';
  let batchIdx = -1;
  function placeBatchPopup() {
    const r = batchEditOpen('ardu') && markerForIdx(batchIdx)?.getElement()?.getBoundingClientRect();
    if (r) openBatchEdit('ardu', { left: r.left, right: r.right, top: r.top });
  }
  function syncBatchPopup() {
    const listPick = arduWpListPick.pending;
    arduWpListPick.pending = false;
    const sel = [...currentSelSet];
    // The 2D map stays mounted but hidden under the 3D view, which has no batch edit.
    const hidden = getComputedStyle(map.getContainer()).visibility === 'hidden';
    if (!currentEditing || hidden || missionHidden() || editLocked() || sel.length < 2) {
      batchSelKey = '';
      closeBatchEdit('ardu');
      return;
    }
    const key = sel.join(',');
    if (key === batchSelKey) { placeBatchPopup(); return; }
    batchSelKey = key;
    batchIdx = sel[sel.length - 1];
    const marker = markerForIdx(batchIdx);
    if (!marker) return;
    if (listPick) map.panBy(map.latLngToContainerPoint(marker.getLatLng()).subtract(editorMarkerTarget(map)), { animate: true });
    const r = marker.getElement()?.getBoundingClientRect();
    if (r) openBatchEdit('ardu', { left: r.left, right: r.right, top: r.top });
  }

  function onMapClick(e: L.LeafletMouseEvent) {
    if (missionHidden()) return;
    if (!currentEditing) {
      // Outside edit mode a tap on empty map deselects the current waypoint.
      if (currentSelIdx >= 0 || currentSelSet.size > 0) arduClearWpSelection();
      return;
    }
    if (editLocked()) return;
    // A tap on empty map with an active selection clears it (instead of adding a WP) — mirrors INAV.
    if (currentSelSet.size > 0) { arduClearWpSelection(); return; }
    arduAddWp(newWaypointAt(e.latlng));
    requestMapAccess();
  }

  // svelte-ignore state_referenced_locally
  map.on('click', onMapClick);
  // svelte-ignore state_referenced_locally
  map.on('move zoomend', placeBatchPopup);

  $effect(() => {
    void activeSurveyPattern.isActive; void $transferRunning; // re-render when the edit lock flips
    void currentSelSet; // re-render when the multi-selection changes (red icons follow set membership)
    // Read here, not only inside `render`: a deferred run reads nothing, and the effect would lose them.
    void currentWps; void currentSelIdx; void currentEditing; void currentVehicle; void firmware; void $arduTempEditWp; void $fcLoiterRadius;
    void currentSystem; void anchorKind; void currentFallback; void currentStartMarker; void currentClimbOut;
    void currentShowMission; void currentReplayActive; void units;
    const render = () => { renderMission(currentWps, currentSelIdx, currentEditing, untrack(() => currentHome), currentVehicle, currentActiveWp, currentAnchor); syncBatchPopup(); };
    if (!deferWhileStepping(popupState, render)) render();
  });

  onDestroy(() => {
    unsubMission(); unsubSelIdx(); unsubSelSet(); unsubEditMode(); unsubHome(); unsubVehicle(); unsubActiveWp(); unsubNoTerrain(); unsubSystem(); unsubAnchor(); unsubFallback(); unsubLaunch(); unsubClimbOut(); unsubShowMission(); unsubReplayActive();
    if (launchMarker) map.removeLayer(launchMarker);
    map.off('click', onMapClick);
    map.off('move zoomend', placeBatchPopup);
    closeEditorPopup(map, popupState);
    missionGroup.clearLayers();
    map.removeLayer(missionGroup);
  });
</script>

<style>
  /* Permanent edit-mode reference labels (same look as the INAV layer; only one mission layer is
     mounted at a time, so the duplicate :global rule never conflicts). */
  :global(.wp-param-label-wrapper) { background: none !important; border: none !important; overflow: visible !important; width: auto !important; height: auto !important; }
  :global(.wp-param-label) { background: rgba(30,30,30,0.88); color: #ccc; padding: 3px 8px; border-radius: 4px; font-size: 12px; line-height: 1.4; white-space: nowrap; border: 1px solid rgba(55,168,219,0.35); pointer-events: none; transform: scale(var(--ui-scale, 1)); transform-origin: top left; }

  /* New popup-framework classes (the base wpe-* classes are global in InavMissionLayer). */
  /* ArduPilot param labels (Acceptance / Pass Radius / …) are longer than INAV's — give them a wider,
     no-wrap label column so they stay on one line and the value controls line up. Scoped to the Ardu
     popup so INAV's narrower layout is untouched. */
  :global(.wp-editor-popup-ardu .wpe-row label) { width: 78px; white-space: nowrap; }
  :global(.wpe-applies) { color: #888; font-size: 10px; font-weight: 400; margin-left: 4px; }
  :global(.wpe-canonical) { color: #7a7a7a; font-size: 10px; font-weight: 400; font-family: 'Consolas', monospace; }
  :global(.wpe-canonical-line) { margin: 1px 0 4px; padding-left: 2px; }
  :global(.wpe-info) { color: #37a8db; font-size: 10px; cursor: help; opacity: 0.8; }
  :global(.wpe-adv-toggle) { display: block; width: 100%; text-align: left; background: none; border: none; border-top: 1px dashed #555; margin-top: 4px; padding: 4px 0 2px; color: #37a8db; font-size: 11px; cursor: pointer; }
  :global(.wpe-adv-toggle:hover) { color: #5cc0ec; }
  :global(.wpe-adv-body) { margin-top: 2px; }
  /* Jump repeat-count badge (↺N) pinned near the source waypoint — purple to match the jump line. */
  :global(.mission-jump-badge) {
    display: flex; align-items: center; justify-content: center;
    background: #8e44ad; color: #fff;
    font-size: 11px; font-weight: 700; line-height: 1;
    border: 1px solid rgba(255, 255, 255, 0.85); border-radius: 9px;
    box-shadow: 0 1px 3px rgba(0, 0, 0, 0.45);
    white-space: nowrap;
  }
</style>
