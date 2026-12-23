// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// Telemetry state store
// Holds real-time telemetry data received from the flight controller.
// Listens to Tauri events emitted by the MSP scheduler thread.

import { writable, get } from 'svelte/store';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { invoke } from '@tauri-apps/api/core';
import { connection, connectionProtocol, fcLinkAlive, platformTypeSource, promoteDetectedToVtol } from '$lib/stores/connection';
import { isActive, activeVehicleId, vehicles } from '$lib/stores/vehicles';
import { noteQuadplane } from '$lib/stores/missionArdupilot';
import type { FlightModeState } from '$lib/helpers/flightModeRegistry';

/** One battery monitor instance (ArduPilot/PX4 multi-battery). Live: from the `telemetry-batteries`
 *  event; replay: synthesised from `battery_records`. Single-battery setups have one entry derived from
 *  the primary battery fields. See docs/active/MULTI_BATTERY.md. */
export interface BatteryInstance {
  id: number;
  voltage: number;
  current: number;
  mahDrawn: number;
  percentage: number;
  cellCount: number;
  temperature: number | null;
}

/** One physical GPS receiver (MAVLink GPS_RAW_INT / GPS2_RAW), raw values. */
export interface GpsReceiver {
  /** 0 = GPS1. */
  id: number;
  /** Unified fix scale, as `TelemetryData.fixType`. */
  fixType: number;
  /** MAVLink GPS_FIX_TYPE: 0 no receiver · 1 no fix · 2 2D · 3 3D · 4 DGPS · 5 RTK float · 6 RTK fixed. */
  fixRaw: number;
  numSat: number;
  hdop: number | null;
  lat: number;
  lon: number;
  altMsl: number;
  // Null where the receiver or the firmware does not report it.
  vdop: number | null;
  hAccM: number | null;
  vAccM: number | null;
  speedMs: number | null;
  courseDeg: number | null;
  /** Heading of a dual-antenna receiver. */
  yawDeg: number | null;
}

/** Unified RC-link statistics (RC Link widget). Each field is null when the active protocol can't
 *  provide it — the widget shows present fields and hides the rest. `rssiPercent` is normalized at the
 *  backend source (which knows its own raw RSSI scale). */
export interface LinkStats {
  rssiPercent: number | null; // 0–100
  rssiDbm: number | null;     // raw dBm (CRSF, INAV 9.1+)
  lq: number | null;          // link quality 0–100
  snrDb: number | null;       // dB (CRSF, INAV 9.1+)
}

export interface TelemetryData {
  // GPS
  lat: number;
  lon: number;
  altMsl: number;
  /** `altMsl` is sea level already (a replayed track height): it must not go through `resolveTrueMsl`. */
  altMslTrue?: boolean;
  groundSpeed: number;
  numSat: number;
  fixType: number;
  gpsHdop: number;
  course: number;

  // Attitude
  roll: number;
  pitch: number;
  yaw: number;

  // Altitude (baro/nav)
  altitude: number;
  /** An altitude frame has arrived this connection: until then `altitude` is the 0 default, not an estimate. */
  altitudeSeen?: boolean;
  vario: number;

  // Airspeed
  airspeed: number;

  // Wind estimate (ArduPilot WIND live / INAV MSP2_INAV_WIND 10.0+ / blackbox replay).
  windDirFrom: number; // bearing the wind blows FROM (deg)
  windSpeedMs: number; // horizontal wind speed (m/s); 0 = none/invalid

  // Battery / Analog
  voltage: number;
  current: number;
  mAhDrawn: number;
  rssi: number;
  power: number;
  batteryPercentage: number;
  cellCount: number;

  // Throttle output, 0–100% (INAV MSP2_INAV_MISC2 / MAVLink VFR_HUD). Drives the Speed widget bar.
  throttle: number;

  // Per-instance batteries (ArduPilot/PX4 multi-monitor). Empty for single-battery; the battery widget
  // then falls back to the primary fields above. See docs/active/MULTI_BATTERY.md.
  batteries: BatteryInstance[];

