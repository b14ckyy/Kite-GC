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
  import { onDestroy } from 'svelte';
  import L from 'leaflet';
  import { get } from 'svelte/store';
  import { parseDegreesField } from '$lib/helpers/coordinateParse';
  import { wrapLng, segmentDistanceDeg } from '$lib/utils/geo';
  import { requestMapAccess } from '$lib/stores/panelYield';
  import { focusWaypointOnMap } from '$lib/stores/mapCamera';
  import { t } from 'svelte-i18n';
  import {
    arduMission, arduSelectedWpIndex, arduSelectedWpIndices, arduEditMode, arduVehicleClass,
    arduSelectWpSingle, arduToggleWpSelection, arduClearWpSelection,
    arduUpdateWp, arduRemoveWp, arduAddWp, arduRecordUndo, arduTranslateWps,
    groupArduMission, groupEndIndex, type ArduGroup,
    MAV_CMD_NAV_WAYPOINT,
    MAV_FRAME_GLOBAL, MAV_FRAME_GLOBAL_RELATIVE_ALT, MAV_FRAME_GLOBAL_TERRAIN_ALT,
    type ArduWaypoint, type MavFrame, arduTempEditWp, arduWpListPick,
  } from '$lib/stores/missionArdupilot';
  import { arduBatchEdit, openArduBatchEdit, closeArduBatchEdit } from '$lib/stores/arduBatchEdit';
  import { activeSurveyPattern } from '$lib/stores/surveyPattern.svelte';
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
  import { connection } from '$lib/stores/connection';
  import { arduWpDetailLines, arduAltShort } from '$lib/helpers/missionWpDetails';
  import {
    newPopupState, renderEditorPopup, closeEditorPopup, deferWhileStepping,
    numInputHtml, enumSelectHtml, paramRow, canonicalLabel, actionsHtml, modifierSection,
    addModifierSelect, disablePopupPropagation, editorMarkerTarget,
  } from '$lib/helpers/missionEditorPopup.svelte';
  import { iconForArduWp } from '$lib/helpers/missionIconsArdupilot';
  import { MISSION_PATH_COLOR } from '$lib/helpers/missionIconPrimitives';
  import { settings } from '$lib/stores/settings';
  import { homePosition, type HomePosition } from '$lib/stores/home';
  import { activeWpNumber } from '$lib/stores/navStatus';
  import { convertArduAltM, isTerrainFrame } from '$lib/helpers/altConvert';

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
  let connected      = $state<boolean>(get(connection).status === 'connected');

  const unsubMission  = arduMission.subscribe(wps => { currentWps = wps; });
  const unsubSelIdx   = arduSelectedWpIndex.subscribe(i => { currentSelIdx = i; });
  const unsubSelSet   = arduSelectedWpIndices.subscribe(s => { currentSelSet = s; });
  const unsubEditMode = arduEditMode.subscribe(e => { currentEditing = e; });
  const unsubHome     = homePosition.subscribe(h => { currentHome = h; });
  const unsubVehicle  = arduVehicleClass.subscribe(v => { currentVehicle = v; });
  const unsubSystem   = autopilotSystem.subscribe(s => { currentSystem = s; });
  const unsubConn     = connection.subscribe(c => { connected = c.status === 'connected'; });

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
  // Shared editor-popup lifecycle (content-signature redraw guard lives in the framework module).
  const popupState = newPopupState();
  // Which "Advanced" param sections are expanded, keyed per section ('primary' / 'mod-<idx>'). Persisted
  // here (not just in the DOM) so a value edit — which rebuilds the popup HTML — keeps them open.
  const expandedAdv = new Set<string>();

  /** Speed is no per-WP field in ArduPilot (DO_CHANGE_SPEED), so the edit-mode label leads with altitude. */
  function arduParamLabelHtml(wp: ArduWaypoint, vehicle: VehicleClass): string {
    const lines = [`${arduAltShort(wp.alt, units)} ${frameLabel(wp.frame)}`];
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

  function frameLabel(frame: MavFrame): string {
    if (frame === MAV_FRAME_GLOBAL) return 'AMSL';
    if (frame === MAV_FRAME_GLOBAL_TERRAIN_ALT) return 'TRN';
    return 'REL';
  }

  function nextFrame(frame: MavFrame): MavFrame {
    if (frame === MAV_FRAME_GLOBAL_RELATIVE_ALT) return MAV_FRAME_GLOBAL;
    // PX4 refuses the terrain frame on upload.
    if (frame === MAV_FRAME_GLOBAL) return firmware === 'px4' ? MAV_FRAME_GLOBAL_RELATIVE_ALT : MAV_FRAME_GLOBAL_TERRAIN_ALT;
    return MAV_FRAME_GLOBAL_RELATIVE_ALT;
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

  function buildGroupEditorHtml(group: ArduGroup, total: number, vehicle: VehicleClass): string {
    const wp = group.anchor!;
    const idx = group.anchorIdx;
    const def = cmdDef(wp.command);
    const displayNum = idx + 1;

    let html = `<div class="wp-editor-popup wp-editor-popup-ardu ctl-flight">`;
    html += `<div class="wpe-header"><span class="wpe-num">WP${displayNum}</span>${primaryCmdSelectHtml(wp.command, vehicle)}</div>`;
    html += `<div class="wpe-canonical-line"><span class="wpe-canonical">${cmdRawName(wp.command)}</span></div>`;

    if (def?.specifiesCoordinate) {
      html += `<div class="wpe-row"><label>${$t('missionLayer.alt')}</label>`
        + numInputHtml('data-field="alt"', displayKind(wp.alt, 'altitude', units, 0), { step: 1, min: 0, decimals: 0, unit: convertAltitude(0, units.altitudeUnit).unit })
        + `<button data-field="frameToggle" class="wpe-toggle">${frameLabel(wp.frame)}</button></div>`;
      // Takeoff coords are hidden only for a connected coordinate-less "take off in place" (it uses the
      // FC home); shown when the takeoff has a real coordinate (PX4 / fixed-wing) or while planning
      // offline, so the operator can place it precisely (drag on the map or type here).
      if (!def.isTakeoff || wp.lat !== 0 || wp.lon !== 0 || !connected) {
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
      disableUp: idx <= 0, disableDown: idx >= total - 1,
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
    const groups = groupArduMission(get(arduMission));
    const gi = groups.findIndex(g => g.anchorIdx === group.anchorIdx);
    const target = gi + dir;
    if (gi < 0 || target < 0 || target >= groups.length) return;
    const order = [...groups];
    const [moved] = order.splice(gi, 1);
    order.splice(target, 0, moved);
    const flat: ArduWaypoint[] = [];
    let newAnchor = -1;
    for (const g of order) {
      if (g === moved) newAnchor = flat.length;
      if (g.anchor) flat.push(g.anchor);
      for (const m of g.modifiers) flat.push(m.wp);
    }
    arduMission.set(flat);
    reselect(newAnchor);
  }

  /** Re-point the editor after a structural edit; a view-mode edit follows it. */
  function reselect(i: number, edit: () => void = () => {}) {
    const temp = get(arduTempEditWp) !== null;
    edit();
    arduSelectedWpIndex.set(i);
    if (temp) arduTempEditWp.set(i);
  }

  function attachGroupEditorEvents(popup: L.Popup, group: ArduGroup) {
    const el = popup.getElement();
    if (!el) return;
    const idx = group.anchorIdx;
    const wp = () => get(arduMission)[idx];

    (el.querySelector('select[data-field="cmdType"]') as HTMLSelectElement | null)?.addEventListener('change', (e) => {
      const newCmd = Number((e.target as HTMLSelectElement).value);
      const cur = wp(); if (!cur) return;
      arduUpdateWp(idx, { ...cur, command: newCmd, ...cmdDefaultParams(newCmd, firmware, currentVehicle) });
    });

    (el.querySelector('input[data-field="alt"]') as HTMLInputElement | null)?.addEventListener('change', (e) => {
      const cur = wp(); if (!cur) return;
      arduUpdateWp(idx, { ...cur, alt: fromDisplayKind(Number((e.target as HTMLInputElement).value), 'altitude', units) });
    });

    // Keeps the height; without a needed ground elevation the number stays, except out of the terrain frame:
    // that item keeps its frame (its number would become a height above home).
    (el.querySelector('button[data-field="frameToggle"]') as HTMLButtonElement | null)?.addEventListener('click', async () => {
      const wps = get(arduMission);
      const cur = wps[idx]; if (!cur) return;
      const frame = nextFrame(cur.frame);
      const alt = await convertArduAltM(wps, idx, frame);
      if (alt == null && isTerrainFrame(cur.frame)) return;
      // Changed while the elevations were read: the converted number is stale.
      if (get(arduMission)[idx] !== cur) return;
      arduUpdateWp(idx, { ...cur, frame, alt: alt ?? cur.alt });
    });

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
      arduMission.set(updated);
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
      // Remove the waypoint and its attached modifiers (back-to-front to keep indices valid).
      const idxs = [group.anchorIdx, ...group.modifiers.map(m => m.idx)].sort((a, b) => b - a);
      for (const i of idxs) arduRemoveWp(i);
      arduSelectedWpIndex.set(-1);
    });

    disablePopupPropagation(el);
  }

  // ── Takeoff position resolution (no real coords → anchor on home/centroid) ──

  function resolveTakeoffLatLng(wps: ArduWaypoint[], home: HomePosition): L.LatLng | null {
    if (home.set) return L.latLng(home.lat, home.lon);
    let sumLat = 0, sumLon = 0, n = 0;
    for (const w of wps) {
      if (cmdIsTakeoff(w.command) || !cmdHasLocation(w.command)) continue;
      if (w.lat === 0 && w.lon === 0) continue;
      sumLat += w.lat / 1e7; sumLon += w.lon / 1e7; n++;
    }
    return n > 0 ? L.latLng(sumLat / n, sumLon / n) : null;
  }

  function wpDisplayLatLng(wp: ArduWaypoint, wps: ArduWaypoint[], home: HomePosition): L.LatLng | null {
    if (cmdIsTakeoff(wp.command)) {
      // A takeoff that carries a real coordinate (PX4 / fixed-wing climb-out target — like QGC) is shown
      // at that coordinate, connected or not. Only a coordinate-less "take off in place" (Copter, 0/0)
      // has no position of its own, so it anchors to the FC home (or, offline, the mission centroid) so
      // it still appears on the map.
      if (wp.lat !== 0 || wp.lon !== 0) return L.latLng(wp.lat / 1e7, wp.lon / 1e7);
      return resolveTakeoffLatLng(wps, home);
    }
    return L.latLng(wp.lat / 1e7, wp.lon / 1e7);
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

  function renderMission(wps: ArduWaypoint[], selIdx: number, editing: boolean, home: HomePosition, vehicle: VehicleClass, activeWp: number, conn: boolean) {
    const groups = groupArduMission(wps);
    const selGroup = groups.find(g => g.anchorIdx === selIdx || g.modifiers.some(m => m.idx === selIdx)) ?? null;

    missionGroup.clearLayers(); // markers/lines only — the editor popup is a separate map layer
    markersByIdx.clear();
    if (wps.length === 0) { closeEditorPopup(map, popupState); return; }
    // While the survey pattern generator is open the existing mission stays VISIBLE (so the operator
    // can plan where the pattern attaches) but its waypoints go non-interactive — no drag / popup /
    // path-insert / map-add. (See the gates below + onMapClick.)
    const patternActive = activeSurveyPattern.isActive;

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
        const latLng = wpDisplayLatLng(wp, wps, home);
        if (!latLng) continue;

        if (hasLoc) { fpPositions.push(latLng); fpWpIndices.push(i); }

        // A takeoff is draggable when it has its own coordinate (PX4 / fixed-wing) or while planning
        // offline; a connected coordinate-less "take off in place" is anchored to home and locked.
        // Non-interactive while the pattern generator is open.
        const draggable = editing && !patternActive && (!isTakeoff || wp.lat !== 0 || wp.lon !== 0 || !conn);
        const inSel = currentSelSet.has(i); // any selected → red icon (matches the INAV layer)
        const marker = L.marker(latLng, {
          icon: iconForArduWp(wp, displayNum, inSel, activeWp > 0 && displayNum === activeWp),
          draggable,
          title: `WP${displayNum}: ${cmdName(wp.command)}`,
        }).addTo(missionGroup);
        markersByIdx.set(i, marker);

        // Edit mode: a plain tap toggles the WP in/out of the selection (touch-friendly multi-select,
        // no modifier key) — mirrors the INAV layer. View mode: tap selects / re-tap deselects.
        marker.on('click', () => {
          if (editing) arduToggleWpSelection(i);
          else if (currentSelIdx === i) arduClearWpSelection();
          else { arduSelectWpSingle(i); focusWaypointOnMap(latLng.lat, latLng.lng, 'marker'); }
        });
        if (draggable) {
          // Group drag: when the dragged marker is part of a multi-selection, every other selected
          // marker follows live (same offset) and the store commit moves them all in ONE undo step —
          // Ctrl+A then drag = move the whole mission.
          let groupStart: Map<number, L.LatLng> | null = null;
          let selfStart: L.LatLng | null = null;
          marker.on('dragstart', () => {
            const sel = get(arduSelectedWpIndices);
            if (sel.has(i) && sel.size > 1) {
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
            const pos = marker.getLatLng();
            if (groupStart && selfStart) {
              const dLat = Math.round((pos.lat - selfStart.lat) * 1e7);
              const dLon = Math.round((pos.lng - selfStart.lng) * 1e7);
              arduTranslateWps(new Set(get(arduSelectedWpIndices)), dLat, dLon);
              groupStart = null;
              selfStart = null;
              return;
            }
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
          L.circle(latLng, {
            radius: Math.abs(loiterRadius),
            color: '#f39c12', weight: 1.5, fill: false, opacity: 0.5, dashArray: '4 4',
          }).addTo(missionGroup);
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
          createParamLabel(latLng, arduParamLabelHtml(wp, vehicle)).addTo(missionGroup);
        }
      }

      // Jump connector line — DO_JUMP (→ absolute item) and DO_JUMP_TAG (→ matching Jump Tag). Both
      // draw from the jump's preceding waypoint to the first location at/after the resolved target.
      if ((wp.command === CMD.DO_JUMP || wp.command === CMD.DO_JUMP_TAG) && wp.param1 > 0) {
        const targetIdx = jumpTargetIdx(wps, wp);
        const targetLocIdx = targetIdx >= 0 ? findNextLocationIdx(wps, targetIdx) : -1;
        const prevLocIdx = findPrevLocationIdx(wps, i);
        const sourceWp = prevLocIdx >= 0 ? wps[prevLocIdx] : null;
        const targetWp = targetLocIdx >= 0 ? wps[targetLocIdx] : null;
        const src = sourceWp ? wpDisplayLatLng(sourceWp, wps, home) : null;
        const dst = targetWp ? wpDisplayLatLng(targetWp, wps, home) : null;
        if (src && dst) {
          const repeat = wp.param2 < 0 ? '∞' : wp.param2;
          const label = wp.command === CMD.DO_JUMP
            ? `Jump → WP${wp.param1} ×${repeat}`
            : `Jump → Tag ${wp.param1} ×${repeat}`;
          L.polyline([src, dst], { color: '#8e44ad', weight: 3, dashArray: '8 4', opacity: 0.8 })
            .addTo(missionGroup)
            .bindTooltip(label, { sticky: true });
          // Repeat-count badge on the source waypoint marker — ArduPilot otherwise shows no count.
          // Stacked upward when a waypoint has several jumps so the pills don't overlap.
          const stack = jumpBadgesBySource.get(prevLocIdx) ?? 0;
          L.marker(src, {
            icon: L.divIcon({
              className: 'mission-jump-badge',
              html: `↺${repeat}`,
              iconSize: [34, 18],
              iconAnchor: [-4, 64 + stack * 20],
            }),
            interactive: false,
            zIndexOffset: 1000,
          }).addTo(missionGroup);
          jumpBadgesBySource.set(prevLocIdx, stack + 1);
        }
      }
    }

    // Flight path (location commands only), takeoff-adjacent leg dashed.
    if (fpPositions.length > 1) {
      const insertOnPath = (e: L.LeafletMouseEvent) => {
        L.DomEvent.stopPropagation(e);
        let bestInsertIdx = wps.length;
        let bestDist = Infinity;
        for (let s = 0; s < fpPositions.length - 1; s++) {
          // To the leg, not its midpoint: a click near the end of a long leg belongs to it, not to a short neighbour.
          const d = segmentDistanceDeg(e.latlng, fpPositions[s], fpPositions[s + 1]);
          if (d < bestDist) { bestDist = d; bestInsertIdx = fpWpIndices[s + 1] ?? wps.length; }
        }
        const updated = [...wps];
        updated.splice(bestInsertIdx, 0, newWaypointAt(e.latlng));
        arduRecordUndo();
        arduMission.set(updated);
        arduSelectWpSingle(bestInsertIdx);
      };

      for (let s = 0; s < fpPositions.length - 1; s++) {
        const loose = cmdIsTakeoff(wps[fpWpIndices[s]]?.command) || cmdIsTakeoff(wps[fpWpIndices[s + 1]]?.command);
        const leg = L.polyline([fpPositions[s], fpPositions[s + 1]], {
          color: MISSION_PATH_COLOR, weight: editing ? 6 : 3, opacity: 0.7,
          ...(loose ? { dashArray: '8 6' } : {}),
        }).addTo(missionGroup);
        if (editing && !patternActive) leg.on('click', insertOnPath);
      }
    }

    // Editor popup for the selected group, anchored on its primary waypoint; in view mode only after the
    // panel's pencil.
    const popupOn = editing || (selIdx >= 0 && $arduTempEditWp === selIdx);
    const anchorLatLng = popupOn && selGroup?.anchor ? wpDisplayLatLng(selGroup.anchor, wps, home) : null;
    if (popupOn && !patternActive && selGroup?.anchor && anchorLatLng) {
      const g = selGroup;
      renderEditorPopup(
        map, popupState, g.anchorIdx, anchorLatLng,
        buildGroupEditorHtml(g, wps.length, vehicle),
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
    const r = get(arduBatchEdit) && markerForIdx(batchIdx)?.getElement()?.getBoundingClientRect();
    if (r) openArduBatchEdit({ left: r.left, right: r.right, top: r.top });
  }
  function syncBatchPopup() {
    const listPick = arduWpListPick.pending;
    arduWpListPick.pending = false;
    const sel = [...currentSelSet];
    // The 2D map stays mounted but hidden under the 3D view, which has no batch edit.
    const hidden = getComputedStyle(map.getContainer()).visibility === 'hidden';
    if (!currentEditing || hidden || activeSurveyPattern.isActive || sel.length < 2) {
      batchSelKey = '';
      if (get(arduBatchEdit)) closeArduBatchEdit();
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
    if (r) openArduBatchEdit({ left: r.left, right: r.right, top: r.top });
  }

  function onMapClick(e: L.LeafletMouseEvent) {
    if (!currentEditing) {
      // Outside edit mode a tap on empty map deselects the current waypoint.
      if (currentSelIdx >= 0 || currentSelSet.size > 0) arduClearWpSelection();
      return;
    }
    if (activeSurveyPattern.isActive) return; // the pattern generator owns the map while open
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
    void activeSurveyPattern.isActive; // re-render (clear / restore) when entering or leaving pattern mode
    void currentSelSet; // re-render when the multi-selection changes (red icons follow set membership)
    // Read here, not only inside `render`: a deferred run reads nothing, and the effect would lose them.
    void currentWps; void currentSelIdx; void currentEditing; void currentHome; void currentVehicle; void firmware; void connected; void $arduTempEditWp; void $fcLoiterRadius; void units;
    const render = () => { renderMission(currentWps, currentSelIdx, currentEditing, currentHome, currentVehicle, currentActiveWp, connected); syncBatchPopup(); };
    if (!deferWhileStepping(popupState, render)) render();
  });

  onDestroy(() => {
    unsubMission(); unsubSelIdx(); unsubSelSet(); unsubEditMode(); unsubHome(); unsubVehicle(); unsubActiveWp(); unsubSystem(); unsubConn();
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
