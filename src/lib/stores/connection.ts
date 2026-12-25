// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// Connection state store
// Manages the reactive state of the FC connection across the UI

import { derived, get, writable } from 'svelte/store';
import { PLATFORM_AIRPLANE, PLATFORM_VTOL } from '$lib/helpers/uavIcons';

export type ConnectionStatus = 'disconnected' | 'connecting' | 'connected' | 'error';

export type TransportType = 'serial' | 'tcp' | 'udp' | 'ble';

export type ProtocolType = 'msp' | 'mavlink' | 'telemetry';

/** Standard network port per protocol + transport: MAVLink UDP 14550 (GCS convention) / TCP 5760 (ArduPilot
 *  SITL), MSP TCP 5761 (INAV SITL); MSP UDP has no standard, only a starting point. `telemetry` has no port, so
 *  `defaultNetPort` returns undefined and callers leave the port alone. */
const NET_PORT_DEFAULTS: Record<string, number> = {
  'mavlink:udp': 14550,
  'mavlink:tcp': 5760,
  'msp:udp': 14550,
  'msp:tcp': 5761,
};

/** The port Kite would fill in for this selection, or undefined if it has no standard one. */
export function defaultNetPort(protocol: string, transport: string): number | undefined {
  return NET_PORT_DEFAULTS[`${protocol}:${transport}`];
}

/** The address a network link uses: blank or "localhost" → the literal IPv4 loopback (the TCP transport takes
 *  IP literals only, and "localhost" may resolve to `::1`); any other host trimmed (touch keyboards append a
 *  space). */
export function netHostOrLocal(host: string): string {
  const h = host.trim();
  return h === '' || h.toLowerCase() === 'localhost' ? '127.0.0.1' : h;
}

export interface InavVersion {
  major: number;
  minor: number;
  patch: number;
}

export interface FeatureSet {
  version: InavVersion;
  autoland_config: boolean;
  /** Autoland config is within the GCS-validated INAV range (7.1.0..=10.0.x). Outside → "not validated". */
  autoland_validated: boolean;
  geozones: boolean;
  msp_rc: boolean;
  aux_rc: boolean;
  adsb_msp: boolean;
  /** Firmware can serve MSP over MAVLink TUNNEL (INAV ≥ 10.0) — capability only. */
  msp_tunnel_capable: boolean;
  /** THIS link runs MSP over MAVLink (the tunnel probe + INAV handshake through it succeeded). */
  msp_tunnel: boolean;
}

export interface FcInfo {
  msp_protocol: number;
  api_version: string;
  fc_variant: string;
  fc_version: string;
  craft_name: string;
  board_id: string;
  hardware_revision: number;
  platform_type: number;
  mixer_preset: number;
  features: FeatureSet | null;
  /** MAVLink HEARTBEAT MAV_TYPE (ArduPilot/PX4 only; 0 for MSP). The only reliable QuadPlane signal
   *  (a QuadPlane reports fc_variant "ArduPlane" but a VTOL_* MAV_TYPE). */
  mav_type: number;
  /** FC hardware id (INAV MSP_UID / MAVLink uid2), null for passive telemetry and synthetic ids.
   *  Vehicle-library key: flight linking and the platform type on connect. */
  fc_uid: string | null;
  /** Blackbox / dataflash logging enabled on the FC (INAV from the handshake; ArduPilot / PX4 once the
   *  LOG_BACKEND_TYPE / SDLOG_MODE reply arrives via `telemetry-vehicle`). null = unknown. */
  blackbox: boolean | null;
}

export interface PortInfo {
  path: string;
  label: string;
  port_type: string;
}

export interface BleDeviceInfo {
  id: string;
  name: string;
  profile: string;
  rssi: number | null;
}

export interface ConnectionInfo {
  status: ConnectionStatus;
  protocolType: ProtocolType;
  transportType: TransportType;
  port: string;
  baudRate: number;
  errorMessage: string;
  fcInfo: FcInfo | null;
  /** MAVLink link to INAV 10.0+ with MSP over MAVLink up (`fcInfo.features.msp_tunnel`). */
  mspTunnel: boolean;
}