  // Physical GPS receivers (MAVLink; replay: from `gps_records`). Empty on every other protocol.
  gpsReceivers: GpsReceiver[];

  // RC link statistics (RSSI / LQ / SNR — protocol-dependent, see LinkStats)
  link: LinkStats;

  // Status
  armingFlags: number;
  /** True once at least one status event (the frame carrying `armingFlags`) has arrived this
   *  connection. Distinguishes "no status yet" from "status says disarmed" — both read as
   *  `armingFlags === 0`. The arm-edge detector must seed from a frame that actually carries the
   *  armed state: attitude/GPS arrive at 5–10 Hz and beat the 1 Hz status/HEARTBEAT after a
   *  (re)connect, so seeding on any first frame reads a false `disarmed` and a mid-flight reconnect
   *  then fires a bogus arm edge (which used to overwrite Home with the aircraft's position). */
  statusSeen: boolean;
  cpuLoad: number;
  sensorStatus: number;
  /** Raw flight-mode flags. For MAVLink this is the FC's `custom_mode` (used by the vehicle-control
   *  panel to match/highlight the active mode); for MSP it is INAV's box flag bitfield (forensic). */
  flightModeFlags: number;
  /** INAV `MSP RC OVERRIDE` box active (permanent ID 50). Not a flight mode, so it's surfaced
   *  separately here — drives the RC-control serial engage trigger. */
  mspRcOverride: boolean;

  // Sensor hardware status (from MSP_SENSOR_STATUS 151)
  // Values: 0=NONE, 1=OK, 2=UNAVAILABLE, 3=UNHEALTHY
  sensorGyro: number;
  sensorAcc: number;
  sensorMag: number;
  sensorBaro: number;
  sensorGps: number;
  sensorRangefinder: number;
  sensorPitot: number;
  sensorOpflow: number;

  /** RC receiver health (MAVLink SYS_STATUS RC_RECEIVER): 0=none, 1=OK (live valid RC input — any
   *  source, incl. a MAVLink-RC override like SIYI), 3=unhealthy. INAV leaves this 0. Unlocks the
   *  stick-flown modes when a real transmitter drives the FC (see rcLinkPresent). */
  sensorRcReceiver: number;

  /** Pre-arm readiness (MAVLink SYS_STATUS PREARM_CHECK): 0=unknown, 1=ready, 2=blocked. INAV leaves
   *  this 0 and signals blockers via armingFlags instead. Drives the toolbar arming indicator. */
  prearmHealthy: number;

  // EKF estimator health (ArduPilot only; INAV never emits these so the tile stays hidden)
  // ekfStatus: 0=none/unknown, 1=OK (green), 2=warning (amber), 3=error (red)
  // ekfType: 0=unknown, 2=EKF2, 3=EKF3 (from the AHRS_EKF_TYPE parameter)
  ekfStatus: number;
  ekfType: number;

  // Flight mode (canonical, protocol-agnostic — see flightModeRegistry) & navigation
  flightMode: FlightModeState;
  navState: number;
  /** FC's current target waypoint (MSP_NAV_STATUS live / blackbox in replay). 0 = none. */
  activeWpNumber: number;
  /** Size of the mission the FC holds, as a MAVLink FC reports it with the active item (without its home
   *  slot). 0 = none or not told. */
  fcMissionItems: number;

  /** Firmware variant of the connected FC ("INAV", "ArduPlane", "PX4", …): seeded from the handshake on
   *  connect (`setFcVariant`), set per sample in replay, empty when idle / on passive telemetry. */
  fcVariant: string;

  // Timestamps
  lastUpdate: number;
}

