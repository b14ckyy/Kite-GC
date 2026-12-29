// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// Flight log Tauri command wrappers; types (./flightlogTypes) and helpers (../helpers/flightlogHelpers)
// are re-exported here.

import { invoke } from '@tauri-apps/api/core';

export type {
  FlightSummary,
  Flight,
  TelemetryRecord,
  LogbookSortMode,
  LogbookSortDimension,
  FlightTreeSecondLevel,
  FlightTreeTopLevel,
  FlightTree,
  BlackboxImportSuccess,
  BlackboxImportSuccessLinkable,
  BlackboxImportDuplicate,
  BlackboxImportStatus,
  BlackboxImportProgress,
  KflightImportResult,
} from './flightlogTypes';

export {
  buildFlightTree,
  formatDurationSec,
  formatFlightDateTime,
  formatFlightClock,
  flightTzLabel,
} from '../helpers/flightlogHelpers';

// ── Tauri command wrappers ───────────────────────────────────────────

import type { FlightSummary, Flight, TelemetryRecord, BatteryRecord, GpsRecord, BlackboxImportStatus, KflightImportResult, LibraryMission, LibraryMissionInput, BatteryPack, BatteryPackInput, BatteryAggregate, BatteryFile, Vehicle, VehicleInput, VehicleAggregate, VehicleFile, VehicleResolution, MissionFile, TrackKmlExtras } from './flightlogTypes';
import type { BatteryInstance, GpsReceiver } from './telemetry';

/** Save a mission to the library (dedup by content hash). Returns the mission id. */
export async function missionDbSave(mission: LibraryMissionInput, dbPath: string): Promise<number> {
  return invoke<number>('mission_db_save', {
    mission,
    dbPath: dbPath || undefined,
  });
}

/** Link a recorded flight to a library mission. */
export async function flightLinkMission(flightId: number, missionId: number, dbPath: string): Promise<void> {
  return invoke<void>('flight_link_mission', {
    flightId,
    missionId,
    dbPath: dbPath || undefined,
  });
}

/** Unlink a flight from its mission (Logbook unlink). */
export async function flightUnlinkMission(flightId: number, dbPath: string): Promise<void> {
  return invoke<void>('flight_unlink_mission', {
    flightId,
    dbPath: dbPath || undefined,
  });
}

/** Delete a library mission (unlinks referencing flights first). */
export async function missionDbDelete(id: number, dbPath: string): Promise<void> {
  return invoke<void>('mission_db_delete', {
    id,
    dbPath: dbPath || undefined,
  });
}

/** List the flights that link a given mission (reverse lookup + delete warning). */
export async function missionDbFlights(missionId: number, dbPath: string): Promise<FlightSummary[]> {
  return invoke<FlightSummary[]>('mission_db_flights', {
    missionId,
    dbPath: dbPath || undefined,
  });
}

/** List all library missions (newest first). */
export async function missionDbList(dbPath: string): Promise<LibraryMission[]> {
  return invoke<LibraryMission[]>('mission_db_list', {
    dbPath: dbPath || undefined,
  });
}

/** Replace a library mission's content hash while it still is `oldHash`; `false` = the entry changed
 *  meanwhile, or another entry holds the new hash. */
export async function missionDbSetHash(id: number, contentHash: string, oldHash: string, dbPath: string): Promise<boolean> {
  return invoke<boolean>('mission_db_set_hash', { id, contentHash, oldHash, dbPath: dbPath || undefined });
}

/** The flights of entry `id` move to entry `into`, which keeps its own name, notes and data; `id` is deleted. */
export async function missionDbMerge(id: number, into: number, dbPath: string): Promise<void> {
  return invoke<void>('mission_db_merge', { id, into, dbPath: dbPath || undefined });
}

/** Update a mission's name + notes (Manager rename / notes edit). */
export async function missionDbSetMeta(id: number, name: string, notes: string | null, dbPath: string): Promise<void> {
  return invoke<void>('mission_db_set_meta', {
    id,
    name,
    notes,
    dbPath: dbPath || undefined,
  });
}

export async function missionFileWrite(path: string, id: number, dbPath: string): Promise<void> {
  return invoke<void>('mission_file_write', { path, id, dbPath: dbPath || undefined });
}

/** `extra_json` is the file's extra data as text: it is stored as it is, never re-serialised here. */
export async function missionFileRead(path: string): Promise<{ file: MissionFile; extra_json: string | null }> {
  return invoke<{ file: MissionFile; extra_json: string | null }>('mission_file_read', { path });
}

export async function missionDbSetExtra(id: number, extraJson: string | null, dbPath: string): Promise<void> {
  return invoke<void>('mission_db_set_extra', { id, extraJson, dbPath: dbPath || undefined });
}

