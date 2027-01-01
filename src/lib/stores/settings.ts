// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// Persistent application settings (localStorage).

import { writable } from 'svelte/store';
import { currentProviderId } from '$lib/config/mapProviders';
import type { RelayConfig } from '$lib/stores/relay';
import { isMobile } from '$lib/platform';
import type { LogbookSortMode } from '$lib/stores/flightlogTypes';
import type { WidgetSize } from '$lib/config/widgetRegistry';
import { normalizeTileSize, type UserMapSpec } from '$lib/config/mapProviders';
import { validateTileTemplate } from '$lib/helpers/tileTemplate';
import { normalizeNetHistory, type NetHistory } from '$lib/helpers/netHistory';
import { DEFAULT_PHONE_WIDGETS, type PhoneWidgetsConfig } from '$lib/controllers/phoneWidgetController';

export interface MapState {
  center: [number, number];
  zoom: number;
}

export interface PanelConfig {
  bottom: string[]; // widget IDs in display order
  right: string[];  // widget IDs in display order
  /** Remembers last panel assignment per widget so toggle off/on restores position */
  positions?: Record<string, 'bottom' | 'right'>;
  /** Per-widget size state (edit-mode resize button); a missing entry = the widget's default size.
   *  See config/widgetRegistry.ts. */
  sizes?: Record<string, WidgetSize>;
}

export type SpeedUnit = 'kmh' | 'mph' | 'ms' | 'fts' | 'kt';
export type AltitudeUnit = 'm' | 'ft';
export type DistanceUnit = 'metric' | 'imperial';
export type VerticalSpeedUnit = 'ms' | 'fts';
export type TemperatureUnit = 'c' | 'f';
export type NightMode = 'off' | 'auto' | 'on';
/** GCS marker behaviour: hidden / placed once + draggable / live OS tracking. */
export type GcsMode = 'off' | 'manual' | 'continuous';
/** How the OTHER connected vehicles are drawn on the 2D map (multi-vehicle): the same top-down 3D
 *  model as the active vehicle (tinted in the vehicle's colour) or a flat heading arrow. */
export type FleetMarkerStyle = 'model' | 'symbol';

export interface InterfaceSettings {
  speedUnit: SpeedUnit;
  altitudeUnit: AltitudeUnit;
  distanceUnit: DistanceUnit;
  verticalSpeedUnit: VerticalSpeedUnit;
  temperatureUnit: TemperatureUnit;
}

/** One online ADS-B provider. `url` is a template with `{lat}`/`{lon}`/`{dist}` placeholders
 *  (`dist` filled in NM by the backend). */
export interface AdsbOnlineProvider {
  name: string;
  url: string;
  apiKey?: string;
  enabled: boolean;
}

/** How a local radar source is reached: a serial port, a TCP connection Kite opens, or a UDP port Kite
 *  listens on. */
export type RadarLinkTransport = 'serial' | 'tcp' | 'udp';

/** The link fields shared by every local radar source (ADS-B receivers, the FormationFlight module).
 *  Only the fields of the selected transport are used; the others are kept for switching back. */
export interface RadarLinkFields {
  transport: RadarLinkTransport;
  /** serial */
  port: string;
  baud: number;
  /** tcp / udp — an empty host or port 0 leaves the source stopped. */
  host: string;
  netPort: number;
}

/** A local hardware ADS-B receiver (MAVLink ADSB_VEHICLE over serial, TCP or UDP). */
export interface AdsbLocalSource extends RadarLinkFields {
  name: string;
  enabled: boolean;
}

/** Fill the link fields a stored source may lack (saved before TCP / UDP existed): no or an unknown
 *  transport is serial, no host is empty, no port is 0. */
function normalizeRadarLink<T extends Partial<RadarLinkFields>>(src: T): T & Pick<RadarLinkFields, 'transport' | 'host' | 'netPort'> {
  const transport: RadarLinkTransport = src.transport === 'tcp' || src.transport === 'udp' ? src.transport : 'serial';
  return {
    ...src,
    transport,
    host: typeof src.host === 'string' ? src.host : '',
    netPort: typeof src.netPort === 'number' && Number.isFinite(src.netPort) ? src.netPort : 0,
  };
}

/** ADS-B feeds compiled in (URL in code, on/off in `radar.adsb.builtins`); empty while the provider
 *  catalog carries adsb.fi. */
export const BUILTIN_ADSB_PROVIDERS: { name: string; url: string }[] = [];

/** Radar (foreign-vehicle tracking) settings: master switch + per-system enables + per-system
 *  source config (ADS-B online from Phase 1; more added per phase). */