const defaultTelemetry: TelemetryData = {
  lat: 0, lon: 0, altMsl: 0, groundSpeed: 0, numSat: 0, fixType: 0, gpsHdop: 0, course: 0,
  roll: 0, pitch: 0, yaw: 0,
  altitude: 0, vario: 0,
  airspeed: 0,
  windDirFrom: 0, windSpeedMs: 0,
  voltage: 0, current: 0, mAhDrawn: 0, rssi: 0, power: 0, batteryPercentage: 0, cellCount: 0,
  throttle: 0,
  batteries: [],
  gpsReceivers: [],
  link: { rssiPercent: null, rssiDbm: null, lq: null, snrDb: null },
  armingFlags: 0, statusSeen: false, cpuLoad: 0, sensorStatus: 0, flightModeFlags: 0, mspRcOverride: false,
  sensorGyro: 0, sensorAcc: 0, sensorMag: 0, sensorBaro: 0,
  sensorGps: 0, sensorRangefinder: 0, sensorPitot: 0, sensorOpflow: 0, sensorRcReceiver: 0, prearmHealthy: 0,
  ekfStatus: 0, ekfType: 0,
  flightMode: { primary: '', modifiers: [] }, navState: 0, activeWpNumber: 0, fcMissionItems: 0,
  fcVariant: '',
  lastUpdate: 0,
};

export const telemetry = writable<TelemetryData>({ ...defaultTelemetry });

// ── Per-vehicle telemetry (multi-vehicle) ────────────────────────────
// `telemetry` above stays the ACTIVE vehicle's view (every widget reads it unchanged). Alongside it,
// every vehicle's latest state is kept by id so the map can draw the whole fleet. Listeners route each
// stamped payload through `upd()`: it always updates the vehicle's own entry and, for the active
// vehicle, the singleton too. `allTelemetry` is published throttled (~10 Hz) — the per-vehicle map
// changes on every frame of every vehicle and the fleet layer doesn't need more than that.
const perVehicle = new Map<string, TelemetryData>();
export const allTelemetry = writable<ReadonlyMap<string, TelemetryData>>(new Map());
let flushTimer: ReturnType<typeof setTimeout> | null = null;
function scheduleFlush(): void {
  if (flushTimer) return;
  flushTimer = setTimeout(() => {
    flushTimer = null;
    allTelemetry.set(new Map(perVehicle));
  }, 100);
}
function upd(payload: unknown, fn: (t: TelemetryData) => TelemetryData): void {
  const id = payload && typeof payload === 'object' ? (payload as { vehicleId?: unknown }).vehicleId : undefined;
  if (typeof id === 'string') {
    perVehicle.set(id, fn(perVehicle.get(id) ?? { ...defaultTelemetry }));
    scheduleFlush();
  }
  if (isActive(payload)) telemetry.update(fn);
}
// Switching the active vehicle: the singleton continues from that vehicle's last known state instead
// of a blank slate (so widgets don't flash zeros while its next frames arrive).
let seededFor: string | null = null;
activeVehicleId.subscribe((id) => {
  if (id === seededFor) return;
  seededFor = id;
  if (!id) return;
  telemetry.set({ ...(perVehicle.get(id) ?? defaultTelemetry) });
});
// Vehicles the backend dropped (link closed, HEARTBEAT timeout) leave the fleet map too.
vehicles.subscribe((known) => {
  let changed = false;
  for (const id of [...perVehicle.keys()]) {
    if (!known.has(id)) { perVehicle.delete(id); changed = true; }
  }
  if (changed) scheduleFlush();
});

// ── Dev GPS injection (debug only) ──────────────────────────────────
// Force the UAV position/altitude (+ a valid fix) regardless of the real telemetry, so conflict alerts
// and the map can be tested over busy airspace from the desk. Driven from the dev Debug Monitor.
export interface GpsInject {
  active: boolean;
  lat: number;
  lon: number;
  altMsl: number;
}

export const gpsInject = writable<GpsInject>({ active: false, lat: 0, lon: 0, altMsl: 0 });

/** Module-level mirror of the override so the live telemetry listeners can honour it (kept in sync by
 *  the subscription below). null = no injection. */
let gpsOverride: GpsInject | null = null;