/** Export a library mission (its waypoints JSON) to a .mission file (INAV); `home`: its start point [lat, lon]. */
export async function missionExportFileFromJson(path: string, waypointsJson: string, home: [number, number] | null): Promise<void> {
  return invoke<void>('mission_save_file_from_json', {
    path,
    waypointsJson,
    home,
  });
}

/** Fetch a library mission by id. */
export async function missionDbGet(id: number, dbPath: string): Promise<LibraryMission | null> {
  return invoke<LibraryMission | null>('mission_db_get', {
    id,
    dbPath: dbPath || undefined,
  });
}

/** Find a library mission by content hash (import dedup-match / save NEW-vs-OVERWRITE check). */
export async function missionDbFindByHash(contentHash: string, dbPath: string): Promise<LibraryMission | null> {
  return invoke<LibraryMission | null>('mission_db_find_by_hash', {
    contentHash,
    dbPath: dbPath || undefined,
  });
}

/** Overwrite an existing library mission in place (OVERWRITE on save). */
export async function missionDbUpdate(id: number, mission: LibraryMissionInput, dbPath: string): Promise<void> {
  return invoke<void>('mission_db_update', {
    id,
    mission,
    dbPath: dbPath || undefined,
  });
}

/** Reverse-geocode a mission (bbox centroid) and store its location_name. Fire-and-forget. */
export async function missionDbGeocode(id: number, lang: string, dbPath: string): Promise<string | null> {
  return invoke<string | null>('mission_db_geocode', {
    id,
    lang: lang || undefined,
    dbPath: dbPath || undefined,
  });
}

/** The mission linked to a recorded flight (replay `WP N/X` source), or null. */
export async function missionDbForFlight(flightId: number, dbPath: string): Promise<LibraryMission | null> {
  return invoke<LibraryMission | null>('mission_db_for_flight', {
    flightId,
    dbPath: dbPath || undefined,
  });
}

/** `flights.alt_relative`: the track's altitude is relative to the arming point. Null when the flight
 *  stores no value (imported logs, opened files) — then `isRelativeAltitudeProtocol` decides. */
export async function flightAltRelative(flightId: number, dbPath: string): Promise<boolean | null> {
  return invoke<boolean | null>('flight_alt_relative', {
    flightId,
    dbPath: dbPath || undefined,
  });
}

/** Blackbox-header waypoint count for a flight (replay `WP N/X` fallback), or null. */
export async function flightLoggedWpCount(flightId: number, dbPath: string): Promise<number | null> {
  return invoke<number | null>('flight_logged_wp_count', {
    flightId,
    dbPath: dbPath || undefined,
  });
}

// ── Battery library ─────────────────────────────────────────────────

/** Create a new battery pack (serial UNIQUE → duplicate rejects). Returns the new id. */
export async function batteryDbCreate(battery: BatteryPackInput, dbPath: string): Promise<number> {
  return invoke<number>('battery_db_create', { battery, dbPath: dbPath || undefined });
}

/** Update a pack's identity/spec fields (not serial, not baseline). */
export async function batteryDbUpdate(id: number, battery: BatteryPackInput, dbPath: string): Promise<void> {
  return invoke<void>('battery_db_update', { id, battery, dbPath: dbPath || undefined });
}

/** List all battery packs (newest first). */
export async function batteryDbList(dbPath: string): Promise<BatteryPack[]> {
  return invoke<BatteryPack[]>('battery_db_list', { dbPath: dbPath || undefined });
}

/** Fetch a pack by id. */
export async function batteryDbGet(id: number, dbPath: string): Promise<BatteryPack | null> {
  return invoke<BatteryPack | null>('battery_db_get', { id, dbPath: dbPath || undefined });
}

/** Find a pack by serial (link resolution / unknown-serial check), or null. */
export async function batteryDbFindBySerial(serial: string, dbPath: string): Promise<BatteryPack | null> {
  return invoke<BatteryPack | null>('battery_db_find_by_serial', { serial, dbPath: dbPath || undefined });
}

/** Delete a pack (flights keep their serial → "not in library"). */
export async function batteryDbDelete(id: number, dbPath: string): Promise<void> {
  return invoke<void>('battery_db_delete', { id, dbPath: dbPath || undefined });
}

/** Add consumption to a pack's persistent baseline (additive only). */
export async function batteryDbAddUsage(
  id: number,
  flightSeconds: number,
  mah: number,
  cycles: number,
  charges: number,
  dbPath: string,
): Promise<void> {
  return invoke<void>('battery_db_add_usage', {
    id, flightSeconds, mah, cycles, charges, dbPath: dbPath || undefined,
  });
}

/** Aggregate the flights linked to a serial (dynamic part of the lifetime). */
export async function batteryDbAggregate(serial: string, dbPath: string): Promise<BatteryAggregate> {
  return invoke<BatteryAggregate>('battery_db_aggregate', { serial, dbPath: dbPath || undefined });
}