export interface RadarSettings {
  /** Master switch — off hides the whole Radar panel/feature. */
  enabled: boolean;
  adsb: {
    enabled: boolean;
    /** On/off state for the fixed built-in providers, keyed by name (URL lives in code). */
    builtins: Record<string, boolean>;
    /** User-editable custom providers. Merged with the built-ins by ICAO. */
    online: AdsbOnlineProvider[];
    /** Local hardware receivers (MAVLink over serial / TCP / UDP). */
    local: AdsbLocalSource[];
    /** Pull the ADS-B list from the connected UAV via MSP (INAV 8.0+). Bandwidth-heavy → opt-in. */
    mspFromFc: boolean;
    /** Query radius in km — dropdown 10/25/50/75/100, capped at 100. */
    radiusKm: number;
    /** Poll interval in seconds (provider limit ≈ 1 req/s, so ≥2 s). */
    pollSec: number;
  };
  formationFlight: RadarFormationFlightSettings;
  radio: { enabled: boolean };
  /** Map rendering of foreign contacts (2D + 3D). */
  map: RadarMapSettings;
  /** Conflict-alert switches and thresholds (see RADAR_ALERTS.md). */
  alerts: RadarAlertSettings;
  /** Dev-only synthetic source (ignored by release backend). */
  sim: boolean;
}

/** FormationFlight (INAV-Radar / ESP32): one module Kite speaks MSP to as an emulated FC, over serial
 *  (`port`, `baud` — default 115200) or TCP / UDP (`host`, `netPort`).
 *  See docs/active/RADAR_FORMATION_FLIGHT.md. */
export interface RadarFormationFlightSettings extends RadarLinkFields {
  enabled: boolean;
  /** Name we advertise via MSP_NAME (our node's broadcast name). Empty ⇒ a default is used. */
  nodeName: string;
}

/** Conflict-alert settings; the thresholds override `ALERT_CONFIG` (controllers/radarAlerts.ts). */
export interface RadarAlertSettings {
  /** Stage 1 — proximity warn-zone (caution). */
  stage1Enabled: boolean;
  /** Stage 2 — predicted closest-approach (warning). */
  stage2Enabled: boolean;
  /** Synthesised tone cue on alert. */
  soundEnabled: boolean;
  /** Spoken callout ("Traffic" / "Collision") on alert. */
  voiceEnabled: boolean;
  // ── C3 tuning (feed AlertConfig overrides) ──
  /** Stage 1 horizontal proximity warn radius (m). */
  proximityRadiusM: number;
  /** Vertical separation band (m) — Stage 1 band + the global vertical relevance cutoff. */
  verticalSepM: number;
  /** Stage 2 CPA horizontal miss radius (m). */
  cpaRadiusM: number;
  /** Stage 2 CPA vertical miss height (m). */
  cpaHeightM: number;
  /** Stage 2 look-ahead window (s). */
  cpaLookAheadS: number;
}

/** Map-rendering controls for radar contacts (panel "Map" tab). See RADAR_TRACKING_PANEL_AND_MAP §4. */
export interface RadarMapSettings {
  /** Soft-dim radius (km): contacts beyond render dimmed + smaller, never hidden. */
  radiusKm: number;
  /** Absolute altitude ceiling (m): ADS-B contacts above are hidden from the map (always kept in the
   *  panel list). Overridden for any contact within +2000 m relative to the reference. */
  maxAltM: number;
  /** Show everything — disables the radius dim + the absolute altitude cutoff. */
  showAll: boolean;
  /** Per-system map visibility, independent of the data-enable in Settings. */
  visible: { adsb: boolean; formationFlight: boolean; radio: boolean };
}

export const DEFAULT_RADAR: RadarSettings = {
  enabled: true,
  adsb: {
    enabled: true,
    builtins: {},
    online: [],
    local: [],
    mspFromFc: false,
    radiusKm: 25,
    pollSec: 5,
  },
  formationFlight: { enabled: false, transport: 'serial', port: '', baud: 115200, host: '', netPort: 0, nodeName: '' },
  radio: { enabled: false },
  map: {
    radiusKm: 50,
    maxAltM: 10000,
    showAll: false,
    visible: { adsb: true, formationFlight: true, radio: true },
  },
  alerts: {
    stage1Enabled: true,
    stage2Enabled: true,
    soundEnabled: true,
    voiceEnabled: true,
    proximityRadiusM: 5000,
    verticalSepM: 2000,
    cpaRadiusM: 1000,
    cpaHeightM: 250,
    cpaLookAheadS: 45,
  },
  sim: false,
};