let gpsInjectWasActive = false;
gpsInject.subscribe((g) => {
  gpsOverride = g.active ? g : null;
  if (g.active) {
    gpsInjectWasActive = true;
    telemetry.update((t) => ({
      ...t,
      lat: g.lat, lon: g.lon, altMsl: g.altMsl,
      fixType: 2, numSat: t.numSat || 12, // 3D fix
      lastUpdate: Date.now(),
    }));
  } else if (gpsInjectWasActive) {
    // Drop the fake fix so alerts deactivate; a real connection re-fills on its next GPS packet.
    // Guarded by `gpsInjectWasActive`: the subscription also fires once on app start with active=false,
    // and bumping `lastUpdate` there made an idle store look "live" (lat/lon 0,0) → widgets such as HOME
    // showed a bogus distance with no connection. Only clear when an injection was actually on.
    gpsInjectWasActive = false;
    telemetry.update((t) => ({ ...t, fixType: 0, lastUpdate: Date.now() }));
  }
});

/** Handshake result → store, so live readers (the raw telemetry popup) show the real firmware and not
 *  the idle default. Called once per connect; `resetTelemetry` clears it again on disconnect. */
export function setFcVariant(variant: string) {
  telemetry.update((t) => ({ ...t, fcVariant: variant }));
}

export function resetTelemetry() {
  telemetry.set({ ...defaultTelemetry });
  perVehicle.clear();
  scheduleFlush();
  // Altitude reference defaults back to MSL (replay/idle treat altMsl as true MSL). The ground anchor
  // is intentionally NOT cleared — it persists across reconnects so a relative-only session (LTM) keeps
  // its reference until a real-MSL protocol supersedes it.
  altReference.set({ msl: true });
  // Keep an active injection alive across a telemetry reset (e.g. disconnect while testing).
  if (gpsOverride) {
    const o = gpsOverride;
    telemetry.update((t) => ({ ...t, lat: o.lat, lon: o.lon, altMsl: o.altMsl, fixType: 2, numSat: 12 }));
  }
}

// ── Altitude reference + ground MSL anchor (relative-only protocols: LTM / CRSF) ─────
// Some passive protocols (LTM, CRSF) send only arming-relative altitude, never true MSL. To place the
// UAV against terrain (Live AGL widget, 3D map) we anchor that relative altitude to a ground MSL
// captured at the ARMING EDGE — when the aircraft is on the ground (rel ≈ 0) at the home point. The
// anchor persists across reconnects until a real-MSL protocol supersedes it. With no anchor (late
// connect, or armed in the air) the true MSL is unknown → AGL is shown as N/A.

/** True MSL from the active link; `telemetry-alt-ref` sets it per protocol and for a CRSF stream that shows MSL. */
export const altReference = writable<{ msl: boolean }>({ msl: true });
/** Ground MSL (m) captured at the arming edge for relative-only protocols, or null if unknown. */
export const groundAnchor = writable<number | null>(null);

/** |relative altitude| (m) at the arm edge must be below this to trust it as the ground reference —
 *  this also excludes "armed in the air" (HITL / mid-air arm), where no ground ref is recoverable. */
const GROUND_ARM_MAX_REL = 5;
/** An altitude this close (m) to the terrain at a real arm edge, standing still, is MSL after all (PX4 over
 *  CRSF, INAV without a barometer): no frame tells that. */
const ARM_MSL_MAX_DIFF = 20;
const ARM_MAX_GROUND_SPEED = 2;

/** Resolve true MSL from a (possibly relative) altitude + the altitude reference + the ground anchor.
 *  Returns null when the protocol is relative-only and no ground anchor is known (→ AGL/3D show N/A). */
export function resolveTrueMsl(altMsl: number, ref: { msl: boolean }, anchor: number | null): number | null {
  if (ref.msl) return altMsl; // protocol already reports true MSL
  if (anchor != null) return anchor + altMsl; // relative + captured ground MSL
  return null; // relative-only, no reference yet
}

let prevArmed = false;
let anchorBusy = false;

/** The arm-edge terrain lookup of a relative-only link is still running: its height is not known yet. */
export function groundAnchorPending(): boolean {
  return anchorBusy;
}

/** Arm edge of a relative-only link: anchor the ground MSL when on the ground, else detect an MSL altitude
 *  and tell the recorder. */