/** List the flights linked to a serial (Manager detail + delete warning). */
export async function batteryDbFlights(serial: string, dbPath: string): Promise<FlightSummary[]> {
  return invoke<FlightSummary[]>('battery_db_flights', { serial, dbPath: dbPath || undefined });
}

/** Set (or clear, with an empty string) the soft battery-serial link on a flight. */
export async function flightSetBatterySerial(flightId: number, serial: string, dbPath: string): Promise<void> {
  return invoke<void>('flight_set_battery_serial', { flightId, serial, dbPath: dbPath || undefined });
}

/** Set a pack's baseline to absolute values (import new / overwrite). */
export async function batteryDbSetBaseline(
  id: number,
  flightSeconds: number,
  mah: number,
  cycles: number,
  charges: number,
  dbPath: string,
): Promise<void> {
  return invoke<void>('battery_db_set_baseline', {
    id, flightSeconds, mah, cycles, charges, dbPath: dbPath || undefined,
  });
}

/** Write a battery pack to a `.kbatt` file. */
export async function batteryFileWrite(path: string, file: BatteryFile): Promise<void> {
  return invoke<void>('battery_file_write', { path, file });
}

/** Read + validate a `.kbatt` file (import preview). */
export async function batteryFileRead(path: string): Promise<BatteryFile> {
  return invoke<BatteryFile>('battery_file_read', { path });
}

// ── Vehicle library ─────────────────────────────────────────────────

/** Create a new vehicle. Returns the new id. */
export async function vehicleDbCreate(vehicle: VehicleInput, dbPath: string): Promise<number> {
  return invoke<number>('vehicle_db_create', { vehicle, dbPath: dbPath || undefined });
}

/** Update a vehicle's fields. */
export async function vehicleDbUpdate(id: number, vehicle: VehicleInput, dbPath: string): Promise<void> {
  return invoke<void>('vehicle_db_update', { id, vehicle, dbPath: dbPath || undefined });
}

/** List all vehicles (newest first). */
export async function vehicleDbList(dbPath: string): Promise<Vehicle[]> {
  return invoke<Vehicle[]>('vehicle_db_list', { dbPath: dbPath || undefined });
}

/** Fetch a vehicle by id. */
export async function vehicleDbGet(id: number, dbPath: string): Promise<Vehicle | null> {
  return invoke<Vehicle | null>('vehicle_db_get', { id, dbPath: dbPath || undefined });
}

/** Find a vehicle by craft name (link resolution / "create from craft name"), or null. */
export async function vehicleDbFindByCraftName(craftName: string, dbPath: string): Promise<Vehicle | null> {
  return invoke<Vehicle | null>('vehicle_db_find_by_craft_name', { craftName, dbPath: dbPath || undefined });
}

/** Vehicle carrying this FC hardware id (UAV Info panel: "in library" check → "View in library"). */
export async function vehicleDbFindByFcUid(fcUid: string, dbPath: string): Promise<Vehicle | null> {
  return invoke<Vehicle | null>('vehicle_db_find_by_fc_uid', { fcUid, dbPath: dbPath || undefined });
}

/** Delete a vehicle (its flights are un-linked → "not in library", never deleted). */
export async function vehicleDbDelete(id: number, dbPath: string): Promise<void> {
  return invoke<void>('vehicle_db_delete', { id, dbPath: dbPath || undefined });
}

/** Aggregate the flights linked to a vehicle (totals + records). */
export async function vehicleDbAggregate(vehicleId: number, dbPath: string): Promise<VehicleAggregate> {
  return invoke<VehicleAggregate>('vehicle_db_aggregate', { vehicleId, dbPath: dbPath || undefined });
}

/** List the flights linked to a vehicle. */
export async function vehicleDbFlights(vehicleId: number, dbPath: string): Promise<FlightSummary[]> {
  return invoke<FlightSummary[]>('vehicle_db_flights', { vehicleId, dbPath: dbPath || undefined });
}

/** Resolve a flight identity to its library vehicle: FC id first, craft name as fallback. */
export async function vehicleDbResolve(fcUid: string | null, craftName: string | null, dbPath: string): Promise<VehicleResolution> {
  return invoke<VehicleResolution>('vehicle_db_resolve', { fcUid, craftName, dbPath: dbPath || undefined });
}

/** Link every flight flown with this craft name and/or FC id to the vehicle. Returns the number linked. */
export async function vehicleDbLinkFlights(
  vehicleId: number,
  craftName: string | null,
  fcUid: string | null,
  onlyUnlinked: boolean,
  dbPath: string,
): Promise<number> {
  return invoke<number>('vehicle_db_link_flights', { vehicleId, craftName, fcUid, onlyUnlinked, dbPath: dbPath || undefined });
}

