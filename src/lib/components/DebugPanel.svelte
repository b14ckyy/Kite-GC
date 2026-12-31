<!--
  SPDX-License-Identifier: GPL-3.0-or-later
  Copyright (C) 2026 Marc Hoffmann (b14ckyy)
-->

<script lang="ts">
  import { listen } from "@tauri-apps/api/event";
  import { onMount, onDestroy } from "svelte";
  import { t } from 'svelte-i18n';
  import { get } from "svelte/store";
  import { radarAlertDebug, type AlertLevel } from "$lib/controllers/radarAlerts";
  import { gpsInject } from "$lib/stores/telemetry";
  import { liveHeightDebug } from "$lib/stores/liveHeight";
  import { settings } from "$lib/stores/settings";
  import { fleetEnabled, fleetGroupRecording, setFleetMode } from "$lib/stores/fleetMode";
  import { invoke } from "@tauri-apps/api/core";
  import { hidSnapshot } from "$lib/stores/hid";
  import { currentChannels } from "$lib/stores/rcProfiles";
  import { channelValues } from "$lib/stores/rcEngine";
  import { fcChannels } from "$lib/stores/rcMirror";
  import { boxName } from "$lib/helpers/inavModes";
  import { getPerf3dViewer, perf3dFps, perf3dForceContinuous, perf3dAttached, perf3dTimeOverride } from "$lib/stores/perf3d";
  import { videoState, videoRtcStats, nativeRtspStats, rtspBufferFrames, debugLinuxHoleSpike } from "$lib/stores/video";
  import { nativeHoleDebug } from "$lib/controllers/nativeVideo";
  import { isLinux } from "$lib/platform";
  import NumberStepper from "$lib/components/NumberStepper.svelte";
  import DebugTrainerTab from "$lib/components/DebugTrainerTab.svelte";
  import DebugFcConfigTab from "$lib/components/DebugFcConfigTab.svelte";
  import { mjpegStats, uiJankMs, startJankProbe, stopJankProbe } from "$lib/controllers/mjpegSink";
  import { activeVehicleId } from "$lib/stores/vehicles";
  import { activeFcModes } from "$lib/stores/fcModes";
  import { autopilotSystem } from "$lib/stores/autopilotContext";
  import { arduVehicleClass } from "$lib/stores/missionArdupilot";
  import { activeFcModesChecked, modeTableMatchesVehicle } from "$lib/controllers/vehicleControl";
  import { offeredModes, tableFor, type MavMode, type FcMode } from "$lib/helpers/mavModes";
  import { customMaps, customMapCoverage, customMapName, customTileDebug, type CustomTileDebugEntry } from "$lib/stores/customMaps";
  import { normalizeTileSize } from "$lib/config/mapProviders";
  import { customLayerZoom } from "$lib/helpers/tileTemplate";
  import { aeroDebug, aeroDebug3d, aeroDebugFetch, aeroDebugUav, type AeroCentre } from "$lib/stores/airspace";
  import { activeTurnSettings, turnPreviewDebug, turnPreviewEnabled, turnPreviewSystem, turnSettings } from "$lib/stores/turnPreview";
  import { planningSpeedMs, turnPreviewApproximate, type TurnSettings } from "$lib/helpers/turnPreviewModels";
  import { terrainLegModel, terrainLegParams, terrainLegParamsMissing } from "$lib/stores/terrainLegs";
  import { terrainSyncDebug } from "$lib/stores/terrainSync";

  let { onclose }: { onclose: () => void } = $props();

  type Tab = 'msp' | 'mavlink' | 'modes' | 'tunnel' | 'alerts' | 'telemetry' | 'rc' | 'trainer' | 'performance' | 'video' | 'fleet' | 'customMaps' | 'airspace' | 'turns' | 'fcConfig';
  let tab = $state<Tab>('msp');

  const TURN_MODELS: Record<TurnSettings['system'], string> = {
    inav10: 'INAV 10 coordinated turns', inav: 'INAV 7-9 turn smoothing', arduplane: 'ArduPlane L1', px4: 'PX4 NPFG',
  };
  const TURN_MODES = ['DIRECT', 'COORD_FLYBY', 'COORD_FLYOVER', 'COORD_FLYINTO'];
  const TURN_SMOOTHING = ['OFF', 'ON', 'ON-CUT'];
  /** The settings as read, by their firmware names. */
  function turnSettingRows(s: TurnSettings): [string, string][] {
    switch (s.system) {
      case 'inav10': return [
        ['nav_fw_bank_angle', `${s.bankDeg}°`], ['fw_reference_airspeed', `${Math.round(s.refSpeedMs * 100)} cm/s`],
        ['nav_fw_wp_turn_mode', TURN_MODES[s.turnMode] ?? String(s.turnMode)],
        ['nav_fw_wp_tracking_accuracy', s.turnMode === 2 ? `${s.trackingM} m` : 'not read'],
      ];
      case 'inav': return [
        ['nav_fw_bank_angle', `${s.bankDeg}°`], ['fw_reference_airspeed', `${Math.round(s.refSpeedMs * 100)} cm/s`],
        ['nav_fw_wp_turn_smoothing', TURN_SMOOTHING[s.smoothing] ?? String(s.smoothing)],
        ['nav_fw_loiter_radius', s.smoothing !== 0 ? `${Math.round(s.loiterM * 100)} cm` : 'not read'],
        ['nav_fw_wp_tracking_accuracy', String(s.trackingM)],
      ];
      case 'arduplane': return [
        ['WP_RADIUS', `${s.wpRadiusM} m`], ['NAVL1_PERIOD', `${s.l1Period} s`], ['NAVL1_DAMPING', String(s.l1Damping)],
        ['AIRSPEED_CRUISE / TRIM_ARSPD_CM', `${s.cruiseMs.toFixed(1)} m/s`], ['ROLL_LIMIT_DEG / LIM_ROLL_CD', `${s.rollLimitDeg}°`],
      ];
      case 'px4': return [
        ['NPFG_PERIOD', `${s.npfgPeriod} s`], ['NPFG_DAMPING', String(s.npfgDamping)], ['FW_AIRSPD_TRIM', `${s.trimMs.toFixed(1)} m/s`],
        ['FW_R_LIM', `${s.rollLimitDeg}°`],
      ];
    }
  }

  /** Only where the model plans with the mission's speed (not INAV 7-9). */
  function turnSpeedSource(s: TurnSettings, missionSpeedMs: number | null): string {
    if (missionSpeedMs == null || s.system === 'inav') return '';
    return s.system === 'inav10' ? ' (WP)' : ' (DO_CHANGE_SPEED)';
  }

  function aeroCentreText(c: AeroCentre | null | undefined): string {
    return c ? `${c.lat.toFixed(4)}, ${c.lon.toFixed(4)}` : 'none';
  }

  // ── Custom maps: the active map's coverage index + the last resolved tiles ──
  const cmName = $derived.by(() => {
    void $customMaps; // re-resolve after every listing
    return customMapName($settings.mapProvider);
  });
  const cmInfo = $derived($customMaps.maps.find((mp) => mp.name === cmName) ?? null);
  const cmCov = $derived(cmName ? ($customMapCoverage[cmName] ?? null) : null);
  /** Detected tile size, with the sample tile's real pixels behind it. */
  const cmTileSize = $derived.by(() => {
    if (!cmInfo) return '—';
    const px = cmInfo.tilePx ? `${cmInfo.tilePx[0]}×${cmInfo.tilePx[1]}` : $t('debug.customMaps.tileSizeUnread');
    return `${cmInfo.tileSize} px (${px})`;
  });
  /** The map zooms that show the file levels natively (file level − the layer's zoomOffset). */
  const cmNative = $derived.by(() => {
    if (!cmInfo) return '—';
    const off = customLayerZoom(cmInfo.maxZoom, normalizeTileSize(cmInfo.tileSize)).zoomOffset;
    return `${Math.max(0, cmInfo.minZoom - off)}–${cmInfo.maxZoom - off}`;
  });
  function cmPlan(e: CustomTileDebugEntry): string {
    switch (e.kind) {
      case 'exact': return $t('debug.customMaps.planExact');
      case 'ancestor': return $t('debug.customMaps.planAncestor', { values: { z: e.srcZ ?? '?' } });
      case 'children': return $t('debug.customMaps.planChildren', { values: { z: e.srcZ ?? '?' } });
      case 'none': return $t('debug.customMaps.planNone');
      case 'below': return $t('debug.customMaps.planBelow');
    }
  }
  function cmBox(b: [number, number, number, number]): string {
    return `${b[1].toFixed(4)}, ${b[0].toFixed(4)} … ${b[3].toFixed(4)}, ${b[2].toFixed(4)}`;
  }

  // Linux hole-punch spike (dev, MOBILE_RTSP.md P2.3 stage A) — coloured stand-in below the DOM hole.
  let spikeOn = $state(false);
  async function toggleSpike(): Promise<void> {
    spikeOn = !spikeOn;
    await debugLinuxHoleSpike(spikeOn);
  }

  // ── 3D performance live-tuning (dev) — mutate the running Cesium scene to localise the
  // Linux/WebKitGTK bottleneck. Values are loaded from the live scene when the tab opens; each
  // edit writes straight back and forces a render (the scene runs in requestRenderMode). ──
  let perfReady = $state(false);
  let pFog = $state(true);
  let pFogDensity = $state(2.5e-4);
  let pFogSse = $state(2);
  let pMaxSse = $state(2);
  let pLighting = $state(false);
  let pSkyAtmo = $state(true);
  let pSkyBox = $state(true);
  let pSun = $state(true);
  let pMsaa = $state(1);
  let pFxaa = $state(false);
  let pResScale = $state(1);
  let pShowGlobe = $state(true);
  let pFpsOverlay = $state(false);
  // Content-independent full-screen passes — prime suspects for the per-pixel idle cost.
  let pOit = $state(true);
  let pLogDepth = $state(true);
  let pHdr = $state(false);

  // Sky-clock override (time-of-day previewer, moved here from the 3D view's dev overlay): local
  // state mirrors the store so the slider scrubs live; Map3D re-applies its clock on every change.
  let pTimeActive = $state(get(perf3dTimeOverride).active);
  let pTimeMin = $state(get(perf3dTimeOverride).minutes);
  function applyTimeOverride(): void {
    perf3dTimeOverride.set({ active: pTimeActive, minutes: pTimeMin });
  }
  const pTimeClock = $derived(
    `${Math.floor(pTimeMin / 60).toString().padStart(2, '0')}:${(pTimeMin % 60).toString().padStart(2, '0')}`,
  );

  function loadPerf(): void {
    const v = getPerf3dViewer();
    if (!v) { perfReady = false; return; }
    const s = v.scene;
    pFog = s.fog.enabled;
    pFogDensity = s.fog.density;
    pFogSse = s.fog.screenSpaceErrorFactor;
    pMaxSse = s.globe.maximumScreenSpaceError;
    pLighting = s.globe.enableLighting;
    pSkyAtmo = s.skyAtmosphere?.show ?? false;
    // Cesium's SkyBox .d.ts is missing `show` (present at runtime) — narrow cast, not `any`.
    pSkyBox = (s.skyBox as unknown as { show: boolean } | undefined)?.show ?? false;
    pSun = s.sun?.show ?? false;
    pMsaa = s.msaaSamples;
    pFxaa = s.postProcessStages.fxaa.enabled;
    pResScale = v.resolutionScale;
    pShowGlobe = s.globe.show;
    pFpsOverlay = s.debugShowFramesPerSecond;
    pOit = s.orderIndependentTranslucency;
    pLogDepth = s.logarithmicDepthBuffer;
    pHdr = s.highDynamicRange;
    perfReady = true;
  }

  function applyPerf(): void {
    const v = getPerf3dViewer();
    if (!v) { perfReady = false; return; }
    const s = v.scene;
    s.fog.enabled = pFog;
    s.fog.density = pFogDensity;
    s.fog.screenSpaceErrorFactor = pFogSse;
    s.globe.maximumScreenSpaceError = pMaxSse;
    s.globe.enableLighting = pLighting;
    if (s.skyAtmosphere) s.skyAtmosphere.show = pSkyAtmo;
    if (s.skyBox) (s.skyBox as unknown as { show: boolean }).show = pSkyBox;
    if (s.sun) s.sun.show = pSun;
    s.msaaSamples = pMsaa;
    s.postProcessStages.fxaa.enabled = pFxaa;
    v.resolutionScale = pResScale;
    s.globe.show = pShowGlobe;
    s.logarithmicDepthBuffer = pLogDepth;
    s.highDynamicRange = pHdr;
    s.debugShowFramesPerSecond = pFpsOverlay;
    // While the fps overlay is on, force continuous rendering (requestRenderMode freezes or skews the counter).
    // Set directly AND flagged in the store, so Map3D's requestRenderMode reverters (pulses, radar) honour it.
    // Restored when the overlay (or the panel) closes.
    perf3dForceContinuous.set(pFpsOverlay);
    s.requestRenderMode = !pFpsOverlay;
    s.requestRender();
  }

  // OIT is a constructor-only option (read-only at runtime), so toggling it persists a dev flag that
  // Map3D reads on creation and reloads the window to rebuild the viewer with the new setting.
  function applyOit(): void {
    localStorage.setItem('kite_perf_oit', pOit ? 'on' : 'off');
    location.reload();
  }

  // Revert the dev render-mode override + overlay when the panel closes, so we don't leave the 3D
  // view rendering continuously (battery/GPU) or an orphaned overlay the user can't toggle off.
  function restorePerfRenderState(): void {
    perf3dForceContinuous.set(false);
    const v = getPerf3dViewer();
    if (!v) return;
    v.scene.debugShowFramesPerSecond = false;
    v.scene.requestRenderMode = true;
    v.scene.requestRender();
  }

  // The main-thread jank probe only ticks while its readout is on screen — see startJankProbe.
  $effect(() => {
    if (tab !== 'video') return;
    startJankProbe();
    return stopJankProbe;
  });

  // Load live values while the Performance tab is open, and RE-load when the 3D viewer attaches/detaches (it may
  // mount after the tab opened). With 3D attached, force continuous rendering so fps ticks live; restore
  // on-demand rendering when leaving the tab (unless the overlay is pinned on).
  $effect(() => {
    if (tab !== 'performance') return;
    if (!$perf3dAttached) { perfReady = false; return; }
    loadPerf();
    const v = getPerf3dViewer();
    if (v) {
      perf3dForceContinuous.set(true);
      v.scene.requestRenderMode = false;
      v.scene.requestRender();
    }
    return () => { if (!pFpsOverlay) restorePerfRenderState(); };
  });

  // ── RC control (MSP) diagnostics ──
  let rcFc = $state<{
    receiver_type: number;
    msp_override_channels: number | null;
    mode_ranges: { permanent_id: number; channel: number; range_min: number; range_max: number }[];
  } | null>(null);
  let rcErr = $state('');
  async function readRcFc() {
    rcErr = '';
    try {
      rcFc = await invoke('rc_read_fc_config');
    } catch (e) {
      rcErr = String(e);
      rcFc = null;
    }
  }
  const rxName = (t: number) => (t === 2 ? 'MSP' : t === 1 ? 'SERIAL' : t === 0 ? 'NONE' : `?(${t})`);
  function bitChannels(mask: number): string {
    const ch: string[] = [];
    for (let i = 0; i < 32; i++) if (mask & (1 << i)) ch.push(`CH${i + 1}`);
    return ch.length ? ch.join(', ') : '—';
  }
  function channelSummary(map: Record<number, unknown>, vals: Record<number, number>): string {
    const ks = Object.keys(map).map(Number).sort((a, b) => a - b);
    return ks.length ? ks.map((c) => `CH${c}=${vals[c] ?? '—'}`).join('  ') : '—';
  }

  // Dev GPS injection (global — visible in both tabs). Mirror the store so reopening reflects the
  // current override; write back on every change.
  let inj = $state({ ...get(gpsInject) });
  function applyInject() {
    gpsInject.set({ ...inj });
  }
  function fillFromView() {
    const c = get(settings).map.center;
    inj.lat = Number(c[0].toFixed(6));
    inj.lon = Number(c[1].toFixed(6));
    applyInject();
  }

  interface MspCodeDebug {
    code: number;
    name: string;
    is_polling: boolean;
    request_count: number;
    response_count: number;
    timeout_count: number;
    last_status: string;
    target_rate_hz: number;
    actual_rate_hz: number;
    latency_ms: number;
  }

  interface DebugSnapshot {
    messages: MspCodeDebug[];
    msg_per_sec_tx: number;
    msg_per_sec_rx: number;
    bytes_per_sec_tx: number;
    bytes_per_sec_rx: number;
  }

  let snapshot = $state<DebugSnapshot>({
    messages: [],
    msg_per_sec_tx: 0,
    msg_per_sec_rx: 0,
    bytes_per_sec_tx: 0,
    bytes_per_sec_rx: 0,
  });

  // MAVLink is push-based: no request/response/timeout — just per-message-ID counts, a measured
  // rate and a "last seen" age, separated by direction (RX from FC, TX from us).
  interface MavMsgDebug {
    id: number;
    name: string;
    dir: string;        // "RX" | "TX"
    count: number;
    rate_hz: number;
    last_seen_s: number;
  }

  /** mavlink_proto/debug.rs `StreamsDebug`: the primary vehicle's telemetry level and interval sender. */
  interface MavStreamsDebug {
    level: string;
    effective: string;
    fallback: string | null;
    attitude_target_hz: number;
    attitude_measured_hz: number | null;
    sender_queue: number;
    listener_queue: number;
    sender_failures: number;
    acked: boolean;
    ack_timeout_ms: number;
  }

  interface MavlinkDebugSnapshot {
    messages: MavMsgDebug[];
    msg_per_sec_rx: number;
    msg_per_sec_tx: number;
    bytes_per_sec_rx: number;
    bytes_per_sec_tx: number;
    streams: MavStreamsDebug | null;
  }

  let mavSnapshot = $state<MavlinkDebugSnapshot>({
    messages: [],
    msg_per_sec_rx: 0,
    msg_per_sec_tx: 0,
    bytes_per_sec_rx: 0,
    bytes_per_sec_tx: 0,
    streams: null,
  });

  // Passive telemetry (listen-only) raw-stream sniffer: detection guess, byte rate and a live hex
  // tail. No request/response — it never transmits. See docs/active/RADIO_TELEMETRY.md.
  interface TelemProtoHit {
    name: string;
    count: number;
  }

  interface TelemSnapshot {
    locked: string;
    best_guess: string;
    total_bytes: number;
    bytes_per_sec: number;
    chunk_count: number;
    hex_tail: string;
    capture_file: string;
    crsf_frames: number;
    ltm_frames: number;
    msp_probe: MspProbeStats | null;
    hits: TelemProtoHit[];
  }

  // Experimental MSP-over-SmartPort probe diagnostics (dev-only; present once SmartPort is locked).
  interface MspProbeStats {
    tx_count: number;
    rx_chunks: number;
    replies: number;
    probe_replies: number;
    cmds_seen: string;
    last_reply_cmd: number;
    last_reply_hex: string;
    last_tx_hex: string;
    last_tx_variant: string;
    last_rx_hex: string;
    last_rx_note: string;
  }

  let telemSnapshot = $state<TelemSnapshot>({
    locked: "",
    best_guess: "",
    total_bytes: 0,
    bytes_per_sec: 0,
    chunk_count: 0,
    hex_tail: "",
    capture_file: "",
    crsf_frames: 0,
    ltm_frames: 0,
    msp_probe: null,
    hits: [],
  });

  // BLE GATT explorer (dev): the full service/characteristic table of the connected device, plus live
  // per-characteristic byte activity — so we can identify which characteristic carries the telemetry.
  interface GattCharInfo {
    uuid: string;
    properties: string[];
    subscribed: boolean;
  }
  interface GattServiceInfo {
    uuid: string;
    characteristics: GattCharInfo[];
  }
  interface GattTable {
    device: string;
    services: GattServiceInfo[];
  }

  let gattTable = $state<GattTable | null>(null);
  // Per-characteristic UUID → accumulated bytes + notification count.
  let gattActivity = $state<Record<string, { bytes: number; count: number }>>({});

  /** Short 16-bit form for standard BLE UUIDs (0000XXXX-0000-1000-8000-00805f9b34fb → 0xXXXX). */
  function shortUuid(uuid: string): string {
    const m = uuid.toLowerCase().match(/^0000([0-9a-f]{4})-0000-1000-8000-00805f9b34fb$/);
    return m ? `0x${m[1].toUpperCase()}` : uuid;
  }

  // MSP over MAVLink tunnel (INAV 10.0+): counters from the backend tracker + a dev request form.
  interface TunnelSnapshot {
    active: boolean;
    chunks_tx: number;
    chunks_rx: number;
    bytes_tx: number;
    bytes_rx: number;
    requests: number;
    replies: number;
    timeouts: number;
    retries: number;
    stale_replies: number;
    expired: number;
    checksum_failures: number;
    largest_reply_bytes: number;
    largest_reply_chunks: number;
    last_request_chunks: number;
    in_flight: number | null;
    probe_result: string;
    probe_rtt_ms: number | null;
    probe_detail: string;
  }

  interface TunnelMspReply {
    reply_hex: string;
    bytes: number;
    chunks: number;
    rtt_ms: number;
  }

  let tunSnapshot = $state<TunnelSnapshot | null>(null);
  let tunCode = $state('0x2048');
  let tunPayload = $state('');
  let tunBusy = $state(false);
  let tunReply = $state<TunnelMspReply | null>(null);
  let tunErr = $state('');

  /** MSP code from hex ("0x2048") or plain decimal ("1"); null when unparsable or out of range. */
  function parseMspCode(text: string): number | null {
    const v = text.trim();
    const n = /^0x[0-9a-f]+$/i.test(v) ? parseInt(v.slice(2), 16) : /^[0-9]+$/.test(v) ? parseInt(v, 10) : NaN;
    return Number.isInteger(n) && n >= 0 && n <= 0xffff ? n : null;
  }

  async function sendTunnelRequest(): Promise<void> {
    tunErr = '';
    tunReply = null;
    const code = parseMspCode(tunCode);
    if (code === null) {
      tunErr = $t('debug.tunBadCode');
      return;
    }
    tunBusy = true;
    try {
      tunReply = await invoke<TunnelMspReply>('debug_tunnel_msp_request', { code, payloadHex: tunPayload });
    } catch (e) {
      tunErr = String(e);
    } finally {
      tunBusy = false;
    }
  }

  // The probe runs at connect — long before this tab may be opened — and a plain MAVLink link emits no
  // further stats events, so fetch the current snapshot whenever the tab is shown.
  $effect(() => {
    if (tab !== 'tunnel') return;
    invoke<TunnelSnapshot>('debug_tunnel_stats_snapshot')
      .then((snap) => { tunSnapshot = snap; })
      .catch((e) => console.warn('[debug] tunnel stats snapshot failed', e));
  });

  // Group-flight coordinator (Fleet tab): its state changes with every status and timer, and no event
  // carries it — poll the read-only snapshot once a second while the tab is open.
  interface GroupDebugState {
    enabled: boolean;
    recorders: { key: string; firstStatusSeen: boolean; armed: boolean; lastSeenMs: number }[];
    group: {
      id: string;
      phase: 'running' | 'ending';
      startTime: string;
      endInMs: number | null;
      members: { key: string; armed: boolean; gone: boolean; lostArmed: boolean; stalled: boolean; file: string | null }[];
    } | null;
    pending: string[];
  }
  let groupState = $state<GroupDebugState | null>(null);
  $effect(() => {
    if (tab !== 'fleet') return;
    const poll = () => {
      invoke<GroupDebugState>('debug_group_state')
        .then((s) => { groupState = s; })
        .catch((e) => console.warn('[debug] group state failed', e));
    };
    poll();
    const timer = setInterval(poll, 1000);
    return () => clearInterval(timer);
  });
  const yesNo = (v: boolean): string => (v ? '✓' : '—');

  // FC modes tab: the active vehicle's FC list (AVAILABLE_MODES) next to what the control panel offers.
  const FC_NOT_USER_SELECTABLE = 2;
  const fcModesOffered = $derived(offeredModes($autopilotSystem, $arduVehicleClass, $activeFcModesChecked));
  /** Every row of Kite's table plus the FC's unknown modes, with why it is (not) offered. */
  const fcModeRows = $derived.by(() => {
    const fc: readonly FcMode[] | null = $activeFcModesChecked;
    const offered = new Set(fcModesOffered.map((m) => m.main));
    const byNumber = new Map((fc ?? []).map((m) => [m.customMode >>> 0, m]));
    const status = (m: MavMode): string => {
      if (m.neverOffer) return 'neverOffered';
      if (offered.has(m.main)) return 'offered';
      if (!fc) return 'staticHidden';
      const f = byNumber.get(m.main);
      if (!f) return 'notListed';
      return (f.properties & FC_NOT_USER_SELECTABLE) ? 'notSelectable' : 'staticHidden';
    };
    const table = tableFor($autopilotSystem, $arduVehicleClass);
    const rows = table.map((m) => ({ main: m.main, sub: m.sub, name: m.name, stick: m.stick, confirm: !!m.confirm, status: status(m) }));
    const known = new Set(table.map((m) => m.main));
    for (const m of fcModesOffered) {
      if (!known.has(m.main)) rows.push({ main: m.main, sub: m.sub, name: m.name, stick: m.stick, confirm: false, status: 'unknown' });
    }
    return rows;
  });
  const kiteNameFor = (n: number): string =>
    tableFor($autopilotSystem, $arduVehicleClass).find((m) => m.main === n)?.name ?? '—';

  function probeLabel(result: string): string {
    switch (result) {
      case 'ok': return $t('debug.tunProbeOk');
      case 'no_reply': return $t('debug.tunProbeNoReply');
      case 'rejected': return $t('debug.tunProbeRejected');
      default: return $t('debug.tunProbeNone');
    }
  }

  // Alerts tab reads the controller's live debug snapshot directly (frontend store).
  const alerts = $derived($radarAlertDebug);

  let unlisten: (() => void) | null = null;
  let unlistenMav: (() => void) | null = null;
  let unlistenTelem: (() => void) | null = null;
  let unlistenGatt: (() => void) | null = null;
  let unlistenGattData: (() => void) | null = null;
  let unlistenTunnel: (() => void) | null = null;
  let unlistenTerrain: (() => void) | null = null;

  /** `debug-terrain-supply` of mavlink_proto/ap_terrain/supply.rs. */
  interface TerrainSupplySnapshot {
    linkId: number;
    requests: number;
    messages: number;
    blocksCompleted: number;
    blocksUnavailable: number;
    lastRequest: { lat: number; lon: number; spacing: number; bits: number } | null;
  }
  let terrainSupply = $state<TerrainSupplySnapshot | null>(null);

  onMount(async () => {
    unlistenTerrain = await listen<TerrainSupplySnapshot>("debug-terrain-supply", (event) => {
      terrainSupply = event.payload;
    });
    unlisten = await listen<DebugSnapshot>("debug-msp-stats", (event) => {
      snapshot = event.payload;
    });
    unlistenMav = await listen<MavlinkDebugSnapshot>("debug-mavlink-stats", (event) => {
      mavSnapshot = event.payload;
    });
    unlistenTelem = await listen<TelemSnapshot>("debug-telemetry-stats", (event) => {
      telemSnapshot = event.payload;
    });
    unlistenTunnel = await listen<TunnelSnapshot>("debug-tunnel-stats", (event) => {
      tunSnapshot = event.payload;
    });
    unlistenGatt = await listen<GattTable>("ble-gatt-services", (event) => {
      gattTable = event.payload;
      gattActivity = {}; // reset per (re)connection
    });
    unlistenGattData = await listen<{ uuid: string; len: number }>("ble-gatt-char-data", (event) => {
      const { uuid, len } = event.payload;
      const cur = gattActivity[uuid] ?? { bytes: 0, count: 0 };
      gattActivity[uuid] = { bytes: cur.bytes + len, count: cur.count + 1 };
    });
  });

  onDestroy(() => {
    if (unlisten) unlisten();
    if (unlistenMav) unlistenMav();
    if (unlistenTelem) unlistenTelem();
    if (unlistenGatt) unlistenGatt();
    if (unlistenGattData) unlistenGattData();
    if (unlistenTunnel) unlistenTunnel();
    if (unlistenTerrain) unlistenTerrain();
    restorePerfRenderState();
  });

  function ledColor(status: string): string {
    switch (status) {
      case "request": return "#f5a623";
      case "response": return "#59aa29";
      case "timeout": return "#d40000";
      default: return "#555";
    }
  }

  // MAVLink LED: green = fresh, amber = slowing, grey = stale (push-based, so age-driven
  // rather than the MSP request/response status).
  function mavLedColor(lastSeenS: number): string {
    if (lastSeenS < 1) return "#59aa29";
    if (lastSeenS < 3) return "#f5a623";
    return "#555";
  }

  function levelColor(level: AlertLevel | null): string {
    switch (level) {
      case "warning": return "#d40000";
      case "caution": return "#f5a623";
      default: return "#555";
    }
  }

  function formatBytes(bytes: number): string {
    if (bytes < 1024) return `${bytes} B/s`;
    return `${(bytes / 1024).toFixed(1)} KB/s`;
  }

  /** Absolute byte size (no "/s"), for the telemetry sniffer's running total. */
  function formatSize(bytes: number): string {
    if (bytes < 1024) return `${bytes} B`;
    if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
    return `${(bytes / 1024 / 1024).toFixed(1)} MB`;
  }

  function formatCode(code: number): string {
    if (code > 0xFF) return `0x${code.toString(16).toUpperCase().padStart(4, "0")}`;
    return code.toString();
  }

  /** Compact metres (raw dev readout — no unit conversion). */
  function m(v: number | null): string {
    if (v == null) return "—";
    return v >= 1000 ? `${(v / 1000).toFixed(1)}k` : `${Math.round(v)}`;
  }
