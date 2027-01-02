<!--
  SPDX-License-Identifier: GPL-3.0-or-later
  Copyright (C) 2026 Marc Hoffmann (b14ckyy)
-->

<script lang="ts">
  import { onDestroy, onMount, tick, untrack } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { listen } from "@tauri-apps/api/event";
  import { open } from "$lib/helpers/fileDialog";
  import { connection, availablePorts, bleDevices, defaultNetPort, netHostOrLocal, hasMsp, linkHasMsp, isArduPilotLink } from "$lib/stores/connection";
  import type { FcInfo, PortInfo, BleDeviceInfo, TransportType, ProtocolType } from "$lib/stores/connection";
  import { settings } from "$lib/stores/settings";
  import { tickSnapshot } from "$lib/helpers/telemetryTick.svelte";
  import { isAndroid, isMobile, isTablet, isPhone as isPhoneDevice, hasSerialPorts, hasRcControl, logPlayerWidth, deviceProfile } from "$lib/platform";
  import { isDebugMode } from "$lib/stores/debug";
  import { telemetry, altReference, groundAnchor, groundAnchorPending, resolveTrueMsl, gpsInject } from "$lib/stores/telemetry";
  import { startRadarListeners, configureRadar, setRadarCenter, setRadarNode } from "$lib/stores/radarTracking";
  import { effectiveLink } from "$lib/helpers/radarPorts";
  import { withNetEntry, netTagOf } from "$lib/helpers/netHistory";
  import { startRadarAlerts, radarAlerts } from "$lib/controllers/radarAlerts";
  import { startBreachMonitor } from "$lib/controllers/breachMonitor";
  import { startTelemetryLostNotice } from "$lib/controllers/telemetryLostNotice";
  import { startVideoRecording } from "$lib/controllers/videoRecording";
  import { syncVideoReplay } from "$lib/controllers/videoReplay";
  import { startAlertAudio } from "$lib/controllers/alertAudio";
  import { get } from "svelte/store";
  import { phoneEdit } from "$lib/stores/phoneEdit.svelte";
  import { t, locale } from 'svelte-i18n';
  import Map from "$lib/components/Map.svelte";
  import Map3D from "$lib/components/Map3D.svelte";
  import CesiumKeyPrompt from "$lib/components/CesiumKeyPrompt.svelte";
  import LogPlayer from "$lib/components/logbook/LogPlayer.svelte";
  import HiresParseModal from "$lib/components/logbook/HiresParseModal.svelte";
  import CompactDbModal from "$lib/components/logbook/CompactDbModal.svelte";
  import ErrorToast from "$lib/components/ErrorToast.svelte";
  import { forgetLinkedFlightsView } from "$lib/components/logbook/LinkedFlights.svelte";
  import { countsForPair, stripLogNumber } from "$lib/helpers/flightlogHelpers";
  import RawTelemetryModal from "$lib/components/RawTelemetryModal.svelte";
  import PhoneBottomChips from "$lib/components/phone/PhoneBottomChips.svelte";
  import PhoneDebugButton from "$lib/components/phone/PhoneDebugButton.svelte";
  import ConnectionPopout from "$lib/components/phone/ConnectionPopout.svelte";
  import PhoneWidgetPanel from "$lib/components/phone/PhoneWidgetPanel.svelte";
  import ConfirmDialog from "$lib/components/ConfirmDialog.svelte";
  import { initTrainerHandover } from "$lib/controllers/trainerHandover";
  import UpdateDialog from "$lib/components/UpdateDialog.svelte";
  import { runUpdateCheck, resolveUpdateKind } from "$lib/controllers/updateCheck";
  import { checkDbBackupPrompt, runPendingDbUpgrade, formatBackupSize, type DbSchemaState, type DbUpgradeOutcome } from "$lib/controllers/dbBackupPrompt";
  import { planDbFolderSwitch, askAboutPreviousDb, type DbFolderPlan } from "$lib/controllers/dbFolderSwitch";
  import { rehashLibraryMissions } from "$lib/helpers/missionLibrary";
  import { exportDatabase, importDatabase, exportAllFlights, removeOriginalLogs, withExportProgress, withImportProgress, type DbTransferUi } from "$lib/controllers/dbTransfer";
  import { offerVideoExport, offerVideoImport, offerVideoDelete } from "$lib/controllers/flightVideoTransfer";
  import { importMissionFile } from "$lib/helpers/missionFile";
  import { LOG_IMPORT_EXTS, LOG_OPEN_EXTS, isImportableLog, isOpenableLog, type DropPlan } from "$lib/helpers/fileDrop";
  import { FileDropController } from "$lib/controllers/fileDrop.svelte";
  import FileDropOverlay from "$lib/components/FileDropOverlay.svelte";
  import { importLayer, openTempLayer, flightToTempLayer, askTempLayerMode, hasTempLayer } from "$lib/stores/mapLayers";
  import { buildTrackKmlExtras } from "$lib/controllers/trackKmlExport";
  import { exportFile, sharesExports, flightFileStem, clearExportCache, setExportErrorReporter } from "$lib/helpers/exportFile";
  import type { LibraryMission } from "$lib/stores/flightlogTypes";
  import DbUpgradeNotice from "$lib/components/DbUpgradeNotice.svelte";
  import ContextMenu from "$lib/components/ContextMenu.svelte";
  import BatchEditPopup from "$lib/components/mission/BatchEditPopup.svelte";
  import ArduBatchEditPopup from "$lib/components/mission/ArduBatchEditPopup.svelte";
  import { closeBatchEdit } from "$lib/stores/batchEdit";
  import type { DialogButton, DialogOptions } from "$lib/components/ConfirmDialog.svelte";
  import Toolbar from "$lib/components/Toolbar.svelte";
  import RelayPanel from "$lib/components/RelayPanel.svelte";
  import WindowResizeBorders from "$lib/components/WindowResizeBorders.svelte";
  import StatusBar from "$lib/components/StatusBar.svelte";
  import "$lib/stores/rcSession"; // global RC session (keeps engage alive across navigation; involuntary-loss guard)
  import NavRail from "$lib/components/NavRail.svelte";
  import PanelPlayground from "$lib/components/panel/PanelPlayground.svelte";
  import UavInfoPanel from "$lib/components/UavInfoPanel.svelte";
  import LogbookPanel from "$lib/components/logbook/LogbookPanel.svelte";
  import MissionPanel from "$lib/components/mission/MissionPanel.svelte";
  import SystemSwitchDialog from "$lib/components/mission/SystemSwitchDialog.svelte";
  import MissionDialogHost from "$lib/components/mission/MissionDialogHost.svelte";
  import MavCommandPanel from "$lib/components/control/MavCommandPanel.svelte";
  import FleetPanel from "$lib/components/FleetPanel.svelte";
  import GroupCommandBar from "$lib/components/GroupCommandBar.svelte";
  import { vehicles } from "$lib/stores/vehicles";
  import { selectedVehicleIds } from "$lib/stores/fleetSelection";
  import { fleetEnabled, loadFleetMode } from "$lib/stores/fleetMode";
  import { startFleetRecordingNotice } from "$lib/controllers/fleetRecordingNotice";
  import { startTelemetryLevelNotice } from "$lib/controllers/telemetryLevelNotice";
  import { enqueueFlightDialog, dropQueuedFlightDialogs } from "$lib/controllers/flightDialogQueue";
  import { navTabRequest } from "$lib/stores/navRequest";
  import RcControlPanel from "$lib/components/control/RcControlPanel.svelte";
  import FcConfigPanel from "$lib/components/fcconfig/FcConfigPanel.svelte";
  import { fcConfigSystem } from "$lib/stores/fcConfig";
  import VirtualSticks from "$lib/components/control/VirtualSticks.svelte";
  import VideoPanel from "$lib/components/video/VideoPanel.svelte";
  import RadarPanel from "$lib/components/RadarPanel.svelte";
  import AirspaceManagerPanel from "$lib/components/AirspaceManagerPanel.svelte";
  import { geozoneWorking } from "$lib/stores/geozone";
  import { fenceWorking } from "$lib/stores/fence";
  import { rallyWorking } from "$lib/stores/rally";
  import RadarAlertBanner from "$lib/components/RadarAlertBanner.svelte";
  import StatusTextToasts from "$lib/components/StatusTextToasts.svelte";
  import { startStatusText, clearStatusHistory, restoreStatusHistory } from "$lib/stores/statusText";
  import { panelDockRight, panelAlertLevel } from "$lib/stores/panelDock";
  import { onMapAccessRequested, PANEL_YIELD_MAP_FRACTION } from "$lib/stores/panelYield";
  import SettingsPanel from "$lib/components/SettingsPanel.svelte";
  import { ensureUserLocation, requestUserLocation, userGeoLocation } from "$lib/helpers/userLocation";
  import { gcsLocation, gcsAccuracyM } from "$lib/stores/gcsLocation";
  import { fetchAero, resetAero, aeroRetry, aeroDebugUav, aeroSelected } from "$lib/stores/airspace";
  import { PlaybackController } from '$lib/controllers/playbackController';
  import { refreshSerialPorts, connectFC, disconnectFC, startBleScan, stopBleScan, startBleDeviceListener, stopBleDeviceListener, clearBleDevices, disconnectLink, recoverBackendLinks } from '$lib/controllers/connectionController';
  import * as logbookCtrl from '$lib/controllers/logbookController';
  import { loadReplayWind, seekReplayWind } from '$lib/controllers/windAloft';
  import * as widgetCtrl from '$lib/controllers/widgetController';
  import * as phoneCtrl from '$lib/controllers/phoneWidgetController';
  import { PHONE_GRID_PAD } from '$lib/config/phoneGrid';
  import type { PhoneWidgetsConfig } from '$lib/controllers/phoneWidgetController';
  import { isValidGpsCoordinate, isArmed, inavUploadLockKey } from '$lib/helpers/telemetry';
  import { anyCase } from '$lib/helpers/fileFilters';
  import { liveTrack, appendLivePoint, clearLiveTrack, backfillLivePoints, restoreLivePoints, type LiveTrackPoint } from '$lib/stores/liveTrack';
  import { liveTrueMsl, liveTrueMslOfGps, liveHeightNewFlight } from '$lib/stores/liveHeight';
  import { toTelemetryData } from '$lib/adapters/telemetryAdapter';
  import { heightMslAt } from '$lib/helpers/trackHeight';
  import { activeWpNumber, replayWpTotal } from '$lib/stores/navStatus';
  import { missionManagerOpen, missionManagerSelectedId, requestOpenFlightId, requestOpenMissionId, missionLibraryRevision } from '$lib/stores/missionManager';
  import { batteryManagerOpen, batteryManagerCreateSerial, normalizeSerial } from '$lib/stores/batteryManager';
  import { vehicleManagerOpen, vehicleManagerCreatePrefill, vehicleManagerSelectedId } from '$lib/stores/vehicleManager';
  import { settleEndFlightVehicle } from '$lib/controllers/vehicleLinkController';
  import type { BlackboxImportStatus } from '$lib/stores/flightlog';
  import { missionDbGet, missionDbList, missionDbForFlight, flightLoggedWpCount, flightLinkMission, missionDbGeocode, flightSetBatterySerial, updateFlightNotes, getFlight, flightlogCommitPending, flightlogDiscardPending, flightlogContinuePending, scanOrphanSessions, recoverDiscard, recoverSaveIncomplete, recoverContinue, batteryDbFindBySerial, batteryDbAddUsage, blackboxLegacyMode, blackboxDecoderAvailable, downloadBlackboxDecode, hiresInfo, hiresParse, hiresSample, hiresDrop, hiresCleanup, scratchDir, scratchClear, applyTrackHeights, type TrackHeightList } from '$lib/stores/flightlog';
  import EndFlightDialog from "$lib/components/logbook/EndFlightDialog.svelte";
  import type { EndFlightStats, EndFlightIdentity } from "$lib/components/logbook/EndFlightDialog.svelte";
  import RecoveryPrompt from "$lib/components/logbook/RecoveryPrompt.svelte";
  import DisconnectArmedDialog from "$lib/components/logbook/DisconnectArmedDialog.svelte";
  import { haversineDistance, bearing, destinationPoint } from '$lib/utils/geo';
  import { ensureInLibrary } from '$lib/controllers/missionLibrarySave';
  import { downloadToMap, loadInavFileToMap, loadLibraryRowToMap, loadMavFileToMap } from '$lib/controllers/missionLoad';
  import { homePosition, setVehicleHome, clearHome } from '$lib/stores/home';
  import { isActive, links, activeVehicleId, refreshLinks } from '$lib/stores/vehicles';
  import { parseVehicleId } from '$lib/helpers/vehicleId';
  import { ingestFcGuidedTarget, ingestVehicleGuidedTarget, ingestLandedState, ingestSystemStatus } from '$lib/controllers/vehicleControl';
  import { MAP_PROVIDERS } from "$lib/config/mapProviders";
  import { tileCacheStats, setCacheMaxMB, clearCache } from "$lib/cache/tileCache";
  import { weatherTempDisplayFromC, weatherWindDisplayFromMs, weatherTempCFromDisplay, weatherWindMsFromDisplay, canonicalWeatherDescription } from "$lib/helpers/weather";
  import type { TileCacheStats } from "$lib/cache/tileCache";
  import WidgetPanel from "$lib/components/WidgetPanel.svelte";
  import VideoBackdropMap from "$lib/components/video/VideoBackdropMap.svelte";
  import VideoAugment from "$lib/components/video/VideoAugment.svelte";
  import { videoAugment } from "$lib/stores/videoAugment";
  import { LARGE_BASE_VMIN } from "$lib/config/widgetRegistry";
  import FloatingVideoWindow from "$lib/components/video/FloatingVideoWindow.svelte";
  import { startDetachedVideo, stopDetachedVideo } from "$lib/controllers/detachedVideo";
  import PhoneVideoDock from "$lib/components/phone/PhoneVideoDock.svelte";
  import MapSearch from "$lib/components/MapSearch.svelte";
  import PhoneBottomBar from "$lib/components/phone/PhoneBottomBar.svelte";
  import PhoneDragGhost from "$lib/components/phone/PhoneDragGhost.svelte";
  import { setNativeRightBound, MAX_SURFACES as NATIVE_SURFACE_CAP } from "$lib/controllers/nativeVideo";
  import { doubleTap, mouseDoubleClick } from "$lib/helpers/doubleTap";
  import { startFloatMove, startFloatResize } from "$lib/helpers/floatWindowGestures";
  import { initVideo, videoState, videoDetached, videoStream, bindVideoEl, setMapLocation, reportMjpegError, setVideoWidgetActive, floatFrameRect, togglePhoneDockCompact, PHONE_DOCK_COMPACT, FLOAT_BEZEL_PX, FLOAT_MARGIN_PX, FLOAT_BTN_PX, FLOAT_BTN_GAP_PX } from "$lib/stores/video";
  import { canvasSink, mjpegSink } from "$lib/controllers/mjpegSink";
  import { nativeSurface, activeNativeSurfaces } from "$lib/controllers/nativeVideo";
  import { augmentHost } from "$lib/controllers/augmentHost";
  import { lowPowerActive } from "$lib/stores/lowPower";
  import { cameraMotionAllowed } from "$lib/helpers/cameraMotion";
  import { vehicleOnMap } from "$lib/stores/vehicleOnMap";
  import { initPulseBlink } from "$lib/stores/pulseBlink";
  import { openUrl } from "@tauri-apps/plugin-opener";
  import TerrainAnalysisPanel from "$lib/components/terrain/TerrainAnalysisPanel.svelte";
  import { editMode, tempEditWp, allJumpErrors, replayActive, mission, missionUpload, missionFcInfo, missionReadFile } from "$lib/stores/mission";
  import { pendingSystemSwitch, autopilotSystem, autopilotLocked, setAutopilotSystem, switchAutopilotSystem } from "$lib/stores/autopilotContext";
  import { systemOfFormat } from "$lib/stores/autopilotSystem";
  import { editorFor, activeEditor, activeMissionFlags, activeMissionCount, type FlownMission } from "$lib/stores/missionEditor";
  import { arduEditMode, arduTempEditWp, parseArduMissionFile, arduMissionFlags, arduFcTransferBusy } from "$lib/stores/missionArdupilot";
  import { terrainAnalysis, patchTerrainAnalysis } from "$lib/stores/terrainAnalysis";
  import { DEFAULT_RADAR, DEFAULT_AIRSPACE, BUILTIN_ADSB_PROVIDERS } from "$lib/stores/settings";
  import { catalogAdsbFeeds, providerCatalog, startProviderCatalog } from "$lib/stores/providerCatalog";
  import type { AppSettings, InterfaceSettings, PanelConfig, RadarSettings, GcsMode, AirspaceSettings, SystemMessagesLevel, LogLevel, MavlinkTelemetryLevel } from "$lib/stores/settings";
  import { layout, GRID_DEFAULTS } from '$lib/stores/layout';
  import {
    getDefaultFlightlogPath,
    getDefaultRawLogPath,
    pickedFileName,
    releasePickedFile,
    type BlackboxImportProgress,
    type Flight,
    type FlightSummary,
    type TelemetryRecord,
  } from "$lib/stores/flightlog";
  import type { TrackColorMode } from "$lib/helpers/trackColors";
  import { replayAgl, updateReplayAgl } from "$lib/stores/replayAgl";
  import { PLATFORM_GENERIC, type UavModelOverride } from "$lib/helpers/uavIcons";
  import { modeCategory } from "$lib/helpers/flightModeRegistry";
  import type { MapView2d } from "$lib/helpers/mapViewMatch";

  // ── Layout zone CSS custom properties (driven by layout store) ──
  const gridSideWidth = $derived(
    $layout.sideDock.sizeOverride ?? GRID_DEFAULTS.sideDockWidth
  );

  // Map view mode: 2D (Leaflet) or 3D (CesiumJS)
  let mapViewMode = $state<'2d' | '3d'>('2d');
  // Mounted by the preload below or the first switch to 3D, then kept mounted (hidden) so toggles skip the
  // viewer re-init; Map3D's `active` prop pauses its render loop while hidden.
  let map3dEverOpened = $state(false);
  $effect(() => { if (mapViewMode === '3d') map3dEverOpened = true; });
  // The viewer is built in the background once start-up has settled, so the first switch skips its construction
  // and the terrain handshake (nothing renders while hidden).
  const MAP3D_PRELOAD_DELAY_MS = 3000;
  onMount(() => {
    const timer = setTimeout(() => { map3dEverOpened = true; }, MAP3D_PRELOAD_DELAY_MS);
    return () => clearTimeout(timer);
  });
  // Edit mode exists on the full 2D map only: entering it leaves 3D. The single-waypoint editor works in
  // both views; either brings the map back from a video frame (untracked: that transition only) in 2D,
  // because a restored 3D view would end edit mode and close the editor.
  $effect(() => {
    const editing = $editMode || $arduEditMode;
    if (editing || $tempEditWp !== null || $arduTempEditWp !== null) untrack(() => {
      if (editing && (mapViewMode === '3d' || mapSwitch === '3d')) { cutMapSwitch(); mapViewMode = '2d'; }
      if (mapInFrame) { savedMapViewMode = '2d'; setMapLocation('main'); }
    });
  });
  // A view switch closes the editors (they are placed for the view they opened in); 3D ends edit mode.
  $effect(() => {
    const to3d = mapViewMode === '3d';
    untrack(() => {
      closeBatchEdit();
      tempEditWp.set(null); arduTempEditWp.set(null);
      if (to3d) { editMode.set(false); arduEditMode.set(false); }
    });
  });
  // Edit mode (INAV `editMode` and ArduPilot/PX4 `arduEditMode` alike) lives only while the mission tab is
  // active: every way of leaving it ends the mode. Parking the panel keeps it — that is how the map gets
  // the whole screen while waypoints are placed.
  $effect(() => {
    if (activeTab !== 'mission') untrack(() => {
      if ($editMode) editMode.set(false);
      if ($arduEditMode) arduEditMode.set(false);
    });
  });
  type TrailPoint = { lat: number; lon: number; mode: string };
  /** 2D map instance — trail backfill after the page was hidden (BACKGROUND_TELEMETRY.md), a resumed flight's
   *  trail, and its view for the seamless 2D ⇄ 3D switch. */
  let mapRef: {
    appendTrailPoints?: (points: TrailPoint[]) => void;
    restoreTrail?: (points: TrailPoint[]) => void;
    getView?: () => MapView2d | null;
    showView?: (lat: number, lon: number, zoom: number) => void;
  } | undefined = $state();
  // `connection-lost` while hidden → one reconnect attempt on return (unless the recording-interrupted
  // prompt took over). Not a loop.
  let lostWhileHidden = false;

  /** Map3D instance: the camera focus (radar centre, instant 3D→2D switch) and the seamless switch. */
  let map3dRef: {
    getCamFocus?: () => { lat: number; lon: number; range: number } | null;
    getCamSubpoint?: () => { lat: number; lon: number } | null;
    getCamGeo?: () => { sub: { lat: number; lon: number }; focus: { lat: number; lon: number } | null; headingDeg: number } | null;
    isFreeLook?: () => boolean;
    applyIonToken?: (token: string) => void;
    canSeamlessSwitch?: () => boolean;
    prepareEnter?: (view: MapView2d) => Promise<boolean>;
    runEnter?: () => Promise<void>;
    prepareExit?: () => { lat: number; lon: number; zoom: number; linked: boolean } | null;
    exitPlan?: () => { lat: number; lon: number; zoom: number } | null;
    runExit?: (view: MapView2d) => Promise<boolean>;
    finishExit?: () => void;
    cutTransition?: () => void;
  } | undefined = $state();

  // Cesium key prompt: no token (re-armed on each 2D→3D switch, so "remind later" returns) or a token
  // ion refused (onIonTokenRejected, once per terrain request). "Don't remind me" silences both.
  let cesiumKeyPromptOpen = $state(false);
  let cesiumPromptArmed = true; // re-armed whenever we leave 3D, so "remind later" re-triggers
  // A refusal while 3D is hidden (the preloaded viewer) waits for 3D to be shown.
  let ionRejectedUnseen = false;
  $effect(() => {
    if (mapViewMode === '3d') {
      const s = get(settings);
      if (ionRejectedUnseen) {
        ionRejectedUnseen = false;
        onIonTokenRejected();
      } else if (cesiumPromptArmed && !s.cesiumIonToken && !s.cesiumKeyPromptDismissed) {
        cesiumKeyPromptOpen = true;
        cesiumPromptArmed = false;
      }
    } else {
      cesiumPromptArmed = true;
    }
  });
  let cesiumKeyRejected = $state(false);
  function onIonTokenRejected() {
    if (get(settings).cesiumKeyPromptDismissed) return;
    if (mapViewMode !== '3d') { ionRejectedUnseen = true; return; }
    cesiumKeyRejected = true;
    cesiumKeyPromptOpen = true;
  }
  function cesiumKeyClose() {
    cesiumKeyPromptOpen = false;
    cesiumKeyRejected = false;
  }
  function cesiumKeySave(token: string) {
    applySettingsPatch({ cesiumIonToken: token });
    cesiumKeyClose();
  }
  function cesiumKeyRemindLater() { cesiumKeyClose(); }
  function cesiumKeyIgnore() {
    settings.patch({ cesiumKeyPromptDismissed: true });
    cesiumKeyClose();
  }
  // 2D follow state, lifted here so it survives the 2D map's remount on each 2D↔3D toggle
  // (the 3D camera mode persists on its own since Map3D stays mounted).
  let map2dViewMode = $state<'free' | 'follow' | 'heading-follow' | 'fleet'>('free');

  // ── Camera modes and the vehicle ── without the vehicle marker both views are free. A gap shorter than
  // VEHICLE_GONE_MS (the active vehicle switched, a replay flight swapped) does not count as gone.
  const VEHICLE_GONE_MS = 1000;
  let vehiclePresent = $state(false);
  $effect(() => {
    if ($vehicleOnMap) { vehiclePresent = true; return; }
    const timer = setTimeout(() => { vehiclePresent = false; }, VEHICLE_GONE_MS);
    return () => clearTimeout(timer);
  });
  $effect(() => {
    if (vehiclePresent) return;
    untrack(() => {
      if (miniLockActive) savedMode2d = 'free';
      else map2dViewMode = 'free';
    });
  });

  // ── Seamless 2D ⇄ 3D switch ── both layers show while it runs, the 3D layer stacked above the 2D map.
  // Instant with reduced motion, in the locked mini map, and before the viewer exists.
  let mapSwitch = $state<null | '2d' | '3d'>(null); // target of the running switch
  let mapSwitchGen = 0;
  let map3dLayerEl: HTMLDivElement | undefined = $state();

  function seamlessSwitchAllowed(): boolean {
    if (!cameraMotionAllowed() || miniMapLocked) return false;
    return !!map3dRef?.canSeamlessSwitch?.() && !!mapRef?.getView && !!map3dLayerEl;
  }

  function endMapSwitch() {
    mapSwitch = null;
  }

  function nextPaint(): Promise<void> {
    return new Promise((resolve) => requestAnimationFrame(() => resolve()));
  }

  /** Cuts a running switch to its end state; for whatever is about to set `mapViewMode` directly. */
  function cutMapSwitch() {
    const target = mapSwitch;
    if (!target) return;
    mapSwitchGen++;
    map3dRef?.cutTransition?.();
    endMapSwitch();
    mapViewMode = target;
  }

  // A throw anywhere inside must not leave both layers inert: the switch is cut if it still runs.
  async function seamlessTo3d() {
    const view = mapRef?.getView?.();
    if (!view || !map3dRef?.prepareEnter) { mapViewMode = '3d'; return; }
    const gen = ++mapSwitchGen;
    mapSwitch = '3d';
    try {
      await tick(); // the 3D layer is laid out visible (at opacity 0) before Cesium sizes and renders it
      if (gen !== mapSwitchGen) return;
      const ready = await map3dRef.prepareEnter(view);
      if (gen !== mapSwitchGen) return;
      if (!ready) { cutMapSwitch(); return; }
      // No fade: the top-down 3D picture is the 2D one. Map3D leaves the camera to the switch while it runs.
      mapViewMode = '3d';
      // The tilt starts only after the 3D layer has been on screen for a frame, still straight down.
      await tick();
      await nextPaint();
      await nextPaint();
      if (gen !== mapSwitchGen) return;
      await map3dRef.runEnter?.();
      if (gen !== mapSwitchGen) return;
      endMapSwitch();
    } finally {
      if (gen === mapSwitchGen && mapSwitch !== null) cutMapSwitch();
    }
  }

  async function seamlessTo2d() {
    const gen = ++mapSwitchGen;
    mapSwitch = '2d';
    try {
      const plan = map3dRef?.prepareExit?.();
      if (!plan) { endMapSwitch(); toggleMapViewInstant(); return; }
      // Only the linked free cameras hand the view over; otherwise the 2D map keeps its own.
      if (plan.linked) mapRef?.showView?.(plan.lat, plan.lon, plan.zoom);
      const view = mapRef?.getView?.() ?? { ...plan, bearingDeg: 0 };
      const swung = await map3dRef?.runExit?.(view);
      if (gen !== mapSwitchGen) return;
      if (!swung) { cutMapSwitch(); return; }
      mapViewMode = '2d';
      map3dRef?.finishExit?.();
      endMapSwitch();
    } finally {
      if (gen === mapSwitchGen && mapSwitch !== null) cutMapSwitch();
    }
  }

  function toggleMapView() {
    cutMapSwitch();
    if (!seamlessSwitchAllowed()) toggleMapViewInstant();
    else if (mapViewMode === '3d') void seamlessTo2d();
    else void seamlessTo3d();
  }

  function toggleMapViewInstant() {
    if (mapViewMode === '3d') {
      // 3D → 2D: a linked free 2D map takes the point the camera looks at and the zoom that fits its range.
      const plan = map3dRef?.exitPlan?.();
      if (plan) mapRef?.showView?.(plan.lat, plan.lon, plan.zoom);
      mapViewMode = '2d';
    } else {
      map3dEverOpened = true;
      mapViewMode = '3d';
    }
  }

  // Measured container dimensions (bind:clientWidth/Height on grid zones)
  let bottomDockW = $state(800);
  let bottomDockH = $state(200);
  // Live toolbar height (exposed as --toolbar-h); the absolutely-positioned nav rail + panels track it.
  // The phone has no toolbar at all (Dev-Docs active/PHONE_UI.md).
  const phoneUi = isPhoneDevice;
  let toolbarH = $state(phoneUi ? 0 : 53);
  /** Rendered width of the phone widget column (reported by PhoneWidgetPanel) → the grid column. */
  let phonePanelW = $state(0);
  let sideDockW = $state(200);
  let sideDockH = $state(400);
  // Each dock panel's own cross-axis extent (its largest widget), reported by WidgetPanel — the dock
  // zone stays the reference that defines the L unit, the panel inside hugs the screen edge.
  let bottomPanelCrossPx = $state(0);
  let sidePanelCrossPx = $state(0);

  // Viewport size (for the snapped floating-video reserve)
  let winW = $state(typeof window !== 'undefined' ? window.innerWidth : 1280);
  let winH = $state(typeof window !== 'undefined' ? window.innerHeight : 720);

  /** The replay player's full panel is showing (paused / pinned) — reported by LogPlayer. */
  let playerExpanded = $state(false);
  // Phone: the full player must fit between the burger (12 + 42 + 8) and the chain-link button (8 + 42 + 8)
  // with 8px each side; the shortfall slides the widget column out right, at most by its width. 0 while
  // the player is collapsed or closed.
  const PHONE_PLAYER_CHROME_PX = 62 + 58 + 16;
  const phoneShift = $derived(
    phoneUi && playerExpanded
      ? Math.min(phonePanelW, Math.max(0, Math.round(logPlayerWidth + PHONE_PLAYER_CHROME_PX + phonePanelW - winW)))
      : 0,
  );
  // Phone portrait: too narrow to fit the bottom HUD tiles in one row without clipping, so the dock
  // wraps them onto two rows (see the sizing below + the flex-wrap rule in WidgetPanel). Tablets and
  // desktop keep the single row. `winW`/`isMobile` are reactive so a rotate re-evaluates this.
  const isPhonePortrait = $derived(isMobile && winW <= 600);
  const bottomRows = $derived(isPhonePortrait ? 2 : 1);
  // Phone gets a taller dock (room for two HUD rows); otherwise the layout store override or default.
  const gridBottomHeight = $derived(
    $layout.bottomDock.sizeOverride ??
      (isPhonePortrait ? 'clamp(230px, 40vh, 380px)' : GRID_DEFAULTS.bottomDockHeight)
  );

  // Map-swap: the full-size video sink shown in the map zone when videoPrimary.
  let mapVideoEl = $state<HTMLVideoElement | null>(null);
  $effect(() => {
    bindVideoEl(mapVideoEl, $videoStream);
  });

  // Global UI scale (1 = 100%, up to 2). Zooms the chrome via `.ui-scale`; the map
  // (`.layer-map`) stays unzoomed/native. See docs/archive/UI_SCALING.md.
  let uiScale = $state(1);

  // Fully populated nav rail in logical px: hamburger 44 + 4 top margin + 9 tabs ×40 + 8 gaps ×2
  // (DEV excluded). A fixed reference on purpose — the live rail height varies with connection state.
  const NAV_RAIL_FULL_HEIGHT = 424;

  // Floating-window rect: ONE computation (`floatFrameRect`) for the window, the map swapped into its frame
  // and the dock reserve. In the zoomed layer's logical px; the unzoomed map's rect is that × uiScale,
  // inside the desktop frame's bezel.
  const logicalW = $derived(winW / uiScale);
  const logicalH = $derived(winH / uiScale);
  const floatFrame = $derived(floatFrameRect($videoState, logicalW, logicalH));
  // Phone (PHONE_VIDEO.md D2): the docked frame — stream aspect fitted into 40 % of the map-area height /
  // 50 % of its width (2/3 of that when compact), bottom-right left of the corner-control column, aligned
  // with the chip row. Same numbers drive PhoneVideoDock and the in-frame map.
  const phoneMapW = $derived(winW - phonePanelW + phoneShift);
  const dockH = $derived.by(() => {
    const aspect = $videoState.aspect || 16 / 9;
    const scale = $videoState.phoneDockCompact ? PHONE_DOCK_COMPACT : 1;
    return Math.round(Math.min(0.4 * winH, (0.5 * phoneMapW) / aspect) * scale);
  });
  const dockW = $derived(Math.round(dockH * ($videoState.aspect || 16 / 9)));
  const dockLeft = $derived(phoneMapW - 8 - 38 - 8 - dockW);
  const dockTop = $derived(winH - 8 - dockH);
  const floatH = $derived(phoneUi ? dockH : floatFrame.height);
  const floatW = $derived(phoneUi ? dockW : floatFrame.width);
  const floatLeft = $derived(phoneUi ? dockLeft : floatFrame.left);
  const floatTop = $derived(phoneUi ? dockTop : floatFrame.top);

  // Panel bottom reserve (logical px): above the docked video, else above the dock tiles; each is given up when the
  // panel would get shorter than the nav rail. A panel left of the tiles runs down to the rail's 6px gap.
  // PanelShell's tablet block reads it too.
  const PANEL_VIDEO_GAP_PX = 6;
  /** Left edge of the widget tiles in the bottom dock, in screen px like `panelDockRight`; Infinity while
   *  the dock shows none. */
  let bottomTilesLeft = $state(Infinity);
  const videoDockedUnderPanels = $derived(
    !phoneUi && $videoState.enabled && !$videoDetached && $videoState.floating && $videoState.floatSnapped,
  );
  const panelLeftOfDockTiles = $derived(
    $panelDockRight > 0 && $panelDockRight + PANEL_VIDEO_GAP_PX * uiScale <= bottomTilesLeft,
  );
  const panelBottomReserve = $derived.by(() => {
    const panelRoom = (reservePx: number) => logicalH - toolbarH - reservePx - 24 - 12;
    // The panel's bottom edge is the reserve plus the status bar (24px) above the frame's bottom.
    const videoPx = videoDockedUnderPanels ? logicalH - floatTop - 24 + PANEL_VIDEO_GAP_PX : 0;
    const dockPx = panelLeftOfDockTiles ? 6 : bottomDockH;
    if (videoPx > dockPx && panelRoom(videoPx) >= NAV_RAIL_FULL_HEIGHT) return `${Math.round(videoPx)}px`;
    if (panelLeftOfDockTiles) return '6px';
    return panelRoom(bottomDockH) < NAV_RAIL_FULL_HEIGHT ? '6px' : gridBottomHeight;
  });
  // The phone's docked frame is chromeless (its body fills the frame); the desktop frame's bezel
  // insets the picture — and the swapped-in map — by this much.
  const floatBezel = $derived(phoneUi ? 0 : FLOAT_BEZEL_PX);
  // Width the bottom dock must yield to the bottom-left video window + its toggle button: the
  // snapped window with the button on its right while it is out, the button alone in the corner
  // while it is parked or moved away. Nothing while no source is active (no window, no button).
  const videoReserve = $derived(
    !$videoState.enabled || $videoDetached
      ? 0
      : ($videoState.floating && $videoState.floatSnapped ? floatW + FLOAT_BTN_GAP_PX : 0) +
        FLOAT_MARGIN_PX + FLOAT_BTN_PX + FLOAT_BTN_GAP_PX,
  );
  // `videoReserve` is measured from the window's left edge, but the dock zone starts right of the nav-rail
  // column in the wide layout — the dock yields only the part that reaches into its own zone.
  let bottomDockEl = $state<HTMLDivElement | null>(null);
  let bottomDockLeft = $state(0);
  $effect(() => {
    void winW; void bottomDockW; // the zone's left edge moves with the window and the layout
    bottomDockLeft = bottomDockEl?.offsetLeft ?? 0;
  });
  const videoReserveDock = $derived(Math.max(0, videoReserve - bottomDockLeft));
  // The tile strip is centred: it moves with the dock's width and the video's reserve.
  $effect(() => {
    const dock = bottomDockEl;
    void winW; void bottomDockW; void videoReserveDock; void uiScale;
    const shown = $layout.bottomDock.visible;
    if (!dock) return;
    const measure = () => {
      const r = dock.querySelector<HTMLElement>('.widget-panel')?.getBoundingClientRect();
      bottomTilesLeft = shown && r && r.width > 0 ? r.left : Infinity;
    };
    const strip = dock.querySelector<HTMLElement>('.widget-panel');
    const ro = new ResizeObserver(measure);
    ro.observe(dock);
    if (strip) ro.observe(strip);
    const frame = requestAnimationFrame(measure);
    return () => { ro.disconnect(); cancelAnimationFrame(frame); };
  });
  // The phone's widget column overlays the map: no native surface may show through it (the docked
  // frame parks behind it) — the surface router clips at its edge.
  $effect(() => {
    setNativeRightBound(phoneUi ? phoneMapW : null);
  });
  // The single map jumps to whichever video surface was double-clicked: `floating` → the chromeless
  // floating window frame, `widget` → the video-widget tile (its published rect). Every other surface
  // shows video. `main` (default) = the normal full-screen map.
  const mapInFrame = $derived($videoState.mapLocation !== 'main' && $videoState.status === 'live');
  // Map centre offset for the covered right edge (PHONE_UI.md D16) — only while the map is full screen;
  // in a frame nothing covers it, and a shifted centre put the follow anchor on the frame's edge.
  const phoneMapInset = $derived(phoneUi && !mapInFrame ? phonePanelW - phoneShift : 0);
  // …and for the bottom widget slots (PHONE_BOTTOM_WIDGETS.md B7): the tallest filled tile plus its
  // 8 px edge margin, published by PhoneBottomBar; 0 while every slot is empty.
  let phoneBarH = $state(0);
  /** The open nav rail's right edge on the phone: 12 px offset + 42 px buttons (NavRail.svelte); the
   *  bottom tiles keep clear of it (PHONE_BOTTOM_WIDGETS.md B4). */
  const NAV_RAIL_RIGHT_PX = 54;
  const phoneMapInsetBottom = $derived(phoneUi && !mapInFrame && phoneBarH > 0 ? phoneBarH + 8 : 0);
  // Full-screen map box rounded to whole px (see mapFrameStyle): the CSS fallback `calc(53px * scale)` lands
  // on fractions at uiScale 1.25/1.5 and leaks tile seams. Map.svelte's ResizeObserver handles the resize.
  const mapLayerStyle = $derived(
    phoneUi
      ? 'top:0; bottom:0;' // the whole screen — the map runs on under the widget column's glass
      : `top:${Math.round(53 * uiScale)}px; bottom:${Math.round(24 * uiScale)}px;`,
  );
  const mapFloating = $derived($videoState.mapLocation === 'floating');
  const mapInWidget = $derived($videoState.mapLocation === 'widget');
  // Rounded to whole px wherever the unzoomed map layer is placed: a fractional origin puts tile edges on
  // subpixels and WebKitGTK antialiases each tile layer → hairline seams. .miniframe-ctl uses this same
  // string so it stays aligned.
  const mapFrameStyle = $derived(
    `left:${Math.round((floatLeft + floatBezel) * uiScale)}px; top:${Math.round((floatTop + floatBezel) * uiScale)}px; width:${Math.round((floatW - 2 * floatBezel) * uiScale)}px; height:${Math.round((floatH - 2 * floatBezel) * uiScale)}px;`,
  );
  // The rect the in-frame map is positioned into (screen px): the floating frame, or the widget tile.
  const inFrameStyle = $derived(
    mapFloating
      ? mapFrameStyle
      : $videoState.widgetRect
        ? `left:${Math.round($videoState.widgetRect.x)}px; top:${Math.round($videoState.widgetRect.y)}px; width:${Math.round($videoState.widgetRect.w)}px; height:${Math.round($videoState.widgetRect.h)}px;`
        : '',
  );

  // Safety: if the video feed drops while the map is parked on a video surface, bring it back.
  $effect(() => {
    if ($videoState.mapLocation !== 'main' && $videoState.status !== 'live') {
      untrack(() => setMapLocation('main'));
    }
  });

  // The widget mini map (and the phone's docked frame, PHONE_VIDEO.md D6) is locked to 2D + follow, zoom
  // only; a tap toggles heading-up/north-up (remembered). Only while mapInFrame — a stale mapLocation with
  // the video off must not put the FULL map into mini mode.
  const miniMapLocked = $derived(mapInFrame && (mapInWidget || phoneUi));
  let miniLockActive = false;
  let savedMapViewMode: '2d' | '3d' = '2d';
  let savedMode2d: 'free' | 'follow' | 'heading-follow' | 'fleet' = 'free';
  $effect(() => {
    const lock = miniMapLocked;
    untrack(() => {
      if (lock && !miniLockActive) {
        miniLockActive = true;
        cutMapSwitch();
        savedMapViewMode = mapViewMode;
        savedMode2d = map2dViewMode;
        mapViewMode = '2d';
        map2dViewMode = $settings.miniMapHeadingUp ? 'heading-follow' : 'follow';
      } else if (!lock && miniLockActive) {
        miniLockActive = false;
        cutMapSwitch();
        mapViewMode = savedMapViewMode;
        map2dViewMode = savedMode2d;
      }
    });
  });
  // The mini map's tap toggle arrives through the binding: remember heading-up vs north-up.
  $effect(() => {
    const m = map2dViewMode;
    untrack(() => {
      if (miniLockActive && m !== 'free') settings.patch({ miniMapHeadingUp: m === 'heading-follow' });
    });
  });

  // Per-container px-per-unit: LARGE_BASE_VMIN units == cross-axis px minus the zone padding (6px each side),
  // so the bottom and side docks scale independently.
  const DOCK_PAD = 6;
  // On phone the dock is two rows tall, so a tile is sized to ONE row (dock height / rows). Desktop
  // and tablet keep the full-height single-row tile.
  const bottomPxPerUnit = $derived((bottomDockH / bottomRows - 2 * DOCK_PAD) / LARGE_BASE_VMIN);
  const sidePxPerUnit   = $derived((sideDockW  - 2 * DOCK_PAD) / LARGE_BASE_VMIN);

  // Available units (px / pxPerUnit) after the zone padding and the video window, multiplied by the row
  // count so the one-line sizing budgets for two rows on the phone; flex-wrap then splits them.
  const bottomAvailUnits = $derived(Math.max(0, ((bottomDockW - 2 * DOCK_PAD - videoReserveDock) / bottomPxPerUnit) * bottomRows));
  const rightAvailUnits  = $derived(Math.max(0, (sideDockH - 2 * DOCK_PAD) / sidePxPerUnit));

  let appVersion = $state("...");
  // iOS has no serial/BLE, so the iPad build defaults to Wi-Fi MAVLink (UDP 14550, the MAVLink
  // convention). Desktop keeps its serial/MSP defaults.
  const INITIAL_TRANSPORT: TransportType = isMobile ? 'udp' : 'serial';
  let selectedTransport = $state<TransportType>(INITIAL_TRANSPORT);
  let selectedProtocol = $state<ProtocolType>(isMobile ? 'mavlink' : 'msp');
  let selectedPort = $state("");
  let selectedBaud = $state(115200);
  let tcpHost = $state("");
  /** Port a fresh profile starts on: the MAVLink GCS convention on mobile (Wi-Fi links only),
   *  INAV SITL's MSP port on the desktop. */
  const INITIAL_NET_PORT = isMobile ? 14550 : 5761;
  let tcpPort = $state(INITIAL_NET_PORT);
  /** Is the port still one Kite filled in (so the protocol / transport selectors may move it), or one
   *  the pilot typed? Owned here rather than in ConnectionControls so the toolbar and the phone
   *  popout cannot end up with two different answers. Set from the restored connection below. */
  let portIsAuto = $state(true);
  let selectedBleDevice = $state("");
  let bleDeviceList = $state<BleDeviceInfo[]>([]);
  let isBleScanning = $state(false);
  let isConnecting = $state(false);
  let errorMsg = $state("");
  let navPanelOpen = $state(false);
  let activeTab = $state("uav-info");
  // A library page's flight list keeps its fold state only within one panel.
  $effect(() => {
    void activeTab;
    forgetLinkedFlightsView();
  });
  /** The active panel is slid out of view (state intact) — re-click of its rail button. */
  let panelHidden = $state(false);
  // Telemetry Relay dropdown (under the connection bar).
  let relayPanelOpen = $state(false);

  let terrainOpen = $state(false);
  let terrainCompact = $state(false);
  terrainAnalysis.subscribe((s) => { terrainOpen = s.open; terrainCompact = s.compact; });

  // Debug Monitor + dev UI: DEV builds, or a release started with `--debug` (backend `is_debug_mode`).
  // The runtime flag keeps the DebugPanel chunk in the release bundle; it loads lazily only in debug mode.
  let debugMode = $state(false);
  const DEV_MODE = $derived(import.meta.env.DEV || debugMode);
  let debugOpen = $state(false);
  let DebugPanelCmp: any = $state(null);
  $effect(() => {
    if (DEV_MODE && !DebugPanelCmp) {
      void import('$lib/components/DebugPanel.svelte').then(m => { DebugPanelCmp = m.default; });
    }
  });

  let liveTelem = $state(get(telemetry));
  let prevArmed = false;
  // Seed `prevArmed` from the FIRST valid telemetry frame of each connection so a reconnect mid-flight
  // (already armed) is NOT seen as a disarmed→armed edge — the home/launch marker must stay put on
  // reconnect and only move on a genuine arm transition observed live. Reset on each fresh connect.
  let armEdgeInit = false;
  // Live flight-stats accumulator (armed period) — drives the End-Flight summary when there is
  // no DB recording (the recorded case reads the finalized stats from the flight row instead).
  let armStartMs = 0;
  let accMaxAlt = 0, accMaxSpeed = 0, accMaxDist = 0, accMah = 0, accTotalDist = 0;
  let accStartLat: number | null = null, accStartLon: number | null = null;
  let accLastLat: number | null = null, accLastLon: number | null = null;

  // Multi-vehicle: arm-edge detector and flight stats belong to ONE vehicle; park/restore them on a switch,
  // so switching to an armed aircraft is no arm edge (track clear, Home move) and the reverse no disarm.
  interface FlightStatsSlot {
    prevArmed: boolean; armEdgeInit: boolean; armStartMs: number;
    accMaxAlt: number; accMaxSpeed: number; accMaxDist: number; accMah: number; accTotalDist: number;
    accStartLat: number | null; accStartLon: number | null; accLastLat: number | null; accLastLon: number | null;
  }
  const flightStatsSlots = new globalThis.Map<string, FlightStatsSlot>(); // `Map` here is the map component
  let flightStatsOwner: string | null = null;
  activeVehicleId.subscribe((id) => {
    if (id === flightStatsOwner) return;
    const previous = flightStatsOwner;
    if (previous) {
      flightStatsSlots.set(previous, {
        prevArmed, armEdgeInit, armStartMs, accMaxAlt, accMaxSpeed, accMaxDist, accMah, accTotalDist,
        accStartLat, accStartLon, accLastLat, accLastLon,
      });
    }
    flightStatsOwner = id;
    const slot = id ? flightStatsSlots.get(id) : undefined;
    if (slot) {
      ({ prevArmed, armEdgeInit, armStartMs, accMaxAlt, accMaxSpeed, accMaxDist, accMah, accTotalDist,
         accStartLat, accStartLon, accLastLat, accLastLon } = slot);
      return;
    }
    // Unknown vehicle (or none): re-baseline the edge detector on the first status-carrying frame
    // (no false edge either way).
    armEdgeInit = false; prevArmed = false;
    // The flight stats reset only on a switch between two vehicles. Disconnect (→ null) and reconnect
    // (null → a new key for the same aircraft) keep them, so a flight that lost its link mid-air still
    // gets its full summary at the disarm after the reconnect.
    if (previous !== null && id !== null) {
      armStartMs = 0;
      accMaxAlt = 0; accMaxSpeed = 0; accMaxDist = 0; accMah = 0; accTotalDist = 0;
      accStartLat = null; accStartLon = null; accLastLat = null; accLastLon = null;
    }
  });

  // Multi-vehicle: End-Flight dialog, recovery prompt and captured mission belong to the vehicle whose
  // recording-ended/-interrupted (or disarm) opened them; other vehicles' lifecycle events must not touch
  // them. An owner that is gone (a reconnect means a new key) hands over to the active vehicle.
  let recordingOwner: string | null = null;
  function isRecordingOwner(vehicleId: string | null | undefined): boolean {
    if (vehicleId == null) return true; // payload without a vehicle (not per-vehicle)
    if (vehicleId === recordingOwner) return true;
    const ownerGone = recordingOwner === null || !get(vehicles).has(recordingOwner);
    // An unknown vehicle belongs to the link being connected: its recorder can report before the vehicle is
    // announced (MSP-tunnel probe). Secondaries are announced before their frames, so none is adopted here.
    return ownerGone && (vehicleId === get(activeVehicleId) || !get(vehicles).has(vehicleId));
  }
  // A resumed flight's earlier track, held until the armed frame that resumed it is through: track
  // and 2D trail are cleared on that frame, in this same store update.
  let pendingTrackRestore: { vid: string | null; points: LiveTrackPoint[] } | null = null;
  function applyTrackRestore(): void {
    if (!pendingTrackRestore || !armEdgeInit || !prevArmed) return;
    // The arm state read here is the active vehicle's; another vehicle's restore waits.
    if (pendingTrackRestore.vid !== null && pendingTrackRestore.vid !== flightStatsOwner) return;
    const points = pendingTrackRestore.points;
    pendingTrackRestore = null;
    setTimeout(() => {
      const merged = restoreLivePoints(points);
      mapRef?.restoreTrail?.(merged.map((p) => ({ lat: p.lat, lon: p.lon, mode: p.mode_primary })));
    }, 0);
  }
  telemetry.subscribe((t) => {
    liveTelem = t;
    const armed = isArmed(t.armingFlags, t.lastUpdate);
    // Baseline on the first frame that CARRIES the armed state (statusSeen), not any first frame: 5–10 Hz
    // attitude/GPS beat the 1 Hz status after a reconnect and would fake an arm edge (moving Home).
    if (!armEdgeInit && t.statusSeen) { armEdgeInit = true; prevArmed = armed; }
    if (armed && !prevArmed) {
      clearLiveTrack();
      armStartMs = t.lastUpdate || Date.now();
      accMaxAlt = 0; accMaxSpeed = 0; accMaxDist = 0; accMah = 0; accTotalDist = 0;
      accStartLat = null; accStartLon = null; accLastLat = null; accLastLon = null;
      // Re-arming dismisses a lingering End-Flight dialog — of this vehicle, not another one's.
      if (isRecordingOwner(flightStatsOwner)) endFlightDialog?.close();
      // warm the Copernicus tile for the current area so it's ready
      if (isValidGpsCoordinate(t.lat, t.lon)) {
        void invoke('terrain_elevation', { lat: t.lat, lon: t.lon }).catch(() => {});
      }
    }
    if (armed) {
      if (t.altitude > accMaxAlt) accMaxAlt = t.altitude;
      if (t.groundSpeed > accMaxSpeed) accMaxSpeed = t.groundSpeed;
      if (t.mAhDrawn > accMah) accMah = t.mAhDrawn;
      if (isValidGpsCoordinate(t.lat, t.lon)) {
        if (accStartLat == null) { accStartLat = t.lat; accStartLon = t.lon; }
        else {
          const d = haversineDistance(accStartLat, accStartLon as number, t.lat, t.lon);
          if (d > accMaxDist) accMaxDist = d;
        }
        // Total flown distance: sum of segments between consecutive fixes (matches the recorder).
        if (accLastLat != null) accTotalDist += haversineDistance(accLastLat, accLastLon as number, t.lat, t.lon);
        accLastLat = t.lat; accLastLon = t.lon;
      }
    }
    // Require a known flight mode before recording a track point: a GPS frame can arrive before the
    // first post-handshake HEARTBEAT, and appending then bakes a grey "unknown-mode" leading segment
    // into the (immutable) live track — visible as a grey start of the 3D trail until the next mode.
    // A relative-only link waits for its ground anchor: a point stored before it would sit at the raw height.
    if (armed && isValidGpsCoordinate(t.lat, t.lon) && t.flightMode.primary && !groundAnchorPending()) {
      appendLivePoint(t.lat, t.lon, liveTrueMsl(t) ?? t.altMsl, t.flightMode.primary, t.lastUpdate || Date.now());
    }
    // Home on arm: the FC sets home where it arms. The planned start point is left as it is.
    if (armed && !prevArmed && t.fixType >= 2 && isValidGpsCoordinate(t.lat, t.lon) && get(connection).status === 'connected') {
      // altMsl, not the relative t.altitude: Home consumers (HOME_POSITION / MSP_WP0, Map3D's "H") treat alt as AMSL.
      homePosition.set({ lat: t.lat, lon: t.lon, alt: t.altMsl, set: true, source: 'fc' });
    }
    if (!armed && prevArmed) {
      void handleDisarm(t.lastUpdate || Date.now());
      // A real disarm (not a telemetry reset) ends the flight: a later connect to an already-armed
      // aircraft must not reuse this start.
      if (t.statusSeen) armStartMs = 0;
    }
    prevArmed = armed;
    if (armed && t.statusSeen) refreshInavHome();
    applyTrackRestore();
  });

  // INAV pushes no home: an arm edge Kite never saw (reload, connect while armed) or a reset in flight would
  // leave it stale. Armed on an MSP link, MSP_WP 0 is read every 3 s without an FC home, every 10 s with one.
  const INAV_HOME_MISSING_MS = 3000;
  const INAV_HOME_REFRESH_MS = 10000;
  let inavHomeBusy = false;
  let inavHomeLastMs = 0;
  function refreshInavHome(): void {
    if (inavHomeBusy || !linkHasMsp(get(connection))) return;
    const known = get(homePosition);
    const every = known.set && known.source === 'fc' ? INAV_HOME_REFRESH_MS : INAV_HOME_MISSING_MS;
    if (inavHomeLastMs && performance.now() - inavHomeLastMs < every) return;
    inavHomeBusy = true;
    const vid = get(activeVehicleId);
    void invoke<{ lat: number; lon: number; alt: number } | null>('inav_home_query')
      .then((home) => {
        if (!home) return;
        if (vid) setVehicleHome(vid, home.lat, home.lon, home.alt);
        if (get(activeVehicleId) !== vid || !linkHasMsp(get(connection))) return;
        const h = get(homePosition);
        // Same dead band as the `home-position` listener: a store write rebuilds the mission overlays.
        const unchanged = h.set && h.source === 'fc'
          && Math.abs(h.lat - home.lat) < 5e-6 && Math.abs(h.lon - home.lon) < 5e-6 && Math.abs(h.alt - home.alt) < 1;
        if (unchanged) return;
        // INAV moves its home onto a safehome for an RTH; the mission's start reference follows this store.
        const cat = modeCategory(get(telemetry).flightMode.primary);
        if (h.set && h.source === 'fc' && (cat === 'rth' || cat === 'failsafe')) return;
        homePosition.set({ lat: home.lat, lon: home.lon, alt: home.alt, set: true, source: 'fc' });
      })
      .catch(() => {})
      .finally(() => { inavHomeBusy = false; inavHomeLastMs = performance.now(); });
  }

  // On disarm: show the End-Flight summary. When DB recording is on, the
  // flight-recording-ended listener shows the full (editable) dialog instead.
  async function handleDisarm(disarmMs: number): Promise<void> {
    const durationSec = armStartMs ? Math.round((disarmMs - armStartMs) / 1000) : 0;
    if (durationSec < 5) return; // ignore trivial bench arm/disarm
    if (flightLoggingEnabled && flightRecordingEnabled) return; // recorded → handled on -ended
    recordingOwner = flightStatsOwner;
    try {
      await endFlightDialog.show({
        stats: {
          durationSec,
          maxAltM: accMaxAlt || null,
          maxSpeedMs: accMaxSpeed || null,
          maxDistM: accMaxDist || null,
          totalDistM: accTotalDist || null,
          batteryUsedMah: accMah || null,
        },
        recorded: false,
      });
    } catch (e) {
      console.warn('[end-flight] summary dialog failed', e);
    }
  }

  // Switch default baud rate when protocol changes
  // Track previous protocol to detect actual user-initiated changes
  // svelte-ignore state_referenced_locally
  let prevProtocol = $state(selectedProtocol);
  $effect(() => {
    if (selectedProtocol !== prevProtocol) {
      prevProtocol = selectedProtocol;
      if (onInternalUart) return;
      if (selectedProtocol === 'mavlink') {
        selectedBaud = 57600;
      } else {
        selectedBaud = 115200;
      }
    }
  });
  // The internal UART runs at its radio module's baud (AX12 ELRS: 460800): set once when the
  // selection moves onto it; the protocol default never overrides it.
  const INTERNAL_UART_BAUD = 460800;
  let onInternalUart = false;
  $effect(() => {
    const internal = ports.some((p) => p.path === selectedPort && p.port_type === 'internal-uart');
    if (internal && !onInternalUart) selectedBaud = INTERNAL_UART_BAUD;
    onInternalUart = internal;
  });
  bleDevices.subscribe((d) => {
    bleDeviceList = d;
    // Auto-select the first discovered device while scanning (no manual pick yet).
    if (d.length > 0 && !selectedBleDevice) selectedBleDevice = d[0].id;
  });

  // Settings state for the settings panel
  let attitudeRateHz = $state(5);
  let positionRateHz = $state(2);
  let airspeedEnabled = $state(false);
  let windEnabled = $state(false);
  let mavlinkTelemetryLevel = $state<MavlinkTelemetryLevel>('standard');
  let flightLoggingEnabled = $state(false);
  let flightRecordingEnabled = $state(false);
  let flightLogDbPath = $state("");
  // Open a log WITHOUT importing it (Dev-Docs active/OPEN_LOG_WITHOUT_IMPORT.md): parsed into a scratch DB
  // that every logbook/replay READ uses while open; each scratch flight keeps its source file (+ log index)
  // so it can be imported for real on its own.
  type OpenedFlight = { id: number; sourcePath: string; logIndex?: number };
  let openedLogs = $state<{ dir: string; flights: OpenedFlight[] } | null>(null);
  const activeDbPath = $derived(openedLogs?.dir ?? flightLogDbPath);
  const openedFileNames = $derived(
    openedLogs ? [...new Set(openedLogs.flights.map((f) => baseName(f.sourcePath)))] : [],
  );
  let flightLogRawPath = $state("");
  let flightLogRawEnabled = $state(false);
  let flightLogRawAlways = $state(false);
  let defaultFlightLogPath = $state("");
  let defaultRawLogPath = $state("");
  let mapProvider = $state("osm");
  let mapCacheMaxMB = $state(200);
  let cesiumIonToken = $state("");
  let altitudeCurtain3D = $state(false);
  let realLighting3D = $state(false);
  let buildings3D = $state(false);
  let logReplayTime = $state(false);
  let nightMode2D = $state<'off' | 'auto' | 'on'>('off');
  let gcsMode = $state<GcsMode>('manual');
  let radarSettings = $state<RadarSettings>({ ...DEFAULT_RADAR });
  let airspaceSettings = $state<AirspaceSettings>({ ...DEFAULT_AIRSPACE });
  let defaultWpAltitudeM = $state(50);
  let defaultPhTimeSec = $state(30);
  let warnAltitudeM = $state(120);
  let systemMessages = $state<SystemMessagesLevel>('warning');
  let logLevel = $state<LogLevel>('warning');
  let interfaceSettings = $state<InterfaceSettings>({
    speedUnit: 'kmh',
    altitudeUnit: 'm',
    distanceUnit: 'metric',
    verticalSpeedUnit: 'ms',
    temperatureUnit: 'c',
  });
  let trackColorMode = $state<TrackColorMode>('flightmode');
  let modelOverride = $state<UavModelOverride>('auto'); // 3D UAV-model override (Replay control)

  // Logbook state
  let logbookLoading = $state(false);
  let blackboxImporting = $state(false);
  let blackboxImportProgress = $state<BlackboxImportProgress | null>(null);
  // "Compact Database" running: shows the blocking CompactDbModal and keeps a second click from
  // starting another run (the backend refuses one per file as well).
  let dbCompacting = $state(false);
  let flightSummaries = $state<FlightSummary[]>([]);
  let selectedFlight: Flight | null = $state(null);
  let selectedFlightTrack = $state<TelemetryRecord[]>([]);
  let selectedFlightAltRelative = $state(false);
  let selectedFlightTrackCount = $state(0);
  let selectedFlightId: number | null = $state(null);
  let selectedFlightNotes = $state("");

  let weatherTempC = $state("");
  let weatherWindMs = $state("");
  let weatherWindDir = $state("");
  let weatherDesc = $state("");
  let weatherEditing = $state(false);
  let playbackActive = $state(false);
  let playbackPlaying = $state(false);
  let playbackIndex = $state(0);
  let playbackSpeed = $state(1);
  const playbackCtrl = new PlaybackController();
  let logbookMinimized = $state(false);

  // Replay source: 'live' or 'blackbox' — for linked flights, switches which track is shown
  let replaySource = $state<'live' | 'blackbox'>('live');
  // Track for the linked partner (loaded on demand)
  let linkedPartnerTrack = $state<TelemetryRecord[]>([]);

  // ── Hi-res replay (Dev-Docs active/HIRES_REPLAY.md) ──────────────────────────────────────
  // Full-rate re-parse of the archived log into a disposable cache DB. The 10 Hz track stays the
  // master timeline (scrubber/map/index); hi-res only overrides the sampled instrument values.
  let hiresAvailable = $state(false); // archived blob exists + format parseable
  let hiresActive = $state(false);
  let hiresParsing = $state(false);
  let hiresProgress = $state<BlackboxImportProgress | null>(null);
  let hiresCachePath = $state<string | null>(null);
  let hiresEstimateBytes = $state<number | null>(null);
  let hiresSamplePoint = $state<TelemetryRecord | null>(null);
  let hiresVirtualMs = $state<number | null>(null); // continuous playback clock (onTime callback)
  let hiresOwnerFlightId: number | null = null; // whose cache file exists (for the drop on switch)
  let hiresOwnerDbPath = ''; // …and in which DB dir (main, or an opened file's scratch dir)

  // Shared in-app dialog (replaces all native confirm/alert calls)
  let confirmDialog: ReturnType<typeof ConfirmDialog>;
  let endFlightDialog: ReturnType<typeof EndFlightDialog>;
  let recoveryPrompt: ReturnType<typeof RecoveryPrompt>;
  let disconnectArmedDialog: ReturnType<typeof DisconnectArmedDialog>;
  // True after "Continue on Reconnect" until the next connection resolves the recovered session.
  let awaitingResumeReconnect = $state(false);
  // Per vehicle: bumped whenever its pending backend session may change hands (arm, resume, new prompt,
  // grace auto-commit), so a Save retry never commits a newer flight. No vehicle → bump all.
  // (A plain record: `Map` is the map component in this file.)
  const pendingEpochs: Record<string, number> = {};
  let pendingEpochAll = 0;
  let pendingEpochTotal = 0;
  function bumpPendingEpoch(vehicleId: string | null | undefined): void {
    pendingEpochTotal++;
    if (vehicleId == null) pendingEpochAll++;
    else pendingEpochs[vehicleId] = (pendingEpochs[vehicleId] ?? 0) + 1;
  }
  /** A dialog without a vehicle (the only pending session) watches every vehicle's events. */
  function pendingEpochOf(vehicleId: string | null): string {
    return vehicleId == null ? `*${pendingEpochTotal}` : `${pendingEpochAll}:${pendingEpochs[vehicleId] ?? 0}`;
  }

  async function showDialog(opts: DialogOptions): Promise<string | null> {
    return confirmDialog.show(opts);
  }

  async function showInfo(title: string, message: string): Promise<void> {
    await confirmDialog.show({ title, message });
  }

  // Widget panel state
  const defaultPanels: PanelConfig = {
    bottom: ['battery', 'speed', 'ahi', 'altitude', 'compass'],
    right: ['home', 'rcLink', 'gps'],
  };
  let panels = $state<PanelConfig>(defaultPanels);
  let widgetEditMode = $state(false);
  // Raw telemetry popup (toolbar button next to Relay; connected only).
  let rawTelemetryOpen = $state(false);

  // Unobstructed fullscreen: the map-swap video box retreats from the nav-rail column and from OCCUPIED
  // (visible + non-empty) widget panels by each panel's own extent (WIDGET_OVERHAUL.md D7), capped at the
  // zone. Logical px. Not on the phone: the video runs under the widget column there.
  const ufActive = $derived($videoState.unobstructedFullscreen && mapInFrame && !phoneUi);
  const ufRight = $derived(
    ufActive && $layout.sideDock.visible && panels.right.length > 0
      ? Math.min(sideDockW, sidePanelCrossPx + 2 * DOCK_PAD)
      : 0
  );
  const ufBottomExtra = $derived(
    ufActive && $layout.bottomDock.visible && panels.bottom.length > 0
      ? Math.min(bottomDockH, bottomPanelCrossPx + 2 * DOCK_PAD)
      : 0
  );
  // The wrapper stays full-size (the blurred backdrop map fills the zone); the reserves only shrink the area
  // the box is fitted into, cut to the stream aspect and centred — no letterbox. Null until measured or
  // when off; CSS then fills the wrapper.
  let ufWrapW = $state(0);
  let ufWrapH = $state(0);
  const ufBox = $derived.by(() => {
    if (!ufActive) return null;
    const availW = ufWrapW - 62 - ufRight;
    const availH = ufWrapH - ufBottomExtra;
    if (availW <= 0 || availH <= 0) return null;
    const aspect = $videoState.aspect || 16 / 9;
    const w = Math.min(availW, availH * aspect);
    return {
      left: Math.round(62 + (availW - w) / 2),
      top: Math.round((availH - w / aspect) / 2),
      w: Math.round(w),
      h: Math.round(w / aspect),
    };
  });

  let cacheStats = $state<TileCacheStats>({ usedBytes: 0, maxBytes: 0, tileCount: 0 });
  tileCacheStats.subscribe((s) => { cacheStats = s; });

  const baudRates = [115200, 57600, 38400, 19200, 9600, 230400, 460800, 921600];

  // NavRail icons: flat inline SVG in `currentColor`, so they follow the rail's state colours.
  const ICON_UAV_INFO = '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><rect x="6.5" y="6.5" width="11" height="11" rx="1.5"/><rect x="9.7" y="9.7" width="4.6" height="4.6" rx="0.6"/><path d="M9 6.5V3.8M12 6.5V3.8M15 6.5V3.8M9 17.5v2.7M12 17.5v2.7M15 17.5v2.7M6.5 9H3.8M6.5 12H3.8M6.5 15H3.8M17.5 9h2.7M17.5 12h2.7M17.5 15h2.7"/></svg>';

  // 6-tooth gear (Settings), punched centre hole (evenodd).
  const ICON_SETTINGS = '<svg viewBox="0 0 24 24" fill="currentColor"><path fill-rule="evenodd" clip-rule="evenodd" d="M19.52 9.26 22.31 10 22.31 14 19.52 14.74 18.13 17.14 18.89 19.92 15.42 21.93 13.39 19.88 10.61 19.88 8.58 21.93 5.11 19.92 5.87 17.14 4.48 14.74 1.69 14 1.69 10 4.48 9.26 5.87 6.86 5.11 4.08 8.58 2.07 10.61 4.12 13.39 4.12 15.42 2.07 18.89 4.08 18.13 6.86ZM12 8.5A3.5 3.5 0 1 0 12 15.5 3.5 3.5 0 0 0 12 8.5Z"/></svg>';
  // Solid spiral notebook (Logbook): filled cover with knocked-out (transparent) 2px text
  // lines + spiral binding holes on the left (mask = white keeps, black cuts out).
  const ICON_LOGBOOK = '<svg viewBox="0 0 24 24"><defs><mask id="kg-nb"><rect x="4" y="3" width="16" height="18" rx="2" fill="#fff"/><circle cx="7" cy="6.5" r="1"/><circle cx="7" cy="9.7" r="1"/><circle cx="7" cy="12.9" r="1"/><circle cx="7" cy="16.1" r="1"/><rect x="9.8" y="6.5" width="7" height="2" rx="1"/><rect x="9.8" y="11" width="7" height="2" rx="1"/><rect x="9.8" y="15.5" width="5" height="2" rx="1"/></mask></defs><rect x="4" y="3" width="16" height="18" rx="2" fill="currentColor" mask="url(#kg-nb)"/></svg>';
  // Classic filled map marker with a punched-out (transparent) centre dot (Mission).
  const ICON_MISSION = '<svg viewBox="0 0 24 24" fill="currentColor"><path fill-rule="evenodd" clip-rule="evenodd" d="M12 2.5C8.4 2.5 5.5 5.4 5.5 9c0 4.8 6.5 12.5 6.5 12.5S18.5 13.8 18.5 9c0-3.6-2.9-6.5-6.5-6.5Zm0 4.1A2.4 2.4 0 1 0 12 11.4 2.4 2.4 0 0 0 12 6.6Z"/></svg>';
  // Two solid peaks, slightly raised (Terrain).
  const ICON_TERRAIN = '<svg viewBox="0 0 24 24" fill="currentColor"><path d="M1.5 20 8.5 5 13 14 16.5 8.5 22.5 20Z"/></svg>';
  // Fleet (multi-vehicle list + group commands): three craft arrows inside a corner frame.
  const ICON_FLEET = '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><path d="M3 8V4h4M17 4h4v4M21 16v4h-4M7 20H3v-4"/><polygon points="12,7 9.6,13 12,11.8 14.4,13" fill="currentColor" stroke="none"/><polygon points="7.5,12 5.1,18 7.5,16.8 9.9,18" fill="currentColor" stroke="none"/><polygon points="16.5,12 14.1,18 16.5,16.8 18.9,18" fill="currentColor" stroke="none"/></svg>';
  // Solid flat movie camera (Video): two reels + body + lens funnel.
  const ICON_VIDEO = '<svg viewBox="0 0 24 24" fill="currentColor"><circle cx="7" cy="7" r="2.9"/><circle cx="12.6" cy="7" r="2.9"/><rect x="2.5" y="9.5" width="13" height="9" rx="1.6"/><path d="M15.5 12 21.5 9.5V18.5L15.5 16Z"/></svg>';
  // Radar scope: range rings + sweep line + contact blip (Radar / foreign-vehicle tracking).
  const ICON_RADAR = '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="9"/><circle cx="12" cy="12" r="4.3"/><path d="M12 12 18.7 6.4"/><circle cx="17.6" cy="9.4" r="1.15" fill="currentColor" stroke="none"/><circle cx="7.6" cy="15.4" r="0.85" fill="currentColor" stroke="none"/><circle cx="9.4" cy="6.8" r="0.85" fill="currentColor" stroke="none"/></svg>';

  // Stacked layers (Airspace Manager / aeronautical data).
  const ICON_AIRSPACE = '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linejoin="round"><path d="M12 3 21 7.5 12 12 3 7.5Z"/><path d="M3 12 12 16.5 21 12"/><path d="M3 16.5 12 21 21 16.5"/></svg>';

  // Joystick/gamepad (Vehicle Control) — two sticks in a rounded gamepad body.
  const ICON_CONTROL = '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><rect x="2.5" y="7.5" width="19" height="11" rx="4.5"/><circle cx="8" cy="13" r="2.1"/><circle cx="16" cy="13" r="2.1"/><path d="M8 10.9v-1M16 15.1v1"/></svg>';

  const ICON_FC_CONFIG = '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-linecap="round"><g transform="rotate(-45 12 12)"><path d="M7.6 12H16.7" stroke-width="2.6"/><path d="M3.01 10.33A2.6 2.6 0 1 1 3.01 13.67M20.76 10.52A2.3 2.3 0 1 0 20.76 13.48" stroke-width="2.2"/></g></svg>';

  // RC control (INAV RC over MSP) — two stacked sticks + a signal arc; opt-in via settings.
  const ICON_RC = '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><rect x="3.5" y="3" width="17" height="18" rx="2.5"/><circle cx="8" cy="9" r="2.1"/><circle cx="16" cy="9" r="2.1"/><path d="M6.5 15.5h11"/><path d="M6.5 18h6"/></svg>';

  // The vehicle-control panel is MAVLink-only (ArduPilot/PX4) and only meaningful while connected —
  // not on an INAV MSP-over-MAVLink link (that FC gets the INAV/MSP surface instead).
  const isMavlinkConnected = $derived($isArduPilotLink);

  // Passive telemetry (listen-only) has no uplink — there's no way to send RC channels — so the RC tab
  // is hidden while connected that way. Available = master switch on AND not telemetry-connected.
  const isTelemetryConnected = $derived(
    $connection.status === 'connected' && $connection.protocolType === 'telemetry'
  );
  // Also hidden on an MSP-over-MAVLink link: the MSP RC stream doesn't run through the tunnel and the
  // ArduPilot override adapter must not drive INAV (Dev-Docs active/MSP_OVER_MAVLINK.md, Stage 3).
  // Never on a phone or tablet, whatever the stored switch says — see `hasRcControl`.
  const rcTabAvailable = $derived(
    hasRcControl && $settings.rcControl.enabled && !isTelemetryConnected && !($connection.status === 'connected' && $connection.mspTunnel)
  );
  // Mobile touch sticks (VirtualSticks) sit behind the SAME master switch as the joystick path — RC is
  // safety-relevant — and additionally need a control-capable link (MSP or MAVLink, not passive).
  const mobileRcAvailable = $derived(
    isMobile && rcTabAvailable && $connection.status === 'connected'
  );

  // If the RC tab is open when it becomes unavailable (e.g. a telemetry connection comes up), fall back
  // to the UAV-info tab so the now-hidden panel isn't left rendered.
  $effect(() => {
    if (!rcTabAvailable && !mobileRcAvailable && activeTab === 'rc-control') activeTab = 'uav-info';
  });

  const allTabs = [
    { id: "uav-info", label: () => $t('nav.uavInfo'), icon: ICON_UAV_INFO },
    { id: "mission", label: () => $t('nav.mission'), icon: ICON_MISSION },
    { id: "control", label: () => $t('nav.control'), icon: ICON_CONTROL },
    { id: "fleet", label: () => $t('nav.fleet'), icon: ICON_FLEET },
    { id: "rc-control", label: () => $t('nav.rc'), icon: ICON_RC },
    { id: "terrain", label: () => $t('nav.terrain'), icon: ICON_TERRAIN },
    { id: "logbook", label: () => $t('nav.logbook'), icon: ICON_LOGBOOK },
    { id: "radar", label: () => $t('nav.radar'), icon: ICON_RADAR },
    { id: "airspace", label: () => $t('nav.airspace'), icon: ICON_AIRSPACE },
    { id: "video", label: () => $t('nav.video'), icon: ICON_VIDEO },
    { id: "fc-config", label: () => $t('nav.fcConfig'), icon: ICON_FC_CONFIG },
    { id: "settings", label: () => $t('nav.settings'), icon: ICON_SETTINGS },
  ];
  // Airspace tab shows when its master switch is on, OR when a geozone-capable INAV FC is connected (so
  // the panel can host the geozone editor even with the OpenAIP overlay disabled). (Ardu/PX4 geofence later.)
  const geozonesAvailable = $derived($geozoneWorking?.has_geozones ?? false);
  const fenceAvailable = $derived($fenceWorking?.has_fence ?? false);
  const rallyAvailable = $derived($rallyWorking?.has_rally ?? false);
  // Fleet tab only with MORE THAN ONE vehicle connected; protocol-agnostic, behind the fleet feature gate.
  const fleetTabAvailable = $derived($fleetEnabled && $vehicles.size >= 2);
  // With the gate off, a Fleet tab restored from the last session (or open when it was switched off) must
  // not stay rendered — the same fallback as the RC tab above.
  $effect(() => {
    if (!$fleetEnabled && activeTab === 'fleet') activeTab = 'uav-info';
  });
  // FC Config: a link with a parameter path (INAV over MSP, ArduPilot, PX4).
  const fcConfigTabAvailable = $derived($settings.fcConfigEnabled && $fcConfigSystem !== null);
  $effect(() => {
    const available = fcConfigTabAvailable;
    void activeTab;
    untrack(() => { if (!available && activeTab === 'fc-config') activeTab = 'uav-info'; });
  });
  const tabs = $derived(
    allTabs.filter(t =>
      (t.id !== 'logbook' || flightLoggingEnabled) &&
      (t.id !== 'control' || isMavlinkConnected) && // control tab only when connected via MAVLink
      (t.id !== 'fleet' || fleetTabAvailable) &&
      (t.id !== 'fc-config' || fcConfigTabAvailable) &&
      (t.id !== 'rc-control' || (rcTabAvailable && !isMobile) || mobileRcAvailable) && // RC tab: desktop needs the master switch + a joystick; mobile uses on-screen sticks when a FC is connected
      (t.id !== 'radar' || radarSettings.enabled) && // radar tab only when the master switch is on
      (t.id !== 'airspace' || airspaceSettings.enabled || geozonesAvailable || fenceAvailable || rallyAvailable) // airspace: master switch, or geozone (INAV) / fence+rally (MAVLink) capable FC
    )
  );

  // Permanent DEV-only reference panel (empty framework playground) at the end of the rail —
  // a "DEV" text button instead of an icon; only present in dev builds.
  const devTab = { id: "dev-playground", label: () => "DEV Playground", icon: '<span style="font-size:11px;font-weight:700;letter-spacing:0.5px">DEV</span>' };
  const railTabs = $derived([
    ...tabs,
    ...(DEV_MODE ? [{ id: "__sep__", label: () => "", icon: "" }, devTab] : []),
  ]);

  // Highlight the terrain rail button while its overlay is open
  const railActiveTab = $derived(terrainOpen ? 'terrain' : activeTab);

  let ports: PortInfo[] = $state([]);
  let connStatus: string = $state("disconnected");
  let fcInfo = $state<FcInfo | null>(null);

  connection.subscribe((c) => {
    const wasConnected = connStatus === 'connected';
    connStatus = c.status;
    fcInfo = c.fcInfo;
    // Fresh connection → re-baseline the arm-edge detector (see armEdgeInit).
    if (!wasConnected && c.status === 'connected') armEdgeInit = false;
    // Auto-refresh the logbook on disconnect (picks up a just-recorded live flight). Disarm is covered by
    // the flight-recording-ended listener.
    if (wasConnected && c.status !== 'connected') {
      pendingTrackRestore = null;
      void loadLogbook();
      // Lost the FC: its home goes, the planned start point is the reference again.
      const h = get(homePosition);
      if (h.set && h.source === 'fc') clearHome();
    }
  });
  availablePorts.subscribe((p) => {
    ports = p;
  });

  // One geolocation check at app start (refreshes the persisted user location for Night-Mode auto).
  ensureUserLocation();

  /** Protocol the connection bar starts on: "Last used" (Settings → Interface → UI) restores the stored
   *  protocol, a fixed value wins on every launch. Any supported stored protocol (incl. `telemetry`) is
   *  honoured, MSP otherwise. */
  function resolveStartupProtocol(s: AppSettings): ProtocolType {
    const wanted = s.defaultProtocol === 'last' ? s.lastProtocol : s.defaultProtocol;
    return wanted === 'mavlink' || wanted === 'telemetry' ? wanted : 'msp';
  }

  // Restore persisted settings
  const saved = get(settings);
  selectedPort = saved.lastPort;
  selectedBaud = saved.lastBaud;
  // A restored internal UART keeps its saved baud instead of being reset to the module default.
  onInternalUart = deviceProfile !== null && saved.lastPort.startsWith('/dev/tty');
  const startupProtocol = resolveStartupProtocol(saved);
  selectedProtocol = startupProtocol;
  // Restore the full last-used connection path so nothing has to be re-entered. A serial value is only
  // honoured where serial ports exist (iOS has none — a value synced over from a desktop is ignored);
  // TCP/UDP/BLE are valid everywhere.
  const startupTransport = saved.lastTransport === 'tcp' || saved.lastTransport === 'udp'
    || saved.lastTransport === 'ble' || (hasSerialPorts && saved.lastTransport === 'serial')
    ? saved.lastTransport : INITIAL_TRANSPORT;
  selectedTransport = startupTransport;
  if (saved.lastHost) tcpHost = saved.lastHost;
  const storedPort = saved.lastTcpPort || INITIAL_NET_PORT;
  // Whether the port is Kite's or the pilot's is stored alongside it. A profile written before that
  // field existed has to be guessed at once, from the stored port against the stored protocol and
  // transport: equal to the standard port (or a transport that has no port at all) means Kite's.
  const storedPortDefault = defaultNetPort(saved.lastProtocol, saved.lastTransport);
  const startupPortIsAuto = saved.lastPortIsAuto
    ?? (storedPortDefault === undefined || storedPort === storedPortDefault);
  portIsAuto = startupPortIsAuto;
  // A Default Protocol that overrides the stored choice has to move the port with it, otherwise
  // pinning MAVLink after an MSP/TCP session comes up as MAVLink on 5761, which reaches nothing until
  // the pilot nudges a selector. A port the pilot typed is restored exactly as it was.
  tcpPort = startupPortIsAuto
    ? defaultNetPort(startupProtocol, startupTransport) ?? storedPort
    : storedPort;
  if (saved.lastBleDevice) selectedBleDevice = saved.lastBleDevice;
  navPanelOpen = saved.navPanelOpen;
  // Drop any legacy "-v2" suffix from a persisted tab.
  activeTab = (saved.activeTab ?? 'uav-info').replace(/-v2$/, '');
  attitudeRateHz = saved.attitudeRateHz;
  positionRateHz = saved.positionRateHz;
  airspeedEnabled = saved.airspeedEnabled;
  windEnabled = saved.windEnabled;
  mavlinkTelemetryLevel = saved.mavlinkTelemetryLevel;
  flightLoggingEnabled = saved.flightLoggingEnabled;
  flightRecordingEnabled = saved.flightRecordingEnabled ?? false;
  // Mobile keeps the database in app storage only: a folder set by an earlier version is dropped.
  flightLogDbPath = isMobile ? '' : saved.flightLogDbPath;
  if (isMobile && saved.flightLogDbPath) settings.patch({ flightLogDbPath: '' });
  flightLogRawPath = saved.flightLogRawPath ?? '';
  flightLogRawEnabled = saved.flightLogRawEnabled;
  flightLogRawAlways = saved.flightLogRawAlways ?? false;
  mapProvider = saved.mapProvider;
  mapCacheMaxMB = saved.mapCacheMaxMB;
  cesiumIonToken = saved.cesiumIonToken ?? '';
  altitudeCurtain3D = saved.altitudeCurtain3D ?? false;
  realLighting3D = saved.realLighting3D ?? false;
  buildings3D = saved.buildings3D ?? false;
  logReplayTime = saved.logReplayTime ?? false;
  nightMode2D = saved.nightMode2D ?? 'off';
  gcsMode = saved.gcsMode ?? 'manual';
  if (saved.radar) radarSettings = saved.radar;
  if (saved.airspace) airspaceSettings = saved.airspace;
  defaultWpAltitudeM = saved.defaultWpAltitudeM;
  defaultPhTimeSec = saved.defaultPhTimeSec;
  warnAltitudeM = saved.warnAltitudeM;
  systemMessages = saved.systemMessages ?? 'warning';
  // Display timeout: the backend decides by link state, this is the user's override.
  void invoke('set_stay_awake', { enabled: saved.stayAwake ?? false }).catch(() => {});
  // Apply the persisted diagnostic log level to the backend logger (it starts at Warning by default).
  // When the app runs in debug mode (release `--debug` or any debug build) surface the Debug Monitor
  // and force the log to Debug regardless of the saved level.
  const savedLogLevel: LogLevel = saved.logLevel ?? 'warning';
  logLevel = savedLogLevel;
  void invoke<boolean>('is_debug_mode')
    .then((dbg) => {
      debugMode = !!dbg;
      // Mirror the runtime debug flag into the shared store so non-page components (e.g. Map3D's
      // Performance tab hooks) can gate on --debug without each fetching is_debug_mode themselves.
      isDebugMode.set(import.meta.env.DEV || !!dbg);
      if (dbg) logLevel = 'debug'; // reflect the forced level in the Settings dropdown
      void invoke('set_log_level', { level: dbg ? 'debug' : savedLogLevel }).catch(() => {});
    })
    .catch(() => {
      void invoke('set_log_level', { level: savedLogLevel }).catch(() => {});
    });
  // Record a curated settings snapshot in the log's session header (support-relevant config only —
  // not the full blob with widget layout / map center / cache size). See logging::log_session_settings.
  {
    const s = saved;
    const summary = JSON.stringify({
      protocol: s.lastProtocol, transport: s.lastTransport, baud: s.lastBaud,
      attitudeHz: s.attitudeRateHz, positionHz: s.positionRateHz,
      airspeed: s.airspeedEnabled, mavlinkLevel: s.mavlinkTelemetryLevel,
      flightLog: s.flightLoggingEnabled, rawLog: s.flightLogRawEnabled,
      batteryAlertPct: s.batteryAlertPct, mapProvider: s.mapProvider,
      uiScale: s.uiScale, logLevel: savedLogLevel,
      device: deviceProfile, viewport: `${window.innerWidth}x${window.innerHeight}@${window.devicePixelRatio}`,
      ua: navigator.userAgent,
    });
    void invoke('log_session_settings', { summary }).catch(() => {});
  }
  uiScale = saved.uiScale ?? 1;
  interfaceSettings = saved.interface ?? {
    speedUnit: 'kmh',
    altitudeUnit: 'm',
    distanceUnit: 'metric',
    verticalSpeedUnit: 'ms',
    temperatureUnit: 'c',
  };
  // Sanitised: a stored layout may still name a widget the registry no longer has.
  panels = widgetCtrl.sanitizePanels(saved.panels ?? defaultPanels);
  if (phoneUi) {
    // Same for the phone grid: registry drift, sizes, overflow → deactivate.
    const normalized = phoneCtrl.normalizePhoneWidgets(saved.phoneWidgets ?? phoneCtrl.DEFAULT_PHONE_WIDGETS);
    if (normalized !== saved.phoneWidgets) settings.patch({ phoneWidgets: normalized });
  }

  // ── Radar (foreign-vehicle tracking) — independent of the main connection ──
  /** Free-look: cap the query centre's offset from the camera nadir (and the radius) at 150 km. */
  const FREE_LOOK_MAX_OFFSET_KM = 150;
  /** ONLINE ADS-B query circle (ground distances). Free-look 3D: centre = screen-centre ground point, capped
   *  at 150 km from the camera nadir along the look direction; radius = that offset, floored at the
   *  configured radius. UAV-locked 3D and 2D: the UAV/reference or map centre + the configured radius. */
  function radarQueryView(): { lat: number; lon: number; radiusKm: number } {
    const cfgKm = radarSettings.adsb.radiusKm > 0 ? radarSettings.adsb.radiusKm : 25;

    if (mapViewMode === '3d' && map3dRef?.isFreeLook?.()) {
      const g = map3dRef.getCamGeo?.();
      if (g) {
        const maxM = FREE_LOOK_MAX_OFFSET_KM * 1000;
        let center: { lat: number; lon: number };
        let offsetM: number;
        if (g.focus) {
          const d = haversineDistance(g.sub.lat, g.sub.lon, g.focus.lat, g.focus.lon);
          if (d <= maxM) {
            center = g.focus;
            offsetM = d;
          } else {
            const brg = bearing(g.sub.lat, g.sub.lon, g.focus.lat, g.focus.lon);
            center = destinationPoint(g.sub.lat, g.sub.lon, brg, maxM);
            offsetM = maxM;
          }
        } else {
          // Above the horizon: project 150 km along the camera heading.
          center = destinationPoint(g.sub.lat, g.sub.lon, g.headingDeg, maxM);
          offsetM = maxM;
        }
        return { lat: center.lat, lon: center.lon, radiusKm: Math.max(cfgKm, offsetM / 1000) };
      }
    }

    // UAV-locked 3D → centre on the UAV/reference; 2D → the map centre. Both at the configured radius.
    if (mapViewMode === '3d' && radarReference) {
      return { lat: radarReference.lat, lon: radarReference.lon, radiusKm: cfgKm };
    }
    const c = get(settings).map.center;
    return { lat: c[0], lon: c[1], radiusKm: cfgKm };
  }
  // The Debug Monitor's injected position stands in for a connected aircraft (dev builds and --debug releases).
  const uavPositionLive = $derived(connStatus === 'connected' || $gpsInject.active);
  let radarRefHeld: { lat: number; lon: number } | null = null;
  /** Distance/bearing reference for all tracked vehicles: the connected UAV (valid fix), else the GCS
   *  marker (null when OFF). In ~11 m steps and the SAME object in between: every map consumer rebuilds
   *  its contact markers when the reference changes. */
  const radarReference = $derived.by<{ lat: number; lon: number } | null>(() => {
    const t = $telemetry;
    if (uavPositionLive && isValidGpsCoordinate(t.lat, t.lon) && t.fixType >= 2) {
      const lat = Math.round(t.lat * 1e4) / 1e4;
      const lon = Math.round(t.lon * 1e4) / 1e4;
      if (!radarRefHeld || radarRefHeld.lat !== lat || radarRefHeld.lon !== lon) radarRefHeld = { lat, lon };
      return radarRefHeld;
    }
    return $gcsLocation;
  });
  // Terrain under the aircraft in ~500 m cells: a limit over ground is held against MSL minus this.
  const uavCellLat = $derived(uavPositionLive && $telemetry.fixType >= 2 && isValidGpsCoordinate($telemetry.lat, $telemetry.lon) ? Math.round($telemetry.lat * 200) / 200 : null);
  const uavCellLon = $derived(uavCellLat == null ? null : Math.round($telemetry.lon * 200) / 200);
  let uavGroundM = $state<number | null>(null);
  $effect(() => {
    const lat = uavCellLat, lon = uavCellLon;
    if (lat == null || lon == null || !airspaceSettings.enabled) { uavGroundM = null; return; }
    let cancelled = false;
    invoke<number | null>('terrain_elevation', { lat, lon })
      .then((e) => { if (!cancelled) uavGroundM = e; })
      .catch(() => { if (!cancelled) uavGroundM = null; });
    return () => { cancelled = true; };
  });
  let airspaceUavHeld: { lat: number; lon: number; altMslM: number | null; altAglM: number | null } | null = null;
  /** The connected aircraft for the Airspace Manager's "inside" hint, in ~11 m / 10 m steps and the same
   *  object in between; null without a fix. */
  const airspaceUav = $derived.by(() => {
    const t = $telemetry;
    if (!uavPositionLive || !isValidGpsCoordinate(t.lat, t.lon) || t.fixType < 2) return null;
    const step = (v: number) => Math.round(v / 10) * 10;
    const msl = resolveTrueMsl(t.altMsl, $altReference, $groundAnchor);
    // Without terrain data the height over the take-off point stands in; an injected position has none.
    const agl = msl != null && uavGroundM != null ? step(msl - uavGroundM) : connStatus === 'connected' ? step(t.altitude) : null;
    const next = { lat: Math.round(t.lat * 1e4) / 1e4, lon: Math.round(t.lon * 1e4) / 1e4, altMslM: msl == null ? null : step(msl), altAglM: agl };
    const h = airspaceUavHeld;
    if (!h || h.lat !== next.lat || h.lon !== next.lon || h.altMslM !== next.altMslM || h.altAglM !== next.altAglM) airspaceUavHeld = next;
    return airspaceUavHeld;
  });
  $effect(() => {
    if (import.meta.env.DEV) aeroDebugUav.set(airspaceUav ? { ...airspaceUav, groundM: uavGroundM, aglFromTerrain: airspaceUav.altMslM != null && uavGroundM != null } : null);
  });
  /** The same reference unstepped, for the contact list: a formation peer at 30 m needs the exact point. */
  const radarReferenceExact = $derived.by<{ lat: number; lon: number } | null>(() => {
    const t = $telemetry;
    if (uavPositionLive && isValidGpsCoordinate(t.lat, t.lon) && t.fixType >= 2) return { lat: t.lat, lon: t.lon };
    return $gcsLocation;
  });
  /** GCS ground level (m MSL) from terrain data at the GCS location — used as the colour-scale
   *  reference altitude when no UAV is connected (the geolocation API carries no altitude). */
  let gcsGroundAltM = $state<number | null>(null);
  $effect(() => {
    const g = $gcsLocation;
    if (uavPositionLive || !g) { gcsGroundAltM = null; return; }
    let cancelled = false;
    invoke<number | null>('terrain_elevation', { lat: g.lat, lon: g.lon })
      .then((e) => { if (!cancelled) gcsGroundAltM = e; })
      .catch(() => { if (!cancelled) gcsGroundAltM = null; });
    return () => { cancelled = true; };
  });
  /** Reference altitude (m MSL, in 5 m steps) for the relative-altitude colour scale: the UAV's GPS MSL
   *  altitude when connected with a fix, else the GCS ground level (null → absolute colours). */
  const radarRefAltM = $derived.by<number | null>(() => {
    const t = $telemetry;
    if (uavPositionLive && isValidGpsCoordinate(t.lat, t.lon) && t.fixType >= 2) {
      return Math.round(t.altMsl / 5) * 5;
    }
    return gcsGroundAltM;
  });
  /** ADS-B-via-MSP available: connected + the FC reports the feature (INAV 8.0+ over direct MSP; a plain
   *  MAVLink link has no feature set, and the MSP-over-MAVLink tunnel reports it false — it never polls it,
   *  so FC-side ADS-B is not available on a tunnel link today). */
  const mspAdsbSupported = $derived(
    connStatus === 'connected' && fcInfo != null && fcInfo.features != null && fcInfo.features.adsb_msp,
  );

  let lastRadarCenterKey = '';
  /** Push the live query centre (+3D auto radius) when it moved meaningfully. Cheap; no pipeline restart. */
  function updateRadarCenter() {
    if (!radarSettings.enabled || !radarSettings.adsb.enabled) return;
    const v = radarQueryView();
    const key = `${v.lat.toFixed(3)},${v.lon.toFixed(3)},${v.radiusKm?.toFixed(0) ?? ''}`;
    if (key === lastRadarCenterKey) return;
    lastRadarCenterKey = key;
    void setRadarCenter(v.lat, v.lon, v.radiusKm);
  }
  /** Build + push the backend radar config (starts/stops the pipeline). */
  function pushRadarConfig() {
    const { lat, lon } = radarQueryView();
    lastRadarCenterKey = '';
    // Don't clear per-provider status here: the backend reconfigures in place, so the live provider counts
    // must not blink on an unrelated source toggle.
    void configureRadar({
      enabled: radarSettings.enabled,
      sim: radarSettings.sim,
      simCenter: [lat, lon],
      adsb: {
        enabled: radarSettings.adsb.enabled,
        online: [
          ...BUILTIN_ADSB_PROVIDERS.map((b) => ({ name: b.name, url: b.url, enabled: radarSettings.adsb.builtins[b.name] ?? true })),
          ...get(catalogAdsbFeeds),
          ...radarSettings.adsb.online,
        ],
        // The links as the Radar panel shows them (iOS: a stored serial source as TCP), so what is shown runs.
        local: radarSettings.adsb.local.map((l) => effectiveLink(l, 'adsb', hasSerialPorts)),
        // Only request the FC's ADS-B list when the connected INAV (8.0+) actually supports it.
        mspFromFc: radarSettings.adsb.mspFromFc && mspAdsbSupported,
        radiusKm: radarSettings.adsb.radiusKm,
        pollSec: radarSettings.adsb.pollSec,
        center: [lat, lon],
      },
      formationFlight: effectiveLink(radarSettings.formationFlight, 'formationFlight', hasSerialPorts),
    });
  }
  if (typeof window !== 'undefined') {
    void startRadarListeners();
    startRadarAlerts();
    startAlertAudio();
    void startStatusText();
    startTelemetryLevelNotice();
    startBreachMonitor();
    startTelemetryLostNotice();
    startVideoRecording();
    // First push once the catalog has answered (a push rebuilds every radar source), then only when
    // its feeds really changed.
    let catalogFeedsKey = '';
    catalogAdsbFeeds.subscribe((feeds) => {
      if (!get(providerCatalog).loaded) return;
      const key = JSON.stringify(feeds);
      if (key === catalogFeedsKey) return;
      catalogFeedsKey = key;
      pushRadarConfig();
    });
    // Query centre follows the map view: 2D pans update settings.map.center (broad subscribe, gated by
    // the ~100 m key); 3D camera moves come via Map3D's onCamFocus; the mode flip via the effect below.
    settings.subscribe(() => updateRadarCenter());
  }
  // Re-aim the online query centre when the 2D/3D view mode flips.
  $effect(() => { void mapViewMode; updateRadarCenter(); });

  // The 2D map centre becomes a second aero fetch centre this far from the reference, and only from the
  // zoom the 2D map starts drawing airspaces at (no country loads for a zoomed-out pan).
  const AERO_EXTRA_MIN_KM = 50;
  const AERO_EXTRA_MIN_ZOOM = 7;
  // In fetch-key steps: a pan re-runs the fetch effect only when one of these changes.
  const aeroMapLat = $derived(Math.round($settings.map.center[0] * 10) / 10);
  const aeroMapLon = $derived(Math.round($settings.map.center[1] * 10) / 10);
  const aeroMapZoomed = $derived($settings.map.zoom >= AERO_EXTRA_MIN_ZOOM);

  // Airspace Manager: aero layers around the reference (UAV/GCS, else the map centre) plus the map centre
  // when it is far from the reference, while enabled; re-requested when a rounded centre, provider or key
  // changes, or the store asks for a retry.
  let lastAeroFetchKey = '';
  let aeroFreeCentre: { lat: number; lon: number } | null = null;
  $effect(() => {
    const a = airspaceSettings;
    const ref = radarReference; // re-fetch when the UAV/GCS reference moves
    const mapCentre = { lat: aeroMapLat, lon: aeroMapLon };
    // A selected airspace keeps the centre it was loaded for: its fit may zoom out past the gate.
    const mapZoomed = aeroMapZoomed || $aeroSelected != null;
    if (!a.enabled || a.provider === 'none' || (a.provider === 'openaip' && !a.apiKey)) {
      if (lastAeroFetchKey) resetAero();
      lastAeroFetchKey = '';
      return;
    }
    // Without a reference the centre follows the map from the same zoom on.
    if (!ref && (mapZoomed || !aeroFreeCentre)) aeroFreeCentre = mapCentre;
    const c = ref ?? aeroFreeCentre ?? mapCentre;
    // A camera that follows the aircraft, and the 3D view, leave the stored 2D centre where the user last put it.
    const mapIsUsers = map2dViewMode === 'free' && mapViewMode === '2d';
    const extra = ref && mapIsUsers && mapZoomed && haversineDistance(ref.lat, ref.lon, mapCentre.lat, mapCentre.lon) > AERO_EXTRA_MIN_KM * 1000
      ? mapCentre : null;
    const extraKey = extra ? `${extra.lat.toFixed(1)},${extra.lon.toFixed(1)}` : '-';
    const key = `${a.provider}|${a.apiKey}|${c.lat.toFixed(1)},${c.lon.toFixed(1)}|${extraKey}|${$aeroRetry}`;
    if (key === lastAeroFetchKey) return;
    lastAeroFetchKey = key;
    // 200 km airspace radius (few polygons); obstacles/airports/RC are capped to a short range backend-side.
    void fetchAero(a.provider, a.apiKey, c.lat, c.lon, 200, ['airspaces', 'obstacles', 'airports', 'rc'], extra);
  });
  // Re-push the radar config when ADS-B-via-MSP support changes (connect/disconnect an INAV 8.0+ FC),
  // so the scheduler's MSP-ADSB polling flag tracks it. Guarded against the initial duplicate.
  let lastMspSupported = false;
  $effect(() => {
    const s = mspAdsbSupported;
    if (s === lastMspSupported) return;
    lastMspSupported = s;
    if (radarSettings.enabled && radarSettings.adsb.enabled) pushRadarConfig();
  });
  // FormationFlight: push the GCS node position we advertise as the emulated FC — the GCS marker
  // location (+ terrain ground altitude). Live; the running source reads it when answering MSP_RAW_GPS.
  $effect(() => {
    if (!radarSettings.enabled || !radarSettings.formationFlight.enabled) return;
    const g = $gcsLocation;
    if (!g) return;
    void setRadarNode(g.lat, g.lon, gcsGroundAltM ?? 0);
  });

  // The backend makes these lookups on its own (recorder, imports): it needs the two switches.
  $effect(() => {
    const weather = $settings.flightWeatherRecording;
    const location = $settings.flightAutoLocation;
    void invoke('flightlog_set_lookups', { weather, location }).catch((e) => console.warn('[settings] lookups not set:', e));
  });

  // Telemetry API (Dev-Docs active/TELEMETRY_API.md): push the persisted config on start + every change;
  // the backend reconfigures in place (unchanged config = no restart, clients keep their stream).
  $effect(() => {
    const cfg = $settings.telemetryApi;
    void invoke('telemetry_api_configure', { config: cfg }).catch((e) => console.warn('[telemetry-api] configure failed:', e));
  });
  // ...and the one value only the frontend knows: the resolved GCS marker position (null = marker off).
  $effect(() => {
    const g = $gcsLocation;
    const acc = $gcsAccuracyM;
    const alt = gcsGroundAltM;
    void invoke('telemetry_api_set_gcs', { gcs: g ? { lat: g.lat, lon: g.lon, altMsl: alt, accuracyM: acc } : null }).catch(() => {});
  });

  // Auto-start video with the last settings if it was running at last close.
  if (typeof window !== 'undefined') void initVideo();

  // Detached video window (Dev-Docs VIDEO_MULTISINK_WINDOW.md): the controller reconciles the second OS
  // window against `videoState.undocked` — also at launch, so a session that ended detached comes back
  // detached once the auto-started source is live.
  onMount(() => {
    startDetachedVideo();
    return () => stopDetachedVideo();
  });

  function toggleNavPanel() {
    navPanelOpen = !navPanelOpen;
    panelHidden = false;
    // The X hides all panels — including the terrain overlay
    if (!navPanelOpen) {
      editMode.set(false);
      arduEditMode.set(false);
      patchTerrainAnalysis({ open: false });
    }
    settings.patch({ navPanelOpen });
    // Let the map recalculate its size after panel animation
    setTimeout(() => window.dispatchEvent(new Event("resize")), 320);
  }

  function minimizeLogbook() {
    if (logbookHasFlightOnMap && !logbookMinimized) {
      logbookMinimized = true;
      setTimeout(() => window.dispatchEvent(new Event("resize")), 320);
    }
  }

  function hidePanel() {
    if (!navPanelOpen || panelHidden) return;
    panelHidden = true;
    setTimeout(() => window.dispatchEvent(new Event("resize")), 320);
  }

  // The traffic banner lies under the panels. Where an open panel covers it, the panel's title bar shows
  // the alert level instead (stores/panelDock.ts).
  $effect(() => {
    const alerts = $radarAlerts;
    void $panelDockRight; void activeTab;
    if (alerts.length === 0 || !navPanelOpen || panelHidden) { panelAlertLevel.set(null); return; }
    const level = alerts.some((a) => a.level === 'warning') ? 'warning' : 'caution';
    // Measured after the banner and the panel have their boxes.
    const frame = requestAnimationFrame(() => {
      const banner = document.querySelector('.app-toasts .alert-stack')?.getBoundingClientRect();
      const panel = document.querySelector('.panels-host .ps')?.getBoundingClientRect();
      const covered = banner != null && panel != null
        && banner.left < panel.right && panel.left < banner.right && banner.top < panel.bottom && panel.top < banner.bottom;
      panelAlertLevel.set(covered ? level : null);
    });
    return () => cancelAnimationFrame(frame);
  });

  // The terrain strip (wide-compact) lies where the replay player hangs: the player moves below it, by the
  // strip's height (`--ps-strip-h`, PanelShell) and the 9px the strip starts below the bar.
  $effect(() => {
    const below = terrainOpen && terrainCompact && !panelHidden;
    document.documentElement.style.setProperty('--log-player-drop', below ? 'calc(var(--ps-strip-h) + 9px)' : '0px');
  });

  /** Width of the area the map shows in: the window, on a phone without the widget column at its side. */
  function mapAreaWidth(): number {
    const column = document.querySelector('.pwp')?.getBoundingClientRect();
    const atSide = column != null && column.height > column.width && column.left > window.innerWidth / 2;
    return window.innerWidth - (atSide ? column.width : 0);
  }

  // A panel action that goes on on the map hides a panel that covers too much of it (stores/panelYield.ts).
  $effect(() => onMapAccessRequested(() => {
    // The terrain strip spans the width by design and is watched while waypoints are placed.
    if (terrainOpen) return;
    const panel = document.querySelector('.panels-host .ps')?.getBoundingClientRect();
    if (panel && panel.width > mapAreaWidth() * PANEL_YIELD_MAP_FRACTION) hidePanel();
  }));

  /** After the collapse to the info card: where the card still lies over the replay player, the panel
   *  goes out of the way as well. Measured once the variant transition has settled. */
  function hideLogbookOverPlayer() {
    setTimeout(() => {
      // `activeTab` stays 'logbook' under the terrain overlay: the panel on screen is not the card then.
      if (!logbookMinimized || panelHidden || activeTab !== 'logbook' || terrainOpen) return;
      const card = document.querySelector('.panels-host .ps')?.getBoundingClientRect();
      const player = document.querySelector('.log-player')?.getBoundingClientRect();
      if (!card || !player || player.width === 0) return;
      const overlap = card.left < player.right && player.left < card.right && card.top < player.bottom && player.top < card.bottom;
      if (overlap) hidePanel();
    }, 300);
  }

  // Collapse-anywhere (Dev-Docs active/REPLAY_PANEL_COMPACT.md): a click outside the logbook or a dialog
  // collapses the flight view to its info card. Capture phase, so surfaces that stop propagation count.
  // The handler reads state at event time (not tracked).
  $effect(() => {
    const onDown = (e: PointerEvent) => {
      if (!logbookHasFlightOnMap || logbookMinimized) return;
      const target = e.target as Element | null;
      if (target?.closest('.logbook-host, .dialog-backdrop, .kdlg-backdrop, .error-toast')) return;
      minimizeLogbook();
      // Only on this collapse: a card brought back by hand stays through the next tap on the map.
      hideLogbookOverPlayer();
    };
    window.addEventListener('pointerdown', onDown, true);
    return () => window.removeEventListener('pointerdown', onDown, true);
  });

  function expandLogbook() {
    if (logbookMinimized) {
      logbookMinimized = false;
      setTimeout(() => window.dispatchEvent(new Event("resize")), 320);
    }
  }

  // Persist a settings patch + mirror it into the local reactive vars the page binds.
  function applySettingsPatch(patch: Partial<AppSettings>) {
    settings.patch(patch);
    if (patch.attitudeRateHz != null) attitudeRateHz = patch.attitudeRateHz;
    if (patch.positionRateHz != null) positionRateHz = patch.positionRateHz;
    if (patch.airspeedEnabled != null) airspeedEnabled = patch.airspeedEnabled;
    if (patch.windEnabled != null) windEnabled = patch.windEnabled;
    if (patch.mavlinkTelemetryLevel != null) {
      mavlinkTelemetryLevel = patch.mavlinkTelemetryLevel;
      void invoke('mavlink_set_telemetry_level', { level: patch.mavlinkTelemetryLevel }).catch(() => {});
    }
    if (patch.flightLoggingEnabled != null) flightLoggingEnabled = patch.flightLoggingEnabled;
    if (patch.flightRecordingEnabled != null) flightRecordingEnabled = patch.flightRecordingEnabled;
    if (patch.flightLogRawEnabled != null) flightLogRawEnabled = patch.flightLogRawEnabled;
    if (patch.flightLogRawAlways != null) flightLogRawAlways = patch.flightLogRawAlways;
    if (patch.flightLogDbPath != null) flightLogDbPath = patch.flightLogDbPath;
    if (patch.flightLogRawPath != null) flightLogRawPath = patch.flightLogRawPath;
    if (patch.mapProvider != null) mapProvider = patch.mapProvider;
    if (patch.mapCacheMaxMB != null) mapCacheMaxMB = patch.mapCacheMaxMB;
    if (patch.cesiumIonToken != null) cesiumIonToken = patch.cesiumIonToken;
    // The viewer exists from the preload on and read the token once: a new one is swapped in live.
    if (patch.cesiumIonToken) { ionRejectedUnseen = false; map3dRef?.applyIonToken?.(patch.cesiumIonToken); }
    if (patch.altitudeCurtain3D != null) altitudeCurtain3D = patch.altitudeCurtain3D;
    if (patch.realLighting3D != null) realLighting3D = patch.realLighting3D;
    if (patch.buildings3D != null) buildings3D = patch.buildings3D;
    if (patch.logReplayTime != null) logReplayTime = patch.logReplayTime;
    if (patch.nightMode2D != null) nightMode2D = patch.nightMode2D;
    if (patch.gcsMode != null) gcsMode = patch.gcsMode;
    if (patch.radar != null) {
      radarSettings = patch.radar;
      pushRadarConfig(); // start/stop the backend pipeline on any radar settings change
    }
    if (patch.airspace != null) airspaceSettings = patch.airspace;
    if (patch.defaultWpAltitudeM != null) defaultWpAltitudeM = patch.defaultWpAltitudeM;
    if (patch.defaultPhTimeSec != null) defaultPhTimeSec = patch.defaultPhTimeSec;
    if (patch.warnAltitudeM != null) warnAltitudeM = patch.warnAltitudeM;
    if (patch.systemMessages != null) systemMessages = patch.systemMessages;
    if (patch.logLevel != null) {
      logLevel = patch.logLevel;
      void invoke('set_log_level', { level: patch.logLevel }).catch(() => {});
    }
    if (patch.uiScale != null) uiScale = patch.uiScale;
    if (patch.stayAwake != null) void invoke('set_stay_awake', { enabled: patch.stayAwake }).catch(() => {});
    if (patch.interface != null) {
      interfaceSettings = { ...interfaceSettings, ...patch.interface };
      if (selectedFlight) {
        weatherTempC = weatherTempDisplayFromC(
          selectedFlight.weather_temp_c != null ? String(selectedFlight.weather_temp_c) : '',
          { ...interfaceSettings, ...patch.interface },
        );
        weatherWindMs = weatherWindDisplayFromMs(
          selectedFlight.weather_wind_ms != null ? String(selectedFlight.weather_wind_ms) : '',
          { ...interfaceSettings, ...patch.interface },
        );
      }
    }
  }

  // ── Fleet auto-switch: 2+ vehicles selected → open the Fleet tab; back under 2 → return to where the
  // operator was. A manual tab change in between cancels the return (selectTab clears the memo).
  let autoFleetPrevTab: string | null = null;
  let autoFleetSwitching = false;
  let lastSelCount = 0;
  $effect(() => {
    const n = $selectedVehicleIds.size;
    untrack(() => {
      if (n >= 2 && lastSelCount < 2 && activeTab !== 'fleet' && fleetTabAvailable) {
        autoFleetPrevTab = terrainOpen ? 'terrain' : activeTab;
        autoFleetSwitching = true;
        try { selectTab('fleet'); } finally { autoFleetSwitching = false; }
      } else if (n < 2 && lastSelCount >= 2 && autoFleetPrevTab && activeTab === 'fleet' && !terrainOpen) {
        const back = autoFleetPrevTab;
        autoFleetPrevTab = null;
        autoFleetSwitching = true;
        try { selectTab(back); } finally { autoFleetSwitching = false; }
      }
      lastSelCount = n;
    });
  });

  // Tab requests from panels that don't own this state (fleet panel → mission editor).
  $effect(() => {
    const r = $navTabRequest;
    if (!r) return;
    untrack(() => {
      // selectTab on the already-visible active tab would HIDE it (the re-click gesture) — a request
      // means "show it", so only act when it isn't already on screen.
      const isActive = terrainOpen ? r.tabId === 'terrain' : r.tabId === activeTab;
      if (isActive && navPanelOpen && !panelHidden) return;
      selectTab(r.tabId);
    });
  });

  function selectTab(tabId: string) {
    // Re-clicking the ACTIVE tab's button hides its panel without touching its state (edit mode, half-typed
    // forms survive); the next click brings it back. Only another tab or the hamburger X deactivates.
    const isActive = terrainOpen ? tabId === 'terrain' : tabId === activeTab;
    if (navPanelOpen && isActive) {
      panelHidden = !panelHidden;
      setTimeout(() => window.dispatchEvent(new Event("resize")), 320);
      return;
    }
    // Terrain Analysis is a full-width overlay shown in place of the panel content.
    if (tabId === 'terrain') {
      panelHidden = false;
      patchTerrainAnalysis({ open: true });
      return;
    }
    // A manual tab choice ends the fleet auto-switch.
    if (!autoFleetSwitching && tabId !== 'fleet') autoFleetPrevTab = null;
    showTab(tabId);
    if (tabId === 'logbook') void loadLogbook();
  }

  // A jump made by code: brings the tab's panel up whatever hid it (closed, hidden, terrain overlay).
  // selectTab would hide the panel when the tab is the one already showing.
  function showTab(tabId: string) {
    panelHidden = false;
    patchTerrainAnalysis({ open: false });
    activeTab = tabId;
    settings.patch({ activeTab });
    if (tabId === 'logbook') logbookMinimized = false;
    if (!navPanelOpen) {
      navPanelOpen = true;
      settings.patch({ navPanelOpen: true });
      setTimeout(() => window.dispatchEvent(new Event("resize")), 320);
    }
  }

  // selectTab would hide the Video panel when it is the one already showing.
  function showVideoPanel() {
    if (navPanelOpen && !panelHidden && !terrainOpen && activeTab === 'video') return;
    if (activeTab === 'video' && !terrainOpen) {
      panelHidden = false;
      if (!navPanelOpen) toggleNavPanel();
      return;
    }
    selectTab('video');
  }

  /** Folder picker for the storage-location settings. Desktop: a real path. Android: the SAF tree picker;
   *  the setting stores the content:// grant, the raw writers stay app-private and closed logs are moved there. */
  async function pickStorageFolder(defaultPath?: string): Promise<string | null> {
    if (isAndroid) {
      return await invoke<string | null>('storage_pick_folder');
    }
    const selected = await open({ directory: true, multiple: false, defaultPath });
    return typeof selected === 'string' && selected.length > 0 ? selected : null;
  }

  // The flight database upgrade at start, before anything else opens the database (a plain open would
  // upgrade it unseen, and on the main thread). 'failed' leaves the database to the error shown.
  let dbUpgrade = $state<DbSchemaState | null>(null);
  const dbUpgradeOutcome: Promise<DbUpgradeOutcome | 'failed'> =
    runPendingDbUpgrade(get(settings).flightLogDbPath, (p) => { dbUpgrade = p; })
      .catch((e) => { errorMsg = String(e); return 'failed' as const; });

  function askAboutDbBackup(dbPath: string): Promise<void> {
    return checkDbBackupPrompt(dbPath, showDialog, (key, values) => $t(key, { values }));
  }

  let dbMoveBusy = $state<'move' | 'backup' | null>(null);
  let dbTransferNotice = $state<{ title: string; message: string } | null>(null);
  const dbTransferUi: DbTransferUi = {
    show: (opts) => showDialog(opts),
    tr: (key, values) => $t(key, { values }),
    notice: (n) => { dbTransferNotice = n; },
  };

  /** Row ids restart in every database and the hi-res cache is named by them: nothing of a replaced
   *  database may stay selected, loaded or cached. */
  function forgetDatabaseContent(libraryToo = true) {
    resetPlayback();
    clearReplayHome();
    selectedFlight = null;
    selectedFlightId = null;
    selectedFlightTrack = [];
    selectedFlightTrackCount = 0;
    if (libraryToo) {
      editorFor('inav').forgetLibrary();
      editorFor('ardupilot').forgetLibrary();
    }
    void hiresCleanup(flightLogDbPath).catch(() => {});
  }

  /** An import writes to the database in batches: no copy, replacement or move of it meanwhile. */
  function refusedDuringLogImport(): boolean {
    if (blackboxImporting) errorMsg = $t('settings.dbMove.busyImport');
    return blackboxImporting;
  }

  async function importDatabaseFile() {
    if (get(connection).status !== 'disconnected' || refusedDuringLogImport()) return;
    if (!(await importDatabase(flightLogDbPath, dbTransferUi))) return;
    forgetDatabaseContent();
    try {
      if ((await runPendingDbUpgrade(flightLogDbPath, (p) => { dbUpgrade = p; })) === 'done') await askAboutDbBackup(flightLogDbPath);
      void rehashLibraryMissions(flightLogDbPath).catch(() => {});
    } catch (e) {
      errorMsg = String(e);
    }
    await loadLogbook();
  }

  async function switchFlightLogPath(next: string) {
    if (get(connection).status !== 'disconnected') return; // the buttons are disabled then
    const prev = flightLogDbPath;
    if (next === prev) return;
    if (refusedDuringLogImport()) return;
    const tr = (key: string, values?: Record<string, string>) => $t(key, { values });
    const plan: DbFolderPlan = await planDbFolderSwitch(prev, next, showDialog, tr);
    if (plan.action === 'cancel') return;

    forgetDatabaseContent();
    const use = (path: string) => {
      flightLogDbPath = path;
      settings.patch({ flightLogDbPath: path });
    };

    if (plan.action === 'same') {
      use(next);
      return;
    }
    if (plan.action === 'move') {
      dbMoveBusy = 'move';
      try {
        const outcome = await invoke<{ source_left: boolean }>('flightlog_db_move', { from: prev, to: next, overwrite: plan.overwrite });
        dbMoveBusy = null;
        use(next);
        if (outcome.source_left) {
          await showInfo($t('settings.dbMove.moveTitle'), $t('settings.dbMove.sourceLeft', { values: { path: prev || defaultFlightLogPath } }));
        }
      } catch (e) {
        dbMoveBusy = null;
        await showInfo($t('settings.dbMove.failedTitle'), $t('settings.dbMove.failedMsg', { values: { error: String(e) } }));
      }
      return;
    }

    use(next);
    if (!plan.to.exists) return;
    try {
      if ((await runPendingDbUpgrade(next, (p) => { dbUpgrade = p; })) === 'done') await askAboutDbBackup(next);
      void rehashLibraryMissions(next).catch(() => {});
    } catch (e) {
      // A database that cannot be upgraded would fail on every access: back to the folder that worked.
      use(prev);
      errorMsg = String(e);
      return;
    }
    if (plan.from.exists) {
      await askAboutPreviousDb(prev, next, plan.from, prev || defaultFlightLogPath, showDialog, tr, (on) => { dbMoveBusy = on ? 'backup' : null; });
    }
  }

  async function chooseFlightLogPath() {
    try {
      const selected = await pickStorageFolder(flightLogDbPath || defaultFlightLogPath || undefined);
      if (selected) await switchFlightLogPath(selected);
    } catch (e) {
      console.error('Failed to choose flight log path', e);
    }
  }

  function resetFlightLogPath() {
    void switchFlightLogPath('');
  }

  async function chooseRawLogPath() {
    try {
      const selected = await pickStorageFolder(flightLogRawPath || defaultRawLogPath || undefined);
      if (selected) {
        flightLogRawPath = selected;
        settings.patch({ flightLogRawPath });
        // Android: what waits in app storage goes to the folder now, not after the next flight.
        if (isAndroid) void invoke('storage_flush_raw_logs', { rawPath: selected }).catch(() => {});
      }
    } catch (e) {
      console.error('Failed to choose raw log path', e);
    }
  }

  function resetRawLogPath() {
    flightLogRawPath = '';
    settings.patch({ flightLogRawPath: '' });
  }

  // Set when the flight DB was written by a NEWER Kite (`db-newer:` marker): the logbook shows a "restore a
  // backup or update" notice, stays disabled and never touches the file; cleared on a successful load. The
  // popup fires once per session and only on that mismatch — other DB errors keep the generic error toast.
  let logbookDbIncompatible = $state<string | null>(null);
  let dbNewerPopupShown = false;

  async function loadLogbook() {
    if (!flightLoggingEnabled) {
      resetPlayback();
      clearReplayHome();
      flightSummaries = [];
      selectedFlight = null;
      selectedFlightTrack = [];
      selectedFlightId = null;
      selectedFlightTrackCount = 0;
      return;
    }

    logbookLoading = true;
    try {
      flightSummaries = await logbookCtrl.loadFlights(activeDbPath);
      logbookDbIncompatible = null;
      if (selectedFlightId != null) {
        const found = flightSummaries.find((f) => f.id === selectedFlightId);
        if (!found) {
          clearReplayHome();
          selectedFlight = null;
          selectedFlightId = null;
          selectedFlightTrackCount = 0;
        }
      }
    } catch (e) {
      const msg = String(e);
      if (msg.includes('db-newer:')) {
        logbookDbIncompatible = msg;
        flightSummaries = [];
        if (!dbNewerPopupShown) {
          dbNewerPopupShown = true;
          void showInfo($t('logbook.dbNewerTitle'), $t('logbook.dbNewerPopup'));
        }
      } else {
        errorMsg = msg;
      }
    } finally {
      logbookLoading = false;
    }
  }

  function stopPlayback() {
    playbackCtrl.stop();
    playbackPlaying = false;
  }

  function resetPlayback() {
    playbackCtrl.stop();
    playbackActive = false;
    playbackPlaying = false;
    playbackIndex = 0;
    playbackSpeed = 1;
  }

  function startPlayback() {
    if (selectedTrackWithPosition.length <= 1) return;
    playbackActive = true;
    stopPlayback();
    playbackPlaying = true;
    playbackIndex = playbackCtrl.start(
      selectedTrackWithPosition,
      playbackIndex,
      playbackSpeed,
      (idx) => { playbackIndex = idx; },
      () => { playbackPlaying = false; },
      // Hi-res: drive the clock at screen refresh (rAF) and expose the continuous virtual time so
      // the sampler can pull sub-100ms values; the 10 Hz index ticks stay the master timeline.
      { raf: hiresActive, onTime: (t) => { hiresVirtualMs = t; } },
    );
  }

  function togglePlayPause() {
    if (playbackPlaying) stopPlayback();
    else startPlayback();
  }

  function cyclePlaybackSpeed() {
    playbackSpeed = PlaybackController.cycleSpeed(playbackSpeed);
    if (playbackPlaying) stopPlayback();
  }

  function seekPlayback(deltaMs: number) {
    if (selectedTrackWithPosition.length === 0) return;
    const wasPlaying = playbackPlaying;
    if (wasPlaying) stopPlayback();
    playbackActive = true;
    playbackIndex = PlaybackController.seek(selectedTrackWithPosition, playbackIndex, deltaMs);
    if (wasPlaying) startPlayback();
  }

  function seekToStart() {
    if (selectedTrackWithPosition.length === 0) return;
    const wasPlaying = playbackPlaying;
    if (wasPlaying) stopPlayback();
    playbackActive = true;
    playbackIndex = 0;
    if (wasPlaying) startPlayback();
  }

  /** A dropped replay takes its start with it: planning gets its seed and its "L" back. Never an FC home. */
  function clearReplayHome() {
    const h = get(homePosition);
    if (h.set && h.source === 'replay') clearHome();
  }

  function closePlayer() {
    resetPlayback();
    resetHires(true);
    clearHome();
    selectedFlight = null;
    selectedFlightTrack = [];
    selectedFlightId = null;
    selectedFlightTrackCount = 0;
  }

  function scrubPlayback(index: number) {
    playbackActive = true;
    playbackIndex = index;
  }

  let wasPlayingBeforeScrub = false;

  function scrubStart() {
    wasPlayingBeforeScrub = playbackPlaying;
    if (playbackPlaying) stopPlayback();
  }

  function scrubEnd() {
    if (wasPlayingBeforeScrub) startPlayback();
  }

  // ── Open logs WITHOUT importing them (Dev-Docs active/OPEN_LOG_WITHOUT_IMPORT.md) ──────────
  // Desktop only, while disconnected. The ordinary importers write into the scratch dir (force_import, no
  // linking or multi-log prompt). The formats are LOG_OPEN_EXTS (helpers/fileDrop).
  const canOpenLogFile = $derived(!isMobile && flightLoggingEnabled);

  /** Parse one file into the scratch dir; returns the scratch flights it produced and, for a multi-log
   *  Blackbox file, the logs that failed (one bad log does not stop the others). A single-log file or
   *  another format still rejects as a whole. */
  async function parseIntoScratch(
    filePath: string,
    dir: string,
  ): Promise<{ flights: OpenedFlight[]; failures: string[] }> {
    const ext = filePath.split('.').pop()?.toLowerCase() ?? '';
    const lang = $locale ?? 'en';
    const idOf = (r: BlackboxImportStatus) => (r.type === 'duplicate' ? null : r.flight_id);
    const out: OpenedFlight[] = [];
    const failures: string[] = [];
    if (ext === 'bin') {
      const id = idOf(await logbookCtrl.importArdupilot(filePath, dir, true, lang));
      if (id != null) out.push({ id, sourcePath: filePath });
    } else if (ext === 'ulg') {
      const id = idOf(await logbookCtrl.importUlog(filePath, dir, true, lang));
      if (id != null) out.push({ id, sourcePath: filePath });
    } else if (ext === 'rawmsp' || ext === 'tlog') {
      for (const id of (await logbookCtrl.importRaw(filePath, dir)).flightIds) out.push({ id, sourcePath: filePath });
    } else {
      const logCount = await logbookCtrl.countBlackboxLogs(filePath);
      if (logCount <= 1) {
        const id = idOf(await logbookCtrl.importBlackbox(filePath, dir, undefined, true, lang));
        if (id != null) out.push({ id, sourcePath: filePath });
      } else {
        for (let index = 0; index < logCount; index++) {
          try {
            const id = idOf(await logbookCtrl.importBlackbox(filePath, dir, index, true, lang));
            if (id != null) out.push({ id, sourcePath: filePath, logIndex: index });
          } catch (e) {
            failures.push(multiLogFailure(index + 1, String(e)));
          }
        }
      }
    }
    return { flights: out, failures };
  }

  /** Open one or more log files for replay. Appends to an already open set; a selected main-DB
   *  flight gives way. Failures are collected per file, the rest still opens. */
  async function openLogFiles(paths: string[]) {
    if (!canOpenLogFile || blackboxImporting) return;
    if (connStatus === 'connected') {
      errorMsg = $t('logbook.openLogConnected');
      return;
    }
    const files = paths.filter(isOpenableLog);
    const rejected = paths.filter((p) => !isOpenableLog(p));
    if (rejected.length > 0) {
      errorMsg = $t('logbook.openLogUnsupported', { values: { file: rejected.map(baseName).join(', ') } });
    }
    if (files.length === 0) return;
    if (files.some((f) => BLACKBOX_EXTS.test(f)) && !(await ensureBlackboxDecoder())) return;

    if (selectedFlight != null) closePlayer();
    const dir = openedLogs?.dir ?? (await scratchDir());
    if (!openedLogs) await scratchClear(); // fresh set → start from an empty scratch
    blackboxImporting = true;
    const failures: string[] = [];
    const added: OpenedFlight[] = [];
    try {
      for (const filePath of files) {
        try {
          const parsed = await parseIntoScratch(filePath, dir);
          added.push(...parsed.flights);
          for (const f of parsed.failures) failures.push(`${baseName(filePath)}: ${f}`);
        } catch (e) {
          failures.push(`${baseName(filePath)}: ${String(e)}`);
        }
      }
      if (added.length > 0) {
        openedLogs = { dir, flights: [...(openedLogs?.flights ?? []), ...added] };
        showTab('logbook');
        await loadLogbook();
        await selectFlight(added[0].id);
      } else if (!openedLogs) {
        void scratchClear().catch(() => {});
      }
    } finally {
      blackboxImporting = false;
      blackboxImportProgress = null;
    }
    if (failures.length > 0) {
      errorMsg = $t('logbook.importErrors', { values: { errors: failures.join('\n') } });
    }
  }

  /** Leave opened-file mode entirely: drop the player/selection, wipe the scratch dir, back to the
   *  main DB. */
  async function closeOpenedLog(reload = true) {
    if (selectedFlight != null) closePlayer();
    if (!openedLogs) return;
    openedLogs = null;
    await scratchClear().catch(() => {});
    if (reload) await loadLogbook();
  }

  /** Dismiss one opened flight (no import): remove it from the scratch DB and the list; the last one
   *  going closes the set. */
  async function dismissOpenedFlight(id: number) {
    if (!openedLogs || blackboxImporting) return;
    if (selectedFlightId === id) closePlayer();
    try {
      await logbookCtrl.removeFlight(id, openedLogs.dir);
    } catch (e) {
      console.warn('[open-log] dismiss failed', e);
    }
    const remaining = openedLogs.flights.filter((f) => f.id !== id);
    if (remaining.length === 0) {
      await closeOpenedLog();
      return;
    }
    openedLogs = { dir: openedLogs.dir, flights: remaining };
    await loadLogbook();
    await selectFlight(remaining[0].id);
  }

  // Real imports out of the opened set. The standard import flows (performImport & co.) end in
  // afterRealImport(); these two flags tell it whether the import came from the opened set.
  let openedImportSingle: number | null = null;   // scratch flight id being imported on its own
  let openedImportBatch: number[] | null = null;  // main-DB ids collected during "Import Logs"

  /** Every successful real import lands here (instead of the plain reload+select). */
  async function afterRealImport(flightId: number) {
    if (openedImportBatch) {
      openedImportBatch.push(flightId); // the batch decides what to do once it is through
      return;
    }
    if (openedImportSingle != null && openedLogs) {
      // The single flight is in the main DB now → drop it from the opened set, stay in the set
      // while anything is left in it.
      const id = openedImportSingle;
      openedImportSingle = null;
      try {
        await logbookCtrl.removeFlight(id, openedLogs.dir);
      } catch (e) {
        console.warn('[open-log] remove imported scratch flight failed', e);
      }
      const remaining = openedLogs.flights.filter((f) => f.id !== id);
      if (remaining.length > 0) {
        openedLogs = { dir: openedLogs.dir, flights: remaining };
        if (selectedFlightId === id) closePlayer();
        await loadLogbook();
        await selectFlight(remaining[0].id);
        return;
      }
      await closeOpenedLog(false);
    }
    await loadLogbook();
    await selectFlight(flightId);
  }

  /** "Import" in the detail view: the standard import (duplicate check, linking dialog) of just the
   *  selected opened flight — its own log index for a flash dump. */
  async function importOpenedFlight(id: number) {
    if (!openedLogs || blackboxImporting) return;
    const entry = openedLogs.flights.find((f) => f.id === id);
    if (!entry) return;
    if (BLACKBOX_EXTS.test(entry.sourcePath) && !(await ensureBlackboxDecoder())) return;
    const ext = entry.sourcePath.split('.').pop()?.toLowerCase() ?? '';
    openedImportSingle = id;
    blackboxImporting = true;
    try {
      if (ext === 'bin') await performArdupilotImport(entry.sourcePath, false);
      else if (ext === 'ulg') await performUlogImport(entry.sourcePath, false);
      else if (ext === 'rawmsp' || ext === 'tlog') await performRawImport(entry.sourcePath);
      else await performImport(entry.sourcePath, entry.logIndex, false);
    } catch (e) {
      errorMsg = $t('logbook.importErrors', { values: { errors: `${baseName(entry.sourcePath)}: ${String(e)}` } });
    } finally {
      openedImportSingle = null; // a cancelled duplicate prompt leaves the opened set as it was
      blackboxImporting = false;
      blackboxImportProgress = null;
    }
  }

  /** "Import Logs": the standard import of every opened file into the main DB — duplicate check,
   *  multi-log prompt and linking dialog all apply. Once at least one import succeeded the opened
   *  set is closed and the logbook switches to the main DB; if everything was cancelled it stays. */
  async function importOpenedLogs() {
    if (!openedLogs || blackboxImporting) return;
    const paths = [...new Set(openedLogs.flights.map((f) => f.sourcePath))];
    openedImportBatch = [];
    try {
      await importFiles(paths);
    } finally {
      const imported = openedImportBatch;
      openedImportBatch = null;
      if (imported && imported.length > 0) {
        await closeOpenedLog(false);
        await loadLogbook();
        await selectFlight(imported[imported.length - 1]);
      }
    }
  }

  async function openLogFileDialog() {
    if (!canOpenLogFile || blackboxImporting) return;
    try {
      const selected = await open({
        multiple: true,
        filters: [{ name: $t('logbook.allLogsFilter'), extensions: anyCase(LOG_OPEN_EXTS) }],
      });
      if (!selected) return;
      await openLogFiles(Array.isArray(selected) ? selected : [selected]);
    } catch (e) {
      errorMsg = String(e);
    }
  }

  /** Route one log file to the right importer by the extension of its real name (`fileName`; a mobile
   *  document URI need not contain it). Single source of truth for the import button and drag-drop. */
  async function dispatchImport(filePath: string, fileName: string) {
    const ext = fileName.split('.').pop()?.toLowerCase() ?? '';
    if (ext === 'bin') {
      await performArdupilotImport(filePath, false); // ArduPilot DataFlash
    } else if (ext === 'ulg') {
      await performUlogImport(filePath, false); // PX4 ULog
    } else if (ext === 'kflight') {
      await performKflightImport(filePath); // KiteGC exchange file
    } else if (ext === 'rawmsp' || ext === 'tlog') {
      await performRawImport(filePath); // raw serial log (ADR-049)
    } else {
      await performBlackboxImport(filePath, fileName); // INAV Blackbox text (.txt/.bbl/.bfl)
    }
  }

  /** A Configurator flash download holds one log per arm/disarm cycle, and `blackbox_decode --stdout`
   *  refuses it without `--index`: import every log as its own flight (a single-log file passes no index).
   *  Failures are collected and reported with the count at the end. */
  async function performBlackboxImport(filePath: string, fileName: string) {
    const logCount = await logbookCtrl.countBlackboxLogs(filePath);
    if (logCount <= 1) {
      await performImport(filePath, undefined, false);
      return;
    }
    const answer = await showDialog({
      title: $t('logbook.multiLogTitle'),
      message: $t('logbook.multiLogMessage', { values: { count: logCount } }),
      buttons: [{ label: $t('logbook.multiLogImportAll'), value: 'all', primary: true }],
    });
    if (answer !== 'all') return;
    let imported = 0;
    let skipped = 0;
    const failures: string[] = [];
    for (let index = 0; index < logCount; index++) {
      try {
        if ((await performImport(filePath, index, false)) === 'imported') imported++;
        else skipped++;
      } catch (e) {
        failures.push(multiLogFailure(index + 1, String(e)));
      }
    }
    if (failures.length === 0) return;
    const lines = [$t('logbook.multiLogSummary', { values: { imported, total: logCount } })];
    if (skipped > 0) lines.push($t('logbook.multiLogSkipped', { values: { count: skipped } }));
    lines.push('', $t('logbook.multiLogFailedHeader', { values: { count: failures.length } }), ...failures);
    await showInfo($t('logbook.multiLogSummaryTitle', { values: { file: fileName } }), lines.join('\n'));
  }

  /** One failed log of a multi-log file for a summary, numbered once through the locale. */
  function multiLogFailure(logNumber: number, error: string): string {
    const reason = stripLogNumber(error, logNumber);
    return $t('logbook.multiLogFailedItem', { values: { n: logNumber, reason } });
  }

  async function performRawImport(filePath: string) {
    const result = await logbookCtrl.importRaw(filePath, flightLogDbPath);
    if (result.flightIds.length > 0) {
      await afterRealImport(result.flightIds[result.flightIds.length - 1]);
    } else {
      await loadLogbook();
    }
  }

  async function performKflightImport(filePath: string) {
    const dbPath = flightLogDbPath;
    const libraryIds = async () => new Set((await missionDbList(dbPath)).map((m) => m.id));
    const before = await libraryIds().catch(() => null);
    const result = await withImportProgress(dbTransferUi, () =>
      logbookCtrl.importFromKflight(filePath, dbPath));
    // A file written under an older hash rule: its mission rows join the entries the library already holds.
    // Not awaited: an INAV row may wait for a terrain tile.
    void (async () => {
      const added = before ? new Set([...(await libraryIds())].filter((id) => !before.has(id))) : undefined;
      await rehashLibraryMissions(dbPath, added);
    })().catch((e) => console.warn('[mission] re-hash after the .kflight import failed', e));
    await loadLogbook();
    let msg = $t('logbook.importKflightResult', {
      values: { imported: result.imported, skipped: result.skipped },
    });
    if (result.newer_format) msg += '\n\n' + $t('logbook.importKflightNewer');
    if (result.errors.length > 0) msg += '\n' + result.errors.join('\n');
    const videos = await offerVideoImport(dbTransferUi, filePath, result.imported_ids, flightLogDbPath);
    if (videos) msg += '\n' + videos;
    await showInfo($t('logbook.importKflightTitle'), msg);
  }

  function baseName(p: string): string {
    return p.split(/[\\/]/).pop() ?? p;
  }

  /** Only the legacy switch (`KITE_BLACKBOX_LEGACY=1`) needs the external `blackbox_decode`; offer to fetch
   *  it when missing, with progress on the import bar. Returns true when the import can go ahead. */
  async function ensureBlackboxDecoder(): Promise<boolean> {
    if (isMobile) return true; // the legacy switch is a desktop environment variable
    try {
      if (!(await blackboxLegacyMode())) return true;
    } catch {
      return true; // the probe cannot tell → the default, built-in decoder
    }
    try {
      if (await blackboxDecoderAvailable()) return true;
    } catch {
      // Availability probe failed — fall through to the offer; the download surfaces a real error.
    }
    const answer = await showDialog({
      title: $t('logbook.decoderMissingTitle'),
      message: $t('logbook.decoderMissingMsg'),
      buttons: [{ label: $t('logbook.decoderDownload'), value: 'download', primary: true }],
    });
    if (answer !== 'download') return false;
    blackboxImporting = true; // drives the progress bar; the backend emits decoder-download progress
    try {
      await downloadBlackboxDecode();
      return true;
    } catch (e) {
      errorMsg = $t('logbook.decoderDownloadFailed', { values: { error: String(e) } });
      return false;
    } finally {
      blackboxImporting = false;
      blackboxImportProgress = null;
    }
  }

  /** The INAV blackbox formats. Like everything else the importer accepts (.kflight archives, .rawmsp,
   *  .tlog, ArduPilot .bin, PX4 .ulg) they are parsed in-process by the Rust backend; only the legacy
   *  switch (`KITE_BLACKBOX_LEGACY=1`) sends them through the external `blackbox_decode`. */
  const BLACKBOX_EXTS = /\.(txt|bbl|bfl)$/i;

  /** Import a batch of files, isolating each so one bad/corrupt/non-log file doesn't abort the rest;
   *  failures (with the per-importer reason) are collected and surfaced together. */
  async function importFiles(files: string[]) {
    // Routed by the real name: a mobile document URI need not contain it.
    const picked = isMobile
      ? await Promise.all(files.map(async (path) => ({ path, name: await pickedFileName(path).catch(() => baseName(path)) })))
      : files.map((path) => ({ path, name: baseName(path) }));
    const failures: string[] = [];
    const importable = picked.filter((p) => {
      // The mobile picker cannot filter by these extensions, so anything can arrive.
      if (!isMobile || isImportableLog(p.name)) return true;
      failures.push(`${p.name}: ${$t('logbook.importUnsupportedFile', { values: { formats: LOG_IMPORT_EXTS.map((e) => `.${e}`).join(' ') } })}`);
      return false;
    });
    // INAV blackbox text logs (.txt/.bbl/.bfl): in legacy mode they need blackbox_decode — ensure it
    // once before the batch (a no-op with the built-in decoder and on mobile).
    if (importable.some((p) => BLACKBOX_EXTS.test(p.name)) && !(await ensureBlackboxDecoder())) {
      return;
    }
    blackboxImporting = true;
    for (const { path, name } of importable) {
      try {
        await dispatchImport(path, name);
      } catch (e) {
        failures.push(`${name}: ${String(e)}`);
      }
    }
    if (isMobile) for (const p of picked) void releasePickedFile(p.path).catch(() => {});
    blackboxImporting = false;
    blackboxImportProgress = null;
    if (failures.length > 0) {
      errorMsg = $t('logbook.importErrors', { values: { errors: failures.join('\n') } });
    }
  }

  /** One import action: pick any supported log file(s); the importer is chosen per file by extension.
   *  Mobile pickers get no filter: they map extensions to MIME types, and the log formats have none,
   *  so a filter with `txt` would hide `.bbl` / `.tlog` (the name is checked after the pick instead). */
  async function importFlightLog() {
    if (blackboxImporting) return;
    let files: string[];
    try {
      const selected = await open({
        multiple: true,
        filters: isMobile ? undefined : [
          {
            name: $t('logbook.allLogsFilter'),
            extensions: anyCase(LOG_IMPORT_EXTS),
          },
        ],
      });
      if (!selected) return;
      files = Array.isArray(selected) ? selected : [selected];
    } catch (e) {
      errorMsg = String(e);
      return;
    }
    if (files.length === 0) return;
    await importFiles(files);
  }

  async function importDroppedFiles(paths: string[]) {
    // Guard against concurrent imports (drag-drop can fire multiple times on Windows)
    if (blackboxImporting) {
      console.warn('[IMPORT] Skipping — import already in progress');
      return;
    }

    console.log('[IMPORT] importDroppedFiles called with', paths.length, 'files');

    const supported = paths.filter(isImportableLog);
    if (supported.length === 0) return;
    await importFiles(supported);
  }

  /** A dropped library mission goes onto the map only when the map is empty (both editors) and, with a
   *  vehicle connected, only when it is that vehicle's system. Returns the system to show it in, or null. */
  function mapSystemForDrop(m: LibraryMission): 'inav' | 'ardupilot' | 'px4' | null {
    if (!editorFor('inav').isEmpty('all') || !editorFor('ardupilot').isEmpty('all')) return null;
    const target = systemOfFormat(m.format);
    if (get(autopilotSystem) === target) return target;
    return get(autopilotLocked) ? null : target;
  }

  /** `.kmission` files dropped on the window: all go into the library; with `showOnMap` the first one
   *  `mapSystemForDrop` admits is also shown on the map. */
  async function importDroppedLibraryMissions(paths: string[], showOnMap: boolean): Promise<void> {
    let added = 0;
    let known = 0;
    let shown = !showOnMap;
    for (const path of paths) {
      try {
        const res = await importMissionFile(path, flightLogDbPath, showDialog, (key) => $t(key));
        if (!res) continue;
        if (res.added) {
          added++;
          void missionDbGeocode(res.id, $locale ?? 'en', flightLogDbPath)
            .then(() => missionLibraryRevision.update((n) => n + 1))
            .catch(() => {});
        } else {
          known++;
        }
        // Not a failed import when only the map step fails: the entry is in the library.
        if (!shown) shown = await showLibraryMissionOnMap(res.id).catch(() => false);
      } catch (e) {
        errorMsg = $t('mission.importFailed', { values: { error: String(e) } });
      }
    }
    if (added + known === 0 || (showOnMap && shown && paths.length === 1)) return;
    await showInfo(
      $t('missionMgr.title'),
      $t('missionMgr.importedCount', { values: { added: String(added), known: String(known) } }),
    );
  }

  async function showLibraryMissionOnMap(id: number): Promise<boolean> {
    const m = await missionDbGet(id, flightLogDbPath);
    const system = m ? mapSystemForDrop(m) : null;
    if (!m || !system) return false;
    if (get(autopilotSystem) !== system) setAutopilotSystem(system);
    if (get(autopilotSystem) !== system) return false;
    return loadLibraryRowToMap(m);
  }

  /** An FC that connected while the replace question was open locks the system: said, not silent. */
  function switchForDrop(system: 'inav' | 'ardupilot' | 'px4'): boolean {
    if (switchAutopilotSystem(system)) return true;
    // A connect that asks about the map's mission itself is no lock to report.
    if (get(pendingSystemSwitch)?.trigger !== 'connection') errorMsg = $t('missionMgr.systemLocked');
    return false;
  }

  /** Import a mission file dropped anywhere — only via Tauri's native drag-drop event (with dragDropEnabled
   *  the WebView gets no DOM drop events). .mission → INAV, .plan/.waypoints → ArduPilot/PX4 (.txt is the
   *  logbook's); switches the editor family ('keep') unless a connected FC locks it, which reports instead. */
  async function importDroppedMission(path: string): Promise<void> {
    console.log('[IMPORT] mission file dropped:', path);
    try {
      if (/\.mission$/i.test(path)) {
        const file = await missionReadFile(path);
        if (get(autopilotSystem) !== 'inav' && get(autopilotLocked)) { errorMsg = $t('missionMgr.systemLocked'); return; }
        await loadInavFileToMap(path, { file }, () => switchForDrop('inav'));
      } else {
        const content = await invoke<string>('read_text_file', { path });
        const file = parseArduMissionFile(content, /\.plan$/i.test(path) ? 'plan' : 'waypoints');
        if (get(autopilotSystem) === 'inav' && get(autopilotLocked)) { errorMsg = $t('missionMgr.systemLocked'); return; }
        // ArduPilot and PX4 share the editor: only a drop onto INAV switches.
        await loadMavFileToMap(file, undefined, () => get(autopilotSystem) !== 'inav' || switchForDrop(file.system));
      }
    } catch (e) {
      errorMsg = $t('mission.importFailed', { values: { error: String(e) } });
    }
  }

  /** Bumped per layer drop: the Airspace Manager keeps its layer view after one. */
  let layerDrops = $state(0);

  /** On the Airspace Manager every layer file is imported; anywhere else the first one is shown temporarily. */
  async function importDroppedLayers(paths: string[], onPanel: boolean): Promise<void> {
    // The panel can still be on screen with its tab gone from the rail; the drag offered no import then.
    onPanel &&= tabs.some((t) => t.id === 'airspace');
    // Layers are operated in the Airspace Manager only: without it a shown layer could not be removed again.
    if (!airspaceSettings.enabled) {
      const ans = await confirmDialog.show({
        title: $t('mapLayers.needsManagerTitle'),
        message: $t('mapLayers.needsManagerMsg'),
        buttons: [{ label: $t('mapLayers.needsManagerConfirm'), value: 'enable' }],
      });
      if (ans !== 'enable') return;
      applySettingsPatch({ airspace: { ...get(settings).airspace, enabled: true } });
      showTab('airspace');
      // The panel must be mounted before the drop counter moves, or it opens in its list view.
      await tick();
    }
    layerDrops++;
    if (!onPanel) {
      const mode = await askTempLayerMode(showDialog, (k) => $t(k));
      if (!mode) return;
      try { await openTempLayer(paths[0], mode === 'add'); } catch (e) { errorMsg = $t('mapLayers.openFailed', { values: { error: String(e) } }); }
      return;
    }
    const failures: string[] = [];
    for (const path of paths) {
      try { await importLayer(path); } catch (e) { failures.push(`${baseName(path)}: ${String(e)}`); }
    }
    if (failures.length) errorMsg = $t('mapLayers.importFailed', { values: { error: failures.join('\n') } });
  }

  function routeDrop(plan: DropPlan, onPanel: boolean): void {
    // `.kmission` files all go into the library; a plain mission file in the same drop keeps the map for itself.
    if (plan.kind === 'library') {
      const missionFile = plan.mission;
      void importDroppedLibraryMissions(plan.library, !missionFile)
        .then(() => (missionFile ? importDroppedMission(missionFile) : undefined));
    } else if (plan.kind === 'mission' && plan.mission) {
      void importDroppedMission(plan.mission);
    } else if (plan.kind === 'layer') {
      void importDroppedLayers(plan.layers, onPanel);
    } else if (onPanel) { // logs: on the Logbook panel → import; anywhere else → open for replay
      importDroppedFiles(plan.paths);
    } else if (canOpenLogFile && plan.paths.some(isOpenableLog)) {
      void openLogFiles(plan.paths);
    }
  }

  // Panel state a file drag changes and a drag that leaves without a drop puts back.
  interface PanelSnapshot {
    navPanelOpen: boolean; activeTab: string; panelHidden: boolean; terrainOpen: boolean;
    logbookMinimized: boolean; editMode: boolean; arduEditMode: boolean;
  }

  function restorePanels(s: PanelSnapshot): void {
    const resize = s.navPanelOpen !== navPanelOpen;
    navPanelOpen = s.navPanelOpen;
    activeTab = s.activeTab;
    panelHidden = s.panelHidden;
    logbookMinimized = s.logbookMinimized;
    settings.patch({ activeTab, navPanelOpen });
    if (s.terrainOpen) patchTerrainAnalysis({ open: true });
    // Leaving the mission tab ended them; activeTab is already back, so they stay on. Only the editor on screen:
    // the system may have changed during the drag (a connect).
    const inavNow = get(autopilotSystem) === 'inav';
    if (s.editMode && inavNow) editMode.set(true);
    if (s.arduEditMode && !inavNow) arduEditMode.set(true);
    if (resize) setTimeout(() => window.dispatchEvent(new Event("resize")), 320);
  }

  const fileDrop = new FileDropController<PanelSnapshot>({
    zonesEnabled: () => !isMobile,
    context: () => ({
      canImportLog: flightLoggingEnabled && !blackboxImporting,
      canOpenLog: canOpenLogFile && connStatus !== 'connected' && !blackboxImporting,
      layerPanel: tabs.some((t) => t.id === 'airspace'),
    }),
    activeTab: () => activeTab,
    snapshot: () => ({
      navPanelOpen, activeTab, panelHidden, terrainOpen, logbookMinimized,
      editMode: get(editMode), arduEditMode: get(arduEditMode),
    }),
    showTab,
    restore: restorePanels,
    route: routeDrop,
  });

  async function exportFlightsToKflight(flightIds: number[]) {
    if (flightIds.length === 0) return;
    try {
      const allIds = new Set(flightIds);
      for (const id of flightIds) {
        const summary = flightSummaries.find((f) => f.id === id);
        if (summary?.linked_flight_id) allIds.add(summary.linked_flight_id);
      }
      const exportIds = [...allIds];

      // One flight (with its linked partner): named after it; several: after their number.
      const named = flightSummaries.find((f) => f.id === flightIds[0]);
      const stem = flightIds.length === 1 && named ? flightFileStem(named) : `Flights_${exportIds.length}`;
      let count = 0;
      const outputPath = await exportFile({
        name: `${stem}.kflight`,
        filters: [{ name: $t('logbook.kflightFileFilter'), extensions: ['kflight'] }],
        write: async (path) => {
          count = await withExportProgress(dbTransferUi, $t('logbook.exportBusyTitle'), exportIds.length, () =>
            logbookCtrl.exportSelectedFlights(exportIds, path, flightLogDbPath));
        },
      });
      if (!outputPath) return;
      // The share sheet is the confirmation on mobile; a dialog under it would only be in the way.
      if (sharesExports) return;
      const videos = await offerVideoExport(dbTransferUi, exportIds, outputPath, flightLogDbPath);
      const done = $t('logbook.exportSuccess', { values: { count } });
      await showInfo($t('logbook.exportTitle'), videos ? `${done}\n${videos}` : done);
    } catch (e) {
      errorMsg = String(e);
    }
  }

  async function exportBlackbox() {
    if (!selectedFlightId || !selectedFlight) return;
    const src = selectedFlight.source;
    if (src !== 'blackbox' && src !== 'both') return;
    try {
      const orig = blackboxFileInfo?.filename ?? '';
      const dot = orig.lastIndexOf('.');
      const ext = (dot > 0 ? orig.slice(dot + 1) : 'log').toLowerCase();
      const base = flightFileStem(selectedFlight);
      const flightId = selectedFlightId;
      const outputPath = await exportFile({
        name: `${base}.${ext}`,
        filters: [{ name: $t('logbook.blackboxFileFilter'), extensions: [ext] }],
        write: (path) => logbookCtrl.exportBlackbox(flightId, path, activeDbPath),
      });
      if (!outputPath || sharesExports) return;
      const savedName = outputPath.split(/[\\/]/).pop() ?? `${base}.${ext}`;
      await showInfo($t('logbook.exportBlackboxTitle'), $t('logbook.exportBlackboxSuccess', { values: { filename: savedName } }));
    } catch (e) {
      errorMsg = String(e);
    }
  }

  // The selected flight's stored original blackbox file (filename + size), or null. Accurate BLOB
  // presence (not just the source proxy — goes null after the file is deleted). Gates export + delete
  // and supplies the size shown inline next to the Source line.
  let blackboxFileInfo = $state<logbookCtrl.BlackboxFileInfo | null>(null);
  $effect(() => {
    const id = selectedFlightId;
    const src = selectedFlight?.source;
    if (id && (src === 'blackbox' || src === 'both')) {
      logbookCtrl
        .getBlackboxInfo(id, activeDbPath)
        .then((v) => (blackboxFileInfo = v))
        .catch(() => (blackboxFileInfo = null));
    } else {
      blackboxFileInfo = null;
    }
  });

  async function deleteBlackbox() {
    if (!selectedFlightId || !selectedFlight || !blackboxFileInfo) return;
    const value = await showDialog({
      title: $t('logbook.deleteBlackboxTitle'),
      message: $t('logbook.deleteBlackboxWarning'),
      buttons: [{ label: $t('logbook.deleteBlackboxConfirm'), value: 'delete', danger: true }],
    });
    if (value !== 'delete' || !selectedFlightId) return;
    try {
      const filename = await logbookCtrl.deleteBlackbox(selectedFlightId, flightLogDbPath);
      blackboxFileInfo = null;
      await showInfo(
        $t('logbook.deleteBlackboxTitle'),
        $t('logbook.deleteBlackboxSuccess', { values: { filename: filename ?? '' } }),
      );
    } catch (e) {
      errorMsg = String(e);
    }
  }

  async function compactDb() {
    if (dbCompacting) return;
    // An import writes to the same database in batches; a compact in between would lock it out.
    if (blackboxImporting) {
      errorMsg = $t('settings.compactDbBusyImport');
      return;
    }
    dbCompacting = true;
    let stats: Awaited<ReturnType<typeof logbookCtrl.compactDb>>;
    try {
      stats = await logbookCtrl.compactDb(flightLogDbPath);
    } catch (e) {
      // `compact-recording:` / `compact-running:` are stable markers of flightlog_compact_db.
      const msg = String(e);
      if (msg.includes('compact-recording:')) errorMsg = $t('settings.compactDbBusyRecording');
      else if (msg.includes('compact-running:')) errorMsg = $t('settings.compactDbBusyRunning');
      else errorMsg = msg;
      return;
    } finally {
      dbCompacting = false;
    }
    const mb = (bytes: number) => `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
    const freed = Math.max(0, stats.size_before - stats.size_after);
    await showInfo(
      $t('settings.compactDb'),
      [
        $t('settings.compactDbDone', { values: { size: mb(stats.size_after) } }),
        $t('settings.compactDbFreed', { values: { freed: mb(freed) } }),
      ].join('\n'),
    );
  }

  const TRACK_FORMATS = [
    { name: 'KMZ (Google Earth)', extensions: ['kmz'] },
    { name: 'KML (Google Earth)', extensions: ['kml'] },
    { name: 'GPX (GPS Exchange)', extensions: ['gpx'] },
    { name: 'CSV (Spreadsheet)', extensions: ['csv'] },
  ];

  async function exportTrack() {
    if (!selectedFlightId || !selectedFlight) return;
    const flight = selectedFlight;
    const kmlExtras = () => buildTrackKmlExtras(flight, activeDbPath, warnAltitudeM, interfaceSettings);
    // A temporary layer can only be switched or cleared in the Airspace Manager.
    if (airspaceSettings.enabled) {
      const flightId = selectedFlightId;
      const hasTemp = hasTempLayer();
      const where = await showDialog({
        title: $t('logbook.exportTrack'),
        message: $t('mapLayers.trackWhere'),
        buttons: [
          { label: $t('mapLayers.trackToFile'), value: 'file' },
          hasTemp
            ? { label: $t('mapLayers.trackReplaceLayer'), value: 'replace', warning: true }
            : { label: $t('mapLayers.trackToLayer'), value: 'replace', primary: true },
          ...(hasTemp ? [{ label: $t('mapLayers.trackAddLayer'), value: 'add', primary: true }] : []),
        ],
      });
      if (where == null) return;
      if (where !== 'file') {
        try {
          await flightToTempLayer(flightId, activeDbPath, where === 'add', await kmlExtras());
        } catch (e) {
          errorMsg = $t('mapLayers.trackFailed', { values: { error: String(e) } });
          return;
        }
        await showInfo($t('mapLayers.trackOnMapTitle'), $t('mapLayers.trackOnMapMsg'));
        return;
      }
    }
    try {
      // The backend tells the format from the extension. Desktop picks it in the save dialog; with the
      // share sheet there is no such dialog, so it is asked for here.
      let filters = TRACK_FORMATS;
      if (sharesExports) {
        const ext = await showDialog({
          title: $t('logbook.exportTrack'),
          message: $t('logbook.exportTrackFormat'),
          buttons: TRACK_FORMATS.map((f) => ({ label: f.extensions[0].toUpperCase(), value: f.extensions[0] })),
        });
        if (ext == null) return;
        filters = TRACK_FORMATS.filter((f) => f.extensions[0] === ext);
      }
      const flightId = selectedFlightId;
      const outputPath = await exportFile({
        name: `${flightFileStem(selectedFlight)}.${filters[0].extensions[0]}`,
        filters,
        write: async (path) =>
          logbookCtrl.exportTrack(flightId, path, activeDbPath, /\.km[lz]$/i.test(path) ? await kmlExtras() : undefined),
      });
      if (!outputPath || sharesExports) return;
      await showInfo($t('logbook.exportTrackTitle'), $t('logbook.exportTrackSuccess'));
    } catch (e) {
      errorMsg = String(e);
    }
  }


  /** Import one INAV Blackbox log. Resolves 'skipped' when the user declined a duplicate, 'imported'
   *  otherwise; a failed import rejects. */
  async function performImport(
    filePath: string,
    logIndex: number | undefined,
    forceImport: boolean,
  ): Promise<'imported' | 'skipped'> {
    const result = await logbookCtrl.importBlackbox(filePath, flightLogDbPath, logIndex, forceImport, $locale ?? 'en');
    
    if (result.type === 'duplicate') {
      const answer = await showDialog({
        title: $t('logbook.duplicateTitle'),
        message: $t('logbook.duplicateMessage', {
          values: {
            craft: result.duplicate_craft_name,
            time: new Date(result.duplicate_start_time).toLocaleString(),
          },
        }),
        buttons: [{ label: $t('logbook.importAnyway'), value: 'force', danger: true }],
      });
      
      if (answer === 'force') {
        return performImport(filePath, logIndex, true);
      }
      return 'skipped';
    } else {
      if (result.type === 'success_linkable') {
        const answer = await showDialog({
          title: $t('logbook.linkableTitle'),
          message: $t('logbook.linkableFound', { values: { id: result.linkable_flight_id } }),
          buttons: [{ label: $t('logbook.linkYes'), value: 'link', primary: true }],
        });
        if (answer === 'link') {
          // The flight is stored already: a failed link is reported, the import still counts.
          try {
            await logbookCtrl.linkFlights(result.flight_id, result.linkable_flight_id, flightLogDbPath);
          } catch (e) {
            errorMsg = $t('logbook.linkFailed', { values: { id: result.linkable_flight_id, error: String(e) } });
          }
        }
      }
      await afterRealImport(result.flight_id);
      return 'imported';
    }
  }

  /** Shared import flow for the self-describing binary flash logs (ArduPilot .bin, PX4 .ulg):
   *  duplicate-confirm -> force re-run, then offer linking against a live recording. */
  async function performBinaryLogImport(
    filePath: string,
    forceImport: boolean,
    importer: (fp: string, force: boolean) => Promise<BlackboxImportStatus>,
  ) {
    const result = await importer(filePath, forceImport);
    
    if (result.type === 'duplicate') {
      const answer = await showDialog({
        title: $t('logbook.duplicateTitle'),
        message: $t('logbook.duplicateMessage', {
          values: {
            craft: result.duplicate_craft_name,
            time: new Date(result.duplicate_start_time).toLocaleString(),
          },
        }),
        buttons: [{ label: $t('logbook.importAnyway'), value: 'force', danger: true }],
      });
      
      if (answer === 'force') {
        await performBinaryLogImport(filePath, true, importer);
      }
    } else {
      if (result.type === 'success_linkable') {
        const answer = await showDialog({
          title: $t('logbook.linkableTitle'),
          message: $t('logbook.linkableFound', { values: { id: result.linkable_flight_id } }),
          buttons: [{ label: $t('logbook.linkYes'), value: 'link', primary: true }],
        });
        if (answer === 'link') {
          await logbookCtrl.linkFlights(result.flight_id, result.linkable_flight_id, flightLogDbPath);
        }
      }
      await afterRealImport(result.flight_id);
    }
  }

  async function performArdupilotImport(filePath: string, forceImport: boolean) {
    await performBinaryLogImport(filePath, forceImport, (fp, force) =>
      logbookCtrl.importArdupilot(fp, flightLogDbPath, force, $locale ?? 'en'));
  }

  async function performUlogImport(filePath: string, forceImport: boolean) {
    await performBinaryLogImport(filePath, forceImport, (fp, force) =>
      logbookCtrl.importUlog(fp, flightLogDbPath, force, $locale ?? 'en'));
  }

  // Counts heights that arrived after their track was shown (terrain download): the 3D replay redraws.
  let trackHeightsRev = $state(0);

  /** The records are `$state` proxies by now: the heights go in through them, to whichever shown track they belong. */
  function lateTrackHeights(flightId: number, heights: TrackHeightList) {
    const track = [selectedFlightTrack, linkedPartnerTrack].find(
      (t) => t.length === heights.length && t[0]?.flight_id === flightId,
    );
    if (!track) return;
    applyTrackHeights(track, heights);
    if (track === activeReplayTrack) trackHeightsRev++;
  }

  async function selectFlight(flightId: number) {
    selectedFlightId = flightId;
    const data = await logbookCtrl.selectFlightData(flightId, activeDbPath, $locale ?? 'en', lateTrackHeights);
    // The location / weather lookup inside can take a moment — another flight may be selected by now.
    if (selectedFlightId !== flightId) return;
    selectedFlight = data.flight;
    selectedFlightTrack = data.track;
    selectedFlightAltRelative = data.altRelative;
    selectedFlightTrackCount = data.trackCount;
    selectedFlightNotes = data.notes;
    weatherTempC = weatherTempDisplayFromC(data.weatherTempC, interfaceSettings);
    weatherWindMs = weatherWindDisplayFromMs(data.weatherWindMs, interfaceSettings);
    weatherWindDir = data.weatherWindDir;
    weatherDesc = canonicalWeatherDescription(data.weatherDesc);
    weatherEditing = false;
    replaySource = 'live';
    linkedPartnerTrack = [];
    resetPlayback();
    resetHires(true); // a different flight's cache is stale — drop it

    // While connected, selecting a logbook entry shows DETAILS ONLY — nothing goes onto the map, so the live
    // FC mission/home stay authoritative. A flight's mission flies via its linked-mission chip → Mission Manager.
    if (connStatus === 'connected') {
      replayWpTotal.set(null);
      await loadLogbook();
      return;
    }

    // The replay's "track this mission?" question waits for the linked mission: asked before it is on the
    // map, it would be about the mission the previous screen left there.
    linkedMissionPending = flightId;
    if (data.hasGpsData) playbackActive = true;

    // Replay WP total (X in WP N/X): the linked library mission's count (it is loaded onto the map for the
    // overlay + active-WP highlight), else the Blackbox-header count, else null.
    replayWpTotal.set(null);
    try {
      const linked = await missionDbForFlight(flightId, activeDbPath);
      if (selectedFlightId !== flightId) return;
      if (linked) {
        try {
          // The mission layer follows the active system; the switch keeps the other editor's mission. Not for a
          // flight deselected while the replace question was open.
          const loaded = await loadLibraryRowToMap(
            linked,
            () => selectedFlightId === flightId && (switchAutopilotSystem(systemOfFormat(linked.format)), true),
            { replay: true, dbPath: activeDbPath },
          );
          // The mission kept on the map is not this flight's: no "track this mission?" question after it.
          if (!loaded && selectedFlightId === flightId) replayAskedFlightId = flightId;
        } catch (e) {
          console.warn('[replay] failed to load linked mission', e);
        }
        replayWpTotal.set(linked.wp_count);
      } else {
        replayWpTotal.set(await flightLoggedWpCount(flightId, activeDbPath));
      }
    } catch {
      replayWpTotal.set(null);
    } finally {
      if (linkedMissionPending === flightId) linkedMissionPending = null;
    }

    // Pre-load linked partner track for source switching
    if (data.flight?.linked_flight_id) {
      const partnerTrack = await logbookCtrl.getPartnerTrack(data.flight.linked_flight_id, activeDbPath, lateTrackHeights);
      if (selectedFlightId !== flightId) return;
      linkedPartnerTrack = partnerTrack;
    }

    // Hi-res availability: an archived original log in a parseable format (partner fallback
    // included, so a linked REC flight still finds the BBX blob).
    try {
      const info = await hiresInfo(flightId, activeDbPath);
      if (selectedFlightId !== flightId) return;
      hiresAvailable = info.available;
      hiresCachePath = info.cache_path;
      if (info.cache_path) { hiresOwnerFlightId = flightId; hiresOwnerDbPath = activeDbPath; }
      // The cache is roughly 5–6× the archived log (measured on real INAV blackbox CSV decodes).
      hiresEstimateBytes = info.blob_size_bytes != null ? info.blob_size_bytes * 6 : null;
    } catch (e) {
      console.warn('[hires] info failed', e);
      hiresAvailable = false;
    }

    // Set home position for replay (used by HomeWidget)
    if (data.flight?.start_lat != null && data.flight?.start_lon != null) {
      homePosition.set({ lat: data.flight.start_lat, lon: data.flight.start_lon, alt: 0, set: true, source: 'replay' });
    }

    await loadLogbook();
  }

  function switchReplaySource(source: 'live' | 'blackbox') {
    if (source === replaySource) return;
    replaySource = source;
    // Hi-res rows share the blackbox track's clock — on the live track they would be misaligned,
    // so switching to REC turns hi-res off (the cache file stays for a later re-enable).
    if (source === 'live' && hiresActive) {
      hiresActive = false;
      hiresSamplePoint = null;
    }
    resetPlayback();
    if (activeReplayTrack.length > 0) playbackActive = true;
  }

  // ── Hi-res replay (Dev-Docs active/HIRES_REPLAY.md) ──────────────────────────────────────

  /** Deactivate hi-res; `drop = true` also deletes the cache file (deselect/close). */
  function resetHires(drop: boolean) {
    hiresActive = false;
    hiresSamplePoint = null;
    hiresVirtualMs = null;
    if (drop) {
      if (hiresOwnerFlightId != null) void hiresDrop(hiresOwnerFlightId, hiresOwnerDbPath);
      hiresOwnerFlightId = null;
      hiresCachePath = null;
      hiresAvailable = false;
      hiresEstimateBytes = null;
    }
  }

  async function toggleHires(active: boolean) {
    if (!active) {
      // Toggle off: back to the 10 Hz samples; the cache file stays for an instant re-enable.
      if (!hiresActive) return;
      hiresActive = false;
      hiresSamplePoint = null;
      if (playbackPlaying) { stopPlayback(); startPlayback(); } // leave the rAF clock
      return;
    }
    if (hiresActive || hiresParsing || selectedFlightId == null) return;
    if (!hiresCachePath) {
      const fid = selectedFlightId; // guard against a flight switch while the parse runs
      const fidDb = activeDbPath;
      hiresParsing = true;
      hiresProgress = null;
      try {
        const out = await hiresParse(fid, fidDb);
        if (fid !== selectedFlightId) {
          void hiresDrop(fid, fidDb); // stale — the user moved on mid-parse
          return;
        }
        hiresCachePath = out.cache_path;
        hiresOwnerFlightId = fid;
        hiresOwnerDbPath = fidDb;
        console.log(`[hires] cache ready: ${out.rows} rows @ ${out.rate_hz.toFixed(0)} Hz, ${out.size_bytes} bytes`);
      } catch (e) {
        console.warn('[hires] parse failed', e);
        void showInfo($t('player.hiresFailedTitle'), String(e));
        return;
      } finally {
        hiresParsing = false;
        hiresProgress = null;
      }
    }
    hiresActive = true;
    if (playbackPlaying) { stopPlayback(); startPlayback(); } // switch the clock to rAF
  }

  // Per-tick sampler: pull the hi-res row nearest the playhead. Serialized — one IPC call in
  // flight, the latest requested timestamp wins (a slow query never queues up a backlog).
  let hiresFetchBusy = false;
  let hiresPendingTs: number | null = null;
  async function fetchHiresSample(ts: number) {
    if (hiresFetchBusy) {
      hiresPendingTs = ts;
      return;
    }
    hiresFetchBusy = true;
    try {
      const path = hiresCachePath;
      if (path) {
        const rec = await hiresSample(path, Math.round(ts));
        if (hiresActive) hiresSamplePoint = rec;
      }
    } catch (e) {
      console.warn('[hires] sample failed', e);
    } finally {
      hiresFetchBusy = false;
      if (hiresPendingTs != null) {
        const next = hiresPendingTs;
        hiresPendingTs = null;
        void fetchHiresSample(next);
      }
    }
  }

  // While hi-res is on: sample at the continuous clock when playing, at the scrub/seek position
  // otherwise. The write goes to hiresSamplePoint (not read here), so no effect self-loop.
  $effect(() => {
    if (!hiresActive) return;
    const ts = playbackPlaying ? hiresVirtualMs : playbackPoint?.timestamp_ms;
    if (ts != null) void fetchHiresSample(ts);
  });

  async function saveSelectedFlightNotes() {
    if (!selectedFlightId) return;
    selectedFlight = await logbookCtrl.saveNotes(selectedFlightId, selectedFlightNotes, flightLogDbPath);
    await loadLogbook();
  }

  async function saveSelectedFlightWeather() {
    if (!selectedFlightId) return;
    selectedFlight = await logbookCtrl.saveWeather(
      selectedFlightId,
      weatherTempCFromDisplay(weatherTempC, interfaceSettings),
      weatherWindMsFromDisplay(weatherWindMs, interfaceSettings),
      weatherWindDir,
      canonicalWeatherDescription(weatherDesc),
      flightLogDbPath,
    );
    // Keep editor/display values in selected UI units after save refresh
    weatherTempC = weatherTempDisplayFromC(selectedFlight?.weather_temp_c != null ? String(selectedFlight.weather_temp_c) : '', interfaceSettings);
    weatherWindMs = weatherWindDisplayFromMs(selectedFlight?.weather_wind_ms != null ? String(selectedFlight.weather_wind_ms) : '', interfaceSettings);
    weatherDesc = canonicalWeatherDescription(selectedFlight?.weather_desc ?? '');
    weatherEditing = false;
  }

  async function saveSelectedFlightCraftName(name: string) {
    if (!selectedFlightId) return;
    selectedFlight = await logbookCtrl.saveCraftName(selectedFlightId, name, flightLogDbPath);
    await loadLogbook();
  }

  async function saveSelectedFlightPilot(pilotName: string, pilotId: string) {
    if (!selectedFlightId) return;
    selectedFlight = await logbookCtrl.savePilot(selectedFlightId, pilotName, pilotId, flightLogDbPath);
  }

  async function saveSelectedFlightPlatformType(platformType: number) {
    if (!selectedFlightId) return;
    selectedFlight = await logbookCtrl.savePlatformType(selectedFlightId, platformType, flightLogDbPath);
    await loadLogbook();
  }

  async function removeSelectedFlight() {
    if (!selectedFlightId || !selectedFlight) return;

    let buttons: DialogButton[];
    if (selectedFlight.linked_flight_id) {
      buttons = [
        { label: $t('logbook.deleteLiveOnly'), value: 'live', danger: true },
        { label: $t('logbook.deleteBlackboxOnly'), value: 'blackbox', danger: true },
        { label: $t('logbook.deleteBoth'), value: 'both', danger: true },
      ];
    } else {
      buttons = [
        { label: $t('logbook.deleteFlight'), value: 'single', danger: true },
      ];
    }

    // If a battery is linked, offer to consolidate this flight's usage into the pack's
    // persistent totals before deleting (opt-in — otherwise its contribution just drops).
    const linkedPack = selectedFlight.battery_serial
      ? await batteryDbFindBySerial(selectedFlight.battery_serial, flightLogDbPath).catch(() => null)
      : null;

    const value = await showDialog({
      title: $t('logbook.deleteTitle'),
      message: $t('logbook.deleteWarning'),
      buttons,
      checkbox: linkedPack ? { label: $t('logbook.deleteConsolidateBattery') } : undefined,
    });
    if (!value || !selectedFlightId || !selectedFlight) return;
    const consolidateBattery = linkedPack != null && confirmDialog.checkboxResult();

    const flightId = selectedFlightId;
    const linkedId = selectedFlight.linked_flight_id;

    let idsToDelete: number[] = [];
    if (value === 'single' || value === 'both') {
      idsToDelete.push(flightId);
      if (linkedId) idsToDelete.push(linkedId);
    } else if (value === 'live') {
      // Delete the live flight (lower id = created first = live recording)
      const liveId = linkedId && linkedId < flightId ? linkedId : flightId;
      idsToDelete.push(liveId);
    } else if (value === 'blackbox') {
      // Delete the blackbox flight (higher id = imported after = blackbox)
      const bbxId = linkedId && linkedId > flightId ? linkedId : flightId;
      idsToDelete.push(bbxId);
    }

    // Not when only the live half of a pair goes: the flight stays, as its blackbox half.
    const removeVideos = value === 'live' ? null : await offerVideoDelete(dbTransferUi, idsToDelete, flightLogDbPath);
    const skips = consolidateBattery ? await consolidationSkips(idsToDelete) : null;
    for (const id of idsToDelete) {
      if (skips) await consolidateBatteryUsage(id, skips[id]);
      await logbookCtrl.removeFlight(id, flightLogDbPath);
    }
    await removeVideos?.();

    forgetSelectedFlight();
    await loadLogbook();
  }

  const serialsOf = (list: string | null | undefined) => (list ?? '').split(',').map((s) => s.trim()).filter(Boolean);

  /** Per flight of `ids` the packs it must not add in `consolidateBatteryUsage`; taken before the first
   *  delete, which ends the partner's link. A pack named by both records of a linked pair gets the pair
   *  once: only when both go, and from the record its lifetime counts (`countsForPair`). */
  async function consolidationSkips(ids: number[]): Promise<Record<number, Set<string>>> {
    const skips: Record<number, Set<string>> = {};
    for (const id of ids) {
      const f = await getFlight(id, flightLogDbPath).catch(() => null);
      if (!f?.linked_flight_id || !f.battery_serial) continue;
      const own = serialsOf(f.battery_serial);
      // An unreadable partner: rather nothing added than the flight twice.
      const partner = await getFlight(f.linked_flight_id, flightLogDbPath).catch(() => null);
      if (!partner) {
        skips[id] = new Set(own);
      } else if (!ids.includes(partner.id) || !countsForPair(f, partner)) {
        const theirs = serialsOf(partner.battery_serial);
        skips[id] = new Set(own.filter((s) => theirs.includes(s)));
      }
    }
    return skips;
  }

  /** Add a flight's battery usage to its packs' lifetime totals, except the packs in `skip` — done before
   *  the flight is deleted. */
  async function consolidateBatteryUsage(flightId: number, skip?: Set<string>) {
    const f = await getFlight(flightId, flightLogDbPath).catch(() => null);
    if (!f?.battery_serial) return;
    const mah = f.battery_used_mah ?? 0;
    // A flight on several packs lists their serials comma-separated; each pack gets the whole flight,
    // as the packs' own totals count it.
    for (const serial of serialsOf(f.battery_serial)) {
      if (skip?.has(serial)) continue;
      const pack = await batteryDbFindBySerial(serial, flightLogDbPath).catch(() => null);
      if (!pack) continue;
      const cycles = pack.capacity_mah ? mah / pack.capacity_mah : 0;
      await batteryDbAddUsage(pack.id, f.duration_sec ?? 0, mah, cycles, 0, flightLogDbPath);
    }
  }

  /** Delete exactly the ticked flights; a linked partner that is not ticked stays. */
  async function removeFlights(ids: number[]) {
    if (ids.length === 0) return;
    const count = String(ids.length);
    const value = await showDialog({
      title: $t('logbook.deleteManyTitle'),
      message: $t('logbook.deleteManyWarning', { values: { count } }),
      buttons: [{ label: $t('logbook.deleteManyConfirm', { values: { count } }), value: 'delete', danger: true }],
      checkbox: { label: $t('logbook.deleteManyConsolidate') },
    });
    if (value !== 'delete') return;
    const consolidateBattery = confirmDialog.checkboxResult();
    const removeVideos = await offerVideoDelete(dbTransferUi, ids, flightLogDbPath);
    const progress = (done: number) => {
      dbTransferNotice = {
        title: $t('logbook.deleteManyBusyTitle'),
        message: $t('settings.dbTransfer.flightsBusyMsg', { values: { done: String(done), total: count } }),
      };
    };
    try {
      // The open flight goes when it is deleted — or its partner, whose track and link it still shows.
      const partner = selectedFlight?.linked_flight_id ?? null;
      if (selectedFlightId != null && (ids.includes(selectedFlightId) || (partner != null && ids.includes(partner)))) forgetSelectedFlight();
      const skips = consolidateBattery ? await consolidationSkips(ids) : null;
      for (const [i, id] of ids.entries()) {
        progress(i);
        if (skips) await consolidateBatteryUsage(id, skips[id]);
        await logbookCtrl.removeFlight(id, flightLogDbPath);
      }
    } catch (e) {
      errorMsg = String(e);
    } finally {
      dbTransferNotice = null;
      await loadLogbook();
    }
    await removeVideos();
  }

  function forgetSelectedFlight() {
    resetPlayback();
    clearReplayHome();
    selectedFlight = null;
    selectedFlightTrack = [];
    selectedFlightId = null;
    selectedFlightTrackCount = 0;
    selectedFlightNotes = '';
    linkedPartnerTrack = [];
    weatherTempC = '';
    weatherWindMs = '';
    weatherWindDir = '';
    weatherDesc = '';
    weatherEditing = false;
  }

  async function loadInfo() {
    appVersion = await invoke("get_app_version");
    selectedPort = await refreshSerialPorts(selectedPort);
  }

  async function refreshPorts() {
    selectedPort = await refreshSerialPorts(selectedPort);
  }

  // ── Auto-discovery while disconnected ──
  // The kickoff is `untrack`ed: the effect tracks only the transport/status it gates on, never the
  // port/scan state it writes (self-trigger). Serial: ports enumerated every 1 s, diffed in refreshSerialPorts.
  $effect(() => {
    if (selectedTransport !== 'serial' || connStatus === 'connected' || connStatus === 'connecting') return;
    const id = setInterval(() => { void refreshPorts(); }, 1000);
    untrack(() => { void refreshPorts(); }); // immediate, then poll
    return () => clearInterval(id);
  });

  // BLE discovery is never held open: BlueZ emits a D-Bus signal per advertisement during CONTINUOUS
  // discovery, pegging dbus-daemon + bluetoothd. Each scan is a short WINDOW — on entering BLE and on each
  // dropdown open (onRescanBle); devices stream in via the `ble-device` event.
  let bleScanTimer: ReturnType<typeof setTimeout> | undefined;
  const BLE_SCAN_WINDOW_MS = 6000;
  function bleScanWindow() {
    if (selectedTransport !== 'ble' || connStatus === 'connected' || connStatus === 'connecting') return;
    clearTimeout(bleScanTimer);
    isBleScanning = true;
    void startBleScan(); // backend restarts any running session
    bleScanTimer = setTimeout(() => { isBleScanning = false; void stopBleScan(); }, BLE_SCAN_WINDOW_MS);
  }
  $effect(() => {
    if (selectedTransport !== 'ble' || connStatus === 'connected' || connStatus === 'connecting') return;
    untrack(() => { clearBleDevices(); bleScanWindow(); });
    return () => {
      clearTimeout(bleScanTimer);
      isBleScanning = false;
      void stopBleScan();
    };
  });

  function onVisibilityChange(): void {
    if (document.hidden) return;
    void resyncTrack();
    if (lostWhileHidden) {
      lostWhileHidden = false;
      if (connStatus === 'disconnected' && !isConnecting) void handleConnect();
    }
  }

  /** Pull the track points the backend buffered since our last one and merge them into the map
   *  trail and `liveTrack` — a no-op when nothing was missed. */
  async function resyncTrack(): Promise<void> {
    if (connStatus !== 'connected') return;
    const cur = get(liveTrack);
    const sinceMs = cur.length > 0 ? cur[cur.length - 1].timestamp_ms : 0;
    try {
      const res = await invoke<{ flight_start_ms: number; points: { lat: number; lon: number; alt_msl: number; mode: string; ts_ms: number }[] }>(
        'telemetry_track_since', { sinceMs },
      );
      if (res.points.length === 0) return;
      console.log(`[track] backfilled ${res.points.length} points after the page was hidden`);
      backfillLivePoints(
        res.points.map((p) => ({ lat: p.lat, lon: p.lon, alt_m: liveTrueMslOfGps(p.alt_msl), mode_primary: p.mode, timestamp_ms: p.ts_ms })),
        res.flight_start_ms,
      );
      mapRef?.appendTrailPoints?.(res.points.map((p) => ({ lat: p.lat, lon: p.lon, mode: p.mode })));
    } catch (e) {
      console.warn('[track] backfill failed', e);
    }
  }

  async function handleConnect() {
    if (connStatus === "connected") {
      // Disconnect while a flight is being recorded (armed) → confirm first and let the user decide
      // what happens to the in-progress recording (ADR-042) — we do NOT disconnect immediately.
      const tnow = get(telemetry);
      const armed = isArmed(tnow.armingFlags, tnow.lastUpdate);
      const recordingActive = flightLoggingEnabled && flightRecordingEnabled;
      if (armed && recordingActive) {
        const choice = await disconnectArmedDialog.show({
          durationSec: armStartMs ? Math.round((Date.now() - armStartMs) / 1000) : null,
        });
        if (choice === 'cancel') return;
        // The vehicle whose session gets stashed — read before the disconnect clears the active one.
        // Only a link's PRIMARY recorder parks a pending session (secondaries auto-commit), so a selected
        // secondary maps to its link's primary; an unknown active vehicle falls back to "the only one".
        const active = get(activeVehicleId);
        const ownerLink = active ? get(links).find((l) => l.linkId === parseVehicleId(active)?.link) : undefined;
        const vid = ownerLink?.primaryVehicleId ?? active;
        // Captured now, still connected and FC-synced, for a Save / Continue commit.
        endedMission = endedMissionFor(vid);
        try {
          await disconnectFC(selectedBaud); // backend stashes the active flight as the pending session
        } catch (e) {
          errorMsg = String(e);
          return;
        }
        try {
          if (choice === 'discard') {
            await flightlogDiscardPending(vid);
          } else if (choice === 'save') {
            const flightId = await commitPendingOrReportKept(vid);
            if (flightId !== null) {
              await linkEndedMission(flightId, false);
              void loadLogbook();
            }
          } else if (choice === 'continue') {
            if (await flightlogContinuePending(vid)) awaitingResumeReconnect = true;
          }
        } catch (e) {
          console.warn('[disconnect-armed] action failed', e);
        }
        errorMsg = "";
        return;
      }
      try {
        await disconnectFC(selectedBaud);
        errorMsg = "";
      } catch (e) {
        errorMsg = String(e);
      }
      return;
    }

    if (selectedTransport === 'serial' && !selectedPort) {
      errorMsg = $t('connection.noPortSelected');
      return;
    }
    if (selectedTransport === 'ble' && !selectedBleDevice) {
      errorMsg = $t('connection.noBleDeviceSelected');
      return;
    }

    // Stop the live BLE scan before connecting — the adapter can't scan and open a GATT link at once.
    if (selectedTransport === 'ble') await stopBleScan();

    isConnecting = true;
    errorMsg = "";
    connection.update((c) => ({ ...c, status: "connecting" }));
    // Not while other links are still up: their session keeps its messages.
    const droppedMessages = $vehicles.size === 0 ? clearStatusHistory() : null;
    settings.patch({ lastPort: selectedPort, lastBaud: selectedBaud, lastProtocol: selectedProtocol, lastTransport: selectedTransport, lastHost: tcpHost, lastTcpPort: tcpPort, lastPortIsAuto: portIsAuto, lastBleDevice: selectedBleDevice, flightLoggingEnabled, flightRecordingEnabled, flightLogDbPath, flightLogRawPath, flightLogRawEnabled, flightLogRawAlways });
    // Taken now: protocol, host and port stay editable while the link comes up.
    const netLink = { protocol: selectedProtocol, transport: selectedTransport, host: tcpHost, port: tcpPort };

    try {
      const fcInfo = await connectFC({
        protocolType: selectedProtocol,
        transportType: selectedTransport,
        port: selectedTransport === 'serial' ? selectedPort : undefined,
        baudRate: selectedTransport === 'serial' ? selectedBaud : undefined,
        // A blank host is this machine; `lastHost` above keeps what was typed, so it stays blank.
        host: (selectedTransport === 'tcp' || selectedTransport === 'udp') ? netHostOrLocal(tcpHost) : undefined,
        tcpPort: (selectedTransport === 'tcp' || selectedTransport === 'udp') ? tcpPort : undefined,
        bleDeviceId: selectedTransport === 'ble' ? selectedBleDevice : undefined,
        attitudeRateHz,
        positionRateHz,
        airspeedEnabled,
        windEnabled,
        mavlinkTelemetryLevel,
        flightLogEnabled: flightRecordingEnabled,
        flightLogDbEnabled: flightLoggingEnabled && flightRecordingEnabled,
        flightLogPath: flightLogDbPath,
        flightLogRawPath,
        flightLogRaw: flightRecordingEnabled && (!flightLoggingEnabled || flightLogRawEnabled),
        flightLogRawAlways: flightRecordingEnabled && flightLogRawAlways,
      });
      // Serial and BLE leave the history unchanged (withNetEntry).
      const tag = netTagOf(netLink.protocol, fcInfo.fc_variant);
      settings.update((s) => ({ ...s, netHistory: withNetEntry(s.netHistory, { ...netLink, tag }) }));
    } catch (e) {
      errorMsg = String(e);
      // Multi-vehicle: a failed attempt must not paint the UI "disconnected" while other links are up.
      const stillUp = await recoverBackendLinks().catch(() => false);
      if (!stillUp) {
        if (droppedMessages) restoreStatusHistory(droppedMessages);
        connection.set({ status: "error", protocolType: selectedProtocol, transportType: selectedTransport, port: "", baudRate: selectedBaud, errorMessage: String(e), fcInfo: null, mspTunnel: false });
      }
    } finally {
      isConnecting = false;
    }
  }

  async function initPage() {
    await startBleDeviceListener(); // live BLE discovery → bleDevices store
    void initTrainerHandover(showDialog);
    await loadInfo();
    // The `--fleet` launch flag → fleet UI on/off; then the once-per-run "only the first vehicle is
    // recorded" notice of a fleet session without group recording.
    void loadFleetMode().then(startFleetRecordingNotice);
    // Links the backend still holds (page reload / a UI state that drifted) → show them as connected.
    void recoverBackendLinks().catch((e) => {
      void invoke('log_frontend', { level: 'warn', area: 'ui', message: `recoverBackendLinks failed at start-up: ${e}` }).catch(() => {});
    });
    try {
      defaultFlightLogPath = await getDefaultFlightlogPath();
    } catch {
      defaultFlightLogPath = '';
    }
    try {
      defaultRawLogPath = await getDefaultRawLogPath();
    } catch {
      defaultRawLogPath = '';
    }
    if (activeTab === 'logbook') {
      // After a failed upgrade a load would run the backup again, on the main thread.
      if ((await dbUpgradeOutcome) !== 'failed') await loadLogbook();
    }
  }

  initPage();

  function handleReorder(panelId: string, newIds: string[]) {
    panels = widgetCtrl.reorderPanel(panels, panelId, newIds);
    settings.patch({ panels });
  }

  function handleReceive(targetPanel: string, widgetId: string, index: number) {
    panels = widgetCtrl.receiveWidget(panels, targetPanel, widgetId, index);
    settings.patch({ panels });
  }

  function handleResize(widgetId: string) {
    panels = widgetCtrl.cycleWidgetSize(panels, widgetId);
    settings.patch({ panels });
  }

  // ── Phone widget grid (Dev-Docs active/PHONE_UI.md D13) — its own config, its own rules ──
  const phoneWidgets = $derived($settings.phoneWidgets);
  function patchPhoneWidgets(next: PhoneWidgetsConfig) {
    if (next !== $settings.phoneWidgets) settings.patch({ phoneWidgets: next });
  }
  /** A drop in a column cell (from the column or out of a bottom slot); refused when the column has
   *  no room for a widget coming back from a slot. */
  function phoneMoveToColumn(id: string, page: number, row: number, col: number) {
    const next = phoneCtrl.movePhoneWidget(phoneWidgets, id, page, row, col);
    if (next === null) {
      void showInfo($t('widgets.phoneNoSpaceTitle'), $t('widgets.phoneNoSpace'));
      return;
    }
    patchPhoneWidgets(next);
  }
  /** A drop on a bottom slot; refused when the widget it displaces has no room in the column. */
  function phoneMoveToBottom(id: string, slot: phoneCtrl.PhoneBottomSlot) {
    const next = phoneCtrl.movePhoneWidgetToBottom(phoneWidgets, id, slot);
    if (next === null) {
      void showInfo($t('widgets.phoneNoSpaceTitle'), $t('widgets.phoneNoSpace'));
      return;
    }
    patchPhoneWidgets(next);
  }
  // Phone map search: the top-most button of the map's corner column — above the 2D/3D and follow
  // buttons, and above the docked video's toggle while PhoneVideoDock shows it (a live or retried source, the
  // video not in a widget tile). Not while the map is the docked frame's mini map: no jump goes there.
  const PHONE_CTL_STEP_PX = 46; // 38 px button + 8 px gap, as the corner column
  const phoneSearchShown = $derived(phoneUi && !mapInFrame);
  const phoneSearchBottomPx = $derived(
    8 + PHONE_CTL_STEP_PX * (($videoState.status === 'live' || $videoState.reconnecting) && !phoneCtrl.isPhoneWidgetActive(phoneWidgets, 'videoFeed') ? 3 : 2),
  );

  // The video store needs it: Start then leaves the floating window parked — the tile is the picture.
  const videoTileOnScreen = $derived(
    phoneUi
      ? phoneCtrl.isPhoneWidgetActive(phoneWidgets, 'videoFeed')
      : (panels.bottom.includes('videoFeed') && $layout.bottomDock.visible) ||
          (panels.right.includes('videoFeed') && $layout.sideDock.visible),
  );
  $effect(() => {
    setVideoWidgetActive(videoTileOnScreen);
  });
  // A map in the floating window moves into the video tile once that window is gone: put away, or — phone —
  // replaced by the tile (the grid's video widget takes the dock's place). Not while the phone's edit mode
  // parks the window for the moment; checked a task later, when the dock has reacted to the same change.
  $effect(() => {
    const windowGone = phoneUi || !$videoState.floating;
    if ($videoState.mapLocation !== 'floating' || !videoTileOnScreen || !windowGone || phoneEdit.editing) return;
    const id = setTimeout(() => {
      const v = get(videoState);
      if (v.mapLocation === 'floating' && v.status === 'live' && (phoneUi || !v.floating) && !phoneEdit.editing) {
        setMapLocation('widget');
      }
    }, 0);
    return () => clearTimeout(id);
  });

  function toggleWidget(widgetId: string) {
    if (phoneUi) {
      const next = phoneCtrl.togglePhoneWidget(phoneWidgets, widgetId);
      if (next === null) {
        void showInfo($t('widgets.phoneNoSpaceTitle'), $t('widgets.phoneNoSpace'));
        return;
      }
      patchPhoneWidgets(next);
      return;
    }
    panels = widgetCtrl.toggleWidgetVisibility(panels, widgetId);
    settings.patch({ panels });
  }

  function isWidgetActive(widgetId: string): boolean {
    if (phoneUi) return phoneCtrl.isPhoneWidgetActive(phoneWidgets, widgetId);
    return widgetCtrl.isWidgetActive(panels, widgetId);
  }

  function getWidgetPanelLabel(widgetId: string): string {
    if (phoneUi) {
      const slot = phoneCtrl.bottomSlotOf(phoneWidgets, widgetId);
      if (slot === 'left') return $t('widgets.bottomLeft');
      if (slot === 'centre') return $t('widgets.bottomCentre');
      if (slot === 'right') return $t('widgets.bottomRight');
      const page = phoneCtrl.phoneWidgetPage(phoneWidgets, widgetId);
      return page == null ? $t('widgets.off') : $t('widgets.phonePage', { values: { n: page + 1 } });
    }
    const panel = widgetCtrl.getWidgetPanel(panels, widgetId);
    if (panel === 'bottom') return $t('widgets.bottom');
    if (panel === 'right') return $t('widgets.right');
    return $t('widgets.off');
  }

  const isPrimaryConnected = $derived(connStatus === 'connected');

  // Active replay track: switches between live telemetry and linked blackbox track
  const activeReplayTrack = $derived(
    replaySource === 'blackbox' && linkedPartnerTrack.length > 0
      ? linkedPartnerTrack
      : selectedFlightTrack,
  );

  const selectedTrackWithPosition = $derived(
    activeReplayTrack.filter((point) => isValidGpsCoordinate(point.lat, point.lon))
  );
  // Only with the player: a connect ends the replay, and its track must not return without the control to unload it.
  const mapTrack = $derived(playbackActive && !isPrimaryConnected ? selectedTrackWithPosition : []);
  $effect(() => {
    const track = trackColorMode === 'agl' || mapTrack.length === 0 ? mapTrack : null;
    const warn = warnAltitudeM;
    void trackHeightsRev;
    untrack(() => updateReplayAgl(track, warn));
  });
  const replayAglShown = $derived($replayAgl?.track === mapTrack ? $replayAgl : null);
  const replayAglResult = $derived(replayAglShown?.agl ?? null);
  const playbackPoint = $derived(
    playbackActive && !isPrimaryConnected && selectedTrackWithPosition.length > 0
      ? selectedTrackWithPosition[Math.min(playbackIndex, selectedTrackWithPosition.length - 1)]
      : null,
  );
  const showPlayer = $derived(playbackActive && !isPrimaryConnected && selectedFlight != null);
  // Blackbox-replay position for the video-backdrop map (it follows it like the mini map); null outside a
  // replay or without usable coordinates.
  const ufReplayPos = $derived(
    playbackPoint != null && playbackPoint.lat != null && playbackPoint.lon != null
      ? { lat: playbackPoint.lat, lon: playbackPoint.lon }
      : null
  );
  // Mirror replay-mode state to the store so the map layers can gate mission
  // visibility (replay → follow the MISSION toggle; planning/live → always show).
  $effect(() => { replayActive.set(showPlayer); });
  $effect(() => {
    void loadReplayWind(showPlayer ? selectedFlightId : null, activeDbPath);
  });
  $effect(() => {
    const ts = playbackPoint?.timestamp_ms;
    if (!showPlayer || ts == null || replayStartEpochMs == null) return;
    // The linked blackbox track counts from the FC's boot, the weather rows from the recording's start.
    const offset = activeReplayTrack === selectedFlightTrack ? 0 : (activeReplayTrack[0]?.timestamp_ms ?? 0);
    seekReplayWind(ts - offset, replayStartEpochMs);
  });
  const playbackBaseMs = $derived(
    selectedTrackWithPosition.length > 0 ? selectedTrackWithPosition[0].timestamp_ms : 0,
  );
  const playbackCurrentMs = $derived(
    selectedTrackWithPosition.length > 0
      ? selectedTrackWithPosition[Math.min(playbackIndex, selectedTrackWithPosition.length - 1)].timestamp_ms - playbackBaseMs
      : 0,
  );
  const playbackTotalMs = $derived(
    selectedTrackWithPosition.length > 0
      ? selectedTrackWithPosition[selectedTrackWithPosition.length - 1].timestamp_ms - playbackBaseMs
      : 0,
  );
  const logbookHasFlightOnMap = $derived(activeTab === 'logbook' && playbackActive && selectedFlight != null && !isPrimaryConnected);
  // The replayed flight's recording follows the replay (controllers/videoReplay.ts). Only for the flight's
  // own track: a linked partner's track runs on another clock.
  $effect(() => {
    const onMap = playbackActive && selectedFlight != null && !isPrimaryConnected && activeReplayTrack === selectedFlightTrack && selectedFlightTrack.length > 1;
    // The continuous clock still holds the old time for a frame after a jump or a scrub: only trust it
    // near the 10 Hz step, or the video would go back there once.
    const stepMs = playbackPoint?.timestamp_ms ?? 0;
    const ms = playbackPlaying && hiresVirtualMs != null && Math.abs(hiresVirtualMs - stepMs) < 500 ? hiresVirtualMs : stepMs;
    syncVideoReplay({
      flightId: onMap ? selectedFlightId : null,
      dbPath: activeDbPath,
      flightMs: ms,
      playing: playbackPlaying,
      rate: playbackSpeed,
    });
  });

  // Platform type for the UAV map symbol: connected, the live FC type; in a replay, the flight's. None known,
  // as for a model left after a disconnect while armed: the generic arrow.
  const mapPlatformType = $derived(
    isPrimaryConnected
      ? ((fcInfo as FcInfo | null)?.platform_type ?? PLATFORM_GENERIC)
      : ((playbackActive ? (selectedFlight as Flight | null)?.platform_type : undefined)
          ?? (fcInfo as FcInfo | null)?.platform_type
          ?? PLATFORM_GENERIC),
  );

  // FC variant for the selected flight (used by mode widgets + map coloring)
  const replayFcVariant = $derived((selectedFlight as Flight | null)?.fc_variant ?? 'INAV');

  // The linked blackbox track is a log import and carries MSL, whatever the selected flight says.
  const replayAltRelative = $derived(
    replaySource === 'blackbox' && linkedPartnerTrack.length > 0 ? false : selectedFlightAltRelative,
  );

  // Absolute flight-start epoch (ms) — telemetry timestamp_ms is flight-relative, so the
  // 3D sky clock needs this origin to reconstruct the real instant for sun positioning.
  const replayStartEpochMs = $derived.by(() => {
    const s = (selectedFlight as Flight | null)?.start_time;
    if (!s) return null;
    const t = new Date(s).getTime();
    return Number.isFinite(t) ? t : null;
  });

  // Hi-res only aligns with the blackbox track's clock — a linked pair must have BBX selected,
  // a blackbox-only flight always replays its own track (HIRES_REPLAY plan).
  const hiresAllowed = $derived(
    hiresAvailable &&
      (replaySource === 'blackbox' || (selectedFlight as Flight | null)?.source === 'blackbox'),
  );

  // A hi-res row has no track height of its own: the loaded track's, interpolated at the row's time.
  const hiresPoint = $derived(
    hiresActive && hiresSamplePoint
      ? { ...hiresSamplePoint, height_msl: heightMslAt(activeReplayTrack, hiresSamplePoint.timestamp_ms) }
      : null,
  );

  // Unified telemetry: live data when connected, playback data when replaying. While hi-res is
  // active the full-rate sample overrides the 10 Hz row (same shape, same clock, denser rows); the
  // per-instance lists exist on the stored row only.
  const telem = $derived(
    playbackActive && !isPrimaryConnected && playbackPoint
      ? toTelemetryData(
          hiresPoint
            ? { ...hiresPoint, gpsReceivers: playbackPoint.gpsReceivers, batteries: playbackPoint.batteries }
            : playbackPoint,
          replayFcVariant,
        )
      : liveTelem,
  );

  // Widgets on phones and tablets: one telemetry snapshot per tick (the rate rows are stored at). The
  // desktop keeps every sample — high-resolution replay exceeds it.
  const WIDGET_TICK_MS = 100;
  const tickedTelem = isMobile ? tickSnapshot(() => telem, WIDGET_TICK_MS) : null;
  const widgetTelem = $derived(tickedTelem ? tickedTelem() : telem);
  // The video tile takes no dock space while it has nothing to show — no stream, or (a native sink with
  // one output) the floating window holds the picture; edit mode shows it for placing.
  const videoTileBehindWindow = $derived(NATIVE_SURFACE_CAP === 1 && $videoState.nativeSink && $videoState.floating);
  const idleWidgetIds = $derived($videoState.status === 'off' || videoTileBehindWindow ? ['videoFeed'] : []);
  // Docks only (the phone grid keeps its tile): a map inside the tile moves on before the tile hides.
  $effect(() => {
    if (!phoneUi && videoTileBehindWindow && $videoState.mapLocation === 'widget') setMapLocation('floating');
  });

  // ── Active-WP highlight trust gating (see MISSION_TRACKING_AND_PROVENANCE.md) ──
  // The mission on screen of the active editor. Replay: it has the DB flag (or the user confirmed once for this
  // log/file). Live: armed, and it has the FC flag (or the user confirmed at arm) or the FC reports its own item.
  // Per editor: a confirmation is about the mission that was on screen when it was given.
  let replayTrackConfirmed = $state({ inav: false, mav: false });
  let liveTrackConfirmed = $state(false);
  let replayAskedFlightId: number | null = null;
  /** The flight whose linked mission is still being loaded onto the map. */
  let linkedMissionPending = $state<number | null>(null);
  let prevArmedForTrack = false;
  let prevFileFlagForTrack = { inav: false, mav: false };
  const inavTrackFlags = editorFor('inav').flags;
  const mavTrackFlags = editorFor('ardupilot').flags;

  async function promptTrackMission(kind: 'replay' | 'flight'): Promise<boolean> {
    const ans = await showDialog({
      title: $t('mission.trackTitle'),
      message: kind === 'replay' ? $t('mission.trackReplayMsg') : $t('mission.trackFlightMsg'),
      buttons: [{ label: $t('mission.trackYes'), value: 'track', primary: true }],
    });
    return ans === 'track';
  }

  function askReplayTrack(): void {
    const family = get(activeEditor).family;
    replayTrackConfirmed = { inav: false, mav: false };
    void promptTrackMission('replay').then((ok) => { replayTrackConfirmed[family] = ok; });
  }

  $effect(() => {
    const wp = telem.activeWpNumber ?? 0;
    const inWpMode = modeCategory(telem.flightMode.primary) === 'mission';
    const isReplay = playbackActive && !isPrimaryConnected;
    const armed = isArmed(telem.armingFlags, telem.lastUpdate);
    const f = $activeMissionFlags;
    let trusted = false;
    if (isReplay) trusted = f.db || replayTrackConfirmed[$activeEditor.family];
    else if (isPrimaryConnected) {
      // ArduPilot/MAVLink reports its own current item (MISSION_CURRENT) — trusted whenever armed in a mission
      // mode. INAV (also over MSP over MAVLink) matches against the planner mission, so it needs FC sync or
      // operator confirmation.
      const fcOwnsActiveWp = get(isArduPilotLink);
      trusted = armed && (fcOwnsActiveWp || f.fc || liveTrackConfirmed);
    }
    activeWpNumber.set(inWpMode && trusted ? wp : 0);
  });

  // Replay prompt: once per loaded log, if a mission is on the map but not DB-linked.
  $effect(() => {
    const id = selectedFlightId;
    if (id == null) { replayAskedFlightId = null; replayTrackConfirmed = { inav: false, mav: false }; return; }
    if (playbackActive && id !== replayAskedFlightId && linkedMissionPending !== id) {
      replayAskedFlightId = id;
      replayTrackConfirmed = { inav: false, mav: false };
      if (get(activeMissionCount) > 0 && !get(activeMissionFlags).db) askReplayTrack();
    }
  });

  // Replay prompt: also when a mission file is loaded during a replay (FILE mark rising edge), kept per editor:
  // switching onto an editor that already holds a file mission does not ask.
  $effect(() => {
    const file = { inav: $inavTrackFlags.file, mav: $mavTrackFlags.file };
    const family = $activeEditor.family;
    if (file[family] && !prevFileFlagForTrack[family] && playbackActive && !isPrimaryConnected && !$activeMissionFlags.db) {
      askReplayTrack();
    }
    prevFileFlagForTrack = file;
  });

  // Live prompt: once at arm, if connected and the mission isn't FC-synced. Suppressed while a system switch
  // is pending — the switch dialog handles that mission.
  $effect(() => {
    const armed = isArmed(telem.armingFlags, telem.lastUpdate);
    if (isPrimaryConnected && armed && !prevArmedForTrack && !get(pendingSystemSwitch)) {
      liveTrackConfirmed = false;
      // An ArduPilot / PX4 link reports its own current item: the gate trusts it without asking.
      if (!get(isArduPilotLink) && get(activeMissionCount) > 0 && !get(activeMissionFlags).fc) {
        void promptTrackMission('flight').then((ok) => { liveTrackConfirmed = ok; });
      }
    }
    if (!armed) liveTrackConfirmed = false;
    prevArmedForTrack = armed;
  });

  // ── Connect prompt: offer to sync the mission with the FC on a fresh connection ──
  let prevConnForPrompt = false;
  $effect(() => {
    const connected = isPrimaryConnected;
    if (connected && !prevConnForPrompt) void onConnectMissionPrompt();
    prevConnForPrompt = connected;
  });

  async function onConnectMissionPrompt() {
    // INAV over MSP, direct or tunnelled. ArduPilot / PX4 are asked by `onFcMissionReported`.
    if (!get(hasMsp)) return;
    let fcWpCount = 0;
    try { fcWpCount = (await missionFcInfo()).wp_count; } catch { /* FC may not answer — treat as none */ }
    const mapHasMission = get(mission).waypoints.length > 0;
    if (fcWpCount === 0 && !mapHasMission) return; // nothing to offer

    const buttons: DialogButton[] = [];
    if (fcWpCount > 0) buttons.push({ label: $t('mission.connDownload'), value: 'download', primary: true });
    if (mapHasMission) buttons.push({ label: $t('mission.connUpload'), value: 'upload' });

    const msg = fcWpCount > 0
      ? $t('mission.connMsgFcHas', { values: { count: fcWpCount } })
      : $t('mission.connMsgUploadOnly');
    const ans = await showDialog({ title: $t('mission.connTitle'), message: msg, buttons });
    // A reconnect in flight: INAV would ack the upload and keep its mission.
    const flightLock = ans === 'upload' ? inavUploadLockKey(get(telemetry), get(connection).fcInfo?.features?.version.major, get(connection).mspTunnel) : null;

    try {
      if (ans === 'download') await downloadToMap('inav');
      else if (flightLock) await showInfo($t('mission.connTitle'), $t(flightLock));
      else if (ans === 'upload' && allJumpErrors().length > 0) await showInfo($t('mission.connTitle'), $t('mission.jumpLock'));
      else if (ans === 'upload') await missionUpload();
    } catch (e) {
      await showInfo($t('mission.connTitle'), String(e));
    }
  }

  // ArduPilot / PX4 report the size of their mission with the telemetry: offered once per connection, when
  // it shows, without a request of our own. Held back while the system switch still asks about the map's
  // mission, and while Kite's own transfer runs: the size shows before the plan counts as FC-synced.
  let fcMissionAsked = false;
  const fcMissionItems = $derived(telem.fcMissionItems);
  $effect(() => {
    if (!isPrimaryConnected) {
      fcMissionAsked = false;
      return;
    }
    const count = fcMissionItems;
    if (fcMissionAsked || count === 0 || $hasMsp || $autopilotSystem === 'inav' || $pendingSystemSwitch || $arduFcTransferBusy) return;
    fcMissionAsked = true;
    if (!get(arduMissionFlags).fc) void onFcMissionReported(count);
  });

  async function onFcMissionReported(count: number) {
    const ans = await showDialog({
      title: $t('mission.connTitle'),
      message: $t('mission.connMsgDownloadOnly', { values: { count } }),
      buttons: [{ label: $t('mission.connDownload'), value: 'download', primary: true }],
    });
    // A download started by hand meanwhile has brought the FC's mission already; an INAV FC that took the
    // link's place has none to offer here.
    if (ans !== 'download' || get(arduMissionFlags).fc || get(hasMsp)) return;
    try {
      await downloadToMap('ardupilot');
    } catch (e) {
      await showInfo($t('mission.connTitle'), String(e));
    }
  }

  // When primary connection is established, clear playback
  $effect(() => {
    if (isPrimaryConnected && playbackActive) {
      resetPlayback();
    }
  });

  // ── Mission recording link (deferred commit, ADR-041) ────────────────
  // Captured at disarm, linked at commit: silently when FC-synced, else only on opt-in.
  let endedMission: FlownMission | null = null;

  function endedMissionHasWps(flown: FlownMission | null): flown is FlownMission {
    return flown != null && !flown.empty;
  }

  async function linkCapturedMission(flightId: number, flown: FlownMission): Promise<void> {
    const id = await ensureInLibrary(flown.target, flightLogDbPath, $locale ?? 'en');
    await flightLinkMission(flightId, id, flightLogDbPath);
  }

  async function linkEndedMission(flightId: number, userOptedIn: boolean): Promise<void> {
    const flown = endedMission;
    if (!endedMissionHasWps(flown)) return;
    if (!flown.fc && !userOptedIn) return;
    try { await linkCapturedMission(flightId, flown); }
    catch (e) { console.warn('[end-flight] mission link failed', e); }
  }

  function onRecordingStarted(): void {
    endedMission = null;
  }

  /** Only the active vehicle's session gets the flown mission (the planner follows it); others get none.
   *  No active vehicle (a recorder reports before its announcement) → captured as well. Taken when the
   *  recording ends; its dialog may open later (flightDialogQueue). */
  function endedMissionFor(vehicleId: string | null): FlownMission | null {
    const active = get(activeVehicleId);
    if (vehicleId == null || active == null || vehicleId === active) return get(activeEditor).snapshotFlown();
    return null;
  }

  /** The backend had no pending session to commit (nothing was recorded, or a re-arm resolved it) —
   *  not a failed save. Matches the unchanged backend error text. */
  function isNothingPending(e: unknown): boolean {
    return String(e).includes('No pending recording session to commit');
  }

  /** End-Flight Save: commit `vehicleId`'s pending session; a failed commit stays pending so the pilot can
   *  retry, Cancel keeps it. Null = kept, nothing pending, or a re-arm / new prompt took the session meanwhile. */
  async function commitPendingWithRetry(vehicleId: string | null): Promise<number | null> {
    const epoch = pendingEpochOf(vehicleId);
    for (;;) {
      try {
        return await flightlogCommitPending(vehicleId);
      } catch (e) {
        console.warn('[end-flight] save failed', e);
        if (isNothingPending(e)) return null;
        // ConfirmDialog adds its own Cancel (also Escape / backdrop) — that means "keep"; so does a
        // dialog displaced by another one (resolved with null).
        const choice = await showDialog({
          title: $t('endFlight.saveFailedTitle'),
          message: $t('endFlight.saveFailedMessage', { values: { error: String(e) } }),
          buttons: [{ label: $t('endFlight.saveRetry'), value: 'retry', primary: true }],
        });
        if (choice !== 'retry' || pendingEpochOf(vehicleId) !== epoch) return null;
      }
    }
  }

  /** A Save outside the End-Flight dialog failed: the backend kept the recording — say so. */
  async function showRecordingKept(e: unknown): Promise<void> {
    console.warn('[recording] save failed — kept', e);
    await showInfo($t('endFlight.saveFailedTitle'), $t('endFlight.saveKeptMessage', { values: { error: String(e) } }));
  }

  /** Save from the connection-lost / disconnect prompt; null when it failed (reported, kept). */
  async function commitPendingOrReportKept(vehicleId: string | null): Promise<number | null> {
    try {
      return await flightlogCommitPending(vehicleId);
    } catch (e) {
      if (isNothingPending(e)) console.warn('[recording] nothing to save', e);
      else await showRecordingKept(e);
      return null;
    }
  }

  async function onRecordingEnded(stats: EndFlightStats, identity: EndFlightIdentity, vehicleId: string | null, flown: FlownMission | null): Promise<void> {
    awaitingResumeReconnect = false; // a recovered session that came back disarmed is now in the dialog
    recordingOwner = vehicleId;
    // The flown mission captured at disarm belongs to this dialog's session from now on.
    endedMission = flown;
    const missionConfirm = endedMissionHasWps(endedMission) && !endedMission.fc;
    try {
      const res = await endFlightDialog.show({ stats, recorded: true, missionConfirm, identity });
      // null = the dialog was force-closed by a re-arm (resumed) or a grace auto-commit — the
      // backend already resolved the pending session, so there is nothing to do here.
      if (res === null) return;
      if (res.discard) {
        await flightlogDiscardPending(vehicleId);
        return;
      }
      // Save → commit, then link mission + battery/notes. Notes and mission link go first, so an abandoned
      // follow-up question (battery / vehicle) cannot lose them.
      const flightId = await commitPendingWithRetry(vehicleId);
      if (flightId === null) return;
      if (res.notes) await updateFlightNotes(flightId, res.notes, flightLogDbPath);
      await linkEndedMission(flightId, res.linkMission);
      if (res.batterySerial) {
        await flightSetBatterySerial(flightId, res.batterySerial, flightLogDbPath);
        // A flight may link several packs (comma-separated). Offer to create each unknown serial; on the
        // first "create" we open the Manager pre-filled for that pack (the rest can be added there).
        const serials = res.batterySerial.split(',').map((s) => normalizeSerial(s)).filter(Boolean);
        for (const serial of serials) {
          const existing = await batteryDbFindBySerial(serial, flightLogDbPath).catch(() => null);
          if (existing) continue;
          const choice = await showDialog({
            title: $t('endFlight.newBatteryTitle'),
            message: $t('endFlight.newBatteryMessage', { values: { serial } }),
            buttons: [
              { label: $t('endFlight.newBatteryCreate'), value: 'create' },
            ],
          });
          if (choice === 'create') {
            showTab('logbook');
            batteryManagerOpen.set(true);
            batteryManagerCreateSerial.set(serial);
            break;
          }
        }
      }
      // Library vehicle: apply the dialog's pick to the committed flight and ask what it implies (store
      // the FC id / FC swapped / a new vehicle / not in the library) — controllers/vehicleLinkController.
      if (res.vehicle !== undefined) {
        try {
          const prefill = await settleEndFlightVehicle(showDialog, {
            flightId,
            craftName: identity.craftName,
            fcUid: identity.fcUid,
            resolution: res.resolution ?? null,
            chosen: res.vehicle,
          }, flightLogDbPath);
          if (prefill) {
            showTab('logbook');
            vehicleManagerOpen.set(true);
            vehicleManagerCreatePrefill.set({ ...prefill, platformType: get(connection).fcInfo?.platform_type ?? null });
          }
        } catch (e) {
          console.warn('[end-flight] vehicle link failed', e);
        }
      }
      void loadLogbook();
    } catch (e) {
      console.warn('[end-flight] disarm dialog failed', e);
    }
  }

  // Disconnect while the UAV was still armed (ADR-042): the recovery prompt (Discard / Save /
  // Continue on Reconnect), NOT the End-Flight dialog — the flight may not be over (port change,
  // switch to telemetry). The session is already stashed as pending in the backend.
  async function onRecordingInterrupted(info: { temp_path: string; craft_name: string; start_time: string; duration_sec: number; sample_count: number }, vehicleId: string | null, flown: FlownMission | null): Promise<void> {
    recordingOwner = vehicleId;
    // The flown mission (FC-sync) captured at the interrupt, for a later commit.
    endedMission = flown;
    awaitingResumeReconnect = false;
    try {
      const choice = await recoveryPrompt.show(info, { reason: 'lost' });
      if (choice === 'discard') {
        await flightlogDiscardPending(vehicleId);
      } else if (choice === 'save') {
        const flightId = await commitPendingOrReportKept(vehicleId);
        if (flightId !== null) {
          await linkEndedMission(flightId, false);
          void loadLogbook();
        }
      } else if (choice === 'continue') {
        // Resolved by the next connection's first poll — when something was actually queued.
        if (await flightlogContinuePending(vehicleId)) awaitingResumeReconnect = true;
      }
    } catch (e) {
      console.warn('[interrupted] recovery failed', e);
    }
  }

  // Startup recovery (ADR-042): prompt for orphan temp sessions. Discard sweeps them all; after Save /
  // Continue the scan repeats (handled one excluded) until none is left — bounded so a failure cannot spin.
  async function runStartupRecovery(): Promise<void> {
    // Hi-res caches and the opened-file scratch store left by a crash are worthless (always
    // reproducible) — wipe them in passing.
    void hiresCleanup(flightLogDbPath).catch(() => {});
    void scratchClear().catch(() => {});
    void rehashLibraryMissions(flightLogDbPath).catch(() => {});
    // Android: closed raw logs still in app storage go to the chosen folder; the leftover `db-mirror` copy is deleted.
    if (isAndroid) void invoke('storage_flush_raw_logs', { rawPath: flightLogRawPath }).catch(() => {});
    // A database fetched for an import the app was closed on: a full copy nobody will confirm.
    if (isMobile) void invoke('flightlog_import_database_finish', { replace: false, dbPath: flightLogDbPath }).catch(() => {});
    try {
      for (let round = 0; round < 10; round++) {
        const orphan = await scanOrphanSessions(flightLogDbPath);
        if (!orphan) return;
        const choice = await recoveryPrompt.show(orphan);
        if (choice === 'discard') {
          await recoverDiscard(orphan.temp_path); // drops every leftover, not just this one
          return;
        } else if (choice === 'save') {
          try {
            await recoverSaveIncomplete(orphan.temp_path, flightLogDbPath);
          } catch (e) {
            await showRecordingKept(e); // the backend keeps the file; it comes back at the next start
            return;
          }
          void loadLogbook();
        } else if (choice === 'continue') {
          await recoverContinue(orphan.temp_path, flightLogDbPath);
          awaitingResumeReconnect = true; // resolved by the next connection's first poll
        }
      }
    } catch (e) {
      console.warn('[recovery] startup recovery failed', e);
    }
  }

  // After the upgrade: recovery opens the database too. No backup question on a database that failed to
  // upgrade or belongs to a newer Kite — its backup is the way back.
  onMount(() => {
    void dbUpgradeOutcome.then(async (outcome) => {
      await runStartupRecovery();
      if (outcome === 'none' || outcome === 'done') await askAboutDbBackup(flightLogDbPath);
    });
  });

  // The Windows main window starts hidden: it is `transparent` for the native-video hole punch and would be
  // see-through before the first paint. Shown once mounted (no-op elsewhere). A failure is fatal for a
  // portable build (no window-state plugin to show it), so it goes to the file log.
  onMount(() => {
    void import('@tauri-apps/api/webviewWindow').then(({ getCurrentWebviewWindow }) => {
      const win = getCurrentWebviewWindow();
      const failed = (what: string) => (e: unknown) => {
        void invoke('log_frontend', { level: 'error', area: 'ui', message: `main window ${what} failed: ${String(e)}` }).catch(() => {});
      };
      void win.show().then(() => win.setFocus().catch(failed('focus')), failed('show'));
    });
  });

  // Keep the low-power state resolved for the whole app lifetime: the store mirrors it onto a root
  // class that CSS gates the expensive widget-bar transitions off (see stores/lowPower.ts). It is a
  // readable store, so it only runs while something subscribes — this is that subscription.
  onMount(() => lowPowerActive.subscribe(() => {}));
  onMount(() => {
    clearExportCache();
    setExportErrorReporter((message) => { errorMsg = message; });
  });

  // Hard-blink indicator mode on WebKitGTK and Android — see stores/pulseBlink.ts for why a looping
  // CSS animation costs a large fraction of a core there (per-frame fixed cost, not per pixel).
  // No-op elsewhere.
  onMount(() => initPulseBlink());

  onMount(() => { void startProviderCatalog(); });

  // Startup update check (GitHub releases). Deferred a few seconds so it never competes with launch work;
  // failures are swallowed inside the controller — it must never disrupt the app.
  onMount(() => {
    void resolveUpdateKind(); // Settings needs it before the check runs
    const id = setTimeout(() => { void runUpdateCheck(); }, 4000);
    return () => clearTimeout(id);
  });

  // External links (e.g. the Leaflet/OSM map attribution) must open in the system browser — the
  // webview has no tabs/back, so navigating it to an external page traps the user with no way out.
  // Intercept clicks on absolute http(s) anchors (cross-origin) and hand them to the OS browser.
  onMount(() => {
    const onClick = (e: MouseEvent) => {
      const a = (e.target as HTMLElement | null)?.closest?.('a[href]') as HTMLAnchorElement | null;
      if (!a) return;
      const href = a.getAttribute('href') ?? '';
      if (/^https?:\/\//i.test(href) && !href.startsWith(location.origin)) {
        e.preventDefault();
        void openUrl(href).catch(() => {});
      }
    };
    document.addEventListener('click', onClick, true);
    return () => document.removeEventListener('click', onClick, true);
  });

  // Jump to a flight in the Logbook when a library page or flight link asks for it.
  $effect(() => {
    const id = $requestOpenFlightId;
    if (id == null) return;
    requestOpenFlightId.set(null);
    untrack(() => showTab('logbook'));
    batteryManagerOpen.set(false); // leave the Battery Manager so the flight detail is shown
    vehicleManagerOpen.set(false); // leave the Vehicle Manager too (same reason)
    void selectFlight(id);
  });

  // Jump to a library mission in the Mission Manager (from a flight's linked-mission chip).
  $effect(() => {
    const id = $requestOpenMissionId;
    if (id == null) return;
    requestOpenMissionId.set(null);
    untrack(() => showTab('mission'));
    missionManagerOpen.set(true);
    missionManagerSelectedId.set(id);
  });

  if (typeof window !== 'undefined') {
    // Every `flight-recording-*` payload carries the recorder's `vehicleId` / `linkId`.
    void listen<{ vehicleId?: string }>('flight-recording-started', (event) => {
      const vid = event.payload?.vehicleId;
      bumpPendingEpoch(vid);
      // The recorder can report before the reconnecting vehicle is the active one.
      const active = get(activeVehicleId);
      if (vid == null || active === null || vid === active) liveHeightNewFlight();
      // Recording started (no flight id yet — deferred commit, ADR-041). Only this vehicle's own start
      // clears its captured-mission snapshot; another aircraft arming must not.
      if (isRecordingOwner(vid)) onRecordingStarted();
    });
    // Disarm → the summary dialog (stats arrive in the payload; no flight_id yet under deferred
    // commit). Save commits the pending session, Discard drops it — of the vehicle that sent it.
    void listen<{ duration_sec: number; max_alt_m: number; max_speed_ms: number; max_distance_m: number; total_distance_m: number; battery_used_mah: number | null; craft_name?: string; fc_uid?: string | null; vehicleId?: string }>(
      'flight-recording-ended',
      (event) => {
        const p = event.payload;
        const vid = p.vehicleId ?? null;
        bumpPendingEpoch(vid);
        if (pendingTrackRestore?.vid === vid) pendingTrackRestore = null; // that flight is over
        const stats: EndFlightStats = {
          durationSec: p.duration_sec,
          maxAltM: p.max_alt_m,
          maxSpeedMs: p.max_speed_ms,
          maxDistM: p.max_distance_m,
          totalDistM: p.total_distance_m,
          batteryUsedMah: p.battery_used_mah,
        };
        // The identity the flight is stored with — its library vehicle is resolved from it.
        const identity: EndFlightIdentity = { craftName: p.craft_name ?? '', fcUid: p.fc_uid ?? null };
        // Captured now (at the disarm); the dialog opens once the one before it has settled (§5e M3).
        const flown = endedMissionFor(vid);
        enqueueFlightDialog(vid, () => onRecordingEnded(stats, identity, vid, flown));
      },
    );
    // Grace-lapsed re-arm auto-committed the previous flight: close the (now stale) summary and link
    // the mission captured at that disarm.
    // Secondary vehicles' flights commit by themselves (no End-Flight dialog) — just refresh the list.
    void listen<{ flight_id: number }>('flight-recording-autocommitted', () => { void loadLogbook(); });
    void listen<{ flight_id: number; vehicleId?: string }>('flight-recording-committed', async (event) => {
      bumpPendingEpoch(event.payload.vehicleId);
      // Its End-Flight summary still waiting in the queue is stale — and then the open one is not its.
      const waited = dropQueuedFlightDialogs(event.payload.vehicleId) > 0;
      // Another vehicle's grace-lapsed re-arm: its flight is in, but this dialog/snapshot is not its.
      if (waited || !isRecordingOwner(event.payload.vehicleId)) { void loadLogbook(); return; }
      const snap = endedMission; // snapshot before any await
      endFlightDialog?.close();
      if (endedMissionHasWps(snap) && snap.fc) {
        try { await linkCapturedMission(event.payload.flight_id, snap); } catch (e) { console.warn('[auto-commit] link failed', e); }
      }
      void loadLogbook();
    });
    // Re-arm within grace (or a recovered session resumed on reconnect) continues the same flight —
    // drop the stale summary dialog and exit the awaiting-reconnect state.
    void listen<{ vehicleId?: string }>('flight-recording-resumed', (event) => {
      bumpPendingEpoch(event.payload?.vehicleId);
      // Its End-Flight summary still waiting in the queue is stale — and then the open one is not its.
      if (dropQueuedFlightDialogs(event.payload?.vehicleId) > 0) return;
      if (!isRecordingOwner(event.payload?.vehicleId)) return; // e.g. a secondary re-arming within grace
      awaitingResumeReconnect = false;
      endFlightDialog?.close();
    });
    // The vehicle may not be announced yet when its recorder reports (MSP-tunnel probe).
    void listen<{ vehicleId?: string; points: { lat: number; lon: number; alt_msl: number; mode: string; ts_ms: number }[] }>(
      'flight-track-restored',
      (event) => {
        const vid = event.payload.vehicleId ?? null;
        if (vid !== null && vid !== get(activeVehicleId) && get(vehicles).has(vid)) return;
        const points = event.payload.points.map((p) => ({ lat: p.lat, lon: p.lon, alt_m: liveTrueMslOfGps(p.alt_msl), mode_primary: p.mode, timestamp_ms: p.ts_ms }));
        pendingTrackRestore = { vid, points };
        applyTrackRestore();
      },
    );
    // Connection lost while recording (device gone, e.g. USB unplugged) → recovery prompt.
    void listen<{ temp_path: string; craft_name: string; start_time: string; duration_sec: number; sample_count: number; vehicleId?: string }>(
      'flight-recording-interrupted',
      (event) => {
        lostWhileHidden = false;
        const vid = event.payload.vehicleId ?? null;
        bumpPendingEpoch(vid);
        if (pendingTrackRestore?.vid === vid) pendingTrackRestore = null;
        const flown = endedMissionFor(vid); // captured now, the prompt may open later (§5e M3)
        enqueueFlightDialog(vid, () => onRecordingInterrupted(event.payload, vid, flown));
      },
    );
    // The device vanished (fatal transport error) — the backend tore the scheduler down. Clean up the
    // connection state so the UI shows disconnected and the user can simply reconnect.
    // MAVLink transport loss arrives as the same `connection-lost` (stamped with `linkId`).
    void listen<{ linkId?: number }>('connection-lost', async (event) => {
      const lid = event.payload?.linkId;
      // Ask the backend, not the mirror: `connectFC` refreshes `links` without awaiting it, so a loss
      // right after connect would otherwise find its own link missing and be ignored.
      const known = lid != null ? await refreshLinks().catch(() => get(links)) : get(links);
      // A loss reported for a link that was never registered — the MSP tunnel probe of a connect that
      // then fails — has nothing to tear down here; the connect call itself returns the error. Without
      // this guard the fallback below would close every OTHER link.
      if (lid != null && !known.some((l) => l.linkId === lid)) return;
      // Multi-vehicle: with other links still up, only close the one that died.
      if (lid != null && known.length > 1) {
        void disconnectLink(lid, selectedBaud).catch(() => {});
        return;
      }
      if (document.hidden) lostWhileHidden = true;
      void disconnectFC(selectedBaud).catch(() => {});
    });
    // Back in front: close the trail gap from the backend's buffer, reconnect once if the link was
    // lost meanwhile (BACKGROUND_TELEMETRY.md).
    document.addEventListener('visibilitychange', onVisibilityChange);
    void listen<BlackboxImportProgress>('flightlog-import-progress', (event) => {
      blackboxImportProgress = event.payload;
    });
    // Hi-res replay parse (own event — it must not fight the import bar over shared state).
    void listen<BlackboxImportProgress>('flightlog-hires-progress', (event) => {
      hiresProgress = event.payload;
    });
    fileDrop.start();
    // Home from the FC (MSP_WP 0), pushed once at connect — recovers Home on a mid-flight connect /
    // app restart. The arm transition in the telemetry subscriber overwrites it on the next arm.
    void listen<{ lat: number; lon: number; alt: number; vehicleId?: string }>('home-position', (event) => {
      const { lat, lon, alt } = event.payload;
      if (lat === 0 && lon === 0) return;
      // Every vehicle's home is kept by id (fleet map + re-seed on switch); only the active one
      // drives the singleton home below.
      if (event.payload.vehicleId) setVehicleHome(event.payload.vehicleId, lat, lon, alt);
      if (!isActive(event.payload)) return;
      // The FC re-broadcasts HOME_POSITION (ArduPilot ~0.2 Hz), often with sub-metre jitter. Re-setting
      // the stores on every tick churns every subscriber — writable stores emit even on an identical
      // value — and the 3D mission overlay rebuilds, flickering its polylines. Only update on a real move.
      const h = get(homePosition);
      const unchanged = h.set && h.source === 'fc'
        && Math.abs(h.lat - lat) < 5e-6   // ≈ 0.55 m
        && Math.abs(h.lon - lon) < 5e-6
        && Math.abs(h.alt - alt) < 1;
      if (unchanged) return;
      homePosition.set({ lat, lon, alt, set: true, source: 'fc' }); // authoritative → locked green "H"
    });
    // FC-confirmed Guided target (POSITION_TARGET_GLOBAL_INT, 1 Hz) — the controller gates it on the
    // FC actually being in its guided mode (in AUTO/RTL the same message carries the mission WP/home).
    void listen<{ lat: number; lon: number; alt: number; vehicleId?: string }>('guided-target', (event) => {
      // Every vehicle's target feeds the fleet map ("who is heading where"); only the active one
      // drives the Guided UI.
      if (event.payload.vehicleId) ingestVehicleGuidedTarget(event.payload.vehicleId, event.payload.lat, event.payload.lon);
      if (!isActive(event.payload)) return;
      ingestFcGuidedTarget(event.payload.lat, event.payload.lon);
    });
    void listen<{ landed_state?: number; system_status?: number; vehicleId?: string }>('vehicle-flight-state', (event) => {
      if (!isActive(event.payload)) return;
      if (event.payload.landed_state != null) ingestLandedState(event.payload.landed_state);
      if (event.payload.system_status != null) ingestSystemStatus(event.payload.system_status);
    });
  }

  onDestroy(() => {
    playbackCtrl.destroy();
    stopBleDeviceListener();
    void stopBleScan();
  });
</script>

<svelte:window bind:innerWidth={winW} bind:innerHeight={winH} />

<div
  class="ui-root"
  style:--ui-scale={uiScale}
  style:--toolbar-h="{toolbarH}px"
  style:--phone-panel-w="{phonePanelW}px"
  style:--phone-shift="{phoneShift}px"
>
  <!-- Window resize grips — outside `.ui-scale` so position:fixed stays viewport-relative.
       Re-adds edge resizing lost when the native decorations are disabled. Desktop only: a mobile
       build fills the screen and `startResizeDragging` has nothing to resize. -->
  {#if !isMobile}
    <WindowResizeBorders />
  {/if}

  <!-- ======= MAP LAYER — unzoomed / native resolution (see docs/archive/UI_SCALING.md) =======
       Outside the zoomed `.ui-scale` layer so it stays crisp; one Map/Map3D instance that flips above
       the chrome into the floating window's body (.in-frame) when video is primary. -->
  <!-- Phone: the swapped-in mini map is clipped to its frame's box — the map area (docked frame: it parks
       BEHIND the widget column) or the column's tile area. Desktop: transparent, non-clipping (inset 0). -->
  <!-- `inert={dbCompacting}` here and on the other layers below: while "Compact Database" runs, nothing
       behind CompactDbModal takes focus or keys (the modal itself sits outside those subtrees). -->
  <div
    class="map-clip"
    inert={dbCompacting}
    class:clip-map-area={phoneUi && mapFloating}
    class:clip-column={phoneUi && mapInWidget}
    style:--phone-pad="{PHONE_GRID_PAD}px"
  >
  <!-- svelte-ignore a11y_click_events_have_key_events -->
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div
    class="layer-map"
    class:in-frame={mapInFrame}
    class:parked={mapFloating && !$videoState.floating}
    class:edit-passive={widgetEditMode && mapInWidget}
    data-nv-clip={mapInFrame ? undefined : true}
    data-nv-opaque={mapInFrame ? undefined : true}
    style={mapInFrame ? inFrameStyle : mapLayerStyle}
    onclick={minimizeLogbook}
  >
    <!-- 2D stays mounted (hidden) exactly like 3D below: the live track lives in Leaflet layers
         inside the component, so unmounting it on every switch to 3D threw the trail away. -->
    <div class="map2d-layer" class:active={mapViewMode === '2d' || mapSwitch !== null} inert={mapSwitch !== null}>
      <Map
        bind:this={mapRef}
        playbackTrack={mapTrack}
        playbackPoint={playbackPoint}
        {nightMode2D}
        {trackColorMode}
        playbackAgl={replayAglResult}
        platformType={mapPlatformType}
        {modelOverride}
        {uiScale}
        fcVariant={replayFcVariant}
        {mapViewMode}
        onToggleMapView={toggleMapView}
        bind:viewMode={map2dViewMode}
        {vehiclePresent}
        miniControls={miniMapLocked}
        centerInsetRight={phoneMapInset}
        centerInsetBottom={phoneMapInsetBottom}
        radarActive={radarSettings.enabled}
        radarMapSettings={radarSettings.map}
        {radarReference}
        {radarRefAltM}
      />
    </div>
    <!-- 3D stays mounted (hidden) once opened, so toggling back is instant. -->
    {#if map3dEverOpened}
      <div
        class="map3d-layer"
        class:active={mapViewMode === '3d' || mapSwitch !== null}
        class:switch-preroll={mapSwitch === '3d' && mapViewMode === '2d'}
        inert={mapSwitch !== null}
        bind:this={map3dLayerEl}
      >
        <Map3D
          centerInsetRight={phoneMapInset}
          centerInsetBottom={phoneMapInsetBottom}
          bind:this={map3dRef}
          active={mapViewMode === '3d'}
          playbackTrack={mapTrack}
          playbackPoint={playbackPoint}
          playbackAltRelative={replayAltRelative}
          playbackHeightsRev={trackHeightsRev}
          {replayStartEpochMs}
          {trackColorMode}
          playbackAgl={replayAglResult}
          platformType={mapPlatformType}
          {modelOverride}
          fcVariant={replayFcVariant}
          {mapViewMode}
          {vehiclePresent}
          map2dMode={map2dViewMode}
          onToggleMapView={toggleMapView}
          onCamFocus={() => updateRadarCenter()}
          radarActive={radarSettings.enabled}
          radarMapSettings={radarSettings.map}
          {radarRefAltM}
          {radarReference}
          {onIonTokenRejected}
        />
      </div>
    {/if}

  </div>
  </div><!-- .map-clip -->

  <!-- Toasts & alerts pinned to the MAIN APP FRAME (not the map): the map can shrink into the
       floating window or a widget tile, and map-bound banners would then cover that tiny tile. This
       container sits above everything in the content area so alerts stay readable. -->
  <!-- --toast-dock-inset = the open left-docked panel's right edge (0 when none). Both banners lie UNDER the
       panels, so one with no room beside a panel never covers its controls. -->
  <div class="app-toasts" inert={dbCompacting} style:--toast-dock-inset="{panelHidden ? 0 : $panelDockRight}px">
    <!-- Conflict-alert banner (renders nothing when idle). -->
    <RadarAlertBanner {interfaceSettings} />
    <!-- FC system messages (MAVLink STATUSTEXT), their session history and the pinned GCS notices. -->
    <StatusTextToasts replay={showPlayer} />
  </div>
  <!-- Multi-vehicle group commands, bottom-centre (renders nothing with fewer than 2 MAVLink vehicles;
       behind the fleet feature gate). A control bar, so it stays over the panels. -->
  {#if $fleetEnabled}
    <div class="app-toasts over-panels" inert={dbCompacting} style:--toast-dock-inset="{panelHidden ? 0 : $panelDockRight}px">
      <GroupCommandBar />
    </div>
  {/if}

  <!-- Floating-frame map controls, top-level/unzoomed so they sit ABOVE the in-frame map: only the two
       corner handles (the map goes back by double-clicking the full-screen video). Not while parked. -->
  {#if mapFloating && $videoState.status === 'live' && !phoneUi && $videoState.floating}
    <div class="miniframe-ctl" style={mapFrameStyle}>
      <!-- The window's resize corner, redrawn above the map just inside the picture's top-right
           corner (this layer is unzoomed and sits at the inner box, hence the scale offsets). -->
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div
        class="mf-corner mf-grip"
        style="top:{3 * uiScale}px; right:{3 * uiScale}px; width:{26 * uiScale}px; height:{26 * uiScale}px; border-width:{floatBezel * uiScale}px; border-top-right-radius:{8 * uiScale}px;"
        onpointerdown={(e) => startFloatResize(e, { left: floatLeft, top: floatTop, width: floatW, height: floatH, vw: logicalW, vh: logicalH })}
        title={$t('video.resizeWindow')}
      ></div>
      <!-- The window's move handle, redrawn above the map in the picture's bottom-left corner — the
           only way to move the frame (a right-button / two-finger drag reaches the map instead). -->
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div
        class="mf-corner mf-move"
        style="bottom:{3 * uiScale}px; left:{3 * uiScale}px; width:{26 * uiScale}px; height:{26 * uiScale}px; padding:{uiScale}px; border-width:{floatBezel * uiScale}px; border-radius:{8 * uiScale}px;"
        onpointerdown={(e) => startFloatMove(e, { left: floatLeft, top: floatTop, width: floatW, height: floatH, vw: logicalW, vh: logicalH })}
        title={$t('video.moveWindow')}
      >
        <svg viewBox="0 0 24 24" aria-hidden="true">
          <path d="M12 3v18M3 12h18" />
          <path d="M9 6l3-3 3 3M9 18l3 3 3-3M6 9l-3 3 3 3M18 9l3 3-3 3" />
        </svg>
      </div>
    </div>
  {/if}
  <!-- Phone: the docked frame's size toggle, redrawn above the swapped-in map in the frame's
       top-left corner (PhoneVideoDock draws it in video mode — same corner, same look). -->
  {#if mapFloating && $videoState.status === 'live' && phoneUi && $videoState.floating}
    <div class="miniframe-ctl" inert={dbCompacting} style={mapFrameStyle}>
      <button
        class="mf-corner mf-size"
        style="top:{4 * uiScale}px; left:{4 * uiScale}px; width:{26 * uiScale}px; height:{26 * uiScale}px; padding:{2 * uiScale}px 0 0 {2 * uiScale}px; border-width:{4 * uiScale}px 0 0 {4 * uiScale}px; border-top-left-radius:{8 * uiScale}px;"
        onclick={togglePhoneDockCompact}
        title={$t('video.dockSize')}
        aria-label={$t('video.dockSize')}
      >
        <svg viewBox="0 0 24 24" aria-hidden="true">
          <path d="M6 6l12 12M6 6h6M6 6v6M18 18h-6M18 18v-6" />
        </svg>
      </button>
    </div>
  {/if}

  <!-- ======= UI CHROME LAYER — zoomed by --ui-scale ======= -->
  <div class="ui-scale" inert={dbCompacting}>

<!-- Dialogs render in the panels layer below — as .ui-scale children their z-index could
     never beat the in-frame mini-map either (same stacking-context wall as the panels). -->

{#if awaitingResumeReconnect}
  <div class="resume-banner">{$t('recovery.waitingBanner')}</div>
{/if}

<main
  class="app"
  class:rc-sticks-active={isMobile && activeTab === 'rc-control'}
  style:--grid-bottom-height={gridBottomHeight}
  style:--grid-side-width={gridSideWidth}
  style:--panel-bottom-reserve={panelBottomReserve}
>
  {#if phoneUi}
  <!-- ======= PHONE CHROME (Dev-Docs active/PHONE_UI.md) ======= -->
  <div class="phone-conn">
    <ConnectionPopout
      {telem}
      {ports}
      {bleDeviceList}
      {isBleScanning}
      {connStatus}
      {isConnecting}
      bind:selectedTransport
      bind:selectedProtocol
      bind:selectedPort
      bind:selectedBaud
      bind:tcpHost
      bind:tcpPort
      bind:portIsAuto
      bind:selectedBleDevice
      {baudRates}
      onConnect={handleConnect}
      onRescanBle={bleScanWindow}
    />
  </div>
  <!-- The column's glass layer (inside PhoneWidgetPanel) carries data-nv-clip for the video
       widget's hole — not this zone: a clip on the hit-testable root would let touches fall through. -->
  <div class="zone-phone-widgets">
    <PhoneWidgetPanel
      config={phoneWidgets}
      telem={widgetTelem}
      {interfaceSettings}
      onresize={(id) => patchPhoneWidgets(phoneCtrl.cyclePhoneWidgetSize(phoneWidgets, id))}
      onmove={phoneMoveToColumn}
      onmovetobottom={phoneMoveToBottom}
      bind:widthPx={phonePanelW}
    />
  </div>
  <!-- Bottom widget slots (PHONE_BOTTOM_WIDGETS.md) — under the chips and the docked video window
       in the stacking order; the drag ghost shared with the column sits over everything. -->
  <PhoneBottomBar
    config={phoneWidgets}
    telem={widgetTelem}
    {interfaceSettings}
    frameShift={phoneShift}
    leftReserve={navPanelOpen ? NAV_RAIL_RIGHT_PX : 0}
    onmovetobottom={phoneMoveToBottom}
    onmovetocolumn={phoneMoveToColumn}
    ontogglewide={() => patchPhoneWidgets(phoneCtrl.togglePhoneBottomWide(phoneWidgets))}
    bind:barH={phoneBarH}
  />
  <PhoneDragGhost telem={widgetTelem} {interfaceSettings} />
  <div class="phone-bottom-chips">
    <PhoneBottomChips {telem} />
  </div>
  <!-- Docked video window + its toggle (PHONE_VIDEO.md) — the phone's floating window. -->
  <PhoneVideoDock
    left={dockLeft}
    top={dockTop}
    width={dockW}
    height={dockH}
    widgetActive={phoneCtrl.isPhoneWidgetActive(phoneWidgets, 'videoFeed')}
    onopenpanel={showVideoPanel}
  />
  {#if phoneSearchShown}
    <div class="phone-map-search" style:--ms-bottom="{phoneSearchBottomPx}px">
      <MapSearch variant="phone" />
    </div>
  {/if}
  {:else}
  <!-- ======= TOOLBAR ======= -->
  <div class="zone-toolbar" bind:clientHeight={toolbarH}>
    <Toolbar
    {appVersion}
    mapSearchAvailable={!miniMapLocked}
    {telem}
    {ports}
    {bleDeviceList}
    {isBleScanning}
    {connStatus}
    {isConnecting}
    bind:selectedTransport
    bind:selectedProtocol
    bind:selectedPort
    bind:selectedBaud
    bind:tcpHost
    bind:tcpPort
    bind:portIsAuto
    bind:selectedBleDevice
    {baudRates}
    onConnect={handleConnect}
    relayOpen={relayPanelOpen}
    onToggleRelay={() => (relayPanelOpen = !relayPanelOpen)}
    onOpenRaw={() => (rawTelemetryOpen = true)}
    onOpenRc={() => selectTab('rc-control')}
    onRescanBle={bleScanWindow}
    fleetEnabled={$fleetEnabled}
  />
    <RelayPanel open={relayPanelOpen} />
  </div>
  {/if}

  <!-- ======= MAP (always fullscreen behind everything) ======= -->
  <!-- svelte-ignore a11y_click_events_have_key_events -->
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <!-- Full-size video shown in the main map zone whenever the map has jumped to another surface.
       Double-click brings the map back to the main full-screen view. -->
  {#if mapInFrame}
    <!-- Wrapper carries the inset + black backdrop; the video fills it with object-fit: contain so
         it scales to the window (full height/width) without distortion — bars where aspect differs. -->
    <div
      class="map-video-wrap"
      class:nv-active={$activeNativeSurfaces.has('main')}
      class:unobstructed={ufActive}
      bind:clientWidth={ufWrapW}
      bind:clientHeight={ufWrapH}
    >
      {#if ufActive}
        <!-- Thematic backdrop: a blurred, bare second map following the UAV — fills the area
             around the video box. Carries data-nv-clip, so the native-sink hole is cut into
             it like into the main map layer. -->
        <VideoBackdropMap replayPos={ufReplayPos} />
      {/if}
      <!-- Aspect-exact inner box: in unobstructed mode this is cut to the stream's aspect and
           centred (no letterbox bars — see ufBox); otherwise it just fills the wrapper. -->
      <div
        class="map-video-box"
        style={ufBox ? `left:${ufBox.left}px;top:${ufBox.top}px;width:${ufBox.w}px;height:${ufBox.h}px;` : ''}
        use:augmentHost={{ id: 'main', fit: 'contain' }}
      >
      {#if $videoState.nativeSink}
        <!-- Native decode sink (hole punch): the video is a hardware layer BELOW the WebView; this
             div is the transparent hole it shows through. Highest surface priority — full-screen
             video beats every other surface. See controllers/nativeVideo. -->
        <!-- svelte-ignore a11y_no_static_element_interactions -->
        <div
          class="native-hole"
          class:armed={$activeNativeSurfaces.has('main')}
          use:nativeSurface={'main'}
          ondblclick={mouseDoubleClick(() => setMapLocation('main'))}
          use:doubleTap={() => setMapLocation('main')}
        >
          {#if !$activeNativeSurfaces.has('main')}<span>{$t('video.sinkElsewhere')}</span>{/if}
        </div>
      {:else if $videoState.mjpegUrl}
        <!-- Native / MJPEG feed (no MediaStream): drawn by the off-thread reader where the WebView
             allows it, otherwise the plain <img> multipart stream. -->
        {#if $canvasSink}
          <!-- svelte-ignore a11y_no_static_element_interactions -->
          <canvas
            class="map-video"
            class:mirror={$videoState.mirror} class:rot180={$videoState.rotate180}
            use:mjpegSink
            ondblclick={mouseDoubleClick(() => setMapLocation('main'))}
          use:doubleTap={() => setMapLocation('main')}
          ></canvas>
        {:else}
          <!-- svelte-ignore a11y_no_static_element_interactions -->
          <!-- svelte-ignore a11y_missing_attribute -->
          <img
            class="map-video"
            class:mirror={$videoState.mirror} class:rot180={$videoState.rotate180}
            src={$videoState.mjpegUrl}
            ondblclick={mouseDoubleClick(() => setMapLocation('main'))}
          use:doubleTap={() => setMapLocation('main')}
            onerror={reportMjpegError}
          />
        {/if}
      {:else}
        <!-- svelte-ignore a11y_no_static_element_interactions -->
        <!-- svelte-ignore a11y_media_has_caption -->
        <video
          class="map-video"
          class:mirror={$videoState.mirror} class:rot180={$videoState.rotate180}
          bind:this={mapVideoEl}
          autoplay
          muted
          playsinline
          ondblclick={mouseDoubleClick(() => setMapLocation('main'))}
          use:doubleTap={() => setMapLocation('main')}
        ></video>
      {/if}
      </div>
    </div>
  {/if}
  <!-- One overlay for every video surface: it moves itself into the active augmentHost. -->
  {#if $videoAugment.enabled && $videoState.status === 'live' && !$videoState.replay}<VideoAugment aspect={$videoState.aspect || 16 / 9} />{/if}

  <!-- Map lives in the unzoomed `.layer-map` above (see docs/archive/UI_SCALING.md). -->

  <LogPlayer
    {showPlayer}
    {selectedFlight}
    {playbackPlaying}
    {playbackSpeed}
    {playbackCurrentMs}
    {playbackTotalMs}
    trackLength={selectedTrackWithPosition.length}
    {playbackIndex}
    onClose={closePlayer}
    onSeekToStart={seekToStart}
    onSeek={seekPlayback}
    onTogglePlayPause={togglePlayPause}
    onCycleSpeed={cyclePlaybackSpeed}
    onScrub={scrubPlayback}
    onScrubStart={scrubStart}
    onScrubEnd={scrubEnd}
    {trackColorMode}
    onTrackColorModeChange={(mode) => { trackColorMode = mode; }}
    onExpandedChange={(v) => { playerExpanded = v; }}
    {modelOverride}
    onModelOverrideChange={(v) => { modelOverride = v; }}
    playbackTrack={mapTrack}
    replayAgl={replayAglShown}
    {warnAltitudeM}
    altitudeUnit={interfaceSettings.altitudeUnit}
    speedUnit={interfaceSettings.speedUnit}
    {replaySource}
    hasLinkedPartner={selectedFlight?.linked_flight_id != null && linkedPartnerTrack.length > 0}
    onSwitchSource={switchReplaySource}
    hiresAvailable={hiresAllowed}
    {hiresActive}
    {hiresParsing}
    onHiresToggle={(active) => { void toggleHires(active); }}
    hiresRecord={hiresPoint}
  />


  <!-- ======= FLOATING NAV PANEL SYSTEM ======= -->
  <!-- The rail lives here in .app; the panels themselves render in the panels layer AFTER
       .ui-scale so they stack above the in-frame mini-map — see that layer's comment. -->
  <NavRail
    open={navPanelOpen}
    activeTab={railActiveTab}
    activeHidden={panelHidden}
    tabs={railTabs}
    onToggle={toggleNavPanel}
    onSelectTab={selectTab}
  />

  {#if !phoneUi}
  <!-- ======= BOTTOM WIDGET PANEL ======= -->
  <div class="zone-bottom-dock" class:zone-hidden={!$layout.bottomDock.visible} class:panel-editing={widgetEditMode} bind:this={bottomDockEl} bind:clientWidth={bottomDockW} bind:clientHeight={bottomDockH} style:padding-left="{videoReserveDock}px">
    <div class="panel-bottom-wrap">
      <!-- Edit mode (both docks share it): entered by a long-press on a widget, left by a click
           outside the docks or Escape — the panels own the gesture, the flag lives here. -->
      <WidgetPanel
        widgetIds={panels.bottom}
        orientation="horizontal"
        availableVmin={bottomAvailUnits}
        pxPerVmin={bottomPxPerUnit}
        smallBoost={isPhonePortrait ? 1.5 : isTablet ? 1.4 : 1}
        sizes={panels.sizes ?? {}}
        idleIds={idleWidgetIds}
        bind:crossPx={bottomPanelCrossPx}
        telem={widgetTelem}
        bind:editing={widgetEditMode}
        {interfaceSettings}
        onreorder={handleReorder}
        onreceive={handleReceive}
        onresize={handleResize}
        panelId="bottom"
      />
    </div>
  </div>

  <!-- ======= FLOATING VIDEO WINDOW (+ its show/hide toggle) ======= -->
  <FloatingVideoWindow left={floatLeft} top={floatTop} width={floatW} height={floatH} vw={logicalW} vh={logicalH} />

  <!-- ======= RIGHT WIDGET PANEL ======= -->
  <div class="zone-side-dock" class:zone-hidden={!$layout.sideDock.visible} class:panel-editing={widgetEditMode} bind:clientWidth={sideDockW} bind:clientHeight={sideDockH}>
    <WidgetPanel
      widgetIds={panels.right}
      orientation="vertical"
      availableVmin={rightAvailUnits}
      pxPerVmin={sidePxPerUnit}
      smallBoost={isTablet ? 1.4 : 1}
      sizes={panels.sizes ?? {}}
      idleIds={idleWidgetIds}
      bind:crossPx={sidePanelCrossPx}
      telem={widgetTelem}
      bind:editing={widgetEditMode}
      {interfaceSettings}
      onreorder={handleReorder}
      onreceive={handleReceive}
      onresize={handleResize}
      panelId="right"
    />
  </div>

  <!-- ======= MAP CONTROLS RESERVED AREA ======= -->
  <div class="zone-map-controls">
    <!-- reserved for map control buttons (zoom, 3D toggle etc.) -->
  </div>
  {/if}

  <!-- ======= DEBUG PANEL (dev only) ======= -->
  {#if DEV_MODE && debugOpen && DebugPanelCmp}
    <DebugPanelCmp onclose={() => debugOpen = false} />
  {/if}

  <!-- ======= STATUS BAR ======= -->
  {#if !phoneUi}
  <div class="zone-status-bar">
    <StatusBar
      {connStatus}
      {fcInfo}
      {telem}
      connectionPort={$connection.port}
      devMode={DEV_MODE}
      bind:debugOpen
    />
  </div>
  {/if}
</main>
  </div><!-- .ui-scale -->

  <!-- ======= FLOATING PANELS LAYER — scaled like .ui-scale, ABOVE the in-frame mini-map ======= -->
  <!-- .ui-scale is one stacking context (its transform), so nothing in it can stack over the unzoomed
       in-frame map (z2) / its controls (z3): panels + modal dialogs live in this second, identically-scaled
       layer (z4), whose host replicates .app's positioning context and grid vars for PanelShell. -->
  <div class="ui-scale panels-layer">
    <!-- Everything in this layer except CompactDbModal (below) goes inert while it shows; the wrapper
         adds no box (display: contents), so geometry and stacking stay as they were. -->
    <div class="panels-inert" inert={dbCompacting}>
    <div
      class="panels-host"
      class:panels-hidden={panelHidden}
      style:--grid-bottom-height={gridBottomHeight}
      style:--grid-side-width={gridSideWidth}
      style:--panel-bottom-reserve={panelBottomReserve}
    >
      <!-- Floating panels — all on the panel framework (docs/active/PANEL_FRAMEWORK.md). Each is a
           self-positioned PanelShell; terrain is its own overlay below. -->
      {#if navPanelOpen && !terrainOpen}
        {#if activeTab === 'uav-info'}
          <UavInfoPanel
            {connStatus}
            {fcInfo}
            onOpenVehicle={(id) => {
              showTab('logbook');
              vehicleManagerOpen.set(true);
              vehicleManagerSelectedId.set(id);
            }}
          />
        {:else if activeTab === 'settings'}
          <SettingsPanel
            localeValue={$locale ?? 'en'}
            {uiScale}
            stayAwake={$settings.stayAwake}
            {mapProvider}
            {mapCacheMaxMB}
            {cacheStats}
            {cesiumIonToken}
            {altitudeCurtain3D}
            {realLighting3D}
            {buildings3D}
            {logReplayTime}
            {nightMode2D}
            lowPower3D={$settings.lowPower3D}
            detail3D={$settings.detail3D}
            {gcsMode}
            userLocation={$userGeoLocation}
            onGeoCheck={requestUserLocation}
            defaultProtocol={$settings.defaultProtocol}
            {attitudeRateHz}
            {positionRateHz}
            {airspeedEnabled}
            {windEnabled}
            directionLines={$settings.directionLines}
            turnPreview={$settings.turnPreview}
            {mavlinkTelemetryLevel}
            mavlinkContext={$connection.status === 'connected' ? $connection.protocolType === 'mavlink' : selectedProtocol === 'mavlink'}
            {flightLoggingEnabled}
            {flightRecordingEnabled}
            {flightLogRawEnabled}
            {flightLogRawAlways}
            {flightLogDbPath}
            {defaultFlightLogPath}
            {flightLogRawPath}
            {defaultRawLogPath}
            {defaultWpAltitudeM}
            {defaultPhTimeSec}
            {warnAltitudeM}
            batteryAlertPct={$settings.batteryAlertPct}
            {systemMessages}
            systemMessageSound={$settings.systemMessageSound ?? true}
            {logLevel}
            {interfaceSettings}
            radar={radarSettings}
            airspace={airspaceSettings}
            rcControl={$settings.rcControl}
            telemetryApi={$settings.telemetryApi}
            updateCheck={$settings.updateCheck}
            {isWidgetActive}
            {getWidgetPanelLabel}
            onPatch={applySettingsPatch}
            onSetCacheMaxMB={setCacheMaxMB}
            onClearCache={clearCache}
            onCompactDb={compactDb}
            onExportDatabase={() => { if (!refusedDuringLogImport()) void exportDatabase(flightLogDbPath, dbTransferUi); }}
            onImportDatabase={() => void importDatabaseFile()}
            onRemoveOriginalLogs={async (count, sizeBytes) => {
              if (refusedDuringLogImport()) return;
              await removeOriginalLogs(flightLogDbPath, count, sizeBytes, dbTransferUi);
              // An open flight may have lost its original log: HI-RES is decided when a flight opens.
              forgetDatabaseContent(false);
            }}
            onExportAllFlights={() => void exportAllFlights(flightLogDbPath, dbTransferUi)}
            onChooseFlightLogPath={chooseFlightLogPath}
            onResetFlightLogPath={resetFlightLogPath}
            onChooseRawLogPath={chooseRawLogPath}
            onResetRawLogPath={resetRawLogPath}
            onToggleWidget={toggleWidget}
          />
        {:else if activeTab === 'logbook'}
          <!-- .logbook-host: the collapse-anywhere hit-test's notion of "inside the logbook". -->
          <div class="logbook-host" style="display: contents">
          <LogbookPanel
            {flightLoggingEnabled}
            dbIncompatible={logbookDbIncompatible}
            {logbookMinimized}
            {logbookLoading}
            {blackboxImporting}
            {blackboxImportProgress}
            {flightSummaries}
            {selectedFlight}
            {selectedFlightId}
            {selectedFlightTrackCount}
            {interfaceSettings}
            bind:selectedFlightNotes
            bind:weatherTempC
            bind:weatherWindMs
            bind:weatherWindDir
            bind:weatherDesc
            bind:weatherEditing
            onExpand={expandLogbook}
            onLoadLogbook={loadLogbook}
            onImport={importFlightLog}
            onSelectFlight={selectFlight}
            onSaveNotes={saveSelectedFlightNotes}
            onSaveWeather={saveSelectedFlightWeather}
            onSaveCraftName={saveSelectedFlightCraftName}
            onSavePlatformType={saveSelectedFlightPlatformType}
            onSavePilot={saveSelectedFlightPilot}
            onDeleteFlight={removeSelectedFlight}
            onExportFlights={exportFlightsToKflight}
            onDeleteFlights={(ids) => { void removeFlights(ids); }}
            onExportBlackbox={exportBlackbox}
            onDeleteBlackbox={deleteBlackbox}
            {blackboxFileInfo}
            onExportTrack={exportTrack}
            dbPath={activeDbPath}
            fileMode={openedLogs ? { fileNames: openedFileNames } : null}
            canOpenLog={canOpenLogFile}
            onOpenLog={() => { void openLogFileDialog(); }}
            onImportOpened={() => { void importOpenedLogs(); }}
            onCloseOpened={() => { void closeOpenedLog(); }}
            onImportOpenedFlight={(id) => { void importOpenedFlight(id); }}
            onDismissOpenedFlight={(id) => { void dismissOpenedFlight(id); }}
          />
          </div>
        {:else if activeTab === 'mission'}
          <MissionPanel />
        {:else if activeTab === 'control'}
          <MavCommandPanel />
        {:else if activeTab === 'fleet'}
          <FleetPanel />
        {:else if activeTab === 'rc-control'}
          {#if isMobile}
            <VirtualSticks />
          {:else}
            <RcControlPanel />
          {/if}
        {:else if activeTab === 'fc-config' && fcConfigTabAvailable}
          <FcConfigPanel />
        {:else if activeTab === 'radar'}
          <RadarPanel radar={radarSettings} {interfaceSettings} referencePoint={radarReferenceExact} mspSupported={mspAdsbSupported} mainSerialPort={$connection.status === 'connected' && $connection.transportType === 'serial' ? selectedPort || null : null} mainUdpPort={selectedTransport === 'udp' ? tcpPort : null} onPatch={applySettingsPatch} />
        {:else if activeTab === 'airspace'}
          <!-- .airspace-host: the file drop's notion of "on the Airspace Manager". -->
          <div class="airspace-host" style="display: contents">
          <!-- Re-init the panel on connect/disconnect + when the FC's geozone/fence capability resolves
               (loaded async after connect) so an already-open panel reflects the new FC without a tab switch. -->
          {#key `${$connection.status}-${geozonesAvailable}-${fenceAvailable}-${rallyAvailable}`}
            <AirspaceManagerPanel reference={radarReference} uav={airspaceUav} mapFollows={mapViewMode === '2d' && map2dViewMode !== 'free'} distanceUnit={interfaceSettings.distanceUnit} onerror={(m) => (errorMsg = m)} layerDragging={fileDrop.zones?.panel?.tab === 'airspace'} {layerDrops} />
          {/key}
          </div>
        {:else if activeTab === 'video'}
          <VideoPanel dbPath={flightLogDbPath} transferUi={dbTransferUi} />
        {:else if DEV_MODE && activeTab === 'dev-playground'}
          <PanelPlayground initial="compact" label="DEV Playground" />
        {/if}
      {/if}

      <!-- ======= TERRAIN ANALYSIS OVERLAY ======= -->
      {#if terrainOpen}
        <TerrainAnalysisPanel track={selectedTrackWithPosition} live={isPrimaryConnected} {interfaceSettings} confirm={showDialog} />
      {/if}
    </div>
    <!-- Phone: the dev Debug toggle lives in the PANELS layer so it stays reachable over an open panel; the
         arming / sensor chips stay under the panels (they still peek out). Dialogs keep their higher z. -->
    {#if phoneUi && DEV_MODE}
      <div class="phone-debug-btn">
        <PhoneDebugButton bind:debugOpen />
      </div>
    {/if}
    <!-- Modal windows live in this layer: in the main UI layer they would lie under the panels. -->
    {#if hiresParsing}
      <HiresParseModal progress={hiresProgress} estimateBytes={hiresEstimateBytes} />
    {/if}
    {#if rawTelemetryOpen && connStatus === 'connected'}
      <RawTelemetryModal {telem} onclose={() => (rawTelemetryOpen = false)} />
    {/if}
    <SystemSwitchDialog />
    <MissionDialogHost />
    <ConfirmDialog bind:this={confirmDialog} />
    {#if dbUpgrade}
      <DbUpgradeNotice title={$t('settings.dbUpgradeTitle')} message={$t('settings.dbUpgradeMsg', { values: { size: formatBackupSize(dbUpgrade.size_bytes) } })} />
    {:else if dbMoveBusy}
      <DbUpgradeNotice title={$t(`settings.dbMove.${dbMoveBusy}BusyTitle`)} message={$t('settings.dbMove.busyMsg')} />
    {:else if dbTransferNotice}
      <DbUpgradeNotice title={dbTransferNotice.title} message={dbTransferNotice.message} />
    {/if}
    <UpdateDialog />
    <CesiumKeyPrompt bind:open={cesiumKeyPromptOpen} rejected={cesiumKeyRejected} onSave={cesiumKeySave} onRemindLater={cesiumKeyRemindLater} onIgnore={cesiumKeyIgnore} />
    <EndFlightDialog bind:this={endFlightDialog} {interfaceSettings} />
    <RecoveryPrompt bind:this={recoveryPrompt} />
    <DisconnectArmedDialog bind:this={disconnectArmedDialog} />
    <!-- In this layer, or an open panel (the phone's full-width logbook) covers the message. -->
    <ErrorToast message={errorMsg} onclose={() => (errorMsg = "")} />
    </div><!-- .panels-inert -->
    {#if dbCompacting}
      <CompactDbModal />
    {/if}
  </div>

  <!-- Cursor-positioned overlays stay OUTSIDE the zoom so their fixed clientX/clientY
       coordinates are not multiplied by --ui-scale (they render unscaled but in the
       correct place; see docs/archive/UI_SCALING.md). -->
  <ContextMenu />
  <BatchEditPopup {interfaceSettings} />
  <ArduBatchEditPopup />
  {#if fileDrop.zones}
    <FileDropOverlay zones={fileDrop.zones} panelRect={fileDrop.panelRect} hover={fileDrop.hover} />
  {/if}
</div><!-- .ui-root -->

<style>
  /* Kite theme — floating panel layout. Palette derived from the INAV Configurator
     (https://github.com/iNavFlight/inav-configurator). */

  /* Continue-on-reconnect status banner (recovery, ADR-042) */
  .resume-banner {
    position: fixed;
    bottom: 36px;
    left: 50%;
    transform: translateX(-50%);
    z-index: 9000;
    padding: 8px 16px;
    font-size: 12px;
    font-weight: 600;
    color: #cfe8f5;
    background: rgba(26, 107, 148, 0.92);
    border: 1px solid #2590c8;
    border-radius: 6px;
    box-shadow: 0 4px 16px rgba(0, 0, 0, 0.45);
    pointer-events: none;
  }

  :global(html) {
    height: 100%;
  }

  :global(body) {
    margin: 0;
    padding: 0;
    height: 100%;
    font-family: 'Segoe UI', Tahoma, sans-serif;
    background-color: #3d3f3e;
    color: #e0e0e0;
    overflow: hidden;
    /* Block accidental text selection on drag everywhere (UI is app-like, not a document) */
    user-select: none;
    -webkit-user-select: none;
  }

  /* …but keep text selectable in real text-entry controls */
  :global(input),
  :global(textarea),
  :global([contenteditable="true"]) {
    user-select: text;
    -webkit-user-select: text;
  }

  /* Leaflet tooltips live in the unzoomed map: scale them via font-size + padding, since Leaflet's inline
     positioning transform would override a CSS transform. Base values match Leaflet defaults. */
  :global(.leaflet-tooltip) {
    font-size: calc(12px * var(--ui-scale, 1));
    padding: calc(6px * var(--ui-scale, 1)) calc(8px * var(--ui-scale, 1));
  }

  /* Global UI scaling (Dev-Docs archive/UI_SCALING.md): `.ui-scale` holds the chrome, scaled by --ui-scale
     and sized /scale to fill the page; `.layer-map` keeps the map unscaled. % of the page, never vw / vh:
     on iPad a viewport unit can stay stale after the app returns from the background. */
  .ui-root {
    position: relative;
    width: 100%;
    height: 100%;
    overflow: hidden;
  }
  .ui-scale {
    position: absolute;
    top: 0;
    left: 0;
    width: calc(100% / var(--ui-scale, 1));
    height: calc(100% / var(--ui-scale, 1));
    /* transform: scale(), not `zoom`: WebKitGTK does not support CSS `zoom`. With origin 0 0 it maps
       logical→viewport ×scale, as the offset/rect math expects. */
    transform: scale(var(--ui-scale, 1));
    transform-origin: 0 0;
    z-index: 1;
  }
  /* Second scaled layer for the floating panels + modal dialogs: above the in-frame mini-map
     (z2) and its top-level corner controls (z3) — see the template comment at the layer. */
  .ui-scale.panels-layer {
    z-index: 4;
  }
  /* The host mirrors .app: a full-size positioning context for the self-positioned PanelShells
     that must NOT eat pointer events itself, or the map/chrome below would go dead. */
  .panels-layer .panels-host {
    position: relative;
    width: 100%;
    height: 100%;
    pointer-events: none;
  }
  .panels-host > :global(*) {
    pointer-events: auto;
  }
  .panels-inert {
    display: contents;
  }

  .app {
    display: grid;
    height: 100%;
    position: relative;
    grid-template-rows: 53px 1fr var(--grid-bottom-height) 24px;
    grid-template-columns: 62px 1fr var(--grid-side-width) 54px;
    grid-template-areas:
      "toolbar      toolbar      toolbar      toolbar"
      "nav-rail     panel        side-dock    side-dock"
      "nav-rail     bottom-dock  bottom-dock  map-controls"
      "status-bar   status-bar   status-bar   status-bar";
  }

  /* The chrome sits ABOVE the unzoomed map, so its empty centre must pass pointer events through —
     BOTH `.ui-scale` and `.app`, or the parent eats them. Solid children re-capture; the widget docks
     + map-controls stay click-through so the map drags under them. */
  .ui-scale {
    pointer-events: none;
  }
  .ui-scale > :global(*) {
    pointer-events: auto; /* dialogs (and .app, immediately overridden below) */
  }
  .app {
    pointer-events: none;
  }
  .app > :global(*) {
    pointer-events: auto;
  }
  .app > :global(.zone-bottom-dock),
  .app > :global(.zone-side-dock),
  .app > :global(.zone-map-controls) {
    pointer-events: none;
  }

  /* ── Grid zone wrappers ─────────────────────────────────── */
  .zone-toolbar {
    grid-area: toolbar;
    z-index: 200;
  }

  /* Mobile top safe-area: the iOS status bar (clock/battery/notch) overlays the toolbar. Grow the
     toolbar grid row by the safe-area inset, pad the toolbar content down into the visible strip, and
     push the top-anchored map/video/toast layers down to match so nothing hides under the status bar. */
  :global(html.is-mobile) .app {
    grid-template-rows: calc(53px + var(--safe-top, 0px)) 1fr var(--grid-bottom-height) 24px;
  }
  :global(html.is-mobile) .zone-toolbar {
    padding-top: var(--safe-top, 0px);
    box-sizing: border-box;
  }
  :global(html.is-mobile) .layer-map {
    /* Track the live toolbar height (includes the status-bar inset) so the map starts exactly at the
       bar's bottom edge, with no grey strip below the blue divider when the bar is collapsed/short. */
    top: calc(var(--toolbar-h, 53px) * var(--ui-scale, 1));
  }
  /* Mobile (phone + tablet): hand all touch gestures on the map to Leaflet (pan + pinch). Without
     touch-action:none the iOS WebView swallows the single-finger drag (only pinch/zoom-buttons work).
     Scoped to the map so panel scrollers keep their native touch scrolling. */
  :global(html.is-mobile) .layer-map,
  :global(html.is-mobile) .layer-map :global(.leaflet-container) {
    touch-action: none;
  }
  :global(html.is-mobile) .map-video-wrap {
    top: var(--toolbar-h, 53px);
  }
  /* Phone: no toolbar / status bar — the swapped-in video fills the MAP AREA (it ends at the widget
     column and rides along when the replay player pushes the column aside), so the picture is
     centred in the uncovered area like the map's follow target, not on the screen. */
  :global(html.is-phone) .map-video-wrap {
    top: 0;
    bottom: 0;
    right: calc(var(--phone-panel-w, 0px) - var(--phone-shift, 0px));
    transition: right 0.3s ease;
  }
  /* Video primary: the frame's mini map parks off screen with it (left on the desktop, right behind the
     column on the phone). Phone touches: pinch zoom + long-press relayed to the tile (PhoneWidgetPanel);
     touch-free while the grid is in edit mode. Desktop counterpart: `.edit-passive`. */
  .layer-map.in-frame {
    transition: transform 0.3s ease;
  }
  :global(html.phone-editing) .layer-map.in-frame,
  :global(html.phone-editing) .layer-map.in-frame :global(*),
  .layer-map.edit-passive,
  .layer-map.edit-passive :global(*) {
    pointer-events: none !important;
  }
  .layer-map.in-frame.parked {
    transform: translateX(-100vw);
  }
  :global(html.is-phone) .layer-map.in-frame.parked {
    transform: translateX(100vw);
  }
  /* Clipping wrapper: transparent on the desktop; on the phone it bounds the mini map to the map area
     (docked frame) or the column's tile box (widget). It takes no pointer events; the map layer opts in. */
  .map-clip {
    position: absolute;
    inset: 0;
    pointer-events: none;
  }
  .map-clip > .layer-map {
    pointer-events: auto;
  }
  /* clip-path, NOT a smaller box: the map layer's inline left/top are viewport coordinates, and a
     wrapper with its own offset would move their origin. clip-path creates a stacking context, so
     the wrapper takes the in-frame layer's z-index (2, above .ui-scale) while it clips. */
  :global(html.is-phone) .map-clip.clip-map-area {
    clip-path: inset(0 calc(var(--phone-panel-w, 0px) - var(--phone-shift, 0px)) 0 0);
    z-index: 2;
  }
  :global(html.is-phone) .map-clip.clip-column {
    clip-path: inset(
      var(--phone-pad, 4px)
      calc(var(--phone-pad, 4px) + var(--safe-right, 0px))
      var(--phone-pad, 4px)
      calc(100vw - var(--phone-panel-w, 0px) + var(--phone-shift, 0px) + var(--phone-pad, 4px))
    );
    z-index: 2;
  }
  /* Editing the grid: the mini map drops UNDER the column (dimmed through the glass) so the tile's
     own edit chrome — the resize button — is on top and reachable. */
  :global(html.phone-editing) .map-clip.clip-column {
    z-index: 0;
  }
  :global(html.is-mobile) .app-toasts {
    top: var(--safe-top, 0px);
  }

  /* Phone portrait: the toolbar wraps to several lines (Toolbar.svelte), so its grid row sizes to content
     and the nav rail / panels below are pushed down instead of tucked under it. */
  @media (max-width: 600px) {
    :global(html.is-mobile) .app {
      /* Bottom bar hidden on phone (redundant with the collapsed top strip; arming moves into it). The
         last row is kept as a thin strip (home-indicator inset + room for the Leaflet label) so the HUD
         sits above it and the label is not covered; the map runs full-height behind it. */
      grid-template-rows: auto 1fr var(--grid-bottom-height) calc(var(--safe-bottom, 0px) + 20px);
      /* Reclaim the left nav-rail column for the bottom dock (NavRail is absolutely positioned, so its
         grid cell is empty): gives the HUD tiles the full left-to-right width on phone and uses the
         empty space on the left. Map controls keep the right column. */
      grid-template-areas:
        "toolbar      toolbar      toolbar      toolbar"
        "nav-rail     panel        side-dock    side-dock"
        "bottom-dock  bottom-dock  bottom-dock  map-controls"
        "status-bar   status-bar   status-bar   status-bar";
    }
    /* Redundant on phone (same status as the top strip); hidden. */
    :global(html.is-mobile) .zone-status-bar {
      display: none;
    }
    /* Map runs all the way to the bottom edge (behind the home indicator) so there is no grey strip. */
    :global(html.is-mobile) .layer-map {
      bottom: 0;
    }
    /* Top-align the right side dock so MODE sits just under the toolbar; 8px matches the panel/nav-rail offset. */
    :global(html.is-mobile) .zone-side-dock {
      align-items: flex-start;
      padding-top: 8px;
    }
  }

  /* Map layer — UNZOOMED overlay over the content area; offsets track the zoomed toolbar (53px) and status
     bar (24px) × --ui-scale. z0 behind the chrome; .in-frame flips it above and uses the inline rect. */
  .layer-map {
    position: absolute;
    /* No-JS fallback only: the inline `mapLayerStyle` overrides top/bottom rounded to whole px (fractional
       origins give WebKitGTK hairline tile seams). */
    top: calc(53px * var(--ui-scale, 1));
    left: 0;
    right: 0;
    bottom: calc(24px * var(--ui-scale, 1));
    z-index: 0;
    overflow: hidden;
  }
  /* Both map overlays stay mounted and hide with visibility, not display: that keeps their box
     size, so Leaflet and Cesium come back without a resize dance. */
  .map2d-layer,
  .map3d-layer {
    position: absolute;
    inset: 0;
  }
  /* Each a stacking context of its own, 3D above: Leaflet's panes carry z-indices of several hundred and
     would otherwise cover the 3D layer whenever both show (the seamless switch). */
  .map2d-layer { z-index: 0; }
  .map3d-layer { z-index: 1; }
  .map2d-layer:not(.active),
  .map3d-layer:not(.active) {
    visibility: hidden;
    pointer-events: none;
  }
  /* Seamless switch: the 3D layer renders unseen until the globe has its tiles (both layers are inert meanwhile). */
  .map3d-layer.switch-preroll {
    opacity: 0;
  }
  .layer-map.in-frame {
    top: auto;
    right: auto;
    bottom: auto; /* left/top/width/height come from the inline rect */
    z-index: 2; /* above .ui-scale (z:1): into the floating frame body; frame draws the border */
    border-radius: 5px; /* = the frame's inner box / the widget tile */
  }
  /* Hide the Leaflet attribution while the map is in the tiny floating frame: it's illegible there
     and tapping it navigates the whole webview to an inescapable page. (Stays on the full map.) */
  .layer-map.in-frame :global(.leaflet-control-attribution) {
    display: none;
  }
  /* Toasts & alerts container — pinned to the app frame's top, above the map/video layers (z2/z0) and under
     the panels. Zero-height (children are absolutely positioned) so it never blocks clicks. */
  .app-toasts {
    position: absolute;
    top: 0;
    left: 0;
    right: 0;
    z-index: 3; /* over the map and the main UI (2 / 1), under the panels layer (4) */
  }
  .app-toasts.over-panels {
    z-index: 40;
  }
  /* Mini-map frame controls — overlay the in-frame map's top corners (z above the map). */
  .miniframe-ctl {
    position: absolute;
    z-index: 3;
    pointer-events: none;
  }
  .mf-corner {
    position: absolute;
    top: 0;
    width: 26px;
    height: 26px;
    pointer-events: auto;
    box-sizing: border-box;
    touch-action: none;
  }
  /* Same look as FloatingVideoWindow's .fw-grip: an L in the bezel (widths inline, scaled). */
  .mf-grip {
    right: 0;
    background: transparent;
    border-style: solid;
    border-color: rgba(190, 190, 190, 0.4);
    border-left: none;
    border-bottom: none;
    cursor: nesw-resize;
  }
  .mf-grip:hover {
    border-color: rgba(190, 190, 190, 0.6);
  }
  /* Same look as FloatingVideoWindow's .fw-move: the rounded square with the four-way arrow in
     the bottom-left corner (box, border and padding inline, scaled). */
  .mf-move {
    top: auto;
    background: transparent;
    border-style: solid;
    border-color: rgba(190, 190, 190, 0.4);
    color: rgba(190, 190, 190, 0.4);
    cursor: grab;
  }
  .mf-move:hover {
    border-color: rgba(190, 190, 190, 0.6);
    color: rgba(190, 190, 190, 0.6);
  }
  .mf-move:active {
    cursor: grabbing;
  }
  .mf-move svg {
    display: block;
    width: 100%;
    height: 100%;
    fill: none;
    stroke: currentColor;
    stroke-width: 2.4;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
  /* Same look as PhoneVideoDock's .dw-size: the L in the top-left with the diagonal double arrow
     (box, border and padding inline, scaled). */
  .mf-size {
    left: 0;
    background: transparent;
    border-style: solid;
    border-color: rgba(190, 190, 190, 0.4);
    color: rgba(190, 190, 190, 0.4);
    cursor: pointer;
  }
  .mf-size:hover {
    border-color: rgba(190, 190, 190, 0.6);
    color: rgba(190, 190, 190, 0.6);
  }
  .mf-size svg {
    display: block;
    width: 100%;
    height: 100%;
    fill: none;
    stroke: currentColor;
    stroke-width: 2.4;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
  /* Full-size video shown in the content area when swapped (videoPrimary). The wrapper holds the
     chrome inset + black backdrop; the video fills it. */
  .map-video-wrap {
    position: absolute;
    top: 53px;
    left: 0;
    right: 0;
    bottom: 24px;
    background: #000;
    z-index: 0;
  }
  /* Native-sink hole: the wrapper stops painting while it holds the hardware video layer
     (the sink letterboxes on its own black backbuffer). */
  .map-video-wrap.nv-active {
    background: transparent;
  }
  /* Unobstructed fullscreen: the wrapper keeps its full-zone box (the blurred backdrop map fills it); only
     the video box retreats (ufBox). The wrapper stops painting black so the backdrop shows through. */
  .map-video-wrap.unobstructed {
    background: transparent;
  }
  /* Inner video box: fills the wrapper normally; in unobstructed mode ufBox cuts it to the stream's aspect
     (left+width beat the inset's right, top+height its bottom), framed with an accent border. border-box
     keeps the frame inside the aspect-exact rect. */
  .map-video-box {
    position: absolute;
    inset: 0;
  }
  .map-video-wrap.unobstructed .map-video-box {
    background: #000;
    border: 1px solid rgba(55, 168, 219, 0.35);
    box-sizing: border-box;
    /* Drop shadow — near-black right at the frame, fading out wide and soft: lifts the
       framed video clearly off the blurred backdrop map. */
    box-shadow: 0 0 6px rgba(0, 0, 0, 1), 0 6px 28px rgba(0, 0, 0, 0.85);
  }
  /* Native sink: the box must not paint either, or its black would sit ON TOP of the
     hardware layer below the WebView (same rule as .nv-active on the wrapper). The hole
     child handles its own armed/unarmed background; the border stays. */
  .map-video-wrap.unobstructed.nv-active .map-video-box {
    background: transparent;
  }
  .map-video-wrap .native-hole {
    position: absolute;
    inset: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    color: #888;
    font-size: 12px;
    background: #000;
  }
  .map-video-wrap .native-hole.armed {
    background: transparent;
  }
  /* width/height 100% (not auto) so the replaced <video> stretches to the wrapper instead of using
     its intrinsic stream resolution; object-fit: contain keeps the aspect ratio (letterbox bars). */
  .map-video {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: contain;
    display: block;
  }
  .map-video.mirror {
    transform: scaleX(-1);
  }
  .map-video.rot180 {
    transform: rotate(180deg);
  }
  .map-video.mirror.rot180 {
    transform: scaleY(-1);
  }
  .zone-bottom-dock {
    grid-area: bottom-dock;
    z-index: 100;
    display: flex;
    justify-content: center;
    /* The panel hugs the bottom edge: a dock of small tiles frees the space ABOVE it, next to the
       map/video (WIDGET_OVERHAUL.md D7). The zone's own height stays the L-unit reference. */
    align-items: flex-end;
    pointer-events: none;
    overflow: hidden;
    padding: 6px 0;
  }

  .zone-bottom-dock.panel-editing {
    pointer-events: auto;
  }

  /* When the on-screen RC sticks are up (mobile, rc-control tab) they cover the bottom ~46vh as a
     fixed overlay. Lift the HUD dock above the sticks so HOME/SPD/ALT/GPS stay visible instead of
     being obscured. VirtualSticks .vs-root is height: 46vh. */
  .app.rc-sticks-active .zone-bottom-dock {
    transform: translateY(calc(-46vh - 8px));
  }

  .zone-bottom-dock > * {
    pointer-events: auto;
  }

  .zone-side-dock {
    grid-area: side-dock;
    z-index: 100;
    display: flex;
    align-items: center;
    justify-content: flex-end;
    pointer-events: none;
    overflow: hidden;
    padding: 0 6px;
  }

  .zone-side-dock.panel-editing {
    pointer-events: auto;
  }

  .zone-side-dock > :global(*) {
    pointer-events: auto;
  }

  .zone-map-controls {
    grid-area: map-controls;
    z-index: 90;
    pointer-events: none;
  }

  /* ── Phone chrome (Dev-Docs active/PHONE_UI.md) ──────────────────────────────────────────
     One row: the map area plus the full-height widget column (--phone-panel-w). Declared after the
     is-mobile rules so it wins at equal specificity. */
  :global(html.is-phone) .app {
    /* minmax(0, 1fr): a plain 1fr row's min-height is its content — the column's two pages are 2× the panel
       height, so row, panel and pages grew each other in a loop. The row must be the viewport. */
    grid-template-rows: minmax(0, 1fr);
    grid-template-columns: 1fr var(--phone-panel-w, 0px);
    grid-template-areas: "main phone-widgets";
  }
  .zone-phone-widgets {
    grid-area: phone-widgets;
    z-index: 100;
    min-width: 0;
    min-height: 0;
    height: 100%;
    overflow: hidden;
    pointer-events: none;
    /* A compositor layer of its own, permanently: the docked video window slides BEHIND this column, and
       Chromium otherwise promotes/demotes the column around every slide — everything squashed with the
       glass vanished for a frame at both ends. */
    will-change: transform;
  }
  .zone-phone-widgets > :global(*) {
    pointer-events: auto;
  }
  /* The widget column slides right by --phone-shift while the full replay player needs more room than the
     burger-to-chain-link gap; the chain-link button rides along. A transform only, so the packer and the
     map centre are untouched. */
  .zone-phone-widgets {
    transform: translateX(var(--phone-shift, 0px));
    transition: transform 0.3s ease;
  }
  .phone-conn {
    position: absolute;
    top: calc(8px + var(--safe-top, 0px));
    right: calc(var(--phone-panel-w, 0px) + 8px - var(--phone-shift, 0px));
    z-index: 110;
    transition: right 0.3s ease;
  }
  /* Map search (phone): on top of the map's corner column, riding with the widget column; --ms-bottom stacks
     it above the visible buttons. The line opens left up to the burger, the hit list rises up to the safe
     edge. Over chips and tiles, under the panels (150 / 160); `fitBesidePanel` keeps it beside an open panel. */
  .phone-map-search {
    position: absolute;
    right: calc(var(--phone-panel-w, 0px) + 8px - var(--phone-shift, 0px));
    bottom: calc(var(--ms-bottom, 100px) + var(--safe-bottom, 0px));
    z-index: 120;
    transition: right 0.3s ease;
    --ms-line-max: calc(100vw - var(--phone-panel-w, 0px) + var(--phone-shift, 0px) - 8px - 38px - 6px - 62px - var(--safe-left, 0px));
    --ms-drop-max: calc(100vh - var(--ms-bottom, 100px) - var(--safe-bottom, 0px) - 38px - 6px - 8px - var(--safe-top, 0px));
  }
  /* Bottom-left corner: arming + sensor chips (under the panels), then the dev Debug button (panels layer),
     then the Leaflet attribution (--phone-bottom-w / --phone-debug-w, published by the components); the
     nav rail stops above the row. */
  .phone-bottom-chips {
    position: absolute;
    left: calc(12px + var(--safe-left, 0px));
    bottom: calc(8px + var(--safe-bottom, 0px));
    z-index: 110;
    pointer-events: none;
  }
  .phone-debug-btn {
    position: absolute;
    left: calc(var(--phone-bottom-w, 0px) + 8px);
    bottom: calc(8px + var(--safe-bottom, 0px));
    z-index: 170; /* over every panel (150 / 160), under the dialogs */
  }
  /* Toasts live in the TOP band between the burger (12 + 42 + 8) and the chain-link button (panel-w + 8 +
     42 + 8 from the right), as the replay player does; the container sits at --safe-top, so children start
     8px down, and the right edge rides along when the column slides out. */
  :global(html.is-phone) .app-toasts {
    left: calc(62px + var(--safe-left, 0px));
    right: calc(var(--phone-panel-w, 0px) - var(--phone-shift, 0px) + 58px);
    transition: right 0.3s ease;
    /* The system-message dock takes this off its --dock-shift (a viewport x) to centre in the band. */
    --toast-band-left: calc(62px + var(--safe-left, 0px));
  }
  /* The resume banner goes one row up (the chip row may hold the error toast at the same time — a
     failed reconnect attempt while waiting for one), centred between the nav rail and the map
     controls and capped to that gap. */
  :global(html.is-phone) .resume-banner {
    --band-l: calc(62px + var(--safe-left, 0px));
    --band-r: calc(100vw - var(--phone-panel-w, 0px) + var(--phone-shift, 0px) - 54px);
    left: calc((var(--band-l) + var(--band-r)) / 2);
    bottom: calc(46px + var(--safe-bottom, 0px) + var(--phone-bar-lift, 0px));
    max-width: calc(var(--band-r) - var(--band-l) - 16px);
    box-sizing: border-box;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    transition: left 0.3s ease;
  }

  /* Mobile: the zones around the map are permanent compositor layers — the floating window otherwise
     promotes/demotes every zone it overlaps, and the chrome vanished for a frame on each switch. Mobile
     only: on the desktop the raster is back within the frame, and the layers would cost texture memory. */
  :global(html.is-mobile) .zone-toolbar,
  :global(html.is-mobile) .zone-bottom-dock,
  :global(html.is-mobile) .zone-side-dock,
  :global(html.is-mobile) .zone-map-controls,
  :global(html.is-mobile) .zone-status-bar {
    will-change: transform;
  }
  .zone-status-bar {
    grid-area: status-bar;
    z-index: 200;
  }

  /* Zone hidden toggle — collapses zone content */
  .zone-hidden {
    visibility: hidden;
    pointer-events: none !important;
  }

  /* --- Bottom Widget Panel (inside .zone-bottom-dock) --- */

  .panel-bottom-wrap {
    display: flex;
    align-items: flex-end;
    gap: 6px;
    pointer-events: auto;
  }
  /* Narrow mobile: the HUD takes the full dock width. */
  @media (max-width: 600px) {
    :global(html.is-mobile) .panel-bottom-wrap {
      flex-direction: column;
      align-items: flex-end;
      gap: 4px;
      width: 100%;
    }
    :global(html.is-mobile) .panel-bottom-wrap > :global(.widget-panel) {
      width: 100%;
    }
  }

</style>
