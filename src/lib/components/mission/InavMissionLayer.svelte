<!--
  SPDX-License-Identifier: GPL-3.0-or-later
  Copyright (C) 2026 Marc Hoffmann (b14ckyy)
-->

<!-- InavMissionLayer — INAV mission waypoints on the Leaflet map. -->
<script lang="ts">
  import { onDestroy } from 'svelte';
  import L from 'leaflet';
  import {
    mission, geoWaypoints, selectedWpIndex, selectedWpIndices,
    selectWpSingle, toggleWpSelection, clearWpSelection, editMode, showMission, replayActive, launchPoint,
    missionAddWp, missionUpdateWp, missionRemoveWp, missionInsertWp,
    missionSetWaypoints, normalizeSlot, pushUndo, beginUndoGroup, endUndoGroup,
    getTotalWpCount, MAX_WAYPOINTS_TOTAL,
    ALT_MODE_REL, ALT_MODE_AMSL, ALT_MODE_AGL,
    type Waypoint, type Mission, type LaunchPoint, WpAction, hasLocation, isModifier, toDeg, fromDeg, altFromM,
    WP_ACTION_LABELS, WP_ACTION_KEYS, WP_FLAG_FBH,
    tempEditWp, missionCount, activeMissionIndex, moveWaypointToMission, wpListPick,
  } from '$lib/stores/mission';
  import { batchEdit, openBatchEdit, closeBatchEdit } from '$lib/stores/batchEdit';
  import { homePosition, homeLocked } from '$lib/stores/home';
  import { activeSurveyPattern } from '$lib/stores/surveyPattern.svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { iconForWp, fbhDivIcon } from '$lib/helpers/missionIcons';
  import { MISSION_PATH_COLOR } from '$lib/helpers/missionIconPrimitives';
  import { isFlyByHome, jumpTargetDisplayNum, jumpTargetFromDisplayNum } from '$lib/helpers/missionGeometry';
  import { activeWpNumber } from '$lib/stores/navStatus';
  import { convertAltCm, nextAltMode, hasTerrain } from '$lib/helpers/altConvert';
  import { wrapLng, segmentDistanceDeg } from '$lib/utils/geo';
  import { requestMapAccess } from '$lib/stores/panelYield';
  import { focusWaypointOnMap } from '$lib/stores/mapCamera';
  import { aglTerrainGapsActive } from '$lib/stores/missionTerrain';
  import { jumpErrorsActive } from '$lib/stores/missionJumps';
  import { get } from 'svelte/store';
  import { parseDegreesField } from '$lib/helpers/coordinateParse';
  import { settings } from '$lib/stores/settings';
  import type { InterfaceSettings } from '$lib/stores/settings';
  import { convertAltitude, toAltitudeM, convertSpeed, toSpeedMs } from '$lib/utils/units';
  import { inavWpDetailLines } from '$lib/helpers/missionWpDetails';
  import { numInputHtml as sharedNumInputHtml, newPopupState, renderEditorPopup, closeEditorPopup, deferWhileStepping, REMOVE_ICON_HTML, editorMarkerTarget } from '$lib/helpers/missionEditorPopup.svelte';
  import { t } from 'svelte-i18n';

  const IFACE_FALLBACK: InterfaceSettings = {
    speedUnit: 'kmh', altitudeUnit: 'm', distanceUnit: 'metric', verticalSpeedUnit: 'ms', temperatureUnit: 'c',
  };
  function iface(): InterfaceSettings {
    return get(settings).interface ?? IFACE_FALLBACK;
  }
  /** Altitude (m internal) → display unit. */
  function altDisp(m: number) {
    return convertAltitude(m, iface().altitudeUnit);
  }
  /** Waypoint speed (cm/s internal) → display speed unit. */
  function spdDisp(cms: number) {
    return convertSpeed(cms / 100, iface().speedUnit);
  }

  interface Props {
    map: L.Map;
  }

  let { map }: Props = $props();

  const MAX_WAYPOINTS = MAX_WAYPOINTS_TOTAL;

  const FBH_LINE_COLOR = MISSION_PATH_COLOR;
  const FBH_RING_RADIUS_PX = 18; // encircles the 22px launch marker without overlap

  let currentMission = $state<Mission>(get(mission));
  let currentSelIdx = $state<number>(get(selectedWpIndex));
  let currentSelSet = $state<Set<number>>(get(selectedWpIndices));
  let currentEditing = $state<boolean>(get(editMode));
  let currentShowMission = $state<boolean>(get(showMission));
  let currentReplayActive = $state<boolean>(get(replayActive));

  // ── Launch / home reference marker (planning-time, for REL↔AGL + clearance) ──
  // Declared before the store subscriptions below, which fire immediately on
  // subscribe and call renderLaunchMarker() (avoids a temporal-dead-zone crash).
  let launchMarker: L.Marker | undefined;
  let currentLaunch = $state<LaunchPoint | null>(get(launchPoint));

  const unsubMission = mission.subscribe(m => { currentMission = m; });
  const unsubSelIdx = selectedWpIndex.subscribe(i => { currentSelIdx = i; });
  const unsubSelSet = selectedWpIndices.subscribe(s => { currentSelSet = s; });
  const unsubEditMode = editMode.subscribe(e => {
    currentEditing = e;
    if (e) autoPlaceLaunch();
    renderLaunchMarker();
  });
  const unsubShowMission = showMission.subscribe(v => { currentShowMission = v; });
  const unsubReplayActive = replayActive.subscribe(v => { currentReplayActive = v; });

  /** Auto-place the launch point when none is set: FC home → first geo-WP → map center. */
  function autoPlaceLaunch() {
    if (get(launchPoint)) return;
    const home = get(homePosition);
    if (home.set && (home.lat !== 0 || home.lon !== 0)) {
      launchPoint.set({ lat: home.lat, lng: home.lon });
      return;
    }
    const geo = get(geoWaypoints);
    if (geo.length > 0) {
      launchPoint.set({ lat: toDeg(geo[0].lat), lng: toDeg(geo[0].lon) });
      return;
    }
    const c = map.getCenter();
    launchPoint.set({ lat: c.lat, lng: wrapLng(c.lng) });
  }

  /** Draggable orange "L" launch / home reference marker. Hidden when an authoritative FC home is
   *  present — then the locked green "H" home marker (Map.svelte) represents the same point instead. */
  function renderLaunchMarker() {
    const lp = get(launchPoint);
    if (!lp || get(homeLocked)) {
      if (launchMarker) { try { map.removeLayer(launchMarker); } catch {} launchMarker = undefined; }
      return;
    }
    if (!launchMarker) {
      launchMarker = L.marker([lp.lat, lp.lng], {
        draggable: true,
        zIndexOffset: 500,
        icon: L.divIcon({
          className: 'launch-marker',
          html: '<div style="background:#f39c12;width:18px;height:18px;border-radius:50% 50% 50% 0;transform:rotate(-45deg);border:2px solid white;box-shadow:0 0 4px rgba(0,0,0,0.6);display:flex;align-items:center;justify-content:center;"><span style="transform:rotate(45deg);color:#fff;font-size:11px;font-weight:bold;line-height:1;">L</span></div>',
          iconSize: [22, 22], iconAnchor: [11, 22],
        }),
      }).addTo(map);
      launchMarker.bindTooltip('Launch / home reference', { direction: 'top', offset: [0, -20] });
      launchMarker.on('dragend', () => {
        const p = launchMarker!.getLatLng();
        launchPoint.set({ lat: p.lat, lng: wrapLng(p.lng) });
      });
    } else {
      launchMarker.setLatLng([lp.lat, lp.lng]);
    }
  }

  const unsubLaunch = launchPoint.subscribe(lp => { currentLaunch = lp; renderLaunchMarker(); });
  // Re-render the launch marker when home (un)locks: locked → hide "L" (green "H" takes over).
  const unsubHomeLocked = homeLocked.subscribe(() => renderLaunchMarker());

  // The active target waypoint (live or replay) pulses through the `mission-wp-active` class on its
  // icon. Not reactive state: the class is toggled in place — a re-render for it would take every
  // marker off the map for a frame.
  let currentActiveWp = get(activeWpNumber);
  /** A fly-by-home waypoint is keyed by its house marker. */
  const markersByWpNumber = new Map<number, L.Marker[]>();
  function markActiveWp() {
    for (const [number, markers] of markersByWpNumber) {
      for (const marker of markers) {
        marker.getElement()?.classList.toggle('mission-wp-active', currentActiveWp > 0 && number === currentActiveWp);
      }
    }
  }
  const unsubActiveWp = activeWpNumber.subscribe(v => { currentActiveWp = v; markActiveWp(); });

  // AGL waypoints without terrain data get a ring, toggled in place like the active waypoint.
  let noTerrainWps = get(aglTerrainGapsActive);
  function markNoTerrain() {
    for (const [number, markers] of markersByWpNumber) {
      for (const marker of markers) marker.getElement()?.classList.toggle('mission-wp-noterrain', noTerrainWps.has(number));
    }
  }
  const unsubNoTerrain = aglTerrainGapsActive.subscribe(v => { noTerrainWps = v; markNoTerrain(); });

  // The waypoint a jump without a valid target hangs on gets a ring too.
  let jumpErrorWps = new Set<number>();
  function markJumpErrors() {
    for (const [number, markers] of markersByWpNumber) {
      for (const marker of markers) marker.getElement()?.classList.toggle('mission-wp-jumperror', jumpErrorWps.has(number));
    }
  }
  const unsubJumpErrors = jumpErrorsActive.subscribe(v => {
    jumpErrorWps = new Set([...v.values()].map((e) => e.markerNumber));
    markJumpErrors();
  });

  /** The toggle says why AGL is missing from its cycle, or why an AGL altitude without ground stays AGL. */
  function flagAltToggle(btn: HTMLButtonElement | null, w: Waypoint) {
    if (!btn) return;
    void hasTerrain(w).then((ok) => {
      if (ok) return;
      // Without a position (a closing fly-by-home) the ground is home's: AGL leaves as REL with its number.
      const agl = (w.alt_mode ?? 0) === ALT_MODE_AGL && (w.lat !== 0 || w.lon !== 0);
      btn.title = $t(agl ? 'missionLayer.aglLocked' : 'missionLayer.aglNoTerrain');
      if (agl) btn.classList.add('wpe-toggle-warn');
    });
  }

  /** The cycle step of one waypoint; null: an AGL altitude without ground data keeps its reference. */
  async function altModeStep(w: Waypoint): Promise<{ alt_mode: number; altitude: number } | null> {
    const cur = w.alt_mode ?? ((w.p3 & 1) ? 1 : 0);
    const next = await nextAltMode(w, cur);
    const conv = await convertAltCm(w, cur, next);
    if (conv == null && cur === ALT_MODE_AGL && (w.lat !== 0 || w.lon !== 0)) {
      // The ground at the start is missing, not the waypoint's: AMSL needs only the latter.
      const amsl = await convertAltCm(w, cur, ALT_MODE_AMSL);
      return amsl == null ? null : { alt_mode: ALT_MODE_AMSL, altitude: amsl };
    }
    // Between REL and AMSL the number is kept without a ground reference: the operator sets the value.
    return { alt_mode: next, altitude: conv ?? w.altitude };
  }

  // svelte-ignore state_referenced_locally
  const missionGroup = L.layerGroup().addTo(map);
  let wpMarkers: L.Marker[] = [];
  let flightPath: L.Polyline | undefined;
  let modifierLines: L.Polyline[] = [];
  let paramLabels: L.Marker[] = [];
  /** The WP editor popup — lifecycle, redraw guard and mounted steppers live in the shared helper. */
  const popupState = newPopupState();
  // Content signature for the redraw guard: only rewrite the popup DOM when the rendered HTML changes,
  // so unrelated map redraws don't tear down an open dropdown (shared concept with missionEditorPopup).

  function buildDisplayNumbers(waypoints: Waypoint[]): Map<number, number> {
    const nums = new Map<number, number>();
    let dn = 1;
    for (let i = 0; i < waypoints.length; i++) {
      if (!isModifier(waypoints[i].action)) nums.set(i, dn++);
    }
    return nums;
  }

  function getModifiersForWp(waypoints: Waypoint[], geoIdx: number): { wp: Waypoint; idx: number }[] {
    const mods: { wp: Waypoint; idx: number }[] = [];
    for (let j = geoIdx + 1; j < waypoints.length; j++) {
      if (isModifier(waypoints[j].action)) mods.push({ wp: waypoints[j], idx: j });
      else break;
    }
    return mods;
  }

  /** A waypoint with what belongs to it: its modifiers and its fly-by-home child. */
  function wpGroups(waypoints: Waypoint[]): Waypoint[][] {
    const groups: Waypoint[][] = [];
    for (const w of waypoints) {
      if ((isModifier(w.action) || isFlyByHome(w)) && groups.length > 0) groups[groups.length - 1].push(w);
      else groups.push([w]);
    }
    return groups;
  }

  function groupIndexOf(groups: Waypoint[][], idx: number): number {
    let start = 0;
    for (let g = 0; g < groups.length; g++) {
      if (idx < start + groups[g].length) return g;
      start += groups[g].length;
    }
    return -1;
  }

  /** An RTH ends the mission. Its group trades places with none: a waypoint moved behind it is out of reach. */
  function canMoveWp(waypoints: Waypoint[], idx: number, dir: -1 | 1): boolean {
    const groups = wpGroups(waypoints);
    const from = groupIndexOf(groups, idx);
    const to = from + dir;
    const endsMission = (g: Waypoint[]) => g.some((w) => w.action === WpAction.Rth);
    return from >= 0 && to >= 0 && to < groups.length && !endsMission(groups[from]) && !endsMission(groups[to]);
  }

  /** Move a waypoint one place, together with its group: moved alone it would leave its modifiers behind,
   *  and a modifier at the head of the list belongs to no waypoint. */
  async function moveWpGroup(idx: number, dir: -1 | 1) {
    const before = currentMission.waypoints;
    if (!canMoveWp(before, idx, dir)) return;
    const groups = wpGroups(before);
    const from = groupIndexOf(groups, idx);
    const to = from + dir;
    const [moved] = groups.splice(from, 1);
    groups.splice(to, 0, moved);
    const order = groups.flat();
    // A jump names its target by list position: it follows the waypoint it pointed at.
    const after = order.map((w) => {
      if (w.action !== WpAction.Jump) return w;
      const target = before[w.p1 - 1];
      const at = target ? order.indexOf(target) : -1;
      return at >= 0 ? { ...w, p1: at + 1 } : w;
    });
    const newIdx = groups.slice(0, to).reduce((n, g) => n + g.length, 0);
    pushUndo();
    // `mission_set` takes the list as it is: numbers and the end flag are set here.
    const temp = get(tempEditWp) !== null;
    await missionSetWaypoints(normalizeSlot(after));
    selectWpSingle(newIdx);
    if (temp) tempEditWp.set(newIdx); // a view-mode edit follows its waypoint
  }

  function isFlightPathWp(action: WpAction): boolean {
    return hasLocation(action) && action !== WpAction.SetPoi;
  }

  function findMissionEndIndex(waypoints: Waypoint[]): number {
    for (let i = 0; i < waypoints.length; i++) {
      if (waypoints[i].action === WpAction.Land || waypoints[i].action === WpAction.Rth) return i;
    }
    return -1;
  }

  /** Altitude reference label REL/AMSL/AGL from a waypoint's alt_mode (falls back to p3 bit0). */
  function altLabel(wp: Waypoint): string {
    const m = wp.alt_mode ?? ((wp.p3 & 1) ? 1 : 0);
    return m === 2 ? 'AGL' : m === 1 ? $t('missionLayer.amsl') : $t('missionLayer.rel');
  }

  function paramLabelHtml(wp: Waypoint, modifiers: { wp: Waypoint; idx: number }[]): string {
    const a = altDisp(wp.altitude / 100);
    const altType = altLabel(wp);
    let lines = [`${Math.round(a.value)}${a.unit} ${altType}`];
    switch (wp.action) {
      case WpAction.Waypoint:
      case WpAction.Land:
        if (wp.p1 > 0) { const s = spdDisp(wp.p1); lines.push(`${s.value.toFixed(1)} ${s.unit}`); }
        break;
      case WpAction.PosholdTime:
        lines.push($t('missionLayer.holdTime', { values: { seconds: wp.p1 } }));
        break;
      case WpAction.PosholdUnlim:
        lines.push($t('missionLayer.holdUnlimited'));
        break;
    }
    for (const mod of modifiers) {
      switch (mod.wp.action) {
        case WpAction.Rth:
          lines.push(mod.wp.p1 ? $t('missionLayer.rthLand') : $t('missionLayer.rthHover'));
          break;
        case WpAction.Jump:
          lines.push($t('missionLayer.jumpTo', { values: { target: jumpTargetDisplayNum(currentMission.waypoints, mod.wp.p1) || '?', count: mod.wp.p2 === -1 ? '∞' : mod.wp.p2 } }));
          break;
        case WpAction.SetHead:
          lines.push(mod.wp.p1 === -1 ? $t('missionLayer.hdgFree') : $t('missionLayer.hdgValue', { values: { degrees: mod.wp.p1 } }));
          break;
      }
    }
    return `<div class="wp-param-label">${lines.join('<br>')}</div>`;
  }

  function createParamLabel(wp: Waypoint, modifiers: { wp: Waypoint; idx: number }[], latLng: L.LatLng): L.Marker {
    const icon = L.divIcon({
      className: 'wp-param-label-wrapper',
      html: paramLabelHtml(wp, modifiers),
      iconSize: [1, 1],
      iconAnchor: [-12, 10],
    });
    return L.marker(latLng, { icon, interactive: false });
  }

  /** The shared popup stepper (a mounted `NumberStepper`, `helpers/missionEditorPopup.svelte.ts`) with
   *  this layer's data-attribute convention. The unit shows inside the field. */
  function numInputHtml(field: string, value: number, step: number, min?: number, max?: number, modIdx?: number,
    unit = '', decimals = 0): string {
    const dataAttrs = modIdx !== undefined ? `data-field="${field}" data-mod-idx="${modIdx}"` : `data-field="${field}"`;
    return sharedNumInputHtml(dataAttrs, value, { step, min, max, unit, decimals });
  }

  function buildEditorHtml(wp: Waypoint, idx: number, total: number, displayNum: number,
    modifiers: { wp: Waypoint; idx: number }[], fbhChild: { wp: Waypoint; idx: number; num: number } | null = null,
    withMove = false): string {
    const altC = altDisp(wp.altitude / 100);
    const altVal = Math.round(altC.value);
    const altType = altLabel(wp);
    const geoTypes: WpAction[] = [WpAction.Waypoint, WpAction.PosholdUnlim, WpAction.PosholdTime, WpAction.SetPoi, WpAction.Land];
    const typeOptions = geoTypes.map(v => `<option value="${v}" ${v === wp.action ? 'selected' : ''}>${$t(WP_ACTION_KEYS[v])}</option>`).join('');

    let html = `<div class="wp-editor-popup ctl-flight">`;
    html += `<div class="wpe-header">${$t('missionLayer.wpHeader', { values: { number: displayNum } })} <span class="wpe-type-name">${$t(WP_ACTION_KEYS[wp.action])}</span></div>`;
    html += `<div class="wpe-row"><label>${$t('missionLayer.type')}</label><select data-field="action">${typeOptions}</select></div>`;
    html += `<div class="wpe-row"><label>${$t('missionLayer.alt')}</label>${numInputHtml('altitude', altVal, 1, undefined, undefined, undefined, altC.unit)}<button data-field="altToggle" class="wpe-toggle">${altType}</button></div>`;

    const latDeg = toDeg(wp.lat).toFixed(7);
    const lonDeg = toDeg(wp.lon).toFixed(7);
    html += `<div class="wpe-row"><label>${$t('missionLayer.lat')}</label><input type="text" data-field="lat" value="${latDeg}" class="wpe-coord-input"/></div>`;
    html += `<div class="wpe-row"><label>${$t('missionLayer.lon')}</label><input type="text" data-field="lon" value="${lonDeg}" class="wpe-coord-input"/></div>`;

    if (wp.action === WpAction.Waypoint || wp.action === WpAction.Land) {
      const spd = spdDisp(wp.p1);
      html += `<div class="wpe-row"><label>${$t('missionLayer.speed')}</label>${numInputHtml('p1', Math.round(spd.value * 10) / 10, 1, 0, undefined, undefined, spd.unit, 1)}</div>`;
    }
    if (wp.action === WpAction.PosholdTime) {
      html += `<div class="wpe-row"><label>${$t('missionLayer.hold')}</label>${numInputHtml('p1', wp.p1, 1, 0, undefined, undefined, $t('missionLayer.sec'))}</div>`;
    }

    if (wp.action === WpAction.Waypoint || wp.action === WpAction.PosholdUnlim ||
        wp.action === WpAction.PosholdTime || wp.action === WpAction.Land) {
      const ua1 = (wp.p3 >> 1) & 1; const ua2 = (wp.p3 >> 2) & 1;
      const ua3 = (wp.p3 >> 3) & 1; const ua4 = (wp.p3 >> 4) & 1;
      html += `<div class="wpe-row wpe-ua-row"><label>${$t('missionLayer.actions')}</label>`;
      html += `<button data-field="ua" data-ua-bit="1" class="wpe-ua-btn ${ua1 ? 'active' : ''}">UA1</button>`;
      html += `<button data-field="ua" data-ua-bit="2" class="wpe-ua-btn ${ua2 ? 'active' : ''}">UA2</button>`;
      html += `<button data-field="ua" data-ua-bit="3" class="wpe-ua-btn ${ua3 ? 'active' : ''}">UA3</button>`;
      html += `<button data-field="ua" data-ua-bit="4" class="wpe-ua-btn ${ua4 ? 'active' : ''}">UA4</button>`;
      html += `</div>`;
    }

    for (const mod of modifiers) {
      const mi = mod.idx;
      html += `<div class="wpe-mod-section">`;
      html += `<div class="wpe-mod-header">${$t(WP_ACTION_KEYS[mod.wp.action])}<button data-action="removeMod" data-mod-idx="${mi}" class="wpe-mod-remove" title="${$t('missionLayer.removeModifier')}">${REMOVE_ICON_HTML}</button></div>`;
      if (mod.wp.action === WpAction.Rth) {
        html += `<div class="wpe-row"><label>${$t('missionLayer.landField')}</label><button data-field="rthLand" data-mod-idx="${mi}" class="wpe-toggle">${mod.wp.p1 ? $t('missionLayer.yes') : $t('missionLayer.no')}</button></div>`;
      }
      if (mod.wp.action === WpAction.Jump) {
        html += `<div class="wpe-row"><label>${$t('missionLayer.toWp')}</label>${numInputHtml('mod-p1', jumpTargetDisplayNum(currentMission.waypoints, mod.wp.p1), 1, 1, undefined, mi)}</div>`;
        html += `<div class="wpe-row"><label>${$t('mission.repeat')}</label>${numInputHtml('mod-p2', mod.wp.p2, 1, -1, undefined, mi, mod.wp.p2 === -1 ? '∞' : '')}</div>`;
      }
      if (mod.wp.action === WpAction.SetHead) {
        html += `<div class="wpe-row"><label>${$t('missionLayer.headingField')}</label>${numInputHtml('mod-p1', mod.wp.p1, 1, -1, 359, mi, mod.wp.p1 === -1 ? $t('missionLayer.free') : '°')}</div>`;
      }
      html += `</div>`;
    }

    // Fly-by-Home child section: edited nested under its parent (a real, numbered WP
    // with flag 0x48 routed via home — sub-type + altitude + the type's params, no coords).
    if (fbhChild) {
      const f = fbhChild.wp;
      const fAltC = altDisp(f.altitude / 100);
      const fAltVal = Math.round(fAltC.value);
      const fAltType = altLabel(f);
      const fbhTypes: WpAction[] = [WpAction.Waypoint, WpAction.PosholdTime, WpAction.Land];
      const fbhTypeOptions = fbhTypes.map(v => `<option value="${v}" ${v === f.action ? 'selected' : ''}>${$t(WP_ACTION_KEYS[v])}</option>`).join('');
      html += `<div class="wpe-mod-section wpe-fbh-section">`;
      html += `<div class="wpe-mod-header">${$t('mission.flagFbh')} (${$t('missionLayer.wpHeader', { values: { number: fbhChild.num } })})<button data-action="removeFbh" class="wpe-mod-remove" title="${$t('missionLayer.removeWp')}">${REMOVE_ICON_HTML}</button></div>`;
      html += `<div class="wpe-row"><label>${$t('missionLayer.type')}</label><select data-field="fbh-action">${fbhTypeOptions}</select></div>`;
      html += `<div class="wpe-row"><label>${$t('missionLayer.alt')}</label>${numInputHtml('fbh-altitude', fAltVal, 1, undefined, undefined, undefined, fAltC.unit)}<button data-field="fbh-altToggle" class="wpe-toggle">${fAltType}</button></div>`;
      if (f.action === WpAction.Waypoint || f.action === WpAction.Land) {
        const fSpd = spdDisp(f.p1);
        html += `<div class="wpe-row"><label>${$t('missionLayer.speed')}</label>${numInputHtml('fbh-p1', Math.round(fSpd.value * 10) / 10, 1, 0, undefined, undefined, fSpd.unit, 1)}</div>`;
      }
      if (f.action === WpAction.PosholdTime) {
        html += `<div class="wpe-row"><label>${$t('missionLayer.hold')}</label>${numInputHtml('fbh-p1', f.p1, 1, 0, undefined, undefined, $t('missionLayer.sec'))}</div>`;
      }
      const fua1 = (f.p3 >> 1) & 1; const fua2 = (f.p3 >> 2) & 1;
      const fua3 = (f.p3 >> 3) & 1; const fua4 = (f.p3 >> 4) & 1;
      html += `<div class="wpe-row wpe-ua-row"><label>${$t('missionLayer.actions')}</label>`;
      html += `<button data-field="fbh-ua" data-ua-bit="1" class="wpe-ua-btn ${fua1 ? 'active' : ''}">UA1</button>`;
      html += `<button data-field="fbh-ua" data-ua-bit="2" class="wpe-ua-btn ${fua2 ? 'active' : ''}">UA2</button>`;
      html += `<button data-field="fbh-ua" data-ua-bit="3" class="wpe-ua-btn ${fua3 ? 'active' : ''}">UA3</button>`;
      html += `<button data-field="fbh-ua" data-ua-bit="4" class="wpe-ua-btn ${fua4 ? 'active' : ''}">UA4</button>`;
      html += `</div></div>`;
    }

    const atLimit = getTotalWpCount() >= MAX_WAYPOINTS;
    html += `<div class="wpe-add-mod"><select data-field="addModType" ${atLimit ? 'disabled' : ''}>`;
    html += `<option value="">${atLimit ? $t('missionLayer.maxWpReached') : $t('missionLayer.addModifier')}</option>`;
    if (!atLimit) {
      html += `<option value="${WpAction.SetHead}">${$t('missionLayer.modSetHead')}</option>`;
      html += `<option value="${WpAction.Jump}">${$t('missionLayer.modJump')}</option>`;
      html += `<option value="${WpAction.Rth}">${$t('missionLayer.modRth')}</option>`;
      // FBH only on flight-path WP types, and only one per parent.
      if (!fbhChild && isFlightPathWp(wp.action) && !isFlyByHome(wp)) {
        html += `<option value="fbh">${$t('missionLayer.modFbh')}</option>`;
      }
    }
    html += `</select></div>`;

    const others = Array.from({ length: get(missionCount) }, (_, k) => k + 1).filter((n) => n !== get(activeMissionIndex));
    if (withMove && others.length) {
      html += `<div class="wpe-row"><select data-field="moveTo"><option value="">${$t('mission.moveToMission')}</option>`;
      html += others.map((n) => `<option value="${n}">${$t('mission.missionN', { values: { index: n } })}</option>`).join('');
      html += `</select><button data-action="moveTo" class="wpe-toggle">${$t('mission.moveWp')}</button></div>`;
    }

    html += `<div class="wpe-actions">`;
    html += `<button data-action="moveUp" ${canMoveWp(currentMission.waypoints, idx, -1) ? '' : 'disabled'} title="${$t('missionLayer.moveUp')}">▲</button>`;
    html += `<button data-action="moveDown" ${canMoveWp(currentMission.waypoints, idx, 1) ? '' : 'disabled'} title="${$t('missionLayer.moveDown')}">▼</button>`;
    html += `<button data-action="remove" class="wpe-remove" title="${$t('missionLayer.removeWp')}">${REMOVE_ICON_HTML}</button>`;
    html += `</div></div>`;
    return html;
  }

  function attachEditorEvents(popup: L.Popup, wp: Waypoint, idx: number,
    modifiers: { wp: Waypoint; idx: number }[],
    fbhChild: { wp: Waypoint; idx: number; num: number } | null = null) {
    const el = popup.getElement();
    if (!el) return;

    // The handlers outlive the render that wired them — a stepper change does not rewrite the DOM — so
    // they take the waypoint as it is now, not as it was then.
    const live = (i: number, then: Waypoint): Waypoint => currentMission.waypoints[i] ?? then;

    const typeSelect = el.querySelector('select[data-field="action"]') as HTMLSelectElement | null;
    typeSelect?.addEventListener('change', () => {
      const newAction = Number(typeSelect.value) as WpAction;
      const updated = { ...live(idx, wp), action: newAction };
      if (newAction === WpAction.PosholdTime) { updated.p1 = get(settings).defaultPhTimeSec; updated.p2 = 0; }
      else { updated.p1 = 0; updated.p2 = 0; }
      missionUpdateWp(idx, updated);
    });

    const altInput = el.querySelector('input[data-field="altitude"]') as HTMLInputElement | null;
    altInput?.addEventListener('change', () => {
      const m = toAltitudeM(Number(altInput.value), iface().altitudeUnit);
      missionUpdateWp(idx, { ...live(idx, wp), altitude: altFromM(m) });
    });

    const altToggle = el.querySelector('button[data-field="altToggle"]') as HTMLButtonElement | null;
    altToggle?.addEventListener('click', async () => {
      const step = await altModeStep(live(idx, wp));
      if (step) missionUpdateWp(idx, { ...live(idx, wp), ...step });
    });
    flagAltToggle(altToggle, wp);

    const p1Input = el.querySelector('input[data-field="p1"]') as HTMLInputElement | null;
    p1Input?.addEventListener('change', () => {
      // Waypoint/Land p1 is speed (display unit → cm/s); otherwise raw (e.g. hold seconds)
      const isSpeed = wp.action === WpAction.Waypoint || wp.action === WpAction.Land;
      const p1 = isSpeed
        ? Math.round(toSpeedMs(Number(p1Input.value), iface().speedUnit) * 100)
        : Number(p1Input.value);
      missionUpdateWp(idx, { ...live(idx, wp), p1 });
    });

    const latInput = el.querySelector('input[data-field="lat"]') as HTMLInputElement | null;
    const lonInput = el.querySelector('input[data-field="lon"]') as HTMLInputElement | null;
    function applyCoordChange() {
      const newLat = parseDegreesField(latInput?.value ?? '', 90);
      const newLon = parseDegreesField(lonInput?.value ?? '', 180);
      if (isNaN(newLat) || isNaN(newLon)) return;
      missionUpdateWp(idx, { ...live(idx, wp), lat: fromDeg(newLat), lon: fromDeg(newLon) });
      map.panTo(L.latLng(newLat, newLon));
    }
    latInput?.addEventListener('change', applyCoordChange);
    lonInput?.addEventListener('change', applyCoordChange);

    el.querySelectorAll('button[data-field="ua"]').forEach(btn => {
      btn.addEventListener('click', () => {
        const bit = Number((btn as HTMLElement).dataset.uaBit);
        missionUpdateWp(idx, { ...live(idx, wp), p3: live(idx, wp).p3 ^ (1 << bit) });
      });
    });

    for (const mod of modifiers) {
      const mi = mod.idx;
      const rthBtn = el.querySelector(`button[data-field="rthLand"][data-mod-idx="${mi}"]`) as HTMLButtonElement | null;
      rthBtn?.addEventListener('click', () => { missionUpdateWp(mi, { ...live(mi, mod.wp), p1: live(mi, mod.wp).p1 ? 0 : 1 }); });
      const modP1 = el.querySelector(`input[data-field="mod-p1"][data-mod-idx="${mi}"]`) as HTMLInputElement | null;
      modP1?.addEventListener('change', () => {
        const value = Number(modP1.value);
        const wp = live(mi, mod.wp);
        if (wp.action !== WpAction.Jump) { missionUpdateWp(mi, { ...wp, p1: value }); return; }
        const p1 = jumpTargetFromDisplayNum(currentMission.waypoints, value);
        if (p1) missionUpdateWp(mi, { ...wp, p1 });
        else modP1.value = String(jumpTargetDisplayNum(currentMission.waypoints, wp.p1));
      });
      const modP2 = el.querySelector(`input[data-field="mod-p2"][data-mod-idx="${mi}"]`) as HTMLInputElement | null;
      modP2?.addEventListener('change', () => { missionUpdateWp(mi, { ...live(mi, mod.wp), p2: Number(modP2.value) }); });
      const rmBtn = el.querySelector(`button[data-action="removeMod"][data-mod-idx="${mi}"]`) as HTMLButtonElement | null;
      rmBtn?.addEventListener('click', () => { missionRemoveWp(mi); });
    }

    if (fbhChild) {
      const fi = fbhChild.idx;
      const fwp = fbhChild.wp;
      const fActionSel = el.querySelector('select[data-field="fbh-action"]') as HTMLSelectElement | null;
      fActionSel?.addEventListener('change', () => {
        const newAction = Number(fActionSel.value) as WpAction;
        const updated = { ...live(fi, fwp), action: newAction };
        if (newAction === WpAction.PosholdTime) { updated.p1 = get(settings).defaultPhTimeSec; updated.p2 = 0; }
        else { updated.p1 = 0; updated.p2 = 0; }
        missionUpdateWp(fi, updated);
      });
      const fAltInput = el.querySelector('input[data-field="fbh-altitude"]') as HTMLInputElement | null;
      fAltInput?.addEventListener('change', () => {
        const m = toAltitudeM(Number(fAltInput.value), iface().altitudeUnit);
        missionUpdateWp(fi, { ...live(fi, fwp), altitude: altFromM(m) });
      });
      const fAltToggle = el.querySelector('button[data-field="fbh-altToggle"]') as HTMLButtonElement | null;
      fAltToggle?.addEventListener('click', async () => {
        const step = await altModeStep(live(fi, fwp));
        if (step) missionUpdateWp(fi, { ...live(fi, fwp), ...step });
      });
      flagAltToggle(fAltToggle, fwp);
      const fP1Input = el.querySelector('input[data-field="fbh-p1"]') as HTMLInputElement | null;
      fP1Input?.addEventListener('change', () => {
        const isSpeed = fwp.action === WpAction.Waypoint || fwp.action === WpAction.Land;
        const p1 = isSpeed
          ? Math.round(toSpeedMs(Number(fP1Input.value), iface().speedUnit) * 100)
          : Number(fP1Input.value);
        missionUpdateWp(fi, { ...live(fi, fwp), p1 });
      });
      el.querySelectorAll('button[data-field="fbh-ua"]').forEach(btn => {
        btn.addEventListener('click', () => {
          const bit = Number((btn as HTMLElement).dataset.uaBit);
          missionUpdateWp(fi, { ...live(fi, fwp), p3: live(fi, fwp).p3 ^ (1 << bit) });
        });
      });
      const fRemove = el.querySelector('button[data-action="removeFbh"]') as HTMLButtonElement | null;
      fRemove?.addEventListener('click', () => { missionRemoveWp(fi); });
    }

    const addModSelect = el.querySelector('select[data-field="addModType"]') as HTMLSelectElement | null;
    addModSelect?.addEventListener('change', () => {
      if (getTotalWpCount() >= MAX_WAYPOINTS) { addModSelect.value = ''; return; }
      const insertIdx = modifiers.length > 0 ? modifiers[modifiers.length - 1].idx + 1 : idx + 1;

      // Fly-by-Home: insert a real WAYPOINT at the home/launch point with flag 0x48.
      if (addModSelect.value === 'fbh') {
        const lp = get(launchPoint);
        const lat = lp ? fromDeg(lp.lat) : 0;
        const lon = lp ? fromDeg(lp.lng) : 0;
        const alt = altFromM(get(settings).defaultWpAltitudeM);
        beginUndoGroup();
        (async () => {
          const m2 = await missionInsertWp(insertIdx, WpAction.Waypoint, lat, lon, alt);
          const cur = m2.waypoints[insertIdx];
          if (cur) await missionUpdateWp(insertIdx, { ...cur, flag: WP_FLAG_FBH });
          endUndoGroup();
          selectWpSingle(idx); // keep the parent selected so its popup (with the FBH section) stays open
        })();
        return;
      }

      const modAction = Number(addModSelect.value) as WpAction;
      if (!modAction) return;
      let p1 = 0, p2 = 0;
      if (modAction === WpAction.SetHead) p1 = -1;
      else if (modAction === WpAction.Jump) { p1 = 1; p2 = 1; }
      missionInsertWp(insertIdx, modAction, 0, 0, 0, p1, p2);
    });

    const moveTo = el.querySelector('select[data-field="moveTo"]') as HTMLSelectElement | null;
    el.querySelector('button[data-action="moveTo"]')?.addEventListener('click', (e) => {
      if (!moveTo?.value) return;
      (e.currentTarget as HTMLButtonElement).disabled = true;
      void moveWaypointToMission(idx, Number(moveTo.value));
    });

    el.querySelector('button[data-action="moveUp"]')?.addEventListener('click', () => { void moveWpGroup(idx, -1); });
    el.querySelector('button[data-action="moveDown"]')?.addEventListener('click', () => { void moveWpGroup(idx, 1); });
    el.querySelector('button[data-action="remove"]')?.addEventListener('click', () => {
      // WP + its attached modifiers = a single undo step.
      beginUndoGroup();
      for (let k = modifiers.length - 1; k >= 0; k--) missionRemoveWp(modifiers[k].idx);
      missionRemoveWp(idx);
      endUndoGroup();
      // Clear BOTH the primary index and the multi-select set — otherwise the stale set entry would
      // re-highlight whichever WP shifts into this index (and a next click would start multi-select).
      clearWpSelection();
    });

    el.querySelectorAll('input, select, button').forEach(input => {
      L.DomEvent.disableClickPropagation(input as HTMLElement);
    });
  }

  function renderMission(m: Mission, selIdx: number, editing: boolean) {
    // During the survey pattern generator the mission stays visible but its waypoints go
    // non-interactive (no drag / popup / path-insert / map-add) — consistent with the Ardu layer.
    const patternActive = activeSurveyPattern.isActive;
    // View mode: the panel's pencil opens the editor of the selected waypoint alone.
    const popupOn = (editing || (selIdx >= 0 && $tempEditWp === selIdx)) && !patternActive;
    const keepPopup = popupOn && popupState.popup && popupState.anchorKey === selIdx && selIdx >= 0;
    missionGroup.clearLayers();
    wpMarkers = []; modifierLines = []; paramLabels = [];
    markersByWpNumber.clear();

    if (!keepPopup) closeEditorPopup(map, popupState);
    // In replay the mission follows the "Show Mission" toggle; in planning/live
    // a loaded mission is always shown.
    if (currentReplayActive && !currentShowMission) return;
    if (m.waypoints.length === 0) return;

    // Launch → first waypoint connector (orange dashed, matching pattern turn legs).
    // Skipped when the first flight-path WP is Fly-by-Home — that first leg routes via
    // home anyway and is drawn as the FBH outbound leg below.
    const firstFp = m.waypoints.find(w => isFlightPathWp(w.action));
    const firstFpIsFbh = firstFp ? isFlyByHome(firstFp) : false;
    if (currentLaunch && !firstFpIsFbh) {
      const firstGeo = m.waypoints.find(w => hasLocation(w.action) && !(w.lat === 0 && w.lon === 0));
      if (firstGeo) {
        L.polyline(
          [[currentLaunch.lat, currentLaunch.lng], [toDeg(firstGeo.lat), toDeg(firstGeo.lon)]],
          { color: '#f39c12', weight: 2, opacity: 0.7, dashArray: '6 5' }
        ).addTo(missionGroup);
      }
    }

    const displayNums = buildDisplayNumbers(m.waypoints);
    const missionEndIdx = findMissionEndIndex(m.waypoints);
    const fpPositions: L.LatLng[] = [];
    const fpIndices: number[] = [];
    const fpGreyed: boolean[] = [];
    // Fly-by-Home waypoints are pulled out of the solid path; each one breaks the path
    // (fpBreakAfter = the fpPositions index after which a home detour sits) and is drawn
    // separately (dashed inbound/outbound legs through the home ring + a house marker).
    const fpBreakAfter = new Set<number>();
    const fbhEntries: { idx: number; dn: number; inSel: boolean; isPrimary: boolean; greyed: boolean; prevLatLng: L.LatLng | null }[] = [];
    // Jump repeat-count badges placed per source waypoint, so multiple jumps stack instead of overlap.
    const jumpBadgesBySource = new Map<string, number>();

    for (let i = 0; i < m.waypoints.length; i++) {
      const wp = m.waypoints[i];
      const inSel = currentSelSet.has(i); // any selected → red icon
      const isPrimary = i === selIdx;
      const dn = displayNums.get(i) ?? 0;
      const greyed = missionEndIdx >= 0 && i > missionEndIdx;

      if (hasLocation(wp.action) && isFlyByHome(wp)) {
        // Defer to the post-loop FBH pass; break the solid path here.
        if (fpPositions.length > 0) fpBreakAfter.add(fpPositions.length - 1);
        fbhEntries.push({
          idx: i, dn, inSel, isPrimary, greyed,
          prevLatLng: fpPositions.length > 0 ? fpPositions[fpPositions.length - 1] : null,
        });
      } else if (hasLocation(wp.action)) {
        const latLng = L.latLng(toDeg(wp.lat), toDeg(wp.lon));
        if (isFlightPathWp(wp.action)) { fpPositions.push(latLng); fpIndices.push(i); fpGreyed.push(greyed); }

        const isActiveWp = currentActiveWp > 0 && wp.number === currentActiveWp;
        const icon = iconForWp(wp, dn, inSel, isActiveWp);
        const marker = L.marker(latLng, {
          icon, draggable: editing && !greyed && !patternActive, opacity: greyed ? 0.35 : 1.0,
          title: `WP${dn}: ${$t(WP_ACTION_KEYS[wp.action]) || 'Unknown'}`,
        }).addTo(missionGroup);
        markersByWpNumber.set(wp.number, [...(markersByWpNumber.get(wp.number) ?? []), marker]);

        marker.on('click', () => {
          if (editing) toggleWpSelection(i);
          else if (currentSelIdx === i) clearWpSelection(); // tap the selected WP again to deselect
          else { selectWpSingle(i); focusWaypointOnMap(latLng.lat, latLng.lng, 'marker'); }
        });
        if (editing && !patternActive) {
          marker.on('dragend', () => {
            const pos = marker.getLatLng();
            missionUpdateWp(i, { ...wp, lat: fromDeg(pos.lat), lon: fromDeg(wrapLng(pos.lng)) });
          });
        }

        const modifiers = getModifiersForWp(m.waypoints, i);
        // A Fly-by-Home child sits right after this WP's modifiers; it is edited as a
        // nested section in THIS WP's popup, so selecting either the parent or the FBH
        // (its house) opens this popup.
        const fbhIdx = i + 1 + modifiers.length;
        const fbhChild = (fbhIdx < m.waypoints.length && isFlyByHome(m.waypoints[fbhIdx]))
          ? { wp: m.waypoints[fbhIdx], idx: fbhIdx, num: displayNums.get(fbhIdx) ?? 0 }
          : null;
        const primaryForPopup = isPrimary || (fbhChild !== null && fbhChild.idx === selIdx);

        if (editing && !primaryForPopup && !greyed) {
          createParamLabel(wp, modifiers, latLng).addTo(missionGroup);
        }

        if (popupOn && primaryForPopup && !greyed) {
          renderEditorPopup(
            map, popupState, selIdx, latLng,
            buildEditorHtml(wp, i, m.waypoints.length, dn, modifiers, fbhChild, editing),
            (popup) => attachEditorEvents(popup, wp, i, modifiers, fbhChild),
            {
              // autoPan off: Leaflet's default only fits the popup into the map *container*,
              // ignoring the panels/widgets overlapping the edges — which dumps the WP at the
              // edge (worse at higher UI scale). We pan it into the visible area ourselves.
              popupOptions: { autoPan: false },
              onCreate: (_popup, ll) => {
                map.panBy(map.latLngToContainerPoint(ll).subtract(editorMarkerTarget(map)), { animate: true });
              },
            },
          );
        }

        if (!editing) {
          // Hover (view mode): list every parameter — shared with the panel footer so they never drift.
          const detail = inavWpDetailLines(wp, $t, iface(), m.waypoints).map((l) => `${l.label}: ${l.value}`).join('<br>');
          const mods = getModifiersForWp(m.waypoints, i);
          let tip = `<b>WP${dn} ${$t(WP_ACTION_KEYS[wp.action])}</b>${detail ? '<br>' + detail : ''}`;
          for (const mod of mods) tip += `<br>${$t(WP_ACTION_KEYS[mod.wp.action])}`;
          marker.bindTooltip(tip, { direction: 'top', offset: L.point(0, -20) });
        }
        wpMarkers.push(marker);
      }

      if (wp.action === WpAction.Jump && wp.p1 > 0) {
        const targetIdx = wp.p1 - 1;
        const sourceWp = findPreviousGeoWp(m.waypoints, i);
        const targetWp = m.waypoints[targetIdx];
        if (sourceWp && targetWp && hasLocation(targetWp.action)) {
          const src = L.latLng(toDeg(sourceWp.lat), toDeg(sourceWp.lon));
          const line = L.polyline([
            src,
            L.latLng(toDeg(targetWp.lat), toDeg(targetWp.lon)),
          ], { color: '#8e44ad', weight: 3, dashArray: '8 4', opacity: 0.8 }).addTo(missionGroup);
          const repeat = wp.p2 === -1 ? '∞' : wp.p2;
          line.bindTooltip($t('missionLayer.jumpLineTooltip', { values: { target: jumpTargetDisplayNum(m.waypoints, wp.p1) || '?', label: `×${repeat}` } }), { sticky: true });
          modifierLines.push(line);
          // Repeat-count badge on the source waypoint marker (readable count on the map, not just hover).
          const key = `${sourceWp.lat}_${sourceWp.lon}`;
          const stack = jumpBadgesBySource.get(key) ?? 0;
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
          jumpBadgesBySource.set(key, stack + 1);
        }
      }

      if (wp.action === WpAction.Rth) {
        const sourceWp = findPreviousGeoWp(m.waypoints, i);
        if (sourceWp && currentLaunch) {
          const line = L.polyline([
            L.latLng(toDeg(sourceWp.lat), toDeg(sourceWp.lon)), L.latLng(currentLaunch.lat, currentLaunch.lng),
          ], { color: '#e67e22', weight: 2, dashArray: '8 4', opacity: 0.7 }).addTo(missionGroup);
          line.bindTooltip($t('missionLayer.rthLineTooltip'), { sticky: true });
          modifierLines.push(line);
        }
      }
    }

    if (fpPositions.length > 1) {
      // Split the path into runs at greyed-state changes AND at FBH breaks; each run is one polyline. Greyed
      // transitions without a break are bridged (seeded with the previous point); breaks are not (FBH legs cover them).
      const runs: { pts: L.LatLng[]; greyed: boolean }[] = [];
      let cur: { pts: L.LatLng[]; greyed: boolean } | null = null;
      for (let s = 0; s < fpPositions.length; s++) {
        const g = fpGreyed[s];
        const breakBefore = s > 0 && fpBreakAfter.has(s - 1);
        if (!cur || cur.greyed !== g || breakBefore) {
          const seed: L.LatLng[] = cur && !breakBefore ? [cur.pts[cur.pts.length - 1]] : [];
          cur = { pts: [...seed], greyed: g };
          runs.push(cur);
        }
        cur.pts.push(fpPositions[s]);
      }

      const insertHandler = (e: L.LeafletMouseEvent) => {
        L.DomEvent.stopPropagation(e);
        const clickLatLng = e.latlng;
        let bestInsertIdx = fpIndices.length;
        let bestDist = Infinity;
        for (let s = 0; s < fpPositions.length - 1; s++) {
          if (fpGreyed[s] || fpGreyed[s + 1] || fpBreakAfter.has(s)) continue;
          // To the leg, not its midpoint: a click near the end of a long leg belongs to it, not to a short neighbour.
          const d = segmentDistanceDeg(clickLatLng, fpPositions[s], fpPositions[s + 1]);
          if (d < bestDist) { bestDist = d; bestInsertIdx = fpIndices[s + 1]; }
        }
        if (getTotalWpCount() < MAX_WAYPOINTS) {
          if (currentSelSet.size > 1) clearWpSelection(); // its indices would name other waypoints after the insert
          missionInsertWp(bestInsertIdx, WpAction.Waypoint, fromDeg(clickLatLng.lat), fromDeg(wrapLng(clickLatLng.lng)), altFromM(get(settings).defaultWpAltitudeM));
        }
      };

      for (const run of runs) {
        if (run.pts.length < 2) continue;
        if (run.greyed) {
          L.polyline(run.pts, { color: '#666', weight: editing ? 4 : 2, opacity: 0.4, dashArray: '6 4' }).addTo(missionGroup);
        } else {
          flightPath = L.polyline(run.pts, { color: MISSION_PATH_COLOR, weight: editing ? 6 : 3, opacity: 0.7 }).addTo(missionGroup);
          if (editing && !patternActive) flightPath.on('click', insertHandler);
        }
      }
    }

    // ── Fly-by-Home: ring around home + dashed inbound/outbound legs + house marker ──
    if (fbhEntries.length > 0 && currentLaunch) {
      const home = L.latLng(currentLaunch.lat, currentLaunch.lng);
      // Protective ring (screen-space radius → hugs the launch marker at any zoom) so
      // the FBH legs end at the ring instead of drawing over/behind the home marker.
      L.circleMarker(home, {
        radius: FBH_RING_RADIUS_PX, color: FBH_LINE_COLOR, weight: 2, opacity: 0.7,
        fill: false, interactive: false,
      }).addTo(missionGroup);

      for (const fe of fbhEntries) {
        const wp = m.waypoints[fe.idx];
        const nextLatLng = findNextFlightPathLatLng(m.waypoints, fe.idx);
        const lineOpacity = fe.greyed ? 0.3 : 0.8;

        // Outbound: home ring edge → next waypoint.
        if (nextLatLng) {
          const edgeOut = ringEdgeLatLng(home, nextLatLng, FBH_RING_RADIUS_PX);
          L.polyline([edgeOut, nextLatLng], { color: FBH_LINE_COLOR, weight: 2, dashArray: '6 5', opacity: lineOpacity }).addTo(missionGroup);
        }

        // Inbound: previous waypoint → home ring edge, with the house marker on its
        // midpoint. Skipped when there is no previous WP (FBH is the first leg) — then
        // only the dashed outbound shows, without a house (per design).
        if (!fe.prevLatLng) continue;
        const edgeIn = ringEdgeLatLng(home, fe.prevLatLng, FBH_RING_RADIUS_PX);
        L.polyline([fe.prevLatLng, edgeIn], { color: FBH_LINE_COLOR, weight: 2, dashArray: '6 5', opacity: lineOpacity }).addTo(missionGroup);

        const mid = L.latLng((fe.prevLatLng.lat + edgeIn.lat) / 2, (fe.prevLatLng.lng + edgeIn.lng) / 2);
        const fbhActive = currentActiveWp > 0 && wp.number === currentActiveWp;
        const house = L.marker(mid, {
          icon: fbhDivIcon(fe.dn, fe.inSel, fbhActive), opacity: fe.greyed ? 0.35 : 1.0,
          title: `WP${fe.dn}: ${$t('mission.flagFbh')}`,
        }).addTo(missionGroup);
        markersByWpNumber.set(wp.number, [...(markersByWpNumber.get(wp.number) ?? []), house]);

        // The FBH is edited as a nested section in its parent's popup; selecting it (here
        // or in the list) opens that popup (the parent loop detects its selected child).
        house.on('click', () => {
          if (editing) toggleWpSelection(fe.idx);
          else if (currentSelIdx === fe.idx) clearWpSelection(); // tap again to deselect
          else selectWpSingle(fe.idx);
        });

        if (editing && !fe.isPrimary && !fe.greyed) {
          createParamLabel(wp, [], mid).addTo(missionGroup);
        }

        if (!editing) {
          const a = altDisp(wp.altitude / 100);
          house.bindTooltip(`WP${fe.dn} ${$t('mission.flagFbh')}<br>${a.value.toFixed(1)}${a.unit} ${altLabel(wp)}`, { direction: 'top', offset: L.point(0, -20) });
        }
        wpMarkers.push(house);
      }
    }
  }

  function findPreviousGeoWp(waypoints: Waypoint[], fromIndex: number): Waypoint | null {
    for (let i = fromIndex - 1; i >= 0; i--) {
      if (hasLocation(waypoints[i].action)) return waypoints[i];
    }
    return null;
  }

  /** Next positioned flight-path waypoint after `fromIndex` (excludes FBH / POI). */
  function findNextFlightPathLatLng(waypoints: Waypoint[], fromIndex: number): L.LatLng | null {
    for (let i = fromIndex + 1; i < waypoints.length; i++) {
      const w = waypoints[i];
      if (isFlightPathWp(w.action) && !isFlyByHome(w)) return L.latLng(toDeg(w.lat), toDeg(w.lon));
    }
    return null;
  }

  /** Point on the home ring's edge, `radiusPx` from `home` toward `toward` (screen-space,
   *  so the ring hugs the marker at every zoom). Returns `home` if degenerate. */
  function ringEdgeLatLng(home: L.LatLng, toward: L.LatLng, radiusPx: number): L.LatLng {
    const hp = map.latLngToLayerPoint(home);
    const tp = map.latLngToLayerPoint(toward);
    const dx = tp.x - hp.x, dy = tp.y - hp.y;
    const len = Math.hypot(dx, dy);
    if (len < 1e-6) return home;
    return map.layerPointToLatLng(L.point(hp.x + (dx * radiusPx) / len, hp.y + (dy * radiusPx) / len));
  }

  /** The marker of waypoint `idx`, or of the waypoint a modifier belongs to. */
  function markerForIdx(idx: number): L.Marker | undefined {
    for (let i = idx; i >= 0; i--) {
      const marker = markersByWpNumber.get(currentMission.waypoints[i]?.number ?? -1)?.[0];
      if (marker) return marker;
    }
    return undefined;
  }

  // Multi-selection in edit mode: the batch editor sits at the waypoint picked last. Closed by hand, it
  // stays shut until the selection changes.
  let batchSelKey = '';
  let batchIdx = -1;
  function placeBatchPopup() {
    const r = get(batchEdit) && markerForIdx(batchIdx)?.getElement()?.getBoundingClientRect();
    if (r) openBatchEdit({ left: r.left, right: r.right, top: r.top });
  }
  function syncBatchPopup() {
    const listPick = wpListPick.pending;
    wpListPick.pending = false;
    const sel = [...currentSelSet];
    // The 2D map stays mounted but hidden under the 3D view, which has no batch edit.
    const hidden = getComputedStyle(map.getContainer()).visibility === 'hidden';
    if (!currentEditing || hidden || activeSurveyPattern.isActive || sel.length < 2) {
      batchSelKey = '';
      if (get(batchEdit)) closeBatchEdit();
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
    if (r) openBatchEdit({ left: r.left, right: r.right, top: r.top });
  }

  function onMapClick(e: L.LeafletMouseEvent) {
    if (!currentEditing) {
      // Outside edit mode a tap on empty map deselects the current waypoint.
      if (currentSelIdx >= 0 || currentSelSet.size > 0) clearWpSelection();
      return;
    }
    // Block waypoint placement while pattern mode is active
    if (activeSurveyPattern.isActive) return;
    if (currentSelSet.size > 0) { clearWpSelection(); return; }
    if (getTotalWpCount() >= MAX_WAYPOINTS) return;
    const lat = fromDeg(e.latlng.lat);
    const lon = fromDeg(wrapLng(e.latlng.lng));
    const altitude = altFromM(get(settings).defaultWpAltitudeM);
    missionAddWp(WpAction.Waypoint, lat, lon, altitude);
    requestMapAccess();
  }

  // FBH legs/ring use screen-space (pixel) geometry, so the latlng endpoints must be
  // recomputed when the zoom changes (pan is pixel-invariant for point offsets).
  function onMapZoomRerender() {
    if (currentMission.waypoints.some(isFlyByHome)) {
      renderMission(currentMission, currentSelIdx, currentEditing);
      markNoTerrain();
      markJumpErrors();
    }
  }

  // svelte-ignore state_referenced_locally
  map.on('click', onMapClick);
  // svelte-ignore state_referenced_locally
  map.on('zoomend', onMapZoomRerender);
  // svelte-ignore state_referenced_locally
  map.on('move zoomend', placeBatchPopup);

  $effect(() => {
    void currentLaunch; void currentSelSet; void currentShowMission; void currentReplayActive; void activeSurveyPattern.isActive;
    // Read here, not only inside `render`: a deferred run reads nothing, and the effect would lose them.
    void currentMission; void currentSelIdx; void currentEditing; void $tempEditWp; void $missionCount;
    const render = () => { renderMission(currentMission, currentSelIdx, currentEditing); markNoTerrain(); markJumpErrors(); syncBatchPopup(); };
    if (!deferWhileStepping(popupState, render)) render();
  });

  onDestroy(() => {
    unsubMission(); unsubSelIdx(); unsubSelSet(); unsubEditMode(); unsubShowMission(); unsubReplayActive(); unsubLaunch(); unsubHomeLocked(); unsubActiveWp(); unsubNoTerrain(); unsubJumpErrors();
    if (launchMarker) { try { map.removeLayer(launchMarker); } catch {} launchMarker = undefined; }
    map.off('click', onMapClick);
    map.off('zoomend', onMapZoomRerender);
    map.off('move zoomend', placeBatchPopup);
    closeEditorPopup(map, popupState);
    missionGroup.clearLayers();
    map.removeLayer(missionGroup);
  });
</script>

<style>
  :global(.mission-wp-icon) { background: none !important; border: none !important; }
  :global(.mission-fbh-icon) { background: none !important; border: none !important; }
  /* The waypoint SVG scale (UI scale × global size × the map's --marker-scale) lives in Map.svelte
     so it applies to every mission layer (INAV and ArduPilot alike). */
  /* Active target waypoint: the icon itself pulses in brightness + a green glow, at
     0.5 Hz (2 s period). Only `filter` is animated, so it never fights Leaflet's
     positioning transform on the marker element. */
  :global(.mission-wp-active) {
    animation: wpActiveGlow 2s ease-in-out infinite;
    will-change: filter;
  }
  @keyframes wpActiveGlow {
    0%, 100% { filter: brightness(1)   drop-shadow(0 0 2px rgba(89,170,41,0.55)); }
    50%      { filter: brightness(1.6) drop-shadow(0 0 9px rgba(89,170,41,0.95)); }
  }
  /* WebKitGTK → shared 1 Hz blink instead of a loop (see stores/pulseBlink.ts). Measured
     ~109 % of a core while looping, and unchanged with the waypoint panned out of the viewport. */
  :global(html.kite-blink-mode .mission-wp-active) {
    animation: none;
    filter: brightness(1) drop-shadow(0 0 2px rgba(89, 170, 41, 0.55));
  }
  :global(html.kite-blink-mode.kite-blink .mission-wp-active) {
    filter: brightness(1.6) drop-shadow(0 0 9px rgba(89, 170, 41, 0.95));
  }
  /* Jump repeat-count badge (↺N) pinned near the source waypoint — purple to match the jump line. */
  :global(.mission-jump-badge) {
    display: flex; align-items: center; justify-content: center;
    background: #8e44ad; color: #fff;
    font-size: 11px; font-weight: 700; line-height: 1;
    border: 1px solid rgba(255, 255, 255, 0.85); border-radius: 9px;
    box-shadow: 0 1px 3px rgba(0, 0, 0, 0.45);
    white-space: nowrap;
  }
  :global(.wp-param-label-wrapper) { background: none !important; border: none !important; overflow: visible !important; width: auto !important; height: auto !important; }
  :global(.wp-param-label) { background: rgba(30,30,30,0.88); color: #ccc; padding: 3px 8px; border-radius: 4px; font-size: 12px; line-height: 1.4; white-space: nowrap; border: 1px solid rgba(55,168,219,0.35); pointer-events: none; transform: scale(var(--ui-scale, 1)); transform-origin: top left; }
  /* The map (and thus this Leaflet popup) is unzoomed, so scale the editor box to match
     the global UI scale. Origin bottom-centre keeps the popup anchored over the WP (tip
     stays put, box grows upward). --ui-scale is inherited from .ui-root. */
  :global(.wp-editor-popup-container .leaflet-popup-content-wrapper) { background: rgba(30,30,30,0.82); backdrop-filter: var(--glass-blur, blur(6px)); -webkit-backdrop-filter: var(--glass-blur, blur(6px)); color: #ccc; border: 1px solid rgba(55,168,219,0.35); border-radius: 8px; box-shadow: 0 6px 24px rgba(0,0,0,0.5); padding: 0; transform: scale(var(--ui-scale, 1)); transform-origin: bottom center; }
  :global(.wp-editor-popup-container .leaflet-popup-content) { margin: 0; width: auto !important; }
  :global(.wp-editor-popup-container .leaflet-popup-tip) { background: rgba(30,30,30,0.82); backdrop-filter: var(--glass-blur, blur(6px)); -webkit-backdrop-filter: var(--glass-blur, blur(6px)); border: 1px solid rgba(55,168,219,0.35); }
  :global(.wp-editor-popup) { padding: 10px; font-size: 13px; min-width: 190px; }
  /* Docked (helpers/missionEditorPopup.svelte.ts → placeEditor): off its marker, at the right edge of the free
     map area. `!important` against the position Leaflet keeps writing inline. */
  :global(.wp-editor-popup-container.wp-editor-docked) {
    position: absolute !important;
    top: var(--wpe-dock-top, 8px) !important;
    right: var(--wpe-dock-right, 8px) !important;
    left: auto !important;
    bottom: auto !important;
    transform: none !important;
    margin: 0 !important;
    z-index: 1000;
    cursor: auto;
  }
  :global(.wp-editor-docked .leaflet-popup-tip-container) { display: none; }
  /* The wrapper is drawn at the UI scale: it grows from the docked corner, and its height limit is a
     screen value. */
  :global(.wp-editor-docked .leaflet-popup-content-wrapper) {
    transform-origin: top right;
    max-height: calc(var(--wpe-dock-max-height, 80vh) / var(--ui-scale, 1));
    overflow-y: auto;
    overscroll-behavior: contain;
  }
  /* Negative margins cancel the 10px popup padding, so the sticky bars cover the scrolled fields edge to edge. */
  :global(.wp-editor-docked .wpe-header) { position: sticky; top: 0; z-index: 1; margin: -10px -10px 6px; padding: 10px 10px 4px; background: rgb(30, 30, 30); }
  :global(.wp-editor-docked .wpe-actions) { position: sticky; bottom: 0; margin: 6px -10px -10px; padding: 6px 10px 10px; background: rgb(30, 30, 30); }
  :global(.wpe-header) { display: flex; align-items: center; gap: 6px; font-weight: bold; font-size: 14px; color: #37a8db; margin-bottom: 6px; border-bottom: 1px solid #444; padding-bottom: 4px; }
  :global(.wpe-num) { flex-shrink: 0; }
  :global(.wpe-cmd-select) { flex: 1; background: #1e1e1e; color: #ccc; border: 1px solid #555; border-radius: 3px; padding: 2px 4px; font-size: 12px; font-weight: normal; cursor: pointer; color-scheme: dark; }
  :global(.wpe-cmd-select:focus) { border-color: #37a8db; outline: none; }
  :global(.wpe-type-name) { color: #888; font-weight: normal; font-size: 12px; margin-left: 4px; }
  :global(.wpe-row) { display: flex; align-items: center; gap: 6px; margin-bottom: 5px; }
  :global(.wpe-row label) { width: 52px; color: #888; font-size: 12px; flex-shrink: 0; }
  :global(.wpe-row input:not(.ns-input)) { background: #2a2a2a; color: #ccc; border: 1px solid #555; border-radius: 0; padding: 3px 4px; font-size: 13px; width: 52px; text-align: center; appearance: textfield; -moz-appearance: textfield; }
  :global(.wpe-row input:not(.ns-input)::-webkit-inner-spin-button), :global(.wpe-row input:not(.ns-input)::-webkit-outer-spin-button) { -webkit-appearance: none; margin: 0; }
  :global(.wpe-row input:not(.ns-input):focus) { border-color: #37a8db; outline: none; }
  :global(.wpe-coord-input) { width: 110px !important; text-align: right !important; }
  :global(.wpe-row select) { background: #2a2a2a; color: #ccc; border: 1px solid #555; border-radius: 3px; padding: 3px 4px; font-size: 13px; flex: 1; }
  :global(.wpe-toggle) { background: #2a2a2a; color: #ccc; border: 1px solid #555; border-radius: 3px; padding: 3px 8px; font-size: 12px; cursor: pointer; }
  :global(.wpe-toggle:hover) { background: #3a3a3a; }
  /* A ring, not a fill: red and the accent already mean selected and active. */
  :global(.mission-wp-noterrain) { outline: 3px solid #f39c12; outline-offset: 2px; border-radius: 50%; }
  :global(.mission-wp-jumperror) { outline: 3px dashed #d40000; outline-offset: 2px; border-radius: 50%; }
  :global(.wpe-unit) { color: #888; font-size: 12px; white-space: nowrap; }
  :global(.wpe-ua-row) { gap: 4px; }
  :global(.wpe-ua-btn) { padding: 2px 5px; border: 1px solid #555; border-radius: 3px; background: #2a2a2a; color: #777; cursor: pointer; font-size: 10px; font-weight: 600; transition: all 0.15s; }
  :global(.wpe-ua-btn.active) { background: #37a8db; color: #fff; border-color: #37a8db; }
  :global(.wpe-ua-btn:hover:not(.active)) { background: #3a3a3a; color: #ccc; }
  :global(.wpe-mod-section) { margin-top: 6px; padding-top: 5px; border-top: 1px dashed #555; }
  :global(.wpe-mod-header) { display: flex; align-items: center; justify-content: space-between; font-size: 12px; font-weight: 600; color: #e67e22; margin-bottom: 4px; }
  /* The danger look of the panel buttons (panel/Button.svelte), in the size of this popup. */
  :global(.wpe-mod-remove) { background: #2a2a2a; border: 1px solid #c0392b; border-radius: 3px; color: #e74c3c; cursor: pointer; font-size: 12px; padding: 2px 5px; line-height: 1; }
  :global(.wpe-mod-remove:hover) { background: rgba(192, 57, 43, 0.18); border-color: #e74c3c; color: #ff6b5b; }
  :global(.wpe-remove svg), :global(.wpe-mod-remove svg) { width: 1.2em; height: 1.2em; display: block; }
  :global(.wpe-add-mod) { margin-top: 4px; }
  :global(.wpe-add-mod select) { width: 100%; background: #2a2a2a; color: #888; border: 1px dashed #555; border-radius: 3px; padding: 3px 4px; font-size: 12px; cursor: pointer; }
  :global(.wpe-actions) { display: flex; gap: 4px; margin-top: 6px; padding-top: 4px; border-top: 1px solid #444; }
  :global(.wpe-actions button) { padding: 3px 10px; border: 1px solid #555; border-radius: 3px; background: #2a2a2a; color: #ccc; cursor: pointer; font-size: 13px; }
  :global(.wpe-actions button:hover:not(:disabled)) { background: #3a3a3a; }
  :global(.wpe-actions button:disabled) { opacity: 0.3; cursor: not-allowed; }
  :global(.wpe-remove) { margin-left: auto; border-color: #c0392b !important; color: #e74c3c !important; }
  :global(.wpe-remove:hover) { background: #c0392b !important; color: #fff !important; }
  :global(.wp-editor-popup select) { color-scheme: dark; }

  /* One control look for the whole editor: the flight-control height (--ctl-h) and the panels' field
     colours. Placed last: it overrides the rules above. */
  :global(.wp-editor-popup select),
  :global(.wp-editor-popup .wpe-toggle),
  :global(.wp-editor-popup .wpe-actions button),
  :global(.wp-editor-popup .wpe-adv-toggle),
  :global(.wp-editor-popup .wpe-row input:not(.ns-input)) {
    box-sizing: border-box;
    height: var(--ctl-h);
    background-color: #434343;
    border: 1px solid #555;
    border-radius: 4px;
    color: #e0e0e0;
    font-size: 12px;
  }
  :global(.wp-editor-popup select) { padding: 0 22px 0 8px; cursor: pointer; }
  :global(.wp-editor-popup select:focus),
  :global(.wp-editor-popup .wpe-row input:not(.ns-input):focus) { border-color: #37a8db; outline: none; }
  :global(.wp-editor-popup .wpe-cmd-select) { flex: 1; min-width: 0; font-weight: normal; }
  :global(.wp-editor-popup .wpe-add-mod select) { width: 100%; color: #b8b8b8; }
  :global(.wp-editor-popup .wpe-row input:not(.ns-input)) { padding: 0 8px; }
  :global(.wp-editor-popup .wpe-coord-input) { flex: 1; min-width: 0; width: auto !important; }
  :global(.wp-editor-popup .wpe-toggle) { min-width: 52px; padding: 0 10px; cursor: pointer; }
  :global(.wp-editor-popup .wpe-toggle.wpe-toggle-warn) { color: #f39c12; border-color: #f39c12; }
  :global(.wp-editor-popup .wpe-actions button) { min-width: 40px; padding: 0 10px; cursor: pointer; display: inline-flex; align-items: center; justify-content: center; }
  :global(.wp-editor-popup .wpe-toggle:hover),
  :global(.wp-editor-popup .wpe-actions button:hover:not(:disabled)),
  :global(.wp-editor-popup .wpe-adv-toggle:hover) { background-color: rgba(55, 168, 219, 0.18); border-color: rgba(55, 168, 219, 0.5); }
  :global(.wp-editor-popup .wpe-adv-toggle) { display: block; width: 100%; margin-top: 6px; padding: 0 8px; text-align: left; color: #9fd4ee; cursor: pointer; }
  :global(.wp-editor-popup .wpe-mod-remove) { box-sizing: border-box; width: var(--ctl-h); height: var(--ctl-h); display: inline-flex; align-items: center; justify-content: center; padding: 0; border-radius: 4px; }
  :global(.wp-editor-popup .wpe-ua-btn) { box-sizing: border-box; min-width: 30px; height: var(--ctl-h); border-radius: 4px; }
</style>