/** Airspace Manager — aeronautical-data provider (one active at a time). See docs/active/AIRSPACE_MANAGER.md. */
export type AirspaceProvider = 'none' | 'openaip';
/** Per-layer 2D / 3D visibility for the four aero layers (panel-controlled, persisted). */
export interface AeroLayerVis { d2: boolean; d3: boolean }
export type AeroLayers = Record<'airspaces' | 'geozones' | 'fence' | 'rally' | 'obstacles' | 'airports' | 'rc', AeroLayerVis>;
/** Selectable render / list ranges (km) for the dense point layers. */
export const AERO_DISTANCE_OPTIONS = [1, 2, 5, 10, 15, 25] as const;

/** Airspace Manager global settings (Data tab) + the panel's persisted view state. */
export interface AirspaceSettings {
  /** Global feature toggle — enables the subsystem + shows the panel in the nav rail. */
  enabled: boolean;
  /** Active aeronautical-data provider. */
  provider: AirspaceProvider;
  /** Provider API key (user-supplied; persisted). */
  apiKey: string;
  /** Per-layer 2D/3D visibility (panel toggles). */
  layers: AeroLayers;
  /** Obstacle render (3D) + list range in km (horizontal, from the camera/reference). */
  obstacleDistanceKm: number;
  /** Airport + RC-airfield render + list range in km (shared). */
  airfieldDistanceKm: number;
  /** Panel collapsed to the compact (list-only) view. */
  compact: boolean;
}

export const DEFAULT_AIRSPACE: AirspaceSettings = {
  enabled: true,
  provider: 'none',
  apiKey: '',
  layers: {
    airspaces: { d2: false, d3: false },
    geozones: { d2: true, d3: true },
    fence: { d2: true, d3: true },
    rally: { d2: true, d3: true },
    obstacles: { d2: true, d3: true },
    airports: { d2: true, d3: true },
    rc: { d2: true, d3: true },
  },
  obstacleDistanceKm: 5,
  airfieldDistanceKm: 15,
  compact: false,
};

// ── RC Control (INAV RC over MSP — see docs/archive/MSP_RC_CONTROL.md) ──────────────────────────────────
// Only lightweight UI state lives in settings. The actual channel mappings live in shareable profile
// FILES in the HID-Profiles folder (see stores/rcProfiles.ts) — not in localStorage.

export interface RcControlSettings {
  /** Master switch — shows the RC nav-rail tab. Off by default (opt-in feature). */
  enabled: boolean;
  /** UUID of the device last worked with (re-selected on next open). */
  selectedUuid: string | null;
  /** Name of the active profile (re-selected on next open), or null. */
  activeProfile: string | null;
  /** RAW_RC stream rate in Hz (10/15/20/25). Default 10 — conservative for slow OTA links. */
  rawRateHz: number;
  /** Offline platform selection for the config editor (see docs/active/MAVLINK_RC_CONTROL.md §2). When a
   *  FC is connected the detected platform wins and locks; this is the choice used while disconnected. */
  platform: RcPlatform;
  /** FrSky radios remembered as Bluetooth trainer inputs; absent in older settings. */
  trainerRadios?: TrainerRadio[];
}

/** A remembered trainer radio: BLE id, name, and whether its module needs the PIN pairing. */
export interface TrainerRadio {
  id: string;
  name: string;
  pairing?: boolean;
}

/** Flight-stack the RC-control config targets — drives the channel split + the send adapter. */
export type RcPlatform = 'inav' | 'ardupilot' | 'px4';

export const DEFAULT_RC_CONTROL: RcControlSettings = {
  enabled: false,
  selectedUuid: null,
  activeProfile: null,
  rawRateHz: 10,
  platform: 'inav',
};

// ── Telemetry API (read-only live telemetry for external programs — see Dev-Docs active/TELEMETRY_API.md) ──
/** `settings.telemetryApi`: pushed to the backend on every change (`telemetry_api_configure`). Ports are
 *  fixed (TCP + UDP 27300, HTTP 27301) so a consumer never has to guess. */
export interface TelemetryApiSettings {
  enabled: boolean;
  /** NDJSON stream server on TCP 27300. */
  tcp: boolean;
  /** GET snapshot / health on TCP 27301. */
  http: boolean;
  /** Subscription server on UDP 27300: a client sends the word `subscribe` and is fed while it repeats it. */
  udp: boolean;
  /** Bind on all interfaces (reachable on the network) instead of loopback only. */
  lan: boolean;
  /** Frames per second, 1–10. */
  rateHz: number;
}

