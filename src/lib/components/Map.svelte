<!--
  SPDX-License-Identifier: GPL-3.0-or-later
  Copyright (C) 2026 Marc Hoffmann (b14ckyy)
-->

<script module lang="ts">
  // Module scope, so it survives a remount: the playback track last auto-framed (fitBounds) — a track is
  // framed only once, on its first load from the DB.
  let lastPlaybackTrackKey = '';
</script>

<script lang="ts">
  import MapModeIcon from '$lib/components/MapModeIcon.svelte';
  import { onMount, onDestroy, mount, unmount, untrack, tick } from "svelte";
  import L from "leaflet";
  import { outlinedRun, trackCasing, trackChunk, TRACK_OPACITY, TRAIL_CHUNK } from "$lib/helpers/trackOutline";
  import "leaflet/dist/leaflet.css";
  import { settings } from "$lib/stores/settings";
  import { telemetry, allTelemetry, type TelemetryData } from "$lib/stores/telemetry";
  import { vehicles, activeVehicleId, type VehicleSummary } from "$lib/stores/vehicles";
  import { selectedVehicleIds, toggleSelected, setSelected } from "$lib/stores/fleetSelection";
  import { fleetEnabled } from "$lib/stores/fleetMode";
  import { switchVehicle } from "$lib/controllers/connectionController";
  import { matchActiveMode } from "$lib/helpers/mavModes";
  import { vehicleColor } from "$lib/helpers/vehicleColors";
  import type { MapView2d } from "$lib/helpers/mapViewMatch";
  import { safehomeWorking, isSafehomeEmpty, setSafehomePosition } from "$lib/stores/safehome";
  import {
    geozoneWorking, geozoneEditing, geozoneMissionResult, GEOZONE_SHAPE_CIRCULAR,
    setGeozoneVertex, insertGeozoneVertex, removeGeozoneVertex, setGeozoneRadius,
  } from "$lib/stores/geozone";
  import { geozonePathStyle, geozoneRadiusM, geozoneColor } from "$lib/helpers/geozoneStyle";
  import {
    fenceWorking, fenceEditing, FENCE_SHAPE_CIRCLE,
    setFenceVertex, insertFenceVertex, removeFenceVertex, setFenceRadius,
  } from "$lib/stores/fence";
  import { fencePathStyle, fenceRadiusM, fenceColor } from "$lib/helpers/fenceStyle";
  import {
    rallyWorking, rallyEditing, setRallyPoint, setRallyAlt,
  } from "$lib/stores/rally";
  import { MIN_FIX_SATELLITES } from "$lib/helpers/telemetry";
  import { get } from "svelte/store";
  import { MAP_PROVIDERS, type MapProvider } from "$lib/config/mapProviders";
  import { cachedTileLayer, providerLayerOptions } from "$lib/cache/CachedTileLayer";
  import { initTileCache } from "$lib/cache/tileCache";
  import { isWebKitGtk, isAndroid, hasCustomMaps } from "$lib/platform";
  import { watchMapProvider } from "$lib/stores/customMaps";
  import { onMapFocus, type MapFocusRequest } from "$lib/stores/mapFocus";
  import { reportVehicleOnMap } from "$lib/stores/vehicleOnMap";
  import {
    SEARCH_POINT_ZOOM_2D, SEARCH_MAX_ZOOM_2D, SEARCH_FIT_PAD_PX,
    SEARCH_PIN_SHOW_MS, SEARCH_PIN_FADE_MS, SEARCH_PIN_SVG,
  } from "$lib/config/mapSearch";
  import CustomMapCoverageLayer from "./CustomMapCoverageLayer.svelte";
  import CustomShapesLayer, { type CustomHit } from "./CustomShapesLayer.svelte";
  import { homePosition, homeMarkerShown, vehicleHomes, type VehicleHome } from "$lib/stores/home";
  import { arduTakeoffStandIn, arduTakeoffAnchor, arduTakeoffFallback } from "$lib/stores/arduTakeoffAnchor";
  import { startMarker } from "$lib/stores/startPoint";
  import { arduPosContext, arduItemPos, arduMarkerPos, arduMissionPoints } from "$lib/helpers/arduTakeoffAnchor";
  import { vehicleSystem } from "$lib/helpers/fleetStatus";
  import { editMode, geoWaypoints, replayActive, toDeg, selectedWpIndex, mission, setWpSelection } from "$lib/stores/mission";
  import { hasOwnPosition } from "$lib/helpers/missionGeometry";
  import { autopilotSystem } from "$lib/stores/autopilotContext";
  import { arduMission, arduVehicleClass, arduEditMode, detectVehicleClass, arduMissionsByVehicle, arduSetWpSelection, arduSelectedWpIndex, type ArduWaypoint } from "$lib/stores/missionArdupilot";
  import { activeSurveyPattern } from "$lib/stores/surveyPattern.svelte";
  import { guidedActive, guidedTarget, guidedTargets, activeMode, guidedParams, fcLoiterRadius, type GuidedParams } from "$lib/controllers/vehicleControl";
  import { guidedClickArmed, mapClickOwnedByEditor, guidedTargetMultirotor, sendGuidedTarget } from "$lib/controllers/guidedClick";
  import GuidedTargetForm from "$lib/components/control/GuidedTargetForm.svelte";
  import { cmdHasLocation } from "$lib/helpers/arduCommandCatalog";
  import { connection, linkHasMsp } from "$lib/stores/connection";
  import { frameMissionSignal, frameFleetSignal, onWaypointFocus, type WaypointFocus } from "$lib/stores/mapCamera";
  import { coveredEdges } from "$lib/helpers/missionEditorPopup.svelte";
  import { panelDockRight } from "$lib/stores/panelDock";
  import { requestFrame, cancelFrame } from "$lib/helpers/frameLimiter";
  import { holdRepeat } from "$lib/helpers/holdRepeat";
  import { destinationPoint, haversineDistance } from "$lib/utils/geo";
  import { buildApproachGeometry } from "$lib/helpers/autolandGeometry";
  import MissionLayer from "./mission/MissionLayer.svelte";
  import SurveyPatternLayer from "./mission/SurveyPatternLayer.svelte";
  import TerrainCursorLayer from "./terrain/TerrainCursorLayer.svelte";
  import RfRayLayer from "./terrain/RfRayLayer.svelte";
  import type { TelemetryRecord } from "$lib/stores/flightlog";
  import {
    segmentTrackByFlightMode,
    segmentTrackByAltitude,
    segmentTrackBySpeed,
    segmentTrackBySignal,
    segmentTrackByAgl,
    getNavStateColor,
    type TrackColorMode,
    type TrackSegment,
  } from "$lib/helpers/trackColors";
  import type { TrackAgl } from "$lib/helpers/trackAgl";
  import { modeColor, guidedTargetOf } from "$lib/helpers/flightModeRegistry";
  import { PLATFORM_GENERIC, type PlatformType, type UavModelOverride } from "$lib/helpers/uavIcons";
  import { resolveModelKind, modelUri } from "$lib/helpers/uavModels";
  import { loadUavMesh, type UavMesh } from "$lib/helpers/uavMesh";
  import { renderUavTopDown, FIT as MODEL_FIT } from "$lib/helpers/uavTopDown";
  import { toTelemetryData } from "$lib/adapters/telemetryAdapter";
  import { sunAltitudeDeg, cesiumLikeBrightness } from "$lib/utils/sun";
  import { ensureUserLocation, resolveUserLocation, userGeoLocation } from "$lib/helpers/userLocation";
  import { isMobile } from "$lib/platform";
  import { radarVehicles, radarSelection, enrichList, type RadarSnapshot, type EnrichedVehicle } from "$lib/stores/radarTracking";
  import { radarAlertLevels, type AlertLevel } from "$lib/controllers/radarAlerts";
  import { gcsLocation, gcsAccuracyM, gcsWatchPaused, setGcsManual } from "$lib/stores/gcsLocation";
  import { aeroData, aeroFocus, aeroSelected, selectAirspace, aeroDebug, type AeroDebugRow, type AeroPoint, type Airspace } from "$lib/stores/airspace";
  import { airspaceStyle, aeroPointIconHtml, aeroPointInfo, airspaceMinZoom, airportMinZoom, obstacleMinZoom, RC_MIN_ZOOM, airspaceContainsPoint, airspaceIsRelevant, isAirspaceHidden, airspaceKeepsZoomRule, airspaceExtentKm, OBSTACLE_ICON_PX } from "$lib/helpers/airspaceStyle";
  import { type RadarMapSettings, type GcsMode } from "$lib/stores/settings";
  import { openContextMenu } from "$lib/stores/contextMenu";
  import { t } from "svelte-i18n";
  import { contactColor, ffContactColor, contactVisibleOnMap, relevanceFactor } from "$lib/helpers/radarMap";
  import { pickShape, buildContactIconHtml } from "$lib/helpers/radarIcons";
  import { installUprightOverlays } from "$lib/helpers/leafletUpright";
  import { convertAltitude, convertSpeed, convertDistance, convertVerticalSpeed, formatConverted, speedDigits } from "$lib/utils/units";

  // Heading-up: markers, popups and tooltips counter-rotate about their anchor (see leafletUpright.ts).
  installUprightOverlays();

  let {
    playbackTrack = [],
    playbackPoint = null,
    nightMode2D = 'off',
    trackColorMode = 'flightmode' as TrackColorMode,
    playbackAgl = null,
    platformType = PLATFORM_GENERIC as PlatformType,
    modelOverride = 'auto' as UavModelOverride,
    uiScale = 1,
    fcVariant = 'INAV',
    mapViewMode = '2d' as '2d' | '3d',
    onToggleMapView,
    miniControls = false,
    viewMode = $bindable<'free' | 'follow' | 'heading-follow' | 'fleet'>('free'),
    vehiclePresent = false,
    centerInsetRight = 0,
    centerInsetBottom = 0,
    radarActive = false,
    radarMapSettings = null,
    radarReference = null,
    radarRefAltM = null,
  }: {
    playbackTrack?: TelemetryRecord[];
    playbackPoint?: TelemetryRecord | null;
    /** 2D imagery night dimming: off / auto (sun below horizon) / on. */
    nightMode2D?: 'off' | 'auto' | 'on';
    trackColorMode?: TrackColorMode;
    /** AGL of `playbackTrack`, null while it is loading or without terrain. */
    playbackAgl?: TrackAgl | null;
    platformType?: PlatformType;
    modelOverride?: UavModelOverride;
    uiScale?: number;
    fcVariant?: string;
    mapViewMode?: '2d' | '3d';
    onToggleMapView?: () => void;
    /** Mini-map mode (in the video frame): hide the 2D/3D + view-mode buttons, keep zoom only. */
    miniControls?: boolean;
    /** 2D follow state, lifted so it persists across 2D↔3D remounts (bound by the parent). */
    viewMode?: 'free' | 'follow' | 'heading-follow' | 'fleet';
    /** The vehicle marker is on the map (the parent's view of stores/vehicleOnMap): the follow modes need it. */
    vehiclePresent?: boolean;
    /** Width (css px) of an overlay covering the map's RIGHT edge (phone widget column, Dev-Docs
     *  active/PHONE_UI.md): the map runs on underneath, but every "centre" (follow, heading-up pivot, explicit
     *  centring) refers to the uncovered area; the corner controls move left by it. */
    centerInsetRight?: number;
    /** Height (css px) of an overlay on the map's BOTTOM edge (the phone's bottom widget slots,
     *  PHONE_BOTTOM_WIDGETS.md B7): every centre moves up by half of it, like `centerInsetRight`. */
    centerInsetBottom?: number;
    /** Radar master enable (renders nothing when off). */
    radarActive?: boolean;
    /** Map rendering controls for radar contacts, or null to render none. */
    radarMapSettings?: RadarMapSettings | null;
    /** Distance/bearing reference (UAV valid-fix else GCS), for enrichment. */
    radarReference?: { lat: number; lon: number } | null;
    /** Reference altitude (m) for the relative-altitude colour scale, or null (→ absolute fallback). */
    radarRefAltM?: number | null;
  } = $props();

  // ── UAV model marker (top-down canvas render of the same .glb used in 3D) ── a persistent <canvas>, so
  // there is no toDataURL/setIcon churn; redrawn only on a changed tilt (see modelDrawn).
  let uavMesh: UavMesh | null = null;
  let uavMeshToken = 0;                       // guards out-of-order async loads
  const MODEL_REAL_SPAN_M = 14;              // real-world span the model represents (zoom-scaled)
  const MODEL_MIN_PX = 108, MODEL_MAX_PX = 216;
  const MODEL_TINT = 0; // no mode tint on the model (same as 3D); the trail carries the mode colour

  $effect(() => {
    const kind = resolveModelKind(platformType, modelOverride);
    const token = ++uavMeshToken;
    loadUavMesh(modelUri(kind)).then((m) => {
      if (token !== uavMeshToken) return;
      uavMesh = m;
      modelDrawn = null; // the tilt gate knows nothing of the mesh
      applyFollowFrame();
    }).catch(() => { /* keep the previous mesh / fallback dot */ });
  });

  function hexToRgb01(hex: string): [number, number, number] {
    const h = hex.replace('#', '');
    return [parseInt(h.slice(0, 2), 16) / 255, parseInt(h.slice(2, 4), 16) / 255, parseInt(h.slice(4, 6), 16) / 255];
  }
  /** Share of the visible map height a model's span may take: uncapped it fills a mini map (window, widget
   *  tile). The icon is larger than the model by 1 / MODEL_FIT. */
  const MODEL_MAX_VIEW_SHARE = 0.25;
  /** Height of the wrapper (in heading-up the map itself is an oversized square), kept by its ResizeObserver:
   *  reading layout here would force one per fleet marker and telemetry update. */
  let viewH = 0;
  function modelSizePx(lat: number): number {
    if (!map) return MODEL_MIN_PX;
    const mpp = 156543.03392 * Math.cos(lat * Math.PI / 180) / Math.pow(2, map.getZoom());
    const size = Math.max(MODEL_MIN_PX, Math.min(MODEL_MAX_PX, MODEL_REAL_SPAN_M / mpp)) * (uiScale || 1);
    return Math.round(viewH > 0 ? Math.min(size, (viewH * MODEL_MAX_VIEW_SHARE) / MODEL_FIT) : size);
  }
  $effect(() => { uiScale; if (map) onZoomEnd(); });
  function makeModelIcon(size: number): L.DivIcon {
    return L.divIcon({
      className: 'uav-model-icon',
      html: `<canvas class="uav-model-canvas" width="${size}" height="${size}" style="display:block"></canvas>`,
      iconSize: [size, size], iconAnchor: [size / 2, size / 2],
    });
  }
  /** Software raster, the expensive step of a follow frame: call it only behind the modelDrawn gate. */
  function drawModel(marker: L.Marker | undefined, heading: number, pitch: number, roll: number, color: string) {
    const cv = marker?.getElement()?.querySelector('canvas') as HTMLCanvasElement | null;
    const ctx = cv?.getContext('2d');
    if (!cv || !ctx) return;
    if (!uavMesh) { // fallback dot until the mesh loads
      ctx.clearRect(0, 0, cv.width, cv.height);
      ctx.fillStyle = color; ctx.beginPath(); ctx.arc(cv.width / 2, cv.height / 2, 6, 0, 2 * Math.PI); ctx.fill();
      return;
    }
    renderUavTopDown(ctx, uavMesh, cv.width, heading, pitch, roll, hexToRgb01(color), MODEL_TINT);
  }
  let modelPx = 0;
  function onZoomEnd() {
    const lat = followCurrent?.lat ?? 0;
    modelPx = modelSizePx(lat);
    for (const mk of [uavMarker, playbackMarker]) mk?.setIcon(makeModelIcon(modelPx));
    modelDrawn = null; // new canvas
    applyFollowFrame();
    updateFleet(); // fleet model markers are zoom-sized too
  }

  // A redraw is the one paint of a follow frame, so the model is drawn nose-up and redrawn only when the
  // tilt moved by a step; the heading is a rotation of the finished canvas, which costs no paint.
  const MODEL_TILT_STEP_DEG = 5;
  let modelDrawn: { marker: L.Marker; color: string; pitch: number; roll: number } | null = null;
  function turnModel(marker: L.Marker, heading: number) {
    const cv = marker.getElement()?.querySelector('canvas');
    // Rounded the way the style reads back ("90deg", not "90.0deg"), or the comparison never matches.
    const turn = `rotate(${Math.round(heading * 10) / 10}deg)`;
    if (cv && cv.style.transform !== turn) cv.style.transform = turn;
  }

  const ARMING_FLAG_ARMED = 2;
  const MIN_TRAIL_DIST = 1; // meters — don't add trail point if moved less

  // Reject null island AND its immediate neighbourhood (~111 m): the FC briefly reports a near-0,0
  // position before a real fix/origin (ArduPilot especially), which otherwise leaks into the pre-arm
  // track + the go-to-UAV camera jump. Requiring BOTH components ~0 keeps real equator/meridian flights.
  function isValidGpsCoordinate(lat: number, lon: number): boolean {
    return Number.isFinite(lat)
      && Number.isFinite(lon)
      && lat >= -90
      && lat <= 90
      && lon >= -180
      && lon <= 180
      && !(Math.abs(lat) < 0.001 && Math.abs(lon) < 0.001);
  }

  let mapContainer: HTMLDivElement;
  let mapResizeObs: ResizeObserver | undefined;
  let map = $state<L.Map | undefined>(undefined);
  let uavMarker: L.Marker | undefined;
  let unsubTelemetry: (() => void) | undefined;
  let unsubSettings: (() => void) | undefined;
  let unsubFrameMission: (() => void) | undefined;
  let unsubWpFocus: (() => void)[] = [];
  let unsubConnForJump: (() => void) | undefined;

  // Active tile layers (base + overlays)
  let currentBase: L.TileLayer | undefined;
  let currentOverlays: L.TileLayer[] = [];

  // ── Night dimming (2D imagery) ──────────────────────────────────────
  // Cesium darkens its globe's night side to ×0.3 brightness (GlobeFS: lambert*0.9 +
  // vertexShadowDarkness 0.3 → floor 0.3). We mirror that on the Leaflet imagery only.
  let nightDimFactor = 1.0;                    // current applied imagery brightness (1 = none)
  let nightTimer: ReturnType<typeof setInterval> | undefined; // auto re-check (live time drift)
  let unsubUserGeo: (() => void) | undefined;  // recompute when OS geolocation resolves
  let unsubGeoCenter: (() => void) | undefined; // mobile-only one-shot: center map on first OS fix

  // Flight trail: finished lines (casing + colour per chunk, in drawing order) and the growing chunk.
  let trailSegments: L.Polyline[] = [];
  let trailCurrentColor = '';
  let trailCurrentPositions: L.LatLng[] = [];
  let activeTrailLine: L.Polyline | undefined;
  let activeTrailCasing: L.Polyline | undefined;
  function closeActiveTrail() {
    if (!activeTrailLine) return;
    if (activeTrailCasing) trailSegments.push(activeTrailCasing);
    trailSegments.push(activeTrailLine);
    activeTrailLine = undefined;
    activeTrailCasing = undefined;
  }
  // Pre-arm trail: a thin plain black line of GPS movement while DISARMED
  // (monitoring only). Cleared on arm; the colored flight trail takes over.
  let preArmTrailLine: L.Polyline | undefined;
  let preArmPositions: L.LatLng[] = [];

  // ── Per-vehicle trail ownership ── the live trail variables belong to ONE vehicle (`trailOwner`). On a switch its
  // lines are parked in `trailStash` (never fed by another vehicle); the new owner's come back, so the arm-edge clear
  // still removes them, and the smoother resets unless the last link went while armed.
  interface TrailState { segments: L.Polyline[]; preArms: L.Polyline[]; wasArmed: boolean }
  const trailStash = new Map<string, TrailState>();
  let trailOwner: string | null = null;
  function switchTrailOwner(next: string | null) {
    if (next === trailOwner) return;
    const leftArmed = wasArmed;
    if (trailOwner) {
      closeActiveTrail();
      const prev = trailStash.get(trailOwner);
      trailStash.set(trailOwner, {
        segments: [...(prev?.segments ?? []), ...trailSegments],
        preArms: [...(prev?.preArms ?? []), ...(preArmTrailLine ? [preArmTrailLine] : [])],
        wasArmed,
      });
    }
    trailOwner = next;
    const st = next ? trailStash.get(next) : undefined;
    trailSegments = st ? [...st.segments] : [];
    if (next && st) trailStash.set(next, { ...st, segments: [] }); // segments now live in the variables again
    activeTrailLine = undefined;
    activeTrailCasing = undefined;
    trailCurrentPositions = [];
    trailCurrentColor = '';
    preArmTrailLine = undefined; // the old pre-arm line stays parked; a new one starts here
    preArmPositions = [];
    wasArmed = st?.wasArmed ?? false;
    turnRateDegS = 0; prevCog = null; turnArcShown = false;
    // The last link went while armed: the pose stays, so the model keeps standing at its last position.
    if (next === null && leftArmed) return;
    followTarget = null; followCurrent = null;
    dropUavMarker();
  }
  /** Drop every parked layer of `id` (vehicle lost / new session). */
  function dropStashedTrail(id: string) {
    const st = trailStash.get(id);
    if (!st) return;
    for (const l of [...st.segments, ...st.preArms]) { try { map?.removeLayer(l); } catch { /* gone */ } }
    trailStash.delete(id);
  }
  let playbackLayerGroup: L.LayerGroup | undefined;
  let playbackMarker: L.Marker | undefined;

  // ── Direction lines (HDG / COG / turn arc) ── colours match the compass widget. Elements of ONE marker at
  // the aircraft, fed from the smoothed follow state: a follow frame only moves and turns them. A map-sized
  // canvas or SVG changed per follow frame costs the GPU its whole area per frame.
  let dirMarker: L.Marker | undefined;
  let dirEls: { root: HTMLElement; hdg: HTMLElement[]; cog: HTMLElement[]; arc: SVGSVGElement; arcPaths: SVGPathElement[] } | undefined;
  // What is written to the elements, so an unchanged value writes no style.
  let dirDrawn = { shown: false, hdgLen: '', hdgRot: '', cogLen: '', cogRot: '', arcD: '', arcRot: '' };
  const DIR_LEAD_S = 15;     // line length = how far the UAV travels in this many seconds (velocity vector)
  const DIR_COG_MIN_SPEED = 1.5; // m/s — COG is noise below this → hide the amber line
  const TURN_SHOW_RATE = 3;  // deg/s — only START showing on a real turn (above fluctuation noise)
  const TURN_KEEP_RATE = 2;  // deg/s — once shown, keep while above this …
  const TURN_HOLD_MS = 2000; // … and for this long after it drops below (hysteresis vs. fluctuations)
  const TURN_MAX_SWEEP = 180; // cap the arc at a half-circle so it never spirals
  const TURN_MIN_SWEEP = 5;  // deg — a shorter arc is not drawn
  // Turn rate (deg/s, signed): low-passed dCOG/dt of the EKF course — the TRUE ground-track turn (wind + skid
  // included), not g·tan(bank)/V. Sampled only on a fresh COG (setFollowTarget); the displayed rate is eased
  // per frame (followCurrent.turnRate).
  let turnRateDegS = 0;
  let prevCog: number | null = null;
  let prevCogTs = 0;
  let turnArcShown = false;    // hysteresis: is the arc currently displayed?
  let turnArcLastActiveTs = 0; // last source time the rate was ≥ TURN_KEEP_RATE

  // ── Foreign-vehicle (radar) contacts — isolated layer, diffed by id ──
  let radarLayer: L.LayerGroup | undefined;
  const radarMarkers = new Map<string, L.Marker>();
  /** The icon each contact marker shows (HTML + size), so a snapshot that changed nothing visible does not
   *  rebuild it — setIcon replaces the icon's inner HTML and classes. */
  const radarIconKeys = new Map<string, string>();
  // Conflict-alert pulse rings are SEPARATE persistent markers: the contact icon is re-set on every update,
  // which would restart the CSS pulse. They re-`setIcon` only on a level change and move via setLatLng;
  // `radarAlertRendered` tracks the level drawn.
  const radarAlertMarkers = new Map<string, L.Marker>();
  const radarAlertRendered = new Map<string, AlertLevel>();
  /** Fixed-size pulsing alert ring as a standalone DivIcon (size is relevance-independent so it never
   *  needs a re-setIcon while alerting). */
  function makeAlertRingIcon(level: NonNullable<AlertLevel>, sizePx: number): L.DivIcon {
    return L.divIcon({
      className: 'radar-alert-divicon',
      html: `<span class="radar-alert-ring ${level}"></span>`,
      iconSize: [sizePx, sizePx],
      iconAnchor: [sizePx / 2, sizePx / 2],
    });
  }
  let radarSnap: RadarSnapshot = { adsb: [], formationFlight: [], radio: [], lastUpdate: 0 };
  let radarSelectedId: string | null = null;
  let radarAlertMap: Map<string, AlertLevel> = new Map();
  let unsubRadar: (() => void) | undefined;
  let unsubRadarSel: (() => void) | undefined;
  let unsubRadarAlerts: (() => void) | undefined;
  const RADAR_BASE_PX = 42;
  const RADAR_MIN_PX = 24;

  /** Full hover/select readout for a contact (units honour the interface settings, like the panel). */
  function radarTooltip(v: EnrichedVehicle): string {
    const ui = get(settings).interface;
    const name = v.callsign?.trim() || v.id;
    const alt = v.altM == null ? '—' : formatConverted(convertAltitude(v.altM, ui.altitudeUnit), 0);
    const spd = v.groundSpeedMs == null ? '—' : formatConverted(convertSpeed(v.groundSpeedMs, ui.speedUnit), speedDigits(ui.speedUnit));
    const dist = v.distanceM == null
      ? '—'
      : formatConverted(convertDistance(v.distanceM, ui.distanceUnit), v.distanceM < 10000 ? 1 : 0);
    const brg = v.bearingDeg == null ? '—' : `${Math.round(v.bearingDeg)}°`;
    let vs = '';
    if (v.verticalSpeedMs != null && Math.abs(v.verticalSpeedMs) >= 0.5) {
      const a = formatConverted(convertVerticalSpeed(Math.abs(v.verticalSpeedMs), ui.verticalSpeedUnit), 1);
      vs = ` ${v.verticalSpeedMs > 0 ? '▲' : '▼'}${a}`;
    }
    return `${name} · ${alt}${vs} · ${spd} · ${dist} · ${brg}`;
  }

  /** Rebuild/diff the radar contact markers from the latest snapshot + map controls. */
  function updateRadar() {
    if (!map) return;
    if (!radarLayer) radarLayer = L.layerGroup().addTo(map);
    const ms = radarMapSettings;
    if (!radarActive || !ms) {
      if (radarMarkers.size || radarAlertMarkers.size) {
        radarLayer.clearLayers();
        radarMarkers.clear();
        radarIconKeys.clear();
        radarAlertMarkers.clear();
        radarAlertRendered.clear();
      }
      return;
    }
    const all = [...radarSnap.adsb, ...radarSnap.formationFlight, ...radarSnap.radio];
    const enriched = enrichList(all, radarReference ?? null);
    const seen = new Set<string>();
    for (const v of enriched) {
      if (!contactVisibleOnMap(v, radarRefAltM, ms)) continue;
      seen.add(v.id);
      const rel = relevanceFactor(v.distanceM, ms.radiusKm, ms.showAll);
      // FormationFlight icons render 20% larger than ADS-B.
      const sizeMul = v.system === 'formationFlight' ? 1.2 : 1;
      const size = Math.max(RADAR_MIN_PX, Math.round(RADAR_BASE_PX * (uiScale || 1) * (0.6 + 0.4 * rel) * sizeMul));
      // Whole degrees and 1/20 opacity steps: the icon is rebuilt only when its HTML changes (below),
      // and a heading or relevance that drifts in the fourth decimal is not a visible change.
      const html = buildContactIconHtml({
        shape: pickShape(v.system, v.category, v.headingDeg != null),
        heading: v.headingDeg != null ? Math.round(v.headingDeg) : v.headingDeg,
        // FormationFlight uses a state colour (armed/disarmed/lost); ADS-B uses the altitude scale.
        color: v.system === 'formationFlight'
          ? ffContactColor(v.extra?.ffState)
          : contactColor(v.altM, radarRefAltM),
        sizePx: size,
        opacity: Math.round(rel * 20) / 20,
        selected: v.id === radarSelectedId,
        label: v.callsign?.trim() || undefined,
        badgeLabel: v.system === 'formationFlight', // big single-letter id badge
        // Alert ring is drawn as a separate persistent marker (below) so its pulse doesn't reset on
        // every icon update — keep it OUT of the contact icon.
        alertLevel: null,
      });
      const iconKey = `${size}|${html}`;
      const existing = radarMarkers.get(v.id);
      if (existing) {
        existing.setLatLng([v.lat, v.lon]);
        if (radarIconKeys.get(v.id) !== iconKey) {
          existing.setIcon(L.divIcon({ className: 'radar-divicon', html, iconSize: [size, size], iconAnchor: [size / 2, size / 2] }));
          radarIconKeys.set(v.id, iconKey);
        }
        const tip = radarTooltip(v);
        if (existing.getTooltip()?.getContent() !== tip) existing.setTooltipContent(tip);
      } else {
        const id = v.id;
        const icon = L.divIcon({ className: 'radar-divicon', html, iconSize: [size, size], iconAnchor: [size / 2, size / 2] });
        const m = L.marker([v.lat, v.lon], { icon, zIndexOffset: 400 });
        m.bindTooltip(radarTooltip(v), { direction: 'top', offset: [0, -size / 2], opacity: 0.95 });
        m.on('click', () => radarSelection.update((cur) => (cur === id ? null : id)));
        m.addTo(radarLayer);
        radarMarkers.set(id, m);
        radarIconKeys.set(id, iconKey);
      }

      // Conflict-alert ring — own persistent marker (fixed size, relevance-independent) so the CSS
      // pulse runs uninterrupted; re-setIcon only when the level changes, position via setLatLng.
      const level = radarAlertMap.get(v.id) ?? null;
      if (level) {
        const ringSize = Math.round(RADAR_BASE_PX * (uiScale || 1) * 1.7 * sizeMul);
        const am = radarAlertMarkers.get(v.id);
        if (!am) {
          const ring = L.marker([v.lat, v.lon], { icon: makeAlertRingIcon(level, ringSize), zIndexOffset: 390, interactive: false });
          ring.addTo(radarLayer);
          radarAlertMarkers.set(v.id, ring);
          radarAlertRendered.set(v.id, level);
        } else {
          am.setLatLng([v.lat, v.lon]);
          if (radarAlertRendered.get(v.id) !== level) {
            am.setIcon(makeAlertRingIcon(level, ringSize));
            radarAlertRendered.set(v.id, level);
          }
        }
      } else {
        const am = radarAlertMarkers.get(v.id);
        if (am) { radarLayer.removeLayer(am); radarAlertMarkers.delete(v.id); radarAlertRendered.delete(v.id); }
      }
    }
    for (const [id, m] of radarMarkers) {
      if (!seen.has(id)) { radarLayer.removeLayer(m); radarMarkers.delete(id); radarIconKeys.delete(id); }
    }
    for (const [id, am] of radarAlertMarkers) {
      if (!seen.has(id)) { radarLayer.removeLayer(am); radarAlertMarkers.delete(id); radarAlertRendered.delete(id); }
    }
  }

  // Rebuild when any radar control prop changes (snapshot/selection are handled by their subscriptions).
  $effect(() => {
    radarActive; radarMapSettings; radarReference; radarRefAltM; uiScale;
    if (map) updateRadar();
  });

  // ── Fleet: the OTHER connected vehicles ── the active one keeps the full marker / trail / follow above.
  // Others get a coloured heading arrow + name (click = make active) and, in guided mode, the FC-confirmed
  // target + a dashed line. Same add/update/remove-by-id shape as the radar layer.
  let fleetLayer: L.LayerGroup | undefined;
  const fleetMarkers = new Map<string, L.Marker>();
  const fleetTargetMarkers = new Map<string, L.Marker>();
  const fleetTargetLines = new Map<string, L.Polyline>();
  let fleetTelem: ReadonlyMap<string, TelemetryData> = new Map();
  let fleetKnown: Map<string, VehicleSummary> = new Map();
  let fleetActive: string | null = null;
  // Group-command selection (stores/fleetSelection): selected markers get a ring in their colour, and
  // the fleet camera mode frames the selection (2+) instead of the whole fleet.
  let fleetSelected: ReadonlySet<string> = new Set();
  let fleetCount = $state(0); // reactive mirror of the registry size (drives the fleet camera button)
  let fleetOn = false; // the `--fleet` launch flag (stores/fleetMode)
  let fleetTargets: ReadonlyMap<string, { lat: number; lon: number; ts: number }> = new Map();
  const FLEET_TARGET_STALE_MS = 10_000;
  const FLEET_BASE_PX = 26;

  function escapeHtml(str: string): string {
    return str.replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c] as string));
  }
  function fleetIconHtml(color: string, heading: number, label: string, size: number, armed: boolean, selected: boolean): string {
    const svg = `<svg viewBox="0 0 24 24" width="${size}" height="${size}" style="transform:rotate(${heading}deg)"><path d="M12 2 L20 20 L12 16 L4 20 Z" fill="${color}" stroke="#000" stroke-width="1.2" stroke-linejoin="round"/></svg>`;
    return `<div class="fleet-icon${armed ? ' armed' : ''}${selected ? ' selected' : ''}" style="width:${size}px;height:${size}px;--vc:${color}">${svg}<span class="fleet-label">${escapeHtml(label)}</span></div>`;
  }
  /** Model style: a persistent canvas (drawn by `drawFleetModel`) + the name label. */
  function fleetModelIconHtml(label: string, size: number, armed: boolean, selected: boolean, color: string): string {
    return `<div class="fleet-icon fleet-model${armed ? ' armed' : ''}${selected ? ' selected' : ''}" style="width:${size}px;height:${size}px;--vc:${color}"><canvas width="${size}" height="${size}" style="display:block"></canvas><span class="fleet-label">${escapeHtml(label)}</span></div>`;
  }
  // Meshes by model URI, shared across vehicles of the same kind (quad / plane / vtol …). Loading is
  // kicked off on first use; until it lands the marker shows a coloured dot, then the next fleet
  // update draws the model.
  const fleetMeshes = new Map<string, UavMesh>();
  const fleetMeshLoading = new Set<string>();
  function fleetMesh(platformType: number): UavMesh | null {
    const uri = modelUri(resolveModelKind(platformType as PlatformType, modelOverride));
    const m = fleetMeshes.get(uri);
    if (m) return m;
    if (!fleetMeshLoading.has(uri)) {
      fleetMeshLoading.add(uri);
      loadUavMesh(uri)
        .then((mesh) => { fleetMeshes.set(uri, mesh); if (map) updateFleet(); })
        .catch(() => { /* keep the dot */ });
    }
    return null;
  }
  /** How strongly the vehicle colour tints the model — enough to tell four identical quads apart. */
  const FLEET_MODEL_TINT = 0.55;
  function drawFleetModel(marker: L.Marker, platformType: number, heading: number, pitch: number, roll: number, color: string) {
    const cv = marker.getElement()?.querySelector('canvas') as HTMLCanvasElement | null;
    const ctx = cv?.getContext('2d');
    if (!cv || !ctx) return;
    const mesh = fleetMesh(platformType);
    if (!mesh) {
      ctx.clearRect(0, 0, cv.width, cv.height);
      ctx.fillStyle = color; ctx.beginPath(); ctx.arc(cv.width / 2, cv.height / 2, 6, 0, 2 * Math.PI); ctx.fill();
      return;
    }
    renderUavTopDown(ctx, mesh, cv.width, heading, pitch, roll, hexToRgb01(color), FLEET_MODEL_TINT);
  }
  /** Per-marker icon signature — the DivIcon is only rebuilt when this changes (a `setIcon` replaces
   *  the canvas, so the model path avoids it on every frame and just redraws the canvas). */
  const fleetIconKeys = new Map<string, string>();

  // Fleet trails: while a vehicle is NOT active its path is still recorded — a plain line in its colour
  // (thin while disarmed, 2 px while armed; an arm edge starts a new flight and drops the old lines).
  // When it becomes active the detailed mode-coloured trail takes over; its fleet line stays as history.
  interface FleetTrail { pts: L.LatLng[]; line?: L.Polyline; armed: boolean }
  const fleetTrails = new Map<string, FleetTrail>();
  const fleetTrailHistory = new Map<string, L.Polyline[]>();
  const fleetHomeMarkers = new Map<string, L.Marker>();
  let fleetHomes: ReadonlyMap<string, VehicleHome> = new Map();
  // Other vehicles' planned missions: a thin route line + small numbered dots in the vehicle colour,
  // read-only (the active vehicle's mission is the editable MissionLayer).
  const fleetMissionLayers = new Map<string, L.LayerGroup>();
  const fleetMissionKeys = new Map<string, string>();
  let fleetMissions: ReadonlyMap<string, ArduWaypoint[]> = new Map();
  /** ArduPilot take-offs at the vehicle's FC home, else at their own coordinates; never at its live position
   *  (the plan would re-render with GPS jitter). */
  function updateFleetMission(v: VehicleSummary, color: string, layer: L.LayerGroup) {
    const wps = fleetMissions.get(v.vehicleId) ?? [];
    const h = fleetHomes.get(v.vehicleId);
    const ctx = arduPosContext(vehicleSystem(v) ?? 'ardupilot', wps, h ? { lat: h.lat, lon: h.lon, kind: 'home' } : null);
    const pts: { n: number; ll: L.LatLng }[] = [];
    let n = 0;
    for (let i = 0; i < wps.length; i++) {
      if (!cmdHasLocation(wps[i].command)) continue;
      n++;
      const p = arduItemPos(wps, i, ctx);
      if (p) pts.push({ n, ll: L.latLng(p.lat, p.lon) });
    }
    const key = `${color}|${pts.map((p) => `${p.n}:${p.ll.lat.toFixed(6)},${p.ll.lng.toFixed(6)}`).join(';')}`;
    if (fleetMissionKeys.get(v.vehicleId) === key) return;
    fleetMissionKeys.set(v.vehicleId, key);
    const old = fleetMissionLayers.get(v.vehicleId);
    if (old) { layer.removeLayer(old); fleetMissionLayers.delete(v.vehicleId); }
    if (pts.length === 0) return;
    const g = L.layerGroup();
    if (pts.length >= 2) {
      // Interactive only for the hover tooltip (which vehicle's plan this is) — no click behaviour.
      L.polyline(pts.map((p) => p.ll), { color, weight: 2, opacity: 0.55, dashArray: '2 6', interactive: true, bubblingMouseEvents: false })
        .bindTooltip(`${escapeHtml(v.name)} · ${pts.length} WP`, { sticky: true, opacity: 0.9, className: 'fleet-mission-tip' })
        .addTo(g);
    }
    for (const p of pts) {
      L.marker(p.ll, {
        interactive: false,
        zIndexOffset: 300,
        icon: L.divIcon({
          className: 'fleet-wp-divicon',
          html: `<div class="fleet-wp" style="border-color:${color};color:${color}">${p.n}</div>`,
          iconSize: [18, 18], iconAnchor: [9, 9],
        }),
      }).addTo(g);
    }
    g.addTo(layer);
    fleetMissionLayers.set(v.vehicleId, g);
  }
  function removeFleetMission(id: string, layer: L.LayerGroup) {
    const g = fleetMissionLayers.get(id);
    if (g) { layer.removeLayer(g); fleetMissionLayers.delete(id); fleetMissionKeys.delete(id); }
  }

  function pushFleetHistory(id: string, line: L.Polyline) {
    const h = fleetTrailHistory.get(id) ?? [];
    h.push(line);
    fleetTrailHistory.set(id, h);
  }
  function updateFleetTrail(id: string, tv: TelemetryData, color: string, layer: L.LayerGroup) {
    const armed = (tv.armingFlags & (1 << ARMING_FLAG_ARMED)) !== 0;
    const ft = fleetTrails.get(id) ?? { pts: [], armed };
    if (armed !== ft.armed) {
      // Arm-state edge = segment boundary (style change); arming also means a NEW flight → old lines go.
      if (ft.line) { pushFleetHistory(id, ft.line); ft.line = undefined; }
      if (armed) {
        for (const l of fleetTrailHistory.get(id) ?? []) layer.removeLayer(l);
        fleetTrailHistory.delete(id);
        ft.pts = [];
      } else {
        ft.pts = ft.pts.length ? [ft.pts[ft.pts.length - 1]] : [];
      }
      ft.armed = armed;
    }
    const pos = L.latLng(tv.lat, tv.lon);
    // The track only from positions with at least a 2D fix (§5e M1 — no lines across the map while the
    // GPS acquires); the caller already skipped invalid coordinates.
    if (tv.fixType >= 1 && (!ft.pts.length || pos.distanceTo(ft.pts[ft.pts.length - 1]) >= MIN_TRAIL_DIST)) {
      ft.pts.push(pos);
      if (ft.pts.length >= 2) {
        if (ft.line) ft.line.setLatLngs(ft.pts);
        else ft.line = L.polyline(ft.pts, { color, weight: armed ? 2 : 1, opacity: armed ? 0.7 : 0.6, interactive: false }).addTo(layer);
      }
    }
    fleetTrails.set(id, ft);
  }
  /** The vehicle became active: its fleet line becomes history; the detailed trail continues from here. */
  function retireFleetTrail(id: string) {
    const ft = fleetTrails.get(id);
    if (!ft) return;
    if (ft.line) pushFleetHistory(id, ft.line);
    fleetTrails.delete(id);
  }
  function createFleetHomeIcon(color: string): L.DivIcon {
    const html = `<div style="width:18px;height:18px;display:flex;align-items:center;justify-content:center;background:${color};border:2px solid #fff;border-radius:50%;font:bold 10px 'Segoe UI',Tahoma,sans-serif;color:#000;box-shadow:0 0 5px rgba(0,0,0,.5)">H</div>`;
    return L.divIcon({ className: 'fleet-home-divicon', html, iconSize: [18, 18], iconAnchor: [9, 9] });
  }
  function updateFleetHome(v: VehicleSummary, color: string, layer: L.LayerGroup) {
    const h = fleetHomes.get(v.vehicleId);
    const m = fleetHomeMarkers.get(v.vehicleId);
    if (!h) { if (m) { layer.removeLayer(m); fleetHomeMarkers.delete(v.vehicleId); } return; }
    if (m) { m.setLatLng([h.lat, h.lon]); return; }
    const mk = L.marker([h.lat, h.lon], { icon: createFleetHomeIcon(color), interactive: true, zIndexOffset: 450 });
    mk.bindTooltip(`${v.name} · ${get(t)('connection.vehicleHome')}`, { direction: 'top', offset: [0, -10], opacity: 0.9 });
    mk.addTo(layer);
    fleetHomeMarkers.set(v.vehicleId, mk);
  }
  function removeFleetHome(id: string, layer: L.LayerGroup) {
    const m = fleetHomeMarkers.get(id);
    if (m) { layer.removeLayer(m); fleetHomeMarkers.delete(id); }
  }
  /** Vehicles the backend dropped (while others remain) take their lines, homes and parked trails along. */
  function pruneFleetState(layer: L.LayerGroup) {
    if (fleetKnown.size === 0) return; // disconnect-all keeps the last picture, like the single-vehicle trail did
    const gone = (id: string) => !fleetKnown.has(id);
    for (const [id, ft] of fleetTrails) if (gone(id)) { if (ft.line) layer.removeLayer(ft.line); fleetTrails.delete(id); }
    for (const [id, hs] of fleetTrailHistory) if (gone(id)) { for (const l of hs) layer.removeLayer(l); fleetTrailHistory.delete(id); }
    for (const [id, m] of fleetHomeMarkers) if (gone(id)) { layer.removeLayer(m); fleetHomeMarkers.delete(id); }
    for (const id of [...fleetMissionLayers.keys()]) if (gone(id)) removeFleetMission(id, layer);
    for (const id of [...trailStash.keys()]) if (gone(id) && id !== trailOwner) dropStashedTrail(id);
  }
  /** The fleet gate is off: every other vehicle's trail, home and plan goes (markers and target lines
   *  are removed by `updateFleet` itself). The active vehicle's parked trails are not fleet drawings. */
  function dropFleetDrawings(layer: L.LayerGroup) {
    for (const ft of fleetTrails.values()) if (ft.line) layer.removeLayer(ft.line);
    fleetTrails.clear();
    for (const hs of fleetTrailHistory.values()) for (const l of hs) layer.removeLayer(l);
    fleetTrailHistory.clear();
    for (const m of fleetHomeMarkers.values()) layer.removeLayer(m);
    fleetHomeMarkers.clear();
    for (const g of fleetMissionLayers.values()) layer.removeLayer(g);
    fleetMissionLayers.clear();
    fleetMissionKeys.clear();
  }
  /** A new session after a disconnect-all: the previous fleet's picture goes. */
  function clearFleetHistory() {
    if (!fleetLayer) return;
    dropFleetDrawings(fleetLayer);
    for (const id of [...trailStash.keys()]) if (id !== trailOwner) dropStashedTrail(id);
  }
  function createFleetTargetIcon(color: string): L.DivIcon {
    const html = `<div style="box-sizing:border-box;width:16px;height:16px;border:2px solid #000;border-radius:50% 50% 50% 0;transform:rotate(-45deg);background:${color};box-shadow:0 0 3px rgba(0,0,0,.6)"></div>`;
    return L.divIcon({ className: 'fleet-target-divicon', html, iconSize: [16, 16], iconAnchor: [8, 19] });
  }
  /** Whether a (non-active) vehicle is in its guided mode — decided from its own HEARTBEAT identity. */
  function fleetInGuided(v: VehicleSummary, tv: TelemetryData): boolean {
    const variant = v.fcVariant.toLowerCase();
    const sys = variant === 'px4' ? 'px4' : variant.startsWith('ardu') ? 'ardupilot' : null;
    if (!sys) return false;
    const cls = detectVehicleClass(v.fcVariant, v.mavType) ?? 'copter';
    return matchActiveMode(sys, cls, tv.flightModeFlags)?.guided === true;
  }

  function updateFleet() {
    if (!map) return;
    if (!fleetLayer) fleetLayer = L.layerGroup().addTo(map);
    // GATE(fleet): without the `--fleet` launch flag no vehicle is drawn here (no other vehicle, no guided
    // target line for the active one); the clean-up below removes what a session with the flag left.
    if (!fleetOn) dropFleetDrawings(fleetLayer);
    const ordered = fleetOn ? [...fleetKnown.values()].sort((a, b) => a.linkId - b.linkId || a.sysid - b.sysid) : [];
    const size = Math.round(FLEET_BASE_PX * (uiScale || 1));
    const style = get(settings).fleetMarkerStyle;
    const now = Date.now();
    const seen = new Set<string>();
    const seenTargets = new Set<string>();
    ordered.forEach((v, idx) => {
      const tv = fleetTelem.get(v.vehicleId);
      const color = vehicleColor(idx);
      const isActiveVehicle = v.vehicleId === fleetActive;
      if (!tv || !tv.lastUpdate || !isValidGpsCoordinate(tv.lat, tv.lon)) {
        // No position yet (or link gone): its parked PLAN is still worth seeing on the map.
        if (!isActiveVehicle) updateFleetMission(v, color, fleetLayer!);
        return;
      }

      if (!isActiveVehicle) {
        seen.add(v.vehicleId);
        const armed = (tv.armingFlags & (1 << ARMING_FLAG_ARMED)) !== 0;
        const selected = fleetSelected.has(v.vehicleId);
        const modelStyle = style === 'model';
        const mSize = modelStyle ? modelSizePx(tv.lat) : size;
        // Symbol: the heading is baked into the SVG, so its key includes it; model: drawn on canvas.
        const key = modelStyle
          ? `m|${mSize}|${v.name}|${armed}|${selected}|${color}`
          : `s|${mSize}|${v.name}|${armed}|${selected}|${color}|${Math.round(tv.yaw)}`;
        const tip = `${v.name} · ${tv.flightMode.primary || '—'} · ${Math.round(tv.altitude)} m · ${(tv.groundSpeed).toFixed(1)} m/s`;
        let marker = fleetMarkers.get(v.vehicleId);
        if (marker) {
          marker.setLatLng([tv.lat, tv.lon]);
          marker.setTooltipContent(tip);
        } else {
          const id = v.vehicleId;
          marker = L.marker([tv.lat, tv.lon], { zIndexOffset: 900 });
          marker.bindTooltip(tip, { direction: 'top', offset: [0, -mSize / 2], opacity: 0.95 });
          // Plain click = make it the active vehicle; Ctrl/⌘+click = toggle it in the group selection.
          marker.on('click', (e: L.LeafletMouseEvent) => {
            const oe = e.originalEvent;
            if (oe && (oe.ctrlKey || oe.metaKey)) { toggleSelected(id); return; }
            void switchVehicle(id);
          });
          marker.addTo(fleetLayer!);
          fleetMarkers.set(id, marker);
        }
        if (fleetIconKeys.get(v.vehicleId) !== key) {
          marker.setIcon(L.divIcon({
            className: 'fleet-divicon',
            html: modelStyle ? fleetModelIconHtml(v.name, mSize, armed, selected, color) : fleetIconHtml(color, tv.yaw, v.name, mSize, armed, selected),
            iconSize: [mSize, mSize], iconAnchor: [mSize / 2, mSize / 2],
          }));
          fleetIconKeys.set(v.vehicleId, key);
        }
        if (modelStyle) drawFleetModel(marker, v.platformType, tv.yaw, tv.pitch, tv.roll, color);
        updateFleetTrail(v.vehicleId, tv, color, fleetLayer!);
        updateFleetHome(v, color, fleetLayer!);
        updateFleetMission(v, color, fleetLayer!);
      } else {
        retireFleetTrail(v.vehicleId);
        removeFleetHome(v.vehicleId, fleetLayer!);
        removeFleetMission(v.vehicleId, fleetLayer!);
      }

      // Guided target + heading line. Active vehicle: the Guided UI already draws the "G" target marker,
      // so only the line is added here (same green); others get a small target pin in their colour.
      const tgt = fleetTargets.get(v.vehicleId);
      const inGuided = isActiveVehicle
        ? (get(activeMode)?.guided === true || get(guidedActive))
        : fleetInGuided(v, tv);
      if (tgt && inGuided && now - tgt.ts < FLEET_TARGET_STALE_MS && isValidGpsCoordinate(tgt.lat, tgt.lon)) {
        seenTargets.add(v.vehicleId);
        const lineColor = isActiveVehicle ? '#59aa29' : color;
        const pts: L.LatLngExpression[] = [[tv.lat, tv.lon], [tgt.lat, tgt.lon]];
        const line = fleetTargetLines.get(v.vehicleId);
        if (line) {
          line.setLatLngs(pts);
          line.setStyle({ color: lineColor });
        } else {
          const l = L.polyline(pts, { color: lineColor, weight: 2, dashArray: '6 6', opacity: 0.9, interactive: false });
          l.addTo(fleetLayer!);
          fleetTargetLines.set(v.vehicleId, l);
        }
        if (!isActiveVehicle) {
          const tm = fleetTargetMarkers.get(v.vehicleId);
          const tipT = `${v.name} → ${get(t)('control.guidedTarget')}`;
          if (tm) {
            tm.setLatLng([tgt.lat, tgt.lon]);
            tm.setTooltipContent(tipT);
          } else {
            const m = L.marker([tgt.lat, tgt.lon], { icon: createFleetTargetIcon(color), interactive: true, zIndexOffset: 460 });
            m.bindTooltip(tipT, { direction: 'top', offset: [0, -16], opacity: 0.9, permanent: true, className: 'fleet-target-tip' });
            m.addTo(fleetLayer!);
            fleetTargetMarkers.set(v.vehicleId, m);
          }
        } else {
          const tm = fleetTargetMarkers.get(v.vehicleId);
          if (tm) { fleetLayer!.removeLayer(tm); fleetTargetMarkers.delete(v.vehicleId); }
        }
      }
    });
    for (const [id, m] of fleetMarkers) {
      if (!seen.has(id)) { fleetLayer.removeLayer(m); fleetMarkers.delete(id); fleetIconKeys.delete(id); }
    }
    if (viewMode === 'fleet') fitFleet(false); // keep every (selected) vehicle in view
    pruneFleetState(fleetLayer);
    for (const [id, l] of fleetTargetLines) {
      if (!seenTargets.has(id)) { fleetLayer.removeLayer(l); fleetTargetLines.delete(id); }
    }
    for (const [id, m] of fleetTargetMarkers) {
      if (!seenTargets.has(id)) { fleetLayer.removeLayer(m); fleetTargetMarkers.delete(id); }
    }
  }
  const unsubFleet: (() => void)[] = [
    fleetEnabled.subscribe((on) => {
      fleetOn = on;
      if (!on && viewMode === 'fleet') viewMode = 'free';
      if (map) updateFleet();
    }),
    allTelemetry.subscribe((v) => { fleetTelem = v; if (map) updateFleet(); }),
    vehicles.subscribe((v) => {
      const wasEmpty = fleetKnown.size === 0;
      fleetKnown = v;
      fleetCount = v.size;
      if (wasEmpty && v.size > 0) clearFleetHistory(); // new session → previous fleet's picture goes
      // The fleet camera needs 2+ vehicles; fall back to free when the fleet shrinks under it.
      if (v.size < 2 && viewMode === 'fleet') viewMode = 'free';
      if (map) updateFleet();
    }),
    activeVehicleId.subscribe((v) => { switchTrailOwner(v); fleetActive = v; if (map) updateFleet(); }),
    selectedVehicleIds.subscribe((s) => { fleetSelected = s; if (map) updateFleet(); }),
    frameFleetSignal.subscribe((n) => {
      if (n > 0 && map && (viewMode === 'free' || viewMode === 'fleet')) fitFleet(true);
    }),
    vehicleHomes.subscribe((v) => { fleetHomes = v; if (map) updateFleet(); }),
    arduMissionsByVehicle.subscribe((v) => { fleetMissions = v; if (map) updateFleet(); }),
    guidedTargets.subscribe((v) => { fleetTargets = v; if (map) updateFleet(); }),
    guidedActive.subscribe(() => { if (map) updateFleet(); }),
  ];
  $effect(() => { uiScale; $settings.fleetMarkerStyle; if (map) updateFleet(); });

  // Home position
  let homeMarker: L.Marker | undefined;
  let wasArmed = false;

  // ── GCS (ground-station) marker ──
  let gcsMarker: L.Marker | undefined;
  let gcsAccuracyCircle: L.Circle | undefined;
  let gcsSelected = false; // show the accuracy circle only while selected
  let unsubGcs: (() => void) | undefined;
  let unsubGcsAcc: (() => void) | undefined;
  let unsubHome2d: (() => void) | undefined;
  let unsubStandIn2d: (() => void) | undefined;
  const gcsMode = $derived<GcsMode>($settings.gcsMode);

  /** Satellite-dish marker on a dark translucent disc; mode tweaks the affordance (drag ring / live
   *  dot). The live pulse hides while continuous updates are paused for a Wi-Fi video stream
   *  (gcsWatchPaused) — a blinking "live" dot on a frozen position would lie. */
  function createGcsIcon(mode: GcsMode): L.DivIcon {
    return L.divIcon({
      className: "gcs-icon",
      html: `<div class="gcs-dot gcs-${mode}">
        <svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="#37a8db" stroke-width="2"
             stroke-linecap="round" stroke-linejoin="round">
          <path d="M4 10a7.31 7.31 0 0 0 10 10Z"/><path d="m9 15 3-3"/>
          <path d="M17 13a6 6 0 0 0-6-6"/><path d="M21 13A10 10 0 0 0 11 3"/>
        </svg>
        ${mode === "continuous" && !get(gcsWatchPaused) ? '<span class="gcs-live"></span>' : ""}
      </div>`,
      iconSize: [30, 30],
      iconAnchor: [15, 15],
    });
  }

  function updateGcsAccuracyCircle() {
    if (!map) return;
    const loc = get(gcsLocation);
    const acc = get(gcsAccuracyM);
    if (gcsSelected && loc && acc != null && acc > 0) {
      const ll: L.LatLngExpression = [loc.lat, loc.lon];
      if (gcsAccuracyCircle) {
        gcsAccuracyCircle.setLatLng(ll).setRadius(acc);
      } else {
        gcsAccuracyCircle = L.circle(ll, {
          radius: acc, color: "#37a8db", weight: 1, fillColor: "#37a8db", fillOpacity: 0.08, interactive: false,
        }).addTo(map);
      }
    } else if (gcsAccuracyCircle) {
      map.removeLayer(gcsAccuracyCircle);
      gcsAccuracyCircle = undefined;
    }
  }

  function updateGcsMarker() {
    if (!map) return;
    const loc = get(gcsLocation);
    if (gcsMode === "off" || !loc) {
      if (gcsMarker) { map.removeLayer(gcsMarker); gcsMarker = undefined; }
      gcsSelected = false;
      updateGcsAccuracyCircle();
      return;
    }
    const ll: L.LatLngExpression = [loc.lat, loc.lon];
    const draggable = gcsMode === "manual";
    if (!gcsMarker) {
      gcsMarker = L.marker(ll, { icon: createGcsIcon(gcsMode), draggable, zIndexOffset: 450 }).addTo(map);
      gcsMarker.bindTooltip(get(t)("settings.gcsMarker"), { direction: "top", offset: [0, -16], opacity: 0.95 });
      gcsMarker.on("dragend", () => {
        const p = gcsMarker!.getLatLng();
        setGcsManual(p.lat, p.lng); // pins it
      });
      gcsMarker.on("click", (e) => {
        L.DomEvent.stopPropagation(e);
        gcsSelected = !gcsSelected;
        updateGcsAccuracyCircle();
      });
    } else {
      gcsMarker.setLatLng(ll);
      gcsMarker.setIcon(createGcsIcon(gcsMode));
      if (gcsMarker.dragging) draggable ? gcsMarker.dragging.enable() : gcsMarker.dragging.disable();
    }
    updateGcsAccuracyCircle();
  }

  // Rebuild the GCS marker when the mode or the video-pause state changes (location/accuracy
  // handled by their subscriptions).
  $effect(() => { gcsMode; $gcsWatchPaused; if (map) updateGcsMarker(); });

  /** Right-click on the empty map → "Set GCS here" (manual mode only). */
  function onMapContextMenu(e: L.LeafletMouseEvent) {
    if (gcsMode !== "manual") return;
    const { lat, lng } = e.latlng;
    openContextMenu(e.originalEvent.clientX, e.originalEvent.clientY, [
      { label: get(t)("settings.gcsSetHere"), icon: "📡", action: () => setGcsManual(lat, lng) },
    ]);
  }

  // ── Airspace Manager (aeronautical data) 2D layer ──
  let airspaceLayer: L.LayerGroup | undefined;
  let unsubAero: (() => void) | undefined;
  let unsubAeroFocus: (() => void) | undefined;
  let unsubAeroSelected: (() => void) | undefined;
  let unsubCustomFocus: (() => void) | undefined;
  // Safehome + autoland overlay (INAV).
  let safehomeLayer: L.LayerGroup | undefined;
  let unsubSafehome: (() => void) | undefined;
  let lastSafehomeArmed = false;

  // Guided "Fly Here" / loiter-target marker (ArduPilot/PX4; reused by INAV guided post-1.0).
  let guidedTargetMarker: L.Marker | undefined;
  // Dashed expected-loiter-track ring around the Guided target (fixed-wing only).
  let guidedLoiterRing: L.Circle | undefined;
  // Geozone overlay (INAV ≥8.0 FC config).
  let geozoneLayer: L.LayerGroup | undefined;
  let unsubGeozone: (() => void) | undefined;
  // Red overlay for mission legs that violate a geozone (the safety check).
  let geozoneViolationLayer: L.LayerGroup | undefined;
  let unsubGeozoneViol: (() => void) | undefined;
  // Geofence overlay (ArduPilot/PX4 MAVLink FC config).
  let fenceLayer: L.LayerGroup | undefined;
  let unsubFence: (() => void) | undefined;
  // Rally points overlay (ArduPilot/PX4 RTL divert points).
  let rallyLayer: L.LayerGroup | undefined;
  let unsubRally: (() => void) | undefined;
  const MAX_AERO_MARKERS = 1500; // cap rendered point markers per redraw (dense regions)
  // The airspaces drawn right now: a click lists every one stacked at that spot, not just the top one.
  let drawnAirspaces: Airspace[] = [];
  let aeroPopup: L.Popup | undefined; // the airspace-list popup; a second map click toggles it off
  let customShapes = $state.raw<ReturnType<typeof CustomShapesLayer>>();

  /** Airspace polygons are drawn whole (zoom and size rules only); point features are clipped to the view. */
  function updateAirspace() {
    if (!map) return;
    if (!airspaceLayer) airspaceLayer = L.layerGroup().addTo(map);
    const group = airspaceLayer;
    group.clearLayers();
    if (!$settings.airspace.enabled) {
      if (import.meta.env.DEV) aeroDebug.set(null);
      return;
    }
    const data = get(aeroData);
    const vis = get(settings).airspace.layers;
    const z = map.getZoom();
    // While editing a mission (either autopilot) or in the survey pattern generator, the aero point
    // markers go click-through (no popup) so a click places/edits a waypoint instead of opening their
    // info bubble — matching the airspace-list map handler, which is also suppressed then.
    const editingNow = get(editMode) || get(arduEditMode) || activeSurveyPattern.isActive;

    const bounds = map.getBounds();
    drawnAirspaces = [];
    if (vis.airspaces.d2) {
      // Heading-up oversizes the container: scaled back to the width the wrapper shows.
      const shown = (mapContainer.parentElement ?? mapContainer).clientWidth / map.getSize().x;
      const viewKm = (bounds.getEast() - bounds.getWest()) * 111.32 * Math.cos((bounds.getCenter().lat * Math.PI) / 180) * shown;
      let byType = 0;
      const byZoom: Airspace[] = [];
      const bySize: Airspace[] = [];
      for (const a of data.airspaces) {
        if (isAirspaceHidden(a)) { // FIR/UIR blanket the country → never drawn / clickable
          if (import.meta.env.DEV) byType++;
          continue;
        }
        if (z < airspaceMinZoom(a)) {
          if (import.meta.env.DEV) byZoom.push(a);
          continue;
        }
        // An airspace above the ground that dwarfs the view would only tint the whole map.
        if (!airspaceKeepsZoomRule(a) && airspaceExtentKm(a) > AIRSPACE_MAX_VIEW_WIDTHS * viewKm) {
          if (import.meta.env.DEV) bySize.push(a);
          continue;
        }
        drawnAirspaces.push(a);
        const st = airspaceStyle(a);
        for (const ring of a.outlines) {
          const latlngs = ring.map(([lon, lat]) => [lat, lon] as [number, number]);
          // Non-interactive: clicks fall through to the map handler, which lists *all* airspaces
          // stacked at the click point (overlapping airspaces would otherwise hide one another).
          const poly = L.polygon(latlngs, {
            color: st.color, weight: st.weight, fillColor: st.fillColor, fillOpacity: st.fillOpacity,
            dashArray: st.dashArray, interactive: false,
          });
          group.addLayer(poly);
        }
      }
      if (import.meta.env.DEV) publishAeroDebug(z, data.airspaces.length, { viewKm, shown, byType, byZoom, bySize });
    } else if (import.meta.env.DEV) {
      publishAeroDebug(z, data.airspaces.length, null);
    }
    drawAirspaceHighlight(group, data.airspaces);

    // Point layers — clipped to the visible bounds (a 500 km cache can hold thousands of obstacles).
    let count = 0;
    const addPoints = (pts: AeroPoint[], on: boolean, minZoom: (p: AeroPoint) => number) => {
      if (!on) return;
      for (const p of pts) {
        if (count >= MAX_AERO_MARKERS) break;
        if (z < minZoom(p)) continue;
        if (!bounds.contains([p.lat, p.lon])) continue;
        const box = p.kind === "obstacle" ? OBSTACLE_ICON_PX : 20;
        const m = L.marker([p.lat, p.lon], {
          icon: L.divIcon({ className: "aero-divicon", html: aeroPointIconHtml(p), iconSize: [box, box], iconAnchor: [box / 2, box / 2] }),
          bubblingMouseEvents: false, // keep marker clicks out of the airspace-list map handler
          interactive: !editingNow,   // editing/pattern → clicks fall through to place a waypoint
        });
        if (!editingNow) {
          // Built when opened; OpenAIP text goes in as text only.
          m.bindPopup(() => {
            const info = aeroPointInfo(p);
            const box = document.createElement("div");
            const title = document.createElement("b");
            title.textContent = p.name || p.subtype || p.kind;
            box.append(title);
            if (info) box.append(document.createElement("br"), info);
            return box;
          });
        }
        group.addLayer(m);
        count++;
      }
    };
    addPoints(data.obstacles, vis.obstacles.d2, obstacleMinZoom);
    addPoints(data.airports, vis.airports.d2, airportMinZoom);
    addPoints(data.rcAirfields, vis.rc.d2, () => RC_MIN_ZOOM);
  }

  // Wide soft glow in the airspace's colour, a white casing and a solid colour core: stands out over
  // overlapping outlines on light and dark tiles alike.
  const AIRSPACE_HIGHLIGHT_STROKES = [
    { weight: 16, opacity: 0.3, white: false },
    { weight: 6, opacity: 0.95, white: true },
    { weight: 3, opacity: 1, white: false },
  ];

  /** The selected airspace on top of the others, drawn regardless of its zoom filter and layer toggle. */
  function drawAirspaceHighlight(group: L.LayerGroup, airspaces: Airspace[]) {
    const id = get(aeroSelected);
    const a = id != null ? airspaces.find((x) => x.id === id) : undefined;
    if (!a) return;
    const color = airspaceStyle(a).color;
    for (const ring of a.outlines) {
      const latlngs = ring.map(([lon, lat]) => [lat, lon] as [number, number]);
      for (const s of AIRSPACE_HIGHLIGHT_STROKES) {
        group.addLayer(L.polygon(latlngs, {
          color: s.white ? "#ffffff" : color, weight: s.weight, opacity: s.opacity,
          fill: false, lineJoin: "round", interactive: false,
        }));
      }
    }
  }

  const AIRSPACE_MAX_VIEW_WIDTHS = 2;

  const AERO_DEBUG_ROWS = 30;
  /** Debug Monitor "Airspace" tab (dev builds only); `layer` null = the 2D airspace layer is off. */
  function publishAeroDebug(
    z: number, loaded: number,
    layer: { viewKm: number; shown: number; byType: number; byZoom: Airspace[]; bySize: Airspace[] } | null,
  ) {
    const row = (a: Airspace): AeroDebugRow => ({
      name: a.name, type: a.typeName, floor: a.lower.label, ceiling: a.upper.label,
      extentKm: airspaceExtentKm(a), minZoom: airspaceMinZoom(a),
    });
    const zoomRows = (layer?.byZoom ?? []).map(row).sort((x, y) => x.minZoom - y.minZoom).slice(0, AERO_DEBUG_ROWS);
    const sizeRows = (layer?.bySize ?? []).map(row).sort((x, y) => y.extentKm - x.extentKm).slice(0, AERO_DEBUG_ROWS);
    aeroDebug.set({
      zoom: z, viewKm: layer?.viewKm ?? 0, scale: layer?.shown ?? 1,
      sizeLimitKm: (layer?.viewKm ?? 0) * AIRSPACE_MAX_VIEW_WIDTHS, layerOn: layer != null,
      loaded, drawn: drawnAirspaces.length, byType: layer?.byType ?? 0,
      byZoom: layer?.byZoom.length ?? 0, bySize: layer?.bySize.length ?? 0, zoomRows, sizeRows,
    });
  }
  const AIRSPACE_FIT_MAX_ZOOM = 15;
  // Just clear of the highlight's glow: zoom steps are whole levels, a wide margin costs one of them.
  const AIRSPACE_FIT_PAD_PX = 16;

  function fitAirspace(id: string) {
    if (!map) return;
    const a = get(aeroData).airspaces.find((x) => x.id === id);
    const pts = a ? a.outlines.flat().map(([lon, lat]) => L.latLng(lat, lon)) : [];
    if (pts.length === 0) return;
    const bounds = L.latLngBounds(pts);
    map.fitBounds(bounds, { ...freeAreaPadding(AIRSPACE_FIT_PAD_PX), maxZoom: AIRSPACE_FIT_MAX_ZOOM });
  }

  function markAeroPopupRows(id: string | null) {
    const el = aeroPopup?.getElement();
    if (!el) return;
    for (const row of el.querySelectorAll<HTMLElement>(".aero-pop-row")) row.classList.toggle("active", row.dataset.aeroId === id);
  }

  // ── Safehome + autoland overlay (INAV; see docs/active/AUTOLAND_SAFEHOME.md) ──────────────────
  function createSafehomeIcon(enabled: boolean): L.DivIcon {
    const bg = enabled ? '#59aa29' : '#888';
    // 20×20 teardrop rotated -45°: the sharp (point) corner ends up ~24px below the box top, centred at
    // x=10 → anchor there so the tip sits on the exact coordinate. box-sizing keeps the 20×20 exact.
    const html = `<div style="box-sizing:border-box;width:20px;height:20px;border:2px solid #000;border-radius:50% 50% 50% 0;transform:rotate(-45deg);background:${bg};box-shadow:0 0 3px rgba(0,0,0,.6);display:flex;align-items:center;justify-content:center"><span style="transform:rotate(45deg);color:#fff;font-size:10px;font-weight:bold;line-height:1">H</span></div>`;
    return L.divIcon({ className: 'safehome-divicon', html, iconSize: [20, 20], iconAnchor: [10, 24] });
  }

  // ── Guided "Fly Here" / loiter-target marker (ArduPilot/PX4) ──────────────────────────────────
  /** Green "G" teardrop for the active Guided target — same geometry/size as the safehome marker so the
   *  two read consistently (green + "G" vs the safehome "H"). */
  function createGuidedTargetIcon(): L.DivIcon {
    const html = `<div style="box-sizing:border-box;width:20px;height:20px;border:2px solid #000;border-radius:50% 50% 50% 0;transform:rotate(-45deg);background:#59aa29;box-shadow:0 0 3px rgba(0,0,0,.6);display:flex;align-items:center;justify-content:center"><span style="transform:rotate(45deg);color:#fff;font-size:10px;font-weight:bold;line-height:1">G</span></div>`;
    return L.divIcon({ className: 'guided-target-divicon', html, iconSize: [20, 20], iconAnchor: [10, 24] });
  }

  /** Show/move/hide the Guided target marker + loiter ring: live while Guided is armed or the FC is in its
   *  guided mode (FC-confirmed via POSITION_TARGET_GLOBAL_INT); in replay the recorded target, no ring. The
   *  fixed-wing ring is the loiter actually flown: the Fly-Here radius, else WP_LOITER_RAD / NAV_LOITER_RAD. */
  function updateGuidedTarget() {
    if (!map) return;
    // A replayed flight shows its recorded target; no loiter ring — the radius is not recorded.
    const replayed = playbackPoint != null;
    const tgt = replayed ? guidedTargetOf(playbackPoint) : get(guidedTarget);
    const fcInGuided = get(activeMode)?.guided === true;
    if (!tgt || (!replayed && (get(connection).status !== 'connected' || !(get(guidedActive) || fcInGuided)))) {
      if (guidedTargetMarker) { guidedTargetMarker.remove(); guidedTargetMarker = undefined; }
      if (guidedLoiterRing) { guidedLoiterRing.remove(); guidedLoiterRing = undefined; }
      return;
    }
    const ll: L.LatLngExpression = [tgt.lat, tgt.lon];
    if (!guidedTargetMarker) {
      guidedTargetMarker = L.marker(ll, { icon: createGuidedTargetIcon(), interactive: false, zIndexOffset: 470 }).addTo(map);
      guidedTargetMarker.bindTooltip(get(t)('control.guidedTarget'), { direction: 'top', offset: [0, -18], opacity: 0.9 });
    } else {
      guidedTargetMarker.setLatLng(ll);
    }
    // Expected loiter track — fixed-wing only (a copter holds the point, no circle).
    const cls = get(arduVehicleClass);
    const fixedWing = cls === 'plane' || cls === 'quadplane';
    const radius = get(guidedParams).loiterRadius ?? get(fcLoiterRadius);
    if (!replayed && fixedWing && radius != null && radius > 0) {
      if (!guidedLoiterRing) {
        guidedLoiterRing = L.circle(ll, {
          radius,
          color: '#59aa29', weight: 1.5, dashArray: '4 6', opacity: 0.85,
          fill: false, interactive: false,
        }).addTo(map);
      } else {
        guidedLoiterRing.setLatLng(ll);
        guidedLoiterRing.setRadius(radius);
      }
    } else if (guidedLoiterRing) {
      guidedLoiterRing.remove();
      guidedLoiterRing = undefined;
    }
  }

  /** Redraw the safehome markers + radius rings (+ approach corridors). Source is the working copy so
   *  edits/drag reflect live. Green max-distance ring is disarmed-only; yellow loiter ring always. */
  function updateSafehome() {
    if (!map) return;
    if (!safehomeLayer) safehomeLayer = L.layerGroup().addTo(map);
    const group = safehomeLayer;
    group.clearLayers();
    if (!get(settings).showSafehomes) return;
    const cfg = get(safehomeWorking);
    if (!cfg) return;
    const armed = (get(telemetry).armingFlags & (1 << ARMING_FLAG_ARMED)) !== 0;
    const conn = get(connection);
    const canEdit = linkHasMsp(conn) && !!conn.fcInfo?.features?.autoland_config;
    const maxDistM = cfg.safehome_max_distance_cm != null ? cfg.safehome_max_distance_cm / 100 : null;
    const loiterM = cfg.loiter_radius_cm != null ? cfg.loiter_radius_cm / 100 : null;
    const approachLenM = cfg.autoland.approach_length_cm != null ? cfg.autoland.approach_length_cm / 100 : 0;

    cfg.safehomes.forEach((sh, i) => {
      if (isSafehomeEmpty(sh)) return;
      const lat = sh.lat / 1e7, lon = sh.lon / 1e7;

      // Rings + approach are only drawn for ENABLED safehomes — a disabled slot keeps just the grey
      // marker (it won't be used for RTH/landing, so its zones/approach are irrelevant).
      if (sh.enabled) {
        // Green max-distance ring — disarmed only (black casing under the dashes for contrast).
        if (maxDistM && !armed) {
          group.addLayer(L.circle([lat, lon], { radius: maxDistM, color: '#000', weight: 4, opacity: 0.4, fill: false, dashArray: '6 6', interactive: false }));
          group.addLayer(L.circle([lat, lon], { radius: maxDistM, color: '#59aa29', weight: 2, opacity: 0.95, fill: false, dashArray: '6 6', interactive: false }));
        }
        // Yellow loiter ring.
        if (loiterM) {
          group.addLayer(L.circle([lat, lon], { radius: loiterM, color: '#000', weight: 4, opacity: 0.35, fill: false, dashArray: '4 5', interactive: false }));
          group.addLayer(L.circle([lat, lon], { radius: loiterM, color: '#f5a623', weight: 2, opacity: 0.95, fill: false, dashArray: '4 5', interactive: false }));
        }
        // Full approach pattern (loiter → downwind → base → final), ≥7.1 with approach data.
        const ap = cfg.approaches.find((a) => a.index === sh.index);
        if (ap && cfg.has_autoland && approachLenM > 0 && loiterM) {
          for (const leg of buildApproachGeometry(lat, lon, { heading1: ap.heading1, heading2: ap.heading2, approachLengthM: approachLenM, loiterRadiusM: loiterM, approachDirection: ap.approach_direction })) {
            const pts = leg.points as L.LatLngExpression[];
            const color = leg.final ? '#f78a05' : '#2e6fff'; // orange final, blue downwind/base (like the INAV configurator)
            group.addLayer(L.polyline(pts, { color: '#000', weight: 4, opacity: 0.3, interactive: false }));
            group.addLayer(L.polyline(pts, { color, weight: 2.5, opacity: 0.95, interactive: false }));
          }
        }
      }
      // Marker — always (grey when disabled); draggable while editing → writes back to the working copy.
      const m = L.marker([lat, lon], { icon: createSafehomeIcon(sh.enabled), draggable: canEdit, zIndexOffset: 480 });
      m.bindTooltip(`${get(t)('safehome.title')} ${i + 1}`, { direction: 'top', offset: [0, -18], opacity: 0.9 });
      if (canEdit) {
        m.on('dragend', () => { const p = m.getLatLng(); setSafehomePosition(i, Math.round(p.lat * 1e7), Math.round(p.lng * 1e7)); });
      }
      group.addLayer(m);
    });
  }

  // ── Geozones overlay (INAV ≥8.0; see docs/active/GEOZONES.md) ─────────────────────────────────
  const gzE7 = (v: number) => Math.round(v * 1e7);

  /** Draggable handle icon: a zone-coloured rounded square for a vertex/centre (with a centred label —
   *  the vertex number, or "GZn" for a circle centre); a small white circle for an edge midpoint insert
   *  handle; a small coloured circle for the circle radius grip. */
  function geozoneHandleIcon(color: string, opts: { mid?: boolean; small?: boolean; label?: string } = {}): L.DivIcon {
    if (opts.mid) {
      const s = 14;
      const html = `<div style="box-sizing:border-box;width:${s}px;height:${s}px;border:2px solid #fff;border-radius:50%;background:rgba(255,255,255,0.55);box-shadow:0 0 3px rgba(0,0,0,.6)"></div>`;
      return L.divIcon({ className: "gz-handle", html, iconSize: [s, s], iconAnchor: [s / 2, s / 2] });
    }
    if (opts.small) {
      const s = 16;
      const html = `<div style="box-sizing:border-box;width:${s}px;height:${s}px;border:2px solid #fff;border-radius:50%;background:${color};box-shadow:0 0 3px rgba(0,0,0,.6)"></div>`;
      return L.divIcon({ className: "gz-handle", html, iconSize: [s, s], iconAnchor: [s / 2, s / 2] });
    }
    const s = 24;
    const html =
      `<div style="box-sizing:border-box;width:${s}px;height:${s}px;border:2px solid #fff;border-radius:5px;background:${color};box-shadow:0 0 3px rgba(0,0,0,.6);` +
      `display:flex;align-items:center;justify-content:center;color:#fff;font-size:10px;font-weight:700;line-height:1">${opts.label ?? ""}</div>`;
    return L.divIcon({ className: "gz-handle", html, iconSize: [s, s], iconAnchor: [s / 2, s / 2] });
  }

  /** WP-style popup for a geozone point: exact lat/lon (+ radius for a circle), Apply + (polygon) Delete. */
  function buildGeozonePopup(zoneId: number, idx: number, isCircle: boolean): HTMLElement {
    const wrap = document.createElement("div");
    wrap.className = "gz-popup";
    const z = get(geozoneWorking)?.zones.find((x) => x.id === zoneId);
    const v = z?.vertices[idx];
    if (!v) return wrap;
    const tr = get(t);
    const field = (label: string, value: string, step: string) => {
      const row = document.createElement("label");
      row.className = "gz-popup-row";
      const span = document.createElement("span");
      span.textContent = label;
      const input = document.createElement("input");
      input.type = "number"; input.step = step; input.value = value;
      row.append(span, input);
      return { row, input };
    };
    const latF = field(tr("geozone.lat"), (v.lat / 1e7).toFixed(7), "0.0000001");
    const lonF = field(tr("geozone.lon"), (v.lon / 1e7).toFixed(7), "0.0000001");
    wrap.append(latF.row, lonF.row);
    let radF: { input: HTMLInputElement } | null = null;
    if (isCircle) {
      const f = field(`${tr("geozone.radius")} (m)`, String(Math.round((z?.radius_cm ?? 0) / 100)), "1");
      wrap.append(f.row); radF = f;
    }
    const btns = document.createElement("div");
    btns.className = "gz-popup-btns";
    const apply = document.createElement("button");
    apply.className = "gz-popup-apply"; apply.textContent = tr("geozone.apply");
    apply.onclick = () => {
      const lat = Number(latF.input.value), lon = Number(lonF.input.value);
      if (isFinite(lat) && isFinite(lon)) setGeozoneVertex(zoneId, idx, gzE7(lat), gzE7(lon));
      if (radF) { const r = Number(radF.input.value); if (isFinite(r) && r > 0) setGeozoneRadius(zoneId, r * 100); }
      map?.closePopup();
    };
    btns.append(apply);
    if (!isCircle && (z?.vertices.length ?? 0) > 3) {
      const del = document.createElement("button");
      del.className = "gz-popup-del"; del.textContent = tr("geozone.delete");
      del.onclick = () => { removeGeozoneVertex(zoneId, idx); map?.closePopup(); };
      btns.append(del);
    }
    wrap.append(btns);
    return wrap;
  }

  /** Redraw the geozone overlay. The plain coloured shapes always show (per the layer toggle / mission
   *  edit mode / geozone edit-lock); the draggable edit markers + popups appear ONLY in edit mode
   *  (`geozoneEditing`). Drags update the shape live and commit to the working store on `dragend`. */
  function updateGeozones() {
    if (!map) return;
    if (!geozoneLayer) geozoneLayer = L.layerGroup().addTo(map);
    const group = geozoneLayer;
    group.clearLayers();
    const editing = get(geozoneEditing);
    if (!get(settings).airspace.layers.geozones.d2 && !get(editMode) && !editing) return;
    const cfg = get(geozoneWorking);
    if (!cfg || !cfg.has_geozones) return;

    for (const zone of cfg.zones) {
      if (zone.vertices.length === 0) continue;
      const st = geozonePathStyle(zone);
      const opts = {
        color: st.color, weight: st.weight, opacity: st.opacity, dashArray: st.dashArray,
        fill: st.fill, fillColor: st.fillColor, fillOpacity: st.fillOpacity, interactive: false,
      };
      const isCircle = zone.shape === GEOZONE_SHAPE_CIRCULAR;
      let center: L.LatLng | undefined;
      let circleLayer: L.Circle | undefined;
      let polyLayer: L.Polygon | undefined;
      if (isCircle) {
        const radius = geozoneRadiusM(zone);
        if (radius == null || radius <= 0) continue;
        const c = zone.vertices[0];
        circleLayer = L.circle([c.lat / 1e7, c.lon / 1e7], { radius, ...opts });
        group.addLayer(circleLayer);
        center = L.latLng(c.lat / 1e7, c.lon / 1e7);
      } else {
        const latlngs = zone.vertices.map((v) => [v.lat / 1e7, v.lon / 1e7] as [number, number]);
        if (latlngs.length < 3) continue;
        polyLayer = L.polygon(latlngs, opts);
        group.addLayer(polyLayer);
        center = polyLayer.getBounds().getCenter();
      }
      // Centroid GZn label — skipped for a circle in edit mode (its centre handle already shows GZn).
      if (center && !(editing && isCircle)) {
        group.addLayer(
          L.tooltip({ permanent: true, direction: "center", className: "geozone-label", opacity: 0.95 })
            .setLatLng(center)
            .setContent(`${get(t)("geozone.abbrev")}${zone.id + 1}`),
        );
      }

      if (!editing) continue;
      const color = geozoneColor(zone);

      if (isCircle && circleLayer) {
        const c = zone.vertices[0];
        const clat = c.lat / 1e7, clon = c.lon / 1e7;
        const radiusM = geozoneRadiusM(zone)!;
        const cm = L.marker([clat, clon], { draggable: true, icon: geozoneHandleIcon(color, { label: `GZ${zone.id + 1}` }), zIndexOffset: 700 });
        const edge = destinationPoint(clat, clon, 90, radiusM);
        const rm = L.marker([edge.lat, edge.lon], { draggable: true, icon: geozoneHandleIcon(color, { small: true }), zIndexOffset: 700 });
        cm.on("drag", () => { const p = cm.getLatLng(); circleLayer!.setLatLng(p); const e = destinationPoint(p.lat, p.lng, 90, circleLayer!.getRadius()); rm.setLatLng([e.lat, e.lon]); });
        cm.on("dragend", () => { const p = cm.getLatLng(); setGeozoneVertex(zone.id, 0, gzE7(p.lat), gzE7(p.lng)); });
        cm.bindPopup(buildGeozonePopup(zone.id, 0, true), { className: "gz-popup-container" });
        rm.on("drag", () => { const p = rm.getLatLng(); const cll = circleLayer!.getLatLng(); circleLayer!.setRadius(haversineDistance(cll.lat, cll.lng, p.lat, p.lng)); });
        rm.on("dragend", () => { const p = rm.getLatLng(); const cll = circleLayer!.getLatLng(); setGeozoneRadius(zone.id, Math.round(haversineDistance(cll.lat, cll.lng, p.lat, p.lng) * 100)); });
        group.addLayer(cm); group.addLayer(rm);
      } else if (polyLayer) {
        const live = zone.vertices.map((v) => [v.lat / 1e7, v.lon / 1e7] as [number, number]);
        zone.vertices.forEach((v, idx) => {
          const m = L.marker([v.lat / 1e7, v.lon / 1e7], { draggable: true, icon: geozoneHandleIcon(color, { label: String(idx + 1) }), zIndexOffset: 700 });
          m.on("drag", () => { const p = m.getLatLng(); live[idx] = [p.lat, p.lng]; polyLayer!.setLatLngs(live); });
          m.on("dragend", () => { const p = m.getLatLng(); setGeozoneVertex(zone.id, idx, gzE7(p.lat), gzE7(p.lng)); });
          m.bindPopup(buildGeozonePopup(zone.id, idx, false), { className: "gz-popup-container" });
          group.addLayer(m);
        });
        // Edge midpoint handles → click inserts a new vertex there.
        const n = zone.vertices.length;
        for (let i = 0; i < n; i++) {
          const a = zone.vertices[i], b = zone.vertices[(i + 1) % n];
          const mlat = (a.lat + b.lat) / 2 / 1e7, mlon = (a.lon + b.lon) / 2 / 1e7;
          const mm = L.marker([mlat, mlon], { icon: geozoneHandleIcon(color, { mid: true }), zIndexOffset: 650, title: get(t)("geozone.insertVertex") });
          mm.on("click", () => insertGeozoneVertex(zone.id, i, gzE7(mlat), gzE7(mlon)));
          group.addLayer(mm);
        }
      }
    }
  }

  // ── Geofence overlay (ArduPilot/PX4; see docs/active/GEOFENCE.md) ──────────────────────────────
  /** WP-style popup for a fence point: exact lat/lon (+ radius for a circle), Apply + (polygon) Delete.
   *  Fence zones are identified by ARRAY INDEX (no id, unlike geozones). */
  function buildFencePopup(index: number, vi: number, isCircle: boolean): HTMLElement {
    const wrap = document.createElement("div");
    wrap.className = "gz-popup";
    const z = get(fenceWorking)?.zones[index];
    const v = z?.vertices[vi];
    if (!v) return wrap;
    const tr = get(t);
    const field = (label: string, value: string, step: string) => {
      const row = document.createElement("label");
      row.className = "gz-popup-row";
      const span = document.createElement("span");
      span.textContent = label;
      const input = document.createElement("input");
      input.type = "number"; input.step = step; input.value = value;
      row.append(span, input);
      return { row, input };
    };
    const latF = field(tr("geozone.lat"), (v.lat / 1e7).toFixed(7), "0.0000001");
    const lonF = field(tr("geozone.lon"), (v.lon / 1e7).toFixed(7), "0.0000001");
    wrap.append(latF.row, lonF.row);
    let radF: { input: HTMLInputElement } | null = null;
    if (isCircle) {
      const f = field(`${tr("geozone.radius")} (m)`, String(Math.round((z?.radius_cm ?? 0) / 100)), "1");
      wrap.append(f.row); radF = f;
    }
    const btns = document.createElement("div");
    btns.className = "gz-popup-btns";
    const apply = document.createElement("button");
    apply.className = "gz-popup-apply"; apply.textContent = tr("geozone.apply");
    apply.onclick = () => {
      const lat = Number(latF.input.value), lon = Number(lonF.input.value);
      if (isFinite(lat) && isFinite(lon)) setFenceVertex(index, vi, gzE7(lat), gzE7(lon));
      if (radF) { const r = Number(radF.input.value); if (isFinite(r) && r > 0) setFenceRadius(index, r * 100); }
      map?.closePopup();
    };
    btns.append(apply);
    if (!isCircle && (z?.vertices.length ?? 0) > 3) {
      const del = document.createElement("button");
      del.className = "gz-popup-del"; del.textContent = tr("geozone.delete");
      del.onclick = () => { removeFenceVertex(index, vi); map?.closePopup(); };
      btns.append(del);
    }
    wrap.append(btns);
    return wrap;
  }

  /** Redraw the geofence overlay. Mirrors `updateGeozones` but index-based and simpler (no per-zone
   *  action/altitude). Plain coloured shapes show per the layer toggle / mission edit mode / fence
   *  edit-lock; draggable handles + popups appear ONLY when the fence edit-lock is on (`fenceEditing`). */
  function updateFence() {
    if (!map) return;
    if (!fenceLayer) fenceLayer = L.layerGroup().addTo(map);
    const group = fenceLayer;
    group.clearLayers();
    const editing = get(fenceEditing);
    if (!get(settings).airspace.layers.fence.d2 && !get(editMode) && !editing) return;
    const cfg = get(fenceWorking);
    if (!cfg || !cfg.has_fence) return;

    cfg.zones.forEach((zone, index) => {
      if (zone.vertices.length === 0) return;
      const st = fencePathStyle(zone);
      const opts = {
        color: st.color, weight: st.weight, opacity: st.opacity,
        fill: st.fill, fillColor: st.fillColor, fillOpacity: st.fillOpacity, interactive: false,
      };
      const isCircle = zone.shape === FENCE_SHAPE_CIRCLE;
      let center: L.LatLng | undefined;
      let circleLayer: L.Circle | undefined;
      let polyLayer: L.Polygon | undefined;
      if (isCircle) {
        const radius = fenceRadiusM(zone);
        if (radius == null || radius <= 0) return;
        const c = zone.vertices[0];
        circleLayer = L.circle([c.lat / 1e7, c.lon / 1e7], { radius, ...opts });
        group.addLayer(circleLayer);
        center = L.latLng(c.lat / 1e7, c.lon / 1e7);
      } else {
        const latlngs = zone.vertices.map((v) => [v.lat / 1e7, v.lon / 1e7] as [number, number]);
        if (latlngs.length < 3) return;
        polyLayer = L.polygon(latlngs, opts);
        group.addLayer(polyLayer);
        center = polyLayer.getBounds().getCenter();
      }
      // Centroid Fn label — skipped for a circle in edit mode (its centre handle already shows Fn).
      if (center && !(editing && isCircle)) {
        group.addLayer(
          L.tooltip({ permanent: true, direction: "center", className: "geozone-label", opacity: 0.95 })
            .setLatLng(center)
            .setContent(`${get(t)("fence.abbrev")}${index + 1}`),
        );
      }

      if (!editing) return;
      const color = fenceColor(zone);

      if (isCircle && circleLayer) {
        const c = zone.vertices[0];
        const clat = c.lat / 1e7, clon = c.lon / 1e7;
        const radiusM = fenceRadiusM(zone)!;
        const cm = L.marker([clat, clon], { draggable: true, icon: geozoneHandleIcon(color, { label: `${get(t)("fence.abbrev")}${index + 1}` }), zIndexOffset: 700 });
        const edge = destinationPoint(clat, clon, 90, radiusM);
        const rm = L.marker([edge.lat, edge.lon], { draggable: true, icon: geozoneHandleIcon(color, { small: true }), zIndexOffset: 700 });
        cm.on("drag", () => { const p = cm.getLatLng(); circleLayer!.setLatLng(p); const e = destinationPoint(p.lat, p.lng, 90, circleLayer!.getRadius()); rm.setLatLng([e.lat, e.lon]); });
        cm.on("dragend", () => { const p = cm.getLatLng(); setFenceVertex(index, 0, gzE7(p.lat), gzE7(p.lng)); });
        cm.bindPopup(buildFencePopup(index, 0, true), { className: "gz-popup-container" });
        rm.on("drag", () => { const p = rm.getLatLng(); const cll = circleLayer!.getLatLng(); circleLayer!.setRadius(haversineDistance(cll.lat, cll.lng, p.lat, p.lng)); });
        rm.on("dragend", () => { const p = rm.getLatLng(); const cll = circleLayer!.getLatLng(); setFenceRadius(index, Math.round(haversineDistance(cll.lat, cll.lng, p.lat, p.lng) * 100)); });
        group.addLayer(cm); group.addLayer(rm);
      } else if (polyLayer) {
        const live = zone.vertices.map((v) => [v.lat / 1e7, v.lon / 1e7] as [number, number]);
        zone.vertices.forEach((v, vi) => {
          const m = L.marker([v.lat / 1e7, v.lon / 1e7], { draggable: true, icon: geozoneHandleIcon(color, { label: String(vi + 1) }), zIndexOffset: 700 });
          m.on("drag", () => { const p = m.getLatLng(); live[vi] = [p.lat, p.lng]; polyLayer!.setLatLngs(live); });
          m.on("dragend", () => { const p = m.getLatLng(); setFenceVertex(index, vi, gzE7(p.lat), gzE7(p.lng)); });
          m.bindPopup(buildFencePopup(index, vi, false), { className: "gz-popup-container" });
          group.addLayer(m);
        });
        // Edge midpoint handles → click inserts a new vertex there.
        const n = zone.vertices.length;
        for (let i = 0; i < n; i++) {
          const a = zone.vertices[i], b = zone.vertices[(i + 1) % n];
          const mlat = (a.lat + b.lat) / 2 / 1e7, mlon = (a.lon + b.lon) / 2 / 1e7;
          const mm = L.marker([mlat, mlon], { icon: geozoneHandleIcon(color, { mid: true }), zIndexOffset: 650, title: get(t)("geozone.insertVertex") });
          mm.on("click", () => insertFenceVertex(index, i, gzE7(mlat), gzE7(mlon)));
          group.addLayer(mm);
        }
      }
    });
  }

  // ── Rally points overlay (ArduPilot/PX4; see docs/active/GEOFENCE.md) ──────────────────────────
  const RALLY_COLOR = "#59aa29"; // green = "safe return"

  /** WP-style popup for a rally point: exact lat/lon + altitude (m, relative to home), Apply + Delete. */
  function buildRallyPopup(index: number): HTMLElement {
    const wrap = document.createElement("div");
    wrap.className = "gz-popup";
    const p = get(rallyWorking)?.points[index];
    if (!p) return wrap;
    const tr = get(t);
    const field = (label: string, value: string, step: string) => {
      const row = document.createElement("label");
      row.className = "gz-popup-row";
      const span = document.createElement("span");
      span.textContent = label;
      const input = document.createElement("input");
      input.type = "number"; input.step = step; input.value = value;
      row.append(span, input);
      return { row, input };
    };
    const latF = field(tr("geozone.lat"), (p.lat / 1e7).toFixed(7), "0.0000001");
    const lonF = field(tr("geozone.lon"), (p.lon / 1e7).toFixed(7), "0.0000001");
    const altF = field(`${tr("rally.alt")} (m)`, String(Math.round(p.alt_cm / 100)), "1");
    wrap.append(latF.row, lonF.row, altF.row);
    const btns = document.createElement("div");
    btns.className = "gz-popup-btns";
    const apply = document.createElement("button");
    apply.className = "gz-popup-apply"; apply.textContent = tr("geozone.apply");
    apply.onclick = () => {
      const lat = Number(latF.input.value), lon = Number(lonF.input.value), alt = Number(altF.input.value);
      if (isFinite(lat) && isFinite(lon)) setRallyPoint(index, gzE7(lat), gzE7(lon));
      if (isFinite(alt)) setRallyAlt(index, alt * 100);
      map?.closePopup();
    };
    btns.append(apply);
    wrap.append(btns);
    return wrap;
  }

  /** Redraw the rally-points overlay. Static labelled markers show per the layer toggle / mission edit
   *  mode / rally edit-lock; markers become draggable (with a popup) only when the edit-lock is on. */
  function updateRally() {
    if (!map) return;
    if (!rallyLayer) rallyLayer = L.layerGroup().addTo(map);
    const group = rallyLayer;
    group.clearLayers();
    const editing = get(rallyEditing);
    if (!get(settings).airspace.layers.rally.d2 && !get(editMode) && !editing) return;
    const cfg = get(rallyWorking);
    if (!cfg || !cfg.has_rally) return;

    cfg.points.forEach((p, index) => {
      const lat = p.lat / 1e7, lon = p.lon / 1e7;
      const m = L.marker([lat, lon], {
        draggable: editing,
        icon: geozoneHandleIcon(RALLY_COLOR, { label: `${get(t)("rally.abbrev")}${index + 1}` }),
        zIndexOffset: 700,
      });
      if (editing) {
        m.on("dragend", () => { const ll = m.getLatLng(); setRallyPoint(index, gzE7(ll.lat), gzE7(ll.lng)); });
        m.bindPopup(buildRallyPopup(index), { className: "gz-popup-container" });
      }
      group.addLayer(m);
    });
  }

  /** Red overlay for the mission legs flagged by the geozone safety check (NFZ crossing / leaving an
   *  inclusion zone). Hint only. */
  function updateGeozoneViolations() {
    if (!map) return;
    // A dedicated pane BELOW the overlay pane (400) so the red renders *behind* the mission path —
    // it peeks out as a red outline/halo rather than covering the path (mirrors the 3D look).
    if (!map.getPane("gzViolation")) {
      map.createPane("gzViolation");
      const p = map.getPane("gzViolation");
      if (p) { p.style.zIndex = "395"; p.style.pointerEvents = "none"; }
    }
    if (!geozoneViolationLayer) geozoneViolationLayer = L.layerGroup().addTo(map);
    const group = geozoneViolationLayer;
    group.clearLayers();
    const res = get(geozoneMissionResult);
    if (!res.active || res.segments.length === 0) return;
    for (const seg of res.segments) {
      const pts: [number, number][] = [[seg.a.lat, seg.a.lon], [seg.b.lat, seg.b.lon]];
      group.addLayer(L.polyline(pts, { color: "#ff2d2d", weight: 9, opacity: 0.9, interactive: false, pane: "gzViolation" }));
    }
  }

  /** Map click → list *all* airspaces stacked at that point (per-polygon popups would hide one another),
   *  sorted by lower limit so the lowest/most-relevant is on top, then the custom-layer shapes there. */
  function onAirspaceClick(e: L.LeafletMouseEvent) {
    if (!map) return;
    if (get(editMode) || get(arduEditMode)) return; // editing waypoints (INAV or Ardu/PX4) → don't pop the airspace list
    if (activeSurveyPattern.isActive) return; // the survey pattern generator owns map clicks
    if (guidedClickArmed()) return; // Guided "fly here" owns the click → don't also pop the airspace list
    selectAirspace(null); // every other map click drops the highlight
    // Toggle: if the list popup is already open, a second map click just dismisses it.
    if (aeroPopup && aeroPopup.isOpen()) {
      map.closePopup(aeroPopup);
      aeroPopup = undefined;
      return;
    }
    const { lat, lng } = e.latlng;
    let hits: Airspace[] = [];
    if ($settings.airspace.enabled) {
      const all = drawnAirspaces.filter((a) => airspaceContainsPoint(a, lat, lng));
      // Drop unclassified "free" airspace when a classified/critical one covers the same point; if there
      // are only unclassified ones here, still show them (better than an empty popup).
      const relevant = all.filter(airspaceIsRelevant);
      hits = (relevant.length ? relevant : all).sort((a, b) => a.lower.valueM - b.lower.valueM);
    }
    const custom = customShapes?.hitTest(e.latlng) ?? [];
    if (hits.length === 0 && custom.length === 0) return;
    // closeOnClick:false → the map click is handled here (toggle), not by Leaflet's auto-close.
    aeroPopup = L.popup({ maxWidth: 280, closeOnClick: false, className: "gz-popup-container" })
      .setLatLng(e.latlng)
      .setContent(buildAeroListPopup(hits, custom))
      .openOn(map);
  }

  /** OpenAIP and file text goes in as text only; Leaflet keeps clicks inside a popup off the map's click handlers. */
  function buildAeroListPopup(hits: Airspace[], custom: CustomHit[]): HTMLElement {
    const tr = get(t);
    const list = document.createElement("div");
    list.className = "aero-pop";
    for (const a of hits) {
      const row = document.createElement("button");
      row.type = "button";
      row.className = "aero-pop-row";
      row.dataset.aeroId = a.id;
      row.style.setProperty("--aero-color", airspaceStyle(a).color);
      const name = document.createElement("span");
      name.className = "aero-pop-name";
      name.textContent = a.name;
      const sub = document.createElement("span");
      sub.className = "aero-pop-sub";
      const parts = [a.typeName];
      if (a.icaoClassName !== "?") parts.push(tr("airspace.icaoClass", { values: { cls: a.icaoClassName } }));
      parts.push(`${a.lower.label} – ${a.upper.label}`);
      sub.textContent = parts.join(" · ");
      row.append(name, sub);
      row.addEventListener("click", () => selectAirspace(a.id));
      list.append(row);
    }
    for (const h of custom) {
      const row = document.createElement(h.text ? "button" : "div");
      row.className = h.text ? "aero-pop-row" : "aero-pop-row aero-pop-static";
      if (row instanceof HTMLButtonElement) row.type = "button";
      row.style.setProperty("--aero-color", h.color);
      const name = document.createElement("span");
      name.className = "aero-pop-name";
      name.textContent = h.name || h.folder || tr("mapLayers.unnamed");
      const sub = document.createElement("span");
      sub.className = "aero-pop-sub";
      sub.textContent = h.layer;
      row.append(name, sub);
      list.append(row);
      if (!h.text) continue;
      const text = document.createElement("div");
      text.className = "aero-pop-text";
      text.textContent = h.text;
      text.hidden = true;
      list.append(text);
      row.addEventListener("click", () => {
        text.hidden = !text.hidden;
        aeroPopup?.update();
      });
    }
    return list;
  }

  // ── Guided "fly here" (vehicle control) ── with Guided on (MAVLink ArduPilot/PX4) a map click opens a
  // "Fly Here" popup sending MAV_CMD_DO_REPOSITION (docs/active/VEHICLE_CONTROL.md); rules shared with the
  // 3D map live in controllers/guidedClick.
  let guidedPopup: L.Popup | undefined;
  let guidedForm: ReturnType<typeof mount> | undefined;

  function closeGuidedPopup() {
    if (guidedForm) { void unmount(guidedForm); guidedForm = undefined; }
    if (guidedPopup) { map?.closePopup(guidedPopup); guidedPopup = undefined; }
  }

  function onGuidedClick(e: L.LeafletMouseEvent) {
    if (!map || !guidedClickArmed()) return;
    if (mapClickOwnedByEditor()) return;
    // Ignore clicks that originate inside an open popup (e.g. the "Fly Here" button) — they must not
    // open a second target popup at the cursor.
    const tgt = e.originalEvent?.target as HTMLElement | undefined;
    if (tgt?.closest?.(".leaflet-popup")) return;
    // Toggle off if a popup is already open at the previous click.
    if (guidedPopup && guidedPopup.isOpen()) {
      closeGuidedPopup();
      return;
    }
    const { lat, lng } = e.latlng;
    const multirotor = guidedTargetMultirotor();

    // Mount the Svelte form (NumberStepper fields) into the popup container.
    const el = document.createElement("div");
    el.className = "guided-popup";
    guidedForm = mount(GuidedTargetForm, {
      target: el,
      props: {
        lat, lon: lng, multirotor,
        onfly: (flat: number, flon: number, p: GuidedParams) => {
          sendGuidedTarget(flat, flon, p); // re-checks the arming at send time
          // Defer the close so the originating click finishes bubbling first (the popup is still in
          // the DOM, so the in-popup guard above suppresses a stray second popup).
          setTimeout(closeGuidedPopup, 0);
        },
      },
    });

    // 300: the fixed-wing form's two NumberSteppers (~132 px each) plus their gap need ~274 px.
    guidedPopup = L.popup({ maxWidth: 300, closeOnClick: false, className: "guided-popup-wrap" })
      .setLatLng(e.latlng)
      .setContent(el)
      .openOn(map);
    // Stop clicks inside the popup from propagating to the map (the canonical Leaflet fix applied to
    // the actual popup container, not just the inner content node).
    const popEl = guidedPopup.getElement();
    if (popEl) {
      L.DomEvent.disableClickPropagation(popEl);
      L.DomEvent.disableScrollPropagation(popEl);
    }
    // Unmount the form when the popup is dismissed by any means (Leaflet close button / Esc).
    guidedPopup.on("remove", () => { if (guidedForm) { void unmount(guidedForm); guidedForm = undefined; } });
  }

  // Close the Guided target popup as soon as the Guided toggle is switched off in the panel — so a
  // reposition can't be sent while Guided is disabled in the UI.
  $effect(() => { if (!$guidedActive) closeGuidedPopup(); });
  // …and when the active vehicle changes: a popup opened for one vehicle (e.g. already in GUIDED, toggle
  // never pressed) must not send its target and params to the next one.
  $effect(() => { void $activeVehicleId; closeGuidedPopup(); });

  // Guided loiter-target marker follows the guided state + the set target (and hides on disconnect).
  $effect(() => { void $guidedActive; void $guidedTarget; void $connection; void $activeMode; void $guidedParams; void $fcLoiterRadius; if (map) updateGuidedTarget(); });

  // Redraw on enable-toggle, new data, or visibility change (data/visibility via subscriptions below).
  $effect(() => { void $settings.airspace.enabled; void $editMode; void $arduEditMode; void activeSurveyPattern.isActive; if (map) updateAirspace(); });
  $effect(() => { void $settings.showSafehomes; if (map) updateSafehome(); });
  // Geozones: redraw on layer-toggle / mission edit-mode / geozone edit-lock change (the last toggles
  // the editable markers).
  $effect(() => { void $settings.airspace.layers.geozones.d2; void $editMode; void $geozoneEditing; if (map) updateGeozones(); });
  // Geofence: same trigger set (layer toggle / mission edit-mode / fence edit-lock).
  $effect(() => { void $settings.airspace.layers.fence.d2; void $editMode; void $fenceEditing; if (map) updateFence(); });
  // Rally points: same trigger set (layer toggle / mission edit-mode / rally edit-lock).
  $effect(() => { void $settings.airspace.layers.rally.d2; void $editMode; void $rallyEditing; if (map) updateRally(); });
  // Toggle the heading/course/turn nose lines on/off (clears or redraws immediately, not just next frame).
  $effect(() => { void $settings.directionLines; if (map) redrawDirLines(); });

  // Follow mode (bindable prop): free = manual; follow = centred on the UAV; heading-follow = centred +
  // rotated with heading.
  let mapHeading = 0;

  // ── Position smoothing ── telemetry/playback arrives at ~2 Hz; a rAF loop eases the displayed position
  // toward the latest target (exponential, ~250 ms), decoupled from the update rate. Large jumps (scrub, new
  // flight, first fix) snap.
  interface FollowPt { lat: number; lon: number; heading: number; pitch: number; roll: number; course: number; speed: number; turnRate: number; }
  let followTarget: FollowPt | null = null;
  let followCurrent: FollowPt | null = null;
  let activeFollowMarker: L.Marker | undefined;
  let activeColor = '#37a8db';
  let followRaf: number | null = null;
  let followLastT = 0;
  // The 2D map stays mounted under the 3D view (it holds the live track), but its follow loop must NOT run
  // there: rasterising the model and re-centring the hidden map cost 3–10 % of the main thread. Targets are
  // still recorded and the switch back snaps to the newest; the trail append keeps running.
  let followParked = false;
  // True only while applyFollowFrame() recentres. Leaflet fires `moveend` SYNCHRONOUSLY inside setView, so
  // saveMapState would persist the follow centre 60×/s — a settings write inside the render flush
  // (effect_update_depth_exceeded). The follow centre is not user map state.
  let followDrivingView = false;
  const FOLLOW_TAU_MS = 200; // exp. time constant (~250 ms to mostly catch up)
  const FOLLOW_SNAP_M = 300; // jump farther than this → snap, don't glide

  /** Set the latest position + attitude target; the rAF loop eases the position toward it. */
  function setFollowTarget(lat: number, lon: number, heading: number, pitch: number, roll: number, color: string, marker: L.Marker | undefined, course = heading, speed = 0, timeMs = 0) {
    if (!isValidGpsCoordinate(lat, lon)) return;
    activeFollowMarker = marker;
    activeColor = color;

    // Turn rate from dCOG/dt of the EKF course. Sample ONLY on a fresh COG (`course !== prevCog`): the store also
    // fires for attitude/analog and MAVLink re-emits the same COG from GPS_RAW_INT — stale repeats decay the
    // estimate between GPS updates and spike it after. Only trusted while moving.
    if (speed > DIR_COG_MIN_SPEED && timeMs > 0) {
      if (prevCog == null) {
        prevCog = course; prevCogTs = timeMs;
      } else if (course !== prevCog) {
        const dtS = (timeMs - prevCogTs) / 1000;
        if (dtS >= 0.05 && dtS < 4) {
          const dCog = ((course - prevCog + 540) % 360) - 180;
          turnRateDegS += ((dCog / dtS) - turnRateDegS) * 0.4; // low-pass (responsive at the ~2–4 Hz COG rate)
          prevCog = course; prevCogTs = timeMs;
        } else if (dtS >= 4) {
          turnRateDegS = 0; prevCog = course; prevCogTs = timeMs; // gap / scrub → reset
        }
        // dtS < 0.05 (a changed-COG burst, rare) → skip; wait for a real interval
      }
      // course unchanged → stale repeat (attitude/burst/duplicate GPS) → ignore
    } else {
      turnRateDegS = 0;
      prevCog = speed > DIR_COG_MIN_SPEED ? course : null;
      prevCogTs = timeMs;
    }

    // Arc show/hide hysteresis on the source time base: start only above TURN_SHOW_RATE (a real turn),
    // then stay visible while ≥ TURN_KEEP_RATE and for TURN_HOLD_MS after it drops below.
    const absRate = Math.abs(turnRateDegS);
    if (absRate >= TURN_KEEP_RATE) turnArcLastActiveTs = timeMs;
    if (!turnArcShown && absRate > TURN_SHOW_RATE) turnArcShown = true;
    else if (turnArcShown && timeMs - turnArcLastActiveTs > TURN_HOLD_MS) turnArcShown = false;

    followTarget = { lat, lon, heading, pitch, roll, course, speed, turnRate: turnRateDegS };
    reportVehicleOnMap(lat, lon);
    if (mapViewMode === '3d') {
      followParked = true;
      return;
    }
    if (!followCurrent) {
      followCurrent = { ...followTarget };
      applyFollowFrame();
    } else if (L.latLng(followCurrent.lat, followCurrent.lon).distanceTo([lat, lon]) > FOLLOW_SNAP_M) {
      followCurrent = { ...followTarget };
      turnRateDegS = 0; prevCog = null; turnArcShown = false;
      applyFollowFrame();
    }
    if (followRaf == null) {
      followLastT = 0;
      followRaf = requestFrame(followLoop);
    }
  }

  function followLoop(t: number) {
    if (!followTarget || !followCurrent) { followRaf = null; return; }
    if (mapViewMode === '3d') { followRaf = null; followParked = true; return; }
    const dt = followLastT ? Math.min(120, t - followLastT) : 16;
    followLastT = t;
    const k = 1 - Math.exp(-dt / FOLLOW_TAU_MS); // framerate-normalized ease
    followCurrent.lat += (followTarget.lat - followCurrent.lat) * k;
    followCurrent.lon += (followTarget.lon - followCurrent.lon) * k;
    const dh = ((followTarget.heading - followCurrent.heading + 540) % 360) - 180; // shortest path
    followCurrent.heading = (followCurrent.heading + dh * k + 360) % 360;
    followCurrent.pitch += (followTarget.pitch - followCurrent.pitch) * k;
    const dr = ((followTarget.roll - followCurrent.roll + 540) % 360) - 180; // shortest path (handles ±180 inversion)
    followCurrent.roll += dr * k;
    const dc = ((followTarget.course - followCurrent.course + 540) % 360) - 180; // course, shortest path
    followCurrent.course = (followCurrent.course + dc * k + 360) % 360;
    followCurrent.speed += (followTarget.speed - followCurrent.speed) * k;
    followCurrent.turnRate += (followTarget.turnRate - followCurrent.turnRate) * k; // eased → smooth arc
    applyFollowFrame();
    const dist = L.latLng(followCurrent.lat, followCurrent.lon).distanceTo([followTarget.lat, followTarget.lon]);
    if (dist < 0.5 && Math.abs(dh) < 0.3 && Math.abs(followTarget.pitch - followCurrent.pitch) < 0.3 && Math.abs(dr) < 0.3 && Math.abs(dc) < 0.3 && Math.abs(followTarget.turnRate - followCurrent.turnRate) < 0.3) {
      followCurrent = { ...followTarget }; // settled — snap exactly + stop until next target
      applyFollowFrame();
      followDrivingView = true;
      followMoveEnd(); // the rationed moveend (panToVisualCentre) — the listeners see the final view
      followDrivingView = false;
      followRaf = null;
      return;
    }
    followRaf = requestFrame(followLoop);
  }

  /** How far (container px) the VISUAL centre sits left of / above Leaflet's container centre. Only the
   *  unrotated container needs it: the heading-up square is itself centred on the visual centre
   *  (applyHeadingUpSize). */
  function centerOffsetX(): number {
    return mapContainer?.classList.contains('heading-up') ? 0 : centerInsetRight / 2;
  }
  function centerOffsetY(): number {
    return mapContainer?.classList.contains('heading-up') ? 0 : centerInsetBottom / 2;
  }

  /** setView that puts `ll` at the VISUAL centre (the middle of the uncovered map area), not at the
   *  container centre — identical to map.setView when nothing covers the map. Pixel math at the
   *  target zoom, so the result doesn't depend on the current view. */
  function centerOn(ll: L.LatLngExpression, zoom: number, options?: L.ZoomPanOptions) {
    if (!map) return;
    const dx = centerOffsetX();
    const dy = centerOffsetY();
    if (dx === 0 && dy === 0) {
      map.setView(ll, zoom, options);
      return;
    }
    const target = map.unproject(map.project(L.latLng(ll), zoom).add(L.point(dx, dy)), zoom);
    map.setView(target, zoom, options);
  }

  /** The view the 3D camera matches on a seamless switch: visual centre, zoom, bearing at the screen top. */
  export function getView(): MapView2d | null {
    if (!map) return null;
    const size = map.getSize();
    const c = map.containerPointToLatLng(L.point(size.x / 2 - centerOffsetX(), size.y / 2 - centerOffsetY()));
    return { lat: c.lat, lon: c.lng, zoom: map.getZoom(), bearingDeg: -mapRotationDeg };
  }

  /** The 3D view handed over on a switch, without animation: only a free map takes it (the fleet fit keeps its own). */
  export function showView(lat: number, lon: number, zoom: number) {
    if (!map || miniControls || viewMode !== 'free') return;
    centerOn([lat, lon], zoom, { animate: false });
  }

  /** 3D → 2D: resume from the newest target without gliding in from a minutes-old position. */
  $effect(() => {
    if (mapViewMode !== '2d' || !followParked) return;
    followParked = false;
    if (!followTarget) return;
    followCurrent = { ...followTarget };
    applyFollowFrame();
  });

  let mapRotationDeg = 0;
  /** Rotates the map container (`null` = north-up). The variable goes only to the panes that hold
   *  upright elements: on the container it would restyle every tile and path on each follow frame. */
  function setMapRotation(deg: number | null): void {
    if (!mapContainer) return;
    mapRotationDeg = deg ?? 0;
    const value = `${deg ?? 0}deg`;
    mapContainer.style.transform = deg === null ? '' : `rotate(${value})`;
    const panes = mapContainer.querySelectorAll<HTMLElement>(
      '.leaflet-map-pane > .leaflet-pane:not(.leaflet-tile-pane):not(.leaflet-overlay-pane), .leaflet-control-container',
    );
    for (const el of panes) el.style.setProperty('--map-rotation', value);
  }

  function applyFollowFrame() {
    if (!map || !followCurrent) return;
    const ll: L.LatLngExpression = [followCurrent.lat, followCurrent.lon];
    if (activeFollowMarker) {
      activeFollowMarker.setLatLng(ll);
      const t = followTarget ?? followCurrent;
      const d = modelDrawn;
      if (
        !d || d.marker !== activeFollowMarker || d.color !== activeColor ||
        Math.abs(t.pitch - d.pitch) >= MODEL_TILT_STEP_DEG ||
        Math.abs(((t.roll - d.roll + 540) % 360) - 180) >= MODEL_TILT_STEP_DEG
      ) {
        modelDrawn = { marker: activeFollowMarker, color: activeColor, pitch: t.pitch, roll: t.roll };
        drawModel(activeFollowMarker, 0, t.pitch, t.roll, activeColor);
      }
      turnModel(activeFollowMarker, t.heading);
    }
    redrawDirLines();
    // The rotation is independent of Leaflet's view, so it keeps turning through a zoom or a pinch.
    if (viewMode === 'heading-follow' && !followHeld()) {
      mapHeading = followCurrent.heading;
      setMapRotation(-mapHeading);
    }
    // Don't fight a zoom animation (it would snap mid-zoom; the zoomanim hook in onMount heads for the aircraft).
    if ((viewMode === 'follow' || viewMode === 'heading-follow') && !followHeld() && !(map as unknown as { _animatingZoom?: boolean })._animatingZoom) {
      followDrivingView = true;
      if (pinching()) anchorPinch(ll);
      else panToVisualCentre(ll); // fires moveend synchronously → saveMapState (guarded)
      followDrivingView = false;
    }
  }

  /** Leaflet's touch-zoom handler, the fields the follow modes lean on (1.9.4 privates — they are
   *  what the handler itself runs on, so a Leaflet upgrade must revisit `anchorPinch`). */
  interface PinchHandler {
    _zooming?: boolean;
    _startLatLng?: L.LatLng;
    _center?: L.LatLng;
  }
  interface MapInternals {
    _animatingZoom?: boolean;
    _animateToCenter?: L.LatLng;
    _move(center: L.LatLng, zoom: number, data: { pinch: boolean; round: boolean }): void;
  }

  function pinching(): boolean {
    return (map?.touchZoom as unknown as PinchHandler | undefined)?._zooming === true;
  }

  /** The latlng that, placed at Leaflet's container centre at `zoom`, puts `ll` at the VISUAL centre
   *  (the middle of the uncovered map area, see centerOffsetX/Y). */
  function containerCentreFor(m: L.Map, ll: L.LatLngExpression, zoom: number): L.LatLng {
    return m.unproject(m.project(L.latLng(ll), zoom).add(L.point(centerOffsetX(), centerOffsetY())), zoom);
  }

  /** Follow frame during a pinch: Leaflet's handler zooms around the container centre and re-places
   *  `_startLatLng` every touchmove, undoing a pan. So hand it the centre that keeps the aircraft at the visual
   *  centre at the current (fractional) zoom, applied as the handler does; tiles are only retransformed. */
  function anchorPinch(ll: L.LatLngExpression) {
    if (!map) return;
    const tz = map.touchZoom as unknown as PinchHandler;
    const zoom = map.getZoom();
    const c = containerCentreFor(map, ll, zoom);
    tz._startLatLng = c;
    tz._center = c;
    (map as unknown as MapInternals)._move(c, zoom, { pinch: true, round: false });
  }

  /** The per-frame follow recentre: a raw pan, never setView — mid-pinch the zoom is fractional and setView
   *  snaps it, falls through to _resetView, and the tile layer throws EVERY tile away, sixty times a second
   *  (grey map for seconds). A jump larger than the viewport still resets, as it should. */
  function panToVisualCentre(ll: L.LatLngExpression) {
    if (!map) return;
    const size = map.getSize();
    const target = L.point(size.x / 2 - centerOffsetX(), size.y / 2 - centerOffsetY());
    const offset = map.latLngToContainerPoint(ll).subtract(target).round();
    if (!offset.x && !offset.y) return;
    if (!size.contains(offset)) {
      // A jump past the viewport (a snap to a far target): the full reset, as panBy would do it.
      followMoveEnd();
      map.setView(containerCentreFor(map, ll, map.getZoom()), map.getZoom(), { animate: false });
      return;
    }
    // The pan is panBy without animation (only the map pane moves). Events are rationed (followMoveEnd): each
    // moveend makes the SVG renderers re-place their map-sized box — a full vector repaint, sixty times a
    // second, for a pixel of pan.
    const pane = map.getPane('mapPane');
    if (!pane) return;
    if (!followMoving) {
      followMoving = true;
      map.fire('movestart');
    }
    L.DomUtil.setPosition(pane, L.DomUtil.getPosition(pane).subtract(offset));
    map.fire('move');
    if (performance.now() - followMoveEndAt >= FOLLOW_MOVEEND_MS) followMoveEnd();
  }

  /** How often the follow pan fires `moveend` while the aircraft moves. Everything on moveend is a "settle"
   *  action and needs no 60 Hz (tiles load from `move`, own 200 ms throttle); 250 ms keeps a vector layer's
   *  box within its 10 % padding at any flying speed. */
  const FOLLOW_MOVEEND_MS = 250;
  let followMoveEndAt = 0;
  let followMoving = false;

  /** Close the current run of follow pans with the one moveend the listeners are waiting for. */
  function followMoveEnd() {
    followMoveEndAt = performance.now();
    if (!followMoving || !map) return;
    followMoving = false;
    map.fire('moveend');
  }

  function redrawDirLines() {
    if (!map) return;
    if (!$settings.directionLines || !activeFollowMarker || !followCurrent) {
      if (dirDrawn.shown && dirEls) {
        dirEls.root.style.display = 'none';
        dirDrawn.shown = false;
      }
      return;
    }
    if (!dirMarker) {
      // Dedicated pane above the overlay pane (flight track, z=400) but below the marker pane (UAV
      // model, z=600), so the lines sit over the track yet under the aircraft.
      if (!map.getPane('dirLines')) {
        const pane = map.createPane('dirLines');
        pane.style.zIndex = '450';
        pane.style.pointerEvents = 'none';
      }
      // Element order = draw order: the turn arc at the bottom, then the dark casings, then the lines.
      const icon = L.divIcon({
        className: 'dir-lines-icon',
        iconSize: [0, 0],
        html: '<div class="dl"><svg class="dl-arc"><path class="dl-arc-casing"/><path class="dl-arc-line"/></svg>'
          + '<div class="dl-line dl-casing"></div><div class="dl-line dl-casing"></div>'
          + '<div class="dl-line dl-hdg"></div><div class="dl-line dl-cog"></div></div>',
      });
      dirMarker = L.marker([followCurrent.lat, followCurrent.lon], { icon, pane: 'dirLines', interactive: false, keyboard: false }).addTo(map);
      const root = dirMarker.getElement()?.querySelector<HTMLElement>('.dl');
      if (!root) return;
      const lines = root.querySelectorAll<HTMLElement>('.dl-line');
      const arc = root.querySelector<SVGSVGElement>('.dl-arc')!;
      dirEls = { root, hdg: [lines[0], lines[2]], cog: [lines[1], lines[3]], arc, arcPaths: [...arc.querySelectorAll('path')] };
      dirDrawn = { shown: true, hdgLen: '', hdgRot: '', cogLen: '', cogRot: '', arcD: '', arcRot: '' };
    }
    if (!dirEls) return;
    if (!dirDrawn.shown) {
      dirEls.root.style.display = '';
      dirDrawn.shown = true;
    }
    const { lat, lon, heading, course, speed } = followCurrent;
    dirMarker.setLatLng([lat, lon]);
    // Map pixels per metre here and now (Mercator stretches with the latitude).
    const zoom = map.getZoom();
    const ref = destinationPoint(lat, lon, 0, 100);
    const pxPerM = map.project([lat, lon], zoom).distanceTo(map.project([ref.lat, ref.lon], zoom)) / 100;
    const lenPx = speed * DIR_LEAD_S * pxPerM; // the lines represent ground speed
    const px = (v: number) => `${Math.round(v * 2) / 2}px`;
    const turn = (deg: number) => `rotate(${Math.round(deg * 10) / 10}deg)`;
    const write = (els: HTMLElement[], key: 'hdg' | 'cog', len: string, rot: string) => {
      if (dirDrawn[`${key}Len`] !== len) { for (const el of els) el.style.height = len; dirDrawn[`${key}Len`] = len; }
      if (dirDrawn[`${key}Rot`] !== rot) { for (const el of els) el.style.transform = rot; dirDrawn[`${key}Rot`] = rot; }
    };
    write(dirEls.hdg, 'hdg', px(lenPx), turn(heading));
    write(dirEls.cog, 'cog', speed > DIR_COG_MIN_SPEED ? px(lenPx) : '0px', turn(course));

    // Turn arc: hidden when slow or nearly straight — the COG line already shows that case.
    const rate = followCurrent.turnRate; // eased per-frame → smooth
    const sweep = Math.max(-TURN_MAX_SWEEP, Math.min(TURN_MAX_SWEEP, rate * DIR_LEAD_S)); // signed deg
    let d = '';
    if (turnArcShown && speed > DIR_COG_MIN_SPEED && Math.abs(rate) > 0.5 && Math.abs(sweep) > TURN_MIN_SWEEP) {
      // Drawn with the course pointing up; the element is turned to the course. Right turn = clockwise.
      const r = Math.round((speed / (Math.abs(rate) * Math.PI / 180)) * pxPerM * 2) / 2; // turn radius (px)
      const theta = (Math.round(Math.abs(sweep) * 2) / 2) * Math.PI / 180;
      const side = sweep > 0 ? 1 : -1;
      const x = Math.round(side * (r - r * Math.cos(theta)) * 2) / 2;
      const y = Math.round(-r * Math.sin(theta) * 2) / 2;
      d = `M0,0A${r},${r} 0 0 ${side > 0 ? 1 : 0} ${x},${y}`;
    }
    if (dirDrawn.arcD !== d) {
      for (const path of dirEls.arcPaths) path.setAttribute('d', d);
      dirDrawn.arcD = d;
    }
    const arcRot = d ? turn(course) : dirDrawn.arcRot;
    if (dirDrawn.arcRot !== arcRot) { dirEls.arc.style.transform = arcRot; dirDrawn.arcRot = arcRot; }
  }

  let followTitle = $derived.by(() => {
    if (viewMode === 'free') return 'Follow mode: Free';
    if (viewMode === 'follow') return 'Follow mode: Follow';
    if (viewMode === 'fleet') return 'Follow mode: Fleet (frame all vehicles)';
    return 'Follow mode: Heading Follow';
  });

  function updateUavPosition(lat: number, lon: number, heading: number, navState = 0, roll = 0, pitch = 0, course = heading, speed = 0, timeMs = 0) {
    if (!map) return;
    if (!isValidGpsCoordinate(lat, lon)) return;

    const color = getNavStateColor(navState); // marker = nav state (the track shows flight mode) — see COLORED_TRACK_PLAN
    if (!uavMarker) {
      uavMarker = L.marker([lat, lon], { icon: makeModelIcon(modelSizePx(lat)), zIndexOffset: 1000 }).addTo(map);
      // Ctrl/⌘+click on the active vehicle toggles it in the group selection (same gesture as the fleet markers).
      uavMarker.on('click', (e: L.LeafletMouseEvent) => {
        const oe = e.originalEvent;
        if (oe && (oe.ctrlKey || oe.metaKey) && fleetActive) toggleSelected(fleetActive);
      });
    }
    setFollowTarget(lat, lon, heading, pitch, roll, color, uavMarker, course, speed, timeMs); // eases + redraws the model
  }

  /** The live marker goes with its pose: without one its canvas is redrawn empty at the next zoom, and the
   *  empty icon still takes the clicks of what lies under it. The next position builds it again. */
  function dropUavMarker() {
    if (!uavMarker) return;
    if (activeFollowMarker === uavMarker) activeFollowMarker = undefined;
    if (modelDrawn?.marker === uavMarker) modelDrawn = null;
    map?.removeLayer(uavMarker);
    uavMarker = undefined;
    if (!playbackMarker) reportVehicleOnMap(null, null);
    redrawDirLines();
  }

  function createHomeIcon(): L.DivIcon {
    return L.divIcon({
      className: "home-icon",
      html: `<div style="width: 24px; height: 24px; display: flex; align-items: center; justify-content: center;
                         background: rgba(39, 174, 96, 0.85); border: 2px solid #fff; border-radius: 50%;
                         font-size: 12px; font-weight: bold; color: white; box-shadow: 0 0 6px rgba(0,0,0,0.4);">H</div>`,
      iconSize: [24, 24],
      iconAnchor: [12, 12],
    });
  }

  /** The green "H": the FC home or a replay's start. Hidden while the ArduPilot take-off stand-in stands there:
   *  one icon per spot. */
  function renderHomeMarker() {
    if (!map) return;
    const h = get(homePosition);
    if (!get(homeMarkerShown) || get(arduTakeoffStandIn)) {
      if (homeMarker) { try { map.removeLayer(homeMarker); } catch {} homeMarker = undefined; }
      return;
    }
    const pos: L.LatLngExpression = [h.lat, h.lon];
    if (homeMarker) {
      homeMarker.setLatLng(pos);
    } else {
      homeMarker = L.marker(pos, { icon: createHomeIcon(), zIndexOffset: 500 }).addTo(map);
    }
  }

  // While set, the active chunk is not redrawn per point: it is synced when it closes and after the batch.
  let trailBatch = false;

  function updateTrail(lat: number, lon: number, modePrimary: string) {
    if (!map) return;
    const pos = L.latLng(lat, lon);

    if (trailCurrentPositions.length > 0 &&
        pos.distanceTo(trailCurrentPositions[trailCurrentPositions.length - 1]) < MIN_TRAIL_DIST) {
      return;
    }

    const color = modeColor(modePrimary);

    // The next chunk starts on the old one's last point, so the line stays continuous.
    const full = trailCurrentPositions.length > TRAIL_CHUNK;
    if ((full || color !== trailCurrentColor) && trailCurrentPositions.length >= 2) {
      if (trailBatch) syncActiveTrail();
      closeActiveTrail();
      trailCurrentPositions = [trailCurrentPositions[trailCurrentPositions.length - 1]];
    }

    trailCurrentColor = color;
    trailCurrentPositions.push(pos);

    if (trailCurrentPositions.length >= 2) {
      if (activeTrailLine) {
        if (!trailBatch) {
          syncActiveTrail();
          activeTrailLine.setStyle({ color });
        }
      } else {
        activeTrailCasing = trackCasing(trailCurrentPositions).addTo(map);
        activeTrailLine = L.polyline(trailCurrentPositions, { color, weight: 3, opacity: TRACK_OPACITY }).addTo(map);
      }
    }
  }

  function syncActiveTrail() {
    activeTrailCasing?.setLatLngs(trailCurrentPositions);
    activeTrailLine?.setLatLngs(trailCurrentPositions);
  }

  /** Trail points the backend buffered while the page was hidden — through the live path, so the
   *  per-mode segments come out as if live. */
  export function appendTrailPoints(points: { lat: number; lon: number; mode: string }[]): void {
    trailBatch = true;
    for (const p of points) updateTrail(p.lat, p.lon, p.mode);
    trailBatch = false;
    syncActiveTrail();
  }

  function clearTrail() {
    for (const seg of trailSegments) { map?.removeLayer(seg); }
    trailSegments = [];
    if (activeTrailLine) { map?.removeLayer(activeTrailLine); activeTrailLine = undefined; }
    if (activeTrailCasing) { map?.removeLayer(activeTrailCasing); activeTrailCasing = undefined; }
    trailCurrentPositions = [];
    trailCurrentColor = '';
  }

  /** Replaces the trail, e.g. with a resumed flight's whole track. */
  export function restoreTrail(points: { lat: number; lon: number; mode: string }[]): void {
    clearTrail();
    appendTrailPoints(points);
  }

  /** Thin plain black trail of GPS movement while disarmed (monitoring only). */
  function updatePreArmTrail(lat: number, lon: number) {
    if (!map) return;
    const pos = L.latLng(lat, lon);
    if (preArmPositions.length > 0 &&
        pos.distanceTo(preArmPositions[preArmPositions.length - 1]) < MIN_TRAIL_DIST) {
      return;
    }
    preArmPositions.push(pos);
    if (preArmPositions.length >= 2) {
      if (preArmTrailLine) {
        preArmTrailLine.setLatLngs(preArmPositions);
      } else {
        preArmTrailLine = L.polyline(preArmPositions, { color: '#000000', weight: 1, opacity: 0.8 }).addTo(map);
      }
    }
  }

  function resetPreArmTrail() {
    if (preArmTrailLine) { map?.removeLayer(preArmTrailLine); preArmTrailLine = undefined; }
    preArmPositions = [];
  }

  function updatePlaybackTrack(track: TelemetryRecord[], colorMode: TrackColorMode, agl: TrackAgl | null) {
    if (!map) return;

    if (playbackLayerGroup) {
      map.removeLayer(playbackLayerGroup);
      playbackLayerGroup = undefined;
    }

    const validTrack = track.filter(
      (point) => point.lat != null && point.lon != null && isValidGpsCoordinate(point.lat!, point.lon!)
    );

    if (validTrack.length === 0) {
      lastPlaybackTrackKey = '';
      return;
    }

    const group = L.layerGroup().addTo(map);
    playbackLayerGroup = group;
    const chunk = trackChunk(validTrack.length);
    const addRun = (seg: { points: L.LatLngExpression[]; color: string }) => {
      const pts = seg.points.map((p) => L.latLng(p)); // shared by casing and colour line
      for (const line of outlinedRun(pts, { color: seg.color, weight: 3, opacity: TRACK_OPACITY }, chunk)) group.addLayer(line);
    };

    if (colorMode === 'flightmode') {
      const segments = segmentTrackByFlightMode(validTrack);
      for (const seg of segments) {
        if (seg.points.length >= 2) addRun(seg);
      }
    } else if (colorMode === 'altitude' || colorMode === 'speed' || colorMode === 'signal') {
      const warnAlt = get(settings).warnAltitudeM ?? 120;
      const result =
        colorMode === 'altitude' ? segmentTrackByAltitude(validTrack, warnAlt) :
        colorMode === 'speed'    ? segmentTrackBySpeed(validTrack) :
                                   segmentTrackBySignal(validTrack);
      for (const seg of result.segments) {
        if (seg.points.length >= 2) addRun(seg);
      }
    } else if (colorMode === 'agl' && agl) {
      for (const seg of segmentTrackByAgl(validTrack, agl).segments) {
        if (seg.points.length >= 2) addRun(seg);
      }
    } else {
      // 'none', or AGL without terrain (yet): single orange line
      const positions = validTrack.map((p) => L.latLng(p.lat!, p.lon!));
      trackCasing(positions).addTo(group);
      L.polyline(positions, { color: "#f5a623", weight: 3, opacity: 0.9, dashArray: "6 5" }).addTo(group);
    }

    const positions = validTrack.map((p) => L.latLng(p.lat!, p.lon!));
    const nextKey = `${positions[0].lat}:${positions[0].lng}:${positions.length}:${colorMode}`;
    if (nextKey !== lastPlaybackTrackKey) {
      // Frame the whole track only in free mode — don't yank the view away from
      // an active follow (which centers on the UAV/playback marker).
      if (viewMode === 'free') {
        map.fitBounds(L.latLngBounds(positions), { padding: [36, 36] });
      }
      lastPlaybackTrackKey = nextKey;
    }
  }

  // ── Auto-framing: mission fit + go-to-UAV on connect (free pan only) ─────────
  let pendingUavJump = false; // set on a fresh connect; cleared after the first jump (once per connect)

  /** Lat/lngs of the active mission's location waypoints + home/launch (when set), for fit-bounds. */
  function collectMissionLatLngs(): L.LatLng[] {
    const pts: L.LatLng[] = [];
    if (get(autopilotSystem) === 'inav') {
      for (const wp of get(geoWaypoints)) {
        if (wp.lat !== 0 || wp.lon !== 0) pts.push(L.latLng(toDeg(wp.lat), toDeg(wp.lon)));
      }
    } else {
      // ArduPilot take-offs where the map shows them, not at their stored coordinates.
      const wps = get(arduMission);
      const ctx = arduPosContext(get(autopilotSystem), wps, get(arduTakeoffAnchor), get(arduTakeoffFallback));
      for (const p of arduMissionPoints(wps, ctx)) pts.push(L.latLng(p.lat, p.lon));
    }
    const sm = get(startMarker);
    if (sm) pts.push(L.latLng(sm.lat, sm.lon));
    // Not a replay's start: the fit frames the mission.
    const hp = get(homePosition);
    if (hp?.set && hp.source === 'fc') pts.push(L.latLng(hp.lat, hp.lon));
    return pts;
  }

  // ── Waypoint focus + follow hold ── a follow camera stays off the aircraft while a waypoint is
  // selected: position and heading-up rotation stand still. The follow button hands the camera back
  // without dropping the selection.
  let wpSelected = false;
  let followHoldReleased = false;
  const followHeld = () => wpSelected && !followHoldReleased && !miniControls;

  let heldWpIdx = -1;
  function onWpSelection() {
    const idx = get(autopilotSystem) === 'inav' ? get(selectedWpIndex) : get(arduSelectedWpIndex);
    if (idx === heldWpIdx) return;
    heldWpIdx = idx;
    const was = followHeld();
    wpSelected = idx >= 0;
    // Picked while the 3D view shows: this map was not moved to the waypoint, so it keeps the aircraft.
    followHoldReleased = mapViewMode !== '2d';
    if (!map || (viewMode !== 'follow' && viewMode !== 'heading-follow')) return;
    if (followHeld() && !was) {
      followDrivingView = true;
      followMoveEnd(); // the hold ends the run of follow pans
      followDrivingView = false;
    } else if (!followHeld() && was) applyFollowFrame();
  }

  /** The uncovered map area in screen px: without a docked panel on the left, the toolbar, the widget
   *  column and the bottom tiles. */
  function freeMapArea(): { left: number; top: number; right: number; bottom: number } {
    const wrap = (mapContainer.parentElement ?? mapContainer).getBoundingClientRect();
    const covered = coveredEdges(wrap);
    // A parked panel keeps its published edge.
    const panelRight = document.querySelector('.panels-hidden') ? 0 : get(panelDockRight);
    const free = {
      left: Math.max(wrap.left, panelRight),
      top: wrap.top + covered.top,
      right: wrap.right - Math.max(covered.right, centerInsetRight),
      bottom: wrap.bottom - Math.max(covered.bottom, centerInsetBottom),
    };
    // A map that is not the full-screen layer (floating window) may lie under all of it.
    const min = 2 * WP_FOCUS_FIT_PAD_PX;
    if (free.right - free.left < min || free.bottom - free.top < min) return { left: wrap.left, top: wrap.top, right: wrap.right, bottom: wrap.bottom };
    return free;
  }

  const headingUp = () => mapContainer.classList.contains('heading-up');
  /** Rotation of the map container, radians, clockwise on screen. */
  const containerRotation = () => (headingUp() ? (-mapHeading * Math.PI) / 180 : 0);

  function rotatePoint(p: L.Point, rad: number): L.Point {
    const c = Math.cos(rad), s = Math.sin(rad);
    return L.point(p.x * c - p.y * s, p.x * s + p.y * c);
  }

  /** Where a map position is drawn on screen, the heading-up rotation included. */
  function screenPointOf(m: L.Map, ll: L.LatLngExpression): L.Point {
    const r = mapContainer.getBoundingClientRect();
    const fromCentre = m.latLngToContainerPoint(ll).subtract(m.getSize().divideBy(2));
    return L.point(r.left + r.width / 2, r.top + r.height / 2).add(rotatePoint(fromCentre, containerRotation()));
  }

  const WP_FOCUS_FIT_PAD_PX = 40;
  const WP_FOCUS_MOVE_S = 0.5;

  /** `fitBounds` padding that keeps the fit inside the uncovered map area (north-up only). */
  function freeAreaPadding(pad = WP_FOCUS_FIT_PAD_PX): { paddingTopLeft: L.PointTuple; paddingBottomRight: L.PointTuple } {
    const free = freeMapArea();
    const wrap = (mapContainer.parentElement ?? mapContainer).getBoundingClientRect();
    return {
      paddingTopLeft: [pad + free.left - wrap.left, pad + free.top - wrap.top],
      paddingBottomRight: [pad + wrap.right - free.right, pad + wrap.bottom - free.bottom],
    };
  }

  function focusWaypoint(f: WaypointFocus) {
    const m = map;
    if (!m || miniControls || mapViewMode !== '2d' || f.source === 'edit') return;
    if (f.source === 'radar' && viewMode !== 'free') return;
    const following = viewMode === 'follow' || viewMode === 'heading-follow';
    if (f.source === 'marker' && !following) return;
    if (viewMode === 'fleet') viewMode = 'free'; // the fleet fit would undo the move on its next frame
    pendingUavJump = false;
    const free = freeMapArea();
    const inFree = (ll: L.LatLng) => {
      const p = screenPointOf(m, ll);
      return p.x >= free.left && p.x <= free.right && p.y >= free.top && p.y <= free.bottom;
    };
    const pts = collectMissionLatLngs();
    m.stop();
    if (f.source === 'list' && pts.length > 0 && !pts.some(inFree)) {
      const bounds = L.latLngBounds(pts);
      if (headingUp()) {
        // The mission lands on the pivot, turned by the frozen rotation: fit its diagonal into the
        // free area around the pivot.
        const r = mapContainer.getBoundingClientRect();
        const cx = r.left + r.width / 2, cy = r.top + r.height / 2;
        const half = Math.min(cx - free.left, free.right - cx, cy - free.top, free.bottom - cy) - WP_FOCUS_FIT_PAD_PX;
        const side = Math.max(1, (2 * half) / Math.SQRT2);
        const size = m.getSize();
        m.setView(bounds.getCenter(), Math.min(16, m.getBoundsZoom(bounds, false, L.point(size.x - side, size.y - side))), { animate: true, duration: WP_FOCUS_MOVE_S });
      } else {
        m.fitBounds(bounds, {
          ...freeAreaPadding(),
          maxZoom: 16,
          animate: true,
          duration: WP_FOCUS_MOVE_S,
        });
      }
      return;
    }
    // In heading-up the container centre is the visual centre and the zoom anchor.
    const r = mapContainer.getBoundingClientRect();
    const target = headingUp()
      ? L.point(r.left + r.width / 2, r.top + r.height / 2)
      : L.point((free.left + free.right) / 2, (free.top + free.bottom) / 2);
    const offset = rotatePoint(screenPointOf(m, [f.lat, f.lon]).subtract(target), -containerRotation());
    m.panBy(offset.round(), { animate: true, duration: WP_FOCUS_MOVE_S });
  }

  const MISSION_FRAME_MAX_ZOOM = 18;

  /** Frame the whole loaded mission once — free pan only, and never over a replay (the replay frames
   *  its own track; a replay-linked mission must not steal the view). */
  function frameMission() {
    if (!map || viewMode !== 'free' || get(replayActive)) return;
    const pts = collectMissionLatLngs();
    if (pts.length === 0) return;
    pendingUavJump = false; // a mission load is the latest positioning intent (same as the 3D map)
    const bounds = L.latLngBounds(pts);
    map.fitBounds(bounds, { ...freeAreaPadding(), maxZoom: MISSION_FRAME_MAX_ZOOM });
  }

  // ── Map search jump (stores/mapFocus, source 'search') ──
  let searchPin: L.Marker | undefined;
  let searchPinTimers: ReturnType<typeof setTimeout>[] = [];

  function clearSearchPin() {
    for (const tm of searchPinTimers) clearTimeout(tm);
    searchPinTimers = [];
    if (searchPin && map) map.removeLayer(searchPin);
    searchPin = undefined;
  }

  /** Fit the hit's box (a city wide, a street close — capped at SEARCH_MAX_ZOOM_2D) or centre a bare
   *  point at a fixed zoom, both in the uncovered map area (phone: left of the widget column, above
   *  the bottom tiles), and drop a pin that fades out by itself. */
  function jumpToSearchTarget(f: MapFocusRequest) {
    if (!map) return;
    if (f.bounds) {
      const [w, s, e, n] = f.bounds;
      const bounds = L.latLngBounds([s, w], [n, e < w ? e + 360 : e]); // west > east: crosses 180°
      map.fitBounds(bounds, {
        paddingTopLeft: [SEARCH_FIT_PAD_PX, SEARCH_FIT_PAD_PX],
        paddingBottomRight: [SEARCH_FIT_PAD_PX + centerInsetRight, SEARCH_FIT_PAD_PX + centerInsetBottom],
        maxZoom: SEARCH_MAX_ZOOM_2D,
      });
    } else {
      centerOn([f.lat, f.lon], Math.min(SEARCH_POINT_ZOOM_2D, map.getMaxZoom()));
    }

    clearSearchPin();
    searchPin = L.marker([f.lat, f.lon], {
      icon: L.divIcon({
        className: 'search-pin',
        html: `<div class="search-pin-body" style="transition: opacity ${SEARCH_PIN_FADE_MS}ms ease">${SEARCH_PIN_SVG}</div>`,
        iconSize: [26, 36],
        iconAnchor: [13, 35],
      }),
      interactive: false,
      keyboard: false,
      zIndexOffset: 1000,
    }).addTo(map);
    const pin = searchPin;
    searchPinTimers = [
      setTimeout(() => pin.getElement()?.querySelector('.search-pin-body')?.classList.add('fading'), SEARCH_PIN_SHOW_MS),
      setTimeout(() => { if (searchPin === pin) clearSearchPin(); }, SEARCH_PIN_SHOW_MS + SEARCH_PIN_FADE_MS),
    ];
  }

  function updatePlaybackMarker(point: TelemetryRecord | null) {
    if (!map) return;

    if (!point || point.lat == null || point.lon == null || !isValidGpsCoordinate(point.lat, point.lon)) {
      if (activeFollowMarker === playbackMarker) {
        activeFollowMarker = undefined;
        redrawDirLines();
      }
      if (playbackMarker) {
        map.removeLayer(playbackMarker);
        playbackMarker = undefined;
        const live = uavMarker?.getLatLng();
        reportVehicleOnMap(live?.lat ?? null, live?.lng ?? null);
      }
      return;
    }

    const color = getNavStateColor(point.nav_state ?? 0); // marker = nav state
    // Attitude from the same unified adapter the AHI / 3D model use. The icon points along the FC fused
    // HEADING (`td.yaw`), NOT the GPS course (`point.heading` = COG) — so it shows the real crab.
    const td = toTelemetryData(point, fcVariant);
    const heading = td.yaw;
    if (!playbackMarker) {
      // A live model kept after an armed disconnect would lose its pose to the replay.
      if (uavMarker) { followTarget = null; followCurrent = null; dropUavMarker(); }
      playbackMarker = L.marker([point.lat, point.lon], { icon: makeModelIcon(modelSizePx(point.lat)), zIndexOffset: 900 }).addTo(map);
    }
    setFollowTarget(point.lat, point.lon, heading, td.pitch, td.roll, color, playbackMarker, td.course, td.groundSpeed, point.timestamp_ms ?? 0);
  }

  function applyProvider(provider: MapProvider) {
    if (!map) return;

    // Remove existing layers
    if (currentBase) map.removeLayer(currentBase);
    for (const ol of currentOverlays) map.removeLayer(ol);
    currentOverlays = [];

    // updateWhenIdle false also on mobile (Leaflet's mobile default is true: tiles load only when the finger
    // lets go, which feels sluggish); with the tile cache in front of the network the saving is not worth it.
    currentBase = cachedTileLayer(provider.url, {
      attribution: provider.attribution,
      maxZoom: provider.maxZoom,
      updateWhenIdle: false,
      maxNativeZoom: provider.maxNativeZoom,
      // Enable over-zoom placeholder detection on flagged base layers (ESRI sat).
      providerId: provider.detectPlaceholders ? provider.id : undefined,
      // Custom (local tile folder) map: local tile path + over-zoom above its highest level.
      ...providerLayerOptions(provider),
    }).addTo(map);

    // Add overlay layers (e.g. labels for hybrid)
    if (provider.overlays) {
      for (const ol of provider.overlays) {
        const layer = cachedTileLayer(ol.url, {
          attribution: ol.attribution,
          maxZoom: ol.maxZoom,
          updateWhenIdle: false,
          maxNativeZoom: ol.maxNativeZoom,
          pane: "overlayPane",
        }).addTo(map);
        currentOverlays.push(layer);
      }
    }

    // Re-apply the current night dim to the freshly built layers.
    applyNightDim(nightDimFactor, true);
  }

  // ── Night dimming ───────────────────────────────────────────────────

  /**
   * Darken ONLY the imagery tile layers (telemetry/markers stay full bright) by a continuous
   * brightness factor (1 = none, 0.3 = full night). `force` re-applies to freshly built layers.
   */
  function applyNightDim(factor: number, force = false) {
    if (!force && Math.abs(factor - nightDimFactor) < 0.005) return;
    nightDimFactor = factor;
    const filter = factor < 0.999 ? `brightness(${factor.toFixed(3)})` : '';
    const setF = (layer?: L.TileLayer) => {
      const el = layer?.getContainer?.();
      if (el) {
        el.style.transition = 'filter 0.6s ease';
        el.style.filter = filter;
      }
    };
    setF(currentBase);
    for (const ol of currentOverlays) setF(ol);
  }

  /** Compute the imagery brightness for the current night setting and apply it. */
  function recomputeNight() {
    let factor = 1.0;
    if (nightMode2D === 'on') {
      factor = 0.3;
    } else if (nightMode2D === 'auto') {
      // Auto = user system-time + PHYSICAL location (sunset based), smooth — NOT log/camera.
      const u = resolveUserLocation(); // OS geo → home → persisted map centre
      factor = cesiumLikeBrightness(sunAltitudeDeg(new Date(), u.lat, u.lon));
    }
    applyNightDim(factor);
  }

  // Re-check when the setting changes (auto also re-checks on map move + a timer).
  $effect(() => {
    void nightMode2D; // reactive dep
    recomputeNight();
  });

  function saveMapState() {
    if (!map || followDrivingView) return; // ignore programmatic follow recenters (see followDrivingView)
    const c = map.getCenter();
    settings.patch({
      map: { center: [c.lat, c.lng], zoom: map.getZoom() },
    });
  }

  onMount(() => {
    const s = get(settings);

    map = L.map(mapContainer, {
      center: s.map.center,
      zoom: s.map.zoom,
      zoomControl: false,
      attributionControl: true,
      // Leaflet animates jumps of up to 4 levels by default: old tiles scaled 16× are layers large
      // enough to starve the compositor (black tiles, blank panels).
      zoomAnimationThreshold: 2,
    });
    // Only the tile provider's credit (its licence asks for it); Leaflet's own prefix is a courtesy the BSD
    // licence does not require, and a GCS carries no third-party statements (PHONE_VIDEO.md D8).
    map.attributionControl.setPrefix(false);
    installBoxSelect();

    // Initialize tile cache with persisted size limit
    initTileCache(s.mapCacheMaxMB);

    // A zoom ANIMATION in a follow mode (unless held on a waypoint) heads for the aircraft: Leaflet animates around the container centre,
    // which on the phone is not the visual centre (centerInsetRight/Bottom). Registered BEFORE any layer:
    // listeners run in order, and tiles, markers and renderers read `e.center` when they set up.
    map.on('zoomanim', (e) => {
      if (viewMode === 'free' || followHeld() || !followCurrent || !map) return;
      const c = containerCentreFor(map, [followCurrent.lat, followCurrent.lon], e.zoom);
      e.center = c;
      (map as unknown as MapInternals)._animateToCenter = c;
    });

    // Apply the persisted (or default) map provider, and again whenever the selection (or a custom
    // map's listing) changes. A persisted custom map is applied once the custom-map folder is listed.
    // After the zoomanim hook above: the tile layers' own zoomanim listeners must run after it.
    unsubSettings = watchMapProvider(applyProvider);

    map.on("moveend", saveMapState);
    map.on("zoomend", saveMapState);
    map.on("zoomend", onZoomEnd);   // resize the model canvas to the new zoom
    map.on("zoom", redrawDirLines); // their lengths are pixels: a pinch must scale them with the map
    map.on("moveend", recomputeNight); // auto night: re-check after panning to a new region
    map.on("contextmenu", onMapContextMenu); // right-click → "Set GCS here" (manual)
    map.on("click", () => { if (gcsSelected) { gcsSelected = false; updateGcsAccuracyCircle(); } }); // deselect GCS

    // GCS marker follows its store; accuracy circle follows the accuracy + selection.
    unsubGcs = gcsLocation.subscribe(() => updateGcsMarker());
    unsubGcsAcc = gcsAccuracyM.subscribe(() => updateGcsAccuracyCircle());
    // Home "H" marker follows the homePosition store (FC home / replay only — see renderHomeMarker).
    unsubHome2d = homePosition.subscribe(() => renderHomeMarker());
    unsubStandIn2d = arduTakeoffStandIn.subscribe(() => renderHomeMarker());

    // Airspace overlay: redraw on new data; re-clip points to the view on pan. Layer visibility rides the
    // `$settings.airspace` effect below.
    unsubAero = aeroData.subscribe(() => updateAirspace());
    // Safehome overlay follows the working copy (load / edit / drag / "+"); arm-state change is handled
    // in the telemetry subscription (the green ring is disarmed-only).
    unsubSafehome = safehomeWorking.subscribe(() => updateSafehome());
    // Geozone overlay follows the working copy (downloaded at handshake; reflects live edits).
    unsubGeozone = geozoneWorking.subscribe(() => updateGeozones());
    // Red violation overlay follows the safety-check result.
    unsubGeozoneViol = geozoneMissionResult.subscribe(() => updateGeozoneViolations());
    // Geofence overlay follows the working copy (downloaded at handshake; reflects live edits).
    unsubFence = fenceWorking.subscribe(() => updateFence());
    // Rally-points overlay follows the working copy.
    unsubRally = rallyWorking.subscribe(() => updateRally());
    unsubAeroFocus = aeroFocus.subscribe((f) => {
      if (!f || !map) return;
      // A camera that follows the aircraft, and the hidden map under the 3D view, stay put for OpenAIP
      // entries (the callers that pass an airspace or a zoom); the FC zone focus still moves them.
      const aeroEntry = f.kind === "airspace" || f.zoom != null;
      if (aeroEntry && (viewMode !== "free" || miniControls || mapViewMode !== "2d")) return;
      // The fit waits for the DOM update: a panel asked to get out of the way is gone from the free area then.
      if (f.kind === "airspace") void tick().then(() => fitAirspace(f.id));
      else centerOn([f.lat, f.lon], f.zoom ?? Math.max(map.getZoom(), 11));
    });
    unsubAeroSelected = aeroSelected.subscribe((id) => { updateAirspace(); markAeroPopupRows(id); });
    map.on("moveend", updateAirspace);
    map.on("click", onGuidedClick); // Guided "fly here" target popup (vehicle control)
    map.on("click", onAirspaceClick); // click empty map / airspace fill → list all airspaces there

    // Auto night mode: physical location + re-check every minute so wall-clock drift fades day↔night.
    ensureUserLocation(); // OS geolocation (resolves async)
    unsubUserGeo = userGeoLocation.subscribe(() => recomputeNight()); // recompute once it resolves

    // Mobile: recenter once on the first OS geolocation fix (unless the user already panned/zoomed or follows a
    // UAV). Desktop keeps its persisted centre.
    if (isMobile) {
      // Cancel the auto-center as soon as the user interacts with the map (drag/zoom), so we never yank
      // the view once they've started navigating. NOT a position-diff check: invalidateSize() nudges the
      // centre by sub-pixels on layout, which would falsely read as "user moved" and suppress centering.
      let geoCentered = false;
      const cancelGeoCenter = () => { geoCentered = true; };
      map.once("dragstart", cancelGeoCenter);
      map.once("zoomstart", cancelGeoCenter);
      unsubGeoCenter = userGeoLocation.subscribe((g) => {
        if (geoCentered || !g || !map) return;
        if (viewMode !== "free") { geoCentered = true; return; }
        geoCentered = true;
        centerOn([g.lat, g.lon], Math.max(map.getZoom(), 13), { animate: true });
      });
    }
    nightTimer = setInterval(recomputeNight, 60_000);
    recomputeNight();

    // Invalidate size when container resizes (e.g. side panel toggle)
    const onResize = () => {
      if (viewMode === 'heading-follow') applyHeadingUpSize(true);
      map?.invalidateSize();
    };
    window.addEventListener("resize", onResize);

    // The container also resizes WITHOUT a window resize (moved into/out of the floating frame or a widget
    // tile), and a window 'resize' may fire before layout settles: observe the wrapper so invalidateSize runs
    // exactly when the real size changes.
    if (mapContainer?.parentElement && typeof ResizeObserver !== 'undefined') {
      mapResizeObs = new ResizeObserver(() => {
        if (viewMode === 'heading-follow') applyHeadingUpSize(true);
        map?.invalidateSize();
        viewH = mapContainer.parentElement?.clientHeight ?? 0;
        if (modelSizePx(followCurrent?.lat ?? 0) !== modelPx) onZoomEnd(); // the model's size follows the view height
        // A follow target is re-centred only by the next follow frame — a static one (a GCS without UAV, a
        // paused replay) never sends one, so re-centre here after the size change.
        if (viewMode !== 'free') applyFollowFrame();
      });
      mapResizeObs.observe(mapContainer.parentElement);
    }

    // Fix tile rendering on initial load
    setTimeout(() => map?.invalidateSize(), 100);

    // Restore a persisted follow mode (the parent owns `viewMode`) via the shared path; mark it applied so the
    // reactive $effect doesn't re-run it on first tick.
    applyViewModeEffects(viewMode);
    appliedViewMode = viewMode;

    updateFleet();

    // Subscribe to telemetry for UAV position, flight trail, and home detection
    unsubTelemetry = telemetry.subscribe((t) => {
      if (t.lastUpdate > 0) {
        updateUavPosition(t.lat, t.lon, t.yaw, t.navState, t.roll, t.pitch, t.course, t.groundSpeed, t.lastUpdate); // drives the smoother (marker + follow)

        // Go-to-UAV on connect: jump once to the craft at a sensible zoom, deferred to the first 3D fix
        // (no fix ⇒ no UAV rendered). Free pan only; following already centres on the UAV.
        if (pendingUavJump && viewMode === 'free' && !get(replayActive) && t.fixType >= 2 && t.numSat >= MIN_FIX_SATELLITES && isValidGpsCoordinate(t.lat, t.lon)) {
          centerOn([t.lat, t.lon], 16);
          pendingUavJump = false;
        }

        // Flight trail: colored by flight mode while armed; a thin black
        // monitoring line while disarmed (pre-arm).
        const armed = (t.armingFlags & (1 << ARMING_FLAG_ARMED)) !== 0;
        if (isValidGpsCoordinate(t.lat, t.lon)) {
          if (armed) updateTrail(t.lat, t.lon, t.flightMode.primary);
          else updatePreArmTrail(t.lat, t.lon);
        }

        // Trail reset on arm (home is set centrally in +page → the home marker follows homePosition).
        if (armed && !wasArmed && t.fixType >= 2 && t.lat !== 0) {
          clearTrail();
          resetPreArmTrail();
        }
        wasArmed = armed;

        // Safehome green (max-distance) ring is disarmed-only → redraw on arm-state change.
        if (armed !== lastSafehomeArmed) { lastSafehomeArmed = armed; updateSafehome(); }
      }
    });

    // Frame the loaded mission on a real load event (signal increments; ignore the initial emission).
    let frameSigInit = true;
    unsubFrameMission = frameMissionSignal.subscribe(() => {
      if (frameSigInit) { frameSigInit = false; return; }
      frameMission();
    });

    unsubWpFocus = [
      onWaypointFocus(focusWaypoint),
      selectedWpIndex.subscribe(onWpSelection),
      arduSelectedWpIndex.subscribe(onWpSelection),
      autopilotSystem.subscribe(onWpSelection),
    ];

    // Go-to-UAV: arm a one-shot jump on a fresh connect (not on a 2D↔3D remount while connected).
    let prevConnStatus = get(connection).status;
    unsubConnForJump = connection.subscribe((c) => {
      if (c.status === 'connected' && prevConnStatus !== 'connected') pendingUavJump = true;
      else if (c.status === 'disconnected') pendingUavJump = false;
      prevConnStatus = c.status;
    });

    // Jump requests (stores/mapFocus): a follow / fleet camera hands over to free pan first (else its
    // next frame undoes the jump) and a pending go-to-UAV jump is dropped. Not in the swapped-in mini map.
    unsubCustomFocus = onMapFocus((f) => {
      if (!map || miniControls) return;
      pendingUavJump = false;
      if (viewMode !== 'free') {
        viewMode = 'free';
        appliedViewMode = 'free'; // the $effect would apply it a tick later — after the fit
        applyViewModeEffects('free');
      }
      if (f.source !== 'search' && f.bounds) {
        const b = f.bounds;
        const box = L.latLngBounds([b[1], b[0]], [b[3], b[2]]);
        // A track comes from the logbook, whose panel covers part of the map; a hover is a few metres across.
        if (f.source === 'layer') map.fitBounds(box, { ...freeAreaPadding(), maxZoom: MISSION_FRAME_MAX_ZOOM });
        else map.fitBounds(box, { padding: [40, 40] });
        return;
      }
      jumpToSearchTarget(f);
    });

    // Foreign-vehicle contacts: rebuild the radar layer on every snapshot / selection change.
    unsubRadar = radarVehicles.subscribe((s) => { radarSnap = s; updateRadar(); });
    unsubRadarSel = radarSelection.subscribe((id) => { radarSelectedId = id; updateRadar(); });
    unsubRadarAlerts = radarAlertLevels.subscribe((m) => { radarAlertMap = m; updateRadar(); });

    return () => {
      window.removeEventListener("resize", onResize);
      mapResizeObs?.disconnect();
    };
  });

  function applyHeadingUpSize(enable: boolean) {
    if (!mapContainer) return;
    const wrapper = mapContainer.parentElement;
    if (enable && wrapper) {
      // Square container centred on the VISUAL centre (wrapper centre shifted by half of each inset) whose side
      // is twice the distance from that pivot to the farthest wrapper corner, so rotated it covers the wrapper
      // at any angle.
      const w = wrapper.clientWidth;
      const h = wrapper.clientHeight;
      const px = w / 2 - centerInsetRight / 2;
      const py = h / 2 - centerInsetBottom / 2;
      const reach = Math.sqrt(Math.max(px, w - px) ** 2 + Math.max(py, h - py) ** 2);
      const side = Math.ceil(2 * reach);
      mapContainer.style.width = `${side}px`;
      mapContainer.style.height = `${side}px`;
      mapContainer.style.position = 'absolute';
      mapContainer.style.top = `${Math.round(py - side / 2)}px`;
      mapContainer.style.left = `${Math.round(px - side / 2)}px`;
      mapContainer.classList.add('heading-up');
    } else {
      mapContainer.style.width = '';
      mapContainer.style.height = '';
      mapContainer.style.position = '';
      mapContainer.style.top = '';
      mapContainer.style.left = '';
      mapContainer.classList.remove('heading-up');
    }
    // Recalculate the container size NOW, before the follow frame recentres — with the stale size every
    // heading-up ⇄ north-up switch showed one frame of offset. The delayed pass catches a settling layout.
    map?.invalidateSize({ animate: false });
    setTimeout(() => map?.invalidateSize(), 50);
  }

  // A changed inset moves the visual centre: re-square the heading-up container (the follow loop
  // re-centres on its next frame by itself).
  $effect(() => {
    void centerInsetRight;
    void centerInsetBottom;
    if (map && viewMode === 'heading-follow') applyHeadingUpSize(true);
  });
  // Mini map (`miniControls`): ZOOM only — every click / dblclick / context menu / single-pointer press is
  // swallowed in CAPTURE (it must never place waypoints). TAP toggles heading-up, a one-finger SLIDE zooms by
  // whole levels (animated; Leaflet drops a mid-animation setZoom, re-issued on zoomend), two fingers = pinch.
  const MINI_TAP_MS = 350;
  const MINI_TAP_PX = 8;
  const MINI_SLIDE_PX_PER_LEVEL = 60;
  $effect(() => {
    if (!map || !mapContainer) return;
    if (!miniControls) {
      map.doubleClickZoom.enable();
      followHoldReleased = true; // back from the mini map, which followed the aircraft
      return;
    }
    const m = map;
    m.doubleClickZoom.disable();
    let gesture: { id: number; x: number; y: number; t: number; zoom: number; touch: boolean; sliding: boolean } | null = null;
    let slideTarget: number | null = null;
    const chaseTarget = () => {
      if (slideTarget == null) return;
      if (m.getZoom() === slideTarget) slideTarget = null;
      else m.setZoom(slideTarget);
    };
    const onDown = (e: PointerEvent) => {
      if (!e.isPrimary || e.button !== 0) {
        gesture = null; // a second finger: pinch, Leaflet's from here on
        slideTarget = null;
        return;
      }
      gesture = { id: e.pointerId, x: e.clientX, y: e.clientY, t: performance.now(), zoom: m.getZoom(), touch: e.pointerType !== 'mouse', sliding: false };
    };
    const onMove = (e: PointerEvent) => {
      const g = gesture;
      if (!g || e.pointerId !== g.id) return;
      if (!g.sliding) {
        if (!g.touch || Math.abs(e.clientY - g.y) < MINI_TAP_PX) return;
        g.sliding = true;
      }
      const raw = Math.round(g.zoom + (g.y - e.clientY) / MINI_SLIDE_PX_PER_LEVEL);
      const target = Math.max(m.getMinZoom(), Math.min(m.getMaxZoom(), raw));
      if (target !== slideTarget) {
        slideTarget = target;
        chaseTarget();
      }
    };
    const onUp = (e: PointerEvent) => {
      const g = gesture;
      if (!g || e.pointerId !== g.id) return;
      if (!g.sliding && performance.now() - g.t < MINI_TAP_MS && Math.hypot(e.clientX - g.x, e.clientY - g.y) < MINI_TAP_PX) {
        viewMode = viewMode === 'heading-follow' ? 'follow' : 'heading-follow';
      }
      gesture = null;
    };
    const onCancel = () => {
      gesture = null;
      slideTarget = null;
    };
    m.on('zoomend', chaseTarget);
    const swallow = (e: Event) => {
      e.stopImmediatePropagation();
      if (e.type === 'contextmenu') e.preventDefault(); // pointer events stay uncancelled: pinch = touch events
    };
    const el = mapContainer;
    // Gesture listeners first: they must run before the swallow stops the pointerdown / pointerup.
    el.addEventListener('pointerdown', onDown, true);
    el.addEventListener('pointermove', onMove, true);
    el.addEventListener('pointerup', onUp, true);
    el.addEventListener('pointercancel', onCancel, true);
    const types = ['click', 'dblclick', 'contextmenu', 'mousedown', 'mouseup', 'pointerdown', 'pointerup'];
    for (const t of types) el.addEventListener(t, swallow, true);
    return () => {
      m.off('zoomend', chaseTarget);
      el.removeEventListener('pointerdown', onDown, true);
      el.removeEventListener('pointermove', onMove, true);
      el.removeEventListener('pointerup', onUp, true);
      el.removeEventListener('pointercancel', onCancel, true);
      for (const t of types) el.removeEventListener(t, swallow, true);
    };
  });

  // Side-effects for a view mode (idempotent): heading-up sizing, panning, zoom anchor, an immediate follow
  // frame. Must run for EXTERNAL viewMode changes too (the parent forces heading-follow for the mini map),
  // so the $effect below drives it.
  function applyViewModeEffects(mode: 'free' | 'follow' | 'heading-follow' | 'fleet') {
    if (!map) return;
    if (mode === 'heading-follow') {
      applyHeadingUpSize(true);
      map.dragging.disable();
      setZoomAnchor('center');
      applyFollowFrame();
    } else if (mode === 'follow') {
      mapHeading = 0;
      setMapRotation(null);
      applyHeadingUpSize(false);
      map.dragging.disable();
      setZoomAnchor('center');
      applyFollowFrame();
    } else if (mode === 'fleet') {
      // Fleet: north-up, pan/zoom allowed (a drag hands the camera back to free), auto-fit the fleet.
      mapHeading = 0;
      setMapRotation(null);
      applyHeadingUpSize(false);
      map.dragging.enable();
      setZoomAnchor('cursor');
      map.on('dragstart', exitFleetOnDrag);
      fitFleet(true);
    } else {
      mapHeading = 0;
      setMapRotation(null);
      applyHeadingUpSize(false);
      map.dragging.enable();
      setZoomAnchor('cursor');
      followMoveEnd(); // a run of follow pans may still be open — its listeners get their moveend
    }
    if (mode !== 'fleet') map.off('dragstart', exitFleetOnDrag);
  }

  function exitFleetOnDrag() {
    if (viewMode === 'fleet') viewMode = 'free';
  }

  // ── Ctrl+drag box select ── selects waypoints in the mission editor, else vehicles (group commands).
  // Leaflet's drag handler already started on this mousedown, so it is off for the gesture and restored on
  // mouseup; Shift+drag stays Leaflet's zoom box, a plain Ctrl+click goes to the marker handlers.
  const BOX_MIN_PX = 4;
  let boxStart: L.Point | null = null;
  let boxEl: HTMLDivElement | null = null;
  let boxDragWasEnabled = false;
  function installBoxSelect() {
    if (!map) return;
    L.DomEvent.on(map.getContainer(), 'mousedown', onBoxDown as (e: Event) => void);
  }
  function onBoxDown(ev: MouseEvent) {
    if (!map || ev.button !== 0 || !(ev.ctrlKey || ev.metaKey)) return;
    // Selecting vehicles is a fleet feature (the `--fleet` gate); waypoints can always be box-selected.
    if (!fleetOn && !wpBoxEditor()) return;
    const tgt = ev.target as HTMLElement | null;
    if (tgt?.closest('.leaflet-marker-icon, .leaflet-interactive, .leaflet-popup, .leaflet-control, .map-controls, button')) return;
    boxStart = map.mouseEventToContainerPoint(ev);
    boxDragWasEnabled = map.dragging.enabled();
    if (boxDragWasEnabled) map.dragging.disable();
    document.addEventListener('mousemove', onBoxMove);
    document.addEventListener('mouseup', onBoxUp);
  }
  function onBoxMove(ev: MouseEvent) {
    if (!map || !boxStart) return;
    const p = map.mouseEventToContainerPoint(ev);
    if (!boxEl) {
      if (p.distanceTo(boxStart) < BOX_MIN_PX) return;
      boxEl = document.createElement('div');
      boxEl.className = 'fleet-box-select';
      map.getContainer().appendChild(boxEl);
    }
    const x = Math.min(boxStart.x, p.x);
    const y = Math.min(boxStart.y, p.y);
    boxEl.style.left = `${x}px`;
    boxEl.style.top = `${y}px`;
    boxEl.style.width = `${Math.abs(p.x - boxStart.x)}px`;
    boxEl.style.height = `${Math.abs(p.y - boxStart.y)}px`;
  }
  function onBoxUp(ev: MouseEvent) {
    document.removeEventListener('mousemove', onBoxMove);
    document.removeEventListener('mouseup', onBoxUp);
    const start = boxStart;
    const drawn = boxEl != null;
    boxStart = null;
    boxEl?.remove();
    boxEl = null;
    if (map && boxDragWasEnabled) map.dragging.enable();
    if (!map || !start || !drawn) return;
    const end = map.mouseEventToContainerPoint(ev);
    const bounds = L.latLngBounds(map.containerPointToLatLng(start), map.containerPointToLatLng(end));
    // Swallow the DOM click that follows this mouseup (capture phase, before Leaflet's own container
    // listener sees it) so it can't add a waypoint or clear the selection we just made.
    const c = map.getContainer();
    const swallow = (e: Event) => { e.stopPropagation(); e.preventDefault(); c.removeEventListener('click', swallow, true); };
    c.addEventListener('click', swallow, true);
    setTimeout(() => c.removeEventListener('click', swallow, true), 300);
    applyBoxSelection(bounds);
  }
  /** The editor in edit mode a box selects waypoints in; each edit flag counts only for its own system. */
  function wpBoxEditor(): 'inav' | 'mav' | null {
    const inav = get(autopilotSystem) === 'inav';
    if (inav) return get(editMode) ? 'inav' : null;
    return get(arduEditMode) ? 'mav' : null;
  }
  function applyBoxSelection(b: L.LatLngBounds) {
    const editor = wpBoxEditor();
    if (editor === 'inav') {
      // The open tab only, at stored coordinates: fly-by-home and modifiers have no marker of their own there.
      const idx: number[] = [];
      get(mission).waypoints.forEach((w, i) => {
        if (hasOwnPosition(w) && b.contains([toDeg(w.lat), toDeg(w.lon)])) idx.push(i);
      });
      setWpSelection(idx);
      return;
    }
    if (editor === 'mav') {
      // By where each marker is shown: the take-offs, and ROI-style points at their own coordinate.
      const wps = get(arduMission);
      const ctx = arduPosContext(get(autopilotSystem), wps, get(arduTakeoffAnchor), get(arduTakeoffFallback));
      const idx: number[] = [];
      wps.forEach((_, i) => {
        const p = arduMarkerPos(wps, i, ctx);
        if (p && b.contains([p.lat, p.lon])) idx.push(i);
      });
      arduSetWpSelection(idx);
      return;
    }
    const ids: string[] = [];
    for (const v of fleetKnown.values()) {
      const tv = fleetTelem.get(v.vehicleId);
      if (!tv || !tv.lastUpdate || !isValidGpsCoordinate(tv.lat, tv.lon)) continue;
      if (b.contains([tv.lat, tv.lon])) ids.push(v.vehicleId);
    }
    setSelected(ids);
  }

  // ── Fleet camera: keep every connected vehicle (or the 2+ selected) in view ── re-fits only when one leaves
  // the inner 85 % or a tight fit would be a full zoom level closer, so the 10 Hz flush doesn't twitch the map.
  // Padding keeps markers off the corner controls and the phone inset.
  const FLEET_FIT_PAD_PX = 60;
  const FLEET_FIT_MAX_ZOOM = 18;
  function fleetFitTargets(): L.LatLng[] {
    const useSelection = fleetSelected.size >= 2;
    const pts: L.LatLng[] = [];
    for (const v of fleetKnown.values()) {
      if (useSelection && !fleetSelected.has(v.vehicleId)) continue;
      const tv = fleetTelem.get(v.vehicleId);
      if (!tv || !tv.lastUpdate || !isValidGpsCoordinate(tv.lat, tv.lon)) continue;
      pts.push(L.latLng(tv.lat, tv.lon));
    }
    return pts;
  }
  function fitFleet(force: boolean) {
    if (!map) return;
    const pts = fleetFitTargets();
    if (pts.length === 0) return;
    const padTL: L.PointExpression = [FLEET_FIT_PAD_PX, FLEET_FIT_PAD_PX];
    const padBR: L.PointExpression = [FLEET_FIT_PAD_PX + centerInsetRight, FLEET_FIT_PAD_PX];
    if (pts.length === 1) {
      if (force || !map.getBounds().pad(-0.15).contains(pts[0])) {
        followDrivingView = true;
        centerOn(pts[0], map.getZoom(), { animate: true });
        followDrivingView = false;
      }
      return;
    }
    const bounds = L.latLngBounds(pts);
    if (!force) {
      const inner = map.getBounds().pad(-0.15);
      const outside = !inner.contains(bounds);
      const tightZoom = Math.min(FLEET_FIT_MAX_ZOOM, map.getBoundsZoom(bounds, false, L.point(FLEET_FIT_PAD_PX * 2 + centerInsetRight, FLEET_FIT_PAD_PX * 2)));
      const converged = tightZoom >= map.getZoom() + 1;
      if (!outside && !converged) return;
    }
    followDrivingView = true;
    map.fitBounds(bounds, { paddingTopLeft: padTL, paddingBottomRight: padBR, maxZoom: FLEET_FIT_MAX_ZOOM, animate: true });
    followDrivingView = false;
  }

  // The $effect applies a mode's side-effects (same path as an external change), so the two never desync.
  // A held follow camera is only released by the first press; the fleet step needs 2+ vehicles.
  function toggleViewMode() {
    if (!vehiclePresent) return;
    if (followHeld() && (viewMode === 'follow' || viewMode === 'heading-follow')) {
      followHoldReleased = true;
      applyFollowFrame();
      return;
    }
    followHoldReleased = true; // a mode picked with a waypoint still selected means the aircraft
    if (viewMode === 'free') viewMode = 'follow';
    else if (viewMode === 'follow') viewMode = 'heading-follow';
    else if (viewMode === 'heading-follow') viewMode = fleetOn && fleetCount >= 2 ? 'fleet' : 'free';
    else viewMode = 'free';
  }

  let appliedViewMode: 'free' | 'follow' | 'heading-follow' | 'fleet' = 'free';
  $effect(() => {
    const m = viewMode;
    untrack(() => {
      if (map && m !== appliedViewMode) {
        appliedViewMode = m;
        applyViewModeEffects(m);
      }
    });
  });

  /** Anchor wheel/dblclick/pinch zoom to the map centre (UAV in follow) or the
   *  cursor (free). Leaflet reads these options at zoom time, so mutating them
   *  live is enough — no handler re-init needed. */
  function setZoomAnchor(mode: 'center' | 'cursor') {
    if (!map) return;
    const v = mode === 'center' ? 'center' : true;
    map.options.scrollWheelZoom = v;
    map.options.doubleClickZoom = v;
    map.options.touchZoom = v;
  }

  // Longer than Leaflet's zoom animation (250 ms): a zoom requested during one is dropped.
  const ZOOM_HOLD_MS = 300;
  function zoomIn() {
    map?.zoomIn();
  }

  function zoomOut() {
    map?.zoomOut();
  }

  $effect(() => {
    if (!map) return;
    updatePlaybackTrack(playbackTrack, trackColorMode, trackColorMode === 'agl' ? playbackAgl : null);
  });

  // Replay marker + follow: updatePlaybackMarker feeds the smoother, which moves
  // the marker always and recenters the map when following. (Live: playbackPoint
  // is null → no-op; the telemetry path drives the smoother instead.)
  $effect(() => {
    if (!map) return;
    updatePlaybackMarker(playbackPoint);
    updateGuidedTarget();
  });

  onDestroy(() => {
    reportVehicleOnMap(null, null);
    if (followRaf != null) cancelFrame(followRaf);
    if (nightTimer) clearInterval(nightTimer);
    unsubUserGeo?.();
    unsubGeoCenter?.();
    unsubRadar?.();
    unsubRadarSel?.();
    unsubRadarAlerts?.();
    unsubGcs?.();
    unsubGcsAcc?.();
    unsubHome2d?.();
    unsubStandIn2d?.();
    unsubAero?.();
    unsubAeroFocus?.();
    unsubAeroSelected?.();
    if (unsubTelemetry) unsubTelemetry();
    if (unsubSettings) unsubSettings();
    unsubCustomFocus?.();
    clearSearchPin();
    unsubFrameMission?.();
    for (const u of unsubWpFocus) u();
    unsubConnForJump?.();
    unsubSafehome?.();
    guidedTargetMarker?.remove();
    for (const u of unsubFleet) u();
    unsubGeozone?.();
    unsubGeozoneViol?.();
    unsubFence?.();
    unsubRally?.();
    if (map) {
      map.off("moveend", saveMapState);
      map.off("zoomend", saveMapState);
      map.off("zoomend", onZoomEnd);
      map.off("moveend", recomputeNight);
      if (uavMarker) map.removeLayer(uavMarker);
      for (const seg of trailSegments) map.removeLayer(seg);
      if (activeTrailLine) map.removeLayer(activeTrailLine);
      if (activeTrailCasing) map.removeLayer(activeTrailCasing);
      if (preArmTrailLine) map.removeLayer(preArmTrailLine);
      if (playbackLayerGroup) map.removeLayer(playbackLayerGroup);
      if (playbackMarker) map.removeLayer(playbackMarker);
      if (dirMarker) map.removeLayer(dirMarker);
      if (homeMarker) map.removeLayer(homeMarker);
      if (safehomeLayer) map.removeLayer(safehomeLayer);
      if (geozoneLayer) map.removeLayer(geozoneLayer);
      if (geozoneViolationLayer) map.removeLayer(geozoneViolationLayer);
      if (fenceLayer) map.removeLayer(fenceLayer);
      if (rallyLayer) map.removeLayer(rallyLayer);
      if (radarLayer) map.removeLayer(radarLayer);
      if (fleetLayer) map.removeLayer(fleetLayer);
      map.remove();
    }
  });