/** Dry run of `vehicleDbLinkFlights`: how many flights it would link. */
export async function vehicleDbLinkFlightsCount(
  vehicleId: number,
  craftName: string | null,
  fcUid: string | null,
  onlyUnlinked: boolean,
  dbPath: string,
): Promise<number> {
  return invoke<number>('vehicle_db_link_flights_count', { vehicleId, craftName, fcUid, onlyUnlinked, dbPath: dbPath || undefined });
}

/** Give a vehicle an FC hardware id (null clears it) and take it off every other vehicle that stores it.
 *  Returns how many other vehicles lost it. */
export async function vehicleDbSetFcUid(vehicleId: number, fcUid: string | null, dbPath: string): Promise<number> {
  return invoke<number>('vehicle_db_set_fc_uid', { vehicleId, fcUid, dbPath: dbPath || undefined });
}

/** Move all flights of one vehicle to another. Returns the number moved. */
export async function vehicleDbTransferFlights(fromId: number, toId: number, dbPath: string): Promise<number> {
  return invoke<number>('vehicle_db_transfer_flights', { fromId, toId, dbPath: dbPath || undefined });
}

/** Link a flight to a library vehicle, or un-link it (`null`). */
export async function flightSetVehicle(flightId: number, vehicleId: number | null, dbPath: string): Promise<void> {
  return invoke<void>('flight_set_vehicle', { flightId, vehicleId, dbPath: dbPath || undefined });
}

/** Set a vehicle's lifetime baseline to absolute values (adopt FC stats / `.kvehicle` import). */
export async function vehicleDbSetBaseline(
  id: number,
  flightCount: number,
  totalTimeS: number,
  totalDistM: number,
  totalEnergy: number,
  dbPath: string,
): Promise<void> {
  return invoke<void>('vehicle_db_set_baseline', {
    id, flightCount, totalTimeS, totalDistM, totalEnergy, dbPath: dbPath || undefined,
  });
}

/** Write a vehicle to a `.kvehicle` file (self-contained). */
export async function vehicleFileWrite(path: string, file: VehicleFile): Promise<void> {
  return invoke<void>('vehicle_file_write', { path, file });
}

/** Read + validate a `.kvehicle` file. */
export async function vehicleFileRead(path: string): Promise<VehicleFile> {
  return invoke<VehicleFile>('vehicle_file_read', { path });
}

export async function listFlights(dbPath: string): Promise<FlightSummary[]> {
  return invoke<FlightSummary[]>('flightlog_list', {
    dbPath: dbPath || undefined,
  });
}

export async function getFlight(id: number, dbPath: string): Promise<Flight | null> {
  return invoke<Flight | null>('flightlog_get', {
    flightId: id,
    dbPath: dbPath || undefined,
  });
}

/** How long a track load waits for its heights: from disk they come well inside this, also from an SD
 *  card; a terrain tile that has to be downloaded first takes longer. */
const TRACK_HEIGHTS_GRACE_MS = 2000;

/** `onLateHeights` = the heights came after the track was returned (terrain download): the list is
 *  index-aligned with the track, which already carries them; a caller that shows the track redraws. */
export async function getFlightTrack(
  id: number,
  dbPath: string,
  onLateHeights?: (flightId: number, heights: TrackHeightList) => void,
): Promise<TelemetryRecord[]> {
  const heights = loadTrackHeights(id, dbPath);
  const late = Symbol('late');
  const grace = new Promise<typeof late>((resolve) => setTimeout(() => resolve(late), TRACK_HEIGHTS_GRACE_MS));
  const track = await invoke<TelemetryRecord[]>('flightlog_get_track', {
    flightId: id,
    dbPath: dbPath || undefined,
  });
  // Multi-battery: join per-instance samples (battery_records) onto the track by timestamp. Empty for
  // single-battery flights → records keep no `batteries` and the widget falls back to the primary.
  const bats = await invoke<BatteryRecord[]>('flightlog_get_battery_records', {
    flightId: id,
    dbPath: dbPath || undefined,
  });
  if (bats.length > 0) {
    const byTs = new Map<number, BatteryInstance[]>();
    for (const b of bats) {
      const inst: BatteryInstance = {
        id: b.instance,
        voltage: b.voltage ?? 0,
        current: b.current_a ?? 0,
        mahDrawn: b.mah_drawn ?? 0,
        percentage: b.battery_percentage ?? 0,
        cellCount: b.cell_count ?? 0,
        temperature: b.temperature,
      };
      const arr = byTs.get(b.timestamp_ms);
      if (arr) arr.push(inst);
      else byTs.set(b.timestamp_ms, [inst]);
    }
    for (const rec of track) {
      const list = byTs.get(rec.timestamp_ms);
      if (list) rec.batteries = list;
    }
  }
  // The receivers are an extra: failing to read them must not cost the replay.
  const gps = await invoke<GpsRecord[]>('flightlog_get_gps_records', {
    flightId: id,
    dbPath: dbPath || undefined,
  }).catch((e) => {
    console.warn('[flightlog] GPS receiver rows not loaded:', e);
    return [] as GpsRecord[];
  });
  if (gps.length > 0) attachGpsReceivers(track, gps);
  const inTime = await Promise.race([heights, grace]);
  if (inTime !== late) {
    applyTrackHeights(track, trackHeightList(inTime, track.length));
  } else {
    void heights.then((res) => {
      const list = trackHeightList(res, track.length);
      if (!list) return;
      applyTrackHeights(track, list);
      onLateHeights?.(id, list);
    });
  }
  return track;
}