export const DEFAULT_TELEMETRY_API: TelemetryApiSettings = {
  enabled: false,
  tcp: true,
  http: true,
  udp: false,
  lan: false,
  rateHz: 5,
};

// ── Connection ─────────────────────────────────────────────────────────────────────────────────────
/** Which protocol the connection bar starts on: `last` (default) restores the last-used one; a fixed value
 *  overrides that stored choice on every launch. */
export type DefaultProtocol = 'last' | 'msp' | 'mavlink' | 'telemetry';

// ── Provider catalog (online list of map and ADS-B sources — see stores/providerCatalog.ts) ────────────
/** The user's state of one catalog entry, keyed by entry id. `key` is plain text like a user online
 *  map's URL: never log it. `enabled` is an ADS-B feed's switch (unset = Kite's default for that id). */
export interface CatalogProviderSettings {
  key?: string;
  layers?: Record<string, boolean>;
  enabled?: boolean;
}

export interface CatalogSettings {
  /** Fetch the list online (startup, at most once a day). A cached or frozen copy serves either way. */
  enabled: boolean;
  providers: Record<string, CatalogProviderSettings>;
}

export type Detail3D = 'low' | 'medium' | 'high';
export const DEFAULT_DETAIL_3D: Detail3D = isMobile ? 'low' : 'medium';

/** A stored switch of earlier versions (`highRes3D`) carries over: on = medium, off = low. */
function normalizeDetail3D(raw: unknown, legacyHighRes: unknown): Detail3D {
  if (raw === 'low' || raw === 'medium' || raw === 'high') return raw;
  if (typeof legacyHighRes === 'boolean') return legacyHighRes ? 'medium' : 'low';
  return DEFAULT_DETAIL_3D;
}

export const DEFAULT_CATALOG: CatalogSettings = { enabled: true, providers: {} };

/** Keep only well-formed entries of a stored `catalog` block (a hand-edited profile must not break a row). */
function normalizeCatalog(raw: unknown, legacyBuiltins: unknown): CatalogSettings {
  const pc = (raw && typeof raw === 'object' ? raw : {}) as { enabled?: unknown; providers?: unknown };
  const providers: Record<string, CatalogProviderSettings> = {};
  const src = pc.providers && typeof pc.providers === 'object' && !Array.isArray(pc.providers) ? pc.providers : {};
  for (const [id, v] of Object.entries(src as Record<string, unknown>)) {
    if (id === '__proto__' || !v || typeof v !== 'object' || Array.isArray(v)) continue;
    // Unknown fields stay (a newer Kite may have written them); a known one of the wrong type goes.
    const e: Record<string, unknown> = { ...(v as Record<string, unknown>) };
    if (e.key !== undefined && typeof e.key !== 'string') delete e.key;
    if (e.enabled !== undefined && typeof e.enabled !== 'boolean') delete e.enabled;
    if (e.layers && typeof e.layers === 'object' && !Array.isArray(e.layers)) {
      e.layers = Object.fromEntries(Object.entries(e.layers).filter(([, on]) => typeof on === 'boolean'));
    } else {
      delete e.layers;
    }
    providers[id] = e as CatalogProviderSettings;
  }
  // adsb.fi was a built-in feed: a stored switch of it carries over to its catalog entry.
  const legacy = legacyBuiltins && typeof legacyBuiltins === 'object' ? (legacyBuiltins as Record<string, unknown>)['adsb.fi'] : undefined;
  if (typeof legacy === 'boolean' && providers['adsb.fi']?.enabled === undefined) {
    providers['adsb.fi'] = { ...providers['adsb.fi'], enabled: legacy };
  }
  return { enabled: typeof pc.enabled === 'boolean' ? pc.enabled : DEFAULT_CATALOG.enabled, providers };
}

// ── Update check (GitHub releases — see controllers/updateCheck.ts) ─────────────────────────────────
/** Update-check channel: off, stable releases, patch releases of the running minor only, or include
 *  pre-releases. Default `release`. */
export type UpdateCheckMode = 'disabled' | 'release' | 'patch' | 'prerelease';

export interface UpdateCheckSettings {
  /** Which releases to check against on startup. */
  mode: UpdateCheckMode;
  /** A version the user chose to skip — suppressed until a *higher* version appears. Null = none. */
  skippedVersion: string | null;
}

export const DEFAULT_UPDATE_CHECK: UpdateCheckSettings = {
  mode: 'release',
  skippedVersion: null,
};

/** FC system-message (STATUSTEXT) toast verbosity: off, errors only, warnings+errors, or everything. */
export type SystemMessagesLevel = 'off' | 'error' | 'warning' | 'all' | 'debug';

