<!--
  SPDX-License-Identifier: GPL-3.0-or-later
  Copyright (C) 2026 Marc Hoffmann (b14ckyy)
-->

<script lang="ts" module>
  // ── OffscreenCanvas guard ──────────────────────────────────────────────────
  // Some WKWebView configurations have no OffscreenCanvas global, and Cesium 1.131+ type-checks with a bare
  // `instanceof OffscreenCanvas` (CesiumGS/cesium#12558) that throws; a never-constructed marker makes it false.
  class OffscreenCanvasShim {
    static readonly kiteShim = true;
    getContext(): null { return null; }
  }

  const offscreenCanvasState: 'native' | 'shimmed' = (() => {
    if (typeof OffscreenCanvas === 'undefined') {
      (globalThis as Record<string, unknown>).OffscreenCanvas = OffscreenCanvasShim;
      return 'shimmed';
    }
    return (OffscreenCanvas as unknown as { kiteShim?: boolean }).kiteShim ? 'shimmed' : 'native';
  })();
</script>

<script lang="ts">
  import MapModeIcon from '$lib/components/MapModeIcon.svelte';
  import { onMount, onDestroy, untrack } from "svelte";
  import { get } from "svelte/store";
  import { invoke } from "@tauri-apps/api/core";
  import { attachPerf3d, detachPerf3d, perf3dForceContinuous, perf3dTimeOverride } from "$lib/stores/perf3d";
  import { isDebugMode } from "$lib/stores/debug";
  import * as Cesium from "cesium";
  import "cesium/Build/Cesium/Widgets/widgets.css";

  // Set Cesium base URL for Workers/Assets (defined in vite.config.js)
  if (typeof window !== 'undefined') {
    (window as any).CESIUM_BASE_URL = '/cesium';
  }
    import { telemetry, altReference, groundAnchor, resolveTrueMsl } from "$lib/stores/telemetry";
  import { liveTrueMsl, liveGroundShift } from "$lib/stores/liveHeight";
  import { liveTrack, type LiveTrackPoint } from "$lib/stores/liveTrack";
  import { homePosition, vehicleHomes, type HomePosition, type VehicleHome } from "$lib/stores/home";
  import { allTelemetry, type TelemetryData } from "$lib/stores/telemetry";
  import { vehicles, activeVehicleId, type VehicleSummary } from "$lib/stores/vehicles";
  import { selectedVehicleIds, toggleSelected } from "$lib/stores/fleetSelection";
  import { fleetEnabled } from "$lib/stores/fleetMode";
  import { switchVehicle } from "$lib/controllers/connectionController";
  import { guidedTargets, guidedActive, activeMode, type GuidedParams } from "$lib/controllers/vehicleControl";
  import { guidedClickArmed, mapClickOwnedByEditor, guidedTargetMultirotor, sendGuidedTarget } from "$lib/controllers/guidedClick";
  import GuidedTargetForm from "$lib/components/control/GuidedTargetForm.svelte";
  import { matchActiveMode } from "$lib/helpers/mavModes";
  import { detectVehicleClass, arduMissionsByVehicle } from "$lib/stores/missionArdupilot";
  import { vehicleSystem } from "$lib/helpers/fleetStatus";
  import { vehicleColor } from "$lib/helpers/vehicleColors";
  import { connection, type ConnectionStatus } from "$lib/stores/connection";
  import { settings, DEFAULT_DETAIL_3D } from "$lib/stores/settings";
  import { gcsLocation } from "$lib/stores/gcsLocation";
  import { getProviderById, isCatalogProviderId, isCustomProviderId, isCustomTileUrl } from "$lib/config/mapProviders";
  import { ensureProviderCatalogLoaded } from "$lib/stores/providerCatalog";
  import { fillTileTemplate } from "$lib/helpers/tileTemplate";
  import type { MapProvider } from "$lib/config/mapProviders";
  import { ensureCustomMapsLoaded, watchMapProvider } from "$lib/stores/customMaps";
  import { onMapFocus, type MapFocusRequest } from "$lib/stores/mapFocus";
  import {
    SEARCH_POINT_RADIUS_3D_M, SEARCH_MIN_RADIUS_3D_M, SEARCH_PITCH_3D_DEG, SEARCH_TERRAIN_WAIT_MS,
    SEARCH_PIN_SHOW_MS, SEARCH_PIN_FADE_MS, SEARCH_PIN_SVG,
  } from "$lib/config/mapSearch";
  import { getCachedTile, putCachedTile, initTileCache } from "$lib/cache/tileCache";
  import { loadTileBytes } from "$lib/cache/tileLoader";
  import { isKnownUnavailable, isPlaceholderTile } from "$lib/cache/tileAvailability";
  import { isValidGpsCoordinate, MIN_FIX_SATELLITES } from "$lib/helpers/telemetry";
  import {
    segmentTrackByFlightMode,
    segmentTrackByAltitude,
    segmentTrackBySpeed,
    segmentTrackBySignal,
    segmentTrackByAgl,
    trackPointColorizer,
    getNavStateColor,
    type TrackColorMode,
    type TrackSegment,
  } from "$lib/helpers/trackColors";
  import type { TrackAgl } from "$lib/helpers/trackAgl";
  import { modeColor, guidedTargetOf } from "$lib/helpers/flightModeRegistry";
  import { requestFrame, cancelFrame } from "$lib/helpers/frameLimiter";
  import {
    MAP_SWITCH_PREROLL_MAX_MS, MAP_SWITCH_TILT_MS, rangeForZoom, zoomForRange, easeInOutCubic,
    lerpAngleRad, orbitAxes, orbitAngles, type MapView2d,
  } from "$lib/helpers/mapViewMatch";
  import { SwitchPosition, rawPosition, beginHeightSquash, setHeightSquash, endHeightSquash, squashedPoint } from "$lib/helpers/mapSwitchHeights";
  import { isMobile } from "$lib/platform";
  import { cameraMotionAllowed } from "$lib/helpers/cameraMotion";
  import { holdRepeat } from "$lib/helpers/holdRepeat";
  import type { TelemetryRecord } from "$lib/stores/flightlog";
  import { toTelemetryData } from "$lib/adapters/telemetryAdapter";
  import type { PlatformType, UavModelOverride } from "$lib/helpers/uavIcons";
  import { PLATFORM_GENERIC } from "$lib/helpers/uavIcons";
  import { flightPathVector } from "$lib/utils/flightPath";
  import { modelUriForPlatform } from "$lib/helpers/uavModels";
  import { createCustomLayers3d, type CustomLayers3d } from "$lib/helpers/customLayers3d";
  import {
    mission, showMission, replayActive, tempEditWp,
    hasLocation, toDeg, WpAction, type Waypoint, type Mission,
  } from "$lib/stores/mission";
  import { wpIconSpec, type WpIconSpec } from "$lib/helpers/missionIcons";
  import {
    arduMission, arduTempEditWp, type ArduWaypoint,
    MAV_CMD_DO_JUMP,
  } from "$lib/stores/missionArdupilot";
  import { arduAltRef, arduFollowsTerrain } from "$lib/helpers/arduAltRef";
  import { arduRouteCommands } from "$lib/helpers/missionLibraryArdu";
  import { terrainLegModel } from "$lib/stores/terrainLegs";
  import { legPatternRuns, legSectionRuns, TERRAIN_LEG_JOINT_COLOR, type TerrainLegModel } from "$lib/helpers/terrainLegPath";
  import { flownRouteLegs, type FlownPoint, type RouteNode } from "$lib/helpers/terrainLegRoute";
  import { cmdHasLocation, cmdStandaloneCoordinate, cmdIsTakeoff } from "$lib/helpers/arduCommandCatalog";
  import { arduWpIconSpec, arduTakeoffStandInSpec } from "$lib/helpers/missionIconsArdupilot";
  import { arduTakeoffAnchor, arduTakeoffFallback } from "$lib/stores/arduTakeoffAnchor";
  import { startReference, startMarker, arduClimbOut } from "$lib/stores/startPoint";
  import type { StartMarker, StartReference } from "$lib/helpers/startPoint";
  import { activeTurnSettings } from "$lib/stores/turnPreview";
  import { arduTurnPreview, inavTurnPreview, turnPreviewApproximate, type TurnCorner, type TurnSettings } from "$lib/helpers/turnPreviewModels";
  import { arduPosContext, arduItemPos, arduMissionPoints, firstTakeoffPos, anchorChanged, isClimbOutTakeoff, locatedAtZero, type ArduPosContext, type ArduTakeoffAnchor, type ArduTakeoffFallback, type ClimbOutInput } from "$lib/helpers/arduTakeoffAnchor";
  import { MISSION_PATH_COLOR } from "$lib/helpers/missionIconPrimitives";
  import { autopilotSystem, type AutopilotSystem } from "$lib/stores/autopilotContext";
  import { frameMissionSignal, frameFleetSignal, onWaypointFocus, type WaypointFocus } from "$lib/stores/mapCamera";
  import { activeWpNumber } from "$lib/stores/navStatus";
  import {
    buildDisplayNumbers, isFlightPathWp, findMissionEndIndex, findPreviousGeoWp,
  } from "$lib/helpers/missionGeometry";
  import { resolveMissionAltitudes, resolveArduMissionAltitudes, type ArduWpAlt, type WpMsl } from "$lib/helpers/terrainProfile";
  import { sunAltitudeDeg, cesiumLikeBrightness } from "$lib/utils/sun";
  import { ensureUserLocation, resolveUserLocation, userGeoLocation } from "$lib/helpers/userLocation";
  import FpvHud from "$lib/components/FpvHud.svelte";
  import { convertSpeed, convertAltitude, convertDistance, convertVerticalSpeed, formatConverted, speedDigits } from "$lib/utils/units";
  import { haversineDistance, bearing, destinationPoint } from "$lib/utils/geo";
  import type { SpeedUnit, AltitudeUnit, RadarMapSettings, GcsMode, Detail3D } from "$lib/stores/settings";
  import { radarVehicles, radarSelection, type RadarSnapshot } from "$lib/stores/radarTracking";
  import { aeroData, aeroDebug3d, aeroFocus, aeroSelected, selectAirspace, type AeroPoint, type Airspace, type AltLimit } from "$lib/stores/airspace";
  import { airspaceStyle, airspaceBoundaryM, airspaceContainsPoint, airspaceIsRelevant, isAirspaceHidden, airportBillboard, rcAirfieldBillboard } from "$lib/helpers/airspaceStyle";
  import { contactColor, ffContactColor, contactVisibleOnMap, REL_OVERRIDE_M } from "$lib/helpers/radarMap";
  import { ARROW_POLY, contactModelClass, radarModelUri, type RadarModelClass } from "$lib/helpers/radar3d";
  import { radarAlertLevels, ALERT_CONFIG, type AlertLevel } from "$lib/controllers/radarAlerts";
  import { safehomeWorking, isSafehomeEmpty } from "$lib/stores/safehome";
  import { geozoneWorking, geozoneMissionResult, GEOZONE_SHAPE_CIRCULAR } from "$lib/stores/geozone";
  import { geozonePathStyle, geozoneRadiusM } from "$lib/helpers/geozoneStyle";
  import { fenceWorking, FENCE_SHAPE_CIRCLE } from "$lib/stores/fence";
  import { fencePathStyle, fenceRadiusM } from "$lib/helpers/fenceStyle";
  import { rallyWorking } from "$lib/stores/rally";
  import { t } from "svelte-i18n";
  import { buildApproachGeometry } from "$lib/helpers/autolandGeometry";

  /** Route 3D diagnostics into the file logger (Settings → Diagnostics): a release build has no console,
   *  and Cesium failures are otherwise lost. Mirrors logVideo in stores/video.ts. */
  function log3d(level: 'warn' | 'debug', message: string): void {
    if (level === 'warn') console.warn(`[Map3D] ${message}`);
    else console.log(`[Map3D] ${message}`);
    void invoke('log_frontend', { level, area: '3d', message }).catch(() => {});
  }

  /** Capability fingerprint for remote diagnosis. Cesium needs WebGL2; the OffscreenCanvas state and
   *  the UA (which carries the WebKit build) tell the rest of the story from a single log line. */
  function probe3dCapabilities(): { healthy: boolean; summary: string } {
    const c = document.createElement('canvas');
    let webgl2 = false;
    let webgl1 = false;
    try { webgl2 = !!c.getContext('webgl2'); } catch { /* treated as absent */ }
    try { webgl1 = webgl2 || !!c.getContext('webgl'); } catch { /* treated as absent */ }
    const summary =
      `webgl2=${webgl2} webgl1=${webgl1} offscreenCanvas=${offscreenCanvasState} ` +
      `dpr=${typeof window !== 'undefined' ? window.devicePixelRatio : '?'} ` +
      `ua="${typeof navigator !== 'undefined' ? navigator.userAgent : '?'}"`;
    return { healthy: webgl2 && offscreenCanvasState === 'native', summary };
  }

  let {
    active = true,
    playbackTrack = [],
    playbackPoint = null,
    playbackAltRelative = false,
    playbackHeightsRev = 0,
    replayStartEpochMs = null,
    trackColorMode = 'flightmode' as TrackColorMode,
    playbackAgl = null,
    platformType = PLATFORM_GENERIC as PlatformType,
    modelOverride = 'auto' as UavModelOverride,
    fcVariant = 'INAV',
    mapViewMode = '3d' as '2d' | '3d',
    onToggleMapView,
    onCamFocus,
    radarActive = false,
    radarMapSettings = null,
    radarRefAltM = null,
    radarReference = null,
    onIonTokenRejected,
    centerInsetRight = 0,
    centerInsetBottom = 0,
    vehiclePresent = false,
    map2dMode = 'free',
  }: {
    /** The vehicle marker is on the map (stores/vehicleOnMap): the camera modes that lock onto it need it. */
    vehiclePresent?: boolean;
    /** The 2D map's own view mode: free (and fleet) keep the free camera linked to the 2D view. */
    map2dMode?: 'free' | 'follow' | 'heading-follow' | 'fleet';
    /** Width (css px) of an overlay covering the map's RIGHT edge (phone widget column): the corner controls
     *  move left by it and the projection is shifted (`frustum.xOffset`, applyCenterInset) so the camera
     *  target sits in the middle of the UNCOVERED area (PHONE_UI.md D16). */
    centerInsetRight?: number;
    /** Height (css px) of an overlay on the map's BOTTOM edge (the phone's bottom widget slots,
     *  PHONE_BOTTOM_WIDGETS.md B7): the projection slides up by half of it (`frustum.yOffset`). */
    centerInsetBottom?: number;
    active?: boolean;
    playbackTrack?: TelemetryRecord[];
    playbackPoint?: TelemetryRecord | null;
    /** The replayed flight's `alt_m` is relative to the arming point, not MSL. */
    playbackAltRelative?: boolean;
    /** Changes when the records of `playbackTrack` got their `height_msl` after the track was drawn. */
    playbackHeightsRev?: number;
    /** Absolute flight-start epoch (ms); playbackPoint.timestamp_ms is relative to this. */
    replayStartEpochMs?: number | null;
    trackColorMode?: TrackColorMode;
    /** AGL of `playbackTrack`, null while it is loading or without terrain. */
    playbackAgl?: TrackAgl | null;
    platformType?: PlatformType;
    modelOverride?: UavModelOverride;
    fcVariant?: string;
    mapViewMode?: '2d' | '3d';
    onToggleMapView?: () => void;
    /** Fired on camera move-end with the focus point over the globe — drives the radar query centre. */
    onCamFocus?: (lat: number, lon: number) => void;
    /** Radar master enable (renders no contacts when off). */
    radarActive?: boolean;
    /** Map rendering controls for radar contacts, or null. */
    radarMapSettings?: RadarMapSettings | null;
    /** Reference altitude (m MSL) for the relative-altitude colour scale / ground gating, or null. */
    radarRefAltM?: number | null;
    /** Distance/bearing reference (UAV valid-fix else GCS) for the selected-contact label, or null. */
    radarReference?: { lat: number; lon: number } | null;
    /** Cesium ion refused the access token (HTTP 401 / 403) when the world terrain was requested. */
    onIonTokenRejected?: () => void;
  } = $props();

  // ── State ──

  let cesiumContainer: HTMLDivElement;
  let viewer: Cesium.Viewer | undefined = $state(undefined);
    let uavEntity: Cesium.Entity | undefined;
  let homeEntity: Cesium.Entity | undefined;
  let playbackTrackEntity: Cesium.Entity | undefined;
  // Static full-track line segments — built once per track/color change.
  let playbackTrackParts: Cesium.Entity[] = [];
  // Progressive ground shadow + altitude curtain up to the replay position; finalized chunks are never touched,
  // only the in-progress chunk is recreated. The shadow (plain black, clampToGround = expensive) chunks by size
  // and merges per SHADOW_MERGE_POINTS; the curtain chunks by colour run (gradient quantized to 20 buckets).
  let decoFinalized: Cesium.Entity[] = [];          // merged shadow chunks + finalized curtain chunks
  let decoActiveShadow: Cesium.Entity | undefined;
  let decoActiveCurtain: Cesium.Entity | undefined;
  let shadowActivePos: Cesium.Cartesian3[] = [];    // in-progress shadow chunk (size-bounded)
  let shadowPending: { entity: Cesium.Entity; positions: Cesium.Cartesian3[] }[] = []; // awaiting merge
  let shadowPendingPoints = 0;
  let curtainActivePos: Cesium.Cartesian3[] = [];   // in-progress curtain chunk (colour run)
  let decoActiveColor = '';
  let decoValidTrack: TelemetryRecord[] = [];        // valid points of the loaded track
  let decoColorMode: TrackColorMode = 'flightmode';
  let decoPointColor: (r: TelemetryRecord) => string = () => '#f5a623';
  let decoRenderedCount = 0;                         // flown points drawn (append cursor)
  let decoLastFlown = 0;                             // last observed flown count (direction)
  let decoThrottleUntil = 0;
  let decoTrailingTimer: ReturnType<typeof setTimeout> | null = null;
  let decoRebuildTimer: ReturnType<typeof setTimeout> | null = null; // reverse-scrub debounce
  let decoLoading = false;                           // suppress deco growth during an (async) track load
  let curtainEnabled = false;                        // settings.altitudeCurtain3D
  const DECO_CHUNK_MAX = 150;                        // finalize a chunk at this many points
  const SHADOW_MERGE_POINTS = 1200;                  // consolidate pending shadow chunks at this size
  const TRACK_MIN_STEP_M = 2.5;                      // decimation: drop steps shorter than this (3D only)

  // ── 3D render frame-rate cap (settings.lowPower3D) ──
  // A 60fps baseline always applies (else Cesium renders at 120/144 Hz for nothing). Low power = 20fps:
  // off = 60 · on = always 20 · auto = 20 only while on battery (queried from the backend).
  let lowPower3DSetting: 'off' | 'on' | 'auto' = 'off';
  let detail3DSetting: Detail3D = DEFAULT_DETAIL_3D;
  let onBattery = false;
  let batteryPollId: ReturnType<typeof setInterval> | undefined;
  const BASE_FPS = 60;
  const LOW_POWER_FPS = 20;

  // ── OSM buildings ── Ion asset 96188, so it needs a token like World Terrain. Held here so the settings
  // watcher can add/remove it without rebuilding the viewer; `buildingsLoading` stops a second toggle
  // racing the first load into adding the tileset twice.
  let buildingsEnabled = false;                      // settings.buildings3D
  let buildingsTileset: Cesium.Cesium3DTileset | undefined;
  let buildingsLoading = false;

  // ── Sun / lighting ──
  let lightingEnabled = false;                       // settings.realLighting3D → globe sun-shading
  let replayTimeEnabled = false;                     // settings.logReplayTime → clock from log timestamp
  let nightModeSetting: 'off' | 'auto' | 'on' = 'off'; // settings.nightMode2D (also applies to 3D)
  // Dev tool: override the sky clock with a manual time-of-day to preview lighting — driven from the
  // Debug Monitor's Performance tab (stores/perf3d `perf3dTimeOverride`), mirrored here on change.
  let devTimeActive = false;                         // override active
  let devTimeMin = 12 * 60;                          // minutes since midnight (local solar at view lon)
  $effect(() => {
    const o = $perf3dTimeOverride;
    devTimeActive = o.active;
    devTimeMin = o.minutes;
    untrack(applyClockTime);
  });
  // Night dimming: Cesium's own night side is ×0.3; we darken ONLY the imagery layers to match
  // (entities/sky stay bright, like 2D). Applied as the darker of the two sources — never stacked
  // on top of the real-lighting night shading.
  const NIGHT_BRIGHTNESS_3D = 0.3;
  let appliedImageryBrightness = 1.0;                // last value pushed to imagery layers
  let nightTimer3D: ReturnType<typeof setInterval> | undefined; // auto re-check (system-time drift)
  let unsubUserGeo: (() => void) | undefined;        // recompute when OS geolocation resolves

  // ── Mission overlay (mirrors the 2D map: same markers/lines + drop-lines) ──
  let missionEntities: Cesium.Entity[] = [];         // billboards (markers, launch, active glow)
  let missionPrimitives: Cesium.Primitive[] = [];    // overlay lines — depth-test-free primitives (no z-fight)
  let missionRenderToken = 0;                        // guards async terrain races
  let lastMissionSig = '';                           // signature of the drawn model → skip identical redraws
  // Terrain-altitude resolution cache, keyed by a signature of the alt-affecting inputs (WP positions/frames +
  // launch/home): a re-open reuses the altitudes instead of re-sampling terrain (15–20 s). Cheap visual
  // changes (active WP, greying, geoid) still rebuild + redraw each render.
  let inavAltCache: { sig: string; alts: Map<number, WpMsl>; launchGround: number | null } | null = null;
  let arduAltCache: { sig: string; alts: Map<number, ArduWpAlt>; homeRefMsl: number | null } | null = null;
  // The live ground correction in whole metres: the FC's home altitude is moved by it, so heights relative
  // to home stay beside the aircraft. Whole metres, left only by 0.75 m, keep its jitter from re-rendering
  // the mission.
  let homeShift3d = 0;
  // The live marker's height is taken when the height frame changes: the level's own slow drift between two
  // frames would re-base the smoother at a second cadence and shorten its intervals. Without a new frame it is
  // refreshed after this long, well past the slowest link's frame interval.
  const LIVE_HEIGHT_REFRESH_MS = 3000;
  let liveHeightIn = NaN, liveHeightRef = NaN, liveHeightAtMs = 0, liveHeightMsl = 0;
  let curMission: Mission = get(mission);
  let curShowMission = get(showMission);
  let curReplayActive = get(replayActive);
  let curStartRef3d: StartReference | null = get(startReference);
  let curActiveWp3d = get(activeWpNumber); // FC's active target WP (0 = none) → pulsing green glow
  let unsubActiveWp3d: (() => void) | undefined;
  let wpPulseActive = false; // an active-WP glow is on screen → keep rendering continuously
  let playbackMarkerEntity: Cesium.Entity | undefined;
  let unsubTelemetry: (() => void) | undefined;
  let unsubHome: (() => void) | undefined;
  let unsubSettingsWatch: (() => void) | undefined;
  let unsubProviderWatch: (() => void) | undefined;
  let unsubCustomFocus3d: (() => void) | undefined;
  let unsubWpFocus3d: (() => void) | undefined;
  let unsubMissionStore: (() => void) | undefined;
  let unsubShowMissionStore: (() => void) | undefined;
  let unsubReplayStore: (() => void) | undefined;
  let unsubStartRef3d: (() => void) | undefined;
  let unsubLiveTrack: (() => void) | undefined;

  // ArduPilot mission overlay — separate model/store from INAV, but reuses the shared icon specs
  // (arduWpIconSpec) and the same billboard/line/glow/drop-line primitives. The active autopilot
  // system picks which mission renders (3D mirror of the 2D MissionLayer switcher).
  let curArduMission: ArduWaypoint[] = get(arduMission);
  let curAutopilotSystem: AutopilotSystem = get(autopilotSystem);
  let curHome3d: HomePosition = get(homePosition);
  // Last home we acted on. ArduPilot re-sends HOME_POSITION ~0.2 Hz, jittering sub-metre (EKF origin),
  // so we re-render only when home meaningfully moved — else the 5 s rebuild flickers the mission polylines.
  let lastRenderedHome3d: { set: boolean; lat: number; lon: number; alt: number; source: string } | null = null;
  let unsubArduMission: (() => void) | undefined;
  let unsubAutopilot: (() => void) | undefined;
  // ArduPilot take-off anchor: a rebuild samples the terrain under every waypoint, so it waits for a real move.
  const ANCHOR_REBUILD_M = 5;
  let curArduAnchor3d: ArduTakeoffAnchor | null = null;
  let actedArduAnchor3d: ArduTakeoffAnchor | null = null;
  let curArduFallback3d: ArduTakeoffFallback = { planned: null, replayHome: null };
  let curStartMarker3d: StartMarker | null = null;
  let curClimbOut3d: ClimbOutInput | null = null;
  let unsubClimbOut3d: (() => void) | undefined;
  let unsubArduAnchor3d: (() => void) | undefined;
  let unsubArduFallback3d: (() => void) | undefined;
  let unsubStartMarker3d: (() => void) | undefined;
  let curTurns3d: TurnSettings | null = null;
  let unsubTurns3d: (() => void) | undefined;
  let curTerrainModel3d: TerrainLegModel | null = get(terrainLegModel);
  let unsubTerrainModel3d: (() => void) | undefined;
  // Flown terrain-following legs, keyed by their route nodes and model: a rebuild re-samples them otherwise.
  let arduFlownCache: { sig: string; legs: (FlownPoint[] | null)[] } | null = null;

  // Live trail — driven entirely by `liveTrack` (full history since arm), so it renders whenever 3D opens, at
  // the right height once the geoid offset is known. Finalized runs are static polylines; the growing run
  // is a CallbackProperty (no entity churn / flicker).
  let lastTrailLat = 0;
  let lastTrailLon = 0;
  let trailSegments3D: { entity: Cesium.Entity; color: string }[] = [];
  let activeTrailEntity: Cesium.Entity | undefined;
  let activeTrailPositions: Cesium.Cartesian3[] = [];
  let trailCurrentColor3D = '';
  let trailConsumed = 0; // how many liveTrack points are already in the trail (incremental append cursor)
  // Newest point held back one segment: the UAV marker is smoothed (lags the raw fix), so drawing the
  // trail to the latest point shoots the coloured line ahead of the craft (very visible in FPV). Commit
  // a point only once the NEXT arrives, so the drawn tip always trails the live position.
  let pendingTrailPos: Cesium.Cartesian3 | undefined;
  let pendingTrailColor = '';
  const MIN_TRAIL_DIST_3D = 1; // meters
  /** Points per dynamic run before it is baked into a static segment: the CallbackProperty polyline is
   *  rebuilt on EVERY render, so unbounded its cost grows with the flight. 256 × 5 m ≈ 1.3 km. */
  const TRAIL_CHUNK_POINTS = 256;
  // Pre-arm trail: a thin plain black, ground-clamped line of GPS movement while DISARMED (monitoring
  // only). Cleared on arm; the colored flight trail takes over.
  let preArmTrailEntity: Cesium.Entity | undefined;
  let preArmPositions3D: Cesium.Cartesian3[] = [];
  let lastPreArmLat = 0;
  let lastPreArmLon = 0;

  // Camera mode: free (no lock) | follow (smooth chase) | orbit (locked target, free orbit)
  //            | fpv (first-person: camera replaces the model, follows all axes)
  //            | fleet (frame every connected vehicle — or the 2+ selected ones — and keep them in view)
  type Camera3DMode = 'free' | 'fleet' | 'follow' | 'orbit' | 'fpv';
  let cameraMode = $state<Camera3DMode>('free');
  // World pose of the camera before an entity was tracked; kept through the flight back to it.
  let trackReturnPose: { position: Cesium.Cartesian3; heading: number; pitch: number; roll: number } | null = null;
  let trackReturning = false;
  let trackReleaseTimer: ReturnType<typeof setTimeout> | undefined;
  const TRACK_RELEASE_DELAY_MS = 300;

  // ── FPV (first-person view) ──
  const FPV_FOV_MIN = 30;            // narrowest "lens" (deg, horizontal)
  const FPV_FOV_MAX = 120;           // widest "lens"
  const FPV_PINCH_PER_STEP = 8;      // pinch travel per zoom step, in Cesium's quarter pixels
  const FPV_EYE_HEIGHT_M = 0.5;      // raise the eye slightly above the track to avoid trail clipping
  const FPV_MIN_CLEARANCE_M = 1.5;   // never let the eye dip below the loaded terrain surface
  const FPV_TRACK_ALPHA = 0.4;       // flight track is dimmed so it doesn't fill the view
  let fpvFov = $state(60);           // horizontal field of view (deg), the FPV "zoom"
  let fpvZoomHandler: Cesium.ScreenSpaceEventHandler | undefined;
  // Live HUD data (raw SI) for the FPV overlay — updated from the active source (replay/live).
  let hud = $state({ heading: 0, pitch: 0, roll: 0, altM: 0, speedMs: 0, speedIsAir: false, fpmGamma: 0, fpmCrab: 0, fpmShown: false });
  let hudSpeedUnit = $state<SpeedUnit>('kmh');
  let hudAltUnit = $state<AltitudeUnit>('m');
  const fpvScratchM3 = new Cesium.Matrix3();
  const fpvScratchDir = new Cesium.Cartesian3();
  const fpvScratchUp = new Cesium.Cartesian3();
  const fpvScratchCarto = new Cesium.Cartographic();

  // Range (meters to target) for follow and orbit modes. Updated by zoom buttons and
  // mouse-wheel zoom. Separate from free mode which uses Cesium's native zoom.
  let lockRange = 200;

  // Follow cam pitch: user-adjustable, clamped to 0 (horizon) … -π/2 (top-down).
  // Driven by a custom vertical-drag handler (setFollowCameraControls) — Cesium's
  // own rotate is disabled in follow so a sideways drag can't fight the heading lock.
  let followPitch = -20 * (Math.PI / 180);
  // Custom pitch-drag state for heading-locked follow.
  let camDragHandler: Cesium.ScreenSpaceEventHandler | undefined;
  let pitchDragActive = false;
  let pitchDragLastY = 0;
  const FOLLOW_PITCH_SENS = 0.005; // radians per pixel of vertical drag

  // Orbit cam: tracks the lerped point the camera orbits around
  let orbitCenter = new Cesium.Cartesian3();
  let orbitLerpActive = false;
  let orbitInited = false;
  let orbitCurrentPos = { lat: 0, lon: 0, alt: 0 };
  let orbitTargetPos = { lat: 0, lon: 0, alt: 0 };

  // Smooth chase camera interpolation state
  let chaseLerpActive = false;
  let chaseTarget = { lat: 0, lon: 0, alt: 0, heading: 0 };
  let chaseCurrent = { lat: 0, lon: 0, alt: 0, heading: 0 };
  let chaseInited = false;
  // Lerp factor PER FRAME on purpose, the camera loops run at the display's rate (not the frame limiter):
  // a time-based factor makes the aircraft jitter fore / aft against the camera. Price: the lag (230 ms
  // at 60 Hz) shrinks on a faster display.
  const CHASE_SMOOTHING = 0.07; // 0..1 — lower = smoother
  /** Whether an exponential camera lerp has effectively reached its target (≈cm / centi-degree —
   *  far below anything visible), so its rAF loop may go to sleep instead of rendering forever. */
  function cameraLerpSettled(
    cur: { lat: number; lon: number; alt: number; heading?: number },
    tgt: { lat: number; lon: number; alt: number; heading?: number },
  ): boolean {
    const dHead = cur.heading != null && tgt.heading != null
      ? Math.abs((((cur.heading - tgt.heading) % 360) + 540) % 360 - 180)
      : 0;
    return (
      Math.abs(cur.lat - tgt.lat) < 1e-7 &&
      Math.abs(cur.lon - tgt.lon) < 1e-7 &&
      Math.abs(cur.alt - tgt.alt) < 0.05 &&
      dHead < 0.05
    );
  }

  // Geoid undulation N = ellipsoid − MSL, derived from terrain (cesiumGround_ellipsoid −
  // copernicusGround_MSL) at the first track point — GPS-independent, so a tower/rooftop start isn't
  // snapped to ground.
  let geoidOffset = 0;
  // Aircraft and their tracks are drawn this far (m) above their height: a model standing on the ground keeps
  // its lower half out of the terrain. Drawing only, no reading carries it.
  const CRAFT_LIFT_M = 1;
  // Replay anchor for records without `height_msl` (ellipsoid = startMslGps + geoidOffset + launch height):
  // GPS MSL at the first fix, terrain there for a relative flight; also the geoid's fallback ground.
  let startMslGps = 0;

  // One offset per scene: an overlay's sample stands until the aircraft's own replaces it (`geoidAtCraft`);
  // callers share the in-flight promise instead of drawing at 0.
  let geoidComputed = false;
  // The offset was sampled at the aircraft's own position (live fix, replay start). One sampled at an overlay's
  // reference (mission, airspaces, radar) is replaced by it: the two terrain sets differ by metres from place
  // to place, and it is the aircraft that has to stand on the ground.
  let geoidAtCraft = false;
  let geoidEnsuring = -1; // the `geoidGen` whose aircraft sample is in flight
  let geoidPromise: Promise<boolean> | null = null; // the in-flight single-flight computation
  let geoidPromiseAtCraft = false;
  let geoidGen = 0; // bumped on a source switch so an in-flight sample can't apply a stale offset
  // Connection-edge detection for source-switch clearing.
  let prevConnStatus: ConnectionStatus = get(connection).status;
  // Set on a fresh connect; the next telemetry frame decides whether to clear
  // (only if the UAV is DISARMED — armed = connection recovery, keep the track).
  let pendingConnectArmCheck = false;
  // Go-to-UAV on connect: armed on a fresh connect, fired once on the first 3D fix (free look only).
  let pendingUavJump3d = false;
  let unsubConnection: (() => void) | undefined;
  let unsubFrameMission3d: (() => void) | undefined;

  // ── Foreign-vehicle (radar) 3D contacts ──
  // One record per contact id; CallbackProperties read from it, so snapshots diff fields instead of recreating
  // entities. Silhouette sized in px by distance; drop-line + ground circle gated to the colour-scale zone.
  type Radar3dRec = {
    id: string;
    lat: number; lon: number;
    headingDeg: number | null;
    modelClass: RadarModelClass; // which radar glb to render (mapped from system + ADS-B category)
    callsign: string;          // label text (callsign or id)
    altM: number;              // altitude (m) for the label
    groundSpeedMs: number | null;
    verticalSpeedMs: number | null;
    contactEll: number;        // contact ellipsoid height (MSL + geoid)
    color: Cesium.Color;       // altitude-coded tint
    showGround: boolean;       // drop-line + circle visible (Δ ≤ +2000 m, or debug+show-all)
    selected: boolean;
    hideRadiusM: number;       // radius beyond which the contact is hidden (showAll → 1000 km)
    // Drop-line colour in a single ConstantProperty so we update it IN PLACE (setValue) rather than
    // replace the material each poll — replacing rebuilds the material (the colour-coded "blink").
    dropColorCP?: Cesium.ConstantProperty;
    dropColor?: Cesium.Color;
    alertLevel: AlertLevel | null; // conflict-alert highlight (pulsing red/yellow), or null
    groundSig?: string;        // last-synced ground signature — skip the whole ground update if unchanged
    modelSig?: string;         // last-synced model signature — skip the model update if unchanged
    entities: Cesium.Entity[];
    bundleClass?: RadarModelClass; // model class of the currently-assigned bundle (for pool return)
  };
  // Reusable 5-entity bundle (model + ground geometry). A Cesium `Model` per contact is expensive (node graph +
  // shaders → main-thread stall), so bundles are POOLED, not recreated; free bundles are keyed by model class
  // (a cross-class reuse needs a uri swap, which re-pays the setup).
  type Radar3dBundle = { entities: Cesium.Entity[]; dropColorCP: Cesium.ConstantProperty; dropColor: Cesium.Color; modelClass: RadarModelClass };
  const radar3dRecs = new Map<string, Radar3dRec>();
  const radar3dFree = new Map<RadarModelClass, Radar3dBundle[]>();
  // When no free bundle of the needed class exists, the rec is queued here and `drainRadarCreateQueue`
  // builds new bundles a few per frame (a dense first load can need ~150 at once — building all models
  // in one frame stutters). The rec is in `radar3dRecs` immediately (with no entities yet).
  const radar3dCreateQueue: Radar3dRec[] = [];
  let radar3dCreateRaf = 0;
  let radar3dSnap: RadarSnapshot = { adsb: [], formationFlight: [], radio: [], lastUpdate: 0 };
  let radar3dSelectedId: string | null = null;
  let radar3dAlertLevels: Map<string, AlertLevel> = new Map();
  let unsubRadar3d: (() => void) | undefined;
  let unsubRadarSel3d: (() => void) | undefined;
  let unsubRadarAlerts3d: (() => void) | undefined;
  // Click/hover picking: map each contact entity back to its id; handler set up in onMount.
  const radar3dEntityIds = new WeakMap<Cesium.Entity, string>();
  let radar3dPickHandler: Cesium.ScreenSpaceEventHandler | undefined;

  // ── Airspace Manager: obstacle columns (3D) ──
  // Obstacles as slim real-world-sized columns (OpenAIP gives the AGL height, no diameter), so they scale with
  // distance; based on a terrain sample, ground-relative only as a fallback.
  const obstacle3dEntities: Cesium.Entity[] = [];
  // One line up every column's axis: the slim cylinder is under a pixel wide from afar.
  let obstacle3dAxes: Cesium.Primitive | undefined;
  const OBSTACLE_3D_AXIS_PX = 3;
  let unsubAero3d: (() => void) | undefined;
  let customLayers3d: CustomLayers3d | undefined;
  let unsubAeroSel3d: (() => void) | undefined;
  let unsubAeroFocus3d: (() => void) | undefined;
  let uavLatLon: { lat: number; lon: number } | undefined; // last good UAV fix → fallback reference
  let airspaceEnabled = false;     // tracks the master toggle so the settings-watch can add/remove columns
  let obstacleD3 = false;          // tracks the obstacle 3D toggle (settings-watch rebuild trigger)
  let obstacleDistKm = 5;          // tracks the obstacle range (settings-watch rebuild trigger)
  let obstacle3dGen = 0;           // bumped per rebuild so an in-flight terrain sample can't apply a stale set
  let aeroRefGround: { lat: number; lon: number } | undefined; // cull centre of the last build

  /** Centre of the aero range windows: the aircraft while the camera is locked to it, else the ground point
   *  under the camera, which a turn in place does not move. */
  function aeroCullCentre(): { lat: number; lon: number } | null {
    return aeroCullLocked() ? { lat: pToLat, lon: pToLon } : getCamSubpoint();
  }
  const aeroCullLocked = () => pHas && (cameraMode === 'follow' || cameraMode === 'orbit' || cameraMode === 'fpv');
  /** Ground distance from the point under a roaming camera to the point it looks at (0: locked, or sky). */
  function aeroLookAheadM(focus?: { lat: number; lon: number } | null): number {
    if (aeroCullLocked()) return 0;
    const c = getCamSubpoint(), f = focus === undefined ? getCamFocus() : focus;
    return c && f ? haversineDistance(c.lat, c.lon, f.lat, f.lon) : 0;
  }
  let aeroLookAheadBuilt = 0; // look-ahead of the last obstacle / airfield build
  /** A range setting stretched by the look-ahead, at most doubled: past one range of look-ahead the circle
   *  around the looked-at point is only partly inside the window. */
  function aeroReachM(baseM: number): number {
    aeroLookAheadBuilt = aeroLookAheadM();
    return baseM + Math.min(aeroLookAheadBuilt, baseM);
  }
  /** Airspace range: fixed around the aircraft; for a roaming camera it grows with the camera distance and
   *  reaches past the looked-at point, capped. A look at the sky keeps the last range. */
  function airspaceRangeM(): number {
    if (aeroCullLocked()) return AIRSPACE_3D_LATERAL_M;
    const f = getCamFocus();
    if (!f) return airspaceRangeBuilt || AIRSPACE_3D_LATERAL_M;
    const around = Math.max(AIRSPACE_3D_LATERAL_M, f.range * AIRSPACE_3D_FREE_PER_RANGE);
    return Math.min(AIRSPACE_3D_FREE_MAX_M, around + aeroLookAheadM(f));
  }
  let airspaceRangeBuilt = 0; // range of the last airspace build
  let obstacleMoveTimer: ReturnType<typeof setTimeout> | undefined; // debounce camera-move rebuilds

  // ── Airspace Manager: airspace volumes (3D) ──
  // Extruded floor → ceiling for the airspaces near the reference plus the selected one. MSL/FL → value + the one
  // geoid offset of the scene (exact near the reference only); GND → terrain.
  const airspace3dPrimitives: Cesium.Primitive[] = [];
  let airspaceD3 = false;          // tracks the airspace 3D toggle (settings-watch rebuild trigger)
  let airspace3dGen = 0;           // race guard for the async terrain sample
  const AIRSPACE_3D_LATERAL_M = 10000;  // render airspaces with a boundary within this lateral distance
  const AIRSPACE_3D_FREE_PER_RANGE = 0.75, AIRSPACE_3D_FREE_MAX_M = 60000; // free camera: range per camera distance, capped
  const AIRSPACE_3D_MAX_EXTENT_KM = 80; // "inside" only renders airspaces up to this size (skip CTAs/upper air)
  const AIRSPACE_3D_MAX = 60;           // cap rendered volumes (the nearest win)
  const AIRSPACE_3D_HULL_ALPHA = 0.12, AIRSPACE_3D_SEL_HULL_ALPHA = 0.2;
  const AIRSPACE_3D_LINE_ALPHA = 0.75, AIRSPACE_3D_LINE_PX = 2;
  const AIRSPACE_3D_SEL_GLOW_PX = 14, AIRSPACE_3D_SEL_GLOW_POWER = 0.2;
  // Vertical edges only where the outline turns this sharply, and only on rings with few such corners
  // (an arc or a border-following outline would turn into a cage).
  const AIRSPACE_3D_CORNER_DEG = 30, AIRSPACE_3D_CORNER_MAX = 16;
  const ORBIT_TURN_MS = 1000;      // orbit camera turn towards a focused airspace or point, and back
  const ORBIT_AIRSPACE_MAX_RANGE_M = 15000, ORBIT_AIRSPACE_MIN_PITCH_DEG = -60;
  // The camera sits this much above the line aircraft → target, or the aircraft would hide what it points at.
  const ORBIT_TARGET_LIFT_DEG = 5;
  // Ground width a point focus shows: about what the 2D map shows at AERO_POINT_ZOOM (14) on a ~1000 px map.
  const POINT_FOCUS_VIEW_M = 6000;
  const POINT_ORBIT_RADIUS_M = 100; // sphere around a focused point for the orbit fit
  let aeroFocusGen3d = 0;           // a newer focus drops a point focus still waiting for its terrain height
  let orbitTurnRaf = 0;
  // Orbit view before the airspace / point turn (restored on deselect) and the view the turn ended on.
  let orbitAirspaceSaved: OrbitView | null = null;
  let orbitAirspaceHeld: OrbitView | null = null;
  // Leaving orbit, by whatever path, drops the remembered airspace view and the raised range cap.
  $effect(() => {
    if (cameraMode === 'orbit') return;
    if (orbitTurnRaf) { cancelAnimationFrame(orbitTurnRaf); orbitTurnRaf = 0; }
    orbitAirspaceSaved = orbitAirspaceHeld = null;
    orbitRangeCap = LOCK_ZOOM_MAX;
    publishOrbitDebug3d();
  });

  // ── Airspace Manager: airports and RC airfields (3D) ──
  const airport3dEntities = new Map<string, Cesium.Entity>(); // by content key (see updateAirports3D)
  // The badge SVG keeps a margin (disc 33 of 40 units): 30 px draws a disc of about 25 px.
  const AIRFIELD3D_PX = 30;
  let airportD3 = false;   // mirrors of the airport / RC 3D toggles (settings-watch rebuild triggers)
  let rcD3 = false;
  let airportDistKm = 15;  // tracks the airfield range (settings-watch rebuild trigger)
  const OBSTACLE_3D_RADIUS_M = 8;   // slim footprint (no diameter from the API) — tunable
  // OpenAIP often omits the AGL height: such a column gets a typed estimated height and is drawn yellow
  // instead of orange, so an estimate never passes for surveyed data.
  const OBSTACLE_3D_TURBINE_H = 120; // estimated height for a height-less wind turbine
  const OBSTACLE_3D_DEFAULT_H = 40;  // estimated height for a height-less generic obstacle
  const OBSTACLE_3D_MAX = 1200;      // cap rendered columns (dense regions → nearest-N to the reference)

  // ── Safehome + fixed-wing autoland overlay (INAV) ── mirrors Map.svelte::updateSafehome, fed by
  // `safehomeWorking`. The approach path is drawn at its real descent altitude, so each safehome needs a
  // terrain sample.
  let safehomeEntities: Cesium.Entity[] = [];        // markers + rings + approach legs (all Entities)
  let unsubSafehome3d: (() => void) | undefined;
  let unsubPerf3d: (() => void) | undefined;          // dev/--debug: Performance tab attach/detach
  let lastSafehomeArmed3d = false;                    // green ring is disarmed-only → redraw on arm change
  let safehome3dGen = 0;                              // race guard for the async terrain sample
  // Geozone overlay (INAV ≥8.0 FC config) — extruded volumes (circle → cylinder, polygon → hull).
  let geozone3dEntities: Cesium.Entity[] = [];
  let unsubGeozone3d: (() => void) | undefined;
  let geozone3dViolationEntities: Cesium.Entity[] = [];
  let unsubGeozoneViol3d: (() => void) | undefined;
  let geozone3dGen = 0;                               // race guard for the async terrain sample
  let geozoneD3 = true;                               // last-seen geozones 3D toggle (default on)
  // Geofence overlay (ArduPilot/PX4 MAVLink FC config) — extruded volumes to the global ALT_MAX.
  let fence3dEntities: Cesium.Entity[] = [];
  let unsubFence3d: (() => void) | undefined;
  let fence3dGen = 0;                                 // race guard for the async terrain sample
  let fenceD3 = true;                                 // last-seen fence 3D toggle (default on)
  // Rally points overlay (ArduPilot/PX4 RTL divert points) — ground-clamped labelled markers.
  let rally3dEntities: Cesium.Entity[] = [];
  let unsubRally3d: (() => void) | undefined;
  let rallyD3 = true;                                 // last-seen rally 3D toggle (default on)

  // One-shot camera recenter after mount.
  let needsInitialRecenter = true;

    // Home arm tracking for trail reset on re-arm
  let wasArmed = false;
  const ARMING_FLAG_ARMED = 2;

  // No transparent-tile fallback: it replaces the parent tile and the gray globe shows. Errors propagate, and
  // Cesium keeps the parent tile visible for FAILED tiles.

  /** World terrain is requested only with an Ion token; without one no provider ever arrives. */
  let worldTerrainRequested = false;

  /** The terrain asked for last: an older one failing late must not undo a newer request. */
  let terrainAsked: Cesium.Terrain | null = null;

  /** A load that fails (bad token, Ion unreachable) counts as not requested: nothing waits for it. The scene
   *  holds no provider while one loads and draws no globe tile without one, so a failure sets the ellipsoid. */
  function worldTerrain(): Cesium.Terrain {
    const terrain = Cesium.Terrain.fromWorldTerrain({ requestVertexNormals: true });
    worldTerrainRequested = true;
    terrainAsked = terrain;
    terrain.errorEvent.addEventListener((e) => {
      if (terrain !== terrainAsked) return;
      worldTerrainRequested = false;
      const status = (e as { statusCode?: number } | undefined)?.statusCode;
      log3d('warn', `world terrain failed to load, HTTP status: ${status ?? 'none'}`);
      if (viewer && !viewer.isDestroyed() && !viewer.scene.terrainProvider) {
        viewer.scene.terrainProvider = new Cesium.EllipsoidTerrainProvider();
        viewer.scene.globe.depthTestAgainstTerrain = false;
        viewer.scene.requestRender();
      }
      if (viewer && (status === 401 || status === 403)) onIonTokenRejected?.();
    });
    return terrain;
  }

  /** Wait for Cesium World Terrain to load; the provider, or null on timeout or when none was requested. */
  function waitForTerrain(v: Cesium.Viewer, timeoutMs = 15000): Promise<Cesium.TerrainProvider | null> {
    const tp = v.scene.terrainProvider;
    if (tp && !(tp instanceof Cesium.EllipsoidTerrainProvider)) {
      return Promise.resolve(tp);
    }
    if (!worldTerrainRequested) return Promise.resolve(null);
    return new Promise((resolve) => {
      const timeout = setTimeout(() => { listener(); resolve(null); }, timeoutMs);
      const listener = v.scene.terrainProviderChanged.addEventListener(() => {
        const current = v.scene.terrainProvider;
        if (current && !(current instanceof Cesium.EllipsoidTerrainProvider)) {
          clearTimeout(timeout);
          listener();
          resolve(current);
        }
      });
    });
  }

  // ── Cached Imagery Provider ──

  /** Leaflet URL template → Cesium format (strips Leaflet's {r} retina tag). */
  function leafletUrlToCesium(url: string): string {
    return url.replace('{r}', '');
  }

  /** Tile URL from a template + coordinates (incl. a user map's `{-y}` TMS row); the IndexedDB cache key. */
  function buildTileUrl(template: string, x: number, y: number, z: number, subdomains: string[]): string {
    return fillTileTemplate(template, z, x, y, subdomains);
  }

  /** Tile coordinates + provider for over-zoom placeholder detection. */
  type TileMeta = { providerId: string; z: number; x: number; y: number };

  /** Load a tile image: IndexedDB cache first, then the network. */
  async function loadCachedImage(url: string, meta: TileMeta | undefined, layerKey: string): Promise<HTMLImageElement> {
    // Custom (local folder) map: read straight from disk — never through the IndexedDB cache. A
    // missing tile rejects, so Cesium keeps the parent tile (same as a 404).
    if (isCustomTileUrl(url)) return decodeTileImage(await loadTileBytes(url, layerKey));
    // Check IndexedDB cache
    const cached = await getCachedTile(url);
    if (cached) {
      return new Promise<HTMLImageElement>((resolve, reject) => {
        const img = new Image();
        img.crossOrigin = '';
        img.onload = () => { URL.revokeObjectURL(cached); resolve(img); };
        img.onerror = () => {
          URL.revokeObjectURL(cached);
          // Cache entry corrupted — fall back to network
          fetchAndCacheImage(url, meta, layerKey).then(resolve, reject);
        };
        img.src = cached;
      });
    }
    // Cache miss — fetch from network
    return fetchAndCacheImage(url, meta, layerKey);
  }

  /** Fetch a tile and store it in the IndexedDB cache; throws on error so Cesium keeps the parent tile. */
  async function fetchAndCacheImage(url: string, meta: TileMeta | undefined, layerKey: string): Promise<HTMLImageElement> {
    // Route through the backend loader (reqwest/HTTP2) — same speed win as the 2D map.
    // layerKey (the provider template) caps concurrency per layer in the backend.
    const buf = await loadTileBytes(url, layerKey);
    // Over-zoom placeholder: reject (Cesium keeps the parent tile) and don't cache. Never trigger a full imagery
    // refresh here — removeAll() blanks the whole globe and, per region crossed in a replay, storms into a
    // stutter/permanent-blue collapse. Blank tiles that slip through self-correct on the next camera move.
    if (meta && isPlaceholderTile(meta.providerId, meta.z, meta.x, meta.y, buf, url)) {
      throw new Error('placeholder tile (over-zoom)');
    }
    putCachedTile(url, buf).catch(() => {}); // fire-and-forget
    return decodeTileImage(buf);
  }

  /** Tile bytes → Image (any pixel size: Cesium takes non-power-of-two textures, without mipmaps). */
  function decodeTileImage(buf: ArrayBuffer): Promise<HTMLImageElement> {
    return new Promise<HTMLImageElement>((resolve, reject) => {
      const blob = new Blob([buf]);
      const blobUrl = URL.createObjectURL(blob);
      const img = new Image();
      img.crossOrigin = '';
      img.onload = () => { URL.revokeObjectURL(blobUrl); resolve(img); };
      img.onerror = () => { URL.revokeObjectURL(blobUrl); reject(new Error('Tile decode failed')); };
      img.src = blobUrl;
    });
  }

  /** Cesium imagery provider whose requestImage goes through the shared IndexedDB tile cache. */
  function createCachedImageryProvider(provider: MapProvider): Cesium.UrlTemplateImageryProvider {
    const cesiumUrl = leafletUrlToCesium(provider.url);
    const hasSubdomains = cesiumUrl.includes('{s}');
    const subdomains = hasSubdomains ? ['a', 'b', 'c'] : [];

    // Cesium picks the imagery level from the tile width it is told, and on its own lands one level below
    // the 2D map's. High claims half the width (the 2D map's level); low renders at half density and
    // claims wider tiles, except on a custom map: a lower level falls below its lowest folder sooner.
    const dpr = typeof window !== 'undefined' ? window.devicePixelRatio || 1 : 1;
    const widthFactor = detail3DSetting === 'high' ? 0.5
      : detail3DSetting === 'medium' || provider.custom ? 1
      : Math.max(1, 2 / dpr);
    const texelPx = Math.round((provider.custom?.tileSize ?? provider.tileSize ?? 256) * widthFactor);

    const imgProvider = new Cesium.UrlTemplateImageryProvider({
      url: cesiumUrl,
      subdomains: hasSubdomains ? subdomains : undefined,
      maximumLevel: provider.cesiumMaxZoom ?? provider.maxZoom,
      // Cesium picks the imagery level from this claimed texel size, not from the image: the source's tile size
      // times widthFactor. Levels stay file levels.
      tileWidth: texelPx,
      tileHeight: texelPx,
      credit: new Cesium.Credit(provider.attribution, false),
    });

    // Override requestImage to route through our IndexedDB cache.
    // Errors (404, CORS) propagate as rejections → Cesium marks tile as FAILED
    // → parent tile remains visible (correct upsampling behavior).
    const detectId = provider.detectPlaceholders ? provider.id : undefined;
    const customMin = provider.custom?.minZoom;
    (imgProvider as any).requestImage = function (
      x: number, y: number, level: number, _request?: unknown
    ): Promise<HTMLImageElement> {
      // Custom map below its lowest level: nothing on disk — fail without a backend round-trip.
      if (customMin !== undefined && level < customMin) {
        return Promise.reject(new Error('tile unavailable (below custom map levels)'));
      }
      // Known over-zoom placeholder for this region → fail fast so Cesium keeps
      // the parent (z-1) tile, no network round-trip.
      if (detectId && isKnownUnavailable(detectId, level, x, y)) {
        return Promise.reject(new Error('tile unavailable (over-zoom)'));
      }
      const tileUrl = buildTileUrl(cesiumUrl, x, y, level, subdomains);
      const meta = detectId ? { providerId: detectId, z: level, x, y } : undefined;
      // provider.url (the Leaflet template) is the per-layer concurrency key — same as 2D.
      return loadCachedImage(tileUrl, meta, provider.url);
    };

    // Silently handle tile errors — prevents "rendering has stopped" crash.
    // The parent tile stays visible for failed child tiles.
    imgProvider.errorEvent.addEventListener(() => {});

    return imgProvider;
  }

  function applyMapProvider(provider: MapProvider) {
    if (!viewer) return;

    const layers = viewer.imageryLayers;

    // Remove all existing layers
    layers.removeAll();

    // Add base layer
    layers.addImageryProvider(createCachedImageryProvider(provider));

    // Add overlay layers (e.g. labels for hybrid)
    if (provider.overlays) {
      for (const ol of provider.overlays) {
        const olProvider = createCachedImageryProvider({
          id: '',
          label: '',
          url: ol.url,
          attribution: ol.attribution || '',
          maxZoom: ol.maxZoom,
          cesiumMaxZoom: ol.cesiumMaxZoom,
        });
        layers.addImageryProvider(olProvider);
      }
    }

    // Fresh layers default to brightness 1.0 → reset our cache and re-apply night dim.
    appliedImageryBrightness = 1.0;
    updateNightDim3D();

    viewer.scene.requestRender();
  }

  /** Fly to the current content (the UAV, replay or live, else the track-start anchor) once the canvas has a
   *  real size. Only while 3D shows: a `viewer.flyTo` queued on the hidden viewer would run on the next switch. */
  function recenter3D() {
    if (!viewer || !active) return;
    // Not right after the camera was synced to the 2D view (setCameraFromMapView, a seamless switch).
    if (performance.now() < recenterSuppressUntil) return;
    const tryFly = (attempt: number) => {
      if (!viewer) return;
      const c = viewer.canvas;
      if ((c.clientWidth < 2 || c.clientHeight < 2) && attempt < 30) {
        requestAnimationFrame(() => tryFly(attempt + 1));
        return;
      }
      const target = playbackMarkerEntity ?? uavEntity ?? playbackTrackEntity;
      if (!target) return;
      viewer.flyTo(target, {
        duration: 1.2,
        offset: new Cesium.HeadingPitchRange(0, Cesium.Math.toRadians(-45), 0),
      });
    };
    requestAnimationFrame(() => tryFly(0));
  }

  // Camera pitch when a replay track or a layer track is framed: flat enough to read the height profile.
  const TRACK_FRAME_PITCH_DEG = -30;
  const TRACK_FRAME_MIN_RADIUS_M = 100;

  /** Frame the whole replay track: from the south, range fitted to the viewport. Free look only: a follow
   *  mode gets the aircraft as before. Same suppression and layout deferral as `recenter3D`. */
  function frameTrack3d(positions: Cesium.Cartesian3[]) {
    if (!viewer) return;
    if (positions.length < 2 || !isFreeLook()) { recenter3D(); return; }
    if (performance.now() < recenterSuppressUntil) return;
    const sphere = Cesium.BoundingSphere.fromPoints(positions);
    // A hover or a bench log is a few metres across: fitted, the camera would sit right at the aircraft.
    sphere.radius = Math.max(sphere.radius, TRACK_FRAME_MIN_RADIUS_M);
    const tryFly = (attempt: number) => {
      if (!viewer) return;
      const c = viewer.canvas;
      if ((c.clientWidth < 2 || c.clientHeight < 2) && attempt < 30) {
        requestAnimationFrame(() => tryFly(attempt + 1));
        return;
      }
      pendingUavJump3d = false; // a log load is the latest positioning intent
      searchJumpGen3d++;
      stopEntityTracking();
      viewer.camera.flyToBoundingSphere(sphere, {
        duration: 1.2,
        offset: new Cesium.HeadingPitchRange(0, Cesium.Math.toRadians(TRACK_FRAME_PITCH_DEG), 0), // range 0 = fit
      });
    };
    requestAnimationFrame(() => tryFly(0));
  }

  /** The mission's positions for a camera fit. Reads the stores fresh (not the cached cur* mirrors): a
   *  clear-and-switch must not frame a stale system / mission / home. Same set as the 2D map's. */
  function missionCarts(): Cesium.Cartesian3[] {
    const carts: Cesium.Cartesian3[] = [];
    if (get(autopilotSystem) === 'inav') {
      for (const wp of get(mission).waypoints) {
        if (hasLocation(wp.action) && (wp.lat !== 0 || wp.lon !== 0)) carts.push(Cesium.Cartesian3.fromDegrees(toDeg(wp.lon), toDeg(wp.lat)));
      }
    } else {
      // ArduPilot take-offs where the map shows them, not at their stored coordinates.
      const wps = get(arduMission);
      const ctx = arduPosContext(get(autopilotSystem), wps, get(arduTakeoffAnchor), get(arduTakeoffFallback));
      for (const p of arduMissionPoints(wps, ctx)) carts.push(Cesium.Cartesian3.fromDegrees(p.lon, p.lat));
    }
    const sm = get(startMarker);
    if (sm) carts.push(Cesium.Cartesian3.fromDegrees(sm.lon, sm.lat));
    // Not a replay's start: the fit frames the mission.
    const hp = get(homePosition);
    if (hp.set && hp.source === 'fc') carts.push(Cesium.Cartesian3.fromDegrees(hp.lon, hp.lat));
    return carts;
  }

  /** Frame the whole loaded mission (free look only; a load never over a replay, which frames its own track). */
  async function frameMission3d(overReplay = false) {
    if (!viewer || !isFreeLook() || (get(replayActive) && !overReplay)) return;
    const carts = missionCarts();
    if (carts.length === 0) return;
    pendingUavJump3d = false; // a mission load is the latest positioning intent
    const sphere = Cesium.BoundingSphere.fromPoints(carts);
    // The points are on the ellipsoid: in high terrain the fit would aim below the ground.
    const centre = Cesium.Cartographic.fromCartesian(sphere.center);
    const gen = ++searchJumpGen3d;
    aeroFocusGen3d++;
    const ground = await groundHeightAt(Cesium.Math.toDegrees(centre.latitude), Cesium.Math.toDegrees(centre.longitude));
    if (gen !== searchJumpGen3d || !viewer || viewer.isDestroyed() || !isFreeLook() || (get(replayActive) && !overReplay)) return;
    stopEntityTracking();
    sphere.center = Cesium.Cartesian3.fromRadians(centre.longitude, centre.latitude, ground);
    const range = sphere.radius > 1 ? 0 : 600; // 0 = fit the whole sphere to the viewport; 600 m for a single WP
    viewer.camera.flyToBoundingSphere(sphere, {
      duration: 1.2,
      offset: new Cesium.HeadingPitchRange(0, Cesium.Math.toRadians(-45), range),
    });
  }

  // Suppress content fly-to until this timestamp (set by a 2D→3D camera sync).
  let recenterSuppressUntil = 0;
  // Pitch of the free 3D view when it has none of its own yet.
  const SYNC_PITCH = Cesium.Math.toRadians(-45);
  const MIN_SYNC_RANGE_M = 50;

  /** The free camera is linked to the 2D map: it looks at the spot the 2D map shows (`settings.map.center`)
   *  from the range that matches the 2D zoom; only heading and pitch are 3D's own. No fly-to. */
  function setCameraFromMapView(attempt = 0) {
    if (!viewer) return;
    const m = get(settings).map;
    if (!m?.center) { recenter3D(); return; }
    stopEntityTracking();
    const c = viewer.canvas;
    if ((c.clientWidth < 2 || c.clientHeight < 2) && attempt < 30) {
      requestAnimationFrame(() => setCameraFromMapView(attempt + 1));
      return;
    }
    const [lat, lon] = m.center;
    const { heading, pitch } = freeLookAngles();
    lookAtGround(lat, lon, new Cesium.HeadingPitchRange(heading, pitch, rangeFor2dZoom(lat, m.zoom ?? 14)));
    recenterSuppressUntil = performance.now() + 1500;
    viewer.scene.requestRender();
  }

  /** Range at which the 3D canvas shows the 2D map's scale (needs canvas size + FOV). */
  function rangeFor2dZoom(lat: number, zoom: number): number {
    const hPx = viewer?.canvas.clientHeight || 600;
    return Math.max(MIN_SYNC_RANGE_M, rangeForZoom(lat, zoom, hPx, cameraFovy()));
  }

  function cameraFovy(): number {
    try {
      const f = (viewer?.camera.frustum as Cesium.PerspectiveFrustum | undefined)?.fovy;
      if (f && isFinite(f)) return f;
    } catch { /* aspectRatio not ready yet */ }
    return Cesium.Math.toRadians(45);
  }

  function freeLookAngles(): { heading: number; pitch: number } {
    return cam3dSnapshot ?? { heading: 0, pitch: SYNC_PITCH };
  }

  /** Free camera onto a map point, `hpr` away from the GROUND there. The range is measured from the
   *  target: aimed at the ellipsoid, a close view of high terrain starts inside the mountain. The ground
   *  height arrives late — on a cold start the terrain provider itself is not there yet — so the view is
   *  placed at once and corrected unless the pilot moved it meanwhile. */
  function lookAtGround(lat: number, lon: number, hpr: Cesium.HeadingPitchRange) {
    if (!viewer) return;
    const cam = viewer.camera;
    const place = (ground: number) => {
      cam.lookAt(Cesium.Cartesian3.fromDegrees(lon, lat, ground), hpr);
      cam.lookAtTransform(Cesium.Matrix4.IDENTITY); // release the frame so manual controls work
    };
    const loaded = viewer.scene.globe.getHeight(Cesium.Cartographic.fromDegrees(lon, lat));
    place(loaded !== undefined && Number.isFinite(loaded) ? loaded : 0);
    const placed = { lon: cam.positionCartographic.longitude, lat: cam.positionCartographic.latitude, height: cam.positionCartographic.height, heading: cam.heading };
    void waitForTerrain(viewer).then(() => groundHeightAt(lat, lon)).then((ground) => {
      if (!viewer || viewer.isDestroyed() || !active || !isFreeLook() || camXfade) return;
      const c = viewer.camera;
      // Terrain collision may have lifted the camera; a pan, a turn or a zoom in is the pilot's.
      const untouched = Math.abs(c.positionCartographic.longitude - placed.lon) < 1e-7
        && Math.abs(c.positionCartographic.latitude - placed.lat) < 1e-7 && Math.abs(c.heading - placed.heading) < 1e-3
        && c.positionCartographic.height >= placed.height - 1;
      if (!untouched) return;
      place(ground);
      viewer.scene.requestRender();
    });
  }

  /** The camera of the current mode once 3D shows without a travel (instant switch, a cut switch). */
  function placeCameraForMode() {
    if (cameraMode === 'free') {
      if (freeView && !linkedTo2d()) restoreFreeView();
      else setCameraFromMapView();
    } else if (cameraMode === 'fleet') {
      if (!pHas) { setCameraFromMapView(); return; }
      chaseInited = false;
      orbitInited = false;
      fitFleet3D(true);
      viewer?.scene.requestRender();
    } else {
      placeLockedCamera();
      if (!pHas && cameraMode !== 'fpv') setCameraFromMapView();
    }
  }

  /** Only a free 2D map keeps the free 3D camera linked to its view (the fleet fit is a free view as well). */
  function linkedTo2d(): boolean {
    return map2dMode === 'free' || map2dMode === 'fleet';
  }

  // Heading and pitch of the free camera when 3D was last left; position and range come from the 2D map.
  let cam3dSnapshot: { heading: number; pitch: number } | null = null;

  // Each mode's own view for the session: free around its pivot, orbit around the aircraft, chase range and pitch.
  type PivotPose = { pivot: Cesium.Cartesian3; heading: number; pitch: number; range: number; roll: number };
  let freeView: PivotPose | null = null;
  let orbitMemory: OrbitView | null = null;
  let chaseMemory: { range: number; pitch: number } | null = null;
  const FREE_SKY_PIVOT_M = 1000; // pivot ahead of a free camera that sees no ground

  /** Taken around the ground point looked at, the frame `lookAtGround` applies them in: the camera's own
   *  heading / pitch differ from those by the earth's curvature, which shows at a far zoom. */
  function rememberFreeAngles(f = getCamFocus()) {
    if (!f) return;
    const { heading, pitch } = poseAroundPivot(Cesium.Cartesian3.fromDegrees(f.lon, f.lat, f.height));
    cam3dSnapshot = { heading, pitch };
  }

  /** 3D → 2D: the ground point the linked free camera looks at and the whole 2D zoom that fits its range; null
   *  when it looks at the sky or is not linked (the 2D map keeps its own view). Changes nothing. */
  export function exitPlan(): { lat: number; lon: number; zoom: number } | null {
    if (!viewer || viewer.isDestroyed() || cameraMode !== 'free' || !linkedTo2d()) return null;
    const f = getCamFocus();
    return f ? { lat: f.lat, lon: f.lon, zoom: zoomFittingRange(f.lat, f.range) } : null;
  }

  function zoomFittingRange(lat: number, range: number): number {
    const z = Math.round(zoomForRange(lat, range, viewer?.canvas.clientHeight || 600, restingFovy()));
    return Number.isFinite(z) ? Math.max(0, Math.min(24, z)) : get(settings).map.zoom ?? 14;
  }

  /** The vertical field of view outside FPV, whose lens goes back to 60° when 3D is left (restoreFov). */
  function restingFovy(): number {
    if (cameraMode !== 'fpv') return cameraFovy();
    const aspect = (viewer?.camera.frustum as Cesium.PerspectiveFrustum | undefined)?.aspectRatio;
    if (!aspect || !isFinite(aspect)) return cameraFovy();
    const fov = Cesium.Math.toRadians(60);
    return aspect <= 1 ? fov : 2 * Math.atan(Math.tan(fov / 2) / aspect);
  }

  /** Cap (or un-cap) the 3D render frame rate per the low-power setting + battery state. With
   *  requestRenderMode the view is idle-cheap already; this bounds the rate during animation/interaction. */
  function applyFrameRateCap() {
    if (!viewer) return;
    let cap = BASE_FPS;
    if (lowPower3DSetting === 'on') cap = LOW_POWER_FPS;
    else if (lowPower3DSetting === 'auto') cap = onBattery ? LOW_POWER_FPS : BASE_FPS;
    viewer.targetFrameRate = cap;
    viewer.scene.requestRender();
  }

  /** In auto mode, query the backend for the AC/battery state and re-apply the cap. No-op otherwise. */
  async function refreshBattery() {
    if (lowPower3DSetting !== 'auto') return;
    try {
      onBattery = await invoke<boolean>('system_on_battery');
    } catch {
      onBattery = false; // detection unavailable → treat as AC (no cap)
    }
    applyFrameRateCap();
  }

  /** For a token entered after the viewer was created (none at init = no world terrain): world terrain
   *  swaps in live, no restart. */
  export function applyIonToken(token: string) {
    const t = token.trim();
    if (!t || !viewer) return;
    if (t === Cesium.Ion.defaultAccessToken && worldTerrainRequested) return; // already loading or loaded with it
    Cesium.Ion.defaultAccessToken = t;
    try {
      viewer.scene.setTerrain(worldTerrain());
      viewer.scene.globe.depthTestAgainstTerrain = true;
      // What was drawn without terrain sits at ground 0.
      void waitForTerrain(viewer).then((tp) => { if (tp) { scheduleMissionRender(); updateSafehome3D(); updateGeozones3D(); updateFence3D(); updateObstacles3D(); } });
      viewer.scene.requestRender();
    } catch (e) {
      console.warn('[Map3D] applyIonToken: failed to enable world terrain', e);
    }
    // Buildings are an Ion asset too: a token arriving now unblocks an already-on `buildings3D`, which the
    // settings watcher would never re-fire for. No-op when the setting is off.
    void applyBuildings();
  }

  /** Ground point the camera looks at (screen centre; `height` above the ellipsoid) and its distance. */
  export function getCamFocus(): { lat: number; lon: number; height: number; range: number; heading: number; pitch: number } | null {
    if (!viewer) return null;
    const scene = viewer.scene, canvas = viewer.canvas;
    const screenCentre = new Cesium.Cartesian2(canvas.clientWidth / 2, canvas.clientHeight / 2);
    let ground: Cesium.Cartesian3 | undefined;
    const ray = viewer.camera.getPickRay(screenCentre);
    if (ray) ground = scene.globe.pick(ray, scene);
    if (!ground) ground = viewer.camera.pickEllipsoid(screenCentre) ?? undefined;
    if (!ground) return null;
    const carto = Cesium.Cartographic.fromCartesian(ground);
    return {
      lat: Cesium.Math.toDegrees(carto.latitude),
      lon: Cesium.Math.toDegrees(carto.longitude),
      height: carto.height,
      range: Cesium.Cartesian3.distance(viewer.camera.positionWC, ground),
      heading: viewer.camera.heading,
      pitch: viewer.camera.pitch,
    };
  }

  /** Geographic point directly under the camera (nadir) — used as the radar query centre when the view
   *  hits no ground (looking at the horizon/sky). Always defined while the viewer is alive. */
  export function getCamSubpoint(): { lat: number; lon: number } | null {
    if (!viewer) return null;
    const c = viewer.camera.positionCartographic;
    return { lat: Cesium.Math.toDegrees(c.latitude), lon: Cesium.Math.toDegrees(c.longitude) };
  }

  /** Ground-projected camera geometry for the free-look ADS-B query (see +page `radarQueryView`):
   *  the nadir subpoint, the screen-centre ground hit (`null` when looking above the horizon), and
   *  the camera heading (deg). All over-ground — the query is a circle on the surface. */
  export function getCamGeo(): { sub: { lat: number; lon: number }; focus: { lat: number; lon: number } | null; headingDeg: number } | null {
    if (!viewer) return null;
    const c = viewer.camera.positionCartographic;
    const f = getCamFocus();
    return {
      sub: { lat: Cesium.Math.toDegrees(c.latitude), lon: Cesium.Math.toDegrees(c.longitude) },
      focus: f ? { lat: f.lat, lon: f.lon } : null,
      headingDeg: Cesium.Math.toDegrees(viewer.camera.heading),
    };
  }

  /** settings.detail3D: half the pixel density on low, native otherwise (Cesium's default is CSS pixels). */
  function applyRenderResolution() {
    if (!viewer) return;
    viewer.resolutionScale = detail3DSetting === 'low' ? 0.5 : 1;
    viewer.scene.requestRender();
  }

  /** Cesium 24's `PerspectiveFrustum.clone()` drops xOffset/yOffset, and the scene renders through
   *  a clone of the camera frustum — the inset reached culling but not the picture (screen-centred
   *  cams, black wedges at the left edge). Once per process. */
  function patchFrustumCloneForOffsets() {
    const proto = Cesium.PerspectiveFrustum.prototype as unknown as {
      clone: (result?: Cesium.PerspectiveFrustum) => Cesium.PerspectiveFrustum;
      __kiteOffsetClone?: boolean;
    };
    if (proto.__kiteOffsetClone) return;
    const orig = proto.clone;
    proto.clone = function (this: Cesium.PerspectiveFrustum, result?: Cesium.PerspectiveFrustum) {
      const r = orig.call(this, result);
      r.xOffset = this.xOffset;
      r.yOffset = this.yOffset;
      return r;
    };
    proto.__kiteOffsetClone = true;
  }

  /** Shift the projection so the camera axis lands in the middle of the uncovered area (the screen minus
   *  `centerInsetRight`): a frustum `xOffset` of `right · inset / W` moves the WINDOW, not the camera.
   *  Cesium's projection and culling honour it, its screen→ray helpers (getPickRay) do NOT. */
  function applyCenterInset() {
    if (!viewer) return;
    const f = viewer.camera.frustum;
    if (!(f instanceof Cesium.PerspectiveFrustum)) return;
    const w = viewer.canvas.clientWidth;
    const h = viewer.canvas.clientHeight;
    if (!w || !h || (centerInsetRight <= 0 && centerInsetBottom <= 0)) {
      if (f.xOffset !== 0) f.xOffset = 0;
      if (f.yOffset !== 0) f.yOffset = 0;
      return;
    }
    const aspect = f.aspectRatio;
    if (aspect === undefined) return; // not configured yet (very first frame)
    let fovy: number | undefined;
    try { fovy = f.fovy; } catch { return; }
    if (fovy === undefined || !isFinite(fovy) || fovy <= 0) return;
    const top = f.near * Math.tan(fovy / 2);
    const right = aspect * top;
    f.xOffset = (right * centerInsetRight) / w;
    // The bottom inset is the mirror image: the window moves DOWN, the scene slides up by half.
    f.yOffset = -(top * centerInsetBottom) / h;
  }
  $effect(() => {
    void centerInsetRight;
    void centerInsetBottom;
    viewer?.scene.requestRender(); // a changed inset must re-project even while nothing else moves
  });

  /** True when the 3D camera is in free-look (not locked to the UAV in follow/orbit/fpv). */
  export function isFreeLook(): boolean {
    return cameraMode === 'free';
  }

  // `active` pauses rendering while hidden and remembers the mode's view; a seamless switch places the camera
  // itself.
  $effect(() => {
    const on = active; // tracked with `viewer` only: this effect reacts to the 2D/3D toggle
    const v = viewer;
    if (!v) return;
    // Everything below is imperative viewer state; keep it untracked so cycling the camera
    // mode (incl. exitFpv writing `cameraMode`) doesn't re-run or self-trigger this effect.
    untrack(() => {
      if (on) {
        exitSnapshotHeld = false;
        v.useDefaultRenderLoop = true;
        v.resize();
        resumeSmoothing();
        // The recenter held back while hidden: before the placement, whose sync window would swallow it. Inside a
        // switch it is dropped, and a locked camera keeps the aircraft anyway (a fly-to would fight its loop).
        const recenter = needsInitialRecenter && !!uavEntity;
        if (recenter) needsInitialRecenter = false;
        if (!xfEnter) {
          if (recenter && isFreeLook()) recenter3D();
          placeCameraForMode();
        }
        v.scene.requestRender();
        updateObstacles3D();
        updateAirspaces3D();
        updateAirports3D();
        updateGeozones3D();
        updateGeozoneViolations3D();
        updateFence3D();
        updateRally3D();
      } else {
        closeGuided3d(); // a Fly-Here form must not wait, unseen, for the next 3D session
        // A mode travel ends here; its pose mid-way is no mode's view.
        const travelling = modeTravel !== null;
        if (travelling) cutTransition();
        // Leaving 3D while in FPV: undo FPV's viewer changes (camera inputs, model/track, wheel handler)
        // so nothing carries over and blocks the map — but keep cameraMode 'fpv' to re-enter next activate.
        if (cameraMode === 'fpv') restoreFromFpv();
        // Flights only advance while the view renders: finish one now, or it lands over the 2D sync later.
        v.camera.completeFlight();
        // Remember the mode's own view (the free angles only while it looks at the ground). A seamless switch
        // took it before its swing to top-down.
        if (!exitSnapshotHeld && !travelling) {
          if (cameraMode === 'free') rememberFreeAngles();
          saveModeView();
        }
        exitSnapshotHeld = false;
        v.useDefaultRenderLoop = false;
      }
    });
  });

  // ── Seamless 2D ⇄ 3D switch ── camera, flattened terrain and drawn heights (mapSwitchHeights); +page owns the layers.
  let xfGen = 0; // bumped by every switch and cut; a stale animation frame or wait ends on it
  let xfRaf = 0;
  let xfAnimSettle: ((ok: boolean) => void) | null = null; // a cut cancels the frame: this ends the waiting promise
  let xfFrames = 0; // frames rendered since the hidden pre-roll camera was placed
  let xfPreroll = { ms: 0, loaded: false }; // how the last pre-roll ended, for the debug line
  // Set while a switch or a mode travel owns the camera: the lock loops, the fleet fit and the late ground
  // correction keep their hands off, and the FPV HUD waits.
  let camXfade = $state(false);
  let xfEnter: { lat: number; lon: number; ground: number; sampled: boolean; range: number; heading: number; tilting: boolean } | null = null;
  // `height` = the flattened plane; `fromUav`: the swing starts around the aircraft, which flies on meanwhile
  // (`fromFpv`: from the eye, with the model hidden near it).
  let xfExit: { lat: number; lon: number; height: number; heading: number; pitch: number; roll: number; range: number; linked: boolean; fromUav: boolean; fromFpv: boolean } | null = null;
  // The exit took the mode's view before its swing; the deactivation must not take the top-down one.
  let exitSnapshotHeld = false;
  let xfTerrainSaved: { exag: number; rel: number } | null = null; // the scene's own values, restored exactly
  const XF_MIN_PREROLL_FRAMES = 2; // `tilesLoaded` still describes the old view on the first frame
  const xfEnu = new Cesium.Matrix4();

  /** Terrain flattened onto `height` at the pivot (exaggeration relative to it), so the pivot stays put while it
   *  grows; drawn heights sink onto the same plane. */
  function flattenTerrainAt(lat: number, lon: number, height: number) {
    const s = viewer!.scene;
    if (!xfTerrainSaved) xfTerrainSaved = { exag: s.verticalExaggeration, rel: s.verticalExaggerationRelativeHeight };
    s.verticalExaggerationRelativeHeight = height;
    beginHeightSquash(s, Cesium.Cartesian3.fromDegrees(lon, lat, height));
  }
  /** Every change away from exaggeration 1 rebuilds the vertex buffers of all loaded tiles once (Cesium). */
  function setTerrainGrowth(k: number) {
    if (viewer && xfTerrainSaved) viewer.scene.verticalExaggeration = xfTerrainSaved.exag * k;
    setHeightSquash(k);
  }
  function restoreTerrain() {
    endHeightSquash();
    if (!xfTerrainSaved) return;
    if (viewer && !viewer.isDestroyed()) {
      viewer.scene.verticalExaggeration = xfTerrainSaved.exag;
      viewer.scene.verticalExaggerationRelativeHeight = xfTerrainSaved.rel;
      viewer.scene.requestRender();
    }
    xfTerrainSaved = null;
  }

  /** Camera `range` from `pivot`, heading/pitch in the pivot's east-north-up frame as `lookAt` takes them,
   *  except that the heading survives a straight-down pitch (lookAt turns that one north). */
  function placeAroundPivot(pivot: Cesium.Cartesian3, heading: number, pitch: number, range: number, roll = 0) {
    const cam = viewer!.camera;
    Cesium.Transforms.eastNorthUpToFixedFrame(pivot, undefined, xfEnu);
    const { dir, up } = orbitAxes(heading, pitch);
    const dirW = Cesium.Cartesian3.normalize(Cesium.Matrix4.multiplyByPointAsVector(xfEnu, new Cesium.Cartesian3(...dir), new Cesium.Cartesian3()), new Cesium.Cartesian3());
    let upW = Cesium.Cartesian3.normalize(Cesium.Matrix4.multiplyByPointAsVector(xfEnu, new Cesium.Cartesian3(...up), new Cesium.Cartesian3()), new Cesium.Cartesian3());
    if (roll) {
      const side = Cesium.Cartesian3.cross(dirW, upW, new Cesium.Cartesian3());
      upW = Cesium.Cartesian3.add(Cesium.Cartesian3.multiplyByScalar(upW, Math.cos(roll), upW), Cesium.Cartesian3.multiplyByScalar(side, Math.sin(roll), side), new Cesium.Cartesian3());
    }
    const dest = Cesium.Cartesian3.subtract(pivot, Cesium.Cartesian3.multiplyByScalar(dirW, range, new Cesium.Cartesian3()), new Cesium.Cartesian3());
    cam.lookAtTransform(Cesium.Matrix4.IDENTITY);
    cam.setView({ destination: dest, orientation: { direction: dirW, up: upW } });
  }

  /** A view direction and screen-up (world) as heading / pitch / roll in the east-north-up frame of `pivot`. */
  function anglesAt(pivot: Cesium.Cartesian3, dirW: Cesium.Cartesian3, upW: Cesium.Cartesian3): { heading: number; pitch: number; roll: number } {
    Cesium.Transforms.eastNorthUpToFixedFrame(pivot, undefined, xfEnu);
    const toEnu = Cesium.Matrix4.inverseTransformation(xfEnu, new Cesium.Matrix4());
    const d = Cesium.Matrix4.multiplyByPointAsVector(toEnu, dirW, new Cesium.Cartesian3());
    const u = Cesium.Matrix4.multiplyByPointAsVector(toEnu, upW, new Cesium.Cartesian3());
    const { heading, pitch } = orbitAngles([d.x, d.y, d.z], [u.x, u.y, u.z]);
    const level = new Cesium.Cartesian3(...orbitAxes(heading, pitch).up);
    const turn = Cesium.Cartesian3.dot(Cesium.Cartesian3.cross(level, u, new Cesium.Cartesian3()), d);
    return { heading, pitch, roll: Math.atan2(turn, Cesium.Cartesian3.dot(level, u)) };
  }

  /** The current camera as heading / pitch / roll / range around `pivot` (the inverse of placeAroundPivot). */
  function poseAroundPivot(pivot: Cesium.Cartesian3): { heading: number; pitch: number; roll: number; range: number } {
    const cam = viewer!.camera;
    return { ...anglesAt(pivot, cam.directionWC, cam.upWC), range: Cesium.Cartesian3.distance(cam.positionWC, pivot) };
  }

  const TRAVEL_HOP = 0.5; // peak lift of a long travel, per metre of way beyond the ranges at both ends

  /** One frame of a travel between two poses: pivot, angles and log range blended by `k`. A way longer than the
   *  ranges at both ends lifts the camera on a hop, or it would skim the flattened ground. Returns the range used. */
  function placeBetween(a: PivotPose, b: PivotPose, k: number): number {
    const ca = Cesium.Cartographic.fromCartesian(a.pivot), cb = Cesium.Cartographic.fromCartesian(b.pivot);
    const pivot = Cesium.Cartesian3.fromRadians(lerpAngleRad(ca.longitude, cb.longitude, k), lerp(ca.latitude, cb.latitude, k), lerp(ca.height, cb.height, k));
    const range = Math.exp(lerp(Math.log(Math.max(0.01, a.range)), Math.log(Math.max(0.01, b.range)), k));
    const hop = Math.max(0, Cesium.Cartesian3.distance(a.pivot, b.pivot) - Math.max(a.range, b.range)) * TRAVEL_HOP * Math.sin(Math.PI * k);
    const r = Math.hypot(range, hop);
    placeAroundPivot(pivot, lerpAngleRad(a.heading, b.heading, k), lerp(a.pitch, b.pitch, k), r, lerpAngleRad(a.roll, b.roll, k));
    return r;
  }

  /** Resolves once a frame after this call was drawn (true), or false when the switch was cut meanwhile. */
  function xfAfterNextRender(gen: number): Promise<boolean> {
    const v = viewer!;
    return new Promise((resolve) => {
      let done = false;
      const finish = () => {
        if (done) return;
        done = true; off(); clearTimeout(timer);
        resolve(gen === xfGen);
      };
      const off = v.scene.postRender.addEventListener(finish);
      const timer = setTimeout(finish, 200); // a stopped render loop draws nothing
      v.scene.requestRender();
    });
  }

  /** `step(eased k)` once per frame over `ms`, each frame rendered (requestRenderMode draws nothing on its own). */
  function xfAnimate(gen: number, ms: number, step: (k: number) => void): Promise<boolean> {
    return new Promise((settle) => {
      const resolve = (ok: boolean) => { if (xfAnimSettle === resolve) xfAnimSettle = null; settle(ok); };
      xfAnimSettle = resolve;
      // The clock starts with the first frame: work queued before it (the activation builds) must not eat
      // the start of the move.
      let t0 = 0;
      const frame = () => {
        xfRaf = 0;
        if (gen !== xfGen || !viewer || viewer.isDestroyed()) { resolve(false); return; }
        const now = performance.now();
        if (!t0) t0 = now;
        const t = Math.min(1, (now - t0) / ms);
        step(easeInOutCubic(t));
        viewer.scene.requestRender();
        if (t < 1) xfRaf = requestAnimationFrame(frame);
        else void xfAfterNextRender(gen).then(resolve);
      };
      xfRaf = requestAnimationFrame(frame);
    });
  }

  /** Hidden pre-roll: renders until the globe has its tiles for the view and the ground height arrived,
   *  at most MAP_SWITCH_PREROLL_MAX_MS. False when the switch was cut. */
  function xfWaitForGlobe(gen: number): Promise<boolean> {
    const v = viewer!;
    return new Promise((resolve) => {
      let done = false;
      let kick = 0;
      const t0 = performance.now();
      const finish = (loaded = false) => {
        if (done) return;
        done = true; off(); clearTimeout(timer); cancelAnimationFrame(kick);
        xfPreroll = { ms: Math.round(performance.now() - t0), loaded };
        resolve(gen === xfGen && !v.isDestroyed());
      };
      const off = v.scene.postRender.addEventListener(() => {
        xfFrames++;
        if (gen !== xfGen) finish();
        else if (xfFrames >= XF_MIN_PREROLL_FRAMES && v.scene.globe.tilesLoaded && xfEnter?.sampled) finish(true);
      });
      const pump = () => {
        if (done) return;
        if (gen !== xfGen || v.isDestroyed()) { finish(); return; }
        v.scene.requestRender();
        kick = requestAnimationFrame(pump);
      };
      const timer = setTimeout(() => finish(), MAP_SWITCH_PREROLL_MAX_MS);
      pump();
    });
  }

  /** The viewer exists, so a switch can be animated (else +page takes the instant path). */
  export function canSeamlessSwitch(): boolean {
    return !!viewer && !viewer.isDestroyed();
  }

  /** 2D → 3D, while 3D is still hidden: straight down over `view` at its scale, terrain flat, globe loading. */
  export async function prepareEnter(view: MapView2d): Promise<boolean> {
    const v = viewer;
    if (!v || v.isDestroyed()) return false;
    cutTransition();
    const gen = ++xfGen;
    v.camera.completeFlight();
    stopEntityTracking();
    camXfade = true;
    // The mode is placed anew at the end: an earlier session's lock state must not be saved as its view meanwhile.
    chaseLerpActive = false; orbitLerpActive = false; chaseInited = false; orbitInited = false;
    // The aircraft where it is now, not where 3D was left (camXfade keeps the camera out of it).
    if (smEntity && pHas && aTo) {
      pFromLat = pToLat; pFromLon = pToLon; pFromAlt = pToAlt;
      aFrom = aTo; aFromHead = aToHead;
      applySmoothed(cart(pToLat, pToLon, pToAlt), aTo, pToLat, pToLon, pToAlt, aToHead);
    }
    v.useDefaultRenderLoop = true;
    v.resize();
    const loaded = v.scene.globe.getHeight(Cesium.Cartographic.fromDegrees(view.lon, view.lat));
    const e = {
      lat: view.lat, lon: view.lon, ground: loaded !== undefined && Number.isFinite(loaded) ? loaded : 0, sampled: false,
      range: rangeFor2dZoom(view.lat, view.zoom), heading: Cesium.Math.toRadians(view.bearingDeg), tilting: false,
    };
    xfEnter = e;
    const place = () => {
      flattenTerrainAt(e.lat, e.lon, e.ground);
      setTerrainGrowth(0);
      placeAroundPivot(Cesium.Cartesian3.fromDegrees(e.lon, e.lat, e.ground), e.heading, -Math.PI / 2, e.range);
      xfFrames = 0;
      v.scene.requestRender();
    };
    place();
    recenterSuppressUntil = performance.now() + MAP_SWITCH_PREROLL_MAX_MS + MAP_SWITCH_TILT_MS + 1500;
    // Plane and camera move together, so a late height changes nothing on screen until the tilt starts.
    void groundHeightAt(e.lat, e.lon).then((g) => {
      if (gen !== xfGen || xfEnter !== e || e.tilting) return;
      e.ground = g; e.sampled = true;
      place();
    });
    return xfWaitForGlobe(gen);
  }

  /** 2D → 3D once the top-down 3D layer shows: the linked free camera tilts into its own heading/pitch around the 2D
   *  centre while terrain and drawn heights grow; a mode with a view of its own travels there; the fleet fit cuts. */
  export async function runEnter(): Promise<void> {
    const e = xfEnter, v = viewer;
    if (!e || !v || v.isDestroyed()) return;
    const gen = xfGen;
    e.tilting = true;
    const target = enterTarget();
    if (target) { await travelInto(e, gen, target); return; }
    const free = cameraMode === 'free' || (cameraMode !== 'fpv' && !pHas);
    // A locked camera is placed on the real aircraft at once, so the drawn heights take their real values with it.
    if (!free) { camXfade = false; endHeightSquash(); placeCameraForMode(); }
    const pivot = Cesium.Cartesian3.fromDegrees(e.lon, e.lat, e.ground);
    const to = freeLookAngles();
    const done = await xfAnimate(gen, MAP_SWITCH_TILT_MS, (k) => {
      setTerrainGrowth(k);
      if (free) placeAroundPivot(pivot, lerpAngleRad(e.heading, to.heading, k), lerp(-Math.PI / 2, to.pitch, k), e.range);
    });
    if (!done) return;
    xfGen++;
    restoreTerrain();
    camXfade = false;
    xfEnter = null;
    // Without the sampled ground the pivot sat at the loaded height or 0: the usual placement corrects it.
    if (free && !e.sampled) lookAtGround(e.lat, e.lon, new Cesium.HeadingPitchRange(to.heading, to.pitch, e.range));
    recenterSuppressUntil = performance.now() + 1500;
    v.scene.requestRender();
    log3d('debug', `seamless switch to 3D: zoom-matched range ${Math.round(e.range)} m, ${free ? 'free tilt' : cameraMode}, ground ${e.sampled ? 'sampled' : 'not sampled'}, pre-roll ${xfPreroll.loaded ? 'ended on loaded tiles' : 'hit the limit'} after ${xfPreroll.ms} ms`);
  }

  /** What a switch to 3D travels to, read per frame (the aircraft flies on): a locked mode's pose around the
   *  aircraft, or the free camera's own view when the 2D map is not free. Null = the tilt in place or the cut. */
  function enterTarget(): (() => PivotPose | null) | null {
    if (cameraMode === 'orbit' || cameraMode === 'follow' || cameraMode === 'fpv') return pHas ? lockedPose : null;
    const f = freeView;
    return cameraMode === 'free' && f && !linkedTo2d() ? () => f : null;
  }

  // Inside this range of the FPV eye the travel is in the model: it goes now, not with the lens at the end.
  const FPV_TRAVEL_HIDE_M = 4;

  /** Travel from the top-down start into the target pose; the drawn heights grow with the terrain and the target
   *  is taken where it is drawn, so the aircraft stays put on screen. At the end the mode places its camera on the
   *  very same pose and its own loop carries on from there. */
  async function travelInto(e: NonNullable<typeof xfEnter>, gen: number, target: () => PivotPose | null) {
    const v = viewer!;
    const from: PivotPose = { pivot: Cesium.Cartesian3.fromDegrees(e.lon, e.lat, e.ground), heading: e.heading, pitch: -Math.PI / 2, range: e.range, roll: 0 };
    const fpv = cameraMode === 'fpv';
    const lens0 = Cesium.Math.toRadians(60), lens1 = Cesium.Math.toRadians(fpvFov);
    let last: PivotPose | null = null;
    const done = await xfAnimate(gen, MAP_SWITCH_TILT_MS, (k) => {
      setTerrainGrowth(k);
      const t = target() ?? last;
      if (!t) return;
      last = t;
      const r = placeBetween(from, { ...t, pivot: squashedPoint(t.pivot) }, k);
      if (fpv) setLens(lerp(lens0, lens1, k));
      if (fpv && r < FPV_TRAVEL_HIDE_M) setModelHiddenForFpv(true);
    });
    if (!done) return;
    xfGen++;
    restoreTerrain();
    camXfade = false;
    xfEnter = null;
    placeCameraForMode();
    recenterSuppressUntil = performance.now() + 1500;
    v.scene.requestRender();
  }

  /** 3D → 2D, step 1: the integer 2D zoom that fits the camera's range at the point it looks at (the aircraft for a
   *  locked mode), and whether the 2D map takes that view (linked); null (looking at the sky) for the instant switch. */
  export function prepareExit(): { lat: number; lon: number; zoom: number; linked: boolean } | null {
    const v = viewer;
    if (!v || v.isDestroyed() || !active) return null;
    cutTransition();
    v.camera.completeFlight();
    stopEntityTracking();
    const fromUav = pHas && (cameraMode === 'orbit' || cameraMode === 'follow' || cameraMode === 'fpv');
    const fromFpv = fromUav && cameraMode === 'fpv';
    saveModeView();
    if (cameraMode === 'fpv') restoreFromFpv(); // its lens would change the scale during the swing
    // The swing starts in the cockpit; restoreFromFpv showed the model around the camera.
    if (fromFpv) setModelHiddenForFpv(true);
    v.camera.lookAtTransform(Cesium.Matrix4.IDENTITY);
    const f = getCamFocus();
    const linked = cameraMode === 'free' && linkedTo2d();
    let x: NonNullable<typeof xfExit>;
    if (fromUav) {
      const lat = lastFollowLat, lon = lastFollowLon;
      const pose = poseAroundPivot(cart(lat, lon, Math.max(lastFollowAlt, 1)));
      // The plane lies on the ground under the aircraft; the aircraft sinks onto it during the swing.
      const ground = v.scene.globe.getHeight(Cesium.Cartographic.fromDegrees(lon, lat));
      x = { lat, lon, height: ground ?? f?.height ?? 0, ...pose, linked, fromUav, fromFpv };
    } else if (f) {
      const pose = poseAroundPivot(Cesium.Cartesian3.fromDegrees(f.lon, f.lat, f.height));
      if (cameraMode === 'free') cam3dSnapshot = { heading: pose.heading, pitch: pose.pitch };
      x = { lat: f.lat, lon: f.lon, height: f.height, ...pose, linked, fromUav, fromFpv };
    } else return null;
    xfGen++;
    camXfade = true;
    chaseLerpActive = false; orbitLerpActive = false;
    exitSnapshotHeld = true;
    xfExit = x;
    return { lat: x.lat, lon: x.lon, zoom: zoomFittingRange(x.lat, x.range), linked };
  }

  /** 3D → 2D, step 2: swing to straight down over the view the 2D map now shows while the terrain sinks flat. */
  export function runExit(view: MapView2d): Promise<boolean> {
    const x = xfExit, v = viewer;
    if (!x || !v || v.isDestroyed()) return Promise.resolve(false);
    flattenTerrainAt(x.lat, x.lon, x.height);
    if (!x.linked) return swingTo2d(x, view);
    const r0 = Math.log(Math.max(1, x.range)), r1 = Math.log(rangeFor2dZoom(view.lat, view.zoom));
    const toHeading = Cesium.Math.toRadians(view.bearingDeg);
    return xfAnimate(xfGen, MAP_SWITCH_TILT_MS, (k) => {
      setTerrainGrowth(1 - k);
      const pivot = Cesium.Cartesian3.fromDegrees(lerp(x.lon, view.lon, k), lerp(x.lat, view.lat, k), x.height);
      placeAroundPivot(pivot, lerpAngleRad(x.heading, toHeading, k), lerp(x.pitch, -Math.PI / 2, k), Math.exp(lerp(r0, r1, k)));
    });
  }

  /** The swing without the link: to straight down at the 2D map's own zoom over what it will show, the aircraft for
   *  a follow mode (north up, or its heading up). The aircraft is read per frame where it is drawn. */
  function swingTo2d(x: NonNullable<typeof xfExit>, view: MapView2d): Promise<boolean> {
    const follow = map2dMode === 'follow' || map2dMode === 'heading-follow';
    const headingUp = map2dMode === 'heading-follow';
    const start: PivotPose = { pivot: Cesium.Cartesian3.fromDegrees(x.lon, x.lat, x.height), heading: x.heading, pitch: x.pitch, range: x.range, roll: x.roll };
    const fixed = Cesium.Cartesian3.fromDegrees(view.lon, view.lat, x.height);
    let lastUav: Cesium.Cartesian3 | null = null; // kept if the aircraft goes during the swing
    return xfAnimate(xfGen, MAP_SWITCH_TILT_MS, (k) => {
      setTerrainGrowth(1 - k);
      const uav = pHas ? squashedPoint(cart(lastFollowLat, lastFollowLon, Math.max(lastFollowAlt, 1))) : lastUav;
      lastUav = uav;
      const eye = x.fromFpv ? lockedPose('fpv') : null;
      const a = eye ? { ...eye, pivot: squashedPoint(eye.pivot) } : x.fromUav && uav ? { ...start, pivot: uav } : start;
      const onUav = follow && uav !== null;
      const pivot = follow && uav ? uav : fixed;
      const c = Cesium.Cartographic.fromCartesian(pivot);
      const heading = onUav ? (headingUp ? Cesium.Math.toRadians(lastFollowHeading) : 0) : Cesium.Math.toRadians(view.bearingDeg);
      const r = placeBetween(a, { pivot, heading, pitch: -Math.PI / 2, range: rangeFor2dZoom(Cesium.Math.toDegrees(c.latitude), view.zoom), roll: 0 }, k);
      if (x.fromFpv) setModelHiddenForFpv(r < FPV_TRAVEL_HIDE_M);
    });
  }

  /** 3D → 2D, step 3, once 2D shows (3D hidden): the terrain gets its own exaggeration back. */
  export function finishExit() {
    if (!xfExit) return;
    xfGen++;
    restoreTerrain();
    camXfade = false;
    xfExit = null;
    log3d('debug', 'seamless switch to 2D');
  }

  /** Ends a running switch or mode travel at once: terrain restored, and a shown 3D view gets its camera for the mode. */
  export function cutTransition() {
    if (!xfEnter && !xfExit && !xfTerrainSaved && !camXfade) return;
    const entering = xfEnter !== null;
    const travelling = modeTravel !== null;
    xfGen++;
    if (xfRaf) { cancelAnimationFrame(xfRaf); xfRaf = 0; }
    xfAnimSettle?.(false);
    if (travelling) { endModeTravel(); settleLens(); }
    if (xfExit?.fromFpv) setModelHiddenForFpv(false); // placed FPV hides it again
    restoreTerrain();
    camXfade = false;
    xfEnter = null;
    xfExit = null;
    const v = viewer;
    if (!v || v.isDestroyed()) return;
    if (!active) { v.useDefaultRenderLoop = false; return; }
    if (travelling && cameraMode === 'free') restoreFreeView();
    else if (entering || cameraMode !== 'free') placeCameraForMode();
    v.scene.requestRender();
  }

  // ── Initialization ──

  onMount(async () => {
    let ionToken = '';
    let mapProviderId = 'osm';
    let cacheMaxMB = 200;
    const unsubSettings = settings.subscribe((s) => {
      ionToken = s.cesiumIonToken || '';
      mapProviderId = s.mapProvider || 'osm';
      cacheMaxMB = s.mapCacheMaxMB || 0;
      curtainEnabled = s.altitudeCurtain3D ?? false;
      lightingEnabled = s.realLighting3D ?? false;
      buildingsEnabled = s.buildings3D ?? false;
      replayTimeEnabled = s.logReplayTime ?? false;
      nightModeSetting = s.nightMode2D ?? 'off';
      hudSpeedUnit = s.interface?.speedUnit ?? 'kmh';
      hudAltUnit = s.interface?.altitudeUnit ?? 'm';
      lowPower3DSetting = s.lowPower3D ?? 'off';
      detail3DSetting = s.detail3D ?? DEFAULT_DETAIL_3D;
    });
    unsubSettings();

    // Not awaited: tiles are read and written without the cache's size count.
    void initTileCache(cacheMaxMB);

    if (ionToken) {
      Cesium.Ion.defaultAccessToken = ionToken;
    }

    // Hide the credit container in a real DOM element
    const creditDiv = document.createElement('div');
    creditDiv.style.display = 'none';
    cesiumContainer.appendChild(creditDiv);

    // Build the base imagery provider from the selected map provider (a custom map needs the
    // custom-map folder listed first, a catalog map the catalog, or it would resolve to the fallback).
    if (isCustomProviderId(mapProviderId)) await ensureCustomMapsLoaded();
    if (isCatalogProviderId(mapProviderId)) await ensureProviderCatalogLoaded();
    const baseProvider = getProviderById(mapProviderId);

    const viewerOptions: Cesium.Viewer.ConstructorOptions = {
      // Disable all default widgets for clean embedding
      animation: false,
      timeline: false,
      homeButton: false,
      sceneModePicker: false,
      baseLayerPicker: false,
      navigationHelpButton: false,
      geocoder: false,
      fullscreenButton: false,
      infoBox: false,
      selectionIndicator: false,
      creditContainer: creditDiv,

      // Base imagery from settings (same provider as 2D map)
      baseLayer: new Cesium.ImageryLayer(
        createCachedImageryProvider(baseProvider)
      ),

      // Terrain: use Cesium World Terrain if Ion token is available
      terrain: ionToken ? worldTerrain() : undefined,

      // Rendering
      requestRenderMode: true,
      maximumRenderTimeChange: 0.0,
      // No MSAA (its full-screen resolve costs ~3-4 fps on WebKitGTK + Intel iGPU); FXAA below does the AA. Must be
      // 1, NOT 0: 0 leaves a 0-sample framebuffer that breaks the translucent pass on some drivers (track line +
      // curtain vanish).
      msaaSamples: 1,
      useBrowserRecommendedResolution: false, // native density; applyRenderResolution scales it
      scene3DOnly: true,
      // Debug: the Performance tab can disable OIT (a per-frame full-screen pass) via a localStorage flag
      // to measure its cost. OIT is constructor-only, so the panel reloads to apply. The key is only ever
      // written by the (debug-gated) panel, so reading it unconditionally is safe.
      orderIndependentTranslucency:
        !(typeof localStorage !== 'undefined' && localStorage.getItem('kite_perf_oit') === 'off'),
    };

    // One fingerprint line per 3D entry: warn when something is off (reaches the diagnostics file at the
    // default level), debug when healthy.
    const caps = probe3dCapabilities();
    log3d(caps.healthy ? 'debug' : 'warn', `capabilities: ${caps.summary}`);

    // CesiumWidget paints construction errors only into its own DOM panel: capture the real error into the
    // diagnostics log, then stop cleanly — the rest of the app runs on without 3D.
    patchFrustumCloneForOffsets();
    try {
      viewer = new Cesium.Viewer(cesiumContainer, viewerOptions);
      applyRenderResolution();
    } catch (e) {
      const detail = e instanceof Error ? `${e.name}: ${e.message}\n${e.stack ?? ''}` : String(e);
      log3d('warn', `CesiumWidget construction failed — 3D unavailable: ${detail}`);
      return;
    }
    const v = viewer;
    // Ends the track and flies back to where the camera was before it.
    const releaseTrackAndReturn = () => {
      const pose = trackReturnPose;
      trackReturning = pose != null;
      stopEntityTracking();
      if (!pose) return;
      const done = () => { trackReturning = false; trackReturnPose = null; };
      v.camera.flyTo({
        destination: pose.position,
        orientation: { heading: pose.heading, pitch: pose.pitch, roll: pose.roll },
        duration: 1.0,
        complete: done,
        cancel: done,
      });
    };
    // The Viewer's double click (track an entity, zoom to a volume) only in free look: every other
    // camera mode drives the camera itself.
    const viewerDblClick = v.screenSpaceEventHandler.getInputAction(Cesium.ScreenSpaceEventType.LEFT_DOUBLE_CLICK) as
      Cesium.ScreenSpaceEventHandler.PositionedEventCallback | undefined;
    v.screenSpaceEventHandler.setInputAction((e: Cesium.ScreenSpaceEventHandler.PositionedEvent) => {
      clearTimeout(trackReleaseTimer);
      if (cameraMode !== 'free' || camXfade) return;
      const cam = v.camera;
      const onEntity = v.scene.pick(e.position)?.id instanceof Cesium.Entity;
      // Off any entity the Viewer would drop a track in place: leave it the same way a click does.
      if (v.trackedEntity && !onEntity) { releaseTrackAndReturn(); return; }
      // A track taken over from another one, or during the flight back from it, returns to the first pose.
      const pose = trackReturnPose
        ?? (v.trackedEntity ? null : { position: cam.positionWC.clone(), heading: cam.heading, pitch: cam.pitch, roll: cam.roll });
      // Only an entity takes the camera over; a double click on empty ground must not stop a running flight.
      if (onEntity) cam.cancelFlight();
      viewerDblClick?.(e);
      if (!trackReturning) trackReturnPose = v.trackedEntity ? pose : null;
      // Each of the two clicks toggled the contact's selection: a tracked contact ends up selected.
      const contact = v.trackedEntity && radar3dEntityIds.get(v.trackedEntity);
      if (contact) radarSelection.set(contact);
    }, Cesium.ScreenSpaceEventType.LEFT_DOUBLE_CLICK);
    // However a track ends (also by Cesium, when the entity is removed), its pose only outlives it for the flight back.
    v.trackedEntityChanged.addEventListener((e?: Cesium.Entity) => {
      if (!e && !trackReturning) trackReturnPose = null;
    });
    const viewerClick = v.screenSpaceEventHandler.getInputAction(Cesium.ScreenSpaceEventType.LEFT_CLICK) as
      Cesium.ScreenSpaceEventHandler.PositionedEventCallback | undefined;
    v.screenSpaceEventHandler.setInputAction((e: Cesium.ScreenSpaceEventHandler.PositionedEvent) => {
      viewerClick?.(e);
      const tracked = v.trackedEntity;
      if (!tracked || v.scene.pick(e.position)?.id === tracked) return;
      // Not at once: the camera must stand still until a double click on the next entity has picked it.
      clearTimeout(trackReleaseTimer);
      trackReleaseTimer = setTimeout(() => { if (v.trackedEntity === tracked) releaseTrackAndReturn(); }, TRACK_RELEASE_DELAY_MS);
    }, Cesium.ScreenSpaceEventType.LEFT_CLICK);

    // Wake the parked craft-smoothing loop when the craft may have scrolled back into view — see the
    // off-screen gate at the smoothing state. Dies with the viewer, no explicit removal needed.
    viewer.scene.preRender.addEventListener(wakeSmoothingIfVisible);
    // Off-centre projection for a covered right edge (phone widget column) — per frame, because the
    // offset depends on the live fov / aspect / near (FPV lens, resize). No-op at inset 0.
    viewer.scene.preRender.addEventListener(applyCenterInset);

    // Add overlay layers for hybrid providers (also cached)
    if (baseProvider.overlays) {
      for (const ol of baseProvider.overlays) {
        const olProvider = createCachedImageryProvider({
          id: '',
          label: '',
          url: ol.url,
          attribution: ol.attribution || '',
          maxZoom: ol.maxZoom,
          cesiumMaxZoom: ol.cesiumMaxZoom,
        });
        viewer.imageryLayers.addImageryProvider(olProvider);
      }
    }

    // Enable depth testing against terrain when terrain is loaded
    if (ionToken) {
      viewer.scene.globe.depthTestAgainstTerrain = true;
    }

    // OSM buildings, if the user asked for them and we have an Ion token to fetch them with.
    void applyBuildings();

    // ── Performance: limit view distance ──
    // Fog hides distant terrain gradually; far clip plane caps geometry.
    viewer.scene.fog.enabled = true;
    viewer.scene.fog.density = 2.5e-4;       // default 2e-4, slightly denser
    viewer.scene.fog.minimumBrightness = 0.1;
    // Tiles kept after they leave the view. A low, flat look holds ~550 on its own and a full turn ~1800:
    // below that every look back reloads terrain and imagery. About 0.6 MB of GPU memory per tile, hence
    // the smaller pool on mobile.
    viewer.scene.globe.tileCacheSize = isMobile ? 500 : 2000;
    // FXAA instead of MSAA (see msaaSamples: 0) — much cheaper anti-aliasing for the same look.
    viewer.scene.postProcessStages.fxaa.enabled = true;

    // ── Camera input model ── Cesium's TILT=middle / ZOOM=right is awkward without a middle button:
    // LEFT=rotate, RIGHT-drag=tilt, WHEEL/PINCH=zoom (middle + Ctrl+Left kept). Set once; follow/fpv only
    // toggle the enable* flags.
    const ssc = viewer.scene.screenSpaceCameraController;
    ssc.rotateEventTypes = [Cesium.CameraEventType.LEFT_DRAG];
    ssc.tiltEventTypes = [
      Cesium.CameraEventType.RIGHT_DRAG,
      Cesium.CameraEventType.MIDDLE_DRAG,
      Cesium.CameraEventType.PINCH,
      { eventType: Cesium.CameraEventType.LEFT_DRAG, modifier: Cesium.KeyboardEventModifier.CTRL },
    ];
    ssc.zoomEventTypes = [Cesium.CameraEventType.WHEEL, Cesium.CameraEventType.PINCH];
    // Cap zoom-out so the camera can't drift into the full-globe / "space" regime, where Cesium's control
    // behaviour changes and widgets can cover the globe. ~8000 km stays near-surface yet still wide.
    ssc.maximumZoomDistance = 8_000_000;

    // Lighting — real sun shading on the globe (opt-in). The sky Sun/Moon billboards
    // always render; this only toggles the day/night terminator on the terrain.
    // (Night Mode ON forces this off for a flat ground — handled in updateNightDim3D.)
    viewer.scene.globe.enableLighting = lightingEnabled && nightModeSetting !== 'on';

    // Dev / --debug: expose the live scene to the Debug Panel's Performance tab for live tuning + fps.
    // Gated by the runtime debug flag (dev builds, or a release started with --debug). Subscribe (not a
    // one-shot check) so it still attaches if the flag resolves after the 3D view has mounted.
    unsubPerf3d = isDebugMode.subscribe((on) => {
      if (on && viewer) attachPerf3d(viewer);
      else detachPerf3d();
    });

    // Initial camera: frame the SAME spot the 2D map currently shows (center + zoom),
    // positioned immediately — no fly-to sweep. Mirrors every later 2D→3D switch.
    setCameraFromMapView();

    // Seed the sky clock (wall-clock now, or per the time-source priority).
    applyClockTime();
    // Seed night dimming + keep it fresh as the real system time drifts (auto mode).
    ensureUserLocation(); // OS geolocation for Night-Mode auto (resolves async)
    unsubUserGeo = userGeoLocation.subscribe(() => updateNightDim3D()); // recompute once it resolves
    updateNightDim3D();
    nightTimer3D = setInterval(updateNightDim3D, 60_000);
    viewer.camera.moveEnd.addEventListener(updateNightDim3D); // location may cross the terminator
    // Report the camera focus over the globe so the radar online-query centre can follow the 3D view.
    viewer.camera.moveEnd.addEventListener(() => {
      if (!active) return;
      const f = getCamFocus();
      if (f) onCamFocus?.(f.lat, f.lon);
    });
    // The orbit loop sleeps while the aircraft stands: a drag or zoom then shows up here.
    viewer.camera.moveEnd.addEventListener(() => {
      if (active && cameraMode === 'orbit' && orbitAirspaceHeld) dropOrbitViewIfMoved(orbitViewAt(orbitCenter));
    });
    // The aero range windows follow the camera: re-cull (debounced) once their centre moves.
    viewer.camera.moveEnd.addEventListener(() => {
      if (!active || !airspaceEnabled || (!obstacleD3 && !airspaceD3 && !airportD3 && !rcD3)) return;
      if (obstacleMoveTimer) clearTimeout(obstacleMoveTimer);
      obstacleMoveTimer = setTimeout(() => {
        const f = aeroCullCentre();
        if (!f) return;
        const moved = aeroRefGround
          ? haversineDistance(aeroRefGround.lat, aeroRefGround.lon, f.lat, f.lon)
          : Infinity;
        const range = airspaceRangeM();
        if (moved > 500) {
          if (obstacleD3) updateObstacles3D();
          if (airspaceD3) updateAirspaces3D();
          if (airportD3 || rcD3) updateAirports3D();
          return;
        }
        // Centre in place, reach changed (zoom, tilt).
        if (airspaceD3 && Math.abs(range - airspaceRangeBuilt) > airspaceRangeBuilt * 0.2) updateAirspaces3D();
        if (Math.abs(aeroLookAheadM() - aeroLookAheadBuilt) > 500) {
          if (obstacleD3) updateObstacles3D();
          if (airportD3 || rcD3) updateAirports3D();
        }
      }, 400);
    });

    unsubTelemetry = telemetry.subscribe((telem) => {
      if (!viewer) return;

      const armed = (telem.armingFlags & (1 << ARMING_FLAG_ARMED)) !== 0;

      // Safehome green (max-distance) ring is disarmed-only → redraw on arm-state change (mirror 2D).
      if (armed !== lastSafehomeArmed3d) { lastSafehomeArmed3d = armed; updateSafehome3D(); }

      // Decide clear-on-connect from the first telemetry frame after a connect: wipe the map only if the
      // UAV is DISARMED. If armed, assume a connection recovery and keep the existing track.
      if (pendingConnectArmCheck) {
        pendingConnectArmCheck = false;
        if (!armed) clearAllMapData();
      }

      if (!isValidGpsCoordinate(telem.lat, telem.lon)) return;
      uavLatLon = { lat: telem.lat, lon: telem.lon }; // reference of the airspace approach wall

      // While a replay log is shown, ignore live telemetry for the map — the replay track/marker owns it
      // (prevents the live UAV lingering over replay).
      if (curReplayActive) { wasArmed = armed; return; }

      ensureGeoid(telem.lat, telem.lon);

      const mslLink = get(altReference).msl;
      const heightIn = telem.altitudeSeen && mslLink ? telem.altitude : telem.altMsl;
      // What the height stands on: a new ground correction or anchor shows at once.
      const heightRef = mslLink ? liveGroundShift() : (get(groundAnchor) ?? NaN);
      const nowMs = performance.now();
      if (heightIn !== liveHeightIn || !Object.is(heightRef, liveHeightRef) || nowMs - liveHeightAtMs > LIVE_HEIGHT_REFRESH_MS) {
        liveHeightIn = heightIn;
        liveHeightRef = heightRef;
        liveHeightAtMs = nowMs;
        // A relative-only link without a ground anchor has no sea-level height: the raw value keeps the UAV drawn.
        liveHeightMsl = liveTrueMsl(telem) ?? telem.altMsl ?? telem.altitude;
      }
      const altMsl = liveHeightMsl;
      const alt = Math.max(altMsl + geoidOffset + CRAFT_LIFT_M, 0);
      const groundShift = liveGroundShift();
      if (Math.abs(groundShift - homeShift3d) > 0.75) {
        homeShift3d = Math.round(groundShift);
        if (curArduMission.length) scheduleMissionRender();
      }
      updateUavPosition3D(telem.lat, telem.lon, alt, telem.yaw, telem.navState, armed, telem.roll, telem.pitch);

      // Go-to-UAV on connect: jump once to the craft (range ~600 m ≈ 2D zoom 16), deferred to the first
      // 3D fix. Free look only; follow/orbit/fpv already track the UAV.
      if (pendingUavJump3d && isFreeLook() && telem.fixType >= 2 && telem.numSat >= MIN_FIX_SATELLITES) {
        pendingUavJump3d = false;
        void jumpToUavOnConnect3d(telem.lat, telem.lon, alt);
      }

      hud.heading = telem.yaw; hud.pitch = telem.pitch; hud.roll = telem.roll;
      hud.altM = telem.altitude;
      // Airspeed when available (matches the 2D Speed widget), else ground speed.
      hud.speedIsAir = telem.airspeed > 0;
      hud.speedMs = hud.speedIsAir ? telem.airspeed : telem.groundSpeed;
      {
        const fv = flightPathVector(telem.groundSpeed, telem.vario, telem.course, telem.yaw);
        hud.fpmGamma = fv.gamma; hud.fpmCrab = fv.crab; hud.fpmShown = fv.shown;
      }
      if (!armed) updatePreArmTrail3D(telem.lat, telem.lon);
      // Live: recenter once after the UAV exists; while 3D is hidden this waits for the activation.
      if (needsInitialRecenter && uavEntity && active) { needsInitialRecenter = false; recenter3D(); }
      // Follow/orbit camera is driven from the smoothed state inside the motion smoother.

      // On arm: drop the pre-arm black line. The coloured flight trail resets via clearLiveTrack()
      // (+page) → the liveTrack subscription rebuilds it from the (now empty) store.
      if (armed && !wasArmed && telem.fixType >= 2 && telem.lat !== 0) {
        resetPreArmTrail3D();
      }
      // What changed above asked for its own frame (entity writes, the smoother); an event that changed
      // nothing must not render the globe.
      if (armed !== wasArmed) viewer.scene.requestRender();
      wasArmed = armed;
    });

    // Live 3D trail from the liveTrack store. Waits for the geoid offset (ensureGeoid triggers the first rebuild)
    // so points aren't sunk into the ground, then appends only the new tail. A shrink (clearLiveTrack on re-arm)
    // rebuilds fully.
    unsubLiveTrack = liveTrack.subscribe((pts) => {
      // Geoid pending → ensureGeoid rebuilds; without world terrain there is none, the trail sits at offset 0.
      if (!viewer || (!geoidComputed && worldTerrainRequested)) return;
      if (pts.length < trailConsumed) { rebuildLiveTrail3D(); return; }
      if (pts.length === trailConsumed) return;
      for (let i = trailConsumed; i < pts.length; i++) appendTrailPoint3D(pts[i]);
      trailConsumed = pts.length;
      viewer.scene.requestRender();
    });

    // The green "H" is the FC home or a replay's start.
    unsubHome = homePosition.subscribe((home) => {
      curHome3d = home; // ArduPilot REL/TERRAIN altitude reference + takeoff anchor
      if (!viewer) return;
      // ArduPilot re-sends HOME_POSITION ~0.2 Hz, jittering sub-metre. Acting on each tick (move marker,
      // rebuild overlay, request a frame) drops a frame re-adding the depth-tested mission polylines → a
      // 5 s flicker. Act only on a meaningful change.
      const lh = lastRenderedHome3d;
      const changed = !lh
        || lh.set !== home.set || lh.source !== home.source
        || Math.abs(home.lat - lh.lat) > 1e-5   // ≈ 1.1 m
        || Math.abs(home.lon - lh.lon) > 1e-5
        || Math.abs(home.alt - lh.alt) > 1.0;    // 1 m
      if (!changed) return;
      lastRenderedHome3d = { set: home.set, lat: home.lat, lon: home.lon, alt: home.alt, source: home.source };
      if (home.set && (home.source === 'fc' || home.source === 'replay')) {
        updateHomePosition3D(home.lat, home.lon, home.alt);
      } else if (homeEntity) {
        viewer.entities.remove(homeEntity); homeEntity = undefined;
      }
      scheduleMissionRender();
      viewer.scene.requestRender();
    });

    // Map provider changes (selection, custom-map listing). The first call reports the provider the
    // viewer was just built with — skip that one.
    let firstProviderCall = true;
    unsubProviderWatch = watchMapProvider((p) => {
      const skip = firstProviderCall && p === baseProvider;
      firstProviderCall = false;
      if (!skip) applyMapProvider(p);
    });
    // Jump requests (stores/mapFocus). "Show map area" flies only in free look (follow / orbit / FPV own
    // the camera). A map search and a track put on the map as a layer (only while 3D is showing) hand the
    // camera over to free look first — ignoring them would look like a dead action.
    unsubCustomFocus3d = onMapFocus((f) => {
      if (!viewer) return;
      if (f.source !== 'customMap') {
        if (active) void jumpToSearchTarget3d(f);
        return;
      }
      if (!f.bounds) return;
      const b = f.bounds;
      if (cameraMode === 'fleet') cameraMode = 'free';
      if (!isFreeLook()) return;
      pendingUavJump3d = false;
      searchJumpGen3d++;
      stopEntityTracking();
      viewer.camera.flyTo({ destination: Cesium.Rectangle.fromDegrees(b[0], b[1], b[2], b[3]), duration: 1.2 });
    });

    // Watch for live setting changes (altitude curtain toggle, lighting, …)
    unsubSettingsWatch = settings.subscribe((next) => {
      const curtain = next.altitudeCurtain3D ?? false;
      if (curtain !== curtainEnabled) {
        curtainEnabled = curtain;
        forceDecoRebuild(); // add/remove the curtain walls
      }
      const lighting = next.realLighting3D ?? false;
      if (lighting !== lightingEnabled) {
        lightingEnabled = lighting;
        updateNightDim3D(); // owns enableLighting + re-evaluates the night dim
      }
      const buildings = next.buildings3D ?? false;
      if (buildings !== buildingsEnabled) {
        buildingsEnabled = buildings;
        void applyBuildings(); // loads on first enable, then just toggles `show`
      }
      const replayTime = next.logReplayTime ?? false;
      if (replayTime !== replayTimeEnabled) {
        replayTimeEnabled = replayTime;
        applyClockTime();
      }
      const nightMode = next.nightMode2D ?? 'off';
      if (nightMode !== nightModeSetting) {
        nightModeSetting = nightMode;
        updateNightDim3D();
      }
      hudSpeedUnit = next.interface?.speedUnit ?? 'kmh';
      hudAltUnit = next.interface?.altitudeUnit ?? 'm';
      const lowPower = next.lowPower3D ?? 'off';
      if (lowPower !== lowPower3DSetting) {
        lowPower3DSetting = lowPower;
        applyFrameRateCap();
        void refreshBattery(); // auto mode → fetch battery state + re-apply
      }
      const detail = next.detail3D ?? DEFAULT_DETAIL_3D;
      if (detail !== detail3DSetting) {
        detail3DSetting = detail;
        applyRenderResolution();
        // The imagery level follows the detail setting: rebuild the layers with the new tile width.
        applyMapProvider(getProviderById(next.mapProvider));
      }
      const aspEnabledChg = next.airspace.enabled !== airspaceEnabled;
      if (aspEnabledChg || next.airspace.layers.obstacles.d3 !== obstacleD3 || next.airspace.obstacleDistanceKm !== obstacleDistKm) {
        airspaceEnabled = next.airspace.enabled;
        obstacleD3 = next.airspace.layers.obstacles.d3;
        obstacleDistKm = next.airspace.obstacleDistanceKm;
        updateObstacles3D(); // master toggle / 3D-visibility / range change → rebuild the columns
      }
      if (aspEnabledChg || next.airspace.layers.airspaces.d3 !== airspaceD3) {
        airspaceEnabled = next.airspace.enabled;
        airspaceD3 = next.airspace.layers.airspaces.d3;
        updateAirspaces3D(); // master toggle / airspace 3D-visibility change → rebuild the volumes
      }
      if (aspEnabledChg || next.airspace.layers.airports.d3 !== airportD3 || next.airspace.layers.rc.d3 !== rcD3
        || next.airspace.airfieldDistanceKm !== airportDistKm) {
        airspaceEnabled = next.airspace.enabled;
        airportD3 = next.airspace.layers.airports.d3;
        rcD3 = next.airspace.layers.rc.d3;
        airportDistKm = next.airspace.airfieldDistanceKm;
        updateAirports3D();
      }
      // Geozones are FC config, independent of the OpenAIP subsystem master toggle → watch only their own toggle.
      if (next.airspace.layers.geozones.d3 !== geozoneD3) {
        geozoneD3 = next.airspace.layers.geozones.d3;
        updateGeozones3D();
      }
      // Geofence — same: FC config, watch only its own toggle.
      if (next.airspace.layers.fence.d3 !== fenceD3) {
        fenceD3 = next.airspace.layers.fence.d3;
        updateFence3D();
      }
      // Rally points — same: FC config, watch only its own toggle.
      if (next.airspace.layers.rally.d3 !== rallyD3) {
        rallyD3 = next.airspace.layers.rally.d3;
        updateRally3D();
      }
    });

    // Mission overlay — re-render on mission / visibility / launch changes.
    unsubMissionStore = mission.subscribe((m) => { curMission = m; scheduleMissionRender(); });
    unsubShowMissionStore = showMission.subscribe((v) => { curShowMission = v; scheduleMissionRender(); });
    unsubReplayStore = replayActive.subscribe((v) => {
      // Leaving replay (replay → live/planning) is a source switch → always wipe.
      const leavingReplay = curReplayActive && !v;
      curReplayActive = v;
      if (leavingReplay) clearAllMapData();
      scheduleMissionRender();
    });
    unsubStartRef3d = startReference.subscribe((v) => { curStartRef3d = v; scheduleMissionRender(); });
    // Active target WP (live MSP_NAV_STATUS / replay) → re-render so its pulsing glow follows the FC.
    unsubActiveWp3d = activeWpNumber.subscribe((v) => { curActiveWp3d = v; scheduleMissionRender(); });
    // ArduPilot mission overlay + autopilot-system switch (3D mirror of the 2D MissionLayer switcher).
    unsubArduMission = arduMission.subscribe((m) => { curArduMission = m; scheduleMissionRender(); });
    unsubAutopilot = autopilotSystem.subscribe((s) => { curAutopilotSystem = s; scheduleMissionRender(); });
    unsubArduAnchor3d = arduTakeoffAnchor.subscribe((a) => {
      curArduAnchor3d = a;
      if (!anchorChanged(actedArduAnchor3d, a, ANCHOR_REBUILD_M)) return;
      actedArduAnchor3d = a;
      if (curArduMission.length) scheduleMissionRender();
    });
    unsubArduFallback3d = arduTakeoffFallback.subscribe((f) => { curArduFallback3d = f; if (curArduMission.length) scheduleMissionRender(); });
    // Ungated: the mission subscriber above can build before the marker follows the same change.
    unsubStartMarker3d = startMarker.subscribe((m) => { curStartMarker3d = m; scheduleMissionRender(); });
    unsubClimbOut3d = arduClimbOut.subscribe((c) => { curClimbOut3d = c; if (curArduMission.length && curAutopilotSystem === 'px4') scheduleMissionRender(); });
    unsubTurns3d = activeTurnSettings.subscribe((s) => { curTurns3d = s; scheduleMissionRender(); });
    unsubTerrainModel3d = terrainLegModel.subscribe((m) => { curTerrainModel3d = m; if (curArduMission.length) scheduleMissionRender(); });

    // Foreign-vehicle contacts: click to select (sync with list/2D), hover → pointer cursor.
    radar3dPickHandler = new Cesium.ScreenSpaceEventHandler(viewer.canvas);
    radar3dPickHandler.setInputAction((e: Cesium.ScreenSpaceEventHandler.PositionedEvent) => {
      // Fleet (other connected vehicles) first: a click makes that vehicle the active one.
      const vid = fleet3dPickId(e.position);
      if (vid != null) { void switchVehicle(vid); return; }
      const id = radarPickId(e.position);
      if (id != null) { radarSelection.update((cur) => (cur === id ? null : id)); return; }
      // The own aircraft: the terrain behind it along the ray is not what the tap meant. Looked for
      // through everything under the click — its own track ends in the model and is usually on top.
      if (uavEntity && viewer?.scene.drillPick(e.position, 8).some((p) => p?.id === uavEntity)) return;
      // A click beside an open waypoint editor closes it and means nothing else.
      if (get(curAutopilotSystem === 'inav' ? tempEditWp : arduTempEditWp) !== null) { tempEditWp.set(null); arduTempEditWp.set(null); return; }
      // Like the 2D map: a click on nothing pickable drops the airspace selection unless Fly Here or an editor
      // owns it; the selection's end restores a remembered orbit view, after a point focus (no selection) the
      // click does. An OSM building counts as the bare globe.
      const selected = get(aeroSelected) != null;
      if ((selected || orbitAirspaceSaved) && !guidedClickArmed() && !mapClickOwnedByEditor()) {
        const picked: unknown = viewer?.scene.pick(e.position);
        const bare = !picked || (picked instanceof Cesium.Cesium3DTileFeature && picked.tileset === buildingsTileset);
        if (bare && selected) selectAirspace(null);
        else if (bare) restoreOrbitView();
      }
      // Otherwise the terrain under the click may be a Guided "Fly Here" target.
      onGuided3dClick(e.position);
    }, Cesium.ScreenSpaceEventType.LEFT_CLICK);
    // Ctrl+click on a fleet vehicle toggles it in the group selection (same gesture as the 2D map).
    radar3dPickHandler.setInputAction((e: Cesium.ScreenSpaceEventHandler.PositionedEvent) => {
      const vid = fleet3dPickId(e.position);
      if (vid != null) toggleSelected(vid);
    }, Cesium.ScreenSpaceEventType.LEFT_CLICK, Cesium.KeyboardEventModifier.CTRL);
    radar3dPickHandler.setInputAction((e: Cesium.ScreenSpaceEventHandler.MotionEvent) => {
      if (viewer) viewer.canvas.style.cursor = (fleet3dPickId(e.endPosition) != null || radarPickId(e.endPosition) != null) ? 'pointer' : '';
    }, Cesium.ScreenSpaceEventType.MOUSE_MOVE);
    updateFleet3D();

    // Foreign-vehicle contacts: rebuild the 3D radar entities on snapshot / selection change.
    unsubRadar3d = radarVehicles.subscribe((s) => { radar3dSnap = s; updateRadar3D(); });
    unsubRadarSel3d = radarSelection.subscribe((id) => {
      radar3dSelectedId = id;
      for (const rec of radar3dRecs.values()) { rec.selected = rec.id === id; syncRec(rec); }
      viewer?.scene.requestRender();
    });
    // Conflict-alert highlight: re-evaluate whenever the alert set changes (drives the pulse-render mode).
    unsubRadarAlerts3d = radarAlertLevels.subscribe((m) => { radar3dAlertLevels = m; if (viewer) updateRadar3D(); });
    unsubGcs3d = gcsLocation.subscribe(() => updateGcs3d());

    // Safehome + autoland overlay follows the working copy (load / panel edit / drag / "+"). Arm-state
    // changes (the green max-distance ring is disarmed-only) ride the telemetry handler below.
    unsubSafehome3d = safehomeWorking.subscribe(() => updateSafehome3D());
    // On first 3D open the world-terrain provider isn't swapped in yet (still Ellipsoid), so the initial
    // draw samples ground = 0 and the approach path renders flat. Redraw once terrain is ready, without
    // needing a parameter change to re-trigger the render.
    void waitForTerrain(viewer).then((tp) => { if (tp) updateSafehome3D(); });

    // Geozone volumes follow the working copy (downloaded at handshake; reflects live edits).
    unsubGeozone3d = geozoneWorking.subscribe(() => updateGeozones3D());
    void waitForTerrain(viewer).then((tp) => { if (tp) updateGeozones3D(); });
    // Red mission-violation overlay follows the safety-check result.
    unsubGeozoneViol3d = geozoneMissionResult.subscribe(() => updateGeozoneViolations3D());

    // Geofence volumes follow the working copy (downloaded at handshake; reflects live edits).
    unsubFence3d = fenceWorking.subscribe(() => updateFence3D());
    void waitForTerrain(viewer).then((tp) => { if (tp) updateFence3D(); });
    // Rally markers follow the working copy.
    unsubRally3d = rallyWorking.subscribe(() => updateRally3D());

    // Obstacles, airspaces, airports: rebuilt on new aero data; toggles and ranges ride the settings watch, a
    // camera pan the debounced moveEnd re-cull.
    unsubAero3d = aeroData.subscribe(() => { updateObstacles3D(); updateAirspaces3D(); updateAirports3D(); });
    // Columns drawn before the terrain arrived stand on the fallback ground and have no axis line.
    void waitForTerrain(viewer).then((tp) => { if (tp) updateObstacles3D(); });
    customLayers3d = createCustomLayers3d(viewer, { geoidOffset: () => geoidOffset, ensureGeoid: computeGeoidOnce });
    // Selection and focus: the initial emissions are skipped (the data subscription above already built,
    // and a focus left over from earlier must not move a freshly opened view).
    let aeroSelInit3d = true, aeroFocusInit3d = true;
    unsubAeroSel3d = aeroSelected.subscribe((id) => {
      if (aeroSelInit3d) { aeroSelInit3d = false; return; }
      updateAirspaces3D();
      if (id == null) restoreOrbitView();
    });
    unsubAeroFocus3d = aeroFocus.subscribe((f) => {
      if (aeroFocusInit3d) { aeroFocusInit3d = false; return; }
      if (f?.kind === "airspace") focusAirspace3D(f.id);
      else if (f?.kind === "point" && f.zoom != null) void focusPoint3D(f.lat, f.lon); // OpenAIP entries only
    });

    // Connection edge: on a fresh (re)connect, flag the next telemetry frame to decide clearing (only if
    // DISARMED) and force a live-geoid recompute.
    unsubConnection = connection.subscribe((c) => {
      const was = prevConnStatus;
      prevConnStatus = c.status;
      if (c.status === 'connected' && was !== 'connected') {
        pendingConnectArmCheck = true;
        pendingUavJump3d = true; // jump to the UAV on the first 3D fix after this connect
        needsInitialRecenter = false; // that jump places the camera; the recenter would fit the bare model
        geoidGen++; geoidPromise = null;
        geoidComputed = false; geoidAtCraft = false;
      }
      if (c.status === 'disconnected') pendingUavJump3d = false;
      // Disarmed, the aircraft goes with the link; armed, it stays at its last position until the next connect.
      if (c.status === 'disconnected' && was === 'connected' && !wasArmed && uavEntity && viewer) {
        resetUavSmoothing();
        viewer.entities.remove(uavEntity); uavEntity = undefined;
        chaseInited = false; orbitInited = false;
        viewer.scene.requestRender();
      }
      if (c.status !== was) scheduleMissionRender(); // launch "L" visibility depends on the connection
    });

    // Frame the mission on a real load event (signal increments; ignore the initial emission).
    let frameSigInit3d = true;
    unsubWpFocus3d = onWaypointFocus(focusWaypoint3d);
    unsubFrameMission3d = frameMissionSignal.subscribe(() => {
      if (frameSigInit3d) { frameSigInit3d = false; return; }
      void frameMission3d();
    });

    // Low-power render cap: apply now + (auto mode) poll the battery state periodically.
    applyFrameRateCap();
    void refreshBattery();
    batteryPollId = setInterval(() => void refreshBattery(), 30000);
  });

    onDestroy(() => {
      clearTimeout(trackReleaseTimer);
    chaseLerpActive = false;
    orbitLerpActive = false;
    if (smRaf) cancelFrame(smRaf);
    if (zoomRaf) cancelFrame(zoomRaf);
    if (radar3dCreateRaf) cancelAnimationFrame(radar3dCreateRaf);
    if (nightTimer3D) clearInterval(nightTimer3D);
    if (batteryPollId) clearInterval(batteryPollId);
    unsubUserGeo?.();
    if (viewer && !viewer.isDestroyed()) viewer.camera.moveEnd.removeEventListener(updateNightDim3D);
    if (decoTrailingTimer != null) clearTimeout(decoTrailingTimer);
    if (decoRebuildTimer != null) clearTimeout(decoRebuildTimer);
    if (camDragHandler) { camDragHandler.destroy(); camDragHandler = undefined; }
    uninstallFpvZoom();
    closeGuided3d();
    unsubTelemetry?.();
    unsubRadar3d?.();
    unsubRadarSel3d?.();
    unsubRadarAlerts3d?.();
    unsubGcs3d?.();
    unsubSafehome3d?.();
    unsubGeozone3d?.();
    unsubGeozoneViol3d?.();
    unsubFence3d?.();
    unsubRally3d?.();
    unsubAero3d?.();
    customLayers3d?.destroy();
    unsubAeroSel3d?.();
    unsubAeroFocus3d?.();
    if (orbitTurnRaf) cancelAnimationFrame(orbitTurnRaf);
    if (obstacleMoveTimer) clearTimeout(obstacleMoveTimer);
    radar3dPickHandler?.destroy();
    for (const u of unsubFleet3d) u();
    unsubHome?.();
    unsubSettingsWatch?.();
    unsubProviderWatch?.();
    unsubCustomFocus3d?.();
    unsubWpFocus3d?.();
    clearSearchPin3d();
    unsubMissionStore?.();
    unsubShowMissionStore?.();
    unsubReplayStore?.();
    unsubStartRef3d?.();
    unsubActiveWp3d?.();
    unsubArduMission?.();
    unsubAutopilot?.();
    unsubArduAnchor3d?.();
    unsubArduFallback3d?.();
    unsubStartMarker3d?.();
    unsubClimbOut3d?.();
    unsubTurns3d?.();
    unsubTerrainModel3d?.();
    unsubLiveTrack?.();
    unsubConnection?.();
    unsubFrameMission3d?.();
    unsubPerf3d?.();
    detachPerf3d();
    if (pulseTicker != null) { clearInterval(pulseTicker); pulseTicker = undefined; }
    endHeightSquash();
    if (viewer && !viewer.isDestroyed()) {
      // Clean up trail segments (they will be destroyed with viewer, but be explicit)
      viewer.entities.removeAll();
      viewer.destroy();
    }
  });

  // ── Radar (foreign-vehicle) 3D rendering ──
  const RADAR_CYAN = Cesium.Color.CYAN;
  const RADAR_ALERT_RED = Cesium.Color.fromCssColorString('#ff2a2a');
  const RADAR_ALERT_YELLOW = Cesium.Color.fromCssColorString('#f4c020');
  // Ground circle = exactly the Stage-2 collision miss radius (R_cpa) — the "never enter" blob — so the
  // visual and the alert threshold stay congruent if R_cpa later becomes user-tunable.
  const CIRCLE_RADIUS_M = ALERT_CONFIG.rCpa;
  /** 0→1→0 once per second, for the alert pulse (evaluated per frame while continuous-rendering). */
  function alertPulse01(): number {
    return 0.5 + 0.5 * Math.sin((Date.now() / 1000) * Math.PI * 2);
  }

  /** Build ECEF positions for a local (east/north, unit) polygon scaled by `sizeM` + heading-rotated. */
  function radarLocalPositions(
    lon: number, lat: number, pts: [number, number][], sizeM: number, headingDeg: number | null,
  ): Cesium.Cartesian3[] {
    const enu = Cesium.Transforms.eastNorthUpToFixedFrame(Cesium.Cartesian3.fromDegrees(lon, lat, 0));
    const h = (headingDeg ?? 0) * Math.PI / 180;
    const ch = Math.cos(h), sh = Math.sin(h);
    return pts.map(([x, y]) => {
      const e = (x * ch + y * sh) * sizeM;
      const n = (-x * sh + y * ch) * sizeM;
      return Cesium.Matrix4.multiplyByPoint(enu, new Cesium.Cartesian3(e, n, 0), new Cesium.Cartesian3());
    });
  }

  function clearRadar3D() {
    radar3dCreateQueue.length = 0;
    if (radar3dCreateRaf) { cancelAnimationFrame(radar3dCreateRaf); radar3dCreateRaf = 0; }
    if (!viewer) return;
    for (const rec of radar3dRecs.values()) for (const e of rec.entities) viewer.entities.remove(e);
    radar3dRecs.clear();
    // Destroy the pooled (hidden) bundles too — a clear means the scene is going away.
    for (const list of radar3dFree.values()) for (const b of list) for (const e of b.entities) viewer.entities.remove(e);
    radar3dFree.clear();
    // no contacts → back to on-demand rendering (unless the Performance tab forces continuous)
    viewer.scene.requestRenderMode = !get(perf3dForceContinuous);
    viewer.scene.requestRender();
  }

  /** Create new bundles a few per frame (reuse is free) so a dense first load doesn't stutter. */
  function drainRadarCreateQueue() {
    radar3dCreateRaf = 0;
    if (!viewer) { radar3dCreateQueue.length = 0; return; }
    const BATCH = 8; // new-bundle CREATIONS per frame (the expensive part); pool reuse doesn't count
    let created = 0;
    while (radar3dCreateQueue.length && created < BATCH) {
      const rec = radar3dCreateQueue.shift()!;
      if (radar3dRecs.get(rec.id) !== rec || rec.entities.length) continue; // gone, or already got a bundle
      if (!acquireBundleFor(rec)) { assignBundle(rec, createBundle(rec.modelClass)); created++; }
    }
    viewer.scene.requestRender();
    if (radar3dCreateQueue.length) radar3dCreateRaf = requestAnimationFrame(drainRadarCreateQueue);
  }

  // Contacts render like the UAV: a real glb MODEL (heading-oriented, altitude-tinted, minimumPixelSize
  // for a screen-size floor) — no flicker, heading reads from the 3D shape. The ground projection is a
  // filled CLAMP_TO_GROUND ellipse + a filled heading arrow (drop-line is a polyline).
  const RADAR_MODEL_MIN_PX = 48;
  const DROP_DEPTH_M = 12000; // drop-line length below the contact (terrain depth test clips it at ground)

  /** Build a fresh, reusable 5-entity bundle for the given model class (the expensive part — one Cesium
   *  `Model` instance). The contact-specific values are filled in later by syncRec via `assignBundle`. */
  function createBundle(modelClass: RadarModelClass): Radar3dBundle {
    const model = viewer!.entities.add({
      model: {
        uri: radarModelUri(modelClass),
        minimumPixelSize: RADAR_MODEL_MIN_PX,
        maximumScale: 4000,
        scale: 5.2,
        // HIGHLIGHT, not REPLACE: Cesium applies the model colour AFTER lighting, so REPLACE renders a shadeless
        // silhouette; the white ADS-B glbs get the altitude colour lit. FF peers keep REPLACE — their state colour
        // multiplied into the arrow's red/green nav tips would turn them near-black.
        colorBlendMode: modelClass === 'ff' ? Cesium.ColorBlendMode.REPLACE : Cesium.ColorBlendMode.HIGHLIGHT,
        customShader: modelKeyLightShader,
        heightReference: Cesium.HeightReference.NONE,
        enableVerticalExaggeration: false, // lowered by its SwitchPosition during a map switch
      },
      // Floating info label under the model: callsign + altitude, slightly transparent.
      label: {
        font: '600 14px "Segoe UI", Tahoma, sans-serif',
        fillColor: Cesium.Color.WHITE.withAlpha(0.9),
        outlineColor: Cesium.Color.BLACK.withAlpha(0.85),
        outlineWidth: 2,
        style: Cesium.LabelStyle.FILL_AND_OUTLINE,
        verticalOrigin: Cesium.VerticalOrigin.TOP,
        pixelOffset: new Cesium.Cartesian2(0, 26),
        showBackground: true,
        backgroundColor: Cesium.Color.BLACK.withAlpha(0.35),
        backgroundPadding: new Cesium.Cartesian2(5, 3),
        disableDepthTestDistance: Number.POSITIVE_INFINITY,
      },
    });
    // Drop-line: thin dashed colour line over a black dashed backing. The colour is a ConstantProperty updated
    // in place — a NEW material each poll makes Cesium rebuild the line (black flash). An unchanged contact is
    // never touched (ground-sync guard).
    const dropColor = Cesium.Color.WHITE.withAlpha(0.95);
    const dropColorCP = new Cesium.ConstantProperty(dropColor);
    const dropBg = viewer!.entities.add({
      polyline: { width: 4, material: new Cesium.PolylineDashMaterialProperty({ color: Cesium.Color.BLACK.withAlpha(0.7), dashLength: 16 }) },
    });
    const drop = viewer!.entities.add({
      polyline: { width: 2, material: new Cesium.PolylineDashMaterialProperty({ color: dropColorCP, dashLength: 16 }) },
    });
    const circle = viewer!.entities.add({
      ellipse: {
        semiMajorAxis: CIRCLE_RADIUS_M, semiMinorAxis: CIRCLE_RADIUS_M,
        heightReference: Cesium.HeightReference.CLAMP_TO_GROUND,
        classificationType: Cesium.ClassificationType.TERRAIN,
        outlineColor: RADAR_CYAN, outlineWidth: 2,
      },
    });
    // Arrow as a clampToGround POLYLINE (not a polygon): polylines update smoothly.
    const arrow = viewer!.entities.add({ polyline: { width: 4, clampToGround: true } });
    return { entities: [model, dropBg, drop, circle, arrow], dropColorCP, dropColor, modelClass };
  }

  /** Attach a bundle to a contact: re-point picking, force a full re-sync, show, and sync. */
  function assignBundle(rec: Radar3dRec, bundle: Radar3dBundle) {
    rec.entities = bundle.entities;
    rec.dropColorCP = bundle.dropColorCP;
    rec.dropColor = bundle.dropColor;
    rec.bundleClass = bundle.modelClass;
    rec.groundSig = undefined; // new contact → force a full ground + model re-sync
    rec.modelSig = undefined;
    for (const e of rec.entities) radar3dEntityIds.set(e, rec.id); // re-point click/hover picking
    rec.entities[0].show = true; // model always visible while active (ground entities gated in syncRadarGround)
    syncRec(rec);
  }

  /** Reuse a free bundle of the contact's model class, if one is available. */
  function acquireBundleFor(rec: Radar3dRec): boolean {
    const b = radar3dFree.get(rec.modelClass)?.pop();
    if (!b) return false;
    assignBundle(rec, b);
    return true;
  }

  function releaseBundle(rec: Radar3dRec) {
    if (!rec.entities.length) return;
    // A pooled bundle is handed to another contact later; a track must not move over with it.
    if (viewer?.trackedEntity && rec.entities.includes(viewer.trackedEntity)) stopEntityTracking();
    for (const e of rec.entities) e.show = false;
    const cls = rec.bundleClass ?? rec.modelClass;
    const list = radar3dFree.get(cls) ?? [];
    list.push({ entities: rec.entities, dropColorCP: rec.dropColorCP!, dropColor: rec.dropColor!, modelClass: cls });
    radar3dFree.set(cls, list);
    rec.entities = [];
  }

  /** Contact id under a window position (click/hover), or null. */
  // ── Fleet: the OTHER connected vehicles ── mirrors the 2D fleet layer: tinted model + label (click = make
  // active), a trail while inactive, FC home and, in guided mode, the target + line. The active vehicle only
  // gets the target/line here (its model, trail and home are the main ones).
  interface Fleet3dRec {
    model?: Cesium.Entity;
    trail?: Cesium.Entity;
    trailPts: Cesium.Cartesian3[];
    trailLast?: { lat: number; lon: number };
    trailArmed: boolean;
    home?: Cesium.Entity;
    target?: Cesium.Entity;
    line?: Cesium.Entity;
    /** The line's ends, read by its position callback. */
    linePts?: Cesium.Cartesian3[];
    /** The line starts at the main (smoothed) aircraft model instead of the last raw sample. */
    lineFromModel?: boolean;
    /** CSS colour the line's material was built with. */
    lineCss?: string;
    /** Group-selection ring under the craft (stores/fleetSelection). */
    ring?: Cesium.Entity;
    mission?: Cesium.Entity[];
    missionKey?: string;
    color: string;
  }
  const fleet3d = new Map<string, Fleet3dRec>();
  const FLEET3D_RING_RADIUS_M = 8;
  const fleet3dEntityIds = new WeakMap<Cesium.Entity, string>();
  let fleet3dTelem: ReadonlyMap<string, TelemetryData> = new Map();
  let fleet3dKnown: Map<string, VehicleSummary> = new Map();
  let fleet3dActive: string | null = null;
  let fleet3dSelected: ReadonlySet<string> = new Set();
  let fleet3dCount = $state(0); // reactive registry size (the fleet camera step needs 2+)
  let fleet3dOn = false; // the `--fleet` launch flag (stores/fleetMode)
  let fleet3dDrawnOn = false; // the flag state the entities in `fleet3d` were drawn under
  let fleet3dTargets: ReadonlyMap<string, { lat: number; lon: number; ts: number }> = new Map();
  let fleet3dHomes: ReadonlyMap<string, VehicleHome> = new Map();
  let fleet3dMissions: ReadonlyMap<string, ArduWaypoint[]> = new Map();
  const FLEET3D_TARGET_STALE_MS = 10_000;
  const FLEET3D_TRAIL_MIN_M = 5;
  const FLEET3D_MODEL_TINT = 0.55;

  function fleet3dPickId(windowPos: Cesium.Cartesian2): string | null {
    if (!viewer) return null;
    const picked = viewer.scene.pick(windowPos);
    const ent = picked?.id;
    return ent instanceof Cesium.Entity ? (fleet3dEntityIds.get(ent) ?? null) : null;
  }
  function fleet3dInGuided(v: VehicleSummary, tv: TelemetryData): boolean {
    const variant = v.fcVariant.toLowerCase();
    const sys = variant === 'px4' ? 'px4' : variant.startsWith('ardu') ? 'ardupilot' : null;
    if (!sys) return false;
    const cls = detectVehicleClass(v.fcVariant, v.mavType) ?? 'copter';
    return matchActiveMode(sys, cls, tv.flightModeFlags)?.guided === true;
  }
  function fleet3dLabel(text: string, color: Cesium.Color, offsetY: number) {
    return {
      text,
      font: "bold 11px 'Segoe UI', sans-serif",
      fillColor: Cesium.Color.WHITE,
      showBackground: true,
      backgroundColor: color.withAlpha(0.8),
      verticalOrigin: Cesium.VerticalOrigin.BOTTOM,
      pixelOffset: new Cesium.Cartesian2(0, offsetY),
      disableDepthTestDistance: Number.POSITIVE_INFINITY,
    };
  }
  /** Vehicle-name label: white text with a black outline on a see-through box in the vehicle colour —
   *  `opaque` for the ACTIVE vehicle's name (applyUavLabel), so it stands out among the others. */
  function fleet3dNameLabel(text: string, color: Cesium.Color, offsetY: number, opaque = false) {
    return {
      text,
      font: "bold 11px 'Segoe UI', sans-serif",
      fillColor: Cesium.Color.WHITE,
      outlineColor: Cesium.Color.BLACK,
      outlineWidth: 2,
      style: Cesium.LabelStyle.FILL_AND_OUTLINE,
      showBackground: true,
      backgroundColor: color.withAlpha(opaque ? 1 : 0.45),
      verticalOrigin: Cesium.VerticalOrigin.BOTTOM,
      pixelOffset: new Cesium.Cartesian2(0, offsetY),
      disableDepthTestDistance: Number.POSITIVE_INFINITY,
    };
  }
  /** Home badge: an "H" in a dot of the given colour (fleet: the vehicle's), apart from the plain dot of a
   *  Guided target. Drawn at 2× for a crisp billboard; one canvas per colour and size. */
  const FLEET3D_HOME_PX = 18;
  /** The connected aircraft's own home: larger than an airfield badge (`AIRFIELD3D_PX`), as on the 2D map. */
  const HOME3D_PX = 36;
  const fleet3dHomeBadges = new Map<string, HTMLCanvasElement>();
  function fleet3dHomeBadge(css: string, px = FLEET3D_HOME_PX): HTMLCanvasElement {
    const key = `${css}|${px}`;
    const cached = fleet3dHomeBadges.get(key);
    if (cached) return cached;
    const s = px * 2;
    const c = document.createElement('canvas');
    c.width = s;
    c.height = s;
    const g = c.getContext('2d');
    if (g) {
      g.beginPath();
      g.arc(s / 2, s / 2, s / 2 - 2, 0, Math.PI * 2);
      g.fillStyle = css;
      g.fill();
      g.lineWidth = 3;
      g.strokeStyle = '#fff';
      g.stroke();
      g.font = `bold ${Math.round(s * 0.55)}px 'Segoe UI', Tahoma, sans-serif`;
      g.textAlign = 'center';
      g.textBaseline = 'middle';
      g.lineJoin = 'round';
      g.lineWidth = 3;
      g.strokeStyle = 'rgba(0, 0, 0, 0.75)';
      g.strokeText('H', s / 2, s / 2 + 1);
      g.fillStyle = '#fff';
      g.fillText('H', s / 2, s / 2 + 1);
    }
    fleet3dHomeBadges.set(key, c);
    return c;
  }
  // Fleet mode: the ACTIVE vehicle has no fleet model (the main UAV entity is it), so its name label
  // lives on `uavEntity` — opaque, unlike the others. null = the single-vehicle "UAV" label.
  const UAV_LABEL_DEFAULT: Cesium.LabelGraphics.ConstructorOptions = {
    text: 'UAV',
    font: '11px monospace',
    fillColor: Cesium.Color.WHITE,
    outlineColor: Cesium.Color.BLACK,
    outlineWidth: 2,
    style: Cesium.LabelStyle.FILL_AND_OUTLINE,
    verticalOrigin: Cesium.VerticalOrigin.BOTTOM,
    pixelOffset: new Cesium.Cartesian2(0, -18),
    disableDepthTestDistance: Number.POSITIVE_INFINITY,
  };
  let uavFleetLabel: { name: string; color: string } | null = null;
  let uavLabelSig = ''; // what uavEntity's label currently shows ('' = UAV_LABEL_DEFAULT)
  function applyUavLabel() {
    if (!uavEntity) return;
    const sig = uavFleetLabel ? `${uavFleetLabel.name}|${uavFleetLabel.color}` : '';
    if (sig === uavLabelSig) return;
    uavLabelSig = sig;
    uavEntity.label = new Cesium.LabelGraphics(uavFleetLabel
      ? fleet3dNameLabel(uavFleetLabel.name, Cesium.Color.fromCssColorString(uavFleetLabel.color), -18, true)
      : UAV_LABEL_DEFAULT);
    viewer?.scene.requestRender();
  }
  function fleet3dRemove(rec: Fleet3dRec, keys: (keyof Fleet3dRec)[]) {
    for (const k of keys) {
      const e = rec[k];
      if (e instanceof Cesium.Entity) { viewer?.entities.remove(e); (rec as unknown as Record<string, unknown>)[k] = undefined; }
    }
  }
  function fleet3dDraws(): boolean {
    for (const r of fleet3d.values()) {
      if (r.model || r.trail || r.home || r.target || r.line || r.ring || r.mission?.length) return true;
    }
    return false;
  }

  function updateFleet3D() {
    if (!viewer) return;
    // GATE(fleet): without the `--fleet` launch flag only the ACTIVE vehicle's sent Guided target is
    // drawn here (green point + dashed vehicle→target line — Guided from the map is a single-vehicle
    // feature). No other vehicle, no fleet model / trail / home / mission, no selection ring, no fleet
    // name label on the main UAV entity ("UAV" stays), no fleet camera.
    // Entities drawn under the other flag state go first, so a runtime flip leaves nothing stale.
    if (fleet3dDrawnOn !== fleet3dOn) {
      if (fleet3d.size) clearFleet3D();
      fleet3dDrawnOn = fleet3dOn;
    }
    const vw = viewer; // narrowed copy for the closures below
    const drewBefore = fleet3dDraws();
    const ordered = [...fleet3dKnown.values()].sort((a, b) => a.linkId - b.linkId || a.sysid - b.sysid);
    // The active vehicle's name on the main model, in its fleet colour (index = the colour slot below).
    const activeIdx = fleet3dOn && fleet3dActive ? ordered.findIndex((v) => v.vehicleId === fleet3dActive) : -1;
    uavFleetLabel = activeIdx >= 0 ? { name: ordered[activeIdx].name, color: vehicleColor(activeIdx) } : null;
    applyUavLabel();
    const now = Date.now();
    const seen = new Set<string>();
    if (cameraMode === 'fleet') fitFleet3D(false); // keep every (selected) vehicle in view
    ordered.forEach((v, idx) => {
      // Without the flag a vehicle that is not (or no longer) the active one draws nothing (its old
      // entities go in the cleanup below the loop).
      if (!fleet3dOn && v.vehicleId !== fleet3dActive) return;
      const tv = fleet3dTelem.get(v.vehicleId);
      if (!tv || !tv.lastUpdate || !isValidGpsCoordinate(tv.lat, tv.lon)) return;
      seen.add(v.vehicleId);
      const color = vehicleColor(idx);
      const cesColor = Cesium.Color.fromCssColorString(color);
      const isActiveVehicle = v.vehicleId === fleet3dActive;
      const rec: Fleet3dRec = fleet3d.get(v.vehicleId) ?? { trailPts: [], trailArmed: false, color };
      rec.color = color;
      fleet3d.set(v.vehicleId, rec);
      const trueMsl = isActiveVehicle ? liveTrueMsl(tv) : resolveTrueMsl(tv.altMsl, get(altReference), get(groundAnchor));
      const altMsl = trueMsl ?? tv.altMsl ?? tv.altitude;
      const alt = Math.max(altMsl + geoidOffset + CRAFT_LIFT_M, 0);
      const position = Cesium.Cartesian3.fromDegrees(tv.lon, tv.lat, alt);
      const armed = (tv.armingFlags & (1 << ARMING_FLAG_ARMED)) !== 0;

      // Group-selection ring (active vehicle included — its main entity has no other selection cue).
      if (fleet3dOn && fleet3dSelected.has(v.vehicleId)) {
        if (!rec.ring) {
          rec.ring = vw.entities.add({
            position,
            ellipse: {
              semiMajorAxis: FLEET3D_RING_RADIUS_M, semiMinorAxis: FLEET3D_RING_RADIUS_M,
              height: alt, material: cesColor.withAlpha(0.35),
              outline: true, outlineColor: Cesium.Color.WHITE.withAlpha(0.9),
            },
          });
        } else {
          (rec.ring.position as Cesium.ConstantPositionProperty).setValue(position);
          if (rec.ring.ellipse) {
            rec.ring.ellipse.height = new Cesium.ConstantProperty(alt);
            rec.ring.ellipse.material = new Cesium.ColorMaterialProperty(cesColor.withAlpha(0.35));
          }
        }
      } else if (rec.ring) {
        fleet3dRemove(rec, ['ring']);
      }

      if (isActiveVehicle) {
        // The main UAV entity / live trail / home marker already show this vehicle.
        fleet3dRemove(rec, ['model', 'home']);
        if (rec.trail) { fleet3dRemove(rec, ['trail']); rec.trailPts = []; rec.trailLast = undefined; }
        if (rec.mission) { for (const e of rec.mission) vw.entities.remove(e); rec.mission = undefined; rec.missionKey = undefined; }
      } else {
        // Model + name
        if (!rec.model) {
          rec.model = vw.entities.add({
            position: new SwitchPosition(position),
            orientation: uavOrientation(position, tv.yaw, tv.pitch, tv.roll),
            model: { ...uavModelGraphics(cesColor, modelUriForPlatform(v.platformType as PlatformType, modelOverride)), colorBlendAmount: FLEET3D_MODEL_TINT },
            label: fleet3dNameLabel(v.name, cesColor, -18),
          });
          fleet3dEntityIds.set(rec.model, v.vehicleId);
        } else {
          (rec.model.position as Cesium.ConstantPositionProperty).setValue(position);
          rec.model.orientation = new Cesium.ConstantProperty(uavOrientation(position, tv.yaw, tv.pitch, tv.roll));
          if (rec.model.label) rec.model.label.text = new Cesium.ConstantProperty(v.name);
        }
        // Plain trail in the vehicle colour (arming = new flight)
        if (armed && !rec.trailArmed) { fleet3dRemove(rec, ['trail']); rec.trailPts = []; rec.trailLast = undefined; }
        rec.trailArmed = armed;
        // The track only from positions with at least a 2D fix (§5e M1 — no lines across the map while
        // the GPS acquires).
        if (tv.fixType >= 1 && (!rec.trailLast || haversineDistance(rec.trailLast.lat, rec.trailLast.lon, tv.lat, tv.lon) >= FLEET3D_TRAIL_MIN_M)) {
          rec.trailPts.push(position);
          rec.trailLast = { lat: tv.lat, lon: tv.lon };
          if (rec.trailPts.length >= 2) {
            if (!rec.trail) {
              rec.trail = vw.entities.add({
                polyline: { positions: rec.trailPts.slice(), width: armed ? 3 : 1.5, material: cesColor.withAlpha(0.8) },
              });
            } else if (rec.trail.polyline) {
              rec.trail.polyline.positions = new Cesium.ConstantProperty(rec.trailPts.slice());
              rec.trail.polyline.width = new Cesium.ConstantProperty(armed ? 3 : 1.5);
            }
          }
        }
        // Home: an "H" badge in the vehicle colour, no text label (the colour says whose it is)
        const h = fleet3dHomes.get(v.vehicleId);
        if (h) {
          const hp = Cesium.Cartesian3.fromDegrees(h.lon, h.lat);
          if (!rec.home) {
            rec.home = vw.entities.add({
              position: hp,
              billboard: {
                image: fleet3dHomeBadge(color),
                width: FLEET3D_HOME_PX,
                height: FLEET3D_HOME_PX,
                heightReference: Cesium.HeightReference.CLAMP_TO_GROUND,
                disableDepthTestDistance: Number.POSITIVE_INFINITY,
              },
            });
          } else {
            (rec.home.position as Cesium.ConstantPositionProperty).setValue(hp);
          }
        } else {
          fleet3dRemove(rec, ['home']);
        }
        // Planned mission (read-only): route line + numbered dots in the vehicle colour. Relative altitudes are
        // stacked on the vehicle's home (or the ground when no home is known). Positions as on the 2D map:
        // ArduPilot take-offs at the FC home, else at their own coordinates.
        {
          const wps = fleet3dMissions.get(v.vehicleId) ?? [];
          const fh = fleet3dHomes.get(v.vehicleId);
          const homeAlt = fh?.alt ?? 0;
          const ctx = arduPosContext(vehicleSystem(v) ?? 'ardupilot', wps, fh ? { lat: fh.lat, lon: fh.lon, kind: 'home' } : null);
          const pts: { n: number; pos: Cesium.Cartesian3 }[] = [];
          let n = 0;
          for (let i = 0; i < wps.length; i++) {
            const wp = wps[i];
            if (!cmdHasLocation(wp.command)) continue;
            n++;
            const p = arduItemPos(wps, i, ctx);
            if (!p) continue;
            // Above the ground (AGL / TRN) is stacked on home as well: no terrain is read here.
            const relative = arduAltRef(wp) !== 'amsl';
            const wpAlt = relative ? homeAlt + wp.alt : wp.alt;
            pts.push({ n, pos: Cesium.Cartesian3.fromDegrees(p.lon, p.lat, Math.max(wpAlt + geoidOffset, 0)) });
          }
          const key = `${color}|${pts.map((p) => `${p.n}:${p.pos.x.toFixed(1)},${p.pos.y.toFixed(1)},${p.pos.z.toFixed(1)}`).join(';')}`;
          if (rec.missionKey !== key) {
            rec.missionKey = key;
            for (const e of rec.mission ?? []) vw.entities.remove(e);
            rec.mission = [];
            if (pts.length >= 2) {
              rec.mission.push(vw.entities.add({
                polyline: { positions: pts.map((p) => p.pos), width: 2, material: new Cesium.PolylineDashMaterialProperty({ color: cesColor.withAlpha(0.7), dashLength: 12 }) },
              }));
            }
            for (const p of pts) {
              rec.mission.push(vw.entities.add({
                position: new SwitchPosition(p.pos),
                point: { pixelSize: 9, color: Cesium.Color.fromCssColorString('#1e1e1e').withAlpha(0.8), outlineColor: cesColor, outlineWidth: 2, disableDepthTestDistance: Number.POSITIVE_INFINITY },
                label: { ...fleet3dLabel(String(p.n), cesColor, -8), font: "bold 10px 'Segoe UI', sans-serif" },
              }));
            }
          }
        }
      }

      // Guided target + vehicle→target line (every vehicle; the active one in the Guided green). No label:
      // the colour says whose target it is.
      const tgt = fleet3dTargets.get(v.vehicleId);
      // The active vehicle by its FC mode alone, not the panel's Guided toggle: `guidedTargets` takes every
      // position target the FC reports, and outside the guided mode that is the next mission waypoint.
      const inGuided = isActiveVehicle ? get(activeMode)?.guided === true : fleet3dInGuided(v, tv);
      if (tgt && inGuided && now - tgt.ts < FLEET3D_TARGET_STALE_MS && isValidGpsCoordinate(tgt.lat, tgt.lon)) {
        const lineCss = isActiveVehicle ? '#59aa29' : color;
        const lineColor = Cesium.Color.fromCssColorString(lineCss);
        const tp = Cesium.Cartesian3.fromDegrees(tgt.lon, tgt.lat, alt); // target at the vehicle's altitude
        const tgtGround = Cesium.Cartesian3.fromDegrees(tgt.lon, tgt.lat);
        if (!rec.target) {
          rec.target = vw.entities.add({
            position: tgtGround,
            point: { pixelSize: 12, color: lineColor, outlineColor: Cesium.Color.WHITE, outlineWidth: 2, heightReference: Cesium.HeightReference.CLAMP_TO_GROUND, disableDepthTestDistance: Number.POSITIVE_INFINITY },
          });
        } else {
          (rec.target.position as Cesium.ConstantPositionProperty).setValue(tgtGround);
          if (rec.target.point && rec.lineCss !== lineCss) rec.target.point.color = new Cesium.ConstantProperty(lineColor);
        }
        rec.linePts = [position, tp];
        rec.lineFromModel = isActiveVehicle;
        if (!rec.line) {
          // A callback, not a constant: a replaced constant rebuilds the line's geometry in a worker and
          // the line is gone until that lands — with on-demand rendering that showed as flicker.
          rec.line = vw.entities.add({
            polyline: {
              positions: new Cesium.CallbackProperty((time) => {
                const pts = rec.linePts ?? [];
                const model = rec.lineFromModel ? rawPosition(uavEntity, time) : undefined;
                return model && pts.length === 2 ? [model, pts[1]] : pts;
              }, false),
              width: 2,
              material: new Cesium.PolylineDashMaterialProperty({ color: lineColor, dashLength: 16 }),
            },
          });
          rec.lineCss = lineCss;
        } else if (rec.line.polyline) {
          // A new material only when the colour changed — this runs on every telemetry tick.
          if (rec.lineCss !== lineCss) {
            rec.line.polyline.material = new Cesium.PolylineDashMaterialProperty({ color: lineColor, dashLength: 16 });
            rec.lineCss = lineCss;
          }
        }
      } else {
        fleet3dRemove(rec, ['target', 'line']);
      }
    });
    // Vehicles that are gone (or have no fix yet) lose their entities; a disconnect-all keeps the last picture.
    if (fleet3dKnown.size > 0) {
      for (const [id, rec] of fleet3d) {
        if (!fleet3dKnown.has(id)) { fleet3dRemove(rec, ['model', 'trail', 'home', 'target', 'line', 'ring']); for (const e of rec.mission ?? []) vw.entities.remove(e); fleet3d.delete(id); }
      }
    }
    // Without the flag nothing outlives the active vehicle: a disconnect (no active vehicle, empty
    // registry) takes its Guided target with it, like the 2D marker that hides on disconnect.
    if (!fleet3dOn) {
      for (const [id, rec] of fleet3d) {
        if (id !== fleet3dActive || !fleet3dKnown.has(id)) { fleet3dRemove(rec, ['model', 'trail', 'home', 'target', 'line', 'ring']); for (const e of rec.mission ?? []) vw.entities.remove(e); fleet3d.delete(id); }
      }
    }
    // Nothing drawn before and nothing now: no frame for a registry or telemetry update.
    if (drewBefore || fleet3dDraws()) vw.scene.requestRender();
  }
  /** A new session after a disconnect-all: the previous fleet's picture goes. */
  function clearFleet3D() {
    for (const rec of fleet3d.values()) { fleet3dRemove(rec, ['model', 'trail', 'home', 'target', 'line', 'ring']); for (const e of rec.mission ?? []) viewer?.entities.remove(e); }
    fleet3d.clear();
    viewer?.scene.requestRender();
  }
  const unsubFleet3d: (() => void)[] = [
    fleetEnabled.subscribe((on) => {
      fleet3dOn = on;
      if (!on && cameraMode === 'fleet') cameraMode = 'free';
      if (viewer) updateFleet3D();
    }),
    allTelemetry.subscribe((v) => { fleet3dTelem = v; if (viewer) updateFleet3D(); }),
    vehicles.subscribe((v) => {
      const wasEmpty = fleet3dKnown.size === 0;
      fleet3dKnown = v;
      fleet3dCount = v.size;
      if (wasEmpty && v.size > 0 && viewer) clearFleet3D();
      if (v.size < 2 && cameraMode === 'fleet') cameraMode = 'free'; // fleet camera needs 2+
      if (viewer) updateFleet3D();
    }),
    activeVehicleId.subscribe((v) => { fleet3dActive = v; if (viewer) updateFleet3D(); }),
    selectedVehicleIds.subscribe((s) => { fleet3dSelected = s; if (viewer) updateFleet3D(); }),
    frameFleetSignal.subscribe((n) => {
      if (n > 0 && viewer && active && (cameraMode === 'free' || cameraMode === 'fleet')) fitFleet3D(true);
    }),
    guidedTargets.subscribe((v) => { fleet3dTargets = v; if (viewer) updateFleet3D(); }),
    vehicleHomes.subscribe((v) => { fleet3dHomes = v; if (viewer) updateFleet3D(); }),
    arduMissionsByVehicle.subscribe((v) => { fleet3dMissions = v; if (viewer) updateFleet3D(); }),
    guidedActive.subscribe(() => { if (viewer) updateFleet3D(); }),
  ];

  function radarPickId(windowPos: Cesium.Cartesian2): string | null {
    if (!viewer) return null;
    const picked = viewer.scene.pick(windowPos);
    const ent = picked?.id;
    return ent instanceof Cesium.Entity ? (radar3dEntityIds.get(ent) ?? null) : null;
  }

  /** Update the contact model (position/orientation/colour/size) — cheap, no geometry rebuild. Skipped
   *  when nothing relevant changed (the snapshot fires up to 5 Hz; most contacts are unchanged). */
  function syncRadarModel(rec: Radar3dRec) {
    const e = rec.entities[0];
    if (!e.model) return;
    const sig = `${rec.lat.toFixed(6)},${rec.lon.toFixed(6)},${rec.contactEll.toFixed(1)},${rec.headingDeg ?? 'x'},${rec.color.toCssColorString()},${rec.selected},${rec.hideRadiusM},${rec.altM},${rec.callsign}`;
    if (sig === rec.modelSig && !rec.selected) return; // selected re-syncs every poll for the live distance/bearing label
    rec.modelSig = sig;
    const pos = Cesium.Cartesian3.fromDegrees(rec.lon, rec.lat, rec.contactEll);
    e.position = new SwitchPosition(pos);
    e.orientation = new Cesium.ConstantProperty(uavOrientation(pos, rec.headingDeg ?? 0, 0, 0));
    e.model.color = new Cesium.ConstantProperty(rec.color);
    e.model.minimumPixelSize = new Cesium.ConstantProperty(rec.selected ? RADAR_MODEL_MIN_PX * 1.3 : RADAR_MODEL_MIN_PX);
    e.model.silhouetteColor = new Cesium.ConstantProperty(RADAR_CYAN);
    e.model.silhouetteSize = new Cesium.ConstantProperty(rec.selected ? 2 : 0);
    const ddc = new Cesium.ConstantProperty(new Cesium.DistanceDisplayCondition(0, rec.hideRadiusM));
    e.model.distanceDisplayCondition = ddc;
    if (e.label) {
      e.label.text = new Cesium.ConstantProperty(radarLabelText(rec));
      e.label.distanceDisplayCondition = ddc;
    }
  }

  /** Label text: callsign + altitude normally; the full ADS-B readout (like the 2D hover) when selected. */
  function radarLabelText(rec: Radar3dRec): string {
    if (!rec.selected) {
      return `${rec.callsign}\n${formatConverted(convertAltitude(rec.altM, hudAltUnit), 0)}`;
    }
    const ui = get(settings).interface;
    const alt = formatConverted(convertAltitude(rec.altM, ui.altitudeUnit), 0);
    const spd = rec.groundSpeedMs == null ? '—' : formatConverted(convertSpeed(rec.groundSpeedMs, ui.speedUnit), speedDigits(ui.speedUnit));
    let vs = '';
    if (rec.verticalSpeedMs != null && Math.abs(rec.verticalSpeedMs) >= 0.5) {
      const a = formatConverted(convertVerticalSpeed(Math.abs(rec.verticalSpeedMs), ui.verticalSpeedUnit), 1);
      vs = ` ${rec.verticalSpeedMs > 0 ? '▲' : '▼'}${a}`;
    }
    let dist = '—';
    let brg = '—';
    if (radarReference) {
      const d = haversineDistance(radarReference.lat, radarReference.lon, rec.lat, rec.lon);
      dist = formatConverted(convertDistance(d, ui.distanceUnit), d < 10000 ? 1 : 0);
      brg = `${Math.round(bearing(radarReference.lat, radarReference.lon, rec.lat, rec.lon))}°`;
    }
    return `${rec.callsign}\n${alt}${vs}\n${spd} · ${dist} · ${brg}`;
  }

  /** Update the ground projection (drop-line + filled circle + heading arrow). Solid materials reassigned
   *  per poll do NOT blink (only the dash material did). */
  function syncRadarGround(rec: Radar3dRec) {
    // Skip when nothing relevant changed: the snapshot fires at the (1 Hz) receiver poll rate, and
    // re-touching a contact's ground geometry every snapshot — even unchanged — flashes the line.
    const sig = `${rec.lat.toFixed(6)},${rec.lon.toFixed(6)},${Math.round(rec.contactEll)},${rec.headingDeg ?? 'x'},${rec.showGround},${rec.selected},${rec.color.toCssColorString()},${rec.hideRadiusM},${rec.alertLevel ?? 'n'}`;
    if (sig === rec.groundSig) return;
    rec.groundSig = sig;
    const [, dropBg, drop, circle, arrow] = rec.entities;
    // FormationFlight: just the model + a thin SOLID drop-line in the state colour (no dashed backing,
    // no ground circle, no heading arrow) — visually distinct from ADS-B.
    const isFf = rec.modelClass === 'ff';
    const ddc = new Cesium.ConstantProperty(new Cesium.DistanceDisplayCondition(0, rec.hideRadiusM));
    const top = Cesium.Cartesian3.fromDegrees(rec.lon, rec.lat, rec.contactEll);
    // Drop straight down well below the surface; the terrain depth test clips it at the ground — so we
    // never need a (synchronous, slow) terrain-height sample per contact.
    const bot = Cesium.Cartesian3.fromDegrees(rec.lon, rec.lat, rec.contactEll - DROP_DEPTH_M);
    if (dropBg.polyline) {
      dropBg.polyline.positions = new Cesium.ConstantProperty([top, bot]);
      dropBg.polyline.distanceDisplayCondition = ddc;
    }
    dropBg.show = rec.showGround && !isFf;
    if (drop.polyline) {
      drop.polyline.positions = new Cesium.ConstantProperty([top, bot]);
      if (isFf) {
        // Thin solid line in the state colour (no dashes); reassigning a SOLID material doesn't blink.
        drop.polyline.material = new Cesium.ColorMaterialProperty((rec.selected ? RADAR_CYAN : rec.color).withAlpha(0.95));
        drop.polyline.width = new Cesium.ConstantProperty(1.6);
      } else {
        // ADS-B: dashed, colour updated IN PLACE (no material replace → no blink), only when it changed.
        const desired = (rec.selected ? RADAR_CYAN : rec.color).withAlpha(0.95);
        if (rec.dropColorCP && (!rec.dropColor || !Cesium.Color.equals(rec.dropColor, desired))) {
          rec.dropColor = desired;
          rec.dropColorCP.setValue(desired);
        }
        drop.polyline.width = new Cesium.ConstantProperty(2);
      }
      drop.polyline.distanceDisplayCondition = ddc;
    }
    drop.show = rec.showGround;
    circle.position = new Cesium.ConstantPositionProperty(Cesium.Cartesian3.fromDegrees(rec.lon, rec.lat));
    if (circle.ellipse && !isFf) {
      if (rec.alertLevel) {
        // Alerting: the whole 1 km collision blob pulses — red (warning) / yellow (caution). It's exactly
        // R_cpa, so it reads as the "never enter" zone, unmissable from afar.
        const base = rec.alertLevel === 'warning' ? RADAR_ALERT_RED : RADAR_ALERT_YELLOW;
        circle.ellipse.material = new Cesium.ColorMaterialProperty(
          new Cesium.CallbackProperty(() => base.withAlpha(0.3 + 0.45 * alertPulse01()), false),
        );
        circle.ellipse.outline = new Cesium.ConstantProperty(false);
      } else {
        circle.ellipse.material = new Cesium.ColorMaterialProperty(rec.color.brighten(0.45, new Cesium.Color()).withAlpha(0.5));
        circle.ellipse.outline = new Cesium.ConstantProperty(rec.selected);
      }
      circle.ellipse.distanceDisplayCondition = ddc;
    }
    circle.show = !isFf && (rec.showGround || rec.alertLevel != null);
    if (arrow.polyline && !isFf) {
      const a = radarLocalPositions(rec.lon, rec.lat, ARROW_POLY, CIRCLE_RADIUS_M * 0.9, rec.headingDeg);
      a.push(a[0]); // close the outline
      arrow.polyline.positions = new Cesium.ConstantProperty(a);
      arrow.polyline.material = new Cesium.ColorMaterialProperty((rec.selected ? RADAR_CYAN : Cesium.Color.BLACK).withAlpha(0.9));
      arrow.polyline.distanceDisplayCondition = ddc;
    }
    arrow.show = !isFf && rec.showGround && rec.headingDeg != null;
  }

  function syncRec(rec: Radar3dRec) {
    if (rec.entities.length === 0) return; // still queued for creation — will sync on create
    syncRadarModel(rec);
    syncRadarGround(rec);
  }

  /** Rebuild the obstacle columns from the aero snapshot (on data / visibility change, not per frame). Each
   *  column sits absolutely on a sample of Cesium's own terrain (geoid-independent); RELATIVE_TO_GROUND
   *  drifts where the terrain under it isn't loaded. */
  async function updateObstacles3D() {
    if (!viewer) return;
    const gen = ++obstacle3dGen;
    const clear = () => {
      for (const e of obstacle3dEntities) viewer!.entities.remove(e);
      obstacle3dEntities.length = 0;
      if (obstacle3dAxes) { viewer!.scene.primitives.remove(obstacle3dAxes); obstacle3dAxes = undefined; }
      viewer!.scene.requestRender();
    };

    const air = get(settings).airspace;
    // Skip the (terrain-sampling) build while the 3D view is hidden — the activation effect rebuilds on
    // re-entry. `active` is the only inexpensive gate that matters here.
    if (!active || !air.enabled || !air.layers.obstacles.d3) { clear(); return; }

    let obstacles = get(aeroData).obstacles;
    if (obstacles.length === 0) { clear(); return; }

    // Horizontal sight-line limit: only obstacles within reach of the cull centre. Keeps the scene to
    // nearby hazards and bounds the terrain-sampling cost.
    const ref = aeroCullCentre();
    if (!ref) return;
    aeroRefGround = ref;
    const maxM = aeroReachM(air.obstacleDistanceKm * 1000);
    obstacles = obstacles
      .map((p) => ({ p, d: haversineDistance(ref.lat, ref.lon, p.lat, p.lon) }))
      .filter((x) => x.d <= maxM)
      .sort((a, b) => a.d - b.d)
      .slice(0, OBSTACLE_3D_MAX)
      .map((x) => x.p);
    if (obstacles.length === 0) { clear(); return; }

    // Sample the real terrain height (above the ellipsoid) at every obstacle in one batched call.
    let groundEll: (number | undefined)[] = [];
    const tp = viewer.scene.terrainProvider;
    if (tp && !(tp instanceof Cesium.EllipsoidTerrainProvider)) {
      try {
        const carto = obstacles.map((p) => Cesium.Cartographic.fromDegrees(p.lon, p.lat));
        const sampled = await Cesium.sampleTerrainMostDetailed(tp, carto);
        groundEll = sampled.map((c) => c.height);
      } catch (e) {
        console.warn("[Map3D] obstacle terrain sample failed", e);
      }
    }
    if (gen !== obstacle3dGen || !viewer || viewer.isDestroyed()) return; // superseded: the newer run owns the scene's set

    // Surveyed height → orange; estimated (height-less) → yellow. Half opaque: they must read through an airspace hull.
    const fillKnown = Cesium.Color.fromCssColorString("#e8740c").withAlpha(0.5);
    const outlineKnown = Cesium.Color.fromCssColorString("#ff9a2e").withAlpha(0.95);
    const fillEst = Cesium.Color.fromCssColorString("#ffd24a").withAlpha(0.5);
    const outlineEst = Cesium.Color.fromCssColorString("#ffd24a").withAlpha(0.95);
    const fresh: Cesium.Entity.ConstructorOptions[] = [];
    const axes: Cesium.GeometryInstance[] = [];
    for (let i = 0; i < obstacles.length; i++) {
      const p = obstacles[i];
      const estimated = p.heightM == null; // no surveyed AGL height → typed default, drawn distinctly
      const h = p.heightM ?? (p.subtype === "Wind Turbine" ? OBSTACLE_3D_TURBINE_H : OBSTACLE_3D_DEFAULT_H);
      const ellipse: Cesium.EllipseGraphics.ConstructorOptions = {
        semiMinorAxis: OBSTACLE_3D_RADIUS_M,
        semiMajorAxis: OBSTACLE_3D_RADIUS_M,
        material: estimated ? fillEst : fillKnown,
        outline: true,
        outlineColor: estimated ? outlineEst : outlineKnown,
        numberOfVerticalLines: 4,
      };
      // No world terrain at all → the globe is the ellipsoid, so 0 is the real ground there.
      const base = groundEll[i] ?? (worldTerrainRequested ? undefined : 0);
      if (base != null && isFinite(base)) {
        ellipse.height = base; // absolute ellipsoidal ground from the terrain sample
        ellipse.extrudedHeight = base + h;
        axes.push(new Cesium.GeometryInstance({
          geometry: new Cesium.PolylineGeometry({
            positions: [Cesium.Cartesian3.fromDegrees(p.lon, p.lat, base), Cesium.Cartesian3.fromDegrees(p.lon, p.lat, base + h)],
            width: OBSTACLE_3D_AXIS_PX, arcType: Cesium.ArcType.NONE, vertexFormat: Cesium.PolylineColorAppearance.VERTEX_FORMAT,
          }),
          attributes: { color: Cesium.ColorGeometryInstanceAttribute.fromColor(estimated ? outlineEst : outlineKnown) },
        }));
      } else {
        // Terrain not ready / sample failed → clamp to ground as a fallback so it still shows.
        ellipse.height = 0;
        ellipse.heightReference = Cesium.HeightReference.RELATIVE_TO_GROUND;
        ellipse.extrudedHeight = h;
        ellipse.extrudedHeightReference = Cesium.HeightReference.RELATIVE_TO_GROUND;
      }
      fresh.push({ position: Cesium.Cartesian3.fromDegrees(p.lon, p.lat), ellipse });
    }
    // Swap in one tick: Cesium's geometry batch keeps drawing its old primitive until the rebuilt one is ready.
    viewer.entities.suspendEvents();
    for (const e of obstacle3dEntities) viewer.entities.remove(e);
    obstacle3dEntities.length = 0;
    for (const o of fresh) obstacle3dEntities.push(viewer.entities.add(o));
    viewer.entities.resumeEvents();
    if (obstacle3dAxes) viewer.scene.primitives.remove(obstacle3dAxes);
    obstacle3dAxes = axes.length === 0 ? undefined : viewer.scene.primitives.add(new Cesium.Primitive({
      geometryInstances: axes,
      appearance: new Cesium.PolylineColorAppearance({ translucent: true }),
      allowPicking: false, asynchronous: false,
    }));
    viewer.scene.requestRender();
  }

  /** Vertices of a closed ring where the outline turns by more than AIRSPACE_3D_CORNER_DEG; none when there
   *  are more than AIRSPACE_3D_CORNER_MAX of them. */
  function airspaceRingCorners(ring: [number, number][]): [number, number][] {
    const n = ring.length - 1; // closed: ring[n] == ring[0]
    if (n < 3) return [];
    const mLon = Math.cos((ring[0][1] * Math.PI) / 180);
    const minCos = Math.cos((AIRSPACE_3D_CORNER_DEG * Math.PI) / 180);
    const out: [number, number][] = [];
    for (let k = 0; k < n; k++) {
      const p = ring[(k - 1 + n) % n], c = ring[k], q = ring[k + 1];
      const ux = (c[0] - p[0]) * mLon, uy = c[1] - p[1];
      const vx = (q[0] - c[0]) * mLon, vy = q[1] - c[1];
      const lu = Math.hypot(ux, uy), lv = Math.hypot(vx, vy);
      if (lu === 0 || lv === 0) continue;
      if ((ux * vx + uy * vy) / (lu * lv) < minCos) out.push(c);
      if (out.length > AIRSPACE_3D_CORNER_MAX) return [];
    }
    return out;
  }

  function airspaceCentre(a: Airspace): { lat: number; lon: number } | null {
    let s = 90, nth = -90, w = 180, e = -180;
    for (const ring of a.outlines) for (const [lon, lat] of ring) {
      if (lat < s) s = lat;
      if (lat > nth) nth = lat;
      if (lon < w) w = lon;
      if (lon > e) e = lon;
    }
    return s > nth ? null : { lat: (s + nth) / 2, lon: (w + e) / 2 };
  }

  /** Bounding-box diagonal (km) of an airspace — used to skip rendering country-sized airspaces. */
  function airspaceMaxExtentKm(a: Airspace): number {
    let minLat = 90, maxLat = -90, minLon = 180, maxLon = -180;
    for (const ring of a.outlines) {
      for (const [lon, lat] of ring) {
        if (lat < minLat) minLat = lat; if (lat > maxLat) maxLat = lat;
        if (lon < minLon) minLon = lon; if (lon > maxLon) maxLon = lon;
      }
    }
    return haversineDistance(minLat, minLon, maxLat, maxLon) / 1000;
  }

  /** Ellipsoidal height (m) for an airspace altitude limit. GND → terrain; MSL/STD(FL) → value + geoid. */
  function limitEll(lim: AltLimit, groundEll: number): number {
    return lim.datum === "gnd" ? groundEll + lim.valueM : lim.valueM + geoidOffset;
  }

  /** Rebuild the airspace volumes around the cull centre: those it is inside or within airspaceRangeM() of the
   *  boundary, the nearest AIRSPACE_3D_MAX. FIR / UIR and unclassified skipped; the selected one is drawn
   *  regardless, like in 2D. */
  async function updateAirspaces3D() {
    if (!viewer) return;
    const gen = ++airspace3dGen;
    const clear = () => {
      for (const p of airspace3dPrimitives) viewer!.scene.primitives.remove(p); // remove() also destroys
      airspace3dPrimitives.length = 0;
      viewer!.scene.requestRender();
    };
    const publish = (candidates: number, drawn: number, selDrawn: boolean) => {
      if (!import.meta.env.DEV) return;
      aeroDebug3d.update((d) => ({
        ...d, candidates, drawn, capped: Math.max(0, candidates - AIRSPACE_3D_MAX),
        selected: get(aeroSelected) == null ? 'none' : selDrawn ? 'drawn' : 'not drawn',
      }));
    };

    const air = get(settings).airspace;
    if (!active || !air.enabled) { clear(); publish(0, 0, false); return; }
    const all = get(aeroData).airspaces;
    const selId = get(aeroSelected);
    const selected = selId != null ? all.find((a) => a.id === selId) : undefined;

    // Culling / which airspaces to show follows the cull centre...
    const ref = aeroCullCentre();
    // ...but the patterned "nearest wall" is relative to the UAV (or GCS), not the camera. No real reference →
    // no wall (never fall back to the camera — misleading walls); a fake position fed through a connected FC
    // arrives as telemetry and counts.
    const uavRef = radarReference ?? uavLatLon;
    const near: { a: Airspace; key: number }[] = [];
    const rangeM = airspaceRangeM();
    airspaceRangeBuilt = rangeM;
    if (ref) {
      aeroRefGround = ref;
      // Ensure the geoid offset is known for this region (kept once; rebuild when it resolves).
      if (!geoidComputed && (air.layers.airspaces.d3 || selected)) {
        void computeGeoidOnce(ref.lat, ref.lon).then((ok) => { if (ok) updateAirspaces3D(); });
      }
      if (air.layers.airspaces.d3) {
        for (const a of all) {
          if (a === selected || isAirspaceHidden(a) || !airspaceIsRelevant(a)) continue; // FIR/UIR + unclassified clutter
          const d = airspaceBoundaryM(a, ref.lat, ref.lon);
          const inside = airspaceContainsPoint(a, ref.lat, ref.lon);
          // Inside counts only for reasonably-sized airspaces — never country-sized upper air / CTAs.
          if (d > rangeM && !(inside && airspaceMaxExtentKm(a) <= AIRSPACE_3D_MAX_EXTENT_KM)) continue;
          near.push({ a, key: inside ? 0 : d });
        }
        near.sort((x, y) => x.key - y.key);
      }
    }
    const relevant = near.slice(0, AIRSPACE_3D_MAX).map((x) => x.a);
    if (selected) relevant.unshift(selected);
    if (relevant.length === 0) { clear(); publish(0, 0, false); return; }

    // Sample terrain once per airspace (first-ring centroid) for GND-referenced floors/ceilings.
    const centroids = relevant.map((a) => {
      const ring = a.outlines[0] ?? [];
      let sx = 0, sy = 0;
      for (const [lon, lat] of ring) { sx += lon; sy += lat; }
      const n = Math.max(1, ring.length);
      return Cesium.Cartographic.fromDegrees(sx / n, sy / n);
    });
    let groundEll: number[] = centroids.map(() => 0);
    const tp = viewer.scene.terrainProvider;
    if (tp && !(tp instanceof Cesium.EllipsoidTerrainProvider)) {
      try {
        const sampled = await Cesium.sampleTerrainMostDetailed(tp, centroids);
        groundEll = sampled.map((c) => (isFinite(c.height) ? c.height : 0));
      } catch (e) {
        console.warn("[Map3D] airspace terrain sample failed", e);
      }
    }
    if (gen !== airspace3dGen || !viewer || viewer.isDestroyed()) return; // superseded: the newer run owns the scene's set

    // Raw primitives with allowPicking:false: a click on a volume counts as the bare globe and clears the
    // selection. Only the boundary section facing the UAV / GCS is patterned (approach reference).
    const polyVF = Cesium.PerInstanceColorAppearance.VERTEX_FORMAT;
    const wallVF = Cesium.MaterialAppearance.MaterialSupport.TEXTURED.vertexFormat;
    const built: Cesium.Primitive[] = [];
    const addPrim = (prim: Cesium.Primitive) => { built.push(prim); };
    // Outlines: floor + ceiling ring and the vertical corner edges, batched into one primitive per look.
    const lineVF = Cesium.PolylineColorAppearance.VERTEX_FORMAT;
    const glowVF = Cesium.PolylineMaterialAppearance.VERTEX_FORMAT;
    const lines: Cesium.GeometryInstance[] = [];
    const selGlow: Cesium.GeometryInstance[] = [];
    let selColor: Cesium.Color | undefined;
    const addOutline = (out: Cesium.GeometryInstance[], ring: [number, number][], floor: number, ceil: number,
      width: number, vertexFormat: Cesium.VertexFormat, color?: Cesium.Color) => {
      const attributes = color ? { color: Cesium.ColorGeometryInstanceAttribute.fromColor(color) } : undefined;
      const line = (positions: Cesium.Cartesian3[], arcType: Cesium.ArcType) => out.push(new Cesium.GeometryInstance({
        geometry: new Cesium.PolylineGeometry({ positions, width, vertexFormat, arcType }), attributes,
      }));
      // Geodesic like the hull's own edges, so the rings sit on it over long edges.
      const at = (h: number) => Cesium.Cartesian3.fromDegreesArrayHeights(ring.flatMap(([lon, lat]) => [lon, lat, h]));
      line(at(floor), Cesium.ArcType.GEODESIC);
      line(at(ceil), Cesium.ArcType.GEODESIC);
      for (const [lon, lat] of airspaceRingCorners(ring)) {
        line([Cesium.Cartesian3.fromDegrees(lon, lat, floor), Cesium.Cartesian3.fromDegrees(lon, lat, ceil)], Cesium.ArcType.NONE);
      }
    };

    let drawnCount = 0, selDrawn = false;
    for (let i = 0; i < relevant.length; i++) {
      const a = relevant[i];
      const isSel = a === selected;
      const g = groundEll[i];
      const floor = limitEll(a.lower, g);
      const ceil = limitEll(a.upper, g);
      if (!(ceil > floor)) continue; // bad/degenerate altitude band
      drawnCount++;
      if (isSel) selDrawn = true;
      const col = Cesium.Color.fromCssColorString(airspaceStyle(a).color);

      for (const raw of a.outlines) {
        if (raw.length < 3) continue;
        const first = raw[0], last = raw[raw.length - 1];
        const ring = first[0] === last[0] && first[1] === last[1] ? raw : [...raw, first];
        // Faint hull (no pattern) so the airspace extent is just visible; none for a selected FIR / UIR.
        if (!isSel || !isAirspaceHidden(a)) {
          const geometry = new Cesium.PolygonGeometry({
            polygonHierarchy: new Cesium.PolygonHierarchy(ring.map(([lon, lat]) => Cesium.Cartesian3.fromDegrees(lon, lat))),
            height: floor, extrudedHeight: ceil, perPositionHeight: false, vertexFormat: polyVF,
          });
          addPrim(new Cesium.Primitive({
            geometryInstances: new Cesium.GeometryInstance({
              geometry,
              attributes: { color: Cesium.ColorGeometryInstanceAttribute.fromColor(col.withAlpha(isSel ? AIRSPACE_3D_SEL_HULL_ALPHA : AIRSPACE_3D_HULL_ALPHA)) },
            }),
            appearance: new Cesium.PerInstanceColorAppearance({ translucent: true, closed: false }),
            allowPicking: false, asynchronous: false,
          }));
        }
        if (isSel) {
          selColor = col;
          addOutline(selGlow, ring, floor, ceil, AIRSPACE_3D_SEL_GLOW_PX, glowVF);
        } else {
          addOutline(lines, ring, floor, ceil, AIRSPACE_3D_LINE_PX, lineVF, col.withAlpha(AIRSPACE_3D_LINE_ALPHA));
        }
      }

      // Patterned "facing" walls = approach reference: an edge faces the UAV when its foot of perpendicular falls
      // within the edge (t∈[0,1]) AND the UAV is on its OUTWARD side (else the back wall matches too). Plus one
      // neighbour each side; past every edge (a corner) → the single nearest. No UAV/GCS reference → hull only.
      if (uavRef && !(isSel && isAirspaceHidden(a))) {
      const mLat = 111320, mLon = 111320 * Math.cos((uavRef.lat * Math.PI) / 180);
      const walls: Cesium.GeometryInstance[] = [];
      for (const ring of a.outlines) {
        const ec = ring.length - 1; // edge count (closed ring: ring[ec] == ring[0])
        if (ec < 1) continue;
        // Ring centroid in UAV-local metres (UAV at origin), to orient each edge's outward normal.
        let cx = 0, cy = 0;
        for (let k = 0; k < ec; k++) { cx += (ring[k][0] - uavRef.lon) * mLon; cy += (ring[k][1] - uavRef.lat) * mLat; }
        cx /= ec; cy /= ec;
        const facing: boolean[] = new Array(ec).fill(false);
        let anyFacing = false, nearest = 0, nearestD = Number.POSITIVE_INFINITY;
        for (let k = 0; k < ec; k++) {
          const p1 = ring[k], p2 = ring[k + 1];
          const ax = (p1[0] - uavRef.lon) * mLon, ay = (p1[1] - uavRef.lat) * mLat; // UAV at origin
          const bx = (p2[0] - uavRef.lon) * mLon, by = (p2[1] - uavRef.lat) * mLat;
          const dx = bx - ax, dy = by - ay, len2 = dx * dx + dy * dy;
          const t = len2 > 0 ? -(ax * dx + ay * dy) / len2 : 0; // projection param (unclamped)
          // Outward normal (perpendicular to the edge, pointing away from the centroid).
          const mx = (ax + bx) / 2, my = (ay + by) / 2;
          let nx = -dy, ny = dx;
          if (nx * (mx - cx) + ny * (my - cy) < 0) { nx = -nx; ny = -ny; }
          const outward = mx * nx + my * ny < 0; // UAV(origin) on the outward side: (−mid)·n > 0
          if (t >= 0 && t <= 1 && outward) { facing[k] = true; anyFacing = true; }
          const tc = Math.max(0, Math.min(1, t));
          const d = Math.hypot(ax + tc * dx, ay + tc * dy);
          if (d < nearestD) { nearestD = d; nearest = k; }
        }
        if (!anyFacing) facing[nearest] = true; // corner / inside: UAV not outward of any edge → nearest
        const draw = facing.slice();
        for (let k = 0; k < ec; k++) if (facing[k]) { draw[(k - 1 + ec) % ec] = true; draw[(k + 1) % ec] = true; }
        for (let k = 0; k < ec; k++) {
          if (!draw[k]) continue;
          const p1 = ring[k], p2 = ring[k + 1];
          walls.push(new Cesium.GeometryInstance({
            geometry: Cesium.WallGeometry.fromConstantHeights({
              positions: [Cesium.Cartesian3.fromDegrees(p1[0], p1[1]), Cesium.Cartesian3.fromDegrees(p2[0], p2[1])],
              minimumHeight: floor, maximumHeight: ceil, vertexFormat: wallVF,
            }),
          }));
        }
      }
      if (walls.length) {
        const mat = Cesium.Material.fromType("Grid", {
          color: col.withAlpha(0.55),
          cellAlpha: 0.1,
          lineCount: new Cesium.Cartesian2(6, 4),
          lineThickness: new Cesium.Cartesian2(1.4, 1.4),
        });
        addPrim(new Cesium.Primitive({
          geometryInstances: walls,
          appearance: new Cesium.MaterialAppearance({ material: mat, translucent: true }),
          allowPicking: false, asynchronous: false,
        }));
      }
      } // if (uavRef)
    }
    if (lines.length) {
      addPrim(new Cesium.Primitive({
        geometryInstances: lines,
        appearance: new Cesium.PolylineColorAppearance({ translucent: true }),
        allowPicking: false, asynchronous: false,
      }));
    }
    // Selected: Cesium's glow line, white-hot centre fading out in the airspace colour. No solid core on
    // top: the glow is translucent and would cover an opaque core.
    if (selGlow.length && selColor) {
      addPrim(new Cesium.Primitive({
        geometryInstances: selGlow,
        appearance: new Cesium.PolylineMaterialAppearance({
          material: Cesium.Material.fromType(Cesium.Material.PolylineGlowType, { color: selColor, glowPower: AIRSPACE_3D_SEL_GLOW_POWER }),
        }),
        allowPicking: false, asynchronous: false,
      }));
    }
    // Swap in one synchronous step: no frame without volumes (asynchronous:false → drawn in their first frame).
    for (const p of airspace3dPrimitives) viewer.scene.primitives.remove(p); // remove() also destroys
    airspace3dPrimitives.length = 0;
    for (const p of built) { viewer.scene.primitives.add(p); airspace3dPrimitives.push(p); }
    viewer.scene.requestRender();
    publish(near.length, drawnCount, selDrawn);
  }

  /** An airspace asked for from the panel: free look flies it into view, orbit turns towards it, the
   *  camera modes that follow the aircraft keep their view. */
  function focusAirspace3D(id: string) {
    if (!viewer || !active) return;
    aeroFocusGen3d++;
    searchJumpGen3d++; // the newest positioning request wins over a search jump still waiting for its height
    const a = get(aeroData).airspaces.find((x) => x.id === id);
    if (!a) return;
    if (cameraMode === "free") flyToAirspace3D(a);
    else if (cameraMode === "orbit") {
      const sphere = airspaceSphere(a);
      if (sphere) turnOrbitTowards(sphere);
    }
  }

  /** An obstacle / airfield asked for from the panel, like an airspace: free look flies there at about the
   *  2D map's view, orbit turns towards it. Aimed at the middle of an obstacle of known height. */
  async function focusPoint3D(lat: number, lon: number) {
    if (!viewer || !active || (cameraMode !== "free" && cameraMode !== "orbit")) return;
    const gen = ++aeroFocusGen3d;
    searchJumpGen3d++;
    const obstacle = get(aeroData).obstacles.find((p) => p.lat === lat && p.lon === lon);
    const ground = await groundHeightAt(lat, lon);
    if (gen !== aeroFocusGen3d || !viewer || viewer.isDestroyed() || !active) return;
    const target = Cesium.Cartesian3.fromDegrees(lon, lat, ground + (obstacle?.heightM ?? 0) / 2);
    if (cameraMode === "free") {
      stopEntityTracking();
      pendingUavJump3d = false; // the latest positioning intent
      // Range at which the view is POINT_FOCUS_VIEW_M wide at the point (horizontal width, unaffected by the pitch).
      const range = POINT_FOCUS_VIEW_M / 2 / Math.tan(halfFov().h);
      viewer.camera.flyToBoundingSphere(new Cesium.BoundingSphere(target, 0), {
        duration: 1.2,
        offset: new Cesium.HeadingPitchRange(viewer.camera.heading, Cesium.Math.toRadians(-45), range),
      });
    } else if (cameraMode === "orbit") {
      turnOrbitTowards(new Cesium.BoundingSphere(target, POINT_ORBIT_RADIUS_M));
    }
  }

  /** Bounding sphere of the airspace's outline at mid height between floor and ceiling. */
  function airspaceSphere(a: Airspace): Cesium.BoundingSphere | null {
    const c = airspaceCentre(a);
    if (!c || !viewer) return null;
    const ground = viewer.scene.globe.getHeight(Cesium.Cartographic.fromDegrees(c.lon, c.lat)) ?? 0;
    const floor = limitEll(a.lower, ground);
    const mid = (floor + Math.max(floor, limitEll(a.upper, ground))) / 2;
    return Cesium.BoundingSphere.fromPoints(a.outlines.flat().map(([lon, lat]) => Cesium.Cartesian3.fromDegrees(lon, lat, mid)));
  }

  function flyToAirspace3D(a: Airspace) {
    if (!viewer) return;
    const sphere = airspaceSphere(a);
    if (!sphere) return;
    stopEntityTracking();
    pendingUavJump3d = false; // the latest positioning intent
    viewer.camera.flyToBoundingSphere(sphere, {
      duration: 1.2,
      offset: new Cesium.HeadingPitchRange(viewer.camera.heading, Cesium.Math.toRadians(-45), 0), // range 0 = fit
    });
  }

  type OrbitView = { heading: number; pitch: number; range: number };
  const orbitScratchEnu = new Cesium.Matrix4();
  const orbitScratchInv = new Cesium.Matrix4();
  const orbitScratchVec = new Cesium.Cartesian3();
  /** The camera's heading / pitch / range as lookAt(center) takes them. camera.heading / pitch are measured
   *  in the ENU frame of the CAMERA, so feeding them back into lookAt creeps by range / earth radius a frame. */
  function orbitViewAt(center: Cesium.Cartesian3): OrbitView {
    const cam = viewer!.camera;
    const inv = Cesium.Matrix4.inverseTransformation(Cesium.Transforms.eastNorthUpToFixedFrame(center, undefined, orbitScratchEnu), orbitScratchInv);
    const l = Cesium.Matrix4.multiplyByPointAsVector(inv, Cesium.Cartesian3.subtract(center, cam.positionWC, orbitScratchVec), orbitScratchVec);
    const range = Cesium.Cartesian3.magnitude(l);
    const horiz = Math.hypot(l.x, l.y);
    if (!(range > 0) || horiz < range * 1e-6) return { heading: cam.heading, pitch: cam.pitch, range }; // straight down
    return { heading: Cesium.Math.zeroToTwoPi(Math.atan2(l.x, l.y)), pitch: Math.atan2(l.z, horiz), range };
  }
  const wrapPi = (x: number) => ((x % Cesium.Math.TWO_PI) + 3 * Math.PI) % Cesium.Math.TWO_PI - Math.PI;
  function sameOrbitView(a: OrbitView, b: OrbitView, withPitch: boolean): boolean {
    return Math.abs(wrapPi(a.heading - b.heading)) < 0.02 && Math.abs(a.range / b.range - 1) < 0.03
      && (!withPitch || Math.abs(a.pitch - b.pitch) < 0.05);
  }

  /** Half the horizontal and vertical field of view (rad); Cesium's 60° default until the frustum is set up. */
  function halfFov(): { h: number; v: number } {
    const f = viewer?.camera.frustum;
    if (f instanceof Cesium.PerspectiveFrustum) {
      try {
        const fy = f.fovy, ar = f.aspectRatio;
        if (fy !== undefined && ar !== undefined && isFinite(fy) && fy > 0 && ar > 0) {
          return { h: Math.atan(Math.tan(fy / 2) * ar), v: fy / 2 };
        }
      } catch { /* frustum not set up yet */ }
    }
    return { h: Math.PI / 6, v: Math.PI / 6 };
  }

  /** Orbit view that looks past the aircraft at the whole sphere: a little above the line to it, never
   *  steeper than ORBIT_AIRSPACE_MIN_PITCH_DEG, range from the default orbit range up to the cap. */
  function orbitAirspaceTarget(sphere: Cesium.BoundingSphere, cur: OrbitView): OrbitView {
    const inv = Cesium.Matrix4.inverseTransformation(Cesium.Transforms.eastNorthUpToFixedFrame(orbitCenter, undefined, orbitScratchEnu), orbitScratchInv);
    const c = Cesium.Matrix4.multiplyByPoint(inv, sphere.center, new Cesium.Cartesian3());
    const horiz = Math.hypot(c.x, c.y);
    const heading = horiz > 1 ? Math.atan2(c.x, c.y) : cur.heading;
    const lift = Cesium.Math.toRadians(ORBIT_TARGET_LIFT_DEG);
    const pitch = Math.min(-lift, Math.max(Cesium.Math.toRadians(ORBIT_AIRSPACE_MIN_PITCH_DEG), Math.atan2(c.z, horiz) - lift));
    const dir = new Cesium.Cartesian3(Math.sin(heading) * Math.cos(pitch), Math.cos(heading) * Math.cos(pitch), Math.sin(pitch));
    // Half of the narrower field of view, with a margin (the phone inset shifts the frustum).
    const fov = halfFov();
    const half = Math.min(fov.h, fov.v) * 0.9;
    const v = new Cesium.Cartesian3();
    const fits = (r: number) => {
      Cesium.Cartesian3.add(c, Cesium.Cartesian3.multiplyByScalar(dir, r, v), v); // centre seen from the camera
      const d = Cesium.Cartesian3.magnitude(v);
      if (d <= sphere.radius) return false;
      const off = Math.acos(Math.min(1, Math.max(-1, Cesium.Cartesian3.dot(v, dir) / d)));
      return off + Math.asin(sphere.radius / d) <= half;
    };
    let range = LOCK_ORBIT_RANGE;
    while (range < ORBIT_AIRSPACE_MAX_RANGE_M && !fits(range)) range = Math.min(ORBIT_AIRSPACE_MAX_RANGE_M, range * 1.08);
    return { heading, pitch, range };
  }

  /** Animates the orbit camera to `to` (the orbit loop keeps whatever is set). A change of heading or range
   *  between its own frames is the user's hand: the remembered view is dropped. */
  function animateOrbitView(to: OrbitView, done: () => void) {
    if (!viewer) return;
    if (orbitTurnRaf) cancelAnimationFrame(orbitTurnRaf);
    const from = orbitViewAt(orbitCenter);
    const dH = wrapPi(to.heading - from.heading);
    const t0 = performance.now();
    let last = from;
    const step = (t: number) => {
      orbitTurnRaf = 0;
      if (!viewer || viewer.isDestroyed() || !active || cameraMode !== "orbit") return;
      if (!sameOrbitView(orbitViewAt(orbitCenter), last, false)) { dropOrbitAirspaceView(); return; }
      const k = Math.min(1, Math.max(0, (t - t0) / ORBIT_TURN_MS)); // a frame time can predate t0
      const e = k * k * (3 - 2 * k);
      last = {
        heading: from.heading + dH * e,
        pitch: from.pitch + (to.pitch - from.pitch) * e,
        range: from.range * (to.range / from.range) ** e,
      };
      lockRange = last.range;
      viewer.camera.lookAt(orbitCenter, new Cesium.HeadingPitchRange(last.heading, last.pitch, last.range));
      viewer.scene.requestRender();
      if (k < 1) orbitTurnRaf = requestAnimationFrame(step);
      else done();
    };
    orbitTurnRaf = requestAnimationFrame(step);
  }

  /** Orbit: turn and zoom so the airspace / point lies behind the aircraft. The view before the first turn is
   *  kept for the restore, also across a switch to another airspace or point. */
  function turnOrbitTowards(sphere: Cesium.BoundingSphere) {
    if (!viewer || !orbitInited) return;
    const cur = orbitViewAt(orbitCenter);
    const untouched = orbitTurnRaf !== 0 || (orbitAirspaceHeld != null && sameOrbitView(cur, orbitAirspaceHeld, true));
    if (!orbitAirspaceSaved || !untouched) orbitAirspaceSaved = cur;
    orbitAirspaceHeld = null;
    orbitRangeCap = Math.max(orbitRangeCap, ORBIT_AIRSPACE_MAX_RANGE_M);
    publishOrbitDebug3d();
    animateOrbitView(orbitAirspaceTarget(sphere, cur), () => { orbitAirspaceHeld = orbitViewAt(orbitCenter); });
  }

  /** Deselected / bare-globe click: back to the remembered orbit view, unless the user has moved the camera
   *  since the turn. */
  function restoreOrbitView() {
    const saved = orbitAirspaceSaved;
    if (!saved) return;
    if (!viewer || viewer.isDestroyed() || !active || cameraMode !== "orbit") { dropOrbitAirspaceView(); return; }
    const untouched = orbitTurnRaf !== 0 || (orbitAirspaceHeld != null && sameOrbitView(orbitViewAt(orbitCenter), orbitAirspaceHeld, true));
    if (!untouched) { dropOrbitAirspaceView(); return; }
    orbitAirspaceHeld = null;
    animateOrbitView(saved, dropOrbitAirspaceView);
  }

  /** Forgets the remembered view; the range cap comes down to the current range and ratchets down from there. */
  function dropOrbitAirspaceView() {
    orbitAirspaceSaved = orbitAirspaceHeld = null;
    orbitRangeCap = Math.max(LOCK_ZOOM_MAX, viewer && !viewer.isDestroyed() ? orbitViewAt(orbitCenter).range : lockRange);
    publishOrbitDebug3d();
  }
  /** The user moved the camera away from the view a turn ended on: the remembered view is gone at once. */
  function dropOrbitViewIfMoved(view: OrbitView) {
    if (orbitTurnRaf === 0 && orbitAirspaceHeld && !sameOrbitView(view, orbitAirspaceHeld, true)) dropOrbitAirspaceView();
  }
  /** The raised cap follows a zoom-in down to LOCK_ZOOM_MAX once no airspace view is held, so it never snaps. */
  function ratchetOrbitRangeCap() {
    if (orbitTurnRaf === 0 && !orbitAirspaceSaved && orbitRangeCap > LOCK_ZOOM_MAX) {
      const cap = Math.max(LOCK_ZOOM_MAX, Math.min(orbitRangeCap, lockRange));
      if (cap !== orbitRangeCap) { orbitRangeCap = cap; publishOrbitDebug3d(); }
    }
  }
  function publishOrbitDebug3d() {
    if (!import.meta.env.DEV) return;
    aeroDebug3d.update((d) => ({ ...d, orbitRangeCapM: orbitRangeCap, orbitViewRemembered: orbitAirspaceSaved != null }));
  }

  /** Markers only: OpenAIP has no runway threshold coordinates, so a projected runway would cut through the
   *  airport point. */
  function updateAirports3D() {
    if (!viewer) return;
    const clear = () => {
      for (const e of airport3dEntities.values()) viewer!.entities.remove(e);
      airport3dEntities.clear();
      viewer!.scene.requestRender();
    };

    const air = get(settings).airspace;
    if (!active || !air.enabled || (!air.layers.airports.d3 && !air.layers.rc.d3)) { clear(); return; }

    const ref = aeroCullCentre();
    if (ref) aeroRefGround = ref;
    const data = get(aeroData);
    let airports = [...(air.layers.airports.d3 ? data.airports : []), ...(air.layers.rc.d3 ? data.rcAirfields : [])];
    if (ref) {
      const maxM = aeroReachM(air.airfieldDistanceKm * 1000);
      airports = airports.filter((p) => haversineDistance(ref.lat, ref.lon, p.lat, p.lon) <= maxM);
    }
    if (airports.length === 0) { clear(); return; }

    // Diff against the markers shown: the ones still in range stay untouched, so a re-cull never blinks.
    const keyOf = (p: AeroPoint) => `${p.kind}|${p.id}|${p.lat}|${p.lon}|${p.typeId}|${p.name}|${p.subtype}`;
    const wanted = new Map(airports.map((p) => [keyOf(p), p]));
    viewer.entities.suspendEvents();
    for (const [k, e] of airport3dEntities) {
      if (!wanted.has(k)) { viewer.entities.remove(e); airport3dEntities.delete(k); }
    }
    for (const [k, p] of wanted) {
      if (airport3dEntities.has(k)) continue;
      // Same badges as the 2D map, at a constant screen size.
      airport3dEntities.set(k, viewer.entities.add({
        position: Cesium.Cartesian3.fromDegrees(p.lon, p.lat),
        billboard: {
          image: p.kind === 'rc' ? rcAirfieldBillboard() : airportBillboard(p.typeId),
          width: AIRFIELD3D_PX, height: AIRFIELD3D_PX,
          verticalOrigin: Cesium.VerticalOrigin.CENTER,
          heightReference: Cesium.HeightReference.CLAMP_TO_GROUND,
          disableDepthTestDistance: Number.POSITIVE_INFINITY, // stay visible like a 2D marker
        },
        label: {
          text: p.name || p.subtype,
          font: '600 14px "Segoe UI", sans-serif',
          fillColor: Cesium.Color.WHITE, outlineColor: Cesium.Color.BLACK.withAlpha(0.85), outlineWidth: 2,
          style: Cesium.LabelStyle.FILL_AND_OUTLINE,
          pixelOffset: new Cesium.Cartesian2(0, -(AIRFIELD3D_PX / 2 + 7)),
          heightReference: Cesium.HeightReference.CLAMP_TO_GROUND,
          disableDepthTestDistance: Number.POSITIVE_INFINITY,
          scaleByDistance: new Cesium.NearFarScalar(2000, 1.0, 30000, 0.6),
          translucencyByDistance: new Cesium.NearFarScalar(25000, 1.0, 32000, 0.0),
        },
      }));
    }
    viewer.entities.resumeEvents();
    viewer.scene.requestRender();
  }

  /** Diff the 3D radar entities from the latest snapshot + map controls. */
  function updateRadar3D() {
    if (!viewer) return;
    const ms = radarMapSettings;
    if (!radarActive || !ms) { clearRadar3D(); return; }
    // Local contacts are world-anchored, so under showAll the hide radius is large (1000 km) — don't cull
    // a stationary receiver's traffic just because the camera panned far away.
    const hideR = ms.showAll ? 1_000_000 : ms.radiusKm * 1000;
    const all = [...radar3dSnap.adsb, ...radar3dSnap.formationFlight, ...radar3dSnap.radio];
    const seen = new Set<string>();
    for (const v of all) {
      if (v.altM == null) continue;                          // no altitude → can't place in 3D
      if (!contactVisibleOnMap(v, radarRefAltM, ms)) continue;
      seen.add(v.id);
      const delta = radarRefAltM != null ? v.altM - radarRefAltM : null;
      const withinZone = delta != null && delta <= REL_OVERRIDE_M;
      const showGround = withinZone || (import.meta.env.DEV && ms.showAll);
      // FormationFlight uses a state colour (armed/disarmed/lost); ADS-B uses the altitude scale.
      const col = v.system === 'formationFlight'
        ? ffContactColor(v.extra?.ffState)
        : contactColor(v.altM, radarRefAltM);
      const cesColor = Cesium.Color.fromCssColorString(col.fill).withAlpha(col.fillOpacity);
      const contactEll = v.altM + geoidOffset;
      const modelClass = contactModelClass(v.system, v.category, v.headingDeg != null);
      const callsign = v.callsign?.trim() || v.id;
      let rec = radar3dRecs.get(v.id);
      if (!rec) {
        rec = {
          id: v.id, lat: v.lat, lon: v.lon, headingDeg: v.headingDeg, modelClass, callsign, altM: v.altM,
          groundSpeedMs: v.groundSpeedMs, verticalSpeedMs: v.verticalSpeedMs,
          contactEll, color: cesColor, showGround, selected: v.id === radar3dSelectedId,
          alertLevel: radar3dAlertLevels.get(v.id) ?? null,
          hideRadiusM: hideR, entities: [],
        };
        radar3dRecs.set(v.id, rec);
        // Reuse a free bundle of this class instantly; only queue a NEW build when the pool is empty.
        if (!acquireBundleFor(rec)) radar3dCreateQueue.push(rec);
      } else {
        rec.lat = v.lat; rec.lon = v.lon; rec.headingDeg = v.headingDeg; rec.modelClass = modelClass;
        rec.callsign = callsign; rec.altM = v.altM;
        rec.groundSpeedMs = v.groundSpeedMs; rec.verticalSpeedMs = v.verticalSpeedMs;
        rec.contactEll = contactEll; rec.color = cesColor;
        rec.showGround = showGround; rec.selected = v.id === radar3dSelectedId; rec.hideRadiusM = hideR;
        rec.alertLevel = radar3dAlertLevels.get(v.id) ?? null;
        syncRec(rec);
      }
    }
    for (const [id, rec] of radar3dRecs) {
      if (!seen.has(id)) { releaseBundle(rec); radar3dRecs.delete(id); } // pool the bundle, don't destroy
    }
    if (radar3dCreateQueue.length && !radar3dCreateRaf) radar3dCreateRaf = requestAnimationFrame(drainRadarCreateQueue);
    // A pulse (radar alert or active-WP glow) needs continuous rendering; otherwise on-demand. Shared
    // helper so the alert and WP pulses don't fight over requestRenderMode.
    syncContinuousRender();
    viewer.scene.requestRender();
  }

  // Rebuild when any radar control prop changes (snapshot/selection handled by subscriptions).
  $effect(() => {
    radarActive; radarMapSettings; radarRefAltM;
    if (viewer) updateRadar3D();
  });

  // In a radar-only scene (no connected UAV/track) the geoid offset is never computed, so contacts (at
  // MSL + geoidOffset) sink under the terrain by the local undulation (~tens of m). Compute it once at
  // the GCS reference, then re-place the contacts at the corrected height.
  $effect(() => {
    if (!viewer || !radarActive) return;
    const ref = radarReference;
    if (!ref) return;
    void computeGeoidOnce(ref.lat, ref.lon).then((ok) => { if (ok) updateRadar3D(); });
  });

  // ── GCS (ground-station) billboard ──
  let gcsEntity: Cesium.Entity | undefined;
  let unsubGcs3d: (() => void) | undefined;
  const gcsMode3d = $derived<GcsMode>($settings.gcsMode);

  /** Satellite-dish-on-disc as an SVG data URI for the billboard. */
  const GCS_BILLBOARD_IMG = (() => {
    const svg =
      '<svg xmlns="http://www.w3.org/2000/svg" width="40" height="40" viewBox="0 0 40 40">' +
      '<circle cx="20" cy="20" r="15" fill="rgba(40,42,44,0.72)" stroke="#37a8db" stroke-width="2.5"/>' +
      '<g transform="translate(8,8)" fill="none" stroke="#37a8db" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round">' +
      '<path d="M4 10a7.31 7.31 0 0 0 10 10Z"/><path d="m9 15 3-3"/>' +
      '<path d="M17 13a6 6 0 0 0-6-6"/><path d="M21 13A10 10 0 0 0 11 3"/></g></svg>';
    return "data:image/svg+xml;base64," + btoa(svg);
  })();

  function updateGcs3d() {
    if (!viewer) return;
    const loc = get(gcsLocation);
    if (gcsMode3d === "off" || !loc) {
      if (gcsEntity) { viewer.entities.remove(gcsEntity); gcsEntity = undefined; viewer.scene.requestRender(); }
      return;
    }
    const pos = Cesium.Cartesian3.fromDegrees(loc.lon, loc.lat);
    if (!gcsEntity) {
      gcsEntity = viewer.entities.add({
        position: new Cesium.ConstantPositionProperty(pos),
        billboard: {
          image: GCS_BILLBOARD_IMG,
          scale: 0.9,
          verticalOrigin: Cesium.VerticalOrigin.CENTER,
          heightReference: Cesium.HeightReference.CLAMP_TO_GROUND,
          disableDepthTestDistance: Number.POSITIVE_INFINITY,
        },
      });
    } else {
      gcsEntity.position = new Cesium.ConstantPositionProperty(pos);
    }
    viewer.scene.requestRender();
  }

  $effect(() => { gcsMode3d; if (viewer) updateGcs3d(); });

  // ── Safehome + autoland overlay (3D mirror of Map.svelte::updateSafehome) ──
  /** Teardrop "H" pin as an SVG data URI (the 2D marker is HTML, not reusable here). Tip at bottom
   *  centre → place with verticalOrigin BOTTOM so the point sits on the coordinate. */
  function safehomeBillboardSvg(enabled: boolean): string {
    const bg = enabled ? '#59aa29' : '#888';
    const svg =
      '<svg xmlns="http://www.w3.org/2000/svg" width="26" height="32" viewBox="0 0 26 32">' +
      `<path d="M13 31C13 31 24 18.5 24 11A11 11 0 1 0 2 11C2 18.5 13 31 13 31Z" fill="${bg}" stroke="#000" stroke-width="2"/>` +
      '<text x="13" y="15" text-anchor="middle" font-family="Segoe UI, Tahoma, sans-serif" font-size="12" font-weight="bold" fill="#fff">H</text>' +
      '</svg>';
    return 'data:image/svg+xml,' + encodeURIComponent(svg);
  }

  /** A closed circle (lat/lon ring) of `segments` points around a centre — used for the radius rings. */
  function safehomeCircle(lat: number, lon: number, radiusM: number, segments = 64): [number, number][] {
    const out: [number, number][] = [];
    for (let i = 0; i <= segments; i++) {
      const p = destinationPoint(lat, lon, (360 / segments) * i, radiusM);
      out.push([p.lat, p.lon]);
    }
    return out;
  }

  /** Redraw the safehome markers + radius rings (+ 3D approach paths). Mirrors the 2D overlay; the
   *  approach path + elevated loiter ring need the safehome's ground ellipsoid height, so they're drawn
   *  after an async terrain sample (guarded by `safehome3dGen`, like the airspace overlay). */
  async function updateSafehome3D() {
    if (!viewer) return;
    const gen = ++safehome3dGen;
    for (const e of safehomeEntities) viewer.entities.remove(e);
    safehomeEntities.length = 0;
    if (!get(settings).showSafehomes) { viewer.scene.requestRender(); return; }
    const cfg = get(safehomeWorking);
    if (!cfg) { viewer.scene.requestRender(); return; }

    const armed = (get(telemetry).armingFlags & (1 << ARMING_FLAG_ARMED)) !== 0;
    const maxDistM = cfg.safehome_max_distance_cm != null ? cfg.safehome_max_distance_cm / 100 : null;
    const loiterM = cfg.loiter_radius_cm != null ? cfg.loiter_radius_cm / 100 : null;
    const approachLenM = cfg.autoland.approach_length_cm != null ? cfg.autoland.approach_length_cm / 100 : 0;

    const flat = (pts: [number, number][]) => pts.flatMap(([la, lo]) => [lo, la]);
    const addGroundRing = (lat: number, lon: number, radiusM: number, css: string) => {
      safehomeEntities.push(viewer!.entities.add({
        polyline: {
          positions: Cesium.Cartesian3.fromDegreesArray(flat(safehomeCircle(lat, lon, radiusM))),
          clampToGround: true, width: 2.5, material: Cesium.Color.fromCssColorString(css),
        },
      }));
    };

    // Per-safehome jobs that need a terrain sample (elevated loiter ring + the 3D approach path).
    const jobs: { lat: number; lon: number; ap: typeof cfg.approaches[number] }[] = [];

    for (const sh of cfg.safehomes) {
      if (isSafehomeEmpty(sh)) continue;
      const lat = sh.lat / 1e7, lon = sh.lon / 1e7;

      // Rings + approach only for ENABLED safehomes (a disabled slot keeps just the grey marker).
      if (sh.enabled) {
        if (maxDistM && !armed) addGroundRing(lat, lon, maxDistM, '#59aa29');  // green, disarmed-only
        const ap = cfg.approaches.find((a) => a.index === sh.index);
        const hasApproach = !!ap && cfg.has_autoland && approachLenM > 0 && !!loiterM;
        if (hasApproach) {
          jobs.push({ lat, lon, ap: ap! }); // elevated loiter ring + path drawn after the terrain sample
        } else if (loiterM) {
          addGroundRing(lat, lon, loiterM, '#f5a623'); // no approach data → loiter ring on the ground
        }
      }

      // Marker — always (grey when disabled). Display-only in 3D; editing stays on 2D + the panel.
      safehomeEntities.push(viewer.entities.add({
        position: Cesium.Cartesian3.fromDegrees(lon, lat),
        billboard: {
          image: safehomeBillboardSvg(sh.enabled),
          width: 26, height: 32,
          verticalOrigin: Cesium.VerticalOrigin.BOTTOM,
          heightReference: Cesium.HeightReference.CLAMP_TO_GROUND,
          disableDepthTestDistance: Number.POSITIVE_INFINITY,
        },
      }));
    }
    viewer.scene.requestRender(); // markers + ground rings show immediately

    if (jobs.length === 0) return;

    // Ground ellipsoid height per safehome — for the elevated loiter ring + the descending approach path.
    let groundEll: number[] = jobs.map(() => 0);
    const tp = viewer.scene.terrainProvider;
    if (tp && !(tp instanceof Cesium.EllipsoidTerrainProvider)) {
      try {
        const sampled = await Cesium.sampleTerrainMostDetailed(tp, jobs.map((j) => Cesium.Cartographic.fromDegrees(j.lon, j.lat)));
        if (gen !== safehome3dGen || !viewer) return; // superseded by a newer redraw
        groundEll = sampled.map((c) => (isFinite(c.height) ? c.height : 0));
      } catch (e) {
        console.warn('[Map3D] safehome terrain sample failed', e);
      }
    }

    for (let i = 0; i < jobs.length; i++) {
      const { lat, lon, ap } = jobs[i];
      const gEll = groundEll[i];
      // Set safehomes show the loaded approach_alt as-is (0 = unconfigured → a flat ground path); empty
      // (0,0) slots aren't drawn, and the editor pre-fills the default only for those.
      const approachAltM = ap.approach_alt_cm / 100;
      // Top of the descent = downwind/approach altitude RELATIVE to the safehome's own ground (a depiction, not a
      // metric reference). sea_level_ref / geoid deliberately ignored: an MSL top detaches the path from the
      // ground and collapses the descent onto one level.
      const topEll = gEll + approachAltM;

      // Yellow loiter ring at the downwind altitude.
      if (loiterM) {
        safehomeEntities.push(viewer.entities.add({
          polyline: {
            positions: Cesium.Cartesian3.fromDegreesArrayHeights(
              safehomeCircle(lat, lon, loiterM).flatMap(([la, lo]) => [lo, la, topEll]),
            ),
            arcType: Cesium.ArcType.NONE, width: 2.5, material: Cesium.Color.fromCssColorString('#f5a623'),
          },
        }));
      }

      // Approach path drawn at its real 3D descent altitude (downwind level → base −33 % → final to ground).
      for (const leg of buildApproachGeometry(lat, lon, {
        heading1: ap.heading1, heading2: ap.heading2,
        approachLengthM: approachLenM, loiterRadiusM: loiterM!, approachDirection: ap.approach_direction,
      })) {
        const positions = leg.points.map(([la, lo], k) =>
          Cesium.Cartesian3.fromDegrees(lo, la, gEll + (leg.altFrac[k] ?? 0) * (topEll - gEll)));
        safehomeEntities.push(viewer.entities.add({
          polyline: {
            positions, arcType: Cesium.ArcType.NONE, width: 4,
            material: Cesium.Color.fromCssColorString(leg.final ? '#f78a05' : '#2e6fff'), // orange final, blue downwind/base
          },
        }));
      }
    }
    viewer.scene.requestRender();
  }

  // Redraw on the display toggle (mirrors the 2D `$effect` on `$settings.showSafehomes`).
  $effect(() => { void $settings.showSafehomes; if (viewer) updateSafehome3D(); });

  // ── Geozones overlay (INAV ≥8.0; see docs/active/GEOZONES.md) ──
  /** Rebuild the geozone volumes: circle → cylinder, polygon → hull; blue inclusive / amber exclusive. Floor/
   *  ceiling from min/max alt (AGL → sampled ground, AMSL → + geoid; max 0 = no limit → a tall visual cap).
   *  Gated by its own 3D layer toggle, independent of the OpenAIP airspace subsystem. */
  async function updateGeozones3D() {
    if (!viewer) return;
    const gen = ++geozone3dGen;
    for (const e of geozone3dEntities) viewer.entities.remove(e);
    geozone3dEntities.length = 0;
    if (!active || !get(settings).airspace.layers.geozones.d3) { viewer.scene.requestRender(); return; }
    const cfg = get(geozoneWorking);
    if (!cfg || !cfg.has_geozones || cfg.zones.length === 0) { viewer.scene.requestRender(); return; }

    const NO_LIMIT_H = 1000; // visual extrusion height (m) for a "no upper limit" (max 0) zone

    // One representative point per zone (circle centre / polygon centroid) for the AGL ground sample.
    const reps = cfg.zones.map((z) => {
      if (z.shape === GEOZONE_SHAPE_CIRCULAR) {
        const c = z.vertices[0];
        return Cesium.Cartographic.fromDegrees((c?.lon ?? 0) / 1e7, (c?.lat ?? 0) / 1e7);
      }
      let sx = 0, sy = 0;
      for (const v of z.vertices) { sx += v.lon; sy += v.lat; }
      const n = Math.max(1, z.vertices.length);
      return Cesium.Cartographic.fromDegrees(sx / n / 1e7, sy / n / 1e7);
    });
    let groundEll: number[] = reps.map(() => 0);
    const tp = viewer.scene.terrainProvider;
    if (tp && !(tp instanceof Cesium.EllipsoidTerrainProvider)) {
      try {
        const sampled = await Cesium.sampleTerrainMostDetailed(tp, reps);
        if (gen !== geozone3dGen || !viewer) return; // superseded by a newer redraw
        groundEll = sampled.map((c) => (isFinite(c.height) ? c.height : 0));
      } catch (e) {
        console.warn("[Map3D] geozone terrain sample failed", e);
      }
    }

    for (let i = 0; i < cfg.zones.length; i++) {
      const z = cfg.zones[i];
      if (z.vertices.length === 0) continue;
      const baseRef = z.is_sealevel_ref ? geoidOffset : groundEll[i]; // AMSL → + geoid; AGL → terrain ground
      const floorEll = baseRef + z.min_alt_cm / 100;                  // min 0 = ground / sea level
      const ceilEll = z.max_alt_cm > 0 ? baseRef + z.max_alt_cm / 100 : floorEll + NO_LIMIT_H; // max 0 = ∞
      if (!(ceilEll > floorEll)) continue;

      const st = geozonePathStyle(z); // same type+action scheme as 2D (colour, weight, dash, fill)
      const lineColor = Cesium.Color.fromCssColorString(st.color).withAlpha(st.opacity);
      // Line variants go on real polylines: Cesium outline width/dash on extruded volumes is unreliable
      // (WebGL clamps to 1 px, no dash). None → dashed; Pos-Hold/RTH → thick (st.weight).
      const lineMat = st.dashArray
        ? new Cesium.PolylineDashMaterialProperty({ color: lineColor, dashLength: 16.0 })
        : lineColor;

      // Footprint ring ([lat,lon], closed) + the circle centre/radius for the fill volume.
      let ring: [number, number][];
      let circleCentre: { lat: number; lon: number; r: number } | null = null;
      if (z.shape === GEOZONE_SHAPE_CIRCULAR) {
        const c = z.vertices[0];
        const r = geozoneRadiusM(z);
        if (r == null || r <= 0) continue;
        const lat = c.lat / 1e7, lon = c.lon / 1e7;
        circleCentre = { lat, lon, r };
        ring = safehomeCircle(lat, lon, r);
      } else {
        ring = z.vertices.map((v) => [v.lat / 1e7, v.lon / 1e7] as [number, number]);
        if (ring.length < 3) continue;
        ring.push(ring[0]); // close the loop
      }

      // Translucent volume — only for (type, action) combos that get a fill (mwp scheme); no entity
      // outline (boundary polylines below carry the line style).
      if (st.fill) {
        const fillMaterial = Cesium.Color.fromCssColorString(st.color).withAlpha(0.13);
        if (circleCentre) {
          geozone3dEntities.push(viewer.entities.add({
            position: Cesium.Cartesian3.fromDegrees(circleCentre.lon, circleCentre.lat),
            ellipse: { semiMinorAxis: circleCentre.r, semiMajorAxis: circleCentre.r, height: floorEll, extrudedHeight: ceilEll, material: fillMaterial, outline: false },
          }));
        } else {
          const positions = Cesium.Cartesian3.fromDegreesArray(z.vertices.flatMap((v) => [v.lon / 1e7, v.lat / 1e7]));
          geozone3dEntities.push(viewer.entities.add({
            polygon: { hierarchy: new Cesium.PolygonHierarchy(positions), height: floorEll, extrudedHeight: ceilEll, perPositionHeight: false, material: fillMaterial, outline: false },
          }));
        }
      }

      // Boundary rings: floor (always) + ceiling (only a real ceiling, max>0) — width/dash per action.
      const ringAt = (h: number) => Cesium.Cartesian3.fromDegreesArrayHeights(ring.flatMap(([la, lo]) => [lo, la, h]));
      geozone3dEntities.push(viewer.entities.add({
        polyline: { positions: ringAt(floorEll), arcType: Cesium.ArcType.NONE, width: st.weight, material: lineMat },
      }));
      if (z.max_alt_cm > 0) {
        geozone3dEntities.push(viewer.entities.add({
          polyline: { positions: ringAt(ceilEll), arcType: Cesium.ArcType.NONE, width: st.weight, material: lineMat },
        }));
      }
    }
    viewer.scene.requestRender();
  }

  /** Red overlay for mission legs flagged by the geozone safety check, drawn at the mission's 3D height
   *  (launch-relative, matching the mission line). Hint only. */
  function updateGeozoneViolations3D() {
    if (!viewer) return;
    for (const e of geozone3dViolationEntities) viewer.entities.remove(e);
    geozone3dViolationEntities.length = 0;
    const res = get(geozoneMissionResult);
    if (!active || !res.active || res.segments.length === 0) { viewer.scene.requestRender(); return; }
    for (const seg of res.segments) {
      // Match the mission line exactly: it places each WP at altMsl + geoidOffset (resolveMissionAltitudes).
      const positions = [
        Cesium.Cartesian3.fromDegrees(seg.a.lon, seg.a.lat, seg.a.altMsl + geoidOffset),
        Cesium.Cartesian3.fromDegrees(seg.b.lon, seg.b.lat, seg.b.altMsl + geoidOffset),
      ];
      geozone3dViolationEntities.push(viewer.entities.add({
        polyline: { positions, arcType: Cesium.ArcType.NONE, width: 5, material: Cesium.Color.fromCssColorString("#ff2d2d") },
      }));
    }
    viewer.scene.requestRender();
  }

  // ── Geofence overlay (ArduPilot/PX4; see docs/active/GEOFENCE.md) ──
  /** Rebuild the geofence volumes (shapes/colours as geozones). Fences have no per-zone altitude: all extrude
   *  from the terrain to the global limit (FENCE_ALT_MAX / GF_MAX_VER_DIST), else a visual fallback cap.
   *  Gated by the fence 3D layer toggle. */
  async function updateFence3D() {
    if (!viewer) return;
    const gen = ++fence3dGen;
    for (const e of fence3dEntities) viewer.entities.remove(e);
    fence3dEntities.length = 0;
    if (!active || !get(settings).airspace.layers.fence.d3) { viewer.scene.requestRender(); return; }
    const cfg = get(fenceWorking);
    if (!cfg || !cfg.has_fence || cfg.zones.length === 0) { viewer.scene.requestRender(); return; }

    const NO_LIMIT_H = 120; // visual extrusion height (m) when no vertical-limit param is set
    const altParam = cfg.params.find((p) => p.name === "FENCE_ALT_MAX" || p.name === "GF_MAX_VER_DIST");
    const altMaxM = altParam && altParam.value > 0 ? altParam.value : NO_LIMIT_H;

    // One representative point per zone (circle centre / polygon centroid) for the AGL ground sample.
    const reps = cfg.zones.map((z) => {
      if (z.shape === FENCE_SHAPE_CIRCLE) {
        const c = z.vertices[0];
        return Cesium.Cartographic.fromDegrees((c?.lon ?? 0) / 1e7, (c?.lat ?? 0) / 1e7);
      }
      let sx = 0, sy = 0;
      for (const v of z.vertices) { sx += v.lon; sy += v.lat; }
      const n = Math.max(1, z.vertices.length);
      return Cesium.Cartographic.fromDegrees(sx / n / 1e7, sy / n / 1e7);
    });
    let groundEll: number[] = reps.map(() => 0);
    const tp = viewer.scene.terrainProvider;
    if (tp && !(tp instanceof Cesium.EllipsoidTerrainProvider)) {
      try {
        const sampled = await Cesium.sampleTerrainMostDetailed(tp, reps);
        if (gen !== fence3dGen || !viewer) return; // superseded by a newer redraw
        groundEll = sampled.map((c) => (isFinite(c.height) ? c.height : 0));
      } catch (e) {
        console.warn("[Map3D] fence terrain sample failed", e);
      }
    }

    for (let i = 0; i < cfg.zones.length; i++) {
      const z = cfg.zones[i];
      if (z.vertices.length === 0) continue;
      const floorEll = groundEll[i];
      const ceilEll = floorEll + altMaxM;

      const st = fencePathStyle(z); // blue inclusion / amber exclusion
      const lineColor = Cesium.Color.fromCssColorString(st.color).withAlpha(st.opacity);

      // Footprint ring ([lat,lon], closed) + the circle centre/radius for the fill volume.
      let ring: [number, number][];
      let circleCentre: { lat: number; lon: number; r: number } | null = null;
      if (z.shape === FENCE_SHAPE_CIRCLE) {
        const c = z.vertices[0];
        const r = fenceRadiusM(z);
        if (r == null || r <= 0) continue;
        const lat = c.lat / 1e7, lon = c.lon / 1e7;
        circleCentre = { lat, lon, r };
        ring = safehomeCircle(lat, lon, r);
      } else {
        ring = z.vertices.map((v) => [v.lat / 1e7, v.lon / 1e7] as [number, number]);
        if (ring.length < 3) continue;
        ring.push(ring[0]); // close the loop
      }

      // Translucent fill volume (no entity outline — the boundary polylines below carry the line style).
      const fillMaterial = Cesium.Color.fromCssColorString(st.color).withAlpha(0.13);
      if (circleCentre) {
        fence3dEntities.push(viewer.entities.add({
          position: Cesium.Cartesian3.fromDegrees(circleCentre.lon, circleCentre.lat),
          ellipse: { semiMinorAxis: circleCentre.r, semiMajorAxis: circleCentre.r, height: floorEll, extrudedHeight: ceilEll, material: fillMaterial, outline: false },
        }));
      } else {
        const positions = Cesium.Cartesian3.fromDegreesArray(z.vertices.flatMap((v) => [v.lon / 1e7, v.lat / 1e7]));
        fence3dEntities.push(viewer.entities.add({
          polygon: { hierarchy: new Cesium.PolygonHierarchy(positions), height: floorEll, extrudedHeight: ceilEll, perPositionHeight: false, material: fillMaterial, outline: false },
        }));
      }

      // Boundary rings: floor + ceiling.
      const ringAt = (h: number) => Cesium.Cartesian3.fromDegreesArrayHeights(ring.flatMap(([la, lo]) => [lo, la, h]));
      fence3dEntities.push(viewer.entities.add({
        polyline: { positions: ringAt(floorEll), arcType: Cesium.ArcType.NONE, width: st.weight, material: lineColor },
      }));
      fence3dEntities.push(viewer.entities.add({
        polyline: { positions: ringAt(ceilEll), arcType: Cesium.ArcType.NONE, width: st.weight, material: lineColor },
      }));
    }
    viewer.scene.requestRender();
  }

  // ── Rally points overlay (ArduPilot/PX4; see docs/active/GEOFENCE.md) ──
  /** Rebuild the rally-point markers: a green ground-clamped point + label per point. Rally altitude is
   *  relative to home (not drawn — the markers mark the ground location). Gated by the rally 3D toggle. */
  function updateRally3D() {
    if (!viewer) return;
    for (const e of rally3dEntities) viewer.entities.remove(e);
    rally3dEntities.length = 0;
    if (!active || !get(settings).airspace.layers.rally.d3) { viewer.scene.requestRender(); return; }
    const cfg = get(rallyWorking);
    if (!cfg || !cfg.has_rally || cfg.points.length === 0) { viewer.scene.requestRender(); return; }

    const tr = get(t);
    cfg.points.forEach((p, i) => {
      const pos = Cesium.Cartesian3.fromDegrees(p.lon / 1e7, p.lat / 1e7);
      rally3dEntities.push(viewer!.entities.add({
        position: pos,
        point: {
          pixelSize: 12,
          color: Cesium.Color.fromCssColorString("#59aa29"),
          outlineColor: Cesium.Color.WHITE,
          outlineWidth: 2,
          heightReference: Cesium.HeightReference.CLAMP_TO_GROUND,
          disableDepthTestDistance: Number.POSITIVE_INFINITY,
        },
        label: {
          text: `${tr("rally.abbrev")}${i + 1}`,
          font: "bold 12px 'Segoe UI', sans-serif",
          fillColor: Cesium.Color.WHITE,
          showBackground: true,
          backgroundColor: Cesium.Color.fromCssColorString("#59aa29").withAlpha(0.85),
          verticalOrigin: Cesium.VerticalOrigin.BOTTOM,
          pixelOffset: new Cesium.Cartesian2(0, -14),
          heightReference: Cesium.HeightReference.CLAMP_TO_GROUND,
          disableDepthTestDistance: Number.POSITIVE_INFINITY,
        },
      }));
    });
    viewer.scene.requestRender();
  }

  // ── Sky clock (sun/moon position) ──
  // Cesium positions Sun/Moon from ephemeris at viewer.clock.currentTime, driven by (priority) the dev time
  // slider, the replay log's timestamp (if enabled), else wall-clock now.

  /** Build a JulianDate for a local-solar time-of-day at the currently viewed longitude. */
  function julianFromLocalTimeOfDay(minutes: number): Cesium.JulianDate {
    // Longitude of what the camera looks at → local solar noon ≈ 12:00 on the slider.
    let lonDeg = 0;
    if (viewer) {
      try { lonDeg = Cesium.Math.toDegrees(viewer.camera.positionCartographic.longitude); } catch { lonDeg = 0; }
    }
    const utcHours = minutes / 60 - lonDeg / 15; // UTC = localSolar − lon/15
    const now = new Date();
    const baseUtcMidnight = Date.UTC(now.getUTCFullYear(), now.getUTCMonth(), now.getUTCDate());
    return Cesium.JulianDate.fromDate(new Date(baseUtcMidnight + utcHours * 3_600_000));
  }

  /** Apply the active time source to the Cesium clock and re-render. */
  function applyClockTime() {
    if (!viewer) return;
    let jd: Cesium.JulianDate;
    if (devTimeActive) {
      jd = julianFromLocalTimeOfDay(devTimeMin);
    } else if (replayTimeEnabled && curReplayActive && replayStartEpochMs != null && playbackPoint?.timestamp_ms != null) {
      // timestamp_ms is flight-relative → add the absolute flight-start epoch.
      jd = Cesium.JulianDate.fromDate(new Date(replayStartEpochMs + playbackPoint.timestamp_ms));
    } else {
      jd = Cesium.JulianDate.now();
    }
    viewer.clock.currentTime = jd;
    viewer.scene.requestRender();
    // Clock moved → real-lighting day/night may have flipped; re-evaluate the dim.
    updateNightDim3D();
  }

  // ── Night dimming (imagery only) ──

  /** Camera target longitude/latitude in degrees (for the local sun calc). */
  function cameraLonLat(): { lat: number; lon: number } {
    if (!viewer) return { lat: 0, lon: 0 };
    try {
      const c = viewer.camera.positionCartographic;
      return { lat: Cesium.Math.toDegrees(c.latitude), lon: Cesium.Math.toDegrees(c.longitude) };
    } catch {
      return { lat: 0, lon: 0 };
    }
  }

  /** Set brightness on all imagery layers (1 = normal, 0.3 = night), only if it changed. */
  function applyImageryBrightness(factor: number) {
    if (!viewer || Math.abs(factor - appliedImageryBrightness) < 0.005) return;
    appliedImageryBrightness = factor;
    const layers = viewer.imageryLayers;
    for (let i = 0; i < layers.length; i++) layers.get(i).brightness = factor;
    viewer.scene.requestRender();
  }

  /** Add, show or hide the OSM buildings tileset to match `buildingsEnabled`: loaded lazily on first enable,
   *  then only `show` flips. The Ion token is checked here, not only at viewer creation, because
   *  `applyIonToken` can supply one later and calls back in here. */
  async function applyBuildings() {
    if (!viewer) return;

    if (buildingsTileset) {
      buildingsTileset.show = buildingsEnabled;
      viewer.scene.requestRender();
      return;
    }
    if (!buildingsEnabled || buildingsLoading) return;
    if (!Cesium.Ion.defaultAccessToken) {
      console.warn('[Map3D] 3D buildings need a Cesium Ion token — skipping');
      return;
    }

    buildingsLoading = true;
    try {
      const tileset = await Cesium.createOsmBuildingsAsync();
      // The user may have switched it off again, or torn the viewer down, while this was in flight.
      if (!viewer || viewer.isDestroyed()) return;
      buildingsTileset = viewer.scene.primitives.add(tileset) as Cesium.Cesium3DTileset;
      buildingsTileset.show = buildingsEnabled;
      viewer.scene.requestRender();
    } catch (e) {
      // Most likely an Ion token without access to the asset, or no network. Not fatal: the 3D map
      // is fully usable without buildings, so warn and carry on rather than breaking the view.
      console.warn('[Map3D] could not load OSM buildings:', e);
    } finally {
      buildingsLoading = false;
    }
  }

  /** Night dimming = the darker of two curves, never stacked: cesiumFactor (real-lighting shading at the viewed
   *  place/time, 1.0 if off) and nightFactor (Night-Mode auto curve at the user's place/time). Cesium already
   *  multiplies the globe by cesiumFactor, so imagery gets min(c,n)/c. Night Mode ON → lighting off + flat 0.3;
   *  OFF → imagery 1.0. */
  function updateNightDim3D() {
    if (!viewer) return;

    // Night Mode ON overrides the ground lighting so the whole globe is a flat 0.3 (sky/sun still real).
    const lightingActive = lightingEnabled && nightModeSetting !== 'on';
    if (viewer.scene.globe.enableLighting !== lightingActive) {
      viewer.scene.globe.enableLighting = lightingActive;
      viewer.scene.requestRender(); // requestRenderMode: redraw now, not on the next camera move
    }

    let factor = 1.0;
    if (nightModeSetting === 'on') {
      factor = NIGHT_BRIGHTNESS_3D;
    } else if (nightModeSetting === 'auto') {
      const view = cameraLonLat();
      const clockDate = Cesium.JulianDate.toDate(viewer.clock.currentTime);
      const cesiumFactor = lightingActive
        ? cesiumLikeBrightness(sunAltitudeDeg(clockDate, view.lat, view.lon))
        : 1.0;
      const u = resolveUserLocation(); // OS geo → home → persisted map centre (NOT camera)
      const nightFactor = cesiumLikeBrightness(sunAltitudeDeg(new Date(), u.lat, u.lon));
      factor = Math.min(cesiumFactor, nightFactor) / cesiumFactor;
    }
    applyImageryBrightness(factor);
  }

  // ── UAV Entity ──

  // Low-poly UAV models (static/models/): +X = nose, Y-up. Quad = nav-light rotor rings (port red, starboard
  // green → inverted attitude readable) + cyan nose arrow; Arrow = generic marker for other craft. Selection
  // (override > platform) lives in the shared uavModels helper.
  function currentModelUri(): string {
    return modelUriForPlatform(platformType, modelOverride);
  }
  // Live-swap the marker model when the override (or platform type) changes mid-session.
  $effect(() => {
    const uri = currentModelUri(); // tracks modelOverride + platformType
    for (const e of [uavEntity, playbackMarkerEntity]) {
      if (e?.model) e.model.uri = new Cesium.ConstantProperty(uri);
    }
    viewer?.scene.requestRender();
  });
  // Heading offset stays 0 — the model's frame is yaw-corrected in the .glb generators (ROOT_YAW_Y), so
  // the explicit body-axis construction below needs no runtime fudge.
  const MODEL_HEADING_OFFSET_DEG = 0;
  // Attitude → orientation from EXPLICIT body axes in local ENU (permuting Cesium-HPR slots breaks at high
  // bank / inverted): yaw about Up, pitch about right, roll about nose. Signs match the AHI: INAV pitch − = nose
  // up (→ −1), roll + = right wing down (→ +1). Model LOCAL frame after glTF Y-up→Z-up: nose=+X, up=+Z, left=+Y.
  const MODEL_PITCH_SIGN = -1;
  const MODEL_ROLL_SIGN = 1;
  function uavOrientation(position: Cesium.Cartesian3, headingDeg: number, pitchDeg = 0, rollDeg = 0) {
    const h = Cesium.Math.toRadians(headingDeg + MODEL_HEADING_OFFSET_DEG);
    const th = Cesium.Math.toRadians(MODEL_PITCH_SIGN * pitchDeg);
    const ph = Cesium.Math.toRadians(MODEL_ROLL_SIGN * rollDeg);
    const ch = Math.cos(h), sh = Math.sin(h), ct = Math.cos(th), st = Math.sin(th), cp = Math.cos(ph), sp = Math.sin(ph);
    const enu = Cesium.Transforms.eastNorthUpToFixedFrame(position);
    const c = new Cesium.Cartesian4();
    const E = Cesium.Matrix4.getColumn(enu, 0, c); const ex = E.x, ey = E.y, ez = E.z;
    const N = Cesium.Matrix4.getColumn(enu, 1, c); const nx = N.x, ny = N.y, nz = N.z;
    const U = Cesium.Matrix4.getColumn(enu, 2, c); const ux = U.x, uy = U.y, uz = U.z;
    // a·E + b·N + d·U → ECEF
    const comb = (a: number, b: number, d: number) => new Cesium.Cartesian3(a * ex + b * nx + d * ux, a * ey + b * ny + d * uy, a * ez + b * nz + d * uz);
    // body axes (ENU coefficients): yaw → pitch(about right) → roll(about nose)
    const nose = comb(ct * sh, ct * ch, st);
    const right = comb(cp * ch + sp * st * sh, -cp * sh + sp * st * ch, -sp * ct);
    const up = comb(sp * ch - cp * st * sh, -sp * sh - cp * st * ch, cp * ct);
    const left = Cesium.Cartesian3.negate(right, new Cesium.Cartesian3());
    const m = new Cesium.Matrix3(
      nose.x, left.x, up.x,
      nose.y, left.y, up.y,
      nose.z, left.z, up.z,
    );
    return Cesium.Quaternion.fromRotationMatrix(m, new Cesium.Quaternion());
  }
  /** Key-light offset from the view axis, in camera-frame units (view direction = 1). */
  const KEY_LIGHT_DOWN = 0.7;
  const KEY_LIGHT_SIDE = 0.4;
  /** Share of its colour a face turned fully away from the key light keeps (the ambient floor). */
  const KEY_LIGHT_AMBIENT = 0.3;
  /** Models are lit by a camera KEY light (offset above-left), not the ephemeris sun — else an evening flight
   *  shades the model dark, and a light along the view axis shows no relief top-down. A CustomShader, NOT
   *  `scene.light`: that one also lights the globe/atmosphere (daylight at night). Eye-space direction is constant. */
  const modelKeyLightShader = (() => {
    // Direction TOWARDS the light: the light travels along (side, −down, −1) with the view.
    const len = Math.hypot(KEY_LIGHT_SIDE, KEY_LIGHT_DOWN, 1);
    const g = (n: number) => n.toFixed(4);
    const toLight = `vec3(${g(-KEY_LIGHT_SIDE / len)}, ${g(KEY_LIGHT_DOWN / len)}, ${g(1 / len)})`;
    return new Cesium.CustomShader({
      lightingModel: Cesium.LightingModel.UNLIT,
      fragmentShaderText: `
        void fragmentMain(FragmentInput fsInput, inout czm_modelMaterial material) {
          float lit = max(dot(normalize(fsInput.attributes.normalEC), ${toLight}), 0.0);
          material.diffuse *= ${g(KEY_LIGHT_AMBIENT)} + ${g(1 - KEY_LIGHT_AMBIENT)} * lit;
        }
      `,
    });
  })();

  function uavModelGraphics(tint: Cesium.Color, uri: string) {
    return {
      uri,
      customShader: modelKeyLightShader,
      minimumPixelSize: 131, // large for the slim low-poly set: it has to read at a distance
      maximumScale: 4000,
      scale: 4.7,
      color: tint,
      // No mode tint on the model (it muddies the nav lights and the body); the trail and the mode chip carry
      // the flight-mode colour.
      colorBlendMode: Cesium.ColorBlendMode.MIX,
      colorBlendAmount: 0,
      heightReference: Cesium.HeightReference.NONE,
      enableVerticalExaggeration: false, // lowered by its SwitchPosition during a map switch
    };
  }

  // ── UAV motion smoothing (position + attitude separately) ── re-base an interpolation only when a value
  // CHANGES, over the MEDIAN of recent change intervals (one missed update can't cause a stutter), always from
  // the DISPLAYED state (no jump or pause). Far jumps snap. The smoothed state also drives follow/orbit.
  let smEntity: Cesium.Entity | undefined;
  let smRaf = 0;
  // position channel: lat/lon from→to over pInt (from pT0), the altitude over its own vInt (from vT0): live
  // it comes in its own frames, and a shared clock cuts every second interval short.
  let pFromLat = 0, pFromLon = 0, pFromAlt = 0, pToLat = 0, pToLon = 0, pToAlt = 0;
  let pT0 = 0, pInt = 0.2, pHas = false;
  let vT0 = 0, vInt = 0.2;
  // attitude channel
  let aFrom: Cesium.Quaternion | null = null, aTo: Cesium.Quaternion | null = null;
  let aFromHead = 0, aToHead = 0, aT0 = 0, aInt = 0.1;
  const pBuf: number[] = [], vBuf: number[] = [], aBuf: number[] = [];
  const SM_MIN = 0.05, SM_MAX = 1.5, SM_SNAP_M = 25, SM_POS_EPS = 0.05, SM_LEAD = 1.12, SM_BUF = 8;
  const lerpN = (a: number, b: number, t: number) => a + (b - a) * t;
  const median = (a: number[]) => { const s = [...a].sort((x, y) => x - y); const m = s.length >> 1; return s.length % 2 ? s[m] : (s[m - 1] + s[m]) / 2; };
  const pushInterval = (buf: number[], dt: number) => {
    buf.push(dt); if (buf.length > SM_BUF) buf.shift();
    return Math.min(SM_MAX, Math.max(SM_MIN, median(buf) * SM_LEAD));
  };
  const cart = (lat: number, lon: number, alt: number) => Cesium.Cartesian3.fromDegrees(lon, lat, alt);
  // A small AND slow change (under 0.5 m / 0.25 m/s, 0.5° / 1°/s) after a long gap is estimator drift on a
  // standing aircraft: it gets a short glide and stays out of the interval history, so the view does not
  // render for seconds per centimetre. A vehicle creeping below those rates on a slow link steps the same way.
  const SM_JITTER_M = 0.5, SM_JITTER_MPS = 0.25, SM_JITTER_RAD = 0.5 * Math.PI / 180, SM_JITTER_RADPS = Math.PI / 180, SM_JITTER_GLIDE = 0.25;
  const isJitter = (change: number, maxChange: number, maxRate: number, gap: number, interval: number) =>
    change < maxChange && gap > 2 * interval && change / gap < maxRate;

  // ── Off-screen gate ── free camera, craft off the frustum: the loop parks (no entity write, no frame);
  // `wakeSmoothingIfVisible` (preRender — only camera motion renders then) wakes it.
  let smHidden = false;
  let smParked = false; // the 3D view is not shown
  const CRAFT_CULL_RADIUS_M = 60; // generous bound around the model + label
  const WP_FOCUS_RANGE_MIN_M = 150;
  const WP_FOCUS_RANGE_MAX_M = 20000;

  /** A waypoint picked in the mission list or opened in its editor, or a radar contact — free camera
   *  only; the locked cameras keep their aircraft. */
  function focusWaypoint3d(f: WaypointFocus) {
    if (!viewer || !active || f.source === 'marker' || !isFreeLook()) return;
    // First: while an entity is tracked, position, direction and up are in its frame (culling volume below).
    stopEntityTracking();
    const cam = viewer.camera;
    const cv = cam.frustum.computeCullingVolume(cam.position, cam.direction, cam.up);
    const seen = (c: Cesium.Cartesian3) => cv.computeVisibility(new Cesium.BoundingSphere(c, 1)) !== Cesium.Intersect.OUTSIDE;
    const drawn = drawnWps.map((w) => w.cart);
    if (f.source === 'list' && !(drawn.length > 0 ? drawn : missionCarts()).some(seen)) { void frameMission3d(true); return; }
    pendingUavJump3d = false;
    searchJumpGen3d++;
    // The marker flies at the waypoint's altitude; a target on the ground would push it out of the top.
    const WP_MATCH_DEG = 1e-6;
    const marker = drawnWps.find((w) => Math.abs(w.lat - f.lat) < WP_MATCH_DEG && Math.abs(w.lon - f.lon) < WP_MATCH_DEG);
    const target = marker?.cart ?? Cesium.Cartesian3.fromDegrees(f.lon, f.lat, f.altM != null ? f.altM + geoidOffset : 0);
    // Same heading, pitch and camera height as now: the range follows from the height above the
    // target, so a row of clicks neither climbs nor sinks.
    const pitch = Math.min(cam.pitch, Cesium.Math.toRadians(-10));
    const above = cam.positionCartographic.height - Cesium.Cartographic.fromCartesian(target).height;
    const range = above > 0 ? above / Math.sin(-pitch) : WP_FOCUS_RANGE_MIN_M;
    cam.flyToBoundingSphere(new Cesium.BoundingSphere(target, 0), {
      duration: 1.6,
      offset: new Cesium.HeadingPitchRange(cam.heading, pitch, Math.min(WP_FOCUS_RANGE_MAX_M, Math.max(WP_FOCUS_RANGE_MIN_M, range))),
    });
  }

  function craftInView(pos: Cesium.Cartesian3): boolean {
    if (!viewer) return true;
    const cam = viewer.camera;
    const cv = cam.frustum.computeCullingVolume(cam.position, cam.direction, cam.up);
    return cv.computeVisibility(new Cesium.BoundingSphere(pos, CRAFT_CULL_RADIUS_M)) !== Cesium.Intersect.OUTSIDE;
  }
  function wakeSmoothingIfVisible() {
    if (!smHidden || !pHas) return;
    if (!craftInView(cart(pToLat, pToLon, pToAlt))) return;
    smHidden = false;
    // Snap to the freshest targets — gliding in from a minutes-old position would fly the model
    // across the scene.
    pFromLat = pToLat; pFromLon = pToLon; pFromAlt = pToAlt;
    if (aTo) { aFrom = aTo; aFromHead = aToHead; }
    if (!smRaf) smRaf = requestFrame(smTick);
  }

  /** Back in the 3D view: show the newest sample at once instead of gliding in from where the view was left. */
  function resumeSmoothing() {
    if (!smParked) return;
    smParked = false;
    if (!smEntity || !pHas || !aTo) return;
    pFromLat = pToLat; pFromLon = pToLon; pFromAlt = pToAlt;
    aFrom = aTo; aFromHead = aToHead;
    applySmoothed(cart(pToLat, pToLon, pToAlt), aTo, pToLat, pToLon, pToAlt, aToHead);
  }

  function resetUavSmoothing() {
    if (smRaf) cancelFrame(smRaf);
    smRaf = 0; smEntity = undefined; pHas = false; aFrom = aTo = null;
    pInt = 0.2; vInt = 0.2; aInt = 0.1; pBuf.length = 0; vBuf.length = 0; aBuf.length = 0;
    liveHeightIn = NaN;
  }

  function pushUavSample(entity: Cesium.Entity, lat: number, lon: number, alt: number, heading: number, quat: Cesium.Quaternion) {
    const now = performance.now();
    const farJump = pHas && Cesium.Cartesian3.distance(cart(pToLat, pToLon, pToAlt), cart(lat, lon, alt)) > SM_SNAP_M;
    if (smEntity !== entity || !pHas || !aTo || farJump) {
      // Snap: first sample, source/entity switch, or a teleport (scrub).
      if (smRaf) { cancelFrame(smRaf); smRaf = 0; }
      smEntity = entity;
      pFromLat = pToLat = lat; pFromLon = pToLon = lon; pFromAlt = pToAlt = alt; pT0 = vT0 = now; pHas = true; pBuf.length = 0; vBuf.length = 0;
      aFrom = quat; aTo = quat; aFromHead = aToHead = heading; aT0 = now; aBuf.length = 0;
      applySmoothed(cart(lat, lon, alt), quat, lat, lon, alt, heading);
      viewer?.scene.requestRender();
      return;
    }
    let moved = false;
    // Position: re-base only on a real move, continuing from the current displayed point.
    const pDist = Cesium.Cartesian3.distance(cart(pToLat, pToLon, pToAlt), cart(lat, lon, pToAlt));
    if (pDist > SM_POS_EPS) {
      moved = true;
      const gap = (now - pT0) / 1000;
      const pf = Math.min(1, gap / pInt);
      pFromLat = lerpN(pFromLat, pToLat, pf); pFromLon = lerpN(pFromLon, pToLon, pf);
      pToLat = lat; pToLon = lon;
      pInt = isJitter(pDist, SM_JITTER_M, SM_JITTER_MPS, gap, pInt) ? Math.min(pInt, SM_JITTER_GLIDE) : pushInterval(pBuf, gap);
      pT0 = now;
    }
    const vDist = Math.abs(alt - pToAlt);
    if (vDist > SM_POS_EPS) {
      moved = true;
      const gap = (now - vT0) / 1000;
      pFromAlt = lerpN(pFromAlt, pToAlt, Math.min(1, gap / vInt));
      pToAlt = alt;
      vInt = isJitter(vDist, SM_JITTER_M, SM_JITTER_MPS, gap, vInt) ? Math.min(vInt, SM_JITTER_GLIDE) : pushInterval(vBuf, gap);
      vT0 = now;
    }
    // Attitude: re-base only on a real change, from the current displayed orientation.
    if (!Cesium.Quaternion.equalsEpsilon(aTo!, quat, 1e-5)) {
      moved = true;
      const gap = (now - aT0) / 1000;
      const turned = 2 * Math.acos(Math.min(1, Math.abs(Cesium.Quaternion.dot(aTo!, quat))));
      const af = Math.min(1, gap / aInt);
      aFrom = Cesium.Quaternion.slerp(aFrom!, aTo!, af, new Cesium.Quaternion());
      aFromHead = lerpAngle(aFromHead, aToHead, af);
      aTo = quat; aToHead = heading;
      aInt = isJitter(turned, SM_JITTER_RAD, SM_JITTER_RADPS, gap, aInt) ? Math.min(aInt, SM_JITTER_GLIDE) : pushInterval(aBuf, gap);
      aT0 = now;
    }
    // A sample that moved nothing draws nothing: a standing aircraft with a live link must not render
    // at the telemetry rate. A parked loop (craft out of view) still gets its one try per sample, and
    // FPV re-checks its eye height against terrain that may have refined since.
    if ((moved || smHidden || cameraMode === 'fpv') && !smRaf) smRaf = requestFrame(smTick);
  }

  function smTick() {
    smRaf = 0;
    if (!viewer || !smEntity || !pHas || !aFrom || !aTo) return;
    // Not the shown view: nothing of this is drawn. Samples keep the targets current; `resumeSmoothing`
    // snaps to them when the view comes back.
    if (!active) { smParked = true; return; }
    // Free camera + craft off-screen: park (no entity write, no render, no re-queue). Every feed
    // tick still tries once, and the preRender hook wakes the loop when visibility can change.
    if (cameraMode === 'free' && !craftInView(cart(pToLat, pToLon, pToAlt))) {
      smHidden = true;
      return;
    }
    smHidden = false;
    const now = performance.now();
    const pf = Math.min(1, ((now - pT0) / 1000) / pInt);
    const vf = Math.min(1, ((now - vT0) / 1000) / vInt);
    const af = Math.min(1, ((now - aT0) / 1000) / aInt);
    const lat = lerpN(pFromLat, pToLat, pf), lon = lerpN(pFromLon, pToLon, pf), alt = lerpN(pFromAlt, pToAlt, vf);
    const quat = Cesium.Quaternion.slerp(aFrom!, aTo!, af, new Cesium.Quaternion());
    const heading = lerpAngle(aFromHead, aToHead, af);
    applySmoothed(cart(lat, lon, alt), quat, lat, lon, alt, heading);
    viewer.scene.requestRender();
    if (pf < 1 || vf < 1 || af < 1) smRaf = requestFrame(smTick);
  }

  function applySmoothed(pos: Cesium.Cartesian3, quat: Cesium.Quaternion, lat: number, lon: number, alt: number, heading: number) {
    if (!smEntity) return;
    (smEntity.position as Cesium.ConstantPositionProperty).setValue(pos);
    (smEntity.orientation as Cesium.ConstantProperty).setValue(quat);
    // Drive the camera from the smoothed state (the camera fns are cheap target-setters).
    trackFollowPosition(lat, lon, alt, heading);
    if (camXfade) return;
    if (cameraMode === 'fpv') updateFpvCamera(quat, lat, lon, alt);
    else if (cameraMode === 'follow') updateChaseCamera(lat, lon, alt, heading);
    else if (cameraMode === 'orbit') updateOrbitCamera(lat, lon, alt);
  }

  let uavModelColor = '';
  function updateUavPosition3D(lat: number, lon: number, alt: number, heading: number, navState = 0, armed = false, roll = 0, pitch = 0) {
    if (!viewer) return;

    const position = Cesium.Cartesian3.fromDegrees(lon, lat, alt);
    const color = getNavStateColor(navState); // marker = nav state (the track shows flight mode)
    const cesiumColor = Cesium.Color.fromCssColorString(color);

    // Full attitude: heading (INAV 0=N CW = Cesium) + pitch + roll (signs via the constants above).
    const orientation = uavOrientation(position, heading, pitch, roll);

    if (!uavEntity) {
      uavEntity = viewer.entities.add({
        position: new SwitchPosition(position),
        orientation: orientation as any,
        model: uavModelGraphics(cesiumColor, currentModelUri()),
        label: UAV_LABEL_DEFAULT,
      });
      uavLabelSig = '';
      applyUavLabel(); // fleet mode: the active vehicle's name instead of "UAV"
      viewer.scene.requestRender();
    } else if (uavEntity.model && color !== uavModelColor) {
      // Only on a change (this runs per telemetry event); an entity write requests no frame by itself.
      uavEntity.model.color = new Cesium.ConstantProperty(cesiumColor);
      viewer.scene.requestRender();
    }
    uavModelColor = color;
    // Position + attitude go through the adaptive smoother (also drives the camera).
    pushUavSample(uavEntity, lat, lon, alt, heading, orientation);
    // Live trail is built from the liveTrack store (see the liveTrack subscription), not here.
  }

  // ── Home Position ──

  function updateHomePosition3D(lat: number, lon: number, alt: number) {
    if (!viewer) return;

    const position = Cesium.Cartesian3.fromDegrees(lon, lat, alt);

    if (!homeEntity) {
      // A billboard, not point + label: a point's pixelSize is in render-buffer pixels (soft at reduced
      // resolution), and a label is not clamped with it.
      homeEntity = viewer.entities.add({
        position,
        billboard: {
          image: fleet3dHomeBadge('#27ae60', HOME3D_PX),
          width: HOME3D_PX,
          height: HOME3D_PX,
          heightReference: Cesium.HeightReference.CLAMP_TO_GROUND,
          disableDepthTestDistance: Number.POSITIVE_INFINITY,
        },
      });
    } else {
      (homeEntity.position as Cesium.ConstantPositionProperty).setValue(position);
    }
  }

    // ── Live Trail (Flightmode-colored segments) ──

  /** Material for a trail segment of the given CSS colour (FPV-dimmed alpha). */
  function trailMaterial(color: string): Cesium.ColorMaterialProperty {
    return new Cesium.ColorMaterialProperty(Cesium.Color.fromCssColorString(color).withAlpha(fpvAlpha(0.7)));
  }

  /** Bake the current growing run into a static polyline (on a colour change, and every
   *  TRAIL_CHUNK_POINTS — see there). */
  function finalizeActiveSegment() {
    if (!viewer || activeTrailPositions.length < 2) return;
    const seg = viewer.entities.add({
      polyline: {
        positions: [...activeTrailPositions],
        width: 3,
        material: trailMaterial(trailCurrentColor3D),
        clampToGround: false,
        arcType: Cesium.ArcType.NONE,
      },
    });
    trailSegments3D.push({ entity: seg, color: trailCurrentColor3D });
  }

  /** Append one liveTrack point to the colour-segmented 3D trail. The growing run is a single
   *  CallbackProperty polyline (no remove/re-add per point → no flicker); a flight-mode change bakes
   *  the completed run into a static segment and recolours the growing one. */
  function appendTrailPoint3D(pt: LiveTrackPoint) {
    if (!viewer) return;
    const alt = pt.alt_m + geoidOffset + CRAFT_LIFT_M; // ellipsoid height, right once the geoid is known
    const pos = Cesium.Cartesian3.fromDegrees(pt.lon, pt.lat, alt);

    if (lastTrailLat !== 0 || lastTrailLon !== 0) {
      const prev = Cesium.Cartesian3.fromDegrees(lastTrailLon, lastTrailLat, alt);
      if (Cesium.Cartesian3.distance(pos, prev) < MIN_TRAIL_DIST_3D) return;
    }
    lastTrailLat = pt.lat;
    lastTrailLon = pt.lon;

    // Hold the newest point back by one: commit the previous (now-confirmed) point, keep this one pending.
    // The drawn tip stays one segment behind the live (smoothed) UAV → no FPV overshoot.
    if (pendingTrailPos) commitTrailPoint(pendingTrailPos, pendingTrailColor);
    pendingTrailPos = pos;
    pendingTrailColor = modeColor(pt.mode_primary);
  }

  function commitTrailPoint(pos: Cesium.Cartesian3, color: string) {
    if (!viewer) return;
    if (color !== trailCurrentColor3D && activeTrailPositions.length >= 2) {
      finalizeActiveSegment();
      activeTrailPositions = [activeTrailPositions[activeTrailPositions.length - 1]];
      if (activeTrailEntity?.polyline) activeTrailEntity.polyline.material = trailMaterial(color);
    }
    trailCurrentColor3D = color;
    activeTrailPositions.push(pos);

    // Bound the dynamic run: bake it and continue from its last point (same colour) — the same
    // hand-over the colour change above does, so the line stays continuous.
    if (activeTrailPositions.length >= TRAIL_CHUNK_POINTS) {
      finalizeActiveSegment();
      activeTrailPositions = [activeTrailPositions[activeTrailPositions.length - 1]];
    }

    if (!activeTrailEntity) {
      activeTrailEntity = viewer.entities.add({
        polyline: {
          positions: new Cesium.CallbackProperty(() => activeTrailPositions, false),
          width: 3,
          material: trailMaterial(color),
          clampToGround: false,
          // Straight segments (points are metres apart): GEODESIC re-arcs the whole dynamic run on every render
          // for nothing visible.
          arcType: Cesium.ArcType.NONE,
        },
      });
    }
  }

  /** Rebuild the whole 3D trail from the liveTrack store at the current geoid offset. Used when the
   *  geoid offset becomes known (corrects the first points) and on a clear/re-arm (store shrinks). */
  function rebuildLiveTrail3D() {
    if (!viewer) return;
    resetTrail3D();
    const pts = get(liveTrack);
    for (const pt of pts) appendTrailPoint3D(pt);
    trailConsumed = pts.length;
    viewer.scene.requestRender();
  }

  /** Wipe all source-specific map data (track + deco, live trail, UAV markers, home) and reset altitude/geoid
   *  + session state; the mission overlay is kept and re-placed. On leaving replay and on a DISARMED live
   *  connect (log → log and live → replay: top of updatePlaybackTrack3D). */
  function clearAllMapData() {
    if (!viewer) return;
    // Playback track + progressive shadow/curtain
    for (const e of playbackTrackParts) viewer.entities.remove(e);
    playbackTrackParts = [];
    if (playbackTrackEntity) {
      viewer.entities.remove(playbackTrackEntity);
      playbackTrackEntity = undefined;
    }
    clearDeco();
    decoValidTrack = [];
    // Live + pre-arm trails
    resetTrail3D();
    resetPreArmTrail3D();
    resetUavSmoothing();
    // Markers (live UAV, replay marker, home)
    if (uavEntity) { viewer.entities.remove(uavEntity); uavEntity = undefined; }
    if (playbackMarkerEntity) { viewer.entities.remove(playbackMarkerEntity); playbackMarkerEntity = undefined; }
    if (homeEntity) { viewer.entities.remove(homeEntity); homeEntity = undefined; }
    // Altitude / geoid / arm-session state
    geoidOffset = 0;
    startMslGps = 0;
    wasArmed = false;
    geoidGen++; geoidPromise = null;
    geoidComputed = false; geoidAtCraft = false;
    // Camera follow state (so it re-anchors on the new source)
    chaseInited = false;
    orbitInited = false;
    // Mission stays — re-place it at the reset geoid.
    scheduleMissionRender();
    viewer.scene.requestRender();
  }

  /** Geoid undulation N = cesiumGround_ellipsoid − copernicusGround_MSL (else `MSL + geoidOffset` sinks by tens
   *  of m). Concurrent callers share the promise; false = callers draw at 0. `fallbackGroundMsl` stands in for
   *  missing Copernicus, `atCraft` replaces an overlay's offset. */
  function computeGeoidOnce(lat: number, lon: number, fallbackGroundMsl?: number, atCraft = false): Promise<boolean> {
    if (geoidComputed && (geoidAtCraft || !atCraft)) return Promise.resolve(true);
    if (geoidPromise && (geoidPromiseAtCraft || !atCraft)) return geoidPromise; // join the in-flight computation
    if (!viewer || !worldTerrainRequested) return Promise.resolve(false);
    const v = viewer, gen = geoidGen;
    let run: Promise<boolean> | null = null;
    run = (async () => {
      try {
        const terrainProvider = await waitForTerrain(v);
        if (!terrainProvider) { console.warn('[Map3D] No terrain provider available, geoidOffset=0'); return false; }
        const refPos = Cesium.Cartographic.fromDegrees(lon, lat);
        const sampled = await Cesium.sampleTerrainMostDetailed(terrainProvider, [refPos]);
        if (!sampled[0] || sampled[0].height == null) return false;
        const copernicusGround = await invoke<number | null>('terrain_elevation', { lat, lon });
        const groundMsl = copernicusGround ?? fallbackGroundMsl;
        if (groundMsl == null) { console.warn('[Map3D] No ground MSL for geoid, geoidOffset=0'); return false; }
        if (gen !== geoidGen) return false; // a source switch happened mid-sample → discard
        if (geoidAtCraft && !atCraft) return true; // the aircraft's own sample came in meanwhile
        const replaced = geoidComputed;
        geoidOffset = sampled[0].height - groundMsl;
        geoidComputed = true;
        geoidAtCraft = atCraft;
        console.log(`[Map3D] Geoid N: ${geoidOffset.toFixed(1)}m (cesium=${sampled[0].height.toFixed(1)}, groundMSL=${groundMsl.toFixed(1)}${atCraft ? ', at the aircraft' : ''})`);
        // Overlays drawn at the offset this one replaces; the caller re-places mission and track.
        if (replaced) { void updateAirspaces3D(); updateRadar3D(); void updateGeozones3D(); customLayers3d?.geoidChanged(); }
        return true;
      } catch (e) {
        console.warn('[Map3D] Geoid sample failed', e);
        return false;
      } finally {
        if (geoidPromise === run) geoidPromise = null;
      }
    })();
    geoidPromise = run;
    geoidPromiseAtCraft = atCraft;
    return run;
  }

  /** Derive the geoid offset at the live aircraft and re-place the mission. Must stay a no-op once known: per
   *  telemetry frame it would re-render (and flicker) the waypoints. */
  async function ensureGeoid(lat: number, lon: number) {
    if (geoidAtCraft || geoidEnsuring === geoidGen) return;
    const gen = geoidGen;
    geoidEnsuring = gen;
    const had = geoidComputed;
    const ok = await computeGeoidOnce(lat, lon, undefined, true);
    if (geoidEnsuring === gen) geoidEnsuring = -1;
    if (gen !== geoidGen) return; // the scene changed meanwhile: its own frames ask again
    // No sample at the aircraft: an overlay's offset stands rather than being asked for per frame.
    if (!ok && had && geoidComputed) geoidAtCraft = true;
    // Re-place what was drawn at another offset: the mission and the full live trail.
    if (ok) { scheduleMissionRender(); rebuildLiveTrail3D(); viewer?.scene.requestRender(); }
  }

  /** Thin plain black, ground-clamped trail of GPS movement while disarmed. */
  function updatePreArmTrail3D(lat: number, lon: number) {
    if (!viewer) return;
    if (lastPreArmLat !== 0 || lastPreArmLon !== 0) {
      const a = Cesium.Cartesian3.fromDegrees(lon, lat, 0);
      const b = Cesium.Cartesian3.fromDegrees(lastPreArmLon, lastPreArmLat, 0);
      if (Cesium.Cartesian3.distance(a, b) < MIN_TRAIL_DIST_3D) return;
    }
    lastPreArmLat = lat;
    lastPreArmLon = lon;
    preArmPositions3D.push(Cesium.Cartesian3.fromDegrees(lon, lat, 0));
    if (preArmPositions3D.length >= 2) {
      if (preArmTrailEntity) viewer.entities.remove(preArmTrailEntity);
      preArmTrailEntity = viewer.entities.add({
        polyline: {
          positions: [...preArmPositions3D],
          width: 1,
          material: new Cesium.ColorMaterialProperty(Cesium.Color.BLACK.withAlpha(0.8)),
          clampToGround: true,
        },
      });
      viewer.scene.requestRender();
    }
  }

  function resetPreArmTrail3D() {
    if (preArmTrailEntity && viewer) { viewer.entities.remove(preArmTrailEntity); preArmTrailEntity = undefined; }
    preArmPositions3D = [];
    lastPreArmLat = 0;
    lastPreArmLon = 0;
    viewer?.scene.requestRender();
  }

  /** Reset the live trail (called when re-arming or clearing). */
  function resetTrail3D() {
    if (!viewer) return;
    for (const seg of trailSegments3D) {
      viewer.entities.remove(seg.entity);
    }
    trailSegments3D = [];
    if (activeTrailEntity) {
      viewer.entities.remove(activeTrailEntity);
      activeTrailEntity = undefined;
    }
    activeTrailPositions = [];
    trailCurrentColor3D = '';
    trailConsumed = 0;
    pendingTrailPos = undefined;
    pendingTrailColor = '';
    lastTrailLat = 0;
    lastTrailLon = 0;
  }

  // ── Playback Track ──

  // Only another track moves the camera: a new colour mode or late heights redraw the one that is shown.
  let drawnTrack: TelemetryRecord[] | null = null;
  // A draw is async (terrain, geoid) and a later request overtakes it: the newest one draws, and the
  // framing that an overtaken draw owed is still done.
  let playbackDrawGen = 0;
  let frameAfterDraw = false;

  $effect(() => {
    if (!viewer) return;
    void playbackHeightsRev;
    if (playbackTrack !== drawnTrack) frameAfterDraw = true;
    drawnTrack = playbackTrack;
    updatePlaybackTrack3D(playbackTrack, trackColorMode, playbackAltRelative, trackColorMode === 'agl' ? playbackAgl : null);
  });

  /** Terrain MSL (m) at a coordinate, or null when the sample is unavailable (offline / no coverage). */
  async function terrainGroundMsl(lat: number, lon: number): Promise<number | null> {
    try {
      return await invoke<number | null>('terrain_elevation', { lat, lon });
    } catch (e) {
      console.warn('[Map3D] terrain lookup failed', e);
      return null;
    }
  }

    async function updatePlaybackTrack3D(track: TelemetryRecord[], colorMode: TrackColorMode, altRelative: boolean, agl: TrackAgl | null) {
    if (!viewer) return;
    const gen = ++playbackDrawGen;

    // Mark a load in progress and drop the previous track reference up front: this function is async
    // (awaits terrain), and the playbackPoint effect may fire updateFlownDeco() during the await — the
    // guard + empty track stop it appending old (or mixing old+new) deco points.
    decoLoading = true;
    decoValidTrack = [];

    for (const e of playbackTrackParts) viewer.entities.remove(e);
    playbackTrackParts = [];
    clearDeco();
    if (playbackTrackEntity) {
      viewer.entities.remove(playbackTrackEntity);
      playbackTrackEntity = undefined;
    }

    // Loading a (new) replay track is a source switch: wipe any lingering live data — the persistent live
    // UAV, its trail, the home marker — so we don't stack markers / draw a line across continents. Reset
    // the live-geoid flag so a later live reconnect re-derives it. (Mission is kept.)
    if (track.length >= 2) {
      resetTrail3D();
      resetPreArmTrail3D();
      resetUavSmoothing();
      if (uavEntity) { viewer.entities.remove(uavEntity); uavEntity = undefined; }
      if (homeEntity) { viewer.entities.remove(homeEntity); homeEntity = undefined; }
      geoidGen++; geoidPromise = null;
      geoidComputed = false; geoidAtCraft = false;
    }

    if (track.length < 2) { decoValidTrack = []; decoLoading = false; return; }

    const firstPt = track.find(
      (p) => p.lat != null && p.lon != null && isValidGpsCoordinate(p.lat!, p.lon!) && p.alt_m != null
    );

    // Anchor: GPS MSL at the first fix (keeps a tower/rooftop start). CRSF/LTM carry arming-relative alt, which
    // would bury the track by the terrain elevation: they anchor on terrain at the start (as the live path's
    // captureGroundAnchor), so arming on a roof shifts them down by that height.
    startMslGps = firstPt?.alt_m ?? 0;
    if (altRelative && firstPt) {
      const ground = await terrainGroundMsl(firstPt.lat!, firstPt.lon!);
      if (gen !== playbackDrawGen) return;
      // No terrain sample (offline / gap in coverage) → keep the raw value rather than inventing one.
      if (ground != null) startMslGps = ground;
    }

    // Geoid offset from terrain only (not GPS alt), so it's the true MSL→ellipsoid conversion; waits for World
    // Terrain and shares the mission's single-flight path. The fallback ground is the start anchor above — never
    // the raw `alt_m`, which is near zero for relative protocols.
    if (firstPt) await computeGeoidOnce(firstPt.lat!, firstPt.lon!, startMslGps, true);
    if (gen !== playbackDrawGen) return;

    const validTrack = track.filter(
      (p) => p.lat != null && p.lon != null && isValidGpsCoordinate(p.lat!, p.lon!)
    );
    if (validTrack.length < 2) return;

    // DECIMATED: positions closer than TRACK_MIN_STEP_M are dropped (first/last kept) — hover phases pile
    // vertices on one spot that cost shader time forever and are invisible at width 5.
    function segmentToPositions3D(recs: TelemetryRecord[]): Cesium.Cartesian3[] {
      const out: Cesium.Cartesian3[] = [];
      for (let i = 0; i < recs.length; i++) {
        const pos = posFromRecord(recs[i]);
        if (out.length > 0 && i < recs.length - 1) {
          const prev = out[out.length - 1];
          if (Cesium.Cartesian3.distanceSquared(prev, pos) < TRACK_MIN_STEP_M * TRACK_MIN_STEP_M) continue;
        }
        out.push(pos);
      }
      return out;
    }

    // Static flight line for a segment: a coloured polyline with a black outline. The ground shadow +
    // altitude curtain are drawn separately and progressively (see updateFlownDeco), to grow behind the UAV.
    function addTrackLine(positions: Cesium.Cartesian3[], cssColor: string) {
      if (!viewer || positions.length < 2) return;
      const color = Cesium.Color.fromCssColorString(cssColor);
      playbackTrackParts.push(viewer.entities.add({
        polyline: {
          positions,
          width: 5,
          material: new Cesium.PolylineOutlineMaterialProperty({
            color: color.withAlpha(fpvAlpha(0.95)),
            outlineColor: Cesium.Color.BLACK.withAlpha(fpvAlpha(0.9)),
            outlineWidth: 2,
          }),
          clampToGround: false,
        },
      }));
    }

    let segments: TrackSegment[] = [];

    if (colorMode === 'flightmode') {
      segments = segmentTrackByFlightMode(validTrack as TelemetryRecord[]);
    } else if (colorMode === 'altitude' || colorMode === 'speed' || colorMode === 'signal') {
      const warnAlt = get(settings).warnAltitudeM ?? 120;
      const result =
        colorMode === 'altitude' ? segmentTrackByAltitude(validTrack as TelemetryRecord[], warnAlt) :
        colorMode === 'speed'    ? segmentTrackBySpeed(validTrack as TelemetryRecord[]) :
                                   segmentTrackBySignal(validTrack as TelemetryRecord[]);
      segments = result.segments;
    } else if (colorMode === 'agl' && agl) {
      segments = segmentTrackByAgl(validTrack, agl).segments;
    }

    let firstPosition: Cesium.Cartesian3 | undefined;
    let bounds: Cesium.Cartesian3[] = [];

    if (segments.length > 0) {
      // The segmenters add one point per record and open every later segment on the previous one's last
      // point, so a segment's records follow from the point counts alone.
      let next = 0;
      for (const [k, seg] of segments.entries()) {
        const start = k === 0 ? 0 : next - 1;
        const recs = validTrack.slice(start, start + seg.points.length);
        next = start + seg.points.length;
        if (seg.points.length < 2) continue;
        const positions = segmentToPositions3D(recs);
        if (positions.length < 2) continue;
        if (!firstPosition) firstPosition = positions[0];
        bounds.push(...positions);
        addTrackLine(positions, seg.color);
      }
      if (next !== validTrack.length) console.warn(`[Map3D] track segments cover ${next} of ${validTrack.length} records`);
    } else {
      // 'none', or AGL without terrain (yet): one plain line
      const positions = segmentToPositions3D(validTrack);
      if (positions.length < 2) { decoLoading = false; return; }
      firstPosition = positions[0];
      bounds = positions;
      addTrackLine(positions, '#f5a623');
    }

    // Hand the track to the progressive shadow/curtain renderer and draw the portion flown so far (full
    // track when not replaying).
    decoValidTrack = validTrack as TelemetryRecord[];
    decoColorMode = colorMode;
    decoPointColor = trackPointColorizer(
      decoValidTrack, colorMode, get(settings).warnAltitudeM ?? 120, agl,
    );
    decoThrottleUntil = 0; // clearDeco above reset the cursor
    decoLastFlown = 0;
    decoLoading = false;
    updateFlownDeco();
    scheduleMissionRender(); // geoidOffset may have changed → re-place the mission

    // Invisible anchor for the recenter fallback.
    if (firstPosition && bounds.length >= 2) {
      playbackTrackEntity = viewer.entities.add({
        position: firstPosition,
        point: { pixelSize: 0 }, // invisible
      });
      if (frameAfterDraw) {
        frameAfterDraw = false;
        needsInitialRecenter = false;
        frameTrack3d(bounds);
      }
    }

    // Re-place the replay model at the corrected height. The playbackPoint effect places it as soon as the
    // track loads — but that can run BEFORE this function's (async) geoid computation finishes, leaving the
    // model a few metres off the ground until the first position update. Now snap it onto the first point.
    if (playbackPoint) {
      resetUavSmoothing();
      updatePlaybackMarker3D(playbackPoint);
    }

    viewer.scene.requestRender();
  }

  // ── Progressive ground shadow + altitude curtain ── the flight LINE is full; shadow + curtain are drawn up to
  // the replay position (all of it when not replaying), chunked so the entity count stays bounded and only the
  // small in-progress chunk is redrawn.

  /** Ellipsoid height of a replay record; line, model, shadow and curtain all place it here. */
  function replayHeight(p: TelemetryRecord): number {
    if (p.height_msl != null) return p.height_msl + geoidOffset + CRAFT_LIFT_M;
    return startMslGps + geoidOffset + CRAFT_LIFT_M + (p.nav_alt_m ?? p.baro_alt_m ?? 0);
  }

  function posFromRecord(p: TelemetryRecord): Cesium.Cartesian3 {
    return Cesium.Cartesian3.fromDegrees(p.lon!, p.lat!, replayHeight(p));
  }

  /** One black ground-clamped shadow polyline. */
  function addShadowChunk(positions: Cesium.Cartesian3[]): Cesium.Entity {
    return viewer!.entities.add({
      polyline: {
        positions,
        width: 3,
        material: new Cesium.ColorMaterialProperty(Cesium.Color.BLACK.withAlpha(0.3)),
        clampToGround: true,
      },
    });
  }

  /** One coloured altitude-curtain wall. */
  function addCurtainChunk(positions: Cesium.Cartesian3[], cssColor: string): Cesium.Entity {
    const color = Cesium.Color.fromCssColorString(cssColor);
    return viewer!.entities.add({
      wall: {
        positions,
        minimumHeights: positions.map(() => 0),
        material: new Cesium.ColorMaterialProperty(color.withAlpha(0.22)),
        outline: false,
      },
    });
  }

  /** Drop the in-progress chunks' entities (they get recreated as they grow). */
  function reopenActiveChunk() {
    if (!viewer) return;
    if (decoActiveShadow) { viewer.entities.remove(decoActiveShadow); decoActiveShadow = undefined; }
    if (decoActiveCurtain) { viewer.entities.remove(decoActiveCurtain); decoActiveCurtain = undefined; }
  }

  /** Finalize the in-progress shadow chunk into the pending pool, consolidating the pool into a
   *  single entity once it covers SHADOW_MERGE_POINTS. Chunks join on a shared point, so the merge
   *  skips each subsequent chunk's first position — one continuous polyline, no zero-length legs. */
  function finalizeActiveShadow() {
    if (!viewer || shadowActivePos.length < 2) return;
    const positions = [...shadowActivePos];
    shadowPending.push({ entity: addShadowChunk(positions), positions });
    shadowPendingPoints += positions.length;
    if (shadowPendingPoints < SHADOW_MERGE_POINTS) return;
    const merged: Cesium.Cartesian3[] = [];
    for (const c of shadowPending) {
      viewer.entities.remove(c.entity);
      merged.push(...(merged.length ? c.positions.slice(1) : c.positions));
    }
    decoFinalized.push(addShadowChunk(merged));
    shadowPending = [];
    shadowPendingPoints = 0;
  }

  /** Turn the current in-progress curtain colour run into a permanent chunk. */
  function finalizeActiveCurtain() {
    if (!viewer || !curtainEnabled || curtainActivePos.length < 2) return;
    decoFinalized.push(addCurtainChunk([...curtainActivePos], decoActiveColor));
  }

  /** Remove all deco (finalized + pending + active) and reset the cursor. Also cancels any
   *  pending grow/rebuild timers so a stale timer can't repaint after a clear
   *  (e.g. a log switch drawing a chunk across the old + new track). */
  function clearDeco() {
    if (!viewer) return;
    if (decoRebuildTimer != null) { clearTimeout(decoRebuildTimer); decoRebuildTimer = null; }
    if (decoTrailingTimer != null) { clearTimeout(decoTrailingTimer); decoTrailingTimer = null; }
    for (const e of decoFinalized) viewer.entities.remove(e);
    decoFinalized = [];
    for (const c of shadowPending) viewer.entities.remove(c.entity);
    shadowPending = [];
    shadowPendingPoints = 0;
    reopenActiveChunk();
    shadowActivePos = [];
    curtainActivePos = [];
    decoActiveColor = '';
    decoRenderedCount = 0;
  }

  /** Append valid-track points [fromIdx, toIdx) to the deco — the shadow finalizing purely by size,
   *  the curtain on colour change or size — then redraw the small in-progress chunks. Finalized
   *  chunks are never touched. */
  function appendDeco(fromIdx: number, toIdx: number) {
    if (!viewer) return;
    reopenActiveChunk(); // we'll recreate the in-progress chunks at the end
    for (let i = fromIdx; i < toIdx; i++) {
      const p = decoValidTrack[i];
      if (!p || p.lat == null || p.lon == null) continue;
      const pos = posFromRecord(p);

      // Decimate exactly like the track line (TRACK_MIN_STEP_M): hover/slow phases pile hundreds of
      // points onto the same spot, and every one of them would fatten the ground primitives and the
      // walls. The range's last point is always taken so the deco tip stays at the craft.
      const lastPos = shadowActivePos[shadowActivePos.length - 1];
      if (
        lastPos && i < toIdx - 1 &&
        Cesium.Cartesian3.distanceSquared(lastPos, pos) < TRACK_MIN_STEP_M * TRACK_MIN_STEP_M
      ) continue;

      // Shadow: colour-blind, size-bounded.
      if (shadowActivePos.length >= DECO_CHUNK_MAX) {
        finalizeActiveShadow();
        shadowActivePos = [shadowActivePos[shadowActivePos.length - 1]]; // overlap for continuity
      }
      shadowActivePos.push(pos);

      // Curtain: colour runs (skipped entirely — including the colour lookup — when disabled).
      if (!curtainEnabled) continue;
      const color = decoPointColor(p);
      if (curtainActivePos.length === 0) {
        decoActiveColor = color;
        curtainActivePos = [pos];
        continue;
      }
      if (color !== decoActiveColor || curtainActivePos.length >= DECO_CHUNK_MAX) {
        finalizeActiveCurtain();
        curtainActivePos = [curtainActivePos[curtainActivePos.length - 1]]; // overlap for continuity
        decoActiveColor = color;
      }
      curtainActivePos.push(pos);
    }
    if (shadowActivePos.length >= 2) decoActiveShadow = addShadowChunk([...shadowActivePos]);
    if (curtainEnabled && curtainActivePos.length >= 2) {
      decoActiveCurtain = addCurtainChunk([...curtainActivePos], decoActiveColor);
    }
    viewer.scene.requestRender();
  }

  function computeFlownCount(): number {
    const pt = playbackPoint;
    if (!pt || pt.timestamp_ms == null) return decoValidTrack.length;
    let n = 0;
    for (const p of decoValidTrack) {
      if (p.timestamp_ms != null && p.timestamp_ms <= pt.timestamp_ms) n++;
      else break;
    }
    return n;
  }

  /** Debounced rebuild after reverse scrubbing — rebuild once, 1 s after the
   *  last backward movement, to the settled position (no per-tick flicker). */
  function armReverseRebuild() {
    if (decoRebuildTimer != null) clearTimeout(decoRebuildTimer);
    decoRebuildTimer = setTimeout(() => {
      decoRebuildTimer = null;
      clearDeco();
      const target = computeFlownCount();
      appendDeco(0, target);
      decoRenderedCount = target;
    }, 1000);
  }

  /** Grow (forward) the deco; on reverse scrub, hide it and rebuild after a
   *  short settle so rapid back-scrubbing doesn't flicker. */
  function updateFlownDeco() {
    if (!viewer || decoLoading) return; // a track load is mid-flight (async) — don't grow yet
    const flownCount = computeFlownCount();
    const goingBack = flownCount < decoLastFlown;
    decoLastFlown = flownCount;

    if (goingBack) {
      // Reverse → clear now, rebuild 1 s after the last backward movement.
      clearDeco();
      armReverseRebuild();
      return;
    }

    // Forward (or no change). A forward move cancels a pending reverse rebuild
    // and rebuilds immediately from the cleared state.
    if (decoRebuildTimer != null) { clearTimeout(decoRebuildTimer); decoRebuildTimer = null; }
    if (flownCount === decoRenderedCount) return;

    // Throttle bursts at 450 ms; the trailing call lands the exact extent on pause. Each growth rebuilds the
    // ground-clamped chunk (worker + shadow volume), so a faster throttle drags the GPU for the whole replay.
    const now = performance.now();
    if (now < decoThrottleUntil) {
      if (decoTrailingTimer == null) {
        decoTrailingTimer = setTimeout(() => { decoTrailingTimer = null; updateFlownDeco(); }, 450);
      }
      return;
    }
    decoThrottleUntil = now + 450;
    appendDeco(decoRenderedCount, flownCount); // forward → continue the chunks
    decoRenderedCount = flownCount;
  }

  /** Full deco rebuild at the current extent (curtain toggled on/off). */
  function forceDecoRebuild() {
    if (decoRebuildTimer != null) { clearTimeout(decoRebuildTimer); decoRebuildTimer = null; }
    clearDeco();
    decoThrottleUntil = 0;
    decoLastFlown = 0;
    updateFlownDeco();
  }

  // ── Mission overlay ── mirrors the 2D map (same marker SVGs as billboards, same line styles) as an
  // always-visible overlay (depthFailMaterial / disableDepthTestDistance), plus a dashed drop-line per WP.

  const LAUNCH_SVG = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 44" width="32" height="44">
    <path d="M16 44 C16 44 2 24 2 16 A14 14 0 1 1 30 16 C30 24 16 44 16 44Z" fill="#f39c12" stroke="#fff" stroke-width="2"/>
    <text x="16" y="20" text-anchor="middle" fill="#fff" font-size="13" font-weight="bold" font-family="sans-serif">L</text></svg>`;

  /** Same size factor as the 2D markers (Map.svelte `.mission-wp-icon`). */
  const WP_3D_SCALE = 0.85;
  /** Raster the icon SVG at the display's pixel density: Cesium rasterizes a data-URI SVG at its intrinsic
   *  size and draws billboards in CSS px, which blurs at high DPR. */
  function sharpSvg(svg: string): string {
    const k = Math.min(3, Math.max(1, Math.ceil(window.devicePixelRatio || 1)));
    if (k === 1) return svg;
    return svg.replace(/width="(\d+)" height="(\d+)"/, (_m, w, h) => `width="${Number(w) * k}" height="${Number(h) * k}"`);
  }

  function missionBillboard(lon: number, lat: number, height: number, svg: string, w: number, h: number, ax: number, ay: number, alpha = 1) {
    const f = WP_3D_SCALE;
    const ent = viewer!.entities.add({
      position: new SwitchPosition(Cesium.Cartesian3.fromDegrees(lon, lat, height)),
      billboard: {
        image: 'data:image/svg+xml,' + encodeURIComponent(sharpSvg(svg)),
        width: w * f, height: h * f,
        pixelOffset: new Cesium.Cartesian2((w / 2 - ax) * f, (h / 2 - ay) * f),
        disableDepthTestDistance: Number.POSITIVE_INFINITY, // overlay, never occluded
        color: alpha < 1 ? Cesium.Color.WHITE.withAlpha(alpha) : Cesium.Color.WHITE,
      },
    });
    missionEntities.push(ent);
  }

  // ── Active waypoint pulse (mirrors the 2D `mission-wp-active`: the marker itself pulses, 2 s period) ──
  /** 0→1→0 over a 2 s period (matches the 2D keyframe), evaluated per frame while continuous-rendering. */
  function wpPulse01(): number {
    return 0.5 + 0.5 * Math.sin((Date.now() / 1000) * Math.PI); // sin(π·t) → 2 s period
  }
  /** Soft radial green glow, drawn BEHIND the active WP marker and sized to cover its body, with pulsing
   *  alpha + scale (mimics the 2D marker's green drop-shadow "glow" pulse — no icon size change). Anchored
   *  like the marker (same verticalOrigin) so it sits over the icon, not at the on-ground tip. */
  const WP_GLOW_SVG =
    '<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64" viewBox="0 0 64 64">' +
    '<defs><radialGradient id="g" cx="50%" cy="50%" r="50%">' +
    '<stop offset="0%" stop-color="#7CFF3A" stop-opacity="1"/>' +
    '<stop offset="45%" stop-color="#59aa29" stop-opacity="0.7"/>' +
    '<stop offset="100%" stop-color="#59aa29" stop-opacity="0"/></radialGradient></defs>' +
    '<circle cx="32" cy="32" r="32" fill="url(#g)"/></svg>';
  function addActiveWpGlow(lon: number, lat: number, height: number, spec: ReturnType<typeof wpIconSpec>) {
    // Centre the glow on the marker's HEAD: ~0.64·h above the tip for bottom-anchored teardrops, the centre for
    // centred icons. CENTER origin + fixed pixelOffset tracks the marker at any zoom and lets the scale pulse
    // grow symmetrically.
    const bottomAnchored = spec.anchorY >= spec.height - 1;
    const headUpPx = (bottomAnchored ? spec.height * 0.64 : spec.height / 2 - spec.anchorY) * WP_3D_SCALE;
    const d = spec.width * 1.3 * WP_3D_SCALE; // ≈ the head diameter + halo bleed
    const ent = viewer!.entities.add({
      position: new SwitchPosition(Cesium.Cartesian3.fromDegrees(lon, lat, height)),
      billboard: {
        image: 'data:image/svg+xml,' + encodeURIComponent(WP_GLOW_SVG),
        width: d, height: d,
        horizontalOrigin: Cesium.HorizontalOrigin.CENTER,
        verticalOrigin: Cesium.VerticalOrigin.CENTER,
        pixelOffset: new Cesium.Cartesian2(0, -headUpPx), // negative Y = up (onto the head)
        disableDepthTestDistance: Number.POSITIVE_INFINITY,
        scale: new Cesium.CallbackProperty(() => 0.9 + 0.35 * wpPulse01(), false),
        color: new Cesium.CallbackProperty(() => Cesium.Color.WHITE.withAlpha(0.2 + 0.65 * wpPulse01()), false),
      },
    });
    missionEntities.push(ent);
  }

  /** Keep the pulses (active-WP glow, radar alerts) animating WITHOUT continuous rendering: a ~12 fps
   *  interval requestRender is enough for a glow; holding requestRenderMode off kept the GPU at 100% even
   *  paused. Only the Performance tab's fps overlay still forces continuous rendering. */
  let pulseTicker: ReturnType<typeof setInterval> | undefined;
  function syncContinuousRender() {
    if (!viewer) return;
    let anyAlert = false;
    for (const rec of radar3dRecs.values()) if (rec.alertLevel) { anyAlert = true; break; }
    const forceCont = get(perf3dForceContinuous);
    viewer.scene.requestRenderMode = !forceCont;
    const pulsing = wpPulseActive || anyAlert;
    if (pulsing && pulseTicker == null) {
      pulseTicker = setInterval(() => viewer?.scene.requestRender(), 80);
    } else if (!pulsing && pulseTicker != null) {
      clearInterval(pulseTicker);
      pulseTicker = undefined;
    }
  }

  // Overlay mission line — a depth-test-free Primitive, visible through terrain like the billboards without
  // the z-fighting of an Entity material + depthFailMaterial pair. Straight (ArcType.NONE), never writes depth.
  function missionLine(positions: Cesium.Cartesian3[], cssColor: string, alpha: number, width: number, dash: boolean) {
    if (!viewer || positions.length < 2) return;
    const color = Cesium.Color.fromCssColorString(cssColor).withAlpha(alpha);
    const material = dash
      ? Cesium.Material.fromType('PolylineDash', { color, dashLength: 16 })
      : Cesium.Material.fromType('Color', { color });
    const prim = new Cesium.Primitive({
      geometryInstances: new Cesium.GeometryInstance({
        geometry: new Cesium.PolylineGeometry({
          positions,
          width,
          arcType: Cesium.ArcType.NONE,
          vertexFormat: Cesium.PolylineMaterialAppearance.VERTEX_FORMAT,
        }),
      }),
      appearance: new Cesium.PolylineMaterialAppearance({
        material,
        translucent: true,
        // No depth test (always on top) + no depth write (doesn't occlude markers) → no terrain z-fight.
        // getDefaultRenderState builds a correct translucent render state; it exists at runtime but is
        // missing from the Cesium TS typings.
        // @ts-expect-error — getDefaultRenderState is untyped in the Cesium typings
        renderState: Cesium.Appearance.getDefaultRenderState(true, false, {
          depthTest: { enabled: false },
          depthMask: false,
        }),
      }),
      asynchronous: false, // build now → no one-frame flash on rebuild
    });
    viewer.scene.primitives.add(prim);
    missionPrimitives.push(prim);
  }

  /** `missionLine` for many runs of one style in a single primitive (one draw call). */
  function missionLines(runs: Cesium.Cartesian3[][], cssColor: string, alpha: number, width: number, dash: boolean) {
    if (!viewer) return;
    const instances = runs.filter((r) => r.length >= 2).map((positions) => new Cesium.GeometryInstance({
      geometry: new Cesium.PolylineGeometry({
        positions, width, arcType: Cesium.ArcType.NONE, vertexFormat: Cesium.PolylineMaterialAppearance.VERTEX_FORMAT,
      }),
    }));
    if (instances.length === 0) return;
    const color = Cesium.Color.fromCssColorString(cssColor).withAlpha(alpha);
    const prim = new Cesium.Primitive({
      geometryInstances: instances,
      appearance: new Cesium.PolylineMaterialAppearance({
        material: dash ? Cesium.Material.fromType('PolylineDash', { color, dashLength: 16 }) : Cesium.Material.fromType('Color', { color }),
        translucent: true,
        // @ts-expect-error — getDefaultRenderState is untyped in the Cesium typings
        renderState: Cesium.Appearance.getDefaultRenderState(true, false, { depthTest: { enabled: false }, depthMask: false }),
      }),
      asynchronous: false,
    });
    viewer.scene.primitives.add(prim);
    missionPrimitives.push(prim);
  }

  function scheduleMissionRender() { void renderMission3D(); }

  // ── Unified mission overlay (INAV + ArduPilot) ── one renderer, geoid path and primitive set; a thin
  // adapter per autopilot (buildInavModel / buildArduModel) resolves waypoints to a protocol-neutral
  // `Mission3DModel` in pure MSL, which `renderMission3D` draws.

  interface P3 { lat: number; lon: number; altMsl: number; }
  interface Mission3DWp {
    lat: number; lon: number; altMsl: number;
    ground: number | null;        // terrain MSL beneath the WP (drop-line target); null = no terrain
    spec: WpIconSpec;             // shared icon SVG spec (same source 2D uses)
    active: boolean;              // FC's current target WP → pulsing glow
    greyed: boolean;              // dimmed (beyond the mission end, INAV)
  }
  interface Mission3DLine { positions: P3[]; color: string; alpha: number; width: number; dashed: boolean; }
  interface Mission3DLineSet { runs: P3[][]; color: string; alpha: number; width: number; dashed: boolean; }
  interface Mission3DModel {
    wps: Mission3DWp[];
    lines: Mission3DLine[];       // flight path + jump/RTH/launch connectors, pre-styled
    lineSets: Mission3DLineSet[]; // terrain-following legs and their drop lines, one primitive per style
    launch: { lat: number; lon: number; groundMsl: number | null } | null; // orange "L" billboard (INAV)
    geoidRef: { lat: number; lon: number } | null; // reference point for the geoid offset
  }

  /** The markers as drawn, at their flight altitude — what a camera move to a waypoint aims at. */
  let drawnWps: { lat: number; lon: number; cart: Cesium.Cartesian3 }[] = [];

  /** Draw a resolved mission model. Pure + synchronous: the geoid offset is applied here (the model is
   *  MSL), so the build stays protocol-neutral and terrain/geoid handling lives in one place. */
  function drawMission3DModel(model: Mission3DModel) {
    if (!viewer) return;
    const toCart = (p: P3) => Cesium.Cartesian3.fromDegrees(p.lon, p.lat, p.altMsl + geoidOffset);

    // Lines (flight path, jump/RTH/launch connectors). No depth test: drawn in this order, turn lines over the legs.
    for (const set of model.lineSets) missionLines(set.runs.map((r) => r.map(toCart)), set.color, set.alpha, set.width, set.dashed);
    for (const ln of model.lines) {
      if (ln.positions.length < 2) continue;
      missionLine(ln.positions.map(toCart), ln.color, ln.alpha, ln.width, ln.dashed);
    }

    // Launch "L" marker (the adapter already applied its visibility gating).
    if (model.launch) {
      const h = (model.launch.groundMsl ?? 0) + geoidOffset;
      missionBillboard(model.launch.lon, model.launch.lat, h, LAUNCH_SVG, 32, 44, 16, 44);
    }

    // Waypoints — drop-line to the ground, active-WP glow (behind), then the marker billboard.
    let anyActiveWp = false;
    drawnWps = [];
    for (const wp of model.wps) {
      const top = toCart(wp);
      drawnWps.push({ lat: wp.lat, lon: wp.lon, cart: top });
      if (wp.ground != null) {
        const bottom = toCart({ lat: wp.lat, lon: wp.lon, altMsl: wp.ground });
        missionLine([top, bottom], '#000000', 0.85, 3.5, true);  // outline
        missionLine([top, bottom], '#ffffff', 0.95, 1.5, true);  // white dashed
      }
      const h = wp.altMsl + geoidOffset;
      if (wp.active) { addActiveWpGlow(wp.lon, wp.lat, h, wp.spec); anyActiveWp = true; }
      missionBillboard(wp.lon, wp.lat, h, wp.spec.svg, wp.spec.width, wp.spec.height, wp.spec.anchorX, wp.spec.anchorY, wp.greyed ? 0.35 : 1);
    }

    wpPulseActive = anyActiveWp;
    // Recolour the violating legs in sync with the mission line (same geoidOffset + redraw timing) so the
    // red sits exactly on the path — not a stale overlay drawn before the geoid resolved.
    updateGeozoneViolations3D();
    syncContinuousRender(); // (de)activate continuous rendering for the pulse
    viewer.scene.requestRender();
  }

  async function renderMission3D() {
    if (!viewer) return;
    const token = ++missionRenderToken;

    // Build the protocol-neutral model (only async part: terrain sampling). Replay → follow the MISSION
    // toggle; planning/live → always shown.
    const visible = !curReplayActive || curShowMission;
    // 'inav' is the discriminator, NOT 'ardupilot': PX4 is its own system value on the ArduPilot mission stack.
    const model = !visible
      ? null
      : curAutopilotSystem === 'inav'
        ? await buildInavModel(token)
        : await buildArduModel(token);
    if (token !== missionRenderToken || !viewer) return; // superseded while building

    // The mission sits at `altMsl + geoidOffset`, so the offset must be ready before we draw.
    // computeGeoidOnce is single-flight + cached: a track/live fix may already be computing it.
    if (!geoidComputed && model?.geoidRef) {
      await computeGeoidOnce(model.geoidRef.lat, model.geoidRef.lon);
      if (token !== missionRenderToken || !viewer) return; // superseded while awaiting
    }

    // Skip the redraw when the result is visually identical: many triggers (jittering HOME, redundant store
    // sets) change nothing, and rebuilding identical entities drops a frame on the depth-tested polylines.
    // Quantised so sub-metre FC jitter doesn't count.
    const sig = model ? missionModelSignature(model) : '';
    if (sig === lastMissionSig && missionEntities.length > 0) return;
    lastMissionSig = sig;

    // From here it's synchronous: clear the old entities/primitives and draw the new ones in the SAME
    // frame, so the overlay never blanks between renders (no async gap — fixes the flicker on home ticks).
    for (const e of missionEntities) viewer.entities.remove(e);
    missionEntities = [];
    for (const p of missionPrimitives) viewer.scene.primitives.remove(p);
    missionPrimitives = [];
    if (!model) { drawnWps = []; wpPulseActive = false; syncContinuousRender(); viewer.scene.requestRender(); return; }
    drawMission3DModel(model);
  }

  /** A quantised fingerprint of the drawn model: positions to ~0.5 m, plus colours/flags/icon hashes.
   *  Identical fingerprint ⇒ nothing visible changed ⇒ skip the redraw (avoids polyline-rebuild flicker). */
  function missionModelSignature(m: Mission3DModel): string {
    const q = (n: number) => Math.round(n * 2) / 2;            // 0.5 m for heights
    const qc = (n: number) => Math.round(n * 2e5) / 2e5;       // ≈ 0.55 m for lat/lon
    const hash = (s: string) => { let h = 5381; for (let i = 0; i < s.length; i++) h = ((h << 5) + h + s.charCodeAt(i)) | 0; return h; };
    const parts: string[] = [`g${q(geoidOffset)}`];
    for (const w of m.wps) parts.push(`w${qc(w.lat)},${qc(w.lon)},${q(w.altMsl)},${w.active ? 1 : 0},${w.greyed ? 1 : 0},${hash(w.spec.svg)}`);
    for (const ln of m.lines) {
      let lp = `l${ln.color}${ln.dashed ? 'd' : ''}${ln.width}`;
      for (const p of ln.positions) lp += `;${qc(p.lat)},${qc(p.lon)},${q(p.altMsl)}`;
      parts.push(lp);
    }
    for (const set of m.lineSets) {
      let lp = `s${set.color}${set.dashed ? 'd' : ''}${set.width}`;
      for (const r of set.runs) {
        lp += '/';
        for (const p of r) lp += `;${qc(p.lat)},${qc(p.lon)},${q(p.altMsl)}`;
      }
      parts.push(lp);
    }
    if (m.launch) parts.push(`L${qc(m.launch.lat)},${qc(m.launch.lon)},${q(m.launch.groundMsl ?? 0)}`);
    return parts.join('|');
  }

  // ── INAV mission adapter ──
  /** Signature of the inputs that drive resolveMissionAltitudes (positions + alt-frame + launch). */
  function inavAltInputSig(wps: Waypoint[], launch: { lat: number; lng: number } | null): string {
    const parts: string[] = [launch ? `L${launch.lat.toFixed(7)},${launch.lng.toFixed(7)}` : 'L-'];
    for (let i = 0; i < wps.length; i++) {
      const w = wps[i];
      if (!hasLocation(w.action) || (w.lat === 0 && w.lon === 0)) continue;
      parts.push(`${i}:${w.lat},${w.lon},${w.altitude},${w.alt_mode ?? -1},${w.p3}`);
    }
    return parts.join('|');
  }

  async function buildInavModel(token: number): Promise<Mission3DModel | null> {
    const wps = curMission.waypoints;
    const firstGeoIdx = wps.findIndex((w) => hasLocation(w.action) && !(w.lat === 0 && w.lon === 0));
    if (firstGeoIdx < 0) return null;

    const curLaunch = curStartRef3d && { lat: curStartRef3d.lat, lng: curStartRef3d.lon };
    // Reuse the cached terrain resolution when the altitude-relevant inputs are unchanged (e.g. a 3D
    // re-open) — only the cheap model build below re-runs. Otherwise resolve + cache.
    const altSig = inavAltInputSig(wps, curLaunch);
    let alts: Map<number, WpMsl>;
    let launchGround: number | null;
    if (inavAltCache && inavAltCache.sig === altSig) {
      ({ alts, launchGround } = inavAltCache);
    } else {
      ({ alts, launchGround } = await resolveMissionAltitudes(wps, curLaunch));
      if (token !== missionRenderToken) return null;
      inavAltCache = { sig: altSig, alts, launchGround };
    }

    const wpMsl = (i: number): P3 | null => {
      const a = alts.get(i);
      return a ? { lat: toDeg(wps[i].lat), lon: toDeg(wps[i].lon), altMsl: a.altMsl } : null;
    };

    const displayNums = buildDisplayNumbers(wps);
    const endIdx = findMissionEndIndex(wps);
    const model: Mission3DModel = {
      wps: [], lines: [], lineSets: [], launch: null,
      geoidRef: { lat: toDeg(wps[firstGeoIdx].lat), lon: toDeg(wps[firstGeoIdx].lon) },
    };

    if (curLaunch) {
      const fp = wpMsl(firstGeoIdx);
      if (fp) {
        const launchP: P3 = { lat: curLaunch.lat, lon: curLaunch.lng, altMsl: launchGround ?? 0 };
        model.lines.push({ positions: [launchP, fp], color: '#f39c12', alpha: 0.7, width: 2, dashed: true });
        // The marker is the reference while one is shown: `launchGround` is its ground.
        const sm = curStartMarker3d;
        if (sm) model.launch = { lat: sm.lat, lon: sm.lon, groundMsl: launchGround ?? 0 };
      }
    }

    const fpActive: P3[] = [];
    const fpGreyed: P3[] = [];
    for (let i = 0; i < wps.length; i++) {
      const wp = wps[i];
      if (!hasLocation(wp.action) || (wp.lat === 0 && wp.lon === 0)) {
        if (wp.action === WpAction.Jump && wp.p1 > 0) {
          const src = findPreviousGeoWp(wps, i);
          const tgtIdx = wp.p1 - 1;
          const srcIdx = src ? wps.indexOf(src) : -1;
          const a = srcIdx >= 0 ? wpMsl(srcIdx) : null;
          const b = hasLocation(wps[tgtIdx]?.action) ? wpMsl(tgtIdx) : null;
          if (a && b) model.lines.push({ positions: [a, b], color: '#8e44ad', alpha: 0.8, width: 3, dashed: true });
        }
        if (wp.action === WpAction.Rth) {
          const src = findPreviousGeoWp(wps, i);
          const srcIdx = src ? wps.indexOf(src) : -1;
          const a = srcIdx >= 0 ? wpMsl(srcIdx) : null;
          const b: P3 | null = curLaunch ? { lat: curLaunch.lat, lon: curLaunch.lng, altMsl: launchGround ?? 0 } : null;
          if (a && b) model.lines.push({ positions: [a, b], color: '#e67e22', alpha: 0.7, width: 2, dashed: true });
        }
        continue;
      }
      const p = wpMsl(i);
      if (!p) continue;
      const a = alts.get(i);
      const greyed = endIdx >= 0 && i > endIdx;
      if (isFlightPathWp(wp.action)) {
        if (!greyed) fpActive.push(p);
        else {
          if (fpGreyed.length === 0 && fpActive.length > 0) fpGreyed.push(fpActive[fpActive.length - 1]);
          fpGreyed.push(p);
        }
      }
      model.wps.push({
        lat: p.lat, lon: p.lon, altMsl: p.altMsl, ground: a?.ground ?? null,
        spec: wpIconSpec(wp, displayNums.get(i) ?? 0, false),
        active: !greyed && curActiveWp3d > 0 && wp.number === curActiveWp3d,
        greyed,
      });
    }

    if (fpActive.length > 1) model.lines.push({ positions: fpActive, color: MISSION_PATH_COLOR, alpha: 0.8, width: 3, dashed: false });
    if (fpGreyed.length > 1) model.lines.push({ positions: fpGreyed, color: '#666666', alpha: 0.4, width: 2, dashed: true });
    if (curTurns3d) {
      const home = curStartRef3d && { lat: curStartRef3d.lat, lon: curStartRef3d.lon };
      const heights = { start: curLaunch ? launchGround : null, at: (i: number) => alts.get(i)?.altMsl ?? null };
      pushTurnLines(model, inavTurnPreview(wps, home, curTurns3d, heights), turnPreviewApproximate(curTurns3d));
    }
    return model;
  }

  /** The 2D turn preview's corners at the path's heights; a corner without them is left out. */
  function pushTurnLines(model: Mission3DModel, corners: TurnCorner[], approximate: boolean) {
    for (const c of corners) {
      const h = c.heights;
      if (!h) continue;
      const positions = c.points.map((p, k) => ({ lat: p.lat, lon: p.lon, altMsl: h[k] }));
      model.lines.push({ positions, color: '#ffffff', alpha: 0.9, width: 1.5, dashed: approximate });
    }
  }

  /** Legs into a terrain-frame item along their flown path; null when superseded while sampling. */
  async function arduFlownLegs(
    wps: ArduWaypoint[], ctx: ArduPosContext, fp: P3[], fpIdx: number[], alts: Map<number, ArduWpAlt>, token: number,
  ): Promise<(FlownPoint[] | null)[] | null> {
    const tm = curTerrainModel3d;
    const follows = fp.map((_, s) => !!tm && arduFollowsTerrain(wps[fpIdx[s]], curAutopilotSystem));
    if (!tm || !follows.some((f) => f)) return fp.slice(1).map(() => null);
    const cmds = arduRouteCommands(wps, ctx).cmds;
    const nodes: RouteNode[] = fp.map((p, s) => ({
      lat: p.lat, lon: p.lon, altMsl: p.altMsl, ground: alts.get(fpIdx[s])?.ground ?? null,
      follows: follows[s], speedMs: cmds[fpIdx[s]]?.point?.legSpeedMs ?? null,
    }));
    const sig = JSON.stringify(tm) + nodes.map((n) => `${n.lat},${n.lon},${n.altMsl},${n.ground},${n.follows ? 1 : 0},${n.speedMs}`).join(';');
    if (arduFlownCache?.sig === sig) return arduFlownCache.legs;
    const legs = await flownRouteLegs(nodes, tm);
    // Kept even when superseded: the next build may ask for the same legs.
    arduFlownCache = { sig, legs };
    if (token !== missionRenderToken) return null;
    console.debug('[3d] terrain-following legs', { model: tm, legs: legs.filter((l) => l).length });
    return legs;
  }

  // Above it a leg keeps every n-th sample; the section boundaries are interpolated either way.
  const TERRAIN_LEG_MAX_VERTICES = 400;

  function addLineRun(model: Mission3DModel, run: P3[], color: string, alpha: number, width: number, dashed: boolean) {
    let set = model.lineSets.find((x) => x.color === color && x.alpha === alpha && x.width === width && x.dashed === dashed);
    if (!set) { set = { runs: [], color, alpha, width, dashed }; model.lineSets.push(set); }
    set.runs.push(run);
  }

  /** The 2D layer's pattern on the flown path, a thin drop line at each section boundary. */
  function pushTerrainLeg(model: Mission3DModel, leg: FlownPoint[], dashed: boolean) {
    const stride = Math.ceil(leg.length / TERRAIN_LEG_MAX_VERTICES);
    const pts = stride > 1 ? leg.filter((_, i) => i % stride === 0 || i === leg.length - 1) : leg;
    const lerp = (a: FlownPoint, b: FlownPoint, t: number): FlownPoint => ({
      lat: a.lat + (b.lat - a.lat) * t, lon: a.lon + (b.lon - a.lon) * t, altMsl: a.altMsl + (b.altMsl - a.altMsl) * t,
      ground: a.ground != null && b.ground != null ? a.ground + (b.ground - a.ground) * t : null, dist: a.dist + (b.dist - a.dist) * t,
    });
    const p3 = (p: FlownPoint): P3 => ({ lat: p.lat, lon: p.lon, altMsl: p.altMsl });
    for (const run of legPatternRuns(pts, (p) => p.dist, lerp)) {
      addLineRun(model, run.pts.map(p3), run.joint ? TERRAIN_LEG_JOINT_COLOR : MISSION_PATH_COLOR, 0.8, 3, dashed);
    }
    legSectionRuns(pts, (p) => p.dist, lerp).forEach((run, k) => {
      const top = run[0];
      if (k > 0 && top.ground != null) addLineRun(model, [p3(top), { lat: top.lat, lon: top.lon, altMsl: top.ground }], '#ffffff', 0.6, 1, false);
    });
  }

  // ── ArduPilot mission adapter ──
  // The location/altitude resolution is ArduPilot-specific (MavCmd + per-WP frame, takeoff anchoring);
  // everything visual then flows through the shared model + renderer.

  /** The REL base without a take-off position: the FC home, else a positioned take-off, else the centroid. */
  function arduTakeoffLatLon3d(wps: ArduWaypoint[]): { lat: number; lon: number } | null {
    if (curHome3d.set && curHome3d.source === 'fc') return { lat: curHome3d.lat, lon: curHome3d.lon };
    const tk = wps.find((w) => cmdIsTakeoff(w.command) && !(w.lat === 0 && w.lon === 0));
    if (tk) return { lat: tk.lat / 1e7, lon: tk.lon / 1e7 };
    let sLat = 0, sLon = 0, n = 0;
    for (const w of wps) {
      if (cmdIsTakeoff(w.command) || !cmdHasLocation(w.command)) continue;
      if (w.lat === 0 && w.lon === 0) continue;
      sLat += w.lat / 1e7; sLon += w.lon / 1e7; n++;
    }
    return n > 0 ? { lat: sLat / n, lon: sLon / n } : null;
  }

  /** Every input of the ArduPilot altitude resolution; a change re-samples the terrain. */
  function arduAltInputSig(wps: ArduWaypoint[], anchor: ArduTakeoffAnchor | null, fb: ArduTakeoffFallback | null, ref: StartReference | null): string {
    const h = curHome3d;
    const conn = get(connection).status === 'connected' ? 1 : 0;
    // The system is an input: it decides where a take-off is.
    const parts: string[] = [`S${curAutopilotSystem}`, `H${h.set ? 1 : 0},${h.source},${h.lat.toFixed(7)},${h.lon.toFixed(7)},${h.alt},${homeShift3d}`, `C${conn}`];
    if (anchor) parts.push(`A${anchor.kind},${anchor.lat.toFixed(7)},${anchor.lon.toFixed(7)}`);
    if (fb?.planned) parts.push(`P${fb.planned.lat.toFixed(7)},${fb.planned.lon.toFixed(7)}`);
    if (fb?.replayHome) parts.push(`R${fb.replayHome.lat.toFixed(7)},${fb.replayHome.lon.toFixed(7)}`);
    if (ref) parts.push(`S${ref.kind},${ref.lat.toFixed(7)},${ref.lon.toFixed(7)}`);
    for (let i = 0; i < wps.length; i++) {
      const w = wps[i];
      parts.push(`${i}:${w.command},${arduAltRef(w)},${w.lat},${w.lon},${w.alt}`);
    }
    return parts.join('|');
  }

  async function buildArduModel(token: number): Promise<Mission3DModel | null> {
    const wps = curArduMission;
    const hasGeo = wps.some((w) => cmdHasLocation(w.command) && (cmdIsTakeoff(w.command) || !(w.lat === 0 && w.lon === 0)));
    if (!hasGeo) return null;

    const g = wps.find((w) => cmdHasLocation(w.command) && !cmdIsTakeoff(w.command) && !(w.lat === 0 && w.lon === 0));
    const geoidRef = g ? { lat: g.lat / 1e7, lon: g.lon / 1e7 } : (curHome3d.set ? { lat: curHome3d.lat, lon: curHome3d.lon } : null);

    // `anchor` and `fb` exist on ArduPilot only.
    const ardu = curAutopilotSystem === 'ardupilot';
    const anchor = ardu ? curArduAnchor3d : null;
    const fb = ardu ? curArduFallback3d : null;
    const ctx = arduPosContext(curAutopilotSystem, wps, anchor, curArduFallback3d, curClimbOut3d);
    const tk = ctx.takeoffs;
    const tkPos = tk && firstTakeoffPos(tk);
    // Only where no take-off places the REL base: a vehicle reference moves with every fix.
    const ref = tkPos ? null : curStartRef3d;

    // Reuse the cached terrain resolution (home-ref + per-WP grounds) when the altitude-relevant inputs
    // are unchanged (e.g. a 3D re-open); only the cheap model build re-runs. Otherwise resolve.
    const altSig = arduAltInputSig(wps, anchor, fb, ref);
    let alts: Map<number, ArduWpAlt>;
    let homeRefMsl: number | null;
    if (arduAltCache && arduAltCache.sig === altSig) {
      ({ alts, homeRefMsl } = arduAltCache);
    } else {
      // REL base: the FC home's MSL. Else the terrain at a replay's start, under the first take-off or the
      // start reference, else under a positioned take-off or the centroid.
      homeRefMsl = (curHome3d.set && curHome3d.source === 'fc') ? curHome3d.alt + homeShift3d : null;
      if (homeRefMsl == null) {
        const base = fb?.replayHome || tkPos || ref || arduTakeoffLatLon3d(wps);
        if (base) {
          homeRefMsl = await invoke<number | null>('terrain_elevation', { lat: base.lat, lon: base.lon });
          if (token !== missionRenderToken) return null;
        }
      }
      alts = await resolveArduMissionAltitudes(wps, homeRefMsl, ctx);
      if (token !== missionRenderToken) return null;
      arduAltCache = { sig: altSig, alts, homeRefMsl };
    }

    const wpMsl = (i: number): P3 | null => {
      const a = alts.get(i);
      return a ? { lat: a.lat, lon: a.lon, altMsl: a.altMsl } : null;
    };

    const model: Mission3DModel = { wps: [], lines: [], lineSets: [], launch: null, geoidRef };
    const fp: P3[] = [];
    const fpIdx: number[] = [];

    for (let i = 0; i < wps.length; i++) {
      const wp = wps[i];
      if (cmdHasLocation(wp.command) || cmdStandaloneCoordinate(wp.command)) {
        const a = alts.get(i);
        const p = a ? wpMsl(i) : null;
        if (a && p) {
          // A PX4 plane's climb-out take-off: the path starts above the start reference, dashed toward the item.
          const climbOut = isClimbOutTakeoff(i, ctx);
          const start = climbOut ? (ctx.climbOut?.start ?? null) : null;
          if (start) {
            const s3: P3 = { lat: start.lat, lon: start.lon, altMsl: p.altMsl };
            fp.push(s3); fpIdx.push(i);
            if (!locatedAtZero(wp)) model.lines.push({ positions: [s3, p], color: MISSION_PATH_COLOR, alpha: 0.8, width: 2, dashed: true });
          } else if (cmdHasLocation(wp.command) && !climbOut) { fp.push(p); fpIdx.push(i); }
          const displayNum = i + 1;
          const tkKind = tk?.get(i)?.kind;
          // Unlike 2D the take-off stays visible: it floats at its climb height above its anchor, the "H" stays on
          // the ground. Anchored, it is the round marker (a teardrop would suggest it can be moved).
          const anchoredTk = tkKind === 'standIn' || tkKind === 'home';
          model.wps.push({
            lat: p.lat, lon: p.lon, altMsl: p.altMsl, ground: a.ground,
            spec: anchoredTk ? arduTakeoffStandInSpec(false) : arduWpIconSpec(wp, displayNum, false),
            active: curActiveWp3d > 0 && displayNum === curActiveWp3d,
            greyed: false,
          });
        }
      }

      // Mirrors the 2D layer's jump connector.
      if (wp.command === MAV_CMD_DO_JUMP && wp.param1 > 0) {
        const tIdx = Math.round(wp.param1) - 1;
        let prevLocIdx = -1;
        for (let k = i - 1; k >= 0; k--) { if (cmdHasLocation(wps[k].command)) { prevLocIdx = k; break; } }
        const a = prevLocIdx >= 0 ? wpMsl(prevLocIdx) : null;
        const b = wps[tIdx] && cmdHasLocation(wps[tIdx].command) ? wpMsl(tIdx) : null;
        if (a && b) model.lines.push({ positions: [a, b], color: '#8e44ad', alpha: 0.8, width: 3, dashed: true });
      }
    }

    const flown = await arduFlownLegs(wps, ctx, fp, fpIdx, alts, token);
    if (!flown) return null;
    // A leg touching a take-off is dashed: on ArduPilot its position is an anchor estimate. Not a PX4 plane's,
    // whose path starts at the start reference.
    const looseEnd = (k: number) => cmdIsTakeoff(wps[k]?.command) && !isClimbOutTakeoff(k, ctx);
    for (let s = 0; s < fp.length - 1; s++) {
      const loose = looseEnd(fpIdx[s]) || looseEnd(fpIdx[s + 1]);
      const leg = flown[s];
      if (leg) { pushTerrainLeg(model, leg, loose); continue; }
      // After a flown leg the vehicle is where that leg ended, as the profile draws it.
      const prev = s > 0 ? flown[s - 1] : null;
      const from = prev ? { ...fp[s], altMsl: prev[prev.length - 1].altMsl } : fp[s];
      model.lines.push({ positions: [from, fp[s + 1]], color: MISSION_PATH_COLOR, alpha: 0.8, width: 3, dashed: loose });
    }

    const lp = curStartMarker3d;
    if (lp && fp.length > 0) {
      model.launch = { lat: lp.lat, lon: lp.lon, groundMsl: homeRefMsl ?? 0 };
      model.lines.push({ positions: [{ lat: lp.lat, lon: lp.lon, altMsl: homeRefMsl ?? 0 }, fp[0]], color: '#f39c12', alpha: 0.7, width: 2, dashed: true });
    }
    if (curTurns3d) {
      const heights = { start: lp ? homeRefMsl : null, at: (i: number) => alts.get(i)?.altMsl ?? null };
      pushTurnLines(model, arduTurnPreview(wps, ctx, lp && { lat: lp.lat, lon: lp.lon }, curTurns3d, heights), turnPreviewApproximate(curTurns3d));
    }

    return model;
  }

  // ── Playback Marker ──

  $effect(() => {
    if (!viewer) return;
    updatePlaybackMarker3D(playbackPoint);
    updateFlownDeco(); // grow shadow/curtain to the current replay position
    // Move the sky clock along the flight time when "Log Replay Time" is on (dev slider, if active, wins).
    if (replayTimeEnabled && !devTimeActive) applyClockTime();
  });

  // The recorded guided target of the replayed sample: point on the ground + line from the aircraft, as
  // the live view draws them.
  let replayTarget: { point: Cesium.Entity; line: Cesium.Entity; end: Cesium.Cartesian3 } | undefined;
  const REPLAY_TARGET_COLOR = Cesium.Color.fromCssColorString('#59aa29');

  function updateReplayTarget3D(point: TelemetryRecord | null, aircraft?: Cesium.Cartesian3, altitude = 0) {
    if (!viewer) return;
    const tgt = point && aircraft ? guidedTargetOf(point) : null;
    if (!tgt || !aircraft || !isValidGpsCoordinate(tgt.lat, tgt.lon)) {
      if (replayTarget) {
        viewer.entities.remove(replayTarget.point);
        viewer.entities.remove(replayTarget.line);
        replayTarget = undefined;
      }
      return;
    }
    const ground = Cesium.Cartesian3.fromDegrees(tgt.lon, tgt.lat);
    const end = Cesium.Cartesian3.fromDegrees(tgt.lon, tgt.lat, altitude); // at the aircraft's altitude
    if (!replayTarget) {
      replayTarget = {
        end,
        point: viewer.entities.add({
          position: ground,
          point: { pixelSize: 12, color: REPLAY_TARGET_COLOR, outlineColor: Cesium.Color.WHITE, outlineWidth: 2, heightReference: Cesium.HeightReference.CLAMP_TO_GROUND, disableDepthTestDistance: Number.POSITIVE_INFINITY },
        }),
        // Callback positions: from the smoothed model, and no geometry rebuild (flicker) per replay tick.
        line: viewer.entities.add({
          polyline: {
            positions: new Cesium.CallbackProperty((time) => {
              const from = rawPosition(playbackMarkerEntity, time);
              return from && replayTarget ? [from, replayTarget.end] : [];
            }, false),
            width: 2,
            material: new Cesium.PolylineDashMaterialProperty({ color: REPLAY_TARGET_COLOR, dashLength: 16 }),
          },
        }),
      };
    } else {
      (replayTarget.point.position as Cesium.ConstantPositionProperty).setValue(ground);
      replayTarget.end = end;
    }
  }

  function updatePlaybackMarker3D(point: TelemetryRecord | null) {
    if (!viewer) return;

    if (!point || point.lat == null || point.lon == null || !isValidGpsCoordinate(point.lat, point.lon)) {
      updateReplayTarget3D(null);
      if (playbackMarkerEntity) {
        resetUavSmoothing();
        viewer.entities.remove(playbackMarkerEntity);
        playbackMarkerEntity = undefined;
      }
      return;
    }

    const lat = point.lat;
    const lon = point.lon;
    const alt = replayHeight(point);
    const color = getNavStateColor(point.nav_state ?? 0); // marker = nav state
    const cesiumColor = Cesium.Color.fromCssColorString(color);
    const position = Cesium.Cartesian3.fromDegrees(lon, lat, alt);
    // Attitude from the SAME adapter the AHI uses, not the raw record. The model heading is the FC fused HEADING
    // (`td.yaw`), NOT the GPS course (`point.heading` = COG), so model/FPV/camera show the real crab.
    const td = toTelemetryData(point, fcVariant);
    const heading = td.yaw;
    const orientation = uavOrientation(position, heading, td.pitch, td.roll);

    hud.heading = heading; hud.pitch = td.pitch; hud.roll = td.roll;
    hud.altM = point.nav_alt_m ?? point.baro_alt_m ?? 0;
    // Airspeed when the record has it (live recording / ArduPilot ARSP / INAV blackbox), else groundspeed.
    hud.speedIsAir = point.airspeed_ms != null && point.airspeed_ms > 0;
    hud.speedMs = hud.speedIsAir ? (point.airspeed_ms ?? 0) : (point.speed_ms ?? 0);
    {
      const fv = flightPathVector(td.groundSpeed, td.vario, td.course, heading);
      hud.fpmGamma = fv.gamma; hud.fpmCrab = fv.crab; hud.fpmShown = fv.shown;
    }

    if (!playbackMarkerEntity) {
      playbackMarkerEntity = viewer.entities.add({
        position: new SwitchPosition(position),
        orientation: orientation as any,
        model: uavModelGraphics(cesiumColor, currentModelUri()),
      });
    } else if (playbackMarkerEntity.model) {
      playbackMarkerEntity.model.color = new Cesium.ConstantProperty(cesiumColor);
    }
    // Position + attitude (and the follow/orbit camera) go through the adaptive smoother.
    pushUavSample(playbackMarkerEntity, lat, lon, alt, heading, orientation);
    updateReplayTarget3D(point, position, alt);

    viewer.scene.requestRender();
  }

  // ── Chase Camera ──

  /** Lerp a single value. */
  function lerp(a: number, b: number, t: number): number {
    return a + (b - a) * t;
  }

  /** Angle lerp in degrees, the shortest way round, result in 0..360. JS `%` keeps the sign: an input outside
   *  that range must not reach a single modulo, or the difference comes out a full turn off. */
  function lerpAngle(a: number, b: number, t: number): number {
    const diff = ((((b - a) % 360) + 540) % 360) - 180;
    return (((a + diff * t) % 360) + 360) % 360;
  }

  /** Toggle the heading-locked follow input model: Cesium's rotate/tilt/look/pan off (a sideways drag would
   *  fight the chase loop's heading → jitter), pitch via a custom vertical-drag handler; zoom (→ lockRange) stays. */
  function setFollowCameraControls(enabled: boolean) {
    if (!viewer) return;
    const ssc = viewer.scene.screenSpaceCameraController;
    if (enabled) {
      ssc.enableRotate = false;
      ssc.enableTilt = false;
      ssc.enableLook = false;
      ssc.enableTranslate = false;
      if (!camDragHandler) {
        camDragHandler = new Cesium.ScreenSpaceEventHandler(viewer.scene.canvas);
        camDragHandler.setInputAction((e: Cesium.ScreenSpaceEventHandler.PositionedEvent) => {
          pitchDragActive = true;
          pitchDragLastY = e.position.y;
        }, Cesium.ScreenSpaceEventType.LEFT_DOWN);
        camDragHandler.setInputAction((e: Cesium.ScreenSpaceEventHandler.MotionEvent) => {
          if (!pitchDragActive) return;
          const dy = e.endPosition.y - pitchDragLastY;
          pitchDragLastY = e.endPosition.y;
          // Drag down → look further down (more negative); up → toward horizon. 0 … −90°.
          followPitch = Math.max(-Math.PI / 2, Math.min(0, followPitch - dy * FOLLOW_PITCH_SENS));
          // Only the chase loop applies the pitch, and it rests while the aircraft stands. Without a
          // position yet it would aim at 0° / 0°.
          if (chaseInited && !chaseLerpActive) { chaseLerpActive = true; requestAnimationFrame(chaseAnimationLoop); }
        }, Cesium.ScreenSpaceEventType.MOUSE_MOVE);
        camDragHandler.setInputAction(() => { pitchDragActive = false; }, Cesium.ScreenSpaceEventType.LEFT_UP);
      }
    } else {
      ssc.enableRotate = true;
      ssc.enableTilt = true;
      ssc.enableLook = true;
      ssc.enableTranslate = true;
      if (camDragHandler) { camDragHandler.destroy(); camDragHandler = undefined; }
      pitchDragActive = false;
    }
  }

  // Previous frame's look target: the user's zoom (orbit: also heading / pitch) is measured against it, not
  // the moved target, or the UAV's own motion leaks into the view.
  let chaseLastTarget: Cesium.Cartesian3 | undefined;
  let orbitLastCenter: Cesium.Cartesian3 | undefined;

  /** Chase/follow camera animation loop — yaw-locked behind UAV, pitch user-adjustable. */
  function chaseAnimationLoop() {
    if (!chaseLerpActive || !viewer) return;
    // Not the shown view: the camera is re-anchored when 3D comes back.
    if (!active) { chaseLerpActive = false; return; }

    // Smooth-lerp position and heading toward the live UAV target
    chaseCurrent.lat     = lerp(chaseCurrent.lat,     chaseTarget.lat,     CHASE_SMOOTHING);
    chaseCurrent.lon     = lerp(chaseCurrent.lon,     chaseTarget.lon,     CHASE_SMOOTHING);
    chaseCurrent.alt     = lerp(chaseCurrent.alt,     chaseTarget.alt,     CHASE_SMOOTHING);
    chaseCurrent.heading = lerpAngle(chaseCurrent.heading, chaseTarget.heading, CHASE_SMOOTHING);

    const target = Cesium.Cartesian3.fromDegrees(
      chaseCurrent.lon, chaseCurrent.lat, Math.max(chaseCurrent.alt, 1)
    );

    // followPitch is driven by the custom vertical-drag handler (not read back from the camera), and
    // heading is always locked to the UAV — so a sideways drag can't induce the jitter-causing heading fight.

    // Sync lockRange from mouse-wheel zoom only — measure the camera distance against the PREVIOUS frame's
    // target (where the camera was framed), not the new moved one, so the UAV's radial motion can't drift it.
    if (chaseLastTarget) {
      const userRange = Cesium.Cartesian3.distance(viewer.camera.positionWC, chaseLastTarget);
      if (userRange > 0.01) lockRange = Math.max(LOCK_ZOOM_MIN, Math.min(LOCK_ZOOM_MAX, userRange));
    }

    // HPR.heading = the camera's LOOK direction. Setting it to UAV heading makes the camera look the same
    // way as the UAV and therefore sit BEHIND it.
    const behindHeading = chaseCurrent.heading * (Math.PI / 180);

    viewer.camera.lookAt(target, new Cesium.HeadingPitchRange(behindHeading, followPitch, lockRange));
    chaseLastTarget = Cesium.Cartesian3.clone(target, chaseLastTarget);
    viewer.scene.requestRender();

    // Sleep once converged (else display-rate renders forever, even paused); updateChaseCamera restarts it.
    if (cameraLerpSettled(chaseCurrent, chaseTarget)) { chaseLerpActive = false; return; }
    requestAnimationFrame(chaseAnimationLoop);
  }

  function updateChaseCamera(lat: number, lon: number, alt: number, heading: number) {
    if (!viewer) return;

    // Set target — the lerp loop will smoothly move toward it
    chaseTarget.lat = lat;
    chaseTarget.lon = lon;
    chaseTarget.alt = alt;
    chaseTarget.heading = heading;

    // First call: snap immediately (no lerp from 0,0)
    if (!chaseInited) {
      chaseCurrent.lat = lat;
      chaseCurrent.lon = lon;
      chaseCurrent.alt = alt;
      chaseCurrent.heading = heading;
      chaseInited = true;
    }

    // Start animation loop if not running
    if (!chaseLerpActive) {
      chaseLerpActive = true;
      requestAnimationFrame(chaseAnimationLoop);
    }
  }

  // Track last known position for follow mode toggle
  let lastFollowLat = 0;
  let lastFollowLon = 0;
  let lastFollowAlt = 0;
  let lastFollowHeading = 0;

  /** Update the "last known position" for follow mode — called from telemetry + playback paths. */
  function trackFollowPosition(lat: number, lon: number, alt: number, heading: number) {
    lastFollowLat = lat;
    lastFollowLon = lon;
    lastFollowAlt = alt;
    lastFollowHeading = heading;
  }

  // ── Orbit Camera ──

  /** Orbit camera animation loop — same CHASE_SMOOTHING as follow cam, free heading/pitch. */
  function orbitAnimationLoop() {
    if (!orbitLerpActive || !viewer) return;
    if (!active) { orbitLerpActive = false; return; }

    orbitCurrentPos.lat = lerp(orbitCurrentPos.lat, orbitTargetPos.lat, CHASE_SMOOTHING);
    orbitCurrentPos.lon = lerp(orbitCurrentPos.lon, orbitTargetPos.lon, CHASE_SMOOTHING);
    orbitCurrentPos.alt = lerp(orbitCurrentPos.alt, orbitTargetPos.alt, CHASE_SMOOTHING);

    // Heading / pitch / range relative to the centre the camera was last framed on (user drag and zoom included).
    const view = orbitViewAt(orbitLastCenter ?? orbitCenter);
    const h = view.heading;
    const p = view.pitch;
    dropOrbitViewIfMoved(view);

    const newCenter = Cesium.Cartesian3.fromDegrees(
      orbitCurrentPos.lon, orbitCurrentPos.lat, Math.max(orbitCurrentPos.alt, 1)
    );
    orbitCenter = newCenter;

    // Mouse-wheel zoom only — measure against the previous center, not the new (moved) one.
    if (orbitLastCenter) {
      if (view.range > 0.01) lockRange = Math.max(LOCK_ZOOM_MIN, Math.min(orbitRangeCap, view.range));
      ratchetOrbitRangeCap();
    }

    viewer.camera.lookAt(newCenter, new Cesium.HeadingPitchRange(h, p, lockRange));
    orbitLastCenter = Cesium.Cartesian3.clone(newCenter, orbitLastCenter);
    viewer.scene.requestRender();

    // Sleep once converged (same reasoning as the chase loop above); the orbit target has no
    // heading of its own, so position alone decides.
    if (cameraLerpSettled(orbitCurrentPos, orbitTargetPos)) { orbitLerpActive = false; return; }
    requestAnimationFrame(orbitAnimationLoop);
  }

  /** Feed a new UAV position into the orbit lerp loop. */
  function updateOrbitCamera(lat: number, lon: number, alt: number) {
    if (!viewer) return;
    orbitTargetPos = { lat, lon, alt };
    if (!orbitInited) {
      orbitCurrentPos = { lat, lon, alt };
      orbitCenter = Cesium.Cartesian3.fromDegrees(lon, lat, Math.max(alt, 1));
      orbitInited = true;
    }
    if (!orbitLerpActive) {
      orbitLerpActive = true;
      requestAnimationFrame(orbitAnimationLoop);
    }
  }

  // ── Camera Mode Cycling ──

  // ── FPV (first-person view) ──

  /** Track-line alpha for the current mode (FPV dims the flight track so it doesn't fill the view). */
  function fpvAlpha(base: number): number {
    return cameraMode === 'fpv' ? FPV_TRACK_ALPHA : base;
  }

  /** Re-alpha the already-built track entities when entering/leaving FPV. */
  function setTrackOpacity(fpv: boolean) {
    if (!viewer) return;
    const time = viewer.clock.currentTime;
    const setA = (prop: Cesium.Property | undefined, a: number) => {
      if (!prop) return;
      const col = (prop as Cesium.ConstantProperty).getValue(time) as Cesium.Color | undefined;
      if (col) (prop as Cesium.ConstantProperty).setValue(col.withAlpha(a));
    };
    for (const e of playbackTrackParts) {
      const m = e.polyline?.material as Cesium.PolylineOutlineMaterialProperty | undefined;
      if (m) { setA(m.color, fpv ? FPV_TRACK_ALPHA : 0.95); setA(m.outlineColor, fpv ? FPV_TRACK_ALPHA : 0.9); }
    }
    const setTrail = (ent?: Cesium.Entity) => {
      const m = ent?.polyline?.material as Cesium.ColorMaterialProperty | undefined;
      if (m) setA(m.color, fpv ? FPV_TRACK_ALPHA : 0.7);
    };
    for (const s of trailSegments3D) setTrail(s.entity);
    setTrail(activeTrailEntity);
    viewer.scene.requestRender();
  }

  /** Hide/show the UAV model(s) — in FPV the camera sits where the model would be. */
  function setModelHiddenForFpv(hide: boolean) {
    if (uavEntity) uavEntity.show = !hide;
    if (playbackMarkerEntity) playbackMarkerEntity.show = !hide;
  }

  /** Place the camera at the model (raised slightly) and orient it exactly like the model. */
  function updateFpvCamera(quat: Cesium.Quaternion, lat: number, lon: number, alt: number) {
    if (!viewer) return;
    if (smEntity) smEntity.show = false; // model is replaced by the camera in FPV
    const rot = Cesium.Matrix3.fromQuaternion(quat, fpvScratchM3);
    const dir = Cesium.Matrix3.getColumn(rot, 0, fpvScratchDir); // nose / forward axis
    const up = Cesium.Matrix3.getColumn(rot, 2, fpvScratchUp);   // body up (so bank tilts the view)
    const dest = Cesium.Cartesian3.fromDegrees(lon, lat, fpvEyeHeight(lat, lon, alt));
    viewer.camera.setView({ destination: dest, orientation: { direction: dir, up } });
  }

  /** Cesium discards the sky for any frame whose camera is below the LOADED tile mesh
   *  (GlobeTranslucencyState.isEnvironmentVisible), and logged altitudes do dip below it: the eye keeps clear of
   *  getHeight(), the surface that check consults (undefined = tiles not loaded, raw alt). */
  function fpvEyeHeight(lat: number, lon: number, alt: number): number {
    const eye = alt + FPV_EYE_HEIGHT_M;
    const ground = viewer?.scene.globe.getHeight(Cesium.Cartographic.fromDegrees(lon, lat, 0, fpvScratchCarto));
    return ground !== undefined ? Math.max(eye, ground + FPV_MIN_CLEARANCE_M) : eye;
  }

  /** Apply the FPV "lens" — horizontal field of view, 30°…120°. */
  function applyFpvFov() {
    if (!viewer) return;
    const frustum = viewer.camera.frustum as Cesium.PerspectiveFrustum;
    if (frustum && frustum.fov !== undefined) {
      frustum.fov = Cesium.Math.toRadians(fpvFov);
      viewer.scene.requestRender();
    }
  }
  /** Restore Cesium's default 60° frustum on leaving FPV. */
  function restoreFov() {
    if (!viewer) return;
    const frustum = viewer.camera.frustum as Cesium.PerspectiveFrustum;
    if (frustum && frustum.fov !== undefined) {
      frustum.fov = Cesium.Math.toRadians(60);
      viewer.scene.requestRender();
    }
  }

  function installFpvZoom() {
    if (fpvZoomHandler || !viewer) return;
    fpvZoomHandler = new Cesium.ScreenSpaceEventHandler(viewer.scene.canvas);
    // Wheel up = zoom in = narrower lens; wheel down = wider.
    fpvZoomHandler.setInputAction((delta: number) => zoom3D(delta > 0 ? 1 : -1), Cesium.ScreenSpaceEventType.WHEEL);
    // Camera inputs are off in FPV, so the pinch is handled here. Cesium's typings describe another event:
    // a pinch move carries the previous and the current finger distance (x 0.25) in `distance`.
    fpvZoomHandler.setInputAction((m: Cesium.ScreenSpaceEventHandler.TwoPointMotionEvent) => {
      const { startPosition, endPosition } = (m as unknown as { distance: Cesium.ScreenSpaceEventHandler.MotionEvent }).distance;
      const d = endPosition.y - startPosition.y;
      if (d !== 0) applyZoom3D(d > 0 ? 1 : -1, Math.abs(d) / FPV_PINCH_PER_STEP);
    }, Cesium.ScreenSpaceEventType.PINCH_MOVE);
  }
  function uninstallFpvZoom() {
    if (fpvZoomHandler) { fpvZoomHandler.destroy(); fpvZoomHandler = undefined; }
  }

  function enterFpv() {
    if (!viewer) return;
    closeGuided3d(); // no Fly-Here target from the cockpit view
    cameraMode = 'fpv';
    setFollowCameraControls(false);
    chaseLerpActive = false; orbitLerpActive = false; chaseInited = false; orbitInited = false;
    viewer.camera.lookAtTransform(Cesium.Matrix4.IDENTITY);
    viewer.scene.screenSpaceCameraController.enableInputs = false; // FPV fully drives the camera
    applyFpvFov();
    setModelHiddenForFpv(true);
    setTrackOpacity(true);
    installFpvZoom();
    // Initial snap from the current smoothed attitude (works even when paused at a point).
    if (smEntity && pHas) {
      const q = (smEntity.orientation as Cesium.ConstantProperty).getValue(viewer.clock.currentTime) as Cesium.Quaternion | undefined;
      if (q) updateFpvCamera(q, pToLat, pToLon, pToAlt);
    }
    viewer.scene.requestRender();
  }

  /** Undo FPV's viewer changes (inputs, lens, model/track, wheel) WITHOUT touching the mode — used both
   *  to leave FPV (exitFpv) and to suspend it while the 3D view is hidden. */
  function restoreFromFpv() {
    if (!viewer) return;
    viewer.scene.screenSpaceCameraController.enableInputs = true;
    restoreFov();
    setModelHiddenForFpv(false);
    setTrackOpacity(false);
    uninstallFpvZoom();
    viewer.camera.lookAtTransform(Cesium.Matrix4.IDENTITY);
    viewer.scene.requestRender();
  }

  /** Where the free camera lands after FPV: behind and above the aircraft, looking down at it. */
  const FPV_EXIT_RANGE_M = 200;
  const FPV_EXIT_PITCH = -30 * (Math.PI / 180);

  /** To free look for a jump that flies on from here: just out of the cockpit, not to the remembered view. */
  function exitFpv() {
    restoreFromFpv();
    cameraMode = 'free';
    stepBackFromCockpit();
  }

  // Cesium's free controls pivot on the ground point under the gesture, and a level cockpit view has none (stuck
  // on touch): same heading, behind and above the aircraft.
  function stepBackFromCockpit() {
    if (viewer && (lastFollowLat !== 0 || lastFollowLon !== 0)) {
      const target = Cesium.Cartesian3.fromDegrees(lastFollowLon, lastFollowLat, Math.max(lastFollowAlt, 1));
      viewer.camera.lookAt(target, new Cesium.HeadingPitchRange(viewer.camera.heading, FPV_EXIT_PITCH, FPV_EXIT_RANGE_M));
      viewer.camera.lookAtTransform(Cesium.Matrix4.IDENTITY); // release the frame so manual controls work
      viewer.scene.requestRender();
    }
  }

  // ── Fleet camera: frame every connected vehicle (or the 2+ selected ones) ──────────────────────
  // Re-flies only when a vehicle has left the view or the fleet's extent changed by ~a third, at most
  // once a second, so the 10 Hz telemetry flush doesn't keep the camera in perpetual motion.
  let fleetFitLastMs = 0;
  let fleetFitLastRadius = 0;
  const FLEET3D_FIT_MIN_INTERVAL_MS = 1000;
  const FLEET3D_SINGLE_RADIUS_M = 150;
  function fleet3dFitPoints(): Cesium.Cartesian3[] {
    const useSelection = fleet3dSelected.size >= 2;
    const pts: Cesium.Cartesian3[] = [];
    for (const v of fleet3dKnown.values()) {
      if (useSelection && !fleet3dSelected.has(v.vehicleId)) continue;
      const tv = fleet3dTelem.get(v.vehicleId);
      if (!tv || !tv.lastUpdate || !isValidGpsCoordinate(tv.lat, tv.lon)) continue;
      const altMsl = resolveTrueMsl(tv.altMsl, get(altReference), get(groundAnchor)) ?? tv.altMsl ?? tv.altitude;
      pts.push(Cesium.Cartesian3.fromDegrees(tv.lon, tv.lat, Math.max(altMsl + geoidOffset, 0)));
    }
    return pts;
  }
  function fitFleet3D(force: boolean) {
    if (!viewer || camXfade) return;
    const pts = fleet3dFitPoints();
    if (pts.length === 0) return;
    const now = Date.now();
    const sphere = pts.length === 1
      ? new Cesium.BoundingSphere(pts[0], FLEET3D_SINGLE_RADIUS_M)
      : Cesium.BoundingSphere.fromPoints(pts);
    const cam = viewer.camera;
    if (!force) {
      if (now - fleetFitLastMs < FLEET3D_FIT_MIN_INTERVAL_MS) return;
      const cv = cam.frustum.computeCullingVolume(cam.position, cam.direction, cam.up);
      const outside = pts.some((p) => cv.computeVisibility(new Cesium.BoundingSphere(p, 30)) === Cesium.Intersect.OUTSIDE);
      const shrunk = fleetFitLastRadius > 0 && sphere.radius < fleetFitLastRadius * 0.6;
      const grown = fleetFitLastRadius > 0 && sphere.radius > fleetFitLastRadius * 1.3;
      if (!outside && !shrunk && !grown) return;
    }
    stopEntityTracking();
    fleetFitLastMs = now;
    fleetFitLastRadius = sphere.radius;
    // Keep the operator's heading; never flatter than -20° so the whole fleet stays on screen.
    const pitch = Math.min(cam.pitch, Cesium.Math.toRadians(-20));
    cam.flyToBoundingSphere(sphere, {
      duration: force ? 1.0 : 0.8,
      offset: new Cesium.HeadingPitchRange(cam.heading, pitch, 0), // range 0 = fit the sphere
    });
  }
  function enterFleetCamera() {
    cameraMode = 'fleet';
    setFollowCameraControls(false);
    chaseLerpActive = false;
    chaseInited = false;
    orbitLerpActive = false;
    orbitInited = false;
    viewer?.camera.lookAtTransform(Cesium.Matrix4.IDENTITY);
    fleetFitLastMs = 0;
    fleetFitLastRadius = 0;
    fitFleet3D(true);
  }

  /** The Viewer's double-click tracking re-anchors the camera to the entity on every tick, so it has to
   *  end before anything else positions the camera. True when a track was released. */
  function stopEntityTracking(): boolean {
    clearTimeout(trackReleaseTimer);
    if (!viewer?.trackedEntity) return false;
    viewer.trackedEntity = undefined;
    return true;
  }

  // Order: free → (fleet) → orbit → follow → FPV → free; every mode comes back with its own view.
  function cycleCameraMode() {
    if (!vehiclePresent) return;
    // While an entity is tracked, the button first gives the camera back.
    if (stopEntityTracking()) return;
    if (cameraMode === 'free' && fleet3dOn && fleet3dCount >= 2) {
      if (modeTravel) cutTransition();
      saveModeView();
      enterFleetCamera();
      return;
    }
    switchCameraMode(cameraMode === 'orbit' ? 'follow' : cameraMode === 'follow' ? 'fpv' : cameraMode === 'fpv' ? 'free' : 'orbit');
  }

  /** Leaves the current mode, its view remembered, for `next` on its own view: a travel from the camera as it is,
   *  a cut where camera moves do not animate. A switch during a travel starts the next one from where it is. */
  function switchCameraMode(next: Camera3DMode) {
    // A flight still running would be read by the follow / orbit loops as the user's zoom.
    viewer?.camera.cancelFlight();
    const travelling = modeTravel !== null;
    const lens0 = currentLens();
    const animate = !!viewer && active && !xfEnter && !xfExit && cameraMotionAllowed();
    const from = animate ? (travelling ? travelSnapshot() : startPoseOf(cameraMode)) : null;
    if (travelling) stopModeTravel();
    else saveModeView();
    const prev = cameraMode;
    if (prev === 'fpv') restoreFromFpv();
    leaveLockedMode();
    cameraMode = next;
    const to = from ? targetPoseOf(next) : null;
    if (from && to) { void travelToMode(from, to, lens0); return; }
    if (travelling) settleLens();
    if (next !== 'free') placeLockedCamera();
    else if (freeView) restoreFreeView();
    else if (prev === 'fpv') stepBackFromCockpit();
  }

  // The running in-3D mode travel; `range` = the camera's distance to the pivot it was last placed around.
  let modeTravel: { range: number } | null = null;

  /** Travel between two mode poses, both read per frame (the aircraft flies on); the lens follows, the model hides
   *  near the cockpit. Inputs rest meanwhile; at the end the mode places its camera on the very same pose. */
  async function travelToMode(from: () => PivotPose | null, to: () => PivotPose | null, lens0: number) {
    const v = viewer!;
    const mine = { range: 0 };
    modeTravel = mine;
    camXfade = true;
    v.scene.screenSpaceCameraController.enableInputs = false;
    const lens1 = Cesium.Math.toRadians(cameraMode === 'fpv' ? fpvFov : 60);
    let lastA: PivotPose | null = null, lastB: PivotPose | null = null;
    const step = (k: number) => {
      const a = from() ?? lastA, b = to() ?? lastB;
      if (!a || !b) return;
      lastA = a; lastB = b;
      mine.range = placeBetween(a, b, k);
      setLens(lerp(lens0, lens1, k));
      setModelHiddenForFpv(mine.range < FPV_TRAVEL_HIDE_M);
    };
    // The first frame at once: the teardown of the old mode (FPV shows the model again) must not get a frame of its own.
    step(0);
    const done = await xfAnimate(++xfGen, MAP_SWITCH_TILT_MS, step);
    // A cut or the next switch has taken over.
    if (!done || modeTravel !== mine) return;
    xfGen++;
    endModeTravel();
    if (cameraMode !== 'free') { placeLockedCamera(); return; }
    settleLens();
    restoreFreeView();
  }

  /** Ends the running travel where it is, without its hand-over. */
  function stopModeTravel() {
    xfGen++;
    if (xfRaf) { cancelAnimationFrame(xfRaf); xfRaf = 0; }
    xfAnimSettle?.(false);
    endModeTravel();
  }

  function endModeTravel() {
    modeTravel = null;
    camXfade = false;
    if (viewer && !viewer.isDestroyed()) viewer.scene.screenSpaceCameraController.enableInputs = true;
  }

  /** The camera mid-travel, held still. */
  function travelSnapshot(): () => PivotPose {
    const cam = viewer!.camera;
    const reach = Math.max(1, modeTravel?.range ?? 1);
    const pivot = Cesium.Cartesian3.add(cam.positionWC, Cesium.Cartesian3.multiplyByScalar(cam.directionWC, reach, new Cesium.Cartesian3()), new Cesium.Cartesian3());
    const p: PivotPose = { pivot, ...poseAroundPivot(pivot) };
    return () => p;
  }

  /** Where a travel out of `mode` starts: the camera as it is, carried along with the aircraft by the locked modes
   *  (the chase keeps its lag behind the aircraft's heading). */
  function startPoseOf(mode: Camera3DMode): () => PivotPose | null {
    if (pHas && mode === 'fpv') return () => lockedPose('fpv');
    if (pHas && (mode === 'orbit' || mode === 'follow')) {
      const s = poseAroundPivot(uavPivot());
      const turn = mode === 'follow' ? s.heading - Cesium.Math.toRadians(lastFollowHeading) : 0;
      return () => ({ ...s, pivot: uavPivot(), heading: mode === 'follow' ? Cesium.Math.toRadians(lastFollowHeading) + turn : s.heading });
    }
    const p = freePoseNow();
    return () => p;
  }

  /** Where a travel into `mode` ends; null = the mode is placed with a cut. */
  function targetPoseOf(mode: Camera3DMode): (() => PivotPose | null) | null {
    if (mode === 'orbit' || mode === 'follow' || mode === 'fpv') return pHas ? () => lockedPose(mode) : null;
    if (mode !== 'free' || !viewer) return null;
    const f = freeView ?? (pHas ? { pivot: uavPivot(), heading: viewer.camera.heading, pitch: FPV_EXIT_PITCH, range: FPV_EXIT_RANGE_M, roll: 0 } : null);
    return f ? () => f : null;
  }

  function currentLens(): number {
    const f = viewer?.camera.frustum;
    return f instanceof Cesium.PerspectiveFrustum && f.fov !== undefined ? f.fov : Cesium.Math.toRadians(60);
  }
  function setLens(fov: number) {
    const f = viewer?.camera.frustum;
    if (f instanceof Cesium.PerspectiveFrustum) f.fov = fov;
  }
  /** Outside FPV: the default lens and the model back, whatever a travel left. */
  function settleLens() {
    if (cameraMode === 'fpv') return;
    restoreFov();
    setModelHiddenForFpv(false);
  }

  function leaveLockedMode() {
    setFollowCameraControls(false);
    chaseLerpActive = false; orbitLerpActive = false; chaseInited = false; orbitInited = false;
    viewer?.camera.lookAtTransform(Cesium.Matrix4.IDENTITY);
  }

  // The vehicle left the map: free look, on its own remembered view. A switch still running is cut first.
  $effect(() => {
    if (vehiclePresent) return;
    untrack(() => {
      if (cameraMode === 'free') return;
      if (xfEnter || xfExit) cutTransition();
      if (active) { switchCameraMode('free'); return; }
      if (cameraMode === 'fpv') restoreFromFpv();
      leaveLockedMode();
      cameraMode = 'free';
    });
  });

  /** Remembers the current mode's view (free: around the ground point it looks at; FPV: nothing). */
  function saveModeView() {
    if (!viewer || viewer.isDestroyed()) return;
    if (cameraMode === 'free') {
      freeView = freePoseNow();
    } else if (cameraMode === 'orbit' && orbitInited) {
      const o = orbitViewAt(orbitCenter);
      orbitMemory = { heading: o.heading, pitch: o.pitch, range: Math.max(LOCK_ZOOM_MIN, Math.min(LOCK_ZOOM_MAX, o.range)) };
    } else if (cameraMode === 'follow' && chaseInited) {
      chaseMemory = { range: lockRange, pitch: followPitch };
    }
  }

  /** The camera as it is, around the ground point it looks at (a point ahead of it when it sees no ground). */
  function freePoseNow(): PivotPose {
    const cam = viewer!.camera;
    const f = getCamFocus();
    const pivot = f
      ? Cesium.Cartesian3.fromDegrees(f.lon, f.lat, f.height)
      : Cesium.Cartesian3.add(cam.positionWC, Cesium.Cartesian3.multiplyByScalar(cam.directionWC, FREE_SKY_PIVOT_M, new Cesium.Cartesian3()), new Cesium.Cartesian3());
    return { pivot, ...poseAroundPivot(pivot) };
  }

  const uavPivot = () => cart(lastFollowLat, lastFollowLon, Math.max(lastFollowAlt, 1));

  function restoreFreeView() {
    if (!viewer || !freeView) return;
    stopEntityTracking();
    const f = freeView;
    placeAroundPivot(f.pivot, f.heading, f.pitch, f.range, f.roll);
    recenterSuppressUntil = performance.now() + 1500;
    viewer.scene.requestRender();
  }

  /** The orbit / chase / FPV camera around the aircraft as it is now: the mode's remembered view, else its entry
   *  view. FPV: the eye looking along the nose, the pivot FPV_PIVOT_M ahead of it. */
  function lockedPose(mode: Camera3DMode = cameraMode): PivotPose | null {
    if (!viewer || !pHas) return null;
    if (mode === 'fpv') {
      const q = smEntity && (smEntity.orientation as Cesium.ConstantProperty).getValue(viewer.clock.currentTime) as Cesium.Quaternion | undefined;
      if (!q) return null;
      const rot = Cesium.Matrix3.fromQuaternion(q, new Cesium.Matrix3());
      const dir = Cesium.Matrix3.getColumn(rot, 0, new Cesium.Cartesian3());
      const up = Cesium.Matrix3.getColumn(rot, 2, new Cesium.Cartesian3());
      const eye = cart(lastFollowLat, lastFollowLon, fpvEyeHeight(lastFollowLat, lastFollowLon, lastFollowAlt));
      const pivot = Cesium.Cartesian3.add(eye, Cesium.Cartesian3.multiplyByScalar(dir, FPV_PIVOT_M, new Cesium.Cartesian3()), new Cesium.Cartesian3());
      return { pivot, ...anglesAt(pivot, dir, up), range: FPV_PIVOT_M };
    }
    const pivot = uavPivot();
    if (mode === 'orbit') return { pivot, ...(orbitMemory ?? ORBIT_ENTRY_VIEW), roll: 0 };
    if (mode !== 'follow') return null;
    const c = chaseMemory ?? CHASE_ENTRY_VIEW;
    return { pivot, heading: Cesium.Math.toRadians(lastFollowHeading), pitch: c.pitch, range: c.range, roll: 0 };
  }

  /** Puts the orbit / chase / FPV camera on its pose around the aircraft; the mode's loop carries on from the
   *  camera as placed. Without a position only the mode's range and controls are set. */
  function placeLockedCamera() {
    if (!viewer) return;
    if (cameraMode === 'fpv') {
      enterFpv();
      const q = smEntity && pHas ? (smEntity.orientation as Cesium.ConstantProperty).getValue(viewer.clock.currentTime) as Cesium.Quaternion | undefined : undefined;
      if (q) updateFpvCamera(q, lastFollowLat, lastFollowLon, lastFollowAlt);
      return;
    }
    const follow = cameraMode === 'follow';
    setFollowCameraControls(follow);
    chaseInited = false; orbitInited = false; // without a position, no lock state of an earlier placement stays
    if (follow) {
      const c = chaseMemory ?? CHASE_ENTRY_VIEW;
      lockRange = c.range;
      followPitch = c.pitch;
    } else lockRange = (orbitMemory ?? ORBIT_ENTRY_VIEW).range;
    const p = lockedPose();
    if (!p) return;
    const pos = { lat: lastFollowLat, lon: lastFollowLon, alt: lastFollowAlt };
    if (follow) {
      chaseCurrent = { ...pos, heading: lastFollowHeading };
      chaseTarget = { ...chaseCurrent };
      chaseLastTarget = Cesium.Cartesian3.clone(p.pivot, chaseLastTarget);
      chaseInited = true;
    } else {
      orbitCurrentPos = { ...pos };
      orbitTargetPos = { ...pos };
      orbitCenter = p.pivot;
      orbitLastCenter = Cesium.Cartesian3.clone(p.pivot, orbitLastCenter);
      orbitInited = true;
    }
    viewer.camera.lookAt(p.pivot, new Cesium.HeadingPitchRange(p.heading, p.pitch, p.range));
    viewer.scene.requestRender();
  }

  // ── Zoom ──

  // Zoom limits for follow / orbit modes
  const LOCK_ZOOM_MIN = 20;
  const LOCK_ZOOM_MAX = 1500; // max zoom-out distance to the UAV (m)
  const LOCK_ORBIT_RANGE = 200; // orbit range on entering the mode (m)
  // Entry views while a mode has none of its own yet (orbit: looking north).
  const ORBIT_ENTRY_VIEW: OrbitView = { heading: 0, pitch: Cesium.Math.toRadians(-45), range: LOCK_ORBIT_RANGE };
  const CHASE_ENTRY_VIEW = { range: 200, pitch: Cesium.Math.toRadians(-20) };
  const FPV_PIVOT_M = 1;
  // Orbit zoom-out limit: raised for an airspace view, then follows a zoom-in back down to LOCK_ZOOM_MAX.
  let orbitRangeCap = LOCK_ZOOM_MAX;
  // A held zoom button: a fifth of a step every 50 ms = one step per 250 ms, without visible steps.
  const ZOOM_HOLD_MS = 50, ZOOM_HOLD_PART = 0.2;

  // Steps still to apply (+ in, − out): a press glides instead of jumping, and presses add up.
  let zoomPending = 0;
  let zoomRaf = 0;
  let zoomLastT = 0;
  const ZOOM_EASE_MS = 90;

  /** One zoom step, about a mouse wheel click; `strength` < 1 = a part of it (held button). */
  function zoom3D(dir: 1 | -1, strength = 1) {
    zoomPending += dir * strength;
    if (!zoomRaf) { zoomLastT = 0; zoomRaf = requestFrame(zoomTick); }
  }

  function zoomTick(t: number) {
    zoomRaf = 0;
    const dt = zoomLastT ? Math.min(100, t - zoomLastT) : 1000 / 60;
    zoomLastT = t;
    const part = Math.abs(zoomPending) < 0.02 ? zoomPending : zoomPending * (1 - Math.exp(-dt / ZOOM_EASE_MS));
    zoomPending -= part;
    applyZoom3D(part > 0 ? 1 : -1, Math.abs(part));
    if (zoomPending !== 0) zoomRaf = requestFrame(zoomTick);
  }

  function applyZoom3D(dir: 1 | -1, strength: number) {
    if (!viewer || modeTravel) return; // the travel owns the camera
    if (cameraMode === 'fpv') {
      // FPV "zoom" = the lens FOV (narrower = zoom in), 30°…120°.
      fpvFov = Math.max(FPV_FOV_MIN, Math.min(FPV_FOV_MAX, fpvFov + (dir > 0 ? -10 : 10) * strength));
      applyFpvFov();
      return;
    }
    const factor = (dir > 0 ? 0.75 : 1.35) ** strength;
    // The fleet camera has free controls: its zoom is the free one, not the lock range of follow / orbit.
    if (cameraMode === 'free' || cameraMode === 'fleet') {
      // Relative to what the view centre looks at; the height above ground when it looks past the horizon.
      const cam = viewer.camera;
      const ray = cam.getPickRay(new Cesium.Cartesian2(viewer.canvas.clientWidth / 2, viewer.canvas.clientHeight / 2));
      const hit = ray && viewer.scene.globe.pick(ray, viewer.scene);
      const carto = cam.positionCartographic;
      const range = hit ? Cesium.Cartesian3.distance(hit, cam.positionWC) : carto.height - (viewer.scene.globe.getHeight(carto) ?? 0);
      const max = viewer.scene.screenSpaceCameraController.maximumZoomDistance;
      if (dir > 0 && range > LOCK_ZOOM_MIN) cam.zoomIn(range * (1 - factor));
      else if (dir < 0 && carto.height < max) cam.zoomOut(Math.max(range, LOCK_ZOOM_MIN) * (factor - 1));
      viewer.scene.requestRender();
      return;
    }
    const orbit = cameraMode === 'orbit';
    const center = orbit
      ? orbitCenter
      : Cesium.Cartesian3.fromDegrees(chaseCurrent.lon, chaseCurrent.lat, Math.max(chaseCurrent.alt, 1));
    const placed = Cesium.Cartesian3.magnitudeSquared(center) > 1;
    // Orbit: from the camera's real view; lockRange is stale while the orbit loop sleeps (aircraft standing).
    const v = orbit && placed ? orbitViewAt(center) : null;
    lockRange = Math.max(LOCK_ZOOM_MIN, Math.min(orbit ? orbitRangeCap : LOCK_ZOOM_MAX, (v?.range ?? lockRange) * factor));
    if (orbit) ratchetOrbitRangeCap();
    // Follow without a position yet: the range is kept for the first sample, there is nothing to aim at.
    if (cameraMode === 'follow' && !chaseInited) return;
    // Apply directly so zoom works even when no telemetry is driving the animation loops.
    if (placed) {
      const heading = v?.heading ?? viewer.camera.heading, pitch = v?.pitch ?? viewer.camera.pitch;
      viewer.camera.lookAt(center, new Cesium.HeadingPitchRange(heading, pitch, lockRange));
      viewer.scene.requestRender();
    }
  }

  // ── Guided "Fly Here" from the 3D map ── twin of Map.svelte onGuidedClick (rules shared via
  // controllers/guidedClick): a terrain click opens GuidedTargetForm re-projected onto the point every frame,
  // with a ground reticle. Not in FPV. The SENT target is the fleet layer's (updateFleet3D), not this marker.
  const GUIDED3D_RETICLE_SVG =
    '<svg xmlns="http://www.w3.org/2000/svg" width="28" height="28" viewBox="0 0 28 28">' +
    '<g fill="none" stroke="#000" stroke-opacity=".55" stroke-width="4" stroke-linecap="round">' +
    '<circle cx="14" cy="14" r="8.5"/><path d="M14 2v6M14 20v6M2 14h6M20 14h6"/></g>' +
    '<circle cx="14" cy="14" r="8.5" fill="#37a8db" fill-opacity=".3" stroke="#37a8db" stroke-width="2"/>' +
    '<path d="M14 2v6M14 20v6M2 14h6M20 14h6" stroke="#fff" stroke-width="2" stroke-linecap="round"/>' +
    '<circle cx="14" cy="14" r="2" fill="#fff"/></svg>';
  const GUIDED3D_RETICLE_IMG = "data:image/svg+xml;base64," + btoa(GUIDED3D_RETICLE_SVG);
  const GUIDED3D_RETICLE_PX = 28;
  /** Clicked point → popup edge: half the reticle plus the tip. */
  const GUIDED3D_GAP_PX = GUIDED3D_RETICLE_PX / 2 + 8;
  /** Popup ↔ edge of the visible map area. */
  const GUIDED3D_PAD_PX = 8;
  let guided3d = $state<{ lat: number; lon: number; multirotor: boolean } | null>(null);
  let guided3dEl = $state<HTMLDivElement | undefined>(undefined);
  let guided3dTipEl = $state<HTMLDivElement | undefined>(undefined);
  let guided3dAnchor: Cesium.Cartesian3 | undefined;    // clicked terrain point (world)
  let guided3dMarker: Cesium.Entity | undefined;
  let guided3dSize = { w: 0, h: 0 };                    // popup box (css px), from a ResizeObserver
  let guided3dUnsubRender: Cesium.Event.RemoveCallback | undefined;
  const guided3dScratch = new Cesium.Cartesian3();
  const guided3dScratchWin = new Cesium.Cartesian2();

  /** Terrain point under a window position (globe only — no model/building/volume as target). getPickRay
   *  ignores applyCenterInset's frustum offsets, so the click is first mapped back into the un-shifted
   *  projection. */
  function pickGround3d(pos: Cesium.Cartesian2): Cesium.Cartesian3 | undefined {
    if (!viewer) return undefined;
    const p = pos.clone();
    const f = viewer.camera.frustum;
    if (f instanceof Cesium.PerspectiveFrustum && (f.xOffset !== 0 || f.yOffset !== 0)) {
      const w = viewer.canvas.clientWidth;
      const h = viewer.canvas.clientHeight;
      const aspect = f.aspectRatio;
      let fovy: number | undefined;
      try { fovy = f.fovy; } catch { fovy = undefined; }
      if (w && h && aspect !== undefined && fovy !== undefined && isFinite(fovy) && fovy > 0) {
        const top = f.near * Math.tan(fovy / 2);   // un-offset near-plane half height
        const right = aspect * top;                // … and half width
        // Near-plane x of pixel x is xOffset + (2x/w − 1)·right; the un-offset ray reaches it at
        // x + xOffset·w / (2·right). Vertically (pixel y downwards) the window moves by yOffset.
        p.x += (f.xOffset * w) / (2 * right);
        p.y -= (f.yOffset * h) / (2 * top);
      }
    }
    const ray = viewer.camera.getPickRay(p);
    // Rendered terrain only. No fallback to the ellipsoid: a tap on the haze above the last rendered tile
    // would hit it tens of kilometres away, and the form does not show how far the target is.
    return ray ? viewer.scene.globe.pick(ray, viewer.scene) : undefined;
  }

  function onGuided3dClick(pos: Cesium.Cartesian2) {
    if (!viewer || cameraMode === 'fpv' || !guidedClickArmed()) return;
    if (mapClickOwnedByEditor()) return;
    // Toggle off if the form is already open (taps inside the form never reach the canvas).
    if (guided3d) { closeGuided3d(); return; }
    const ground = pickGround3d(pos);
    if (!ground) return; // sky
    const carto = Cesium.Cartographic.fromCartesian(ground);
    if (!carto) return;
    const lat = Cesium.Math.toDegrees(carto.latitude);
    const lon = Cesium.Math.toDegrees(carto.longitude);
    guided3dAnchor = ground;
    guided3dMarker = viewer.entities.add({
      position: Cesium.Cartesian3.fromDegrees(lon, lat),
      billboard: {
        image: GUIDED3D_RETICLE_IMG,
        width: GUIDED3D_RETICLE_PX,
        height: GUIDED3D_RETICLE_PX,
        heightReference: Cesium.HeightReference.CLAMP_TO_GROUND,
        disableDepthTestDistance: Number.POSITIVE_INFINITY,
      },
    });
    guided3dUnsubRender = viewer.scene.postRender.addEventListener(placeGuided3d);
    guided3d = { lat, lon, multirotor: guidedTargetMultirotor() };
    viewer.scene.requestRender();
  }

  function closeGuided3d() {
    guided3dUnsubRender?.();
    guided3dUnsubRender = undefined;
    if (guided3dMarker && viewer && !viewer.isDestroyed()) {
      viewer.entities.remove(guided3dMarker);
      viewer.scene.requestRender();
    }
    guided3dMarker = undefined;
    guided3dAnchor = undefined;
    guided3dSize = { w: 0, h: 0 };
    guided3d = null;
  }

  function onGuided3dFly(lat: number, lon: number, p: GuidedParams) {
    sendGuidedTarget(lat, lon, p); // re-checks the arming at send time
    setTimeout(closeGuided3d, 0);  // like 2D: let the originating click finish first
  }

  /** Re-anchor the popup on the clicked point (postRender): above it, else below, clamped into the visible map
   *  area; hidden while the point is outside it or behind the camera. Writes the transform only (no layout). */
  function placeGuided3d() {
    const el = guided3dEl;
    if (!el || !viewer || !guided3dAnchor || guided3dSize.w === 0) return; // not measured yet → stays hidden
    const cam = viewer.camera;
    const right = viewer.canvas.clientWidth - Math.max(0, centerInsetRight);
    const bottom = viewer.canvas.clientHeight - Math.max(0, centerInsetBottom);
    const toAnchor = Cesium.Cartesian3.subtract(guided3dAnchor, cam.positionWC, guided3dScratch);
    const p = Cesium.Cartesian3.dot(toAnchor, cam.directionWC) > 0
      ? Cesium.SceneTransforms.worldToWindowCoordinates(viewer.scene, guided3dAnchor, guided3dScratchWin)
      : undefined;
    if (!p || p.x < 0 || p.x > right || p.y < 0 || p.y > bottom) {
      el.style.visibility = 'hidden';
      return;
    }
    const { w, h } = guided3dSize;
    let below = false;
    let top = p.y - GUIDED3D_GAP_PX - h;
    if (top < GUIDED3D_PAD_PX) { below = true; top = p.y + GUIDED3D_GAP_PX; }
    const topC = Math.max(GUIDED3D_PAD_PX, Math.min(top, bottom - GUIDED3D_PAD_PX - h));
    const left = Math.max(GUIDED3D_PAD_PX, Math.min(p.x - w / 2, right - GUIDED3D_PAD_PX - w));
    el.style.transform = `translate(${Math.round(left)}px, ${Math.round(topC)}px)`;
    el.style.visibility = 'visible';
    const tip = guided3dTipEl;
    if (tip) {
      // The tip points at the reticle only while the box sits right above / below it.
      const tipX = p.x - left;
      tip.style.display = topC === top && tipX >= 12 && tipX <= w - 12 ? '' : 'none';
      tip.style.left = `${Math.round(tipX)}px`;
      tip.classList.toggle('below', below);
    }
  }

  // Popup mounted / resized → measure once (not per frame) and place it.
  $effect(() => {
    const el = guided3dEl;
    if (!el) return;
    const ro = new ResizeObserver(() => {
      guided3dSize = { w: el.offsetWidth, h: el.offsetHeight };
      placeGuided3d();
    });
    ro.observe(el);
    return () => ro.disconnect();
  });
  // Same closing rules as the 2D popup: Guided switched off in the panel, or another active vehicle.
  $effect(() => { if (!$guidedActive) untrack(closeGuided3d); });
  $effect(() => { void $activeVehicleId; untrack(closeGuided3d); });

  /** Clicks, presses and the wheel inside the form stay in the form — the events the 2D popup stops
   *  (Leaflet's disableClickPropagation + disableScrollPropagation). The canvas never sees them anyway:
   *  the form is its sibling, and Cesium's handlers listen on the canvas. */
  function stopGuided3dEvent(e: Event) {
    e.stopPropagation();
  }

  // ── Map search and layer track jump (stores/mapFocus, sources 'search' and 'layer') ──
  let searchPin3d: Cesium.Entity | undefined;
  let searchPin3dTimer: ReturnType<typeof setTimeout> | undefined;
  /** Bumped by every camera jump (search, connect, mission fit, log, layer, waypoint): a jump still waiting for its
   *  terrain height is dropped by a newer one. */
  let searchJumpGen3d = 0;
  const SEARCH_PIN_IMG = "data:image/svg+xml;base64," + btoa(SEARCH_PIN_SVG);

  /** Leave follow / orbit / FPV / fleet for free look, the mode's view remembered: the camera is about to be
   *  flown elsewhere. */
  function releaseToFreeLook() {
    if (modeTravel || xfEnter || xfExit) cutTransition();
    if (cameraMode === 'free') return;
    saveModeView();
    if (cameraMode === 'fpv') { exitFpv(); return; }
    leaveLockedMode();
    cameraMode = 'free';
  }

  /** Ellipsoid height (m) of the ground at the target: the most detailed terrain sample if it arrives
   *  within SEARCH_TERRAIN_WAIT_MS, else whatever the loaded tiles say, else 0 (no terrain). Without
   *  it a jump into the mountains would frame a point inside them. */
  async function groundHeightAt(lat: number, lon: number): Promise<number> {
    if (!viewer) return 0;
    const carto = Cesium.Cartographic.fromDegrees(lon, lat);
    const tp = viewer.scene.terrainProvider;
    if (tp && !(tp instanceof Cesium.EllipsoidTerrainProvider)) {
      try {
        const sampled = await Promise.race([
          Cesium.sampleTerrainMostDetailed(tp, [Cesium.Cartographic.clone(carto)]).then((r) => r[0]?.height),
          new Promise<undefined>((res) => setTimeout(() => res(undefined), SEARCH_TERRAIN_WAIT_MS)),
        ]);
        if (sampled !== undefined && Number.isFinite(sampled)) return sampled;
      } catch (e) {
        console.warn("[Map3D] search target terrain sample failed", e);
      }
    }
    if (!viewer || viewer.isDestroyed()) return 0;
    const loaded = viewer.scene.globe.getHeight(carto);
    return loaded !== undefined && Number.isFinite(loaded) ? loaded : 0;
  }

  /** The first fix can carry a height that still lacks its ground correction: a target below the terrain
   *  would park the camera on the ground, so it never sits lower than the terrain there. */
  async function jumpToUavOnConnect3d(lat: number, lon: number, alt: number) {
    const gen = ++searchJumpGen3d;
    aeroFocusGen3d++;
    const ground = await groundHeightAt(lat, lon);
    if (gen !== searchJumpGen3d || !viewer || viewer.isDestroyed() || !isFreeLook() || curReplayActive) return;
    stopEntityTracking();
    viewer.camera.flyToBoundingSphere(
      new Cesium.BoundingSphere(Cesium.Cartesian3.fromDegrees(lon, lat, Math.max(alt, ground)), 1),
      { duration: 1.2, offset: new Cesium.HeadingPitchRange(0, Cesium.Math.toRadians(-45), 600) },
    );
  }

  /** Fly to a search hit or a layer track, looking down at the box laid on the ground at its centre; a bare
   *  point gets a fixed sphere. A track comes from the south at the replay framing's pitch, without a pin, but
   *  its heights are not in the box. */
  async function jumpToSearchTarget3d(f: MapFocusRequest) {
    if (!viewer) return;
    const track = f.source === 'layer';
    const gen = ++searchJumpGen3d;
    aeroFocusGen3d++; // a panel focus still waiting for its terrain height must not fly over this jump
    releaseToFreeLook();
    pendingUavJump3d = false;
    const ground = await groundHeightAt(f.lat, f.lon);
    // While the height was fetched: a newer jump, the view torn down, or a follow mode picked again.
    if (gen !== searchJumpGen3d || !viewer || viewer.isDestroyed() || !isFreeLook() || !active) return;
    stopEntityTracking();
    let sphere: Cesium.BoundingSphere;
    if (f.bounds) {
      const [w, s, e, n] = f.bounds;
      sphere = Cesium.BoundingSphere.fromRectangle3D(Cesium.Rectangle.fromDegrees(w, s, e, n), Cesium.Ellipsoid.WGS84, ground);
      sphere.radius = Math.max(sphere.radius, track ? TRACK_FRAME_MIN_RADIUS_M : SEARCH_MIN_RADIUS_3D_M);
    } else {
      sphere = new Cesium.BoundingSphere(Cesium.Cartesian3.fromDegrees(f.lon, f.lat, ground), SEARCH_POINT_RADIUS_3D_M);
    }
    viewer.camera.flyToBoundingSphere(sphere, {
      duration: 1.5,
      // range 0 = fit the sphere
      offset: track
        ? new Cesium.HeadingPitchRange(0, Cesium.Math.toRadians(TRACK_FRAME_PITCH_DEG), 0)
        : new Cesium.HeadingPitchRange(viewer.camera.heading, Cesium.Math.toRadians(SEARCH_PITCH_3D_DEG), 0),
    });
    if (!track) showSearchPin3d(f.lat, f.lon);
  }

  function clearSearchPin3d() {
    if (searchPin3dTimer) { clearTimeout(searchPin3dTimer); searchPin3dTimer = undefined; }
    if (searchPin3d && viewer && !viewer.isDestroyed()) {
      viewer.entities.remove(searchPin3d);
      viewer.scene.requestRender();
    }
    searchPin3d = undefined;
  }

  /** The search pin: fully visible for SEARCH_PIN_SHOW_MS, then fades out over SEARCH_PIN_FADE_MS
   *  (rendered frame by frame — requestRenderMode draws nothing on its own) and is removed. */
  function showSearchPin3d(lat: number, lon: number) {
    if (!viewer) return;
    clearSearchPin3d();
    const fadeFrom = performance.now() + SEARCH_PIN_SHOW_MS;
    const pin = viewer.entities.add({
      position: new Cesium.ConstantPositionProperty(Cesium.Cartesian3.fromDegrees(lon, lat)),
      billboard: {
        image: SEARCH_PIN_IMG,
        width: 26,
        height: 36,
        verticalOrigin: Cesium.VerticalOrigin.BOTTOM,
        heightReference: Cesium.HeightReference.CLAMP_TO_GROUND,
        disableDepthTestDistance: Number.POSITIVE_INFINITY,
        color: new Cesium.CallbackProperty(() => {
          const k = Math.min(1, Math.max(0, (performance.now() - fadeFrom) / SEARCH_PIN_FADE_MS));
          return Cesium.Color.WHITE.withAlpha(1 - k);
        }, false),
      },
    });
    searchPin3d = pin;
    viewer.scene.requestRender();
    searchPin3dTimer = setTimeout(() => {
      searchPin3dTimer = undefined;
      const step = () => {
        if (searchPin3d !== pin || !viewer || viewer.isDestroyed()) return;
        if (performance.now() >= fadeFrom + SEARCH_PIN_FADE_MS) { clearSearchPin3d(); return; }
        viewer.scene.requestRender();
        requestAnimationFrame(step);
      };
      step();
    }, SEARCH_PIN_SHOW_MS);
  }

  // ── Public API ──

  export function flyTo(lat: number, lon: number, alt = 500) {
    if (!viewer) return;
    stopEntityTracking();
    viewer.camera.flyTo({
      destination: Cesium.Cartesian3.fromDegrees(lon, lat, alt + 300),
      orientation: { heading: 0, pitch: Cesium.Math.toRadians(-45), roll: 0 },
      duration: 1.5,
    });
  }

    export function resetTrail() {
    resetTrail3D();
  }

  const camModeTitle = $derived(
    cameraMode === 'free'   ? 'Camera: Free'        :
    cameraMode === 'fleet'  ? 'Camera: Fleet (frame all vehicles)' :
    cameraMode === 'follow' ? 'Camera: Follow UAV'  :
    cameraMode === 'orbit'  ? 'Camera: Orbit UAV'   :
                              'Camera: FPV (first-person)'
  );
</script>

<div class="map3d-wrapper" style="--map-inset-right: {centerInsetRight}px">
  <div class="cesium-container" bind:this={cesiumContainer}></div>

  {#if cameraMode === 'fpv' && !camXfade}
    {@const sp = convertSpeed(hud.speedMs, hudSpeedUnit)}
    {@const al = convertAltitude(hud.altM, hudAltUnit)}
    <FpvHud
      heading={hud.heading}
      pitch={hud.pitch}
      roll={hud.roll}
      speed={sp.value}
      speedUnit={sp.unit}
      speedDigits={speedDigits(hudSpeedUnit)}
      speedLabel={hud.speedIsAir ? 'ASPD' : 'SPD'}
      altitude={al.value}
      altitudeUnit={al.unit}
      fov={fpvFov}
      fpmGamma={hud.fpmGamma}
      fpmCrab={hud.fpmCrab}
      fpmShown={hud.fpmShown}
    />
  {/if}

  {#if guided3d}
    <!-- Guided "Fly Here" form (onGuided3dClick); positioned by placeGuided3d, hidden until placed. -->
    <!-- svelte-ignore a11y_click_events_have_key_events -->
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div
      class="guided3d-pop"
      style="visibility: hidden"
      bind:this={guided3dEl}
      onclick={stopGuided3dEvent}
      ondblclick={stopGuided3dEvent}
      onmousedown={stopGuided3dEvent}
      ontouchstart={stopGuided3dEvent}
      oncontextmenu={stopGuided3dEvent}
      onwheel={stopGuided3dEvent}
    >
      <button class="guided3d-close" onclick={closeGuided3d} title={$t('window.close')} aria-label={$t('window.close')}>×</button>
      <div class="guided-popup">
        <GuidedTargetForm lat={guided3d.lat} lon={guided3d.lon} multirotor={guided3d.multirotor} onfly={onGuided3dFly} />
      </div>
      <div class="guided3d-tip" bind:this={guided3dTipEl}></div>
    </div>
  {/if}

  <div class="map-controls-corner">
    <button
      class="map-control-btn map-mode-btn"
      onclick={() => onToggleMapView?.()}
      title="2D View"
      aria-label="Switch to 2D view"
    >
      <MapModeIcon mode="2d" />
    </button>

    <button
      class="map-control-btn map-cam-btn"
      class:mode-free={cameraMode === 'free'}
      class:mode-follow={cameraMode === 'follow'}
      class:mode-orbit={cameraMode === 'orbit'}
      class:mode-fpv={cameraMode === 'fpv'}
      class:mode-fleet={cameraMode === 'fleet'}
      disabled={!vehiclePresent}
      onclick={cycleCameraMode}
      title={camModeTitle}
      aria-label={camModeTitle}
    >
      {#if cameraMode === 'fleet'}
        <svg class="cam-icon" viewBox="2.2 2.2 19.6 19.6" width="20" height="20" aria-hidden="true">
          <path d="M3 8V4h4M17 4h4v4M21 16v4h-4M7 20H3v-4" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"/>
          <polygon points="12,7 9.6,13 12,11.8 14.4,13" fill="currentColor"/>
          <polygon points="7.5,12 5.1,18 7.5,16.8 9.9,18" fill="currentColor"/>
          <polygon points="16.5,12 14.1,18 16.5,16.8 18.9,18" fill="currentColor"/>
        </svg>
      {:else if cameraMode === 'follow'}
        <svg class="cam-icon" viewBox="6.25 6 11.5 11.5" width="20" height="20" aria-hidden="true">
          <polygon points="12,6 7.5,17.5 12,15.2 16.5,17.5" fill="currentColor"/>
        </svg>
      {:else if cameraMode === 'orbit'}
        <svg class="cam-icon" viewBox="3 3 18 18" width="20" height="20" aria-hidden="true">
          <circle cx="12" cy="12" r="3" fill="currentColor"/>
          <path d="M12 4 A8 8 0 0 1 20 12" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"/>
          <polyline points="18,8 20,12 16,11" fill="currentColor"/>
          <path d="M12 20 A8 8 0 0 1 4 12" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"/>
          <polyline points="6,16 4,12 8,13" fill="currentColor"/>
        </svg>
      {:else if cameraMode === 'fpv'}
        <svg class="cam-icon" viewBox="1 1 22 22" width="20" height="20" aria-hidden="true">
          <path d="M2 12 C5 6 19 6 22 12 C19 18 5 18 2 12 Z" fill="none" stroke="currentColor" stroke-width="2" stroke-linejoin="round"/>
          <circle cx="12" cy="12" r="3.2" fill="currentColor"/>
        </svg>
      {:else}
        <svg class="cam-icon" viewBox="4.63 4.6 14.51 14.51" width="20" height="20" aria-hidden="true">
          <polygon class="north-tri" points="12,4.6 9.9,8.6 14.1,8.6"/>
          <g transform="translate(0 -1.5) rotate(-70 12 15)">
            <polygon points="12,8.6 7.7,19.6 12,17.4 16.3,19.6" fill="currentColor"/>
          </g>
        </svg>
      {/if}
    </button>

    <button class="map-control-btn map-zoom-btn" use:holdRepeat={{ step: () => zoom3D(1), hold: () => zoom3D(1, ZOOM_HOLD_PART), everyMs: ZOOM_HOLD_MS }} title="Zoom in" aria-label="Zoom in">+</button>
    <button class="map-control-btn map-zoom-btn" use:holdRepeat={{ step: () => zoom3D(-1), hold: () => zoom3D(-1, ZOOM_HOLD_PART), everyMs: ZOOM_HOLD_MS }} title="Zoom out" aria-label="Zoom out">-</button>
  </div>

</div>

<style>
  .map3d-wrapper {
    width: 100%;
    height: 100%;
    position: relative;
  }

  .cesium-container {
    width: 100%;
    height: 100%;
  }

  :global(.cesium-viewer) {
    font-family: 'Segoe UI', Tahoma, sans-serif;
  }

  /* Dev FPS overlay (scene.debugShowFramesPerSecond): move to bottom-left — the default top position
     collides with the time control and the Debug Panel. */
  :global(.cesium-performanceDisplay-defaultContainer) {
    top: auto !important;
    right: auto !important;
    bottom: 8px;
    left: 8px;
  }

  /* ── Guided "Fly Here" form — the 2D popup's look (Map.svelte .guided-popup-wrap + Leaflet's popup
     box), below the corner controls like a Leaflet popup below its controls. ── */
  .guided3d-pop {
    position: absolute;
    left: 0;
    top: 0;
    z-index: 9000;
    box-sizing: content-box;
    max-width: 300px; /* content width, as the 2D popup's maxWidth: the fixed-wing pair needs ~274 px */
    padding: 13px 24px 13px 20px;
    background: rgba(46, 46, 46, 0.97);
    color: #e0e0e0;
    border: 1px solid #37a8db;
    border-radius: 6px;
    box-shadow: 0 2px 10px rgba(0, 0, 0, 0.5);
    font-family: 'Segoe UI', Tahoma, sans-serif;
    font-size: 13px;
    line-height: 1.3;
    pointer-events: auto;
    touch-action: manipulation;
  }
  .guided3d-close {
    position: absolute;
    top: 0;
    right: 0;
    width: 28px;
    height: 28px;
    padding: 0;
    border: none;
    background: none;
    color: #949494;
    font: 18px/28px Tahoma, sans-serif;
    cursor: pointer;
  }
  .guided3d-close:hover { color: #e0e0e0; }
  /* Leaflet-style tip: a rotated square half-hidden behind the box edge, pointing at the reticle. */
  .guided3d-tip {
    position: absolute;
    bottom: -7px;
    width: 12px;
    height: 12px;
    background: rgba(46, 46, 46, 0.97);
    border-right: 1px solid #37a8db;
    border-bottom: 1px solid #37a8db;
    transform: translateX(-50%) rotate(45deg);
    pointer-events: none;
  }
  .guided3d-tip:global(.below) {
    bottom: auto;
    top: -7px;
    border: none;
    border-left: 1px solid #37a8db;
    border-top: 1px solid #37a8db;
  }

  /* ── Controls corner — identical layout to Map.svelte ── */
  .map-controls-corner {
    position: absolute;
    bottom: 8px;
    right: calc(8px + var(--map-inset-right, 0px)); /* clear of a right-edge overlay (phone) */
    z-index: 10000;
    display: flex;
    flex-direction: column;
    gap: 8px;
    pointer-events: all;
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
  /* Phone (PHONE_UI.md D11): pinch zooms, no buttons; the cluster clears the bottom chip row and
     rides along when the widget column slides aside for the replay player (see Map.svelte). */
  :global(html.is-phone) .map-zoom-btn {
    display: none;
  }
  :global(html.is-phone) .map-controls-corner {
    bottom: calc(8px + var(--safe-bottom, 0px));
    transition: right 0.3s ease;
  }
  /* In the floating frame (+page's .layer-map.in-frame): no zoom buttons — wheel, touchpad and
     pinch cover it, and four buttons did not fit a small frame (see Map.svelte). */
  :global(.layer-map.in-frame) .map-zoom-btn {
    display: none;
  }

  /* Free = dimmed, no active lock */
  .map-cam-btn.mode-free {
    background: rgba(46, 46, 46, 0.45);
    border-color: rgba(55, 168, 219, 0.45);
    color: rgba(199, 223, 232, 0.95);
  }

  /* Follow = full blue (smooth chase) */
  .map-cam-btn.mode-fleet {
    background: rgba(55, 168, 219, 0.35);
    border-color: #37a8db;
    color: #fff;
  }
  .map-cam-btn.mode-follow {
    background: rgba(46, 46, 46, 0.92);
    border-color: rgba(55, 168, 219, 0.7);
    color: #37a8db;
  }

  /* Orbit = cyan/teal tint */
  .map-cam-btn.mode-orbit {
    background: rgba(0, 188, 212, 0.2);
    border-color: #00bcd4;
    color: #00bcd4;
  }

  /* FPV = amber tint (first-person) */
  .map-cam-btn.mode-fpv {
    background: rgba(245, 166, 35, 0.2);
    border-color: #f5a623;
    color: #f5a623;
  }

  .map-cam-btn:hover:not(:disabled) {
    background: var(--btn-active-bg) !important;
    border-color: #37a8db !important;
    color: #37a8db !important;
  }

  .map-cam-btn:disabled {
    background: rgba(46, 46, 46, 0.45);
    border-color: rgba(148, 148, 148, 0.35);
    color: rgba(148, 148, 148, 0.6);
    cursor: default;
  }

  /* The drawing fills 75 % of the button: the viewBoxes are cropped to it (app.html). */
  .cam-icon { overflow: visible; width: var(--map-btn-icon, 28.5px); height: var(--map-btn-icon, 28.5px); }
  .north-tri { fill: currentColor; opacity: 0.9; }
</style>