interface TrackHeights {
  reference: 'msl' | 'anchored' | 'launch';
  heights: (number | null)[];
}

/** The heights are an extra as well: a failed call leaves the track on its stored altitudes. */
function loadTrackHeights(id: number, dbPath: string): Promise<TrackHeights | null> {
  return invoke<TrackHeights>('flightlog_get_track_heights', {
    flightId: id,
    dbPath: dbPath || undefined,
  }).catch((e) => {
    console.warn('[flightlog] track heights not loaded:', e);
    return null;
  });
}

/** One sea-level height per track record, `undefined` where there is none. */
export type TrackHeightList = (number | undefined)[];

/** `heights` is index-aligned with `flightlog_get_track`; launch-relative heights are no sea level and stay off. */
function trackHeightList(res: TrackHeights | null, records: number): TrackHeightList | null {
  if (!res || res.reference === 'launch') return null;
  if (res.heights.length !== records) {
    console.warn(`[flightlog] track heights skipped: ${res.heights.length} for ${records} records`);
    return null;
  }
  return res.heights.map((h) => (h != null && Number.isFinite(h) ? h : undefined));
}

/** Also for a track held in `$state`: there the heights must go in through the proxy to be seen. */
export function applyTrackHeights(track: TelemetryRecord[], heights: TrackHeightList | null): void {
  if (!heights || heights.length !== track.length) return;
  for (let i = 0; i < track.length; i++) {
    const h = heights[i];
    if (h !== undefined) track[i].height_msl = h;
  }
}

/** As live: a receiver whose message stopped for this long counts as lost but stays listed. */
const GPS_RECEIVER_TIMEOUT_MS = 5000;

/** Each track record gets the receivers as they stood at its time: per receiver the newest sample at
 *  or before it. Both lists are ordered by time; the array is shared until something changes. */
function attachGpsReceivers(track: TelemetryRecord[], gps: GpsRecord[]): void {
  const latest = new Map<number, GpsRecord>();
  let next = 0;
  let key = '';
  let current: GpsReceiver[] = [];
  for (const rec of track) {
    while (next < gps.length && gps[next].timestamp_ms <= rec.timestamp_ms) {
      latest.set(gps[next].instance, gps[next]);
      next++;
    }
    if (latest.size === 0) continue;
    const rows = [...latest.values()].sort((a, b) => a.instance - b.instance);
    const lost = rows.map((g) => rec.timestamp_ms - g.timestamp_ms > GPS_RECEIVER_TIMEOUT_MS);
    const k = rows.map((g, i) => `${g.instance}:${g.timestamp_ms}:${lost[i] ? 1 : 0}`).join('|');
    if (k !== key) {
      key = k;
      current = rows.map((g, i) => ({
        id: g.instance,
        fixType: lost[i] ? 0 : (g.fix_type ?? 0),
        fixRaw: lost[i] ? 0 : (g.fix_raw ?? 0),
        numSat: lost[i] ? 0 : (g.num_sat ?? 0),
        hdop: lost[i] ? null : g.hdop,
        lat: g.lat ?? 0,
        lon: g.lon ?? 0,
        altMsl: g.alt_msl ?? 0,
        vdop: g.vdop,
        hAccM: g.h_acc_m,
        vAccM: g.v_acc_m,
        speedMs: g.speed_ms,
        courseDeg: g.course_deg,
        yawDeg: g.yaw_deg,
      }));
    }
    rec.gpsReceivers = current;
  }
}

export async function deleteFlight(id: number, dbPath: string): Promise<boolean> {
  return invoke<boolean>('flightlog_delete', {
    flightId: id,
    dbPath: dbPath || undefined,
  });
}

/** Commit the pending live-recording session into the main DB (End-Flight dialog Save).
 *  Returns the new flight id. Deferred commit — see ADR-041. `vehicleId` = the `vehicleId` of the
 *  session's `flight-recording-*` event; omitted → the only pending session (error if several). */
export async function flightlogCommitPending(vehicleId?: string | null): Promise<number> {
  return invoke<number>('flightlog_commit_pending_session', { vehicleId: vehicleId ?? undefined });
}

/** Discard the pending live-recording session (End-Flight dialog Discard) — drops the temp file. */
export async function flightlogDiscardPending(vehicleId?: string | null): Promise<void> {
  await invoke('flightlog_discard_pending_session', { vehicleId: vehicleId ?? undefined });
}