/** MAVLink stream plan (backend `streamrates::TelemetryLevel`): the FC's own rates, Kite's set, or Kite's slow set. */
export type MavlinkTelemetryLevel = 'full' | 'standard' | 'low';

/** The stored level; profiles of earlier versions carry the switch `mavlinkFullTelemetry` (on = full). */
export function normalizeTelemetryLevel(raw: unknown, legacyFull: unknown): MavlinkTelemetryLevel {
  if (raw === 'full' || raw === 'standard' || raw === 'low') return raw;
  return legacyFull === true ? 'full' : 'standard';
}

/** Backend diagnostic file-log verbosity. "debug" also captures info-level connection milestones.
 *  Written to `<AppData>/kite-gc/kite-gc.log` (portable: `data/`). See src-tauri/src/logging. */
export type LogLevel = 'off' | 'error' | 'warning' | 'debug';

export interface AppSettings {
  lastPort: string;
  lastBaud: number;
  lastProtocol: string;
  /** Startup protocol preference (Settings → Interface → UI). `last` = restore `lastProtocol`. */
  defaultProtocol: DefaultProtocol;
  // Full last-used connection path (restored on startup so nothing has to be re-entered)
  lastTransport: string;
  lastHost: string;
  lastTcpPort: number;
  /** Was `lastTcpPort` filled in by Kite (so the protocol / transport selectors may move it), or
   *  typed by the pilot? Optional on purpose: absent means a profile written before this existed,
   *  and startup infers it from the stored port instead of assuming. */
  lastPortIsAuto?: boolean;
  lastBleDevice: string;
  /** Recent TCP / UDP links per transport, newest first (helpers/netHistory.ts). */
  netHistory: NetHistory;
  /** User-assigned names for Bluetooth SPP COM ports, keyed by COM path (e.g. "COM7" → "Goggles").
   *  Only outgoing BT SPP ports are renameable; physical ports keep their device descriptors. */
  btPortNames: Record<string, string>;
  map: MapState;
  mapProvider: string;
  mapCacheMaxMB: number;
  /** Folder holding the custom (local tile) maps, one subfolder per map; '' = the default
   *  `<app data>/custom_maps`. Desktop only. */
  customMapsPath: string;
  /** User online maps (tile URL templates, may hold an API key — never log them). Selected as
   *  `user:<id>`; see `stores/userMaps.ts`. */
  userMapProviders: UserMapSpec[];
  /** The swapped-in mini map (video frame / widget tile) follows the aircraft heading-up (true) or
   *  north-up (false); a tap on it toggles (Map.svelte). Remembered across swaps and restarts. */
  miniMapHeadingUp: boolean;
  navPanelOpen: boolean;
  activeTab: string;
  // Telemetry poll rates
  attitudeRateHz: number;
  positionRateHz: number;
  airspeedEnabled: boolean;
  /** Poll the live wind estimate (extra message): ArduPilot WIND / INAV MSP2_INAV_WIND (10.0+). */
  windEnabled: boolean;
  /** Show the heading / course-over-ground / predicted-turn direction lines at the aircraft on the 2D map. */
  directionLines: boolean;
  /** Draw the fixed-wing turn preview at the mission corners (2D and 3D map, settings read from the connected FC). */
  turnPreview: boolean;
  /** Show INAV safehome markers + radius rings (+ autoland approaches) on the map. Default on; toggled
   *  in the Safe Home Manager (≥7.1). See docs/active/AUTOLAND_SAFEHOME.md. */
  showSafehomes: boolean;
  /** Terrain Radar widget — persisted clearance colour scale (m). */
  terrainRadarScaleM: number;
  /** Terrain Radar widget — colour reference: predictive (sink-angle) vs flat current altitude. */
  terrainRadarPredictive: boolean;
  /** MAVLink only; Full ignores the two rate selectors and the wind switch. */
  mavlinkTelemetryLevel: MavlinkTelemetryLevel;
  // Flight logging
  flightLoggingEnabled: boolean;
  flightRecordingEnabled: boolean;
  flightLogDbPath: string;
  flightLogRawPath: string;
  flightLogRawEnabled: boolean;
  flightLogRawAlways: boolean;
  /** Weather requests without a weather widget on screen: during a recording and for a stored flight. */
  flightWeatherRecording: boolean;
  /** Look up the place name of a flight's start point. */
  flightAutoLocation: boolean;
  logbookSortMode: LogbookSortMode;
  // Mission Control
  defaultWpAltitudeM: number;
  defaultPhTimeSec: number;
  lastAutopilotSystem: string;
  /** Last ArduPilot vehicle class chosen for offline mission planning (VehicleClass string). */
  lastArduVehicleClass: string;
  // Alerts
  warnAltitudeM: number;
  /** Battery low-charge alert threshold (%). The battery widget enters its alert state below this, and
   *  in AUTO mode switches to show the lowest battery once any pack drops under it. 0 = disabled. */
  batteryAlertPct: number;
  /** Per-widget battery selection: 'auto' or an instance id (as a string). Keyed by widget id
   *  ('battery' / 'battery2'). Lets each battery widget pin a specific pack. See MULTI_BATTERY.md. */
  batterySelect: Record<string, string>;
  /** GPS widget with two receivers: 'ekf' = fused position, 'cycle' = alternate between the receivers. */
  gpsWidgetMode: 'ekf' | 'cycle';
  /** Which FC system messages (MAVLink STATUSTEXT) surface as on-screen toasts. */
  systemMessages: SystemMessagesLevel;
  /** Tones with the shown system messages; the "Telemetry lost" alarm is not one of them. */
  systemMessageSound: boolean;
  /** Backend diagnostic file-log verbosity (applied to the Rust logger on startup + on change). */
  logLevel: LogLevel;
  // Global UI options (display-only conversions)
  interface: InterfaceSettings;
  // Widget panel layout
  panels: PanelConfig;
  /** Phone widget grid (order / size / column / active) — separate from the desktop docks
   *  (Dev-Docs active/PHONE_UI.md D13). */
  phoneWidgets: PhoneWidgetsConfig;
  // Locale / language
  locale: string;
  /** Global UI scale factor (1 = 100%, up to 2 = 200%); zooms the chrome, not the map. */
  uiScale: number;
  /** Phone / tablet: keep the display awake all the time, also without a connection. Off = only
   *  while the vehicle is armed (the backend holds the rule, link_presence.rs). */
  stayAwake: boolean;
  // 3D Map
  cesiumIonToken: string;
  /** User chose "don't remind me" on the missing-Cesium-key prompt → never auto-show it again. */
  cesiumKeyPromptDismissed: boolean;
  /** Answers to the backup prompt, by backup file path, for the backup with this modification time:
   *  `remindAt` 0 = keep and do not ask again, else the time (ms) from which the prompt comes back. */
  dbBackupAck: Record<string, { modifiedMs: number; remindAt: number }>;
  /** Low-power 3D render cap: off = uncapped · on = always 20fps · auto = 20fps only while on battery. */
  lowPower3D: 'off' | 'on' | 'auto';
  /** 3D map detail. low = half pixel density, imagery a level coarser than medium below 2× screen density ·
   *  medium = native density, one level below the 2D map's · high = native density, the 2D map's level. */
  detail3D: Detail3D;
  /** Show the vertical altitude curtain (wall down to ground) under the 3D track. */
  altitudeCurtain3D: boolean;
  /** Light the 3D globe with the real sun position (day/night terminator + shading). */
  realLighting3D: boolean;
  /** Show OpenStreetMap building extrusions on the 3D map. Needs a Cesium Ion token. */
  buildings3D: boolean;
  /** During replay, drive the 3D sun clock from the log's recorded timestamp (not wall-clock now). */
  logReplayTime: boolean;
  /** Dim the 2D Leaflet imagery for night: off / auto (sun below horizon) / on. */
  nightMode2D: NightMode;
  /** GCS marker mode: off / manual (drag) / continuous (live OS location). */
  gcsMode: GcsMode;
  fleetMarkerStyle: FleetMarkerStyle;
  /** Last known physical user location (for Night-Mode auto sunset timing); persisted across sessions. */
  userLocation: { lat: number; lon: number } | null;
  /** Radar (foreign-vehicle tracking) subsystem settings. */
  radar: RadarSettings;
  /** Airspace Manager (aeronautical data) global settings. */
  airspace: AirspaceSettings;
  /** Telemetry Relay (forwarding/conversion) configs — persisted, auto-connected on primary connect. */
  relays: RelayConfig[];
  /** RC Control (INAV RC over MSP) — HID device + channel mappings. */
  rcControl: RcControlSettings;
  /** FC Config panel (parameters) in the nav rail. */
  fcConfigEnabled: boolean;
  /** Startup update check (GitHub releases) — channel + skipped version. */
  updateCheck: UpdateCheckSettings;
  /** Online provider catalog: fetch switch + per-entry key, layers and feed switch. */
  catalog: CatalogSettings;
  telemetryApi: TelemetryApiSettings;
}

