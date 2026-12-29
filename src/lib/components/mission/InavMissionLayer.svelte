<!--
  SPDX-License-Identifier: GPL-3.0-or-later
  Copyright (C) 2026 Marc Hoffmann (b14ckyy)
-->

<!-- InavMissionLayer — INAV mission waypoints on the Leaflet map and their editor popup (InavWpEditor). -->
<script lang="ts">
  import { onDestroy } from 'svelte';
  import L from 'leaflet';
  import InavWpEditor from './InavWpEditor.svelte';
  import {
    mission, selectedWpIndex, selectedWpIndices,
    selectWpSingle, toggleWpSelection, clearWpSelection, editMode, showMission, replayActive, launchPoint,
    missionAddWp, missionUpdateWp, missionInsertWp, missionTranslateWps,
    getTotalWpCount, MAX_WAYPOINTS_TOTAL,
    type Waypoint, type Mission, type LaunchPoint, WpAction, hasLocation, isModifier, toDeg, fromDeg, altFromM,
    WP_ACTION_KEYS,
    tempEditWp, missionCount, activeMissionIndex, wpListPick,
  } from '$lib/stores/mission';
  import { startReference, startMarker } from '$lib/stores/startPoint';
  import { activeSurveyPattern } from '$lib/stores/surveyPattern.svelte';
  import { iconForWp, fbhDivIcon } from '$lib/helpers/missionIcons';
  import { MISSION_PATH_COLOR } from '$lib/helpers/missionIconPrimitives';
  import {
    paramLabel, wpTooltipHtml, bindWpTooltip, onMarkerClick, markerDrag, jumpConnector, nearestLeg, startConnector,
    panToEditorTarget, launchMarker, batchPopupSync, turnPreviewLines, type LayerSelection,
  } from '$lib/helpers/missionLayerShared';
  import { activeTurnSettings, turnPreviewDebug } from '$lib/stores/turnPreview';
  import { inavTurnPreview, turnPreviewApproximate, type TurnSettings } from '$lib/helpers/turnPreviewModels';
  import { isFlyByHome, hasOwnPosition, jumpTargetDisplayNum, inavEditorOwner } from '$lib/helpers/missionGeometry';
  import { transferRunning } from '$lib/stores/missionTransfer';
  import { activeWpNumber } from '$lib/stores/navStatus';
  import { wrapLng } from '$lib/utils/geo';
  import { requestMapAccess } from '$lib/stores/panelYield';
  import { aglTerrainGapsActive } from '$lib/stores/missionTerrain';
  import { jumpErrorsActive } from '$lib/stores/missionJumps';
  import { get } from 'svelte/store';
  import { settings } from '$lib/stores/settings';
  import type { InterfaceSettings } from '$lib/stores/settings';
  import { convertAltitude, convertSpeed } from '$lib/utils/units';
  import { inavWpDetailLines } from '$lib/helpers/missionWpDetails';
  import {
    newPopupState, renderEditorView, closeEditorPopup, deferWhileStepping, pressedInEditor, holdEditorOnScreen,
  } from '$lib/helpers/missionEditorPopup.svelte';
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
  let currentTurns = $state.raw<TurnSettings | null>(get(activeTurnSettings));

  // ── Start point: the "L" (stores/startPoint.ts) and the reference the connector, RTH and FBH legs end at ──
  // Declared before the store subscriptions below, which fire immediately on subscribe.
  // svelte-ignore state_referenced_locally
  const launch = launchMarker(map, () => $t('missionLayer.launchReference'), (p) => launchPoint.set({ lat: p.lat, lng: wrapLng(p.lng) }));
  let currentStartRef = $state<LaunchPoint | null>(null);

  const unsubMission = mission.subscribe(m => { currentMission = m; });
  const unsubSelIdx = selectedWpIndex.subscribe(i => { currentSelIdx = i; });
  const unsubSelSet = selectedWpIndices.subscribe(s => { currentSelSet = s; });
  const unsubEditMode = editMode.subscribe(e => { currentEditing = e; });
  const unsubShowMission = showMission.subscribe(v => { currentShowMission = v; });
  const unsubReplayActive = replayActive.subscribe(v => { currentReplayActive = v; });
  const unsubTurns = activeTurnSettings.subscribe(v => { currentTurns = v; });

  const unsubLaunch = startReference.subscribe(r => { currentStartRef = r && { lat: r.lat, lng: r.lon }; });
  const unsubStartMarker = startMarker.subscribe(launch.render);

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

  // svelte-ignore state_referenced_locally
  const missionGroup = L.layerGroup().addTo(map);
  let wpMarkers: L.Marker[] = [];
  /** By list index, for the live part of a group drag. */
  const locatedMarkers = new Map<number, L.Marker>();
  let flightPath: L.Polyline | undefined;
  let modifierLines: L.Polyline[] = [];
  let paramLabels: L.Marker[] = [];
  const popupState = newPopupState();
  // Read by the editor at its event time.
  const startRefNow = () => currentStartRef;
  const holdEditor = () => holdEditorOnScreen(popupState);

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

  function paramLabelLines(wp: Waypoint, modifiers: { wp: Waypoint; idx: number }[]): string[] {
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
    return lines;
  }

  /** The pattern generator and a running transfer leave the mission visible but not editable (no drag / popup /
   *  path-insert / map-add / batch edit). */
  const editLocked = () => activeSurveyPattern.isActive || $transferRunning;

  const selection: LayerSelection = {
    toggle: toggleWpSelection, clear: clearWpSelection, single: selectWpSingle, primary: () => currentSelIdx,
  };

  function renderMission(m: Mission, selIdx: number, editing: boolean) {
    const locked = editLocked();
    // View mode: only the panel's pencil opens an editor (of the waypoint the selected item hangs on).
    const popupOn = (editing || (selIdx >= 0 && $tempEditWp === selIdx)) && !locked;
    // A modifier or fly-by-home child is edited in the popup of the waypoint it hangs on: the popup is keyed by
    // that waypoint, so selecting one of its items keeps it open.
    const popupOwner = selIdx >= 0 ? inavEditorOwner(m.waypoints, selIdx) : -1;
    const keepPopup = popupOn && popupState.popup && popupOwner >= 0 && popupState.anchorKey === popupOwner;
    missionGroup.clearLayers();
    wpMarkers = []; modifierLines = []; paramLabels = [];
    markersByWpNumber.clear();
    locatedMarkers.clear();

    if (!keepPopup) closeEditorPopup(map, popupState);
    // In replay the mission follows the "Show Mission" toggle; in planning/live
    // a loaded mission is always shown.
    if ((currentReplayActive && !currentShowMission) || m.waypoints.length === 0) {
      if (import.meta.env.DEV) turnPreviewDebug.set([]);
      return;
    }

    // Launch → first waypoint connector (orange dashed, matching pattern turn legs).
    // Skipped when the first flight-path WP is Fly-by-Home — that first leg routes via
    // home anyway and is drawn as the FBH outbound leg below.
    const firstFp = m.waypoints.find(w => isFlightPathWp(w.action));
    const firstFpIsFbh = firstFp ? isFlyByHome(firstFp) : false;
    if (currentStartRef && !firstFpIsFbh) {
      const firstGeo = m.waypoints.find(w => hasLocation(w.action) && !(w.lat === 0 && w.lon === 0));
      if (firstGeo) {
        startConnector(missionGroup, [currentStartRef.lat, currentStartRef.lng], [toDeg(firstGeo.lat), toDeg(firstGeo.lon)]);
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
          icon, draggable: editing && !greyed && !locked, opacity: greyed ? 0.35 : 1.0,
          title: `WP${dn}: ${$t(WP_ACTION_KEYS[wp.action]) || 'Unknown'}`,
        }).addTo(missionGroup);
        markersByWpNumber.set(wp.number, [...(markersByWpNumber.get(wp.number) ?? []), marker]);

        // A marker at 0°/0° does not move with a group (the translation leaves it there); dragged itself, it moves alone.
        if (hasOwnPosition(wp)) locatedMarkers.set(i, marker);

        onMarkerClick(marker, editing, i, selection);
        if (editing && !locked) {
          markerDrag(marker, i, {
            selection: () => (hasOwnPosition(wp) ? get(selectedWpIndices) : null),
            markerFor: (j) => locatedMarkers.get(j),
            group: missionTranslateWps,
            single: (pos) => missionUpdateWp(i, { ...wp, lat: fromDeg(pos.lat), lon: fromDeg(wrapLng(pos.lng)) }),
          });
        }

        const modifiers = getModifiersForWp(m.waypoints, i);
        // A Fly-by-Home child sits right after this WP's modifiers and is edited as a nested section in this popup.
        const fbhIdx = i + 1 + modifiers.length;
        const fbhChild = (fbhIdx < m.waypoints.length && isFlyByHome(m.waypoints[fbhIdx]))
          ? { wp: m.waypoints[fbhIdx], idx: fbhIdx, num: displayNums.get(fbhIdx) ?? 0 }
          : null;
        const primaryForPopup = popupOwner === i;

        if (editing && !primaryForPopup && !greyed) {
          paramLabel(latLng, paramLabelLines(wp, modifiers)).addTo(missionGroup);
        }

        if (popupOn && primaryForPopup && !greyed) {
          const moveTargets = editing
            ? Array.from({ length: get(missionCount) }, (_, k) => k + 1).filter((n) => n !== get(activeMissionIndex))
            : [];
          renderEditorView(
            map, popupState, popupOwner, latLng, InavWpEditor,
            {
              wp, idx: i, displayNum: dn, modifiers, fbhChild, waypoints: m.waypoints, units: iface(),
              atLimit: getTotalWpCount() >= MAX_WAYPOINTS, moveTargets, startRef: startRefNow, onAnchorEdit: holdEditor,
            },
            {
              // Leaflet's autoPan only fits the popup into the map container, which spans the full window under
              // the panels: centred in the visible area ourselves, on creation only.
              popupOptions: { autoPan: false },
              onCreate: (_popup, ll) => panToEditorTarget(map, ll),
            },
          );
        }

        if (!editing) {
          // Hover (view mode): list every parameter — shared with the panel footer so they never drift.
          const detail = inavWpDetailLines(wp, $t, iface(), m.waypoints);
          const modNames = modifiers.map((mod) => $t(WP_ACTION_KEYS[mod.wp.action]));
          bindWpTooltip(marker, wpTooltipHtml(`WP${dn} ${$t(WP_ACTION_KEYS[wp.action])}`, detail, modNames));
        }
        wpMarkers.push(marker);
      }

      if (wp.action === WpAction.Jump && wp.p1 > 0) {
        const targetIdx = wp.p1 - 1;
        const sourceWp = findPreviousGeoWp(m.waypoints, i);
        const targetWp = m.waypoints[targetIdx];
        if (sourceWp && targetWp && hasLocation(targetWp.action)) {
          const src = L.latLng(toDeg(sourceWp.lat), toDeg(sourceWp.lon));
          const repeat = wp.p2 === -1 ? '∞' : wp.p2;
          const key = `${sourceWp.lat}_${sourceWp.lon}`;
          const stack = jumpBadgesBySource.get(key) ?? 0;
          const { line } = jumpConnector(
            missionGroup, src, L.latLng(toDeg(targetWp.lat), toDeg(targetWp.lon)),
            $t('missionLayer.jumpLineTooltip', { values: { target: jumpTargetDisplayNum(m.waypoints, wp.p1) || '?', label: `×${repeat}` } }),
            repeat, stack,
          );
          modifierLines.push(line);
          jumpBadgesBySource.set(key, stack + 1);
        }
      }

      if (wp.action === WpAction.Rth) {
        const sourceWp = findPreviousGeoWp(m.waypoints, i);
        if (sourceWp && currentStartRef) {
          const line = L.polyline([
            L.latLng(toDeg(sourceWp.lat), toDeg(sourceWp.lon)), L.latLng(currentStartRef.lat, currentStartRef.lng),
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

      const insertHandler = async (e: L.LeafletMouseEvent) => {
        L.DomEvent.stopPropagation(e);
        const clickLatLng = e.latlng;
        const leg = nearestLeg(fpPositions, clickLatLng, (s) => fpGreyed[s] || fpGreyed[s + 1] || fpBreakAfter.has(s));
        const bestInsertIdx = leg >= 0 ? fpIndices[leg + 1] : fpIndices.length;
        if (getTotalWpCount() < MAX_WAYPOINTS) {
          clearWpSelection(); // its indices would name other waypoints after the insert
          await missionInsertWp(bestInsertIdx, WpAction.Waypoint, fromDeg(clickLatLng.lat), fromDeg(wrapLng(clickLatLng.lng)), altFromM(get(settings).defaultWpAltitudeM));
          selectWpSingle(bestInsertIdx); // opens its editor
        }
      };

      for (const run of runs) {
        if (run.pts.length < 2) continue;
        if (run.greyed) {
          L.polyline(run.pts, { color: '#666', weight: editing ? 4 : 2, opacity: 0.4, dashArray: '6 4' }).addTo(missionGroup);
        } else {
          flightPath = L.polyline(run.pts, { color: MISSION_PATH_COLOR, weight: editing ? 6 : 3, opacity: 0.7 }).addTo(missionGroup);
          if (editing && !locked) flightPath.on('click', insertHandler);
        }
      }
    }

    const home = currentStartRef && { lat: currentStartRef.lat, lon: currentStartRef.lng };
    const corners = currentTurns ? inavTurnPreview(m.waypoints, home, currentTurns) : [];
    if (currentTurns) turnPreviewLines(missionGroup, corners, turnPreviewApproximate(currentTurns));
    if (import.meta.env.DEV) turnPreviewDebug.set(corners);

    // ── Fly-by-Home: ring around home + dashed inbound/outbound legs + house marker ──
    if (fbhEntries.length > 0 && currentStartRef) {
      const home = L.latLng(currentStartRef.lat, currentStartRef.lng);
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
          paramLabel(mid, paramLabelLines(wp, [])).addTo(missionGroup);
        }

        if (!editing) {
          const a = altDisp(wp.altitude / 100);
          bindWpTooltip(house, `WP${fe.dn} ${$t('mission.flagFbh')}<br>${a.value.toFixed(1)}${a.unit} ${altLabel(wp)}`);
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

  // svelte-ignore state_referenced_locally
  const batch = batchPopupSync(map, 'inav', {
    listPick: wpListPick, selection: () => currentSelSet, editing: () => currentEditing, blocked: editLocked,
    markerFor: markerForIdx,
  });

  function onMapClick(e: L.LeafletMouseEvent) {
    if (pressedInEditor(popupState)) return;
    if (!currentEditing) {
      // Outside edit mode a tap on empty map deselects the current waypoint.
      if (currentSelIdx >= 0 || currentSelSet.size > 0) clearWpSelection();
      return;
    }
    if (editLocked()) return;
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
  map.on('move zoomend', batch.place);

  $effect(() => {
    void currentStartRef; void currentSelSet; void currentShowMission; void currentReplayActive; void activeSurveyPattern.isActive; void $transferRunning;
    void currentTurns;
    // Read here, not only inside `render`: a deferred run reads nothing, and the effect would lose them.
    void currentMission; void currentSelIdx; void currentEditing; void $tempEditWp; void $missionCount;
    const render = () => { renderMission(currentMission, currentSelIdx, currentEditing); markNoTerrain(); markJumpErrors(); batch.sync(); };
    if (!deferWhileStepping(popupState, render)) render();
  });

  onDestroy(() => {
    unsubMission(); unsubSelIdx(); unsubSelSet(); unsubEditMode(); unsubShowMission(); unsubReplayActive(); unsubLaunch(); unsubStartMarker(); unsubActiveWp(); unsubNoTerrain(); unsubJumpErrors(); unsubTurns();
    launch.remove();
    map.off('click', onMapClick);
    map.off('zoomend', onMapZoomRerender);
    map.off('move zoomend', batch.place);
    closeEditorPopup(map, popupState);
    missionGroup.clearLayers();
    map.removeLayer(missionGroup);
  });
</script>