/** Continue-on-reconnect for a session interrupted by a disconnect while armed: move the pending
 *  session into the resume queue so the next connection resumes/finalizes it (ADR-042). Resolves
 *  to whether a session was queued (`false`: nothing was pending). */
export async function flightlogContinuePending(vehicleId?: string | null): Promise<boolean> {
  return invoke<boolean>('flightlog_continue_pending_session', { vehicleId: vehicleId ?? undefined });
}

/** An orphan temp recording session found at startup (crash/close recovery, ADR-042). */
export interface OrphanSession {
  temp_path: string;
  craft_name: string;
  start_time: string;
  duration_sec: number;
  sample_count: number;
}

/** Scan for an orphan temp session left by a crash/close; null if none. */
export async function scanOrphanSessions(dbPath: string): Promise<OrphanSession | null> {
  return invoke<OrphanSession | null>('flightlog_scan_orphan_sessions', { dbPath: dbPath || undefined });
}

/** Recovery → Discard: delete the orphan temp file. */
export async function recoverDiscard(tempPath: string): Promise<void> {
  await invoke('flightlog_recover_discard', { tempPath });
}

/** Recovery → Save Incomplete: commit the orphan to the DB as a finished flight; returns its id. */
export async function recoverSaveIncomplete(tempPath: string, dbPath: string): Promise<number> {
  return invoke<number>('flightlog_recover_save_incomplete', { tempPath, dbPath: dbPath || undefined });
}

/** Recovery → Continue on Reconnect: arm the orphan for resumption on the next connection. */
export async function recoverContinue(tempPath: string, dbPath: string): Promise<void> {
  await invoke('flightlog_recover_continue', { tempPath, dbPath: dbPath || undefined });
}

// ── Hi-res replay cache (Dev-Docs active/HIRES_REPLAY.md) ─────────────────────────────────

/** Gates the HI-RES toggle in the replay player. */
export interface HiresInfo {
  available: boolean;
  filename: string | null;
  /** Size of the archived original log (the cache will be roughly 5–6× this). */
  blob_size_bytes: number | null;
  /** Existing cache from an earlier toggle → re-enabling skips the parse. */
  cache_path: string | null;
}

export interface HiresParseOutcome {
  cache_path: string;
  rows: number;
  size_bytes: number;
  rate_hz: number;
}

export async function hiresInfo(flightId: number, dbPath: string): Promise<HiresInfo> {
  return invoke<HiresInfo>('flightlog_hires_info', { flightId, dbPath: dbPath || undefined });
}

/** Full-rate re-parse of the archived log; progress arrives via `flightlog-hires-progress`. */
export async function hiresParse(flightId: number, dbPath: string): Promise<HiresParseOutcome> {
  return invoke<HiresParseOutcome>('flightlog_hires_parse', { flightId, dbPath: dbPath || undefined });
}

/** Latest hi-res row at or before the timestamp; null before the first row. */
export async function hiresSample(cachePath: string, timestampMs: number): Promise<TelemetryRecord | null> {
  return invoke<TelemetryRecord | null>('flightlog_hires_sample', { cachePath, timestampMs });
}

/** Delete a flight's hi-res cache (deselect/close — toggling off keeps it). */
export async function hiresDrop(flightId: number, dbPath: string): Promise<void> {
  await invoke('flightlog_hires_drop', { flightId, dbPath: dbPath || undefined });
}

// ── Scratch store: open a log WITHOUT importing it (Dev-Docs active/OPEN_LOG_WITHOUT_IMPORT.md) ──

/** The throwaway scratch directory in the app's data folder — passed as `dbPath` to the ordinary
 *  importers and logbook commands while a file is open without being imported. */
export async function scratchDir(): Promise<string> {
  return invoke<string>('flightlog_scratch_dir');
}

/** Wipe the scratch directory (open/close/app start). */
export async function scratchClear(): Promise<void> {
  await invoke('flightlog_scratch_clear');
}

/** Wipe the hi-res cache (app start, database folder changed); `dbPath` names the folder whose
 *  old work folders are cleared along. */
export async function hiresCleanup(dbPath: string): Promise<void> {
  await invoke('flightlog_hires_cleanup', { dbPath: dbPath || undefined });
}

export async function updateFlightNotes(id: number, notes: string, dbPath: string): Promise<void> {
  return invoke('flightlog_update_notes', {
    flightId: id,
    notes,
    dbPath: dbPath || undefined,
  });
}

export async function updateFlightCraftName(id: number, craftName: string, dbPath: string): Promise<void> {
  return invoke('flightlog_update_craft_name', {
    flightId: id,
    craftName,
    dbPath: dbPath || undefined,
  });
}

export async function updateFlightPlatformType(id: number, platformType: number, dbPath: string): Promise<void> {
  return invoke('flightlog_update_platform_type', {
    flightId: id,
    platformType,
    dbPath: dbPath || undefined,
  });
}