const STORAGE_KEY = 'kite-gc-settings';

const defaults: AppSettings = {
  lastPort: '',
  lastBaud: 115200,
  lastProtocol: 'msp',
  defaultProtocol: 'last',
  lastTransport: 'serial',
  lastHost: '',
  lastTcpPort: 5761,
  lastBleDevice: '',
  netHistory: {},
  btPortNames: {},
  map: {
    center: [51.505, -0.09],
    zoom: 13,
  },
  mapProvider: 'esri-hybrid',
  mapCacheMaxMB: 200,
  customMapsPath: '',
  userMapProviders: [],
  miniMapHeadingUp: true,
  navPanelOpen: true,
  activeTab: 'uav-info',
  attitudeRateHz: 5,
  positionRateHz: 2,
  airspeedEnabled: true,
  windEnabled: false,
  directionLines: true,
  turnPreview: true,
  showSafehomes: true,
  terrainRadarScaleM: 120,
  terrainRadarPredictive: false,
  mavlinkTelemetryLevel: 'standard',
  flightLoggingEnabled: true,
  flightRecordingEnabled: true,
  flightLogDbPath: '',
  flightLogRawPath: '',
  flightLogRawEnabled: false,
  flightLogRawAlways: false,
  flightWeatherRecording: true,
  flightAutoLocation: true,
  logbookSortMode: 'aircraft-location-date',
  defaultWpAltitudeM: 50,
  defaultPhTimeSec: 30,
  lastAutopilotSystem: 'inav',
  lastArduVehicleClass: 'plane',
  warnAltitudeM: 120,
  batteryAlertPct: 30,
  batterySelect: {},
  gpsWidgetMode: 'ekf',
  systemMessages: 'warning',
  systemMessageSound: true,
  logLevel: 'warning',
  interface: {
    speedUnit: 'kmh',
    altitudeUnit: 'm',
    distanceUnit: 'metric',
    verticalSpeedUnit: 'ms',
    temperatureUnit: 'c',
  },
  panels: {
    bottom: ['battery', 'speed', 'ahi', 'altitude', 'compass'],
    right: ['home', 'rcLink', 'gps'],
  },
  phoneWidgets: DEFAULT_PHONE_WIDGETS,
  locale: 'en',
  uiScale: 1,
  stayAwake: false,
  cesiumIonToken: '',
  cesiumKeyPromptDismissed: false,
  dbBackupAck: {},
  lowPower3D: 'auto',
  detail3D: DEFAULT_DETAIL_3D,
  altitudeCurtain3D: false,
  realLighting3D: true,
  // Off by default: the tileset is a live download and real GPU work, and it is only useful close to
  // the ground over a built-up area. Needs an Ion token, like World Terrain.
  buildings3D: false,
  logReplayTime: true,
  nightMode2D: 'auto',
  gcsMode: 'continuous',
  fleetMarkerStyle: 'model',
  userLocation: null,
  radar: DEFAULT_RADAR,
  airspace: DEFAULT_AIRSPACE,
  relays: [],
  rcControl: DEFAULT_RC_CONTROL,
  fcConfigEnabled: true,
  updateCheck: DEFAULT_UPDATE_CHECK,
  telemetryApi: DEFAULT_TELEMETRY_API,
  catalog: DEFAULT_CATALOG,
};