async function captureGroundAnchor(t: TelemetryData, sawDisarmed: boolean): Promise<void> {
  if (anchorBusy) return;
  if (get(altReference).msl) return; // protocol already in MSL → no anchor needed
  const validCoord = (t.lat !== 0 || t.lon !== 0) && Math.abs(t.lat) <= 90 && Math.abs(t.lon) <= 180;
  if (t.fixType < 1 || !validCoord) return; // need a GPS fix (2D or better)
  const onGround = Math.abs(t.altMsl) <= GROUND_ARM_MAX_REL;
  // Armed in the air, or met already armed (late connect, vehicle switch): no valid ground reference.
  if (!onGround && (!sawDisarmed || t.groundSpeed > ARM_MAX_GROUND_SPEED)) return;
  anchorBusy = true;
  const vid = get(activeVehicleId);
  try {
    const g = await invoke<number | null>('terrain_elevation', { lat: t.lat, lon: t.lon });
    // While the lookup ran, a CRSF stream can have shown MSL, or another vehicle can have become the active one.
    if (g == null || get(altReference).msl || get(activeVehicleId) !== vid) return;
    if (onGround) {
      groundAnchor.set(g);
      console.log(`[altAnchor] ground MSL anchor = ${g.toFixed(1)} m (captured at arm, rel ${t.altMsl.toFixed(1)} m)`);
    } else if (Math.abs(t.altMsl - g) <= ARM_MSL_MAX_DIFF) {
      altReference.set({ msl: true });
      groundAnchor.set(null);
      // The recorder stores the flight's reference: without this the replay anchors it as relative.
      void invoke('set_alt_reference_msl').catch((e) => console.warn('[altAnchor] recorder not told', e));
      console.log(`[altAnchor] altitude is MSL (${t.altMsl.toFixed(1)} m at arm, terrain ${g.toFixed(1)} m)`);
    }
  } catch (e) {
    console.warn('[altAnchor] terrain lookup failed', e);
  } finally {
    anchorBusy = false;
  }
}

// Detect the disarm→arm transition on the live telemetry stream (cheap; only acts on the edge).
// `disarmedOf`: the vehicle whose real disarmed status frame came last — a reset store or another vehicle's
// seed reads "disarmed" too, and a vehicle met already armed must not pass for one that just armed.
let disarmedOf: string | null | undefined;
telemetry.subscribe((t) => {
  const armed = (t.armingFlags & 0x04) !== 0;
  const vid = get(activeVehicleId);
  if (armed && !prevArmed) void captureGroundAnchor(t, disarmedOf === vid);
  if (!t.statusSeen || armed) disarmedOf = undefined;
  else disarmedOf = vid;
  prevArmed = armed;
});

// ── Event listeners for scheduler telemetry ─────────────────────────
// Every per-vehicle payload carries `vehicleId` (backend VehicleEmitter); `isActive()` drops frames
// from any vehicle other than the selected one so a shared link can't bleed into the widgets.

let unlisteners: UnlistenFn[] = [];
// Single-flight: connect, backend recovery and a page reload can all ask for the listeners at once.
// Two overlapping registrations used to interleave with the stop() at the top of the next call and
// leave the widgets without a live feed; now the second caller just awaits the first.
let startingListeners: Promise<void> | null = null;

// The one-shot answers of the connect sequence can arrive before `connect` returns, and an event without a
// listener is dropped: these listen from before the connect call until the last link is closed.
let connectUnlisteners: UnlistenFn[] = [];
let startingConnectListeners: Promise<void> | null = null;
const blackboxByVehicle = new Map<string, boolean>();

/** The logging-backend answer of a vehicle, if it has come — it may precede the connect result. */
export function blackboxOf(vehicleId: string): boolean | undefined {
  return blackboxByVehicle.get(vehicleId);
}

export function startConnectListeners(): Promise<void> {
  if (connectUnlisteners.length) return Promise.resolve();
  startingConnectListeners ??= registerConnectListeners().finally(() => { startingConnectListeners = null; });
  return startingConnectListeners;
}

