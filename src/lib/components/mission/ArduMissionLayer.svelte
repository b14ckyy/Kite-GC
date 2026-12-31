<!--
  SPDX-License-Identifier: GPL-3.0-or-later
  Copyright (C) 2026 Marc Hoffmann (b14ckyy)
-->

<!-- ArduMissionLayer.svelte: the ArduPilot / PX4 mission on the 2D map and its editor popup (ArduWpEditor).
     Location commands are markers; the others are modifiers of the waypoint before them. -->
<script lang="ts">
  import { onDestroy, untrack } from 'svelte';
  import L from 'leaflet';
  import { derived, get } from 'svelte/store';
  import { wrapLng } from '$lib/utils/geo';
  import { requestMapAccess } from '$lib/stores/panelYield';
  import { t } from 'svelte-i18n';
  import { SvelteSet } from 'svelte/reactivity';
  import ArduWpEditor from './ArduWpEditor.svelte';
  import {
    arduMission, arduSelectedWpIndex, arduSelectedWpIndices, arduEditMode, arduVehicleClass,
    arduSelectWpSingle, arduToggleWpSelection, arduClearWpSelection,
    arduUpdateWp, arduAddWp, arduReplaceWps, arduTranslateWps, arduLaunchPoint, groupArduMission,
    MAV_CMD_NAV_WAYPOINT,
    MAV_FRAME_GLOBAL_RELATIVE_ALT,
    type ArduWaypoint, arduTempEditWp, arduWpListPick,
  } from '$lib/stores/missionArdupilot';
  import { activeSurveyPattern } from '$lib/stores/surveyPattern.svelte';
  import { transferLocksEditing } from '$lib/stores/missionTransfer';
  import {
    CMD,
    cmdName, cmdHasLocation, cmdStandaloneCoordinate, cmdIsLoiter, cmdIsTakeoff,
    cmdParams, paramValue, enumLabel, paramDisplay, paramUnit, type VehicleClass, type Firmware,
  } from '$lib/helpers/arduCommandCatalog';
  import { autopilotSystem, type AutopilotSystem } from '$lib/stores/autopilotContext';
  import { fcLoiterRadius } from '$lib/controllers/vehicleControl';
  import { showMission, replayActive } from '$lib/stores/missionView';
  import { arduWpDetailLines, arduAltShort } from '$lib/helpers/missionWpDetails';
  import {
    newPopupState, renderEditorView, moveEditorPopup, closeEditorPopup, deferWhileStepping, pressedInEditor, holdEditorOnScreen,
  } from '$lib/helpers/missionEditorPopup.svelte';
  import {
    paramLabel, wpTooltipHtml, bindWpTooltip, onMarkerClick, markerDrag, jumpConnector, nearestLeg, startConnector,
    panToEditorTarget, launchMarker, batchPopupSync, turnPreviewLines, terrainLegLines, type LayerSelection,
  } from '$lib/helpers/missionLayerShared';
  import { terrainLegModel } from '$lib/stores/terrainLegs';
  import { activeTurnSettings, turnPreviewDebug } from '$lib/stores/turnPreview';
  import { arduTurnPreview, turnPreviewApproximate, type TurnSettings } from '$lib/helpers/turnPreviewModels';
  import { iconForArduWp, arduTakeoffStandInSpec } from '$lib/helpers/missionIconsArdupilot';
  import { MISSION_PATH_COLOR, divIconFromSpec } from '$lib/helpers/missionIconPrimitives';
  import { settings } from '$lib/stores/settings';
  import { homePosition, type HomePosition } from '$lib/stores/home';
  import { activeWpNumber } from '$lib/stores/navStatus';
  import { arduTakeoffAnchor, arduTakeoffAnchorCoarse, arduTakeoffFallback } from '$lib/stores/arduTakeoffAnchor';
  import { startMarker, arduClimbOut } from '$lib/stores/startPoint';
  import type { StartMarker } from '$lib/helpers/startPoint';
  import { arduFollowsTerrain, arduRefLabel } from '$lib/helpers/arduAltRef';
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
  let currentTurns = $state.raw<TurnSettings | null>(get(activeTurnSettings));
  const unsubTurns = activeTurnSettings.subscribe(v => { currentTurns = v; });
  // A boolean: the FC's values change the 3D path, not the 2D pattern.
  const terrainLegsDrawn = derived(terrainLegModel, (m) => m != null);
  let currentTerrainLegs = $state(get(terrainLegsDrawn));
  const unsubTerrainLegs = terrainLegsDrawn.subscribe(v => { currentTerrainLegs = v; });
  // The turn at the first waypoint hangs on the take-off: redrawn when the anchor moves beyond 5 m, which the
  // in-place move does not do. Subscribed only while there are turns (the store follows every position update).
  let turnAnchor = $state.raw<ArduTakeoffAnchor | null>(null);
  $effect(() => {
    if (!currentTurns) return;
    return arduTakeoffAnchorCoarse.subscribe((a) => { turnAnchor = a; });
  });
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
  const popupState = newPopupState();
  // Open "Advanced" sections of the editor, for the layer's lifetime: they stay open from one waypoint to the next.
  const expandedAdv = new SvelteSet<string>();

  // The live take-off anchor (ArduPilot): a change of kind re-renders, a move only shifts the layers drawn
  // at it — a re-render per position update would take every marker off the map for a frame.
  let currentAnchor: ArduTakeoffAnchor | null = null;
  let lastAnchorKind = 'none';
  let anchorKind = $state('none');
  const anchorBound = {
    markers: [] as (L.Marker | L.Circle)[],
    lines: [] as { line: L.Polyline; ends: [boolean, boolean] }[],
    fp: [] as L.LatLng[], fpSlots: [] as number[], popup: false,
    // Rebuilt from `fp` after it moved: a terrain-following leg is several lines.
    redraws: [] as (() => void)[],
  };
  // A terrain-following leg is rebuilt, not moved: only after a real move of the anchor.
  const TERRAIN_LEG_REDRAW_M = 5;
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
    for (const r of anchorBound.redraws) r();
    if (anchorBound.popup) moveEditorPopup(popupState, ll);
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
  // svelte-ignore state_referenced_locally
  const launch = launchMarker(map, () => $t('missionLayer.launchReference'), (p) => arduLaunchPoint.set({ lat: p.lat, lon: wrapLng(p.lng) }));
  const unsubFallback = arduTakeoffFallback.subscribe(f => { currentFallback = f; });
  const unsubLaunch = startMarker.subscribe(m => { currentStartMarker = m; launch.render(m); });
  let currentClimbOut = $state<ClimbOutInput | null>(null);
  const unsubClimbOut = arduClimbOut.subscribe(c => { currentClimbOut = c; });

  // For the editor: read at its event time, with the anchor as it is then.
  const editorPosCtx = (wps: ArduWaypoint[]) => arduPosContext(currentSystem, wps, currentAnchor, currentFallback, currentClimbOut);
  const holdEditor = () => holdEditorOnScreen(popupState);

  /** Speed is no per-WP field in ArduPilot (DO_CHANGE_SPEED), so the edit-mode label leads with altitude. */
  function arduParamLabelLines(wp: ArduWaypoint, vehicle: VehicleClass): string[] {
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
    return lines;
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
  const editLocked = () => activeSurveyPattern.isActive || $transferLocksEditing;

  const selection: LayerSelection = {
    toggle: arduToggleWpSelection, clear: arduClearWpSelection, single: arduSelectWpSingle, primary: () => currentSelIdx,
  };

  function renderMission(wps: ArduWaypoint[], selIdx: number, editing: boolean, home: HomePosition, vehicle: VehicleClass, activeWp: number, anchor: ArduTakeoffAnchor | null) {
    const groups = groupArduMission(wps);
    const selGroup = groups.find(g => g.anchorIdx === selIdx || g.modifiers.some(m => m.idx === selIdx)) ?? null;
    const modsByAnchor = new Map(groups.filter((g) => g.anchor).map((g) => [g.anchorIdx, g.modifiers]));

    missionGroup.clearLayers(); // markers/lines only — the editor popup is a separate map layer
    markersByIdx.clear();
    anchorBound.markers = []; anchorBound.lines = []; anchorBound.fpSlots = []; anchorBound.redraws = []; anchorBound.popup = false;
    if (wps.length === 0 || missionHidden()) {
      closeEditorPopup(map, popupState);
      if (import.meta.env.DEV) turnPreviewDebug.set([]);
      return;
    }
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

        onMarkerClick(marker, editing, i, selection);
        if (draggable) {
          // Registered before `markerDrag`: `draggedMarker` is clear when its store write runs.
          marker.on('dragstart', () => { draggedMarker = marker; });
          marker.on('dragend', () => { draggedMarker = null; });
          markerDrag(marker, i, {
            // A marker at 0°/0° is no part of a group move (the translation skips it): dragged, it moves alone.
            selection: () => (editing && !(latLng.lat === 0 && latLng.lng === 0) ? get(arduSelectedWpIndices) : null),
            markerFor: (j) => markersByIdx.get(j),
            group: arduTranslateWps,
            single: (pos) => {
              // ArduPilot does not fly to it: the drag moves the start point, the mission stays as it is.
              if (startPoint) { arduLaunchPoint.set({ lat: pos.lat, lon: wrapLng(pos.lng) }); return; }
              const cur = get(arduMission)[i];
              if (cur) arduUpdateWp(i, { ...cur, lat: Math.round(pos.lat * 1e7), lon: Math.round(wrapLng(pos.lng) * 1e7) });
            },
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

        const modNames = (modsByAnchor.get(i) ?? []).map((m) => cmdName(m.wp.command));
        if (!editing) {
          // Hover (view mode): list every parameter — shared with the panel footer so they never drift.
          const detail = arduWpDetailLines(wp, $t, firmware, vehicle, units);
          bindWpTooltip(marker, wpTooltipHtml(`WP${displayNum} ${cmdName(wp.command)}`, detail, modNames));
        }

        // Not on the selected WP: its editor popup shows the same values.
        if (editing && hasLoc && i !== selIdx) {
          const lines = [...arduParamLabelLines(wp, vehicle), ...modNames.map((n) => `⮐ ${n}`)];
          const label = paramLabel(latLng, lines).addTo(missionGroup);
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
            ? $t('missionLayer.jumpLineTooltip', { values: { target: wp.param1, label: `×${repeat}` } })
            : $t('missionLayer.jumpTagLineTooltip', { values: { tag: wp.param1, label: `×${repeat}` } });
          const stack = jumpBadgesBySource.get(prevLocIdx) ?? 0;
          const { line: jumpLine, badge } = jumpConnector(missionGroup, src, dst, label, repeat, stack);
          if (anchored(prevLocIdx) || anchored(targetLocIdx)) {
            anchorBound.lines.push({ line: jumpLine, ends: [anchored(prevLocIdx), anchored(targetLocIdx)] });
          }
          if (anchored(prevLocIdx)) anchorBound.markers.push(badge);
          jumpBadgesBySource.set(prevLocIdx, stack + 1);
        }
      }
    }

    if (fpPositions.length > 1) {
      const insertOnPath = (e: L.LeafletMouseEvent) => {
        L.DomEvent.stopPropagation(e);
        const leg = nearestLeg(fpPositions, e.latlng);
        const bestInsertIdx = leg >= 0 ? (fpWpIndices[leg + 1] ?? wps.length) : wps.length;
        const updated = [...wps];
        updated.splice(bestInsertIdx, 0, newWaypointAt(e.latlng));
        arduReplaceWps(updated);
        arduSelectWpSingle(bestInsertIdx);
      };

      // A take-off end is an estimate, except a PX4 plane's: there the path starts at the start reference.
      const looseEnd = (k: number) => cmdIsTakeoff(wps[k]?.command) && !isClimbOutTakeoff(k, ctx);
      for (let s = 0; s < fpPositions.length - 1; s++) {
        const loose = looseEnd(fpWpIndices[s]) || looseEnd(fpWpIndices[s + 1]);
        const style: L.PolylineOptions = {
          color: MISSION_PATH_COLOR, weight: editing ? 6 : 3, opacity: 0.7,
          ...(loose ? { dashArray: '8 6' } : {}),
        };
        const ends: [boolean, boolean] = [anchored(fpWpIndices[s]), anchored(fpWpIndices[s + 1])];
        if (currentTerrainLegs && arduFollowsTerrain(wps[fpWpIndices[s + 1]], currentSystem)) {
          const click = editing && !locked ? insertOnPath : undefined;
          let parts = terrainLegLines(missionGroup, fpPositions[s], fpPositions[s + 1], style, click);
          if (ends[0] || ends[1]) {
            let drawn = [fpPositions[s], fpPositions[s + 1]];
            anchorBound.redraws.push(() => {
              const now = [anchorBound.fp[s], anchorBound.fp[s + 1]];
              if (now.every((ll, j) => ll.distanceTo(drawn[j]) <= TERRAIN_LEG_REDRAW_M)) return;
              for (const p of parts) missionGroup.removeLayer(p);
              parts = terrainLegLines(missionGroup, now[0], now[1], style, click);
              drawn = now;
            });
          }
          continue;
        }
        const leg = L.polyline([fpPositions[s], fpPositions[s + 1]], style).addTo(missionGroup);
        if (editing && !locked) leg.on('click', insertOnPath);
        if (ends[0] || ends[1]) anchorBound.lines.push({ line: leg, ends });
      }
    }
    const start = currentStartMarker && { lat: currentStartMarker.lat, lon: currentStartMarker.lon };
    const corners = currentTurns ? arduTurnPreview(wps, ctx, start, currentTurns) : [];
    if (currentTurns) turnPreviewLines(missionGroup, corners, turnPreviewApproximate(currentTurns));
    if (import.meta.env.DEV) turnPreviewDebug.set(corners);
    anchorBound.fp = fpPositions;
    markNoTerrain();
    // Planned start → first location (orange dashed, as on INAV).
    if (currentStartMarker && fpPositions.length > 0) {
      startConnector(missionGroup, [currentStartMarker.lat, currentStartMarker.lon], fpPositions[0]);
    }

    // Editor popup for the selected group, anchored on its primary waypoint; in view mode only after the
    // panel's pencil.
    const popupOn = editing || (selIdx >= 0 && $arduTempEditWp === selIdx);
    const anchorLatLng = popupOn && selGroup?.anchor ? wpDisplayLatLng(selGroup.anchorIdx, wps, ctx) : null;
    if (popupOn && !locked && selGroup?.anchor && anchorLatLng) {
      const g = selGroup;
      anchorBound.popup = anchored(g.anchorIdx);
      renderEditorView(
        map, popupState, g.anchorIdx, anchorLatLng, ArduWpEditor,
        { group: g, groups, vehicle, firmware, system: currentSystem, units, expandedAdv, posCtx: editorPosCtx, onAnchorEdit: holdEditor },
        {
          // Leaflet's autoPan only fits the popup into the map container, which spans the full window under
          // the panels: centred in the visible area ourselves, on creation only.
          popupOptions: { maxWidth: 330, minWidth: 230, autoPan: false },
          onCreate: (_popup, ll) => panToEditorTarget(map, ll),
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

  // svelte-ignore state_referenced_locally
  const batch = batchPopupSync(map, 'ardu', {
    listPick: arduWpListPick, selection: () => currentSelSet, editing: () => currentEditing,
    blocked: () => missionHidden() || editLocked(), markerFor: markerForIdx,
  });

  function onMapClick(e: L.LeafletMouseEvent) {
    if (missionHidden() || pressedInEditor(popupState)) return;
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
  map.on('move zoomend', batch.place);

  $effect(() => {
    void activeSurveyPattern.isActive; void $transferLocksEditing; // re-render when the edit lock flips
    void currentSelSet; // re-render when the multi-selection changes (red icons follow set membership)
    // Read here, not only inside `render`: a deferred run reads nothing, and the effect would lose them.
    void currentWps; void currentSelIdx; void currentEditing; void currentVehicle; void firmware; void $arduTempEditWp; void $fcLoiterRadius;
    void currentSystem; void anchorKind; void currentFallback; void currentStartMarker; void currentClimbOut;
    void currentShowMission; void currentReplayActive; void units; void currentTurns; void currentTerrainLegs;
    if (currentTurns) void turnAnchor;
    const render = () => { renderMission(currentWps, currentSelIdx, currentEditing, untrack(() => currentHome), currentVehicle, currentActiveWp, currentAnchor); batch.sync(); };
    if (!deferWhileStepping(popupState, render)) render();
  });

  onDestroy(() => {
    unsubMission(); unsubSelIdx(); unsubSelSet(); unsubEditMode(); unsubHome(); unsubVehicle(); unsubActiveWp(); unsubNoTerrain(); unsubSystem(); unsubAnchor(); unsubFallback(); unsubLaunch(); unsubClimbOut(); unsubShowMission(); unsubReplayActive(); unsubTurns(); unsubTerrainLegs();
    launch.remove();
    map.off('click', onMapClick);
    map.off('move zoomend', batch.place);
    closeEditorPopup(map, popupState);
    missionGroup.clearLayers();
    map.removeLayer(missionGroup);
  });
</script>