export async function updateFlightPilot(id: number, pilotName: string, pilotId: string, dbPath: string): Promise<void> {
  return invoke('flightlog_update_pilot', {
    flightId: id,
    pilotName,
    pilotId,
    dbPath: dbPath || undefined,
  });
}

export async function geocodeFlight(id: number, dbPath: string, lang: string): Promise<string | null> {
  return invoke<string | null>('flightlog_geocode', {
    flightId: id,
    dbPath: dbPath || undefined,
    lang,
  });
}

export async function fetchFlightWeather(id: number, dbPath: string): Promise<void> {
  await invoke('flightlog_fetch_weather', {
    flightId: id,
    dbPath: dbPath || undefined,
  });
}

export async function updateFlightWeather(
  id: number,
  tempC: number | null,
  windMs: number | null,
  windDeg: number | null,
  description: string | null,
  dbPath: string,
): Promise<void> {
  await invoke('flightlog_update_weather', {
    flightId: id,
    tempC,
    windMs,
    windDeg,
    description: description || null,
    dbPath: dbPath || undefined,
  });
}

export async function getDefaultFlightlogPath(): Promise<string> {
  return invoke<string>('flightlog_default_db_path');
}

export async function getDefaultRawLogPath(): Promise<string> {
  return invoke<string>('flightlog_default_raw_log_path');
}

export async function importBlackboxLog(
  filePath: string,
  dbPath: string,
  logIndex?: number,
  forceImport: boolean = false,
  lang?: string,
): Promise<BlackboxImportStatus> {
  return invoke<BlackboxImportStatus>('flightlog_import_blackbox', {
    filePath,
    dbPath: dbPath || undefined,
    logIndex,
    forceImport,
    lang,
  });
}

/** The file name of a picked source as the user sees it: an Android document URI need not contain it. */
export async function pickedFileName(path: string): Promise<string> {
  return invoke<string>('file_display_name', { path });
}

/** A picked file's import is done: iOS drops the picker's copy in the app's temp folder (no-op elsewhere). */
export async function releasePickedFile(path: string): Promise<void> {
  await invoke('picked_file_release', { path });
}

/** Number of flight logs inside a Blackbox file (a flash download holds one per arm/disarm cycle). */
export async function blackboxLogCount(filePath: string): Promise<number> {
  return invoke<number>('flightlog_blackbox_log_count', { filePath });
}

/** True when INAV Blackbox logs go through the external blackbox_decode (`KITE_BLACKBOX_LEGACY=1`)
 *  instead of the built-in decoder — the only case in which the tool is checked for, offered or shown. */
export async function blackboxLegacyMode(): Promise<boolean> {
  return invoke<boolean>('blackbox_legacy_mode');
}

/** True when blackbox_decode is available (PATH, exe dir, or the auto-download dir). */
export async function blackboxDecoderAvailable(): Promise<boolean> {
  return invoke<boolean>('blackbox_decoder_available');
}

/** Version string of the installed blackbox_decode (e.g. "9.0.0 INAV 1918a75"), or null if absent. */
export async function blackboxDecoderVersion(): Promise<string | null> {
  return invoke<string | null>('blackbox_decoder_version');
}

/** Download + install blackbox_decode from the latest GitHub release (Windows only). Returns the
 *  installed path; progress is emitted on `flightlog-import-progress` (stage "decoder-download"). */
export async function downloadBlackboxDecode(): Promise<string> {
  return invoke<string>('download_blackbox_decode');
}

export async function importArdupilotLog(
  filePath: string,
  dbPath: string,
  forceImport: boolean = false,
  lang?: string,
): Promise<BlackboxImportStatus> {
  return invoke<BlackboxImportStatus>('flightlog_import_ardupilot', {
    filePath,
    dbPath: dbPath || undefined,
    forceImport,
    lang,
  });
}

export async function importUlogLog(
  filePath: string,
  dbPath: string,
  forceImport: boolean = false,
  lang?: string,
): Promise<BlackboxImportStatus> {
  return invoke<BlackboxImportStatus>('flightlog_import_ulog', {
    filePath,
    dbPath: dbPath || undefined,
    forceImport,
    lang,
  });
}

/** Result of parsing a recorded raw log (.rawmsp / .tlog) into the logbook (ADR-049). */
export interface RawImportResult {
  imported: number;
  skipped: number;
  flightIds: number[];
}

/** Parse a recorded raw serial log into the logbook as LIVE flights (split at arm/disarm). */
export async function importRawLog(filePath: string, dbPath: string): Promise<RawImportResult> {
  return invoke<RawImportResult>('flightlog_import_raw', {
    filePath,
    dbPath: dbPath || undefined,
  });
}

export async function linkFlights(flightA: number, flightB: number, dbPath: string): Promise<void> {
  await invoke('flightlog_link_flights', {
    flightA,
    flightB,
    dbPath: dbPath || undefined,
  });
}