async function registerConnectListeners() {
  connectUnlisteners = [
    // AHRS_EKF_TYPE: a parameter answer, not a live sample — must not bump lastUpdate.
    await listen<{ ekf_type: number }>('telemetry-ekf-type', (event) => {
      upd(event.payload, (t) => ({ ...t, ekfType: event.payload.ekf_type }));
    }),
    // Q_ENABLE (a QuadPlane may report MAV_TYPE_FIXED_WING; only this answer tells it from a plane) and the
    // logging backend (ArduPilot LOG_BACKEND_TYPE / PX4 SDLOG_MODE) for the vehicle-library save.
    await listen<{ vehicleId?: string; quadplane?: boolean; blackbox?: boolean }>('telemetry-vehicle', (event) => {
      if (event.payload.quadplane) noteQuadplane(event.payload);
      const blackbox = event.payload.blackbox;
      if (blackbox !== undefined && event.payload.vehicleId) blackboxByVehicle.set(event.payload.vehicleId, blackbox);
      if (!isActive(event.payload)) return;
      if (event.payload.quadplane) {
        promoteDetectedToVtol();
        // The backend raised its own copies (FC info, recorder) to VTOL before it sent this: a library or
        // manual type goes back in.
        const shown = get(connection).fcInfo?.platform_type;
        if (get(platformTypeSource) !== 'detected' && shown !== undefined) {
          void invoke('set_platform_type', { platformType: shown })
            .catch((e) => console.warn('[telemetry] restoring the platform type failed', e));
        }
      }
      if (blackbox !== undefined) {
        connection.update((c) => (c.fcInfo ? { ...c, fcInfo: { ...c.fcInfo, blackbox } } : c));
      }
    }),
    // Passive telemetry: true MSL, or only arming-relative altitude? Sent at the protocol lock, and again
    // when a CRSF stream turns out to carry MSL.
    await listen<{ msl: boolean }>('telemetry-alt-ref', (event) => {
      if (!isActive(event.payload)) return;
      altReference.set({ msl: event.payload.msl });
      // A real-MSL protocol supersedes any relative ground anchor.
      if (event.payload.msl) groundAnchor.set(null);
    }),
    // Passive telemetry: the locked protocol (+ optional secondary), sent on change only.
    await listen<{ primary: string; secondary: string | null }>('telemetry-protocol', (event) => {
      if (!isActive(event.payload)) return;
      connectionProtocol.set({ primary: event.payload.primary, secondary: event.payload.secondary });
    }),
  ];
}

export function stopConnectListeners() {
  for (const unlisten of connectUnlisteners) unlisten();
  connectUnlisteners = [];
  blackboxByVehicle.clear();
}

export function startTelemetryListeners(): Promise<void> {
  if (startingListeners) return startingListeners;
  startingListeners = startTelemetryListenersInner().finally(() => { startingListeners = null; });
  return startingListeners;
}