</script>

<div class="map-wrapper" style="--map-inset-right: {centerInsetRight}px">
  <div bind:this={mapContainer} class="map" class:tile-overlap={isWebKitGtk} class:tile-snap={isAndroid} class:mini={miniControls}></div>

  <div class="map-controls-corner">
    {#if !miniControls}
      <button class="map-control-btn map-mode-btn"
              onclick={() => onToggleMapView?.()}
              title={mapViewMode === '2d' ? '3D View' : '2D View'}
              aria-label={mapViewMode === '2d' ? 'Switch to 3D view' : 'Switch to 2D view'}>
        <MapModeIcon mode={mapViewMode === '2d' ? '3d' : '2d'} />
      </button>

      <button class="map-control-btn map-heading-btn"
              class:mode-free={viewMode === 'free'}
              class:mode-follow={viewMode === 'follow'}
              class:mode-heading={viewMode === 'heading-follow'}
              class:mode-fleet={viewMode === 'fleet'}
              disabled={!vehiclePresent}
              onclick={toggleViewMode}
              title={followTitle}
              aria-label={followTitle}>
        {#if viewMode === 'fleet'}
          <!-- Fleet: three small craft inside a frame -->
          <svg class="heading-icon heading-icon-fleet" viewBox="2.2 2.2 19.6 19.6" width="20" height="20" aria-hidden="true">
            <path d="M3 8V4h4M17 4h4v4M21 16v4h-4M7 20H3v-4" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"/>
            <polygon class="uav-arrow" points="12,7 9.6,13 12,11.8 14.4,13" />
            <polygon class="uav-arrow" points="7.5,12 5.1,18 7.5,16.8 9.9,18" />
            <polygon class="uav-arrow" points="16.5,12 14.1,18 16.5,16.8 18.9,18" />
          </svg>
        {:else if viewMode === 'heading-follow'}
          <svg class="heading-icon heading-icon-up" viewBox="6.25 6 11.5 11.5" width="20" height="20" aria-hidden="true">
            <polygon class="uav-arrow" points="12,6 7.5,17.5 12,15.2 16.5,17.5" />
          </svg>
        {:else}
          <svg class="heading-icon heading-icon-diag" viewBox="4.63 4.6 14.51 14.51" width="20" height="20" aria-hidden="true">
            <polygon class="north-triangle" points="12,4.6 9.9,8.6 14.1,8.6" />
            <g transform="translate(0 -1.5) rotate(-70 12 15)">
              <polygon class="uav-arrow" points="12,8.6 7.7,19.6 12,17.4 16.3,19.6" />
            </g>
          </svg>
        {/if}
      </button>
    {/if}

    <button class="map-control-btn map-zoom-btn map-zoom-in" use:holdRepeat={{ step: zoomIn, everyMs: ZOOM_HOLD_MS }} title="Zoom in" aria-label="Zoom in">+</button>
    <button class="map-control-btn map-zoom-btn map-zoom-out" use:holdRepeat={{ step: zoomOut, everyMs: ZOOM_HOLD_MS }} title="Zoom out" aria-label="Zoom out">-</button>
  </div>

  {#if map}
    <MissionLayer {map} />
    <SurveyPatternLayer {map} />
    <TerrainCursorLayer {map} />
    <RfRayLayer {map} />
    <CustomShapesLayer {map} bind:this={customShapes} />
    {#if hasCustomMaps}<CustomMapCoverageLayer {map} />{/if}
  {/if}
</div>

<style>
  .map-wrapper {
    width: 100%;
    height: 100%;
    overflow: hidden;
    position: relative;
  }

  /* Geozone centre label: a bare, high-contrast caption (no Leaflet tooltip box/arrow). */
  :global(.leaflet-tooltip.geozone-label) {
    background: transparent;
    border: none;
    box-shadow: none;
    padding: 0;
    color: #fff;
    font-size: 11px;
    font-weight: 700;
    text-shadow: 0 0 3px rgba(0, 0, 0, 0.9), 0 0 2px rgba(0, 0, 0, 0.9);
    pointer-events: none;
  }
  :global(.leaflet-tooltip.geozone-label::before) { display: none; }

  /* Map search pin: the fade runs on the inner element — the icon root carries Leaflet's own
     zoom-animation transition, which an opacity transition there would replace. */
  :global(.search-pin-body) { width: 26px; height: 36px; filter: drop-shadow(0 2px 3px rgba(0, 0, 0, 0.5)); }
  :global(.search-pin-body svg) { display: block; }
  :global(.search-pin-body.fading) { opacity: 0; }

  /* Geozone edit handles: strip Leaflet's default div-icon white box (the handle is the inner div). */
  :global(.leaflet-div-icon.gz-handle) { background: transparent; border: none; }

  /* Geozone vertex popup (dark, matching the mission WP editor popup). */
  :global(.gz-popup-container .leaflet-popup-content-wrapper) {
    background: rgba(30, 30, 30, 0.92); color: #ddd; border: 1px solid rgba(55, 168, 219, 0.35);
    border-radius: 8px; box-shadow: 0 6px 24px rgba(0, 0, 0, 0.5);
  }
  :global(.gz-popup-container .leaflet-popup-tip) {
    background: rgba(30, 30, 30, 0.92); border: 1px solid rgba(55, 168, 219, 0.35);
  }
  :global(.gz-popup) { display: flex; flex-direction: column; gap: 5px; min-width: 160px; }
  :global(.gz-popup-row) { display: flex; align-items: center; justify-content: space-between; gap: 8px; font-size: 12px; color: #cfcfcf; }
  :global(.gz-popup-row input) {
    width: 98px; background: #1f1f1f; color: #e0e0e0; border: 1px solid #3a3a3a; border-radius: 4px;
    padding: 2px 4px; font-size: 12px;
  }
  :global(.gz-popup-btns) { display: flex; gap: 6px; margin-top: 3px; }
  :global(.gz-popup-apply), :global(.gz-popup-del) {
    border: none; border-radius: 4px; padding: 3px 10px; font-size: 12px; cursor: pointer;
  }
  :global(.gz-popup-apply) { background: #37a8db; color: #04222e; font-weight: 600; }
  :global(.gz-popup-del) { background: none; border: 1px solid #d40000; color: #ff5a5a; }

  /* Airspace list popup (inside .gz-popup-container): rows kept in step with the Airspace Manager's .am-item. */
  :global(.aero-pop) { display: flex; flex-direction: column; gap: 2px; max-height: 240px; overflow-y: auto; }
  :global(.aero-pop-row) {
    display: flex; flex-direction: column; gap: 1px; width: 100%; text-align: left; cursor: pointer;
    padding: 5px 8px; border: none; border-left: 4px solid var(--aero-color); border-radius: 4px;
    background: rgba(255, 255, 255, 0.03); color: inherit; font-family: inherit;
  }
  :global(.aero-pop-row:hover) { background: rgba(55, 168, 219, 0.12); }
  :global(.aero-pop-row.active) { background: rgba(55, 168, 219, 0.22); box-shadow: inset 0 0 0 1px #37a8db; }
  :global(.aero-pop-name) { font-size: 12px; font-weight: 600; color: #e0e0e0; }
  :global(.aero-pop-sub) { font-size: 11px; color: #949494; }
  :global(.aero-pop-row.aero-pop-static) { cursor: default; }
  :global(.aero-pop-row.aero-pop-static:hover) { background: rgba(255, 255, 255, 0.03); }
  /* No `display` here: the `hidden` attribute folds it. */
  :global(.aero-pop-text) {
    padding: 2px 8px 6px 12px; font-size: 11px; line-height: 1.4; color: #cfcfcf;
    white-space: pre-line; overflow-wrap: anywhere;
  }

  .map {
    width: 100%;
    height: 100%;
    transition: none;
    /* Override Leaflet's light default (#ddd): it shines through antialiased tile seams as WHITE hairlines
       and flashes while tiles load. */
    background: #2e2e2e;
  }

  /* WebKitGTK only: stretch every 256px tile by half a px so neighbors overlap — OS fractional display scaling
     still puts tile edges on subpixels after the whole-px map box, and WebKitGTK antialiases the gap.
     !important beats Leaflet's inline size. */
  :global(.map.tile-overlap img.leaflet-tile),
  :global(.map.tile-overlap canvas.leaflet-tile) {
    width: 256.5px !important;
    height: 256.5px !important;
    /* Leaflet's stylesheet draws every tile with `mix-blend-mode: plus-lighter`, a remedy for a
       Chromium seam bug. Where the engine honours it, the half-pixel overlap above is drawn as the
       SUM of both tiles: a bright hairline along every tile edge. WebKitGTK needs none of that. */
    mix-blend-mode: normal;
  }
  /* 512 / 128 px custom or user maps: the same half-pixel stretch at their own size (256.5 would crop /
     gap them). One class more of specificity wins over the 256 rule, both being !important. */
  :global(.map.tile-overlap .kite-tiles-512 img.leaflet-tile),
  :global(.map.tile-overlap .kite-tiles-512 canvas.leaflet-tile) {
    width: 512.5px !important;
    height: 512.5px !important;
  }
  :global(.map.tile-overlap .kite-tiles-128 img.leaflet-tile),
  :global(.map.tile-overlap .kite-tiles-128 canvas.leaflet-tile) {
    width: 128.5px !important;
    height: 128.5px !important;
  }

  /* Custom-map tiles are <canvas> elements (CachedTileLayer._createCustomTile): give them the same
     Chromium seam remedy Leaflet's own CSS applies to `img.leaflet-tile` (plus-lighter). */
  :global(.leaflet-container canvas.leaflet-tile) {
    mix-blend-mode: plus-lighter;
  }

  /* Android (Chromium WebView): cc snaps tile layers to device pixels, so at fractional DPR edges alternate
     between 1px gaps and overlaps that `plus-lighter` turns BRIGHT. A full-pixel stretch with normal blending
     always overlaps; covers the over-zoom placeholder divs too. */
  :global(.map.tile-snap .leaflet-tile) {
    mix-blend-mode: normal;
    width: 257px !important;
    height: 257px !important;
    /* Without it a heading-up map exceeds the WebView's tile memory and the compositor drops other layers.
       Observed effect: Chromium then rasters img tiles at image size instead of device pixels. */
    will-change: transform;
  }
  /* The same full-pixel stretch for a custom online provider or offline map with 512 / 128 px tiles
     (see the tile-overlap counterparts above). */
  :global(.map.tile-snap .kite-tiles-512 .leaflet-tile) {
    width: 513px !important;
    height: 513px !important;
  }
  :global(.map.tile-snap .kite-tiles-128 .leaflet-tile) {
    width: 129px !important;
    height: 129px !important;
  }

  /* Heading-up: size and rotation are inline (JS). will-change: without its own compositor layer every
     rotation step repaints the whole oversized square. */
  :global(.map.heading-up) {
    transform-origin: center center;
    will-change: transform;
  }

  /* Mini map: every marker at half size. Leaflet owns the marker root's transform, so the icon's own root
     (the CHILD) is scaled around the icon centre; bottom-anchored icons shift by a few px. */
  .map.mini {
    --marker-scale: 0.5;
    /* The one-finger slide zoom (see the miniControls effect) must keep its pointer stream: no
       browser pan may claim the touch. Leaflet's pinch runs on touch events and is not affected. */
    touch-action: none;
  }
  .map.mini :global(.leaflet-marker-icon:not(.mission-wp-icon):not(.mission-fbh-icon):not(.dir-lines-icon) > *) {
    transform: scale(var(--marker-scale));
    transform-origin: 50% 50%;
  }
  /* Mission waypoint icons (INAV + ArduPilot layers): the SVG child is scaled (Leaflet's transform on the
     marker root stays untouched) by UI scale × 0.85 × --marker-scale; transform-origin keeps the anchor
     fixed (teardrops bottom-centre, circles centre). */
  :global(.mission-wp-icon > svg),
  :global(.mission-fbh-icon > svg) {
    transform: scale(calc(var(--ui-scale, 1) * 0.85 * var(--marker-scale, 1)));
    transform-origin: 50% 50%;
  }
  :global(.mission-wp-icon.wp-anchor-bottom > svg) {
    transform-origin: 50% 100%;
  }

  /* Counter-rotate Leaflet controls so they stay readable */
  :global(.map.heading-up .leaflet-control-zoom),
  :global(.map.heading-up .leaflet-control-attribution) {
    transform: rotate(calc(-1 * var(--map-rotation, 0deg)));
  }

  /* Heading-up: what is drawn on the map stays upright via `rotate(var(--kite-upright))` in its inline
     transform (leafletUpright.ts). Per pane, not on the container — see setMapRotation. */
  :global(.map.heading-up .leaflet-map-pane > .leaflet-pane) {
    --kite-upright: calc(-1 * var(--map-rotation, 0deg));
  }
  /* Exception — the model canvas carries the heading (turnModel); the map rotation is what makes it point up. */
  :global(.map.heading-up .uav-model-icon) {
    --kite-upright: 0deg;
  }
  /* The direction lines carry heading and course themselves, like the model. */
  :global(.map.heading-up .dir-lines-icon) {
    --kite-upright: 0deg;
  }
  :global(.dir-lines-icon .dl) {
    position: absolute;
    left: 0;
    top: 0;
    width: 0;
    height: 0;
    pointer-events: none;
  }
  /* Each line grows upward from the aircraft and turns around it; its own layer, so a turn repaints nothing. */
  :global(.dir-lines-icon .dl-line) {
    position: absolute;
    bottom: 0;
    transform-origin: 50% 100%;
    will-change: transform;
    width: 3px;
    left: -1.5px;
    border-radius: 1.5px;
  }
  :global(.dir-lines-icon .dl-casing) {
    width: 6px;
    left: -3px;
    border-radius: 3px;
    background: rgba(0, 0, 0, 0.3);
  }
  :global(.dir-lines-icon .dl-hdg) { background: #37a8db; }
  :global(.dir-lines-icon .dl-cog) {
    background: repeating-linear-gradient(to top, #f5a623 0 7px, transparent 7px 11px);
    border-radius: 0;
  }
  :global(.dir-lines-icon .dl-arc) {
    position: absolute;
    left: 0;
    top: 0;
    width: 1px;
    height: 1px;
    overflow: visible;
    transform-origin: 0 0;
    will-change: transform;
    fill: none;
    stroke-linecap: round;
  }
  :global(.dir-lines-icon .dl-arc-casing) { stroke: rgba(0, 0, 0, 0.3); stroke-width: 3.5px; }
  :global(.dir-lines-icon .dl-arc-line) { stroke: rgba(255, 255, 255, 0.95); stroke-width: 1.5px; }
  /* Its own layer: the heading turns the canvas per frame (turnModel), and without one that repaints. */
  :global(.uav-model-canvas) {
    will-change: transform;
  }
  /* Radar contacts: the icon stands upright (callsign label readable, below the symbol), but the
     silhouette itself points along the contact's track, so it turns back with the map. */
  :global(.map.heading-up .radar-divicon .radar-icon > svg) {
    transform: rotate(var(--map-rotation, 0deg));
  }

  .map-controls-corner {
    position: absolute;
    bottom: 8px;
    right: calc(8px + var(--map-inset-right, 0px)); /* clear of a right-edge overlay (phone) */
    z-index: 1000;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  /* On mobile the provider credit moves to the bottom-left (below), so the button cluster can sit in
     the corner like on the desktop — clear of the iPad home indicator. Lifting it above the credit
     pushes the top button under the right dock's lowest widget on a tablet. */
  :global(html.is-mobile) .map-controls-corner {
    bottom: calc(8px + var(--safe-bottom, 0px));
  }
  :global(html.is-mobile) :global(.leaflet-control-attribution) {
    margin-bottom: var(--safe-bottom, 0px);
  }
  /* Provider credit in the app's dark theme (every platform) instead of Leaflet's white box. */
  :global(.leaflet-control-attribution) {
    background: rgba(46, 46, 46, 0.85);
    color: #949494;
    font-size: 10px;
  }
  :global(.leaflet-control-attribution a) {
    color: #37a8db;
  }
  /* Phone (Dev-Docs archive/PHONE_UI.md D5/D11): no zoom buttons (pinch); the corner cluster sits bottom-right
     against the widget column (the inset carries its slide). The attribution starts after the bottom-left
     chip row (--phone-bottom-w, published by PhoneBottomChips). */
  :global(html.is-phone) .map-zoom-btn {
    display: none;
  }
  :global(html.is-phone) .map-controls-corner {
    /* bottom-aligned with the chip row (PHONE_VIDEO.md D8) — may cover the credit, accepted */
    bottom: calc(8px + var(--safe-bottom, 0px));
    transition: right 0.3s ease;
  }
  /* In the floating frame / widget tile: no zoom buttons — wheel, touchpad, pinch and the mini map's slide
     cover it, and four buttons do not fit a small frame. Back to the plain 8 px (no attribution there). */
  :global(.layer-map.in-frame) .map-zoom-btn {
    display: none;
  }
  :global(html.is-mobile) :global(.layer-map.in-frame) .map-controls-corner {
    bottom: 8px;
  }
  :global(html.is-mobile) :global(.leaflet-bottom.leaflet-right) {
    right: auto;
    left: 0;
  }
  /* Phone: the credit lies on the bottom edge, flush against the widget column (the inset carries
     the column's slide for the replay player); Leaflet's own control margins are dropped. */
  :global(html.is-phone) :global(.leaflet-bottom.leaflet-right) {
    left: auto;
    right: var(--map-inset-right, 0px);
    transition: right 0.3s ease;
  }
  :global(html.is-phone) :global(.leaflet-bottom.leaflet-right .leaflet-control-attribution) {
    margin: 0 0 var(--safe-bottom, 0px) 0;
    max-width: calc(100vw - var(--map-inset-right, 0px) - var(--phone-bottom-w, 0px) - var(--phone-debug-w, 0px) - 8px);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .map-control-btn {
    box-sizing: border-box;
    width: 38px;
    height: 38px;
    background: rgba(46, 46, 46, 0.9);
    border: 2px solid rgba(55, 168, 219, 0.5);
    border-radius: 6px;
    color: #37a8db;
    cursor: pointer;
    display: flex;
    align-items: center;
    justify-content: center;
    backdrop-filter: var(--glass-blur, blur(6px));
    -webkit-backdrop-filter: var(--glass-blur, blur(6px));
    transition: background 0.2s, border-color 0.2s, color 0.2s;
    padding: 0;
  }

  .map-control-btn:hover {
    background: var(--btn-active-bg);
    border-color: #37a8db;
  }

  .map-zoom-btn {
    font-size: 23px;
    line-height: 1;
    font-weight: 700;
  }

  .map-heading-btn.mode-free {
    background: rgba(46, 46, 46, 0.45);
    border-color: rgba(55, 168, 219, 0.45);
    color: rgba(199, 223, 232, 0.95);
    backdrop-filter: var(--glass-blur, blur(6px));
    -webkit-backdrop-filter: var(--glass-blur, blur(6px));
  }

  .map-heading-btn.mode-follow,
  .map-heading-btn.mode-heading {
    background: rgba(46, 46, 46, 0.92);
    border-color: rgba(55, 168, 219, 0.7);
    color: #37a8db;
    backdrop-filter: var(--glass-blur, blur(6px));
    -webkit-backdrop-filter: var(--glass-blur, blur(6px));
  }

  .map-heading-btn.mode-free:hover {
    background: rgba(55, 168, 219, 0.12);
    border-color: rgba(55, 168, 219, 0.75);
  }

  .map-heading-btn:disabled,
  .map-heading-btn:disabled:hover {
    background: rgba(46, 46, 46, 0.45);
    border-color: rgba(148, 148, 148, 0.35);
    color: rgba(148, 148, 148, 0.6);
    cursor: default;
  }

  /* The drawing fills 75 % of the button: the viewBoxes are cropped to it (app.html). */
  .heading-icon {
    width: var(--map-btn-icon, 28.5px);
    height: var(--map-btn-icon, 28.5px);
    overflow: visible;
  }

  .heading-icon .uav-arrow {
    fill: currentColor;
  }

  .heading-icon .north-triangle {
    fill: currentColor;
    opacity: 0.9;
  }

  .map-heading-btn.mode-free .heading-icon {
    opacity: 0.95;
  }

  .map-heading-btn.mode-follow .heading-icon,
  .map-heading-btn.mode-heading .heading-icon {
    opacity: 1;
  }

  .heading-icon-up .uav-arrow {
    transform-origin: 12px 12px;
  }

  /* Fix Leaflet icon paths broken by bundlers */
  :global(.leaflet-default-icon-path) {
    background-image: url("leaflet/dist/images/marker-icon.png");
  }

  /* Guided "fly here" popup (vehicle control) — dark theme to match the app. */
  :global(.guided-popup-wrap .leaflet-popup-content-wrapper) {
    background: rgba(46, 46, 46, 0.97);
    color: #e0e0e0;
    border: 1px solid #37a8db;
    border-radius: 6px;
    box-shadow: 0 2px 10px rgba(0, 0, 0, 0.5);
  }
  :global(.guided-popup-wrap .leaflet-popup-tip) { background: rgba(46, 46, 46, 0.97); }

  /* Fleet (other connected vehicles) markers — heading arrow + name; armed vehicles get a halo. */
  :global(.fleet-divicon),
  :global(.fleet-home-divicon),
  :global(.fleet-wp-divicon),
  :global(.fleet-target-divicon) {
    background: none;
    border: none;
  }
  :global(.fleet-wp-divicon .fleet-wp) {
    width: 18px;
    height: 18px;
    box-sizing: border-box;
    border: 2px solid;
    border-radius: 50%;
    background: rgba(30, 30, 30, 0.75);
    font: 700 9px 'Segoe UI', Tahoma, sans-serif;
    display: flex;
    align-items: center;
    justify-content: center;
    opacity: 0.85;
  }
  /* Fleet camera mode: same active look as follow/heading-follow. */
  .map-heading-btn.mode-fleet {
    background: rgba(55, 168, 219, 0.35);
    border-color: #37a8db;
    color: #fff;
  }
  .map-heading-btn.mode-fleet .heading-icon .uav-arrow { fill: currentColor; }

  :global(.fleet-divicon .fleet-icon) {
    position: relative;
    display: flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    filter: drop-shadow(0 0 2px rgba(0, 0, 0, 0.8));
  }
  /* Ctrl+drag selection rectangle (created imperatively → global). */
  :global(.fleet-box-select) {
    position: absolute;
    z-index: 800;
    border: 1px dashed #37a8db;
    background: rgba(55, 168, 219, 0.15);
    pointer-events: none;
  }
  /* Group-selected vehicle: a ring in the vehicle's own colour (--vc set inline by the icon html). */
  :global(.fleet-divicon .fleet-icon.selected) {
    border-radius: 50%;
    box-shadow: 0 0 0 2px #fff, 0 0 0 4px var(--vc, #37a8db);
  }
  :global(.fleet-divicon .fleet-icon.armed) {
    filter: drop-shadow(0 0 4px rgba(255, 255, 255, 0.9));
  }
  :global(.fleet-divicon .fleet-icon.fleet-model canvas) {
    display: block;
  }
  :global(.fleet-divicon .fleet-label) {
    position: absolute;
    top: 100%;
    left: 50%;
    transform: translate(-50%, 1px);
    font: 600 10px 'Segoe UI', Tahoma, sans-serif;
    color: #fff;
    text-shadow: 0 0 2px #000, 0 0 2px #000, 0 1px 1px #000;
    white-space: nowrap;
    pointer-events: none;
  }
  :global(.fleet-target-tip) {
    background: rgba(46, 46, 46, 0.92);
    color: #fff;
    border: 1px solid #555;
    font-size: 11px;
    padding: 2px 6px;
  }
  :global(.fleet-target-tip::before) { border-top-color: #555; }

  /* Foreign-vehicle (radar) contact icons */
  :global(.radar-divicon) {
    background: none;
    border: none;
  }
  :global(.radar-divicon .radar-icon) {
    position: relative;
    width: 100%;
    height: 100%;
    display: flex;
    align-items: center;
    justify-content: center;
  }
  :global(.radar-divicon .radar-icon-label) {
    position: absolute;
    top: 100%;
    left: 50%;
    transform: translate(-50%, 1px);
    font: 600 9px 'Segoe UI', Tahoma, sans-serif;
    color: #fff;
    text-shadow: 0 0 2px #000, 0 0 2px #000, 0 1px 1px #000;
    white-space: nowrap;
    pointer-events: none;
  }
  /* FormationFlight single-letter id: a bigger badge with a translucent grey background. */
  :global(.radar-divicon .radar-icon-label.badge) {
    font-size: 15px;
    font-weight: 700;
    background: rgba(40, 40, 40, 0.55);
    padding: 0 5px;
    border-radius: 4px;
    transform: translate(-50%, 3px);
  }
  /* Conflict-alert ring — a standalone pulsing marker behind the contact (yellow caution / red
     warning). Its own marker (not part of the contact icon) so the pulse never resets on icon
     updates; the DivIcon is sized to the ring, so the span just fills it. */
  :global(.radar-alert-divicon) { background: none; border: none; }
  :global(.radar-alert-divicon .radar-alert-ring) {
    position: absolute;
    top: 50%;
    left: 50%;
    width: 100%;
    height: 100%;
    transform: translate(-50%, -50%);
    border-radius: 50%;
    box-sizing: border-box;
    pointer-events: none;
    /* Same reason as .gcs-live below: the pulse must ride on its own compositor layer, or each frame
       repaints the full-screen map layer (and re-blurs everything backdrop-filtered above it). */
    will-change: opacity, transform;
  }
  :global(.radar-alert-divicon .radar-alert-ring.caution) {
    border: 2px solid #f4c020;
    box-shadow: 0 0 7px 1px #f4c020, inset 0 0 4px #f4c020;
    animation: radar-alert-caution 1s ease-in-out infinite;
  }
  :global(.radar-alert-divicon .radar-alert-ring.warning) {
    border: 3px solid #ff2a2a;
    box-shadow: 0 0 12px 3px #ff2a2a, inset 0 0 7px #ff2a2a;
    animation: radar-alert-warning 1s ease-in-out infinite;
  }
  @keyframes radar-alert-caution {
    0%, 100% { opacity: 0.45; transform: translate(-50%, -50%) scale(0.9); }
    50% { opacity: 1; transform: translate(-50%, -50%) scale(1.1); }
  }
  @keyframes radar-alert-warning {
    0%, 100% { opacity: 0.55; transform: translate(-50%, -50%) scale(0.85); }
    50% { opacity: 1; transform: translate(-50%, -50%) scale(1.15); }
  }
  /* WebKitGTK → shared 1 Hz blink instead of a loop (see stores/pulseBlink.ts). The rings
     keep their scale pulse as a two-state change so the alert still reads as urgent. */
  :global(html.kite-blink-mode .radar-alert-divicon .radar-alert-ring) {
    animation: none;
    opacity: 0.5;
    transform: translate(-50%, -50%) scale(0.9);
  }
  :global(html.kite-blink-mode.kite-blink .radar-alert-divicon .radar-alert-ring) {
    opacity: 1;
    transform: translate(-50%, -50%) scale(1.1);
  }
  @media (prefers-reduced-motion: reduce) {
    :global(.radar-alert-divicon .radar-alert-ring) { animation: none !important; }
  }

  /* ── GCS (ground-station) marker ── */
  :global(.gcs-icon) { background: none; border: none; }
  :global(.gcs-icon .gcs-dot) {
    position: relative;
    width: 30px;
    height: 30px;
    display: flex;
    align-items: center;
    justify-content: center;
    border-radius: 50%;
    background: rgba(40, 42, 44, 0.62);
    border: 2px solid rgba(55, 168, 219, 0.85);
    box-shadow: 0 0 6px rgba(0, 0, 0, 0.45);
  }
  /* Manual: signal that it's draggable. */
  :global(.gcs-icon .gcs-dot.gcs-manual) {
    cursor: move;
    border-style: dashed;
  }
  /* Continuous: a small green "live" dot. Chromium runs the opacity loop on the compositor (will-change is a
     no-op), but each produced FRAME costs backdrop-filter re-sampling — heavy on WebKitGTK/Android, which run
     the shared 1 Hz blink instead (stores/pulseBlink.ts). */
  :global(.gcs-icon .gcs-dot .gcs-live) {
    position: absolute;
    top: -1px;
    right: -1px;
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: #59aa29;
    border: 1px solid #fff;
    box-shadow: 0 0 4px #59aa29;
    animation: gcs-live-pulse 1.4s ease-in-out infinite;
  }
  @keyframes gcs-live-pulse {
    0%, 100% { opacity: 0.5; }
    50% { opacity: 1; }
  }
  /* WebKitGTK → shared 1 Hz blink instead of a loop (see stores/pulseBlink.ts); neither will-change, steps()
     nor moving it off-screen reduces the loop's cost. */
  :global(html.kite-blink-mode .gcs-icon .gcs-dot .gcs-live) {
    animation: none;
    opacity: 0.5;
  }
  :global(html.kite-blink-mode.kite-blink .gcs-icon .gcs-dot .gcs-live) {
    opacity: 1;
  }
  @media (prefers-reduced-motion: reduce) {
    :global(.gcs-icon .gcs-dot .gcs-live) { animation: none; }
  }
</style>