</script>

<div class="debug-panel">
  <div class="debug-header">
    <span class="debug-title">{$t('debug.title')}</span>
    <button class="debug-close" onclick={onclose}>✕</button>
  </div>

  <div class="debug-tabs" onwheel={(e) => { if (!e.deltaX) e.currentTarget.scrollLeft += e.deltaY; }}>
    <button class="tab" class:active={tab === 'msp'} onclick={() => tab = 'msp'}>{$t('debug.tabMsp')}</button>
    <button class="tab" class:active={tab === 'mavlink'} onclick={() => tab = 'mavlink'}>{$t('debug.tabMavlink')}</button>
    <button class="tab" class:active={tab === 'modes'} onclick={() => tab = 'modes'}>{$t('debug.tabModes')}</button>
    <button class="tab" class:active={tab === 'tunnel'} onclick={() => tab = 'tunnel'}>{$t('debug.tabTunnel')}</button>
    <button class="tab" class:active={tab === 'telemetry'} onclick={() => tab = 'telemetry'}>{$t('debug.tabTelemetry')}</button>
    <button class="tab" class:active={tab === 'alerts'} onclick={() => tab = 'alerts'}>{$t('debug.tabAlerts')}</button>
    <button class="tab" class:active={tab === 'rc'} onclick={() => tab = 'rc'}>{$t('debug.tabRc')}</button>
    <button class="tab" class:active={tab === 'trainer'} onclick={() => tab = 'trainer'}>{$t('debug.tabTrainer')}</button>
    <button class="tab" class:active={tab === 'performance'} onclick={() => tab = 'performance'}>{$t('debug.tabPerformance')}</button>
    <button class="tab" class:active={tab === 'video'} onclick={() => tab = 'video'}>{$t('debug.tabVideo')}</button>
    <button class="tab" class:active={tab === 'fleet'} onclick={() => tab = 'fleet'}>{$t('debug.tabFleet')}</button>
    <button class="tab" class:active={tab === 'customMaps'} onclick={() => tab = 'customMaps'}>{$t('debug.tabCustomMaps')}</button>
    {#if import.meta.env.DEV}<button class="tab" class:active={tab === 'airspace'} onclick={() => tab = 'airspace'}>Airspace</button>{/if}
    {#if import.meta.env.DEV}<button class="tab" class:active={tab === 'turns'} onclick={() => tab = 'turns'}>Turn preview</button>{/if}
    {#if import.meta.env.DEV}<button class="tab" class:active={tab === 'fcConfig'} onclick={() => tab = 'fcConfig'}>FC Config</button>{/if}
  </div>

  <div class="inject-row" class:on={inj.active}>
    <label class="inj-toggle" title={$t('debug.injGps')}>
      <input type="checkbox" bind:checked={inj.active} onchange={applyInject} />
      {$t('debug.injGps')}
    </label>
    <input class="inj-num" type="number" step="any" aria-label={$t('debug.injLat')}
      placeholder={$t('debug.injLat')} bind:value={inj.lat} onchange={applyInject} />
    <input class="inj-num" type="number" step="any" aria-label={$t('debug.injLon')}
      placeholder={$t('debug.injLon')} bind:value={inj.lon} onchange={applyInject} />
    <input class="inj-num inj-alt" type="number" step="any" aria-label={$t('debug.injAlt')}
      placeholder={$t('debug.injAlt')} bind:value={inj.altMsl} onchange={applyInject} />
    <button class="inj-btn" onclick={fillFromView} title={$t('debug.injFromView')}>⌖</button>
  </div>

  {#if tab === 'msp'}
    <div class="debug-stats">
      <div class="stat-group">
        <span class="stat-label">{$t('debug.msgPerSec')}</span>
        <span class="stat-value">TX {snapshot.msg_per_sec_tx.toFixed(1)}</span>
        <span class="stat-sep">|</span>
        <span class="stat-value">RX {snapshot.msg_per_sec_rx.toFixed(1)}</span>
      </div>
      <div class="stat-group">
        <span class="stat-label">{$t('debug.throughput')}</span>
        <span class="stat-value">TX {formatBytes(snapshot.bytes_per_sec_tx)}</span>
        <span class="stat-sep">|</span>
        <span class="stat-value">RX {formatBytes(snapshot.bytes_per_sec_rx)}</span>
      </div>
    </div>

    <div class="debug-table-wrap">
      <table class="debug-table">
        <thead>
          <tr>
            <th class="col-led"></th>
            <th class="col-code">{$t('debug.colCode')}</th>
            <th class="col-name">{$t('debug.colName')}</th>
            <th class="col-status">{$t('debug.colStatus')}</th>
            <th class="col-num">{$t('debug.colReq')}</th>
            <th class="col-num">{$t('debug.colResp')}</th>
            <th class="col-num">{$t('debug.colTimeout')}</th>
            <th class="col-rate">{$t('debug.colTarget')}</th>
            <th class="col-rate">{$t('debug.colActual')}</th>
            <th class="col-rate">{$t('debug.colLatency')}</th>
          </tr>
        </thead>
        <tbody>
          {#each snapshot.messages as msg}
            <tr class:inactive={!msg.is_polling}>
              <td class="col-led">
                <span
                  class="led"
                  style="background: {ledColor(msg.last_status)}; box-shadow: 0 0 4px {ledColor(msg.last_status)};"
                ></span>
              </td>
              <td class="col-code">{formatCode(msg.code)}</td>
              <td class="col-name" title={msg.name}>{msg.name}</td>
              <td class="col-status">
                <span class="status-badge" class:polling={msg.is_polling} class:init={!msg.is_polling}>
                  {msg.is_polling ? "POLL" : "INIT"}
                </span>
              </td>
              <td class="col-num">{msg.request_count}</td>
              <td class="col-num">{msg.response_count}</td>
              <td class="col-num" class:has-timeouts={msg.timeout_count > 0}>{msg.timeout_count}</td>
              <td class="col-rate">{msg.target_rate_hz > 0 ? `${msg.target_rate_hz} Hz` : '—'}</td>
              <td class="col-rate" class:throttled={msg.is_polling && msg.target_rate_hz > 0 && msg.actual_rate_hz < msg.target_rate_hz * 0.85}>
                {msg.actual_rate_hz > 0 ? `${msg.actual_rate_hz} Hz` : '—'}
              </td>
              <td class="col-rate">{msg.latency_ms > 0 ? `${msg.latency_ms} ms` : '—'}</td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
  {:else if tab === 'mavlink'}
    <div class="debug-stats">
      <div class="stat-group">
        <span class="stat-label">{$t('debug.msgPerSec')}</span>
        <span class="stat-value">TX {mavSnapshot.msg_per_sec_tx.toFixed(1)}</span>
        <span class="stat-sep">|</span>
        <span class="stat-value">RX {mavSnapshot.msg_per_sec_rx.toFixed(1)}</span>
      </div>
      <div class="stat-group">
        <span class="stat-label">{$t('debug.throughput')}</span>
        <span class="stat-value">TX {formatBytes(mavSnapshot.bytes_per_sec_tx)}</span>
        <span class="stat-sep">|</span>
        <span class="stat-value">RX {formatBytes(mavSnapshot.bytes_per_sec_rx)}</span>
      </div>
    </div>
    {#if mavSnapshot.streams}
      {@const st = mavSnapshot.streams}
      <div class="debug-stats">
        <div class="stat-group">
          <span class="stat-label">Level</span>
          <span class="stat-value">{st.effective}{st.effective !== st.level ? ` (automatic, set: ${st.level})` : ''}</span>
          {#if st.fallback}<span class="stat-sep">|</span><span class="stat-value">fallback {st.fallback}</span>{/if}
        </div>
        <div class="stat-group">
          <span class="stat-label">Attitude</span>
          <span class="stat-value">{st.attitude_measured_hz != null ? `${st.attitude_measured_hz.toFixed(2)} Hz` : '—'} / {st.attitude_target_hz} Hz</span>
        </div>
        <div class="stat-group">
          <span class="stat-label">Intervals</span>
          <span class="stat-value">queue {st.sender_queue} + {st.listener_queue}</span>
          <span class="stat-sep">|</span>
          <span class="stat-value" class:has-timeouts={st.sender_failures > 0}>failed {st.sender_failures}</span>
          <span class="stat-sep">|</span>
          <span class="stat-value">{st.acked ? `ACK, timeout ${st.ack_timeout_ms} ms` : 'no ACK yet'}</span>
        </div>
      </div>
    {/if}

    <div class="debug-table-wrap">
      <table class="debug-table">
        <thead>
          <tr>
            <th class="col-led"></th>
            <th class="col-code">{$t('debug.colId')}</th>
            <th class="col-name">{$t('debug.colName')}</th>
            <th class="col-status">{$t('debug.colDir')}</th>
            <th class="col-num">{$t('debug.colCount')}</th>
            <th class="col-rate">{$t('debug.colRate')}</th>
            <th class="col-rate">{$t('debug.colLast')}</th>
          </tr>
        </thead>
        <tbody>
          {#if mavSnapshot.messages.length === 0}
            <tr class="inactive"><td colspan="7" class="empty-cell">{$t('debug.mavNoData')}</td></tr>
          {/if}
          {#each mavSnapshot.messages as msg (msg.dir + msg.id)}
            <tr class:inactive={msg.last_seen_s >= 3}>
              <td class="col-led">
                <span
                  class="led"
                  style="background: {mavLedColor(msg.last_seen_s)}; box-shadow: 0 0 4px {mavLedColor(msg.last_seen_s)};"
                ></span>
              </td>
              <td class="col-code">{msg.id}</td>
              <td class="col-name" title={msg.name}>{msg.name}</td>
              <td class="col-status">
                <span class="status-badge" class:polling={msg.dir === 'RX'} class:init={msg.dir === 'TX'}>
                  {msg.dir}
                </span>
              </td>
              <td class="col-num">{msg.count}</td>
              <td class="col-rate">{msg.rate_hz > 0 ? `${msg.rate_hz} Hz` : '—'}</td>
              <td class="col-rate">{msg.last_seen_s.toFixed(1)}s</td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
  {:else if tab === 'modes'}
    <!-- The reader's own state (phase, unanswered count) is not exported — its log lines ("AVAILABLE_MODES:
         sysid=…") carry it. -->
    <div class="perf-tab">
      <div class="stat-group">
        <span class="stat-label">{$t('debug.modes.vehicle')}</span>
        <span class="stat-value">{$activeVehicleId ?? '—'} · {$autopilotSystem} / {$arduVehicleClass}</span>
      </div>
      <div class="stat-group">
        <span class="stat-label">{$t('debug.modes.source')}</span>
        <span class="stat-value">
          {$activeFcModesChecked ? $t('debug.modes.sourceFc', { values: { n: $activeFcModesChecked.length } }) : $t('debug.modes.sourceStatic')}
        </span>
      </div>
      {#if $activeFcModes && !$modeTableMatchesVehicle}
        <div class="perf-hint">{$t('debug.modes.mismatch')}</div>
      {/if}

      <div class="perf-section">{$t('debug.modes.fcList')}</div>
      <table class="debug-table">
        <thead>
          <tr>
            <th class="col-num">#</th>
            <th class="col-code">{$t('debug.modes.colNumber')}</th>
            <th class="col-name">{$t('debug.modes.colFcName')}</th>
            <th class="col-num">{$t('debug.modes.colNotSelectable')}</th>
            <th class="col-name">{$t('debug.modes.colKiteName')}</th>
          </tr>
        </thead>
        <tbody>
          {#each $activeFcModes ?? [] as m, i (i)}
            <tr>
              <td class="col-num">{i + 1}</td>
              <td class="col-code">{m.customMode}</td>
              <td class="col-name">{m.name}</td>
              <td class="col-num">{yesNo((m.properties & FC_NOT_USER_SELECTABLE) !== 0)}</td>
              <td class="col-name">{kiteNameFor(m.customMode)}</td>
            </tr>
          {:else}
            <tr><td class="empty-cell" colspan="5">{$t('debug.modes.noFcList')}</td></tr>
          {/each}
        </tbody>
      </table>

      <div class="perf-section">{$t('debug.modes.panel')}</div>
      <table class="debug-table">
        <thead>
          <tr>
            <th class="col-code">{$t('debug.modes.colNumber')}</th>
            <th class="col-name">{$t('debug.modes.colKiteName')}</th>
            <th class="col-num">{$t('debug.modes.colStick')}</th>
            <th class="col-num">{$t('debug.modes.colConfirm')}</th>
            <th class="col-name">{$t('debug.modes.colStatus')}</th>
          </tr>
        </thead>
        <tbody>
          {#each fcModeRows as r (`${r.main}/${r.sub}/${r.status}`)}
            <tr class:inactive={r.status !== 'offered' && r.status !== 'unknown'}>
              <td class="col-code">{r.sub ? `${r.main}/${r.sub}` : r.main}</td>
              <td class="col-name">{r.name}</td>
              <td class="col-num">{yesNo(r.stick)}</td>
              <td class="col-num">{yesNo(r.confirm)}</td>
              <td class="col-name">{$t(`debug.modes.status.${r.status}`)}</td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
  {:else if tab === 'tunnel'}
    {@const ts = tunSnapshot}
    <div class="debug-stats stats-rows">
      <div class="stat-group">
        <span class="gate-badge" class:stable={ts?.active} class:unstable={!ts?.active}>
          {ts?.active ? $t('debug.tunActive') : $t('debug.tunInactive')}
        </span>
        <span class="stat-sep">|</span>
        <span class="stat-label">{$t('debug.tunProbe')}</span>
        <span class="stat-value">{probeLabel(ts?.probe_result ?? '')}</span>
        {#if ts?.probe_rtt_ms != null}
          <span class="stat-sep">|</span>
          <span class="stat-label">{$t('debug.tunRtt')}</span>
          <span class="stat-value">{ts.probe_rtt_ms} ms</span>
        {/if}
      </div>
      {#if ts?.probe_detail}
        <div class="stat-group">
          <span class="stat-value">{ts.probe_detail}</span>
        </div>
      {/if}
      <div class="stat-group">
        <span class="stat-label">{$t('debug.tunChunks')}</span>
        <span class="stat-value">TX {ts?.chunks_tx ?? 0}</span>
        <span class="stat-sep">|</span>
        <span class="stat-value">RX {ts?.chunks_rx ?? 0}</span>
        <span class="stat-sep">|</span>
        <span class="stat-label">{$t('debug.tunBytes')}</span>
        <span class="stat-value">TX {ts?.bytes_tx ?? 0}</span>
        <span class="stat-sep">|</span>
        <span class="stat-value">RX {ts?.bytes_rx ?? 0}</span>
      </div>
      <div class="stat-group">
        <span class="stat-label">{$t('debug.tunRequests')}</span>
        <span class="stat-value">{ts?.requests ?? 0}</span>
        <span class="stat-sep">|</span>
        <span class="stat-label">{$t('debug.tunReplies')}</span>
        <span class="stat-value">{ts?.replies ?? 0}</span>
        <span class="stat-sep">|</span>
        <span class="stat-label">{$t('debug.tunTimeouts')}</span>
        <span class="stat-value" class:has-timeouts={(ts?.timeouts ?? 0) > 0}>{ts?.timeouts ?? 0}</span>
        <span class="stat-sep">|</span>
        <span class="stat-label">{$t('debug.tunRetries')}</span>
        <span class="stat-value">{ts?.retries ?? 0}</span>
      </div>
      <div class="stat-group">
        <span class="stat-label">{$t('debug.tunStale')}</span>
        <span class="stat-value" class:has-timeouts={(ts?.stale_replies ?? 0) > 0}>{ts?.stale_replies ?? 0}</span>
        <span class="stat-sep">|</span>
        <span class="stat-label">{$t('debug.tunExpired')}</span>
        <span class="stat-value" class:has-timeouts={(ts?.expired ?? 0) > 0}>{ts?.expired ?? 0}</span>
      </div>
      <div class="stat-group">
        <span class="stat-label">{$t('debug.tunChecksum')}</span>
        <span class="stat-value" class:has-timeouts={(ts?.checksum_failures ?? 0) > 0}>{ts?.checksum_failures ?? 0}</span>
        <span class="stat-sep">|</span>
        <span class="stat-label">{$t('debug.tunInFlight')}</span>
        <span class="stat-value">{ts?.in_flight != null ? formatCode(ts.in_flight) : $t('debug.tunIdle')}</span>
      </div>
      <div class="stat-group">
        <span class="stat-label">{$t('debug.tunLargest')}</span>
        <span class="stat-value">{ts?.largest_reply_bytes ?? 0} B / {ts?.largest_reply_chunks ?? 0}</span>
        <span class="stat-sep">|</span>
        <span class="stat-label">{$t('debug.tunLastChunks')}</span>
        <span class="stat-value">{ts?.last_request_chunks ?? 0}</span>
      </div>
    </div>

    <div class="tun-form">
      <div class="hex-label">{$t('debug.tunSendTitle')}</div>
      <div class="tun-row">
        <input class="tun-input tun-code" type="text" spellcheck="false" aria-label={$t('debug.tunCode')}
          placeholder={$t('debug.tunCode')} title={$t('debug.tunCode')} bind:value={tunCode} />
        <input class="tun-input" type="text" spellcheck="false" aria-label={$t('debug.tunPayload')}
          placeholder={$t('debug.tunPayload')} title={$t('debug.tunPayload')} bind:value={tunPayload} />
        <button class="dbg-btn" onclick={sendTunnelRequest} disabled={tunBusy}>
          {tunBusy ? $t('debug.tunSending') : $t('debug.tunSend')}
        </button>
      </div>
      {#if tunErr}
        <div class="stat-warn">{tunErr}</div>
      {/if}
    </div>
    {#if tunReply}
      <div class="hex-tail">
        <div class="hex-label">
          {$t('debug.tunReply')}: {$t('debug.tunReplyMeta', { values: { bytes: tunReply.bytes, chunks: tunReply.chunks, rtt: tunReply.rtt_ms } })}
        </div>
        <div class="hex-bytes">{tunReply.reply_hex || $t('debug.tunEmptyReply')}</div>
      </div>
    {/if}
  {:else if tab === 'telemetry'}
    <div class="debug-stats">
      <div class="stat-group">
        <span class="stat-label">{$t('debug.telDetected')}</span>
        <span class="stat-value">{telemSnapshot.locked || telemSnapshot.best_guess || $t('debug.telSearching')}</span>
        {#if telemSnapshot.locked}
          <span class="gate-badge stable">{$t('debug.telLocked')}</span>
        {/if}
      </div>
      <div class="stat-group">
        <span class="stat-label">{$t('debug.throughput')}</span>
        <span class="stat-value">{formatBytes(telemSnapshot.bytes_per_sec)}</span>
        <span class="stat-sep">|</span>
        <span class="stat-label">{$t('debug.telTotal')}</span>
        <span class="stat-value">{formatSize(telemSnapshot.total_bytes)}</span>
        <span class="stat-sep">|</span>
        <span class="stat-label">{$t('debug.telChunks')}</span>
        <span class="stat-value">{telemSnapshot.chunk_count}</span>
        {#if telemSnapshot.crsf_frames > 0}
          <span class="stat-sep">|</span>
          <span class="stat-label">{$t('debug.telCrsfFrames')}</span>
          <span class="stat-value">{telemSnapshot.crsf_frames}</span>
        {/if}
        {#if telemSnapshot.ltm_frames > 0}
          <span class="stat-sep">|</span>
          <span class="stat-label">{$t('debug.telLtmFrames')}</span>
          <span class="stat-value">{telemSnapshot.ltm_frames}</span>
        {/if}
      </div>
      <div class="stat-group">
        <span class="stat-label">Live height: GPS minus estimate</span>
        <span class="stat-value">{$liveHeightDebug.level?.toFixed(1) ?? '-'} m ({$liveHeightDebug.samples} samples)</span>
        <span class="stat-sep">|</span>
        <span class="stat-label">Ground correction</span>
        <span class="stat-value">{$liveHeightDebug.shift.toFixed(1)} m</span>
        <span class="stat-sep">|</span>
        <span class="stat-label">Terrain</span>
        <span class="stat-value">{$liveHeightDebug.groundM?.toFixed(1) ?? '-'} m</span>
        {#if $liveHeightDebug.inherited}
          <span class="gate-badge stable">kept from a lost link</span>
        {/if}
      </div>
    </div>

    {#if telemSnapshot.msp_probe}
      {@const probe = telemSnapshot.msp_probe}
      <div class="debug-stats">
        <div class="stat-group">
          <span class="stat-label">{$t('debug.mspProbe')}</span>
          {#if probe.probe_replies > 0}
            <span class="gate-badge stable">{$t('debug.mspProbeOurReply')}</span>
          {:else if probe.replies > 0}
            <span class="gate-badge stable">{$t('debug.mspProbeSniffed')}</span>
          {:else}
            <span class="gate-badge unstable">{$t('debug.mspProbeNoReply')}</span>
          {/if}
          <span class="stat-sep">|</span>
          <span class="stat-label">{$t('debug.mspProbeTx')}</span>
          <span class="stat-value">{probe.tx_count}</span>
          <span class="stat-sep">|</span>
          <span class="stat-label">{$t('debug.mspProbeRx')}</span>
          <span class="stat-value">{probe.rx_chunks}</span>
          <span class="stat-sep">|</span>
          <span class="stat-label">{$t('debug.mspProbeReplies')}</span>
          <span class="stat-value">{probe.replies}</span>
          <span class="stat-sep">|</span>
          <span class="stat-label">{$t('debug.mspProbeOurs')}</span>
          <span class="stat-value">{probe.probe_replies}</span>
        </div>
      </div>
      {#if probe.cmds_seen}
        <div class="cap-row" title={probe.cmds_seen}>
          <span class="stat-label">{$t('debug.mspProbeCmds')}</span>
          <span class="cap-path">{probe.cmds_seen}</span>
        </div>
      {/if}
      {#if probe.last_reply_hex}
        <div class="cap-row" title={probe.last_reply_hex}>
          <span class="stat-label">{$t('debug.mspProbeLast')}</span>
          <span class="cap-path">cmd {probe.last_reply_cmd}: {probe.last_reply_hex}</span>
        </div>
      {/if}
      {#if probe.last_rx_note}
        <div class="cap-row" title={probe.last_rx_note}>
          <span class="stat-label">{$t('debug.mspProbeParse')}</span>
          <span class="cap-path">{probe.last_rx_note}</span>
        </div>
      {/if}
      {#if probe.last_rx_hex}
        <div class="hex-tail">
          <div class="hex-label">{$t('debug.mspProbeRxRaw')}</div>
          <div class="hex-bytes">{probe.last_rx_hex}</div>
        </div>
      {/if}
      {#if probe.last_tx_variant}
        <div class="cap-row" title={probe.last_tx_variant}>
          <span class="stat-label">{$t('debug.mspProbeVariant')}</span>
          <span class="cap-path">{probe.last_tx_variant}</span>
        </div>
      {/if}
      {#if probe.last_tx_hex}
        <div class="hex-tail">
          <div class="hex-label">{$t('debug.mspProbeTxRaw')}</div>
          <div class="hex-bytes">{probe.last_tx_hex}</div>
        </div>
      {/if}
    {/if}

    {#if telemSnapshot.capture_file}
      <div class="cap-row" title={telemSnapshot.capture_file}>
        <span class="stat-label">{$t('debug.telCapture')}</span>
        <span class="cap-path">{telemSnapshot.capture_file}</span>
      </div>
    {/if}

    <div class="debug-table-wrap">
      <table class="debug-table">
        <thead>
          <tr>
            <th class="col-name">{$t('debug.telProto')}</th>
            <th class="col-num">{$t('debug.telHits')}</th>
          </tr>
        </thead>
        <tbody>
          {#if telemSnapshot.total_bytes === 0}
            <tr class="inactive"><td colspan="2" class="empty-cell">{$t('debug.telNoData')}</td></tr>
          {/if}
          {#each telemSnapshot.hits as h (h.name)}
            <tr class:inactive={h.count === 0}>
              <td class="col-name">{h.name}</td>
              <td class="col-num">{h.count}</td>
            </tr>
          {/each}
        </tbody>
      </table>

      {#if telemSnapshot.hex_tail}
        <div class="hex-tail">
          <div class="hex-label">{$t('debug.telHexTail')}</div>
          <div class="hex-bytes">{telemSnapshot.hex_tail}</div>
        </div>
      {/if}

      {#if gattTable}
        <div class="gatt-section">
          <div class="hex-label">{$t('debug.telGatt')}: {gattTable.device}</div>
          {#each gattTable.services as svc (svc.uuid)}
            <div class="gatt-svc">{shortUuid(svc.uuid)}</div>
            {#each svc.characteristics as ch (ch.uuid)}
              <div class="gatt-char" class:sub={ch.subscribed}>
                <span class="gatt-uuid">{shortUuid(ch.uuid)}</span>
                <span class="gatt-props">{ch.properties.join(' · ')}</span>
                {#if gattActivity[ch.uuid]}
                  <span class="gatt-act">{gattActivity[ch.uuid].bytes} B / {gattActivity[ch.uuid].count}×</span>
                {/if}
              </div>
            {/each}
          {/each}
        </div>
      {/if}
    </div>
  {:else if tab === 'rc'}
    <div class="debug-stats">
      <div class="stat-group">
        <button class="dbg-btn" onclick={readRcFc}>{$t('debug.rcRead')}</button>
        {#if rcErr}<span class="stat-warn">{rcErr}</span>{/if}
      </div>
      {#if rcFc}
        <div class="stat-group">
          <span class="stat-label">{$t('debug.rcRxType')}</span>
          <span class="stat-value">{rxName(rcFc.receiver_type)}</span>
          <span class="stat-sep">|</span>
          <span class="stat-label">{$t('debug.rcOverride')}</span>
          <span class="stat-value">{rcFc.msp_override_channels == null ? 'n/a' : '0x' + rcFc.msp_override_channels.toString(16)}</span>
        </div>
        {#if rcFc.msp_override_channels != null}
          <div class="cap-row">
            <span class="stat-label">{$t('debug.rcOverrideCh')}</span>
            <span class="cap-path">{bitChannels(rcFc.msp_override_channels)}</span>
          </div>
        {/if}
        <div class="cap-row">
          <span class="stat-label">{$t('debug.rcModes')}</span>
          <span class="cap-path">{rcFc.mode_ranges.length ? rcFc.mode_ranges.map((m) => `CH${m.channel}:${boxName(m.permanent_id)}`).join('  ') : '—'}</span>
        </div>
      {/if}
      <div class="stat-group">
        <span class="stat-label">{$t('debug.rcHid')}</span>
        <span class="stat-value">{$hidSnapshot ? `id ${$hidSnapshot.id}` : '—'}</span>
        <span class="stat-sep">|</span>
        <span class="stat-label">{$t('debug.rcAxesBtnHat')}</span>
        <span class="stat-value">{$hidSnapshot ? `${$hidSnapshot.axes.length}/${$hidSnapshot.buttons.length}/${$hidSnapshot.hats.length}` : '—'}</span>
      </div>
      <div class="cap-row">
        <span class="stat-label">{$t('debug.rcChannels')}</span>
        <span class="cap-path">{channelSummary($currentChannels, $channelValues)}</span>
      </div>
      <div class="cap-row">
        <span class="stat-label">{$t('debug.rcFcMirror')}</span>
        <span class="cap-path">{$fcChannels.length ? $fcChannels.map((v, i) => `CH${i + 1}:${v}`).join('  ') : '—'}</span>
      </div>
    </div>
  {:else if tab === 'trainer'}
    <DebugTrainerTab />
  {:else if tab === 'fcConfig'}
    <DebugFcConfigTab />
  {:else if tab === 'alerts'}
    <div class="debug-stats alerts-stats">
      {#if !alerts.uavValid}
        <span class="stat-warn">{$t('debug.alNoFix')}</span>
      {:else}
        <div class="stat-group">
          <span class="stat-label">{$t('debug.alCourse')}</span>
          <span class="stat-value">{alerts.uavCourseDeg.toFixed(0)}°</span>
          <span class="gate-badge" class:stable={alerts.courseStable} class:unstable={!alerts.courseStable}>
            {alerts.courseStable ? $t('debug.alStable') : $t('debug.alUnstable')}
          </span>
        </div>
        <div class="stat-group">
          <span class="stat-label">{$t('debug.alSpeed')}</span>
          <span class="stat-value">{alerts.uavSpeedMs.toFixed(1)} m/s</span>
          <span class="stat-sep">|</span>
          <span class="stat-label">{$t('debug.alVario')}</span>
          <span class="stat-value">{alerts.uavVarioMs.toFixed(1)} m/s</span>
        </div>
        <div class="stat-group">
          <span class="stat-label">{$t('debug.alWorst')}</span>
          <span class="level-badge" style="color: {levelColor(alerts.worst)};">{alerts.worst ?? '—'}</span>
          <span class="stat-sep">|</span>
          <span class="stat-label">{$t('debug.alEval')}</span>
          <span class="stat-value">{alerts.evaluated}</span>
        </div>
      {/if}
    </div>

    <div class="debug-table-wrap">
      <table class="debug-table">
        <thead>
          <tr>
            <th class="col-led"></th>
            <th class="col-name">{$t('debug.alColContact')}</th>
            <th class="col-num">{$t('debug.alColDh')}</th>
            <th class="col-num">{$t('debug.alColDv')}</th>
            <th class="col-num">{$t('debug.alColRate')}</th>
            <th class="col-num">{$t('debug.alColTcpa')}</th>
            <th class="col-num">{$t('debug.alColMissH')}</th>
            <th class="col-num">{$t('debug.alColMissV')}</th>
            <th class="col-stage">{$t('debug.alColS1')}</th>
            <th class="col-stage">{$t('debug.alColS2')}</th>
          </tr>
        </thead>
        <tbody>
          {#each alerts.rows as row (row.id)}
            <tr class:inactive={!row.level}>
              <td class="col-led">
                <span class="led" style="background: {levelColor(row.level)}; box-shadow: 0 0 4px {levelColor(row.level)};"></span>
              </td>
              <td class="col-name">{row.callsign ?? row.id}</td>
              <td class="col-num">{m(row.dH)}</td>
              <td class="col-num">{m(row.dV)}</td>
              <td class="col-num" class:closing={row.rangeRate != null && row.rangeRate < 0}>
                {row.rangeRate == null ? '—' : row.rangeRate.toFixed(0)}
              </td>
              <td class="col-num">{row.tCpa == null ? '—' : `${row.tCpa.toFixed(0)}s`}</td>
              <td class="col-num">{m(row.missH)}</td>
              <td class="col-num">{m(row.missV)}</td>
              <td class="col-stage"><span class="dot" class:on={row.stage1Raw}></span></td>
              <td class="col-stage"><span class="dot" class:on={row.stage2Raw}></span></td>
            </tr>
          {/each}
          {#if alerts.active && alerts.rows.length === 0}
            <tr><td colspan="10" class="empty-row">{$t('debug.alNone')}</td></tr>
          {/if}
        </tbody>
      </table>
    </div>
  {:else if tab === 'performance'}
    <div class="perf-tab">
      <div class="perf-head">
        <div class="perf-fps">{$t('debug.perf.fps')}: <b>{$perf3dFps}</b></div>
        <label class="perf-check"><input type="checkbox" bind:checked={pFpsOverlay} onchange={applyPerf} /> {$t('debug.perf.fpsOverlay')}</label>
        <button class="perf-refresh" onclick={loadPerf}>{$t('debug.perf.refresh')}</button>
      </div>

      {#if !perfReady}
        <div class="perf-empty">{$t('debug.perf.inactive')}</div>
      {:else}
        <div class="perf-section">{$t('debug.perf.secDistance')}</div>
        <label class="perf-check"><input type="checkbox" bind:checked={pFog} onchange={applyPerf} /> {$t('debug.perf.fog')}</label>
        <div class="perf-row"><span>{$t('debug.perf.fogDensity')}</span><input type="number" step="0.0001" min="0" bind:value={pFogDensity} onchange={applyPerf} /></div>
        <div class="perf-row"><span>{$t('debug.perf.fogSse')}</span><input type="number" step="0.5" min="1" bind:value={pFogSse} onchange={applyPerf} /></div>
        <div class="perf-row"><span>{$t('debug.perf.maxSse')}</span><input type="number" step="0.5" min="1" max="64" bind:value={pMaxSse} onchange={applyPerf} /></div>

        <div class="perf-section">{$t('debug.perf.secScene')}</div>
        <label class="perf-check"><input type="checkbox" bind:checked={pLighting} onchange={applyPerf} /> {$t('debug.perf.lighting')}</label>
        <label class="perf-check"><input type="checkbox" bind:checked={pSkyAtmo} onchange={applyPerf} /> {$t('debug.perf.skyAtmo')}</label>
        <label class="perf-check"><input type="checkbox" bind:checked={pSkyBox} onchange={applyPerf} /> {$t('debug.perf.skyBox')}</label>
        <label class="perf-check"><input type="checkbox" bind:checked={pSun} onchange={applyPerf} /> {$t('debug.perf.sun')}</label>
        <label class="perf-check"><input type="checkbox" bind:checked={pShowGlobe} onchange={applyPerf} /> {$t('debug.perf.showGlobe')}</label>

        <div class="perf-section">{$t('debug.perf.secQuality')}</div>
        <div class="perf-row"><span>{$t('debug.perf.msaa')}</span>
          <select bind:value={pMsaa} onchange={applyPerf}>
            <option value={0}>0</option><option value={1}>1</option><option value={2}>2</option><option value={4}>4</option><option value={8}>8</option>
          </select>
        </div>
        <label class="perf-check"><input type="checkbox" bind:checked={pFxaa} onchange={applyPerf} /> {$t('debug.perf.fxaa')}</label>
        <div class="perf-row"><span>{$t('debug.perf.resScale')}</span><input type="number" step="0.05" min="0.25" max="2" bind:value={pResScale} onchange={applyPerf} /></div>

        <div class="perf-section">{$t('debug.perf.secTime')}</div>
        <label class="perf-check">
          <input type="checkbox" bind:checked={pTimeActive} onchange={applyTimeOverride} />
          {$t('debug.perf.timeOverride')} <b class="perf-clock">{pTimeClock}</b>
        </label>
        <input
          class="perf-slider"
          type="range"
          min="0"
          max="1439"
          step="1"
          bind:value={pTimeMin}
          disabled={!pTimeActive}
          oninput={applyTimeOverride}
          aria-label={$t('debug.perf.timeOverride')}
        />

        <div class="perf-section">{$t('debug.perf.secPasses')}</div>
        <label class="perf-check"><input type="checkbox" bind:checked={pOit} onchange={applyOit} /> {$t('debug.perf.oit')}</label>
        <label class="perf-check"><input type="checkbox" bind:checked={pLogDepth} onchange={applyPerf} /> {$t('debug.perf.logDepth')}</label>
        <label class="perf-check"><input type="checkbox" bind:checked={pHdr} onchange={applyPerf} /> {$t('debug.perf.hdr')}</label>

        <div class="perf-hint">{$t('debug.perf.hint')}</div>
      {/if}
    </div>
  {:else if tab === 'customMaps'}
    <!-- Custom (local tile folder) maps: the active map's listing + coverage index (what the outline
         frames and "Show map area" are built from) and how the last tiles were resolved. -->
    <div class="perf-tab">
      <div class="stat-group">
        <span class="stat-label">{$t('debug.customMaps.folder')}</span>
        <span class="stat-value">{$customMaps.root || '—'}</span>
      </div>
      {#if !cmName}
        <div class="perf-hint">{$t('debug.customMaps.noActive')}</div>
      {:else}
        <div class="stat-group">
          <span class="stat-label">{$t('debug.customMaps.map')}</span>
          <span class="stat-value">{cmName}</span>
          <span class="stat-sep">|</span>
          <span class="stat-label">{$t('debug.customMaps.ext')}</span>
          <span class="stat-value">{cmInfo?.ext ?? '—'}</span>
          <span class="stat-sep">|</span>
          <span class="stat-label">{$t('debug.customMaps.levels')}</span>
          <span class="stat-value">{cmInfo ? `${cmInfo.minZoom}–${cmInfo.maxZoom}` : '—'}</span>
        </div>
        <div class="stat-group">
          <span class="stat-label">{$t('debug.customMaps.tileSize')}</span>
          <span class="stat-value">{cmTileSize}</span>
          <span class="stat-sep">|</span>
          <span class="stat-label">{$t('debug.customMaps.nativeZoom')}</span>
          <span class="stat-value">{cmNative}</span>
        </div>
        {#if cmCov}
          {@const cov = cmCov}
          <div class="stat-group">
            <span class="stat-label">{$t('debug.customMaps.tiles')}</span>
            <span class="stat-value">{cov.tileCount}</span>
            <span class="stat-sep">|</span>
            <span class="stat-label">{$t('debug.customMaps.scan')}</span>
            <span class="stat-value">{cov.scanMs} ms</span>
            <span class="stat-sep">|</span>
            <span class="stat-label">{$t('debug.customMaps.index')}</span>
            <span class="stat-value">
              {cov.indexPath == null
                ? $t('debug.customMaps.indexNone')
                : cov.indexHit ? $t('debug.customMaps.indexHit') : $t('debug.customMaps.indexMiss')}
            </span>
          </div>
          {#if cov.indexPath}<div class="perf-hint">{cov.indexPath}</div>{/if}
          <table class="debug-table">
            <thead>
              <tr>
                <th class="col-num">{$t('debug.customMaps.colLevel')}</th>
                <th class="col-num">{$t('debug.customMaps.colTiles')}</th>
                <th class="col-num">{$t('debug.customMaps.colGrid')}</th>
                <th class="col-num">{$t('debug.customMaps.colRects')}</th>
              </tr>
            </thead>
            <tbody>
              {#each cov.levels as lv (lv.z)}
                <tr>
                  <td class="col-num">{lv.z}</td>
                  <td class="col-num">{lv.tiles}</td>
                  <td class="col-num">{lv.grid}</td>
                  <td class="col-num">{lv.rects}</td>
                </tr>
              {/each}
            </tbody>
          </table>
          <div class="perf-section">{$t('debug.customMaps.areas')} ({cov.areas.length}{cov.areasTruncated ? '+' : ''})</div>
          <table class="debug-table">
            <thead>
              <tr>
                <th class="col-num">{$t('debug.customMaps.colTop')}</th>
                <th class="col-num">{$t('debug.customMaps.colSegments')}</th>
                <th class="col-name">{$t('debug.customMaps.colBox')}</th>
              </tr>
            </thead>
            <tbody>
              {#each cov.areas as a}
                <tr>
                  <td class="col-num">{a.top}</td>
                  <td class="col-num">{a.segments.length}</td>
                  <td class="col-name">{cmBox(a.bounds)}</td>
                </tr>
              {/each}
            </tbody>
          </table>
          <div class="perf-hint">{$t('debug.customMaps.frameRule')}</div>
        {:else}
          <div class="perf-hint">{$t('debug.customMaps.noCoverage')}</div>
        {/if}
      {/if}
      <div class="perf-section">{$t('debug.customMaps.recent')}</div>
      <table class="debug-table">
        <thead>
          <tr>
            <th class="col-name">{$t('debug.customMaps.colTile')}</th>
            <th class="col-name">{$t('debug.customMaps.colPlan')}</th>
          </tr>
        </thead>
        <tbody>
          {#each $customTileDebug as e}
            <tr>
              <td class="col-name">{e.z}/{e.x}/{e.y}</td>
              <td class="col-name">{cmPlan(e)}</td>
            </tr>
          {:else}
            <tr><td class="empty-cell" colspan="2">{$t('debug.customMaps.noTiles')}</td></tr>
          {/each}
        </tbody>
      </table>
    </div>
  {:else if tab === 'airspace'}
    <!-- Published under import.meta.env.DEV only (Map.svelte updateAirspace, Map3D.svelte, stores/airspace fetchAero, +page). -->
    <div class="perf-tab">
      <div class="perf-section">Fetch centres (data on the maps)</div>
      <div class="stat-group">
        <span class="stat-label">Primary</span>
        <span class="stat-value">{aeroCentreText($aeroDebugFetch.applied?.centre)}</span>
        <span class="stat-sep">|</span>
        <span class="stat-label">Second</span>
        <span class="stat-value">{aeroCentreText($aeroDebugFetch.applied?.extra)}</span>
      </div>
      <div class="stat-group">
        <span class="stat-label">Last request</span>
        <span class="stat-value">{aeroCentreText($aeroDebugFetch.requested?.centre)}</span>
        <span class="stat-sep">|</span>
        <span class="stat-value">{aeroCentreText($aeroDebugFetch.requested?.extra)}</span>
      </div>
      <div class="perf-hint">Primary: the UAV/GCS reference, else the 2D map centre. Second: the 2D map centre when it is far enough from the reference (AERO_EXTRA_* in +page.svelte).</div>
      <div class="perf-section">Aircraft for the "inside" hint</div>
      {#if $aeroDebugUav}
        {@const u = $aeroDebugUav}
        <div class="stat-group">
          <span class="stat-label">Position</span>
          <span class="stat-value">{u.lat.toFixed(4)}, {u.lon.toFixed(4)}</span>
          <span class="stat-sep">|</span>
          <span class="stat-label">MSL</span>
          <span class="stat-value">{u.altMslM ?? '—'} m</span>
          <span class="stat-sep">|</span>
          <span class="stat-label">Terrain</span>
          <span class="stat-value">{u.groundM == null ? '—' : Math.round(u.groundM)} m</span>
          <span class="stat-sep">|</span>
          <span class="stat-label">AGL ({u.aglFromTerrain ? 'MSL − terrain' : 'over take-off'})</span>
          <span class="stat-value">{u.altAglM ?? '—'} m</span>
        </div>
      {:else}
        <div class="perf-hint">No aircraft position (not connected, no fix, no GPS inject).</div>
      {/if}
      <div class="perf-section">3D view</div>
      <div class="stat-group">
        <span class="stat-label">Candidates</span>
        <span class="stat-value">{$aeroDebug3d.candidates}</span>
        <span class="stat-sep">|</span>
        <span class="stat-label">Drawn</span>
        <span class="stat-value">{$aeroDebug3d.drawn}</span>
        <span class="stat-sep">|</span>
        <span class="stat-label">Cut by the cap</span>
        <span class="stat-value">{$aeroDebug3d.capped}</span>
        <span class="stat-sep">|</span>
        <span class="stat-label">Selected</span>
        <span class="stat-value">{$aeroDebug3d.selected}</span>
      </div>
      <div class="stat-group">
        <span class="stat-label">Orbit range cap</span>
        <span class="stat-value">{$aeroDebug3d.orbitRangeCapM ? `${Math.round($aeroDebug3d.orbitRangeCapM)} m` : '—'}</span>
        <span class="stat-sep">|</span>
        <span class="stat-label">Orbit view remembered</span>
        <span class="stat-value">{$aeroDebug3d.orbitViewRemembered ? 'yes' : 'no'}</span>
      </div>
      <div class="perf-hint">Candidates: in range (AIRSPACE_3D_LATERAL_M) or containing the camera focus, before the cap of 60; drawn includes the selected one. Published by Map3D.svelte while the 3D view is open.</div>
      {#if $aeroDebug}
        {@const d = $aeroDebug}
        <div class="perf-section">2D view</div>
        <div class="stat-group">
          <span class="stat-label">Zoom</span>
          <span class="stat-value">{d.zoom.toFixed(1)}</span>
          <span class="stat-sep">|</span>
          <span class="stat-label">View width</span>
          <span class="stat-value">{d.layerOn ? `${d.viewKm.toFixed(1)} km` : '—'}</span>
          <span class="stat-sep">|</span>
          <span class="stat-label">Heading-up scale</span>
          <span class="stat-value">{d.layerOn ? d.scale.toFixed(2) : '—'}</span>
          <span class="stat-sep">|</span>
          <span class="stat-label">Size limit</span>
          <span class="stat-value">{d.layerOn ? `${d.sizeLimitKm.toFixed(1)} km` : '—'}</span>
        </div>
        <div class="stat-group">
          <span class="stat-label">Loaded</span>
          <span class="stat-value">{d.loaded}</span>
          <span class="stat-sep">|</span>
          <span class="stat-label">Drawn</span>
          <span class="stat-value">{d.drawn}</span>
          <span class="stat-sep">|</span>
          <span class="stat-label">Hidden type (FIR/UIR)</span>
          <span class="stat-value">{d.byType}</span>
          <span class="stat-sep">|</span>
          <span class="stat-label">Below min zoom</span>
          <span class="stat-value">{d.byZoom}</span>
          <span class="stat-sep">|</span>
          <span class="stat-label">Too large</span>
          <span class="stat-value">{d.bySize}</span>
        </div>
        {#if !d.layerOn}<div class="perf-hint">The 2D airspace layer is switched off.</div>{/if}
        <div class="perf-section">Left out by the size rule ({d.bySize})</div>
        <table class="debug-table">
          <thead>
            <tr>
              <th class="col-name">Name</th>
              <th class="col-name">Type</th>
              <th class="col-name">Floor – ceiling</th>
              <th class="col-num">Extent</th>
            </tr>
          </thead>
          <tbody>
            {#each d.sizeRows as r}
              <tr>
                <td class="col-name">{r.name}</td>
                <td class="col-name">{r.type}</td>
                <td class="col-name">{r.floor} – {r.ceiling}</td>
                <td class="col-num">{r.extentKm.toFixed(0)} km</td>
              </tr>
            {:else}
              <tr><td class="empty-cell" colspan="4">None.</td></tr>
            {/each}
          </tbody>
        </table>
        <div class="perf-section">Left out by zoom ({d.byZoom})</div>
        <table class="debug-table">
          <thead>
            <tr>
              <th class="col-name">Name</th>
              <th class="col-name">Type</th>
              <th class="col-name">Floor – ceiling</th>
              <th class="col-num">Min zoom</th>
            </tr>
          </thead>
          <tbody>
            {#each d.zoomRows as r}
              <tr>
                <td class="col-name">{r.name}</td>
                <td class="col-name">{r.type}</td>
                <td class="col-name">{r.floor} – {r.ceiling}</td>
                <td class="col-num">{r.minZoom}</td>
              </tr>
            {:else}
              <tr><td class="empty-cell" colspan="4">None.</td></tr>
            {/each}
          </tbody>
        </table>
      {:else}
        <div class="perf-hint">The airspace overlay is off.</div>
      {/if}
    </div>
  {:else if tab === 'turns'}
    <!-- Corners published by the 2D mission layers under import.meta.env.DEV (stores/turnPreview turnPreviewDebug). -->
    <div class="perf-tab">
      <div class="perf-section">State</div>
      <div class="stat-group">
        <span class="stat-label">Setting</span>
        <span class="stat-value">{$turnPreviewEnabled ? 'on' : 'off'}</span>
        <span class="stat-sep">|</span>
        <span class="stat-label">Applies to</span>
        <span class="stat-value">{$turnPreviewSystem ?? 'nothing (no fixed wing / other system)'}</span>
        <span class="stat-sep">|</span>
        <span class="stat-label">Model</span>
        <span class="stat-value">{$turnSettings ? TURN_MODELS[$turnSettings.system] : 'not read'}</span>
        {#if $turnSettings}
          <span class="stat-sep">|</span>
          <span class="stat-value">{turnPreviewApproximate($turnSettings) ? 'approximate' : 'planned arcs'}</span>
        {/if}
        <span class="stat-sep">|</span>
        <span class="stat-label">Drawn</span>
        <span class="stat-value">{$activeTurnSettings ? 'yes' : 'no'}</span>
      </div>
      {#if $turnSettings}
        {@const s = $turnSettings}
        <div class="perf-section">Settings as read</div>
        <div class="stat-group">
          {#each turnSettingRows(s) as [name, value], i (name)}
            {#if i > 0}<span class="stat-sep">|</span>{/if}
            <span class="stat-label">{name}</span>
            <span class="stat-value">{value}</span>
          {/each}
        </div>
        <div class="perf-section">Corners ({$turnPreviewDebug.length})</div>
        <table class="debug-table">
          <thead>
            <tr>
              <th class="col-num">WP</th>
              <th class="col-num">Δ</th>
              <th class="col-num">V</th>
              <th class="col-name">Kind</th>
              <th class="col-num">Radius</th>
              <th class="col-num">Lead</th>
              <th class="col-num">Overshoot</th>
            </tr>
          </thead>
          <tbody>
            {#each $turnPreviewDebug as c}
              <tr>
                <td class="col-num">{c.at.label}</td>
                <td class="col-num">{c.deltaDeg.toFixed(0)}°</td>
                <td class="col-num">{planningSpeedMs(s, c.at.speedMs).toFixed(1)} m/s{turnSpeedSource(s, c.at.speedMs)}</td>
                <td class="col-name">{c.kind}</td>
                <td class="col-num">{c.radiusM.toFixed(0)} m</td>
                <td class="col-num">{c.leadM != null ? `${c.leadM.toFixed(0)} m` : '—'}</td>
                <td class="col-num">{c.overshootM != null ? `${c.overshootM.toFixed(0)} m` : '—'}</td>
              </tr>
            {:else}
              <tr><td class="empty-cell" colspan="7">No corner drawn.</td></tr>
            {/each}
          </tbody>
        </table>
        <div class="perf-hint">V: the planning speed (mission speed where set, else the reference; floor 5 m/s). Radius of a line capture: the tightest one flown; overshoot: how far it swings beyond the outbound leg. Plain corners (INAV: 30° or less) are not listed.</div>
      {/if}
      <!-- stores/terrainLegs: the model the terrain-following legs are drawn with. -->
      <div class="perf-section">Terrain-following legs</div>
      <div class="stat-group">
        <span class="stat-label">Model</span>
        <span class="stat-value">{$terrainLegModel ? $terrainLegModel.kind : 'none (straight legs)'}</span>
        {#if $terrainLegModel?.kind === 'plane'}
          <span class="stat-sep">|</span>
          <span class="stat-label">Values</span>
          <span class="stat-value">{$terrainLegParams ? 'from the FC' : 'defaults'}</span>
          <span class="stat-sep">|</span>
          <span class="stat-label">Look-ahead</span>
          <span class="stat-value">{$terrainLegModel.lookaheadM} m</span>
          <span class="stat-sep">|</span>
          <span class="stat-label">Spacing</span>
          <span class="stat-value">{$terrainLegModel.spacingM} m</span>
          <span class="stat-sep">|</span>
          <span class="stat-label">Climb</span>
          <span class="stat-value">{$terrainLegModel.climbMs} m/s</span>
          <span class="stat-sep">|</span>
          <span class="stat-label">Sink</span>
          <span class="stat-value">{$terrainLegModel.sinkMs} m/s</span>
          <span class="stat-sep">|</span>
          <span class="stat-label">Cruise</span>
          <span class="stat-value">{$terrainLegModel.speedMs} m/s</span>
        {/if}
        {#if $terrainLegParams && $terrainLegParamsMissing.length}
          <span class="stat-sep">|</span>
          <span class="stat-label">Fell back</span>
          <span class="stat-value">{$terrainLegParamsMissing.join(', ')}</span>
        {/if}
      </div>
      <!-- mavlink_proto/ap_terrain: TERRAIN_REQUEST answered for ArduPilot (per link, last one shown), and the pre-sync. -->
      <div class="perf-section">Terrain supply (ArduPilot)</div>
      <div class="stat-group">
        {#if terrainSupply}
          <span class="stat-label">Link</span>
          <span class="stat-value">L{terrainSupply.linkId}</span>
          <span class="stat-sep">|</span>
          <span class="stat-label">Requests</span>
          <span class="stat-value">{terrainSupply.requests}</span>
          <span class="stat-sep">|</span>
          <span class="stat-label">TERRAIN_DATA</span>
          <span class="stat-value">{terrainSupply.messages}</span>
          <span class="stat-sep">|</span>
          <span class="stat-label">Blocks answered</span>
          <span class="stat-value">{terrainSupply.blocksCompleted}</span>
          <span class="stat-sep">|</span>
          <span class="stat-label">No terrain</span>
          <span class="stat-value">{terrainSupply.blocksUnavailable}</span>
          {#if terrainSupply.lastRequest}
            <span class="stat-sep">|</span>
            <span class="stat-label">Last request</span>
            <span class="stat-value">{terrainSupply.lastRequest.lat.toFixed(5)}, {terrainSupply.lastRequest.lon.toFixed(5)} · {terrainSupply.lastRequest.spacing} m · {terrainSupply.lastRequest.bits} bits</span>
          {/if}
        {:else}
          <span class="stat-value">No TERRAIN_REQUEST answered yet.</span>
        {/if}
      </div>
      <div class="stat-group">
        <span class="stat-label">Pre-sync</span>
        <span class="stat-value">{$terrainSyncDebug.state}</span>
        {#if $terrainSyncDebug.total > 0}
          <span class="stat-sep">|</span>
          <span class="stat-label">Blocks</span>
          <span class="stat-value">{$terrainSyncDebug.current} / {$terrainSyncDebug.total}</span>
          <span class="stat-sep">|</span>
          <span class="stat-label">On the card</span>
          <span class="stat-value">{$terrainSyncDebug.onCard}</span>
        {/if}
        {#if $terrainSyncDebug.spacing != null}
          <span class="stat-sep">|</span>
          <span class="stat-label">Spacing</span>
          <span class="stat-value">{$terrainSyncDebug.spacing} m</span>
        {/if}
        {#if $terrainSyncDebug.detail}
          <span class="stat-sep">|</span>
          <span class="stat-value">{$terrainSyncDebug.detail}</span>
        {/if}
      </div>
    </div>
  {:else if tab === 'fleet'}
    <!-- The multi-vehicle feature gate (stores/fleetMode): on by default in a debug build, else the
         `--fleet` launch flag. Switchable here for the running session in a debug build only — a release
         build (also with --debug) refuses it. Group recording is shown read-only (an env opt-in). -->
    <div class="perf-tab">
      <label class="perf-check">
        <input
          type="checkbox"
          disabled={!import.meta.env.DEV}
          checked={$fleetEnabled}
          onchange={(e) => {
            const box = e.currentTarget as HTMLInputElement;
            void setFleetMode(box.checked).catch((err) => {
              console.warn('[fleet] set_fleet_enabled failed:', err);
              box.checked = get(fleetEnabled);
            });
          }}
        />
        {$t('debug.fleet.enabled')}
      </label>
      <div class="stat-group">
        <span class="stat-label">{$t('debug.fleet.groupRecording')}</span>
        <span class="stat-value">{$fleetGroupRecording ? $t('debug.fleet.on') : $t('debug.fleet.off')}</span>
      </div>
      <div class="perf-hint">{$t('debug.fleet.hint')}</div>

      {#if groupState}
        {@const gs = groupState}
        <div class="perf-section">{$t('debug.fleet.coordinator')}</div>
        <div class="stat-group">
          <span class="stat-label">{$t('debug.fleet.backendFlag')}</span>
          <span class="stat-value">{gs.enabled ? $t('debug.fleet.on') : $t('debug.fleet.off')}</span>
          <span class="stat-sep">|</span>
          <span class="stat-label">{$t('debug.fleet.pending')}</span>
          <span class="stat-value">{gs.pending.length ? gs.pending.join(', ') : '—'}</span>
        </div>

        <div class="perf-section">{$t('debug.fleet.recorders')}</div>
        <table class="debug-table">
          <thead>
            <tr>
              <th class="col-name">{$t('debug.fleet.colKey')}</th>
              <th class="col-num">{$t('debug.fleet.colFirstStatus')}</th>
              <th class="col-num">{$t('debug.fleet.colArmed')}</th>
              <th class="col-rate">{$t('debug.fleet.colLastSeen')}</th>
            </tr>
          </thead>
          <tbody>
            {#each gs.recorders as r (r.key)}
              <tr>
                <td class="col-name">{r.key}</td>
                <td class="col-num">{yesNo(r.firstStatusSeen)}</td>
                <td class="col-num">{yesNo(r.armed)}</td>
                <td class="col-rate">{r.lastSeenMs} ms</td>
              </tr>
            {:else}
              <tr><td class="empty-cell" colspan="4">{$t('debug.fleet.noRecorders')}</td></tr>
            {/each}
          </tbody>
        </table>

        <div class="perf-section">{$t('debug.fleet.group')}</div>
        {#if gs.group}
          {@const g = gs.group}
          <div class="stat-group">
            <span class="stat-value">{g.id}</span>
            <span class="stat-sep">|</span>
            <span class="stat-value">{g.phase === 'running' ? $t('debug.fleet.phaseRunning') : $t('debug.fleet.phaseEnding')}</span>
            <span class="stat-sep">|</span>
            <span class="stat-label">{$t('debug.fleet.start')}</span>
            <span class="stat-value">{g.startTime}</span>
            <span class="stat-sep">|</span>
            <span class="stat-label">{$t('debug.fleet.endsIn')}</span>
            <span class="stat-value">{g.endInMs != null ? `${g.endInMs} ms` : '—'}</span>
          </div>
          <table class="debug-table">
            <thead>
              <tr>
                <th class="col-code">{$t('debug.fleet.colKey')}</th>
                <th class="col-num">{$t('debug.fleet.colArmed')}</th>
                <th class="col-num">{$t('debug.fleet.colGone')}</th>
                <th class="col-num">{$t('debug.fleet.colLostArmed')}</th>
                <th class="col-num">{$t('debug.fleet.colStalled')}</th>
                <th class="col-name">{$t('debug.fleet.colFile')}</th>
              </tr>
            </thead>
            <tbody>
              {#each g.members as m}
                <tr class:inactive={m.gone}>
                  <td class="col-code">{m.key}</td>
                  <td class="col-num">{yesNo(m.armed)}</td>
                  <td class="col-num">{yesNo(m.gone)}</td>
                  <td class="col-num" class:has-timeouts={m.lostArmed}>{yesNo(m.lostArmed)}</td>
                  <td class="col-num" class:has-timeouts={m.stalled}>{yesNo(m.stalled)}</td>
                  <td class="col-name" title={m.file ?? ''}>{m.file ?? '—'}</td>
                </tr>
              {/each}
            </tbody>
          </table>
        {:else}
          <div class="perf-hint">{$t('debug.fleet.noGroup')}</div>
        {/if}
      {/if}
    </div>
  {:else if tab === 'video'}
    <!-- WebRTC inbound pipeline, one row per stage — arrival (recv), decoder (decoded/dropped), playout
         (freezes/delay) — to tell whether an unstable picture loses frames upstream, in the decoder or at presentation. -->
    <div class="perf-tab">
      <div class="debug-stats">
        <div class="stat-group">
          <span class="stat-label">{$t('debug.vidSource')}</span>
          <!-- Historic internal value: rtspEngine 'native' means MediaMTX' own RTSP reader —
               shown by its real name so it can't be confused with Kite's native client. -->
          <span class="stat-value">{$videoState.kind}{$videoState.rtspEngine ? ` · ${{ native: 'MediaMTX', ffmpeg: 'ffmpeg', kite: 'Kite' }[$videoState.rtspEngine]}` : ''}</span>
          <span class="stat-sep">|</span>
          <span class="stat-label">{$t('debug.vidStatus')}</span>
          <span class="stat-value">{$videoState.status}</span>
          <span class="stat-sep">|</span>
          <span class="stat-label">{$t('debug.vidSize')}</span>
          <span class="stat-value">{$videoState.width ? `${$videoState.width}×${$videoState.height}` : '—'}</span>
        </div>
      </div>
      {#if $videoRtcStats}
        {@const v = $videoRtcStats}
        <div class="debug-stats stats-rows">
          <div class="stat-group">
            <span class="stat-label">{$t('debug.vidRecv')}</span>
            <span class="stat-value">{v.recvFps.toFixed(1)}</span>
            <span class="stat-sep">|</span>
            <span class="stat-label">{$t('debug.vidDecoded')}</span>
            <span class="stat-value">{v.decodeFps.toFixed(1)}</span>
            <span class="stat-sep">|</span>
            <span class="stat-label">{$t('debug.vidEngineFps')}</span>
            <span class="stat-value">{v.engineFps ?? '—'}</span>
            <span class="stat-sep">|</span>
            <span class="stat-label">{$t('debug.vidDropped')}</span>
            <span class="stat-value">{v.framesDropped}</span>
            <span class="stat-sep">|</span>
            <span class="stat-label">{$t('debug.vidLost')}</span>
            <span class="stat-value">{v.packetsLost}</span>
          </div>
          <div class="stat-group">
            <span class="stat-label">{$t('debug.vidFreezes')}</span>
            <span class="stat-value">{v.freezeCount ?? '—'}{v.freezeMs !== null ? ` (${Math.round(v.freezeMs)} ms)` : ''}</span>
            <span class="stat-sep">|</span>
            <span class="stat-label">{$t('debug.vidJitter')}</span>
            <span class="stat-value">{v.jitterMs !== null ? `${v.jitterMs.toFixed(1)} ms` : '—'}</span>
            <span class="stat-sep">|</span>
            <span class="stat-label">{$t('debug.vidPlayout')}</span>
            <span class="stat-value">{v.playoutDelayMs !== null ? `${v.playoutDelayMs.toFixed(0)} ms` : '—'}</span>
          </div>
          <!-- Smoothness experiment: buffer depth in frame times, applied live to the receiver
               (`jitterBufferTarget`, no renegotiation). The target next to it is the derived ms
               value; `Playout delay` above shows whether the engine actually honours it. -->
          <div class="stat-group">
            <span class="stat-label">{$t('debug.vidBuffer')}</span>
            <NumberStepper bind:value={$rtspBufferFrames} min={0} max={3} step={1} />
            <span class="stat-sep">|</span>
            <span class="stat-label">{$t('debug.vidBufferTarget')}</span>
            <span class="stat-value">{v.bufferTargetMs !== null ? `${v.bufferTargetMs} ms` : $t('debug.vidBufferOff')}</span>
          </div>
        </div>
        <div class="perf-hint">{$t('debug.vidHint')}</div>
      {/if}
      {#if $mjpegStats}
        {@const m = $mjpegStats}
        <!-- MJPEG reader (off-thread). `in` is what the server delivers, `drawn` what reached a
             canvas: a gap between them means this machine cannot decode as fast as the source sends,
             and `dropped` counts the frames deliberately skipped for it. -->
        <div class="debug-stats stats-rows">
          <!-- Throughput · decoder · pauses. The third row is the diagnostic triad: a visible freeze
               is a large "gap drawn", and gap in / UI stall say on which side of us it was made. -->
          <div class="stat-group">
            <span class="stat-label">{$t('debug.vidMjpegIn')}</span>
            <span class="stat-value">{m.fpsIn.toFixed(1)}</span>
            <span class="stat-sep">|</span>
            <span class="stat-label">{$t('debug.vidMjpegDrawn')}</span>
            <span class="stat-value">{m.fpsOut.toFixed(1)}</span>
            <span class="stat-sep">|</span>
            <span class="stat-label">{$t('debug.vidMjpegRate')}</span>
            <span class="stat-value">{(m.kbps / 1000).toFixed(1)} Mbit/s</span>
          </div>
          <div class="stat-group">
            <span class="stat-label">{$t('debug.vidMjpegDropped')}</span>
            <span class="stat-value">{m.dropped} ({m.droppedNow}/s)</span>
            <span class="stat-sep">|</span>
            <span class="stat-label">{$t('debug.vidMjpegCorrupt')}</span>
            <span class="stat-value">{m.corrupt}</span>
            <span class="stat-sep">|</span>
            <span class="stat-label">{$t('debug.vidMjpegDecode')}</span>
            <span class="stat-value">{m.decodeAvgMs.toFixed(1)} / {m.decodeMaxMs.toFixed(0)} ms</span>
          </div>
          <div class="stat-group">
            <span class="stat-label">{$t('debug.vidMjpegGapIn')}</span>
            <span class="stat-value">{m.gapIn.toFixed(0)} ms</span>
            <span class="stat-sep">|</span>
            <span class="stat-label">{$t('debug.vidMjpegGapDraw')}</span>
            <span class="stat-value">{m.gapDraw.toFixed(0)} ms</span>
            <span class="stat-sep">|</span>
            <span class="stat-label">{$t('debug.vidUiJank')}</span>
            <span class="stat-value">{$uiJankMs !== null ? `${$uiJankMs.toFixed(0)} ms` : '—'}</span>
          </div>
          {#if m.bufferFrames > 0}
            <!-- Only with the smoothing buffer on, and then it is the number that decides the
                 setting: held < asked means the cushion ran dry, i.e. the link's holes are longer
                 than the depth chosen for them. -->
            <div class="stat-group">
              <span class="stat-label">{$t('debug.vidMjpegBuffer')}</span>
              <span class="stat-value">{m.bufferedMs.toFixed(0)} ms ({m.bufferFrames} f)</span>
            </div>
          {/if}
        </div>
        <div class="perf-hint">{$t('debug.vidMjpegHint')}</div>
      {/if}
      {#if $nativeRtspStats}
        {@const n = $nativeRtspStats}
        <!-- Kite's own in-process RTSP client (both routes): transport + RTP health straight from
             the receive loop, and the decode sink's presentation numbers when H.264/HEVC plays
             natively. On the MJPEG route the reader block above carries the drawing side. -->
        <div class="debug-stats stats-rows">
          <div class="stat-group">
            <span class="stat-label">{$t('debug.vidNatTransport')}</span>
            <span class="stat-value">{n.transport ? n.transport.toUpperCase() : '—'}</span>
            <span class="stat-sep">|</span>
            <span class="stat-label">{$t('debug.vidNatFrames')}</span>
            <span class="stat-value">{n.framesPerSec.toFixed(1)}/s</span>
            <span class="stat-sep">|</span>
            <span class="stat-label">{$t('debug.vidDropped')}</span>
            <span class="stat-value">{n.framesDropped}</span>
            <span class="stat-sep">|</span>
            <span class="stat-label">{$t('debug.vidMjpegRate')}</span>
            <span class="stat-value">{(n.kbps / 1000).toFixed(1)} Mbit/s</span>
          </div>
          <div class="stat-group">
            <span class="stat-label">{$t('debug.vidNatRtp')}</span>
            <span class="stat-value">{n.rtpReceived}</span>
            <span class="stat-sep">|</span>
            <span class="stat-label">{$t('debug.vidLost')}</span>
            <span class="stat-value">{n.rtpLost}</span>
            <span class="stat-sep">|</span>
            <span class="stat-label">{$t('debug.vidNatReordered')}</span>
            <span class="stat-value">{n.rtpReordered}</span>
            <span class="stat-sep">|</span>
            <span class="stat-label">{$t('debug.vidNatLate')}</span>
            <span class="stat-value">{n.rtpLate}</span>
          </div>
          {#if n.sink}
            <div class="stat-group">
              <span class="stat-label">{$t('debug.vidNatPresented')}</span>
              <span class="stat-value">{n.sink.presentedFps.toFixed(1)} fps</span>
              <span class="stat-sep">|</span>
              <span class="stat-label">{$t('debug.vidSize')}</span>
              <span class="stat-value">{n.sink.width ? `${n.sink.width}×${n.sink.height}` : '—'}</span>
              <span class="stat-sep">|</span>
              <span class="stat-label">{$t('debug.vidNatCodec')}</span>
              <span class="stat-value">{n.sink.codec ?? '—'}</span>
              <span class="stat-sep">|</span>
              <span class="stat-label">{$t('debug.vidNatDroppedHidden')}</span>
              <span class="stat-value">{n.sink.droppedHidden}</span>
            </div>
          {/if}
        </div>
        <div class="perf-hint">{$t('debug.vidNatHint')}</div>
      {/if}
      {#if !$videoRtcStats && !$mjpegStats && !$nativeRtspStats}
        <div class="perf-empty">{$t('debug.vidInactive')}</div>
      {/if}
      {#if import.meta.env.DEV && $nativeHoleDebug.length > 0}
        <div class="debug-stats stats-rows">
          {#each $nativeHoleDebug as hd (hd.id)}
          <div class="stat-group">
            <span class="stat-label">{$t('debug.vidHole')}</span>
            <span class="stat-value">{hd.id}</span>
            <span class="stat-sep">|</span>
            <span class="stat-label">r</span>
            <span class="stat-value">{hd.radius}px</span>
            <span class="stat-sep">|</span>
            <span class="stat-label">cut</span>
            <span class="stat-value">{hd.cut}</span>
            <span class="stat-sep">|</span>
            <span class="stat-label">clip L/T/R/B</span>
            <span class="stat-value">{hd.clip}</span>
            <span class="stat-sep">|</span>
            <span class="stat-label">by</span>
            <span class="stat-value">{hd.by}</span>
          </div>
          {/each}
        </div>
      {/if}
      {#if import.meta.env.DEV && isLinux}
        <button class="dbg-btn" onclick={toggleSpike}>{$t('debug.vidLinuxSpike')} {spikeOn ? '●' : '○'}</button>
      {/if}
    </div>
  {/if}
</div>

<style>
  .perf-tab { padding: 10px 12px; overflow-y: auto; font-size: 12px; }
  .perf-head {
    display: flex; align-items: center; gap: 14px;
    padding-bottom: 8px; margin-bottom: 8px; border-bottom: 1px solid #272727;
  }
  .perf-fps { font-size: 13px; color: #949494; }
  .perf-fps b { color: #37a8db; font-size: 16px; font-variant-numeric: tabular-nums; }
  .perf-refresh {
    margin-left: auto; padding: 3px 10px; font-size: 11px;
    background: #434343; color: #e0e0e0; border: 1px solid #555; border-radius: 4px; cursor: pointer;
  }
  .perf-refresh:hover { background: #4f4f4f; }
  .perf-section {
    margin: 12px 0 4px; font-size: 11px; font-weight: 700; text-transform: uppercase;
    letter-spacing: 0.5px; color: #37a8db;
  }
  .perf-row { display: flex; align-items: center; justify-content: space-between; padding: 3px 0; }
  .perf-row span { color: #c0c0c0; }
  .perf-row input, .perf-row select {
    width: 110px; height: 24px; box-sizing: border-box; padding: 0 6px;
    background: #434343; border: 1px solid #555; border-radius: 4px; color: #e0e0e0; font-size: 12px;
  }
  .perf-check { display: flex; align-items: center; gap: 7px; padding: 3px 0; color: #c0c0c0; cursor: pointer; }
  .perf-clock { margin-left: auto; color: #37a8db; font-variant-numeric: tabular-nums; }
  .perf-slider { width: 100%; accent-color: #37a8db; cursor: pointer; }
  .perf-slider:disabled { cursor: default; opacity: 0.45; }
  .perf-empty { padding: 20px 4px; color: #949494; font-style: italic; }
  .perf-hint { margin-top: 12px; padding-top: 8px; border-top: 1px solid #272727; color: #777; font-size: 11px; line-height: 1.4; }

  /* Phone: no top/status bar; keep clear of the widget column. */
  :global(html.is-phone) .debug-panel {
    top: calc(8px + var(--safe-top, 0px));
    right: calc(var(--phone-panel-w, 0px) + 8px);
    width: min(540px, calc(100vw - var(--phone-panel-w, 0px) - 74px));
    max-height: calc(100vh - 16px - var(--safe-top, 0px) - var(--safe-bottom, 0px));
  }
  .debug-panel {
    position: absolute;
    top: 65px;
    right: 12px;
    width: 540px;
    max-height: calc(100vh - 53px - 24px - 30px);
    background: rgba(30, 30, 30, 0.95);
    border: 1px solid rgba(55, 168, 219, 0.4);
    border-radius: 8px;
    z-index: 150;
    display: flex;
    flex-direction: column;
    box-shadow: 0 4px 20px rgba(0, 0, 0, 0.5);
    backdrop-filter: var(--panel-blur, blur(10px));
    -webkit-backdrop-filter: var(--panel-blur, blur(10px));
    animation: debug-slide-in 0.2s ease-out;
    overflow: hidden;
    font-family: "Consolas", "JetBrains Mono", "Fira Code", monospace;
  }

  @keyframes debug-slide-in {
    from { opacity: 0; transform: translateX(16px); }
    to { opacity: 1; transform: translateX(0); }
  }

  .debug-header {
    display: flex;
    justify-content: space-between;
    align-items: center;
    padding: 8px 12px;
    background: rgba(55, 168, 219, 0.1);
    border-bottom: 1px solid rgba(55, 168, 219, 0.2);
  }

  .debug-title {
    font-size: 12px;
    font-weight: 600;
    color: #37a8db;
  }

  .debug-close {
    background: none;
    border: none;
    color: #949494;
    font-size: 14px;
    cursor: pointer;
    padding: 2px 6px;
    border-radius: 3px;
  }

  .debug-close:hover {
    background: rgba(212, 0, 0, 0.3);
    color: #ff4444;
  }

  .debug-tabs {
    display: flex;
    gap: 4px;
    padding: 6px 8px 0;
    border-bottom: 1px solid rgba(255, 255, 255, 0.06);
    overflow-x: auto;
    flex: none;
  }

  .tab {
    flex: none;
    white-space: nowrap;
    background: none;
    border: none;
    border-bottom: 2px solid transparent;
    color: #949494;
    font-size: 11px;
    font-weight: 600;
    padding: 5px 12px;
    cursor: pointer;
    font-family: inherit;
  }

  .tab:hover {
    color: #e0e0e0;
  }

  .tab.active {
    color: #37a8db;
    border-bottom-color: #37a8db;
  }

  .inject-row {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 6px 12px;
    border-bottom: 1px solid rgba(255, 255, 255, 0.06);
    background: rgba(255, 255, 255, 0.02);
  }

  .inject-row.on {
    background: rgba(245, 166, 35, 0.08);
  }

  .inj-toggle {
    display: flex;
    align-items: center;
    gap: 4px;
    font-size: 10px;
    font-weight: 700;
    color: #949494;
    text-transform: uppercase;
    letter-spacing: 0.3px;
    cursor: pointer;
    white-space: nowrap;
  }

  .inject-row.on .inj-toggle {
    color: #f5a623;
  }

  .inj-toggle input {
    accent-color: #f5a623;
    cursor: pointer;
  }

  .inj-num {
    width: 0;
    flex: 1;
    min-width: 0;
    background: rgba(0, 0, 0, 0.3);
    border: 1px solid rgba(255, 255, 255, 0.12);
    border-radius: 3px;
    color: #e0e0e0;
    font-family: inherit;
    font-size: 10px;
    padding: 3px 5px;
    text-align: right;
    font-variant-numeric: tabular-nums;
  }

  .inj-num.inj-alt {
    flex: 0 0 52px;
  }

  .inj-num:focus {
    outline: none;
    border-color: #37a8db;
  }

  .inj-btn {
    background: rgba(55, 168, 219, 0.15);
    border: 1px solid rgba(55, 168, 219, 0.3);
    border-radius: 3px;
    color: #37a8db;
    cursor: pointer;
    font-size: 12px;
    line-height: 1;
    padding: 3px 6px;
  }

  .inj-btn:hover {
    background: rgba(55, 168, 219, 0.3);
  }

  .dbg-btn {
    background: rgba(55, 168, 219, 0.15);
    border: 1px solid rgba(55, 168, 219, 0.3);
    border-radius: 3px;
    color: #37a8db;
    cursor: pointer;
    font-size: 12px;
    padding: 4px 10px;
  }
  .dbg-btn:hover {
    background: rgba(55, 168, 219, 0.3);
  }

  .debug-stats {
    display: flex;
    gap: 16px;
    padding: 8px 12px;
    border-bottom: 1px solid rgba(255, 255, 255, 0.06);
    font-size: 11px;
  }

  .alerts-stats {
    flex-wrap: wrap;
    gap: 10px 16px;
  }

  .stat-group {
    display: flex;
    align-items: center;
    gap: 6px;
    white-space: nowrap; /* a figure like "17.1 Mbit/s" must never break across lines */
  }

  /* Several groups in one block: stack them instead of letting the flex row run off the panel. */
  .stats-rows {
    flex-direction: column;
    align-items: flex-start;
    gap: 4px;
  }

  .stat-label {
    color: #949494;
    font-weight: 600;
  }

  .stat-value {
    color: #e0e0e0;
    font-variant-numeric: tabular-nums;
  }

  .stat-sep {
    color: #555;
  }

  .stat-warn {
    color: #f5a623;
    font-size: 11px;
  }

  .level-badge {
    font-weight: 700;
    text-transform: uppercase;
    font-size: 10px;
    letter-spacing: 0.3px;
  }

  .gate-badge {
    font-size: 9px;
    font-weight: 700;
    padding: 1px 5px;
    border-radius: 3px;
  }

  .gate-badge.stable {
    background: rgba(89, 170, 41, 0.15);
    color: #59aa29;
    border: 1px solid rgba(89, 170, 41, 0.3);
  }

  .gate-badge.unstable {
    background: rgba(148, 148, 148, 0.1);
    color: #999;
    border: 1px solid rgba(148, 148, 148, 0.2);
  }

  .debug-table-wrap {
    overflow-y: auto;
    flex: 1;
  }

  .debug-table {
    width: 100%;
    border-collapse: collapse;
    font-size: 11px;
  }

  .debug-table thead {
    position: sticky;
    top: 0;
    background: rgba(30, 30, 30, 0.98);
  }

  .debug-table th {
    padding: 6px 8px;
    text-align: left;
    color: #949494;
    font-weight: 600;
    font-size: 10px;
    text-transform: uppercase;
    letter-spacing: 0.3px;
    border-bottom: 1px solid rgba(255, 255, 255, 0.08);
  }

  .debug-table td {
    padding: 4px 8px;
    color: #e0e0e0;
    border-bottom: 1px solid rgba(255, 255, 255, 0.03);
  }

  .debug-table tr:hover {
    background: rgba(55, 168, 219, 0.05);
  }

  .debug-table tr.inactive td {
    color: #777;
  }

  .empty-cell {
    text-align: center;
    color: #777;
    font-style: italic;
    padding: 12px 8px;
  }

  .col-led {
    width: 20px;
    text-align: center;
  }

  .col-code {
    width: 55px;
    font-variant-numeric: tabular-nums;
  }

  .col-name {
    /* Flexible column that absorbs the remaining width and truncates with an ellipsis instead of
       widening the table (max-width:0 + width:100% is the standard single-flex-column table trick). */
    max-width: 0;
    width: 100%;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .col-status {
    width: 45px;
  }

  .col-num {
    width: 50px;
    text-align: right;
    font-variant-numeric: tabular-nums;
  }

  th.col-num {
    text-align: right;
  }

  .col-rate {
    width: 64px;
    text-align: right;
    font-variant-numeric: tabular-nums;
    font-size: 10px;
    white-space: nowrap; /* keep "141.7 ms" on one line so decimals don't jitter the row height */
  }

  th.col-rate {
    text-align: right;
  }

  .col-stage {
    width: 28px;
    text-align: center;
  }

  th.col-stage {
    text-align: center;
  }

  .closing {
    color: #f5a623 !important;
    font-weight: 700;
  }

  .empty-row {
    text-align: center !important;
    color: #777 !important;
    padding: 12px !important;
  }

  .throttled {
    color: #f5a623 !important;
    font-weight: 700;
  }

  .led {
    display: inline-block;
    width: 8px;
    height: 8px;
    border-radius: 50%;
    transition: background-color 0.05s, box-shadow 0.05s;
  }

  .dot {
    display: inline-block;
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: rgba(148, 148, 148, 0.2);
  }

  .dot.on {
    background: #37a8db;
    box-shadow: 0 0 4px #37a8db;
  }

  .status-badge {
    display: inline-block;
    padding: 1px 5px;
    border-radius: 3px;
    font-size: 9px;
    font-weight: 700;
    letter-spacing: 0.3px;
  }

  .status-badge.polling {
    background: rgba(89, 170, 41, 0.15);
    color: #59aa29;
    border: 1px solid rgba(89, 170, 41, 0.3);
  }

  .status-badge.init {
    background: rgba(148, 148, 148, 0.1);
    color: #777;
    border: 1px solid rgba(148, 148, 148, 0.2);
  }

  .has-timeouts {
    color: #ff4444 !important;
    font-weight: 700;
  }

  .cap-row {
    display: flex;
    align-items: baseline;
    gap: 8px;
    padding: 5px 12px;
    border-bottom: 1px solid rgba(255, 255, 255, 0.06);
    font-size: 10px;
  }

  .cap-path {
    color: #37a8db;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    direction: rtl;
    text-align: left;
  }

  .hex-tail {
    padding: 8px 12px;
    border-top: 1px solid rgba(255, 255, 255, 0.06);
  }

  .hex-label {
    font-size: 9px;
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.3px;
    color: #949494;
    margin-bottom: 4px;
  }

  .hex-bytes {
    font-size: 10px;
    line-height: 1.5;
    color: #b8d8e8;
    word-break: break-all;
    background: rgba(0, 0, 0, 0.3);
    border: 1px solid rgba(255, 255, 255, 0.08);
    border-radius: 3px;
    padding: 6px 8px;
    font-variant-numeric: tabular-nums;
  }

  .gatt-section {
    padding: 8px 12px;
    border-top: 1px solid rgba(255, 255, 255, 0.06);
  }

  .gatt-svc {
    font-size: 10px;
    font-weight: 700;
    color: #37a8db;
    margin: 6px 0 2px;
    font-variant-numeric: tabular-nums;
  }

  .gatt-char {
    display: flex;
    align-items: baseline;
    gap: 8px;
    font-size: 10px;
    padding: 2px 0 2px 12px;
    color: #949494;
  }

  .gatt-char.sub {
    color: #59aa29;
  }

  .gatt-uuid {
    font-variant-numeric: tabular-nums;
    min-width: 56px;
    color: #e0e0e0;
  }

  .gatt-char.sub .gatt-uuid {
    color: #59aa29;
  }

  .gatt-props {
    flex: 1;
    color: #949494;
  }

  .gatt-act {
    color: #f5a623;
    font-variant-numeric: tabular-nums;
  }

  .tun-form {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 8px 12px;
    border-bottom: 1px solid rgba(255, 255, 255, 0.06);
  }

  .tun-row {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .tun-input {
    flex: 1;
    min-width: 0;
    background: rgba(0, 0, 0, 0.3);
    border: 1px solid rgba(255, 255, 255, 0.12);
    border-radius: 3px;
    color: #e0e0e0;
    font-family: inherit;
    font-size: 11px;
    padding: 4px 6px;
  }

  .tun-input.tun-code {
    flex: 0 0 110px;
  }

  .tun-input:focus {
    outline: none;
    border-color: #37a8db;
  }

  .dbg-btn:disabled {
    opacity: 0.5;
    cursor: default;
  }
</style>