export const connection = writable<ConnectionInfo>({
  status: 'disconnected',
  protocolType: 'msp',
  transportType: 'serial',
  port: '',
  baudRate: 115200,
  errorMessage: '',
  fcInfo: null,
  mspTunnel: false,
});

// ── Link capabilities: THE frontend answer to "what does this link carry" ── gate UI on these, never on
// `protocolType` alone: a MAVLink link with MSP over MAVLink (`mspTunnel`) serves the whole INAV/MSP surface
// and must not reach the ArduPilot/PX4 paths. Backend counterpart: `state::with_msp`.

/** The connected link carries MSP to an INAV FC — a direct MSP link, or MSP over MAVLink. */
export function linkHasMsp(c: ConnectionInfo): boolean {
  return c.status === 'connected' && (c.protocolType === 'msp' || c.mspTunnel);
}

/** The connected link is MAVLink to an ArduPilot/PX4-style autopilot (no MSP tunnel). */
export function linkIsArduPilot(c: ConnectionInfo): boolean {
  return c.status === 'connected' && c.protocolType === 'mavlink' && !c.mspTunnel;
}

/** Store form of `linkHasMsp` — INAV mission transfers, safehomes, geozones, craft name, stats. */
export const hasMsp = derived(connection, linkHasMsp);

/** Store form of `linkIsArduPilot` — ArduPilot mission panel, vehicle control, fence / rally. */
export const isArduPilotLink = derived(connection, linkIsArduPilot);

export type ConnectPhase = 'link' | 'handshake' | 'config';

/** Progress of the toolbar's connect in flight, one phase after the other; null = none. Written by
 *  connectionController only. */
export const connectProgress = writable<{ phase: ConnectPhase; current: number; total: number } | null>(null);

/** Platform type detected for the current link (handshake, QuadPlane answer); UAV Info shows it as a hint
 *  when the library or the dropdown set another. */
export const detectedPlatformType = writable<number>(0);

/** Who decided the shown platform type of the current link: the detection, the vehicle library (a vehicle
 *  with this FC id) or the UAV Info dropdown. Only a detected type follows a later detection. */
export const platformTypeSource = writable<'detected' | 'library' | 'manual'>('detected');

/** A QuadPlane reports MAV_TYPE_FIXED_WING; its Q_ENABLE answer turns the detected type into VTOL, and the
 *  shown one with it while the detection decides. */
export function promoteDetectedToVtol(): void {
  if (get(detectedPlatformType) !== PLATFORM_AIRPLANE) return;
  detectedPlatformType.set(PLATFORM_VTOL);
  if (get(platformTypeSource) !== 'detected') return;
  connection.update((c) => (c.fcInfo?.platform_type === PLATFORM_AIRPLANE
    ? { ...c, fcInfo: { ...c.fcInfo, platform_type: PLATFORM_VTOL } } : c));
}

/// Active protocol for the status box: primary name (MSP / MAVLink / SmartPort / CRSF / LTM) + an optional
/// tunneled secondary (e.g. ArduPilot passthrough → "MAVLink"). Set on connect for MSP/MAVLink; for passive
/// telemetry by the backend's `telemetry-protocol` event once the sub-protocol locks.
export const connectionProtocol = writable<{ primary: string; secondary: string | null }>({
  primary: '',
  secondary: null,
});

/// FC-link liveness for passive telemetry. The decoder re-emits cached state and the receiver/TX keeps
/// sending housekeeping (RSSI) after the FC drops, so the generic "any data" heartbeat never goes stale;
/// the backend's `telemetry-fc-link` tracks fresh FC-origin frames instead. true = FC data flowing.
export const fcLinkAlive = writable<boolean>(true);

export const availablePorts = writable<PortInfo[]>([]);

export const bleDevices = writable<BleDeviceInfo[]>([]);