export async function unlinkFlight(flightId: number, dbPath: string): Promise<void> {
  await invoke('flightlog_unlink_flight', {
    flightId,
    dbPath: dbPath || undefined,
  });
}

export async function findLinkableFlight(
  craftName: string,
  startTime: string,
  durationSec: number,
  dbPath: string,
): Promise<FlightSummary | null> {
  return invoke<FlightSummary | null>('flightlog_find_linkable', {
    craftName,
    startTime,
    durationSec,
    dbPath: dbPath || undefined,
  });
}

export async function exportFlights(
  flightIds: number[],
  outputPath: string,
  dbPath: string,
): Promise<number> {
  return invoke<number>('flightlog_export', {
    flightIds,
    outputPath,
    dbPath: dbPath || undefined,
  });
}

export async function exportBlackboxFile(
  flightId: number,
  outputPath: string,
  dbPath: string,
): Promise<string> {
  return invoke<string>('flightlog_export_blackbox', {
    flightId,
    outputPath,
    dbPath: dbPath || undefined,
  });
}

/** Original blackbox file info for a flight (filename + size), or null if none is stored. Gates the
 *  export/delete buttons and supplies the size shown next to them. */
export interface BlackboxFileInfo {
  filename: string;
  size_bytes: number;
}
export async function blackboxFileInfo(
  flightId: number,
  dbPath: string,
): Promise<BlackboxFileInfo | null> {
  return invoke<BlackboxFileInfo | null>('flightlog_blackbox_file_info', {
    flightId,
    dbPath: dbPath || undefined,
  });
}

export interface FlightDataSize {
  flight_id: number;
  source: 'live' | 'blackbox';
  bytes: number;
}
/** Estimated database size of a flight's own rows, and of its linked partner's — without the stored original log. */
/** A video attached to a flight (recorded from the RTSP stream). */
export interface FlightVideo {
  id: number;
  name: string;
  path: string | null;
  /** The file is below the recording folder (under any name, in any subfolder). */
  exists: boolean;
  duration_ms: number | null;
  codec: string | null;
  width: number | null;
  height: number | null;
  file_size: number | null;
}

/** `videoDir` = the recording folder ('' = the default): files are looked for below it, by their id. */
export async function flightVideos(flightId: number, dbPath: string, videoDir: string): Promise<FlightVideo[]> {
  return invoke<FlightVideo[]>('flightlog_flight_videos', {
    flightId,
    dbPath: dbPath || undefined,
    videoDir: videoDir || undefined,
  });
}

export async function flightDataSizes(flightId: number, dbPath: string): Promise<FlightDataSize[]> {
  return invoke<FlightDataSize[]>('flightlog_flight_data_sizes', { flightId, dbPath: dbPath || undefined });
}

/** Delete the stored original blackbox file for a flight (keeps the parsed flight + replay data).
 *  Returns the deleted file's original filename, or null if there was nothing to delete. */
export async function deleteBlackboxFile(flightId: number, dbPath: string): Promise<string | null> {
  return invoke<string | null>('flightlog_delete_blackbox_file', {
    flightId,
    dbPath: dbPath || undefined,
  });
}

/** The database's size in bytes before and after a compact. */
export interface CompactStats {
  size_before: number;
  size_after: number;
}

/** Compact (full VACUUM / defragment) the flight-log database. Returns its size before and after. */
export async function compactDatabase(dbPath: string): Promise<CompactStats> {
  return invoke<CompactStats>('flightlog_compact_db', { dbPath: dbPath || undefined });
}

/** `kml`: only for a KML / KMZ file. */
export async function exportTrackFile(
  flightId: number,
  outputPath: string,
  dbPath: string,
  kml?: TrackKmlExtras,
): Promise<void> {
  return invoke<void>('flightlog_export_track', {
    flightId,
    outputPath,
    dbPath: dbPath || undefined,
    kml,
  });
}

export async function importKflight(filePath: string, dbPath: string): Promise<KflightImportResult> {
  return invoke<KflightImportResult>('flightlog_import_kflight', {
    filePath,
    dbPath: dbPath || undefined,
  });
}

// Read a `.kflight` without importing it. No caller today (a `.kflight` is always imported); kept for a
// later preview. They return flight and track only — no mission, weather or GPS receiver rows.
export async function listKflightFlights(filePath: string): Promise<FlightSummary[]> {
  return invoke<FlightSummary[]>('flightlog_kflight_list', { filePath });
}

export async function getKflightFlight(filePath: string, flightId: number): Promise<Flight | null> {
  return invoke<Flight | null>('flightlog_kflight_get', { filePath, flightId });
}

export async function getKflightTrack(filePath: string, flightId: number): Promise<TelemetryRecord[]> {
  return invoke<TelemetryRecord[]>('flightlog_kflight_track', { filePath, flightId });
}