async function startTelemetryListenersInner() {
  stopTelemetryListeners();
  const fresh: UnlistenFn[] = [];
  unlisteners = fresh;

  fresh.push(
    await listen<{ roll: number; pitch: number; yaw: number }>('telemetry-attitude', (event) => {
      upd(event.payload, (t) => ({
        ...t,
        roll: event.payload.roll,
        pitch: event.payload.pitch,
        yaw: event.payload.yaw,
        lastUpdate: Date.now(),
      }));
    })
  );

  fresh.push(
    await listen<{
      fix_type: number; num_sat: number;
      lat: number; lon: number; alt_msl: number;
      ground_speed: number; course: number;
      gps_hdop?: number;
    }>('telemetry-gps', (event) => {
      const p = event.payload;
      const o = gpsOverride; // dev injection wins over real position/altitude when active
      upd(event.payload, (t) => ({
        ...t,
        fixType: o ? 2 : p.fix_type,
        numSat: p.num_sat,
        // Keep last valid HDOP when this packet omits it (or reports 0).
        gpsHdop: typeof p.gps_hdop === 'number' && p.gps_hdop > 0 ? p.gps_hdop : t.gpsHdop,
        lat: o ? o.lat : p.lat,
        lon: o ? o.lon : p.lon,
        altMsl: o ? o.altMsl : p.alt_msl,
        groundSpeed: p.ground_speed,
        course: p.course,
        lastUpdate: Date.now(),
      }));
    })
  );

  fresh.push(
    await listen<{ altitude: number; vario: number }>('telemetry-altitude', (event) => {
      upd(event.payload, (t) => ({
        ...t,
        altitude: event.payload.altitude,
        altitudeSeen: true,
        vario: event.payload.vario,
        lastUpdate: Date.now(),
      }));
    })
  );

  fresh.push(
    await listen<{
      voltage: number; mah_drawn: number; rssi: number; current: number;
      power: number; battery_percentage: number; cell_count: number;
    }>(
      'telemetry-analog',
      (event) => {
        const p = event.payload;
        upd(event.payload, (t) => ({
          ...t,
          voltage: p.voltage,
          current: p.current,
          mAhDrawn: p.mah_drawn,
          rssi: p.rssi,
          power: p.power,
          batteryPercentage: p.battery_percentage,
          cellCount: p.cell_count,
          lastUpdate: Date.now(),
        }));
      }
    )
  );

  fresh.push(
    await listen<{ throttle_pct: number; auto_throttle: boolean; uptime_s: number; flight_time_s: number }>(
      'telemetry-misc2',
      (event) => {
        // Only throttle is consumed continuously today; uptime/flight_time ride along for a future
        // flight-time timer (seeded once, then counted locally).
        upd(event.payload, (t) => ({ ...t, throttle: event.payload.throttle_pct, lastUpdate: Date.now() }));
      }
    )
  );

  fresh.push(
    await listen<{ value: { id: number; fix_type: number; fix_raw: number; num_sat: number; hdop: number | null; lat: number; lon: number; alt_msl: number; vdop: number | null; h_acc_m: number | null; v_acc_m: number | null; speed_ms: number | null; course_deg: number | null; yaw_deg: number | null }[] }>(
      'telemetry-gps-receivers',
      (event) => {
        const gpsReceivers: GpsReceiver[] = event.payload.value.map((r) => ({
          id: r.id,
          fixType: r.fix_type,
          fixRaw: r.fix_raw,
          numSat: r.num_sat,
          hdop: r.hdop,
          lat: r.lat,
          lon: r.lon,
          altMsl: r.alt_msl,
          vdop: r.vdop,
          hAccM: r.h_acc_m,
          vAccM: r.v_acc_m,
          speedMs: r.speed_ms,
          courseDeg: r.course_deg,
          yawDeg: r.yaw_deg,
        }));
        upd(event.payload, (t) => ({ ...t, gpsReceivers, lastUpdate: Date.now() }));
      }
    )
  );

  fresh.push(
    await listen<{ value: { id: number; voltage: number; current: number; mah_drawn: number; percentage: number; cell_count: number; temperature: number | null }[] }>(
      'telemetry-batteries',
      (event) => {
        const batteries: BatteryInstance[] = event.payload.value.map((b) => ({
          id: b.id,
          voltage: b.voltage,
          current: b.current,
          mahDrawn: b.mah_drawn,
          percentage: b.percentage,
          cellCount: b.cell_count,
          temperature: b.temperature,
        }));
        upd(event.payload, (t) => ({ ...t, batteries, lastUpdate: Date.now() }));
      }
    )
  );

  fresh.push(
    await listen<{ rssi_percent: number | null; rssi_dbm: number | null; lq: number | null; snr_db: number | null }>(
      'telemetry-linkstats',
      (event) => {
        const p = event.payload;
        upd(event.payload, (t) => ({
          ...t,
          link: { rssiPercent: p.rssi_percent, rssiDbm: p.rssi_dbm, lq: p.lq, snrDb: p.snr_db },
          lastUpdate: Date.now(),
        }));
      }
    )
  );

  fresh.push(
    await listen<{ arming_flags: number; flight_mode_flags: number; cpu_load: number; sensor_status: number; msp_rc_override?: boolean }>('telemetry-status', (event) => {
      // flight_mode_flags is forensic only; the canonical mode comes via telemetry-flightmode.
      upd(event.payload, (t) => ({
        ...t,
        armingFlags: event.payload.arming_flags,
        statusSeen: true,
        cpuLoad: event.payload.cpu_load,
        sensorStatus: event.payload.sensor_status,
        flightModeFlags: event.payload.flight_mode_flags,
        mspRcOverride: event.payload.msp_rc_override ?? false,
        lastUpdate: Date.now(),
      }));
    })
  );

  fresh.push(
    await listen<FlightModeState>('telemetry-flightmode', (event) => {
      upd(event.payload, (t) => ({
        ...t,
        flightMode: { primary: event.payload.primary, modifiers: event.payload.modifiers ?? [] },
        lastUpdate: Date.now(),
      }));
    })
  );

  fresh.push(
    await listen<{
      gyro: number; acc: number; mag: number; baro: number;
      gps: number; rangefinder: number; pitot: number; opflow: number; prearm: number;
      rc_receiver: number;
    }>('telemetry-sensor-status', (event) => {
      const p = event.payload;
      upd(event.payload, (t) => ({
        ...t,
        sensorGyro: p.gyro,
        sensorAcc: p.acc,
        sensorMag: p.mag,
        sensorBaro: p.baro,
        sensorGps: p.gps,
        sensorRangefinder: p.rangefinder,
        sensorPitot: p.pitot,
        sensorOpflow: p.opflow,
        sensorRcReceiver: p.rc_receiver,
        prearmHealthy: p.prearm,
        lastUpdate: Date.now(),
      }));
    })
  );

  // EKF estimator health (ArduPilot) — drives the header EKF indicator.
  fresh.push(
    await listen<{ status: number; max_variance: number; flags: number }>('telemetry-ekf-status', (event) => {
      upd(event.payload, (t) => ({ ...t, ekfStatus: event.payload.status, lastUpdate: Date.now() }));
    })
  );

  fresh.push(
    await listen<{ active_wp_number: number; nav_state: number; mission_total?: number | null }>('telemetry-nav-status', (event) => {
      upd(event.payload, (t) => ({
        ...t,
        activeWpNumber: event.payload.active_wp_number,
        navState: event.payload.nav_state,
        fcMissionItems: event.payload.mission_total ?? 0,
        lastUpdate: Date.now(),
      }));
    })
  );

  fresh.push(
    await listen<{ airspeed: number }>('telemetry-airspeed', (event) => {
      upd(event.payload, (t) => ({
        ...t,
        airspeed: event.payload.airspeed,
        lastUpdate: Date.now(),
      }));
    })
  );

  fresh.push(
    await listen<{ direction_from_deg: number; speed_ms: number }>('telemetry-wind', (event) => {
      upd(event.payload, (t) => ({
        ...t,
        windDirFrom: event.payload.direction_from_deg,
        windSpeedMs: event.payload.speed_ms,
        lastUpdate: Date.now(),
      }));
    })
  );

  // FC-link liveness (passive): fresh FC-origin frames, independent of the cached-state re-emit + RX noise.
  fresh.push(
    await listen<{ alive: boolean }>('telemetry-fc-link', (event) => {
      if (!isActive(event.payload)) return;
      fcLinkAlive.set(event.payload.alive);
    })
  );

  fresh.push(
    await listen<{ hdop: number }>('telemetry-gps-stats', (event) => {
      upd(event.payload, (t) => ({
        ...t,
        // Ignore invalid values to avoid one-frame UI oscillation.
        gpsHdop: event.payload.hdop > 0 ? event.payload.hdop : t.gpsHdop,
        lastUpdate: Date.now(),
      }));
    })
  );
}

export function stopTelemetryListeners() {
  for (const unlisten of unlisteners) {
    unlisten();
  }
  unlisteners = [];
}