function load(): AppSettings {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (raw) {
      const { mavlinkFullTelemetry: legacyFull, ...parsed } = JSON.parse(raw) as Partial<AppSettings> & { mavlinkFullTelemetry?: unknown };
      return {
        ...defaults,
        ...parsed,
        mavlinkTelemetryLevel: normalizeTelemetryLevel(parsed.mavlinkTelemetryLevel, legacyFull),
        netHistory: normalizeNetHistory(parsed.netHistory),
        // A map provider that no longer exists is replaced by its successor.
        mapProvider: currentProviderId(parsed.mapProvider ?? defaults.mapProvider),
        // Every map view resolves these on mount — drop anything a hand-edited profile broke: a wrong
        // shape, a template the 2D map would throw on, a repeated id (the first one wins).
        userMapProviders: (() => {
          if (!Array.isArray(parsed.userMapProviders)) return [];
          const seen = new Set<string>();
          return parsed.userMapProviders
            .filter((m) => {
              const ok = m && typeof m.id === 'string' && typeof m.name === 'string' && typeof m.url === 'string'
                && typeof m.maxZoom === 'number' && typeof m.attribution === 'string'
                && !seen.has(m.id) && validateTileTemplate(m.url) === null;
              if (ok) seen.add(m.id);
              return ok;
            })
            // No tile size yet (stored before it existed) → 256; an odd value → the nearest supported.
            .map((m) => ({ ...m, tileSize: normalizeTileSize(m.tileSize) }));
        })(),
        interface: {
          ...defaults.interface,
          ...(parsed.interface ?? {}),
        },
        radar: (() => {
          const dr = defaults.radar;
          const pr = (parsed.radar ?? {}) as Partial<RadarSettings>;
          const pa = (pr.adsb ?? {}) as Partial<RadarSettings['adsb']>;
          // adsb.fi stays in: early defaults stored it as a custom row, and it is a catalog feed now.
          const builtinNames = new Set([...BUILTIN_ADSB_PROVIDERS.map((p) => p.name), 'adsb.fi']);
          return {
            ...dr,
            ...pr,
            adsb: {
              ...dr.adsb,
              ...pa,
              builtins: { ...dr.adsb.builtins, ...(pa.builtins ?? {}) },
              // A built-in name cannot also be a custom row. The adsb.one row is the sample earlier defaults
              // stored; that service is gone, so it goes unless the user had switched it on.
              online: (pa.online ?? dr.adsb.online).filter(
                (p) => !builtinNames.has(p.name) && !(p.name === 'adsb.one' && !p.enabled),
              ),
              local: (pa.local ?? dr.adsb.local).map(normalizeRadarLink),
            },
            formationFlight: normalizeRadarLink({ ...dr.formationFlight, ...(pr.formationFlight ?? {}) }),
            radio: { ...dr.radio, ...(pr.radio ?? {}) },
            map: {
              ...dr.map,
              ...(pr.map ?? {}),
              visible: { ...dr.map.visible, ...(pr.map?.visible ?? {}) },
            },
            alerts: { ...dr.alerts, ...(pr.alerts ?? {}) },
          };
        })(),
        catalog: normalizeCatalog(parsed.catalog, parsed.radar?.adsb?.builtins),
        detail3D: normalizeDetail3D(parsed.detail3D, (parsed as { highRes3D?: unknown }).highRes3D),
        airspace: (() => {
          const da = defaults.airspace;
          const pa = (parsed.airspace ?? {}) as Partial<AirspaceSettings>;
          const pl = (pa.layers ?? {}) as Partial<AeroLayers>;
          return {
            ...da,
            ...pa,
            layers: {
              airspaces: { ...da.layers.airspaces, ...(pl.airspaces ?? {}) },
              geozones: { ...da.layers.geozones, ...(pl.geozones ?? {}) },
              fence: { ...da.layers.fence, ...(pl.fence ?? {}) },
              rally: { ...da.layers.rally, ...(pl.rally ?? {}) },
              obstacles: { ...da.layers.obstacles, ...(pl.obstacles ?? {}) },
              airports: { ...da.layers.airports, ...(pl.airports ?? {}) },
              rc: { ...da.layers.rc, ...(pl.rc ?? {}) },
            },
          };
        })(),
        rcControl: {
          ...DEFAULT_RC_CONTROL,
          ...(parsed.rcControl ?? {}),
        },
        updateCheck: {
          ...DEFAULT_UPDATE_CHECK,
          ...(parsed.updateCheck ?? {}),
        },
        telemetryApi: (() => {
          const pt = (parsed.telemetryApi ?? {}) as Partial<TelemetryApiSettings> & { udp?: unknown };
          // Pre-release shape had a UDP *target* object; the subscribe model needs only a switch.
          const udp = typeof pt.udp === 'object' && pt.udp !== null
            ? Boolean((pt.udp as { enabled?: boolean }).enabled)
            : (typeof pt.udp === 'boolean' ? pt.udp : DEFAULT_TELEMETRY_API.udp);
          return { ...DEFAULT_TELEMETRY_API, ...pt, udp };
        })(),
      };
    }
  } catch {
    // Any throw above drops the whole profile to defaults: the normalizers must never throw.
  }
  return { ...defaults };
}

function createSettingsStore() {
  const initial = load();
  const { subscribe, set, update } = writable<AppSettings>(initial);

  return {
    subscribe,
    set(value: AppSettings) {
      localStorage.setItem(STORAGE_KEY, JSON.stringify(value));
      set(value);
    },
    update(updater: (s: AppSettings) => AppSettings) {
      update((current) => {
        const next = updater(current);
        localStorage.setItem(STORAGE_KEY, JSON.stringify(next));
        return next;
      });
    },
    /** Update a single field without replacing the whole object */
    patch(partial: Partial<AppSettings>) {
      update((current) => {
        const next = { ...current, ...partial };
        localStorage.setItem(STORAGE_KEY, JSON.stringify(next));
        return next;
      });
    },
  };
}

export const settings = createSettingsStore();
