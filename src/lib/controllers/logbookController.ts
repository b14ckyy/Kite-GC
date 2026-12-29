// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

import { isRelativeAltitudeProtocol } from '$lib/helpers/altReference';
import {
  listFlights,
  getFlight,
  getFlightTrack,
  deleteFlight,
  updateFlightNotes,
  updateFlightCraftName,
  updateFlightPlatformType,
  updateFlightPilot,
  updateFlightWeather,
  geocodeFlight,
  fetchFlightWeather,
  importBlackboxLog,
  blackboxLogCount,
  importArdupilotLog,
  importUlogLog,
  importRawLog,
  type RawImportResult,
  linkFlights as linkFlightsStore,
  unlinkFlight as unlinkFlightStore,
  exportFlights,
  exportBlackboxFile,
  flightAltRelative,
  blackboxFileInfo as blackboxFileInfoStore,
  deleteBlackboxFile as deleteBlackboxFileStore,
  compactDatabase as compactDatabaseStore,
  type CompactStats,
  type BlackboxFileInfo,
  exportTrackFile,
  importKflight,
  type Flight,
  type FlightSummary,
  type TelemetryRecord,
  type KflightImportResult,
} from '$lib/stores/flightlog';
import type { TrackKmlExtras } from '$lib/stores/flightlogTypes';
import { isValidGpsCoordinate, hasKnownLocation } from '$lib/helpers/telemetry';

/** Result of selecting / loading a flight with all its metadata. */
export interface FlightSelection {
  flight: Flight | null;
  track: TelemetryRecord[];
  trackCount: number;
  notes: string;
  weatherTempC: string;
  weatherWindMs: string;
  weatherWindDir: string;
  weatherDesc: string;
  hasGpsData: boolean;
  /** The track's altitude is relative to the arming point: the stored `flights.alt_relative`, or the
   *  protocol label rule for a flight without one. */
  altRelative: boolean;
}

/** Load the flight summary list. */
export async function loadFlights(dbPath: string): Promise<FlightSummary[]> {
  return listFlights(dbPath);
}

/** Flight details + track, lazily enriching metadata (geocode + weather) — all the page needs, in one call. */
export async function selectFlightData(
  flightId: number,
  dbPath: string,
  locale: string,
  onLateHeights?: Parameters<typeof getFlightTrack>[2],
): Promise<FlightSelection> {
  let flight = await getFlight(flightId, dbPath);
  const track = await getFlightTrack(flightId, dbPath, onLateHeights);
  const storedAltRelative = await flightAltRelative(flightId, dbPath).catch((e) => {
    console.warn('[logbook] altitude reference not read:', e);
    return null;
  });
  const hasGpsData = track.some((p) => isValidGpsCoordinate(p.lat, p.lon));

  // Lazy geocode
  if (
    flight &&
    !hasKnownLocation(flight.location_name) &&
    flight.start_lat != null &&
    flight.start_lon != null
  ) {
    const geocoded = await geocodeFlight(flightId, dbPath, locale);
    if (geocoded) flight = { ...flight, location_name: geocoded };
  }

  // Lazy weather fetch for live-recorded flights
  if (
    flight &&
    flight.source !== 'blackbox' &&
    flight.weather_temp_c == null &&
    flight.start_lat != null &&
    flight.start_lon != null
  ) {
    await fetchFlightWeather(flightId, dbPath);
    flight = await getFlight(flightId, dbPath);
  }

  return {
    flight,
    track,
    trackCount: track.length,
    altRelative: storedAltRelative ?? isRelativeAltitudeProtocol(flight?.protocol),
    notes: flight?.notes ?? '',
    weatherTempC: flight?.weather_temp_c != null ? String(flight.weather_temp_c) : '',
    weatherWindMs: flight?.weather_wind_ms != null ? String(flight.weather_wind_ms) : '',
    weatherWindDir: flight?.weather_wind_deg != null ? String(flight.weather_wind_deg) : '',
    weatherDesc: flight?.weather_desc ?? '',
    hasGpsData,
  };
}

/** Save flight notes and return the updated flight. */
export async function saveNotes(
  flightId: number,
  notes: string,
  dbPath: string,
): Promise<Flight | null> {
  await updateFlightNotes(flightId, notes, dbPath);
  return getFlight(flightId, dbPath);
}

/** Save craft name and return the updated flight. */
export async function saveCraftName(
  flightId: number,
  craftName: string,
  dbPath: string,
): Promise<Flight | null> {
  await updateFlightCraftName(flightId, craftName.trim(), dbPath);
  return getFlight(flightId, dbPath);
}

/** Save the UAV platform type and return the updated flight. */
export async function savePlatformType(
  flightId: number,
  platformType: number,
  dbPath: string,
): Promise<Flight | null> {
  await updateFlightPlatformType(flightId, platformType, dbPath);
  return getFlight(flightId, dbPath);
}

/** Save pilot name + id and return the updated flight. */
export async function savePilot(
  flightId: number,
  pilotName: string,
  pilotId: string,
  dbPath: string,
): Promise<Flight | null> {
  await updateFlightPilot(flightId, pilotName.trim(), pilotId.trim(), dbPath);
  return getFlight(flightId, dbPath);
}

/** Parse and save weather fields, return the updated flight. */
export async function saveWeather(
  flightId: number,
  tempC: string,
  windMs: string,
  windDir: string,
  desc: string,
  dbPath: string,
): Promise<Flight | null> {
  const temp = tempC !== '' && !isNaN(Number(tempC)) ? Number(tempC) : null;
  const wind = windMs !== '' && !isNaN(Number(windMs)) ? Number(windMs) : null;
  const dir = windDir !== '' ? parseInt(windDir, 10) : null;
  const descVal = desc?.trim() || null;
  await updateFlightWeather(flightId, temp, wind, dir, descVal, dbPath);
  return getFlight(flightId, dbPath);
}

/** Delete a flight. Returns true if successful. */
export async function removeFlight(
  flightId: number,
  dbPath: string,
): Promise<boolean> {
  return deleteFlight(flightId, dbPath);
}

/** Load the track for a linked partner flight. */
export async function getPartnerTrack(
  flightId: number,
  dbPath: string,
  onLateHeights?: Parameters<typeof getFlightTrack>[2],
): Promise<TelemetryRecord[]> {
  return getFlightTrack(flightId, dbPath, onLateHeights);
}

/** Import a blackbox log; returns the raw backend result ('success' or 'duplicate' — the caller confirms). */
export async function importBlackbox(
  filePath: string,
  dbPath: string,
  logIndex: number | undefined,
  forceImport: boolean,
  locale: string,
) {
  return importBlackboxLog(filePath, dbPath, logIndex, forceImport, locale);
}

/** How many flight logs a Blackbox file holds. */
export async function countBlackboxLogs(filePath: string) {
  return blackboxLogCount(filePath);
}

/** Import an ArduPilot DataFlash .bin file. */
export async function importArdupilot(
  filePath: string,
  dbPath: string,
  forceImport: boolean,
  locale: string,
) {
  return importArdupilotLog(filePath, dbPath, forceImport, locale);
}

/** Import a PX4 ULog .ulg file. */
export async function importUlog(
  filePath: string,
  dbPath: string,
  forceImport: boolean,
  locale: string,
) {
  return importUlogLog(filePath, dbPath, forceImport, locale);
}

/** Parse a recorded raw serial log (.rawmsp / .tlog) into the logbook as LIVE flights (ADR-049). */
export async function importRaw(filePath: string, dbPath: string): Promise<RawImportResult> {
  return importRawLog(filePath, dbPath);
}

/** Export selected flights to a .kflight file. Returns the number exported. */
export async function exportSelectedFlights(
  flightIds: number[],
  outputPath: string,
  dbPath: string,
): Promise<number> {
  return exportFlights(flightIds, outputPath, dbPath);
}

/** Import flights from a .kflight file. Returns the import result. */
export async function importFromKflight(
  filePath: string,
  dbPath: string,
): Promise<KflightImportResult> {
  return importKflight(filePath, dbPath);
}

/** Export the raw blackbox binary file. Returns the original filename. */
export async function exportBlackbox(
  flightId: number,
  outputPath: string,
  dbPath: string,
): Promise<string> {
  return exportBlackboxFile(flightId, outputPath, dbPath);
}

export type { BlackboxFileInfo };

/** Original blackbox file info (filename + size) for a flight, or null if none (gates export/delete). */
export async function getBlackboxInfo(
  flightId: number,
  dbPath: string,
): Promise<BlackboxFileInfo | null> {
  return blackboxFileInfoStore(flightId, dbPath);
}

/** Delete the stored original blackbox file. Returns the original filename, or null if none. */
export async function deleteBlackbox(flightId: number, dbPath: string): Promise<string | null> {
  return deleteBlackboxFileStore(flightId, dbPath);
}

/** Compact (defragment) the flight-log database. Returns its size before and after, in bytes. */
export async function compactDb(dbPath: string): Promise<CompactStats> {
  return compactDatabaseStore(dbPath);
}

/** Export a flight track as KMZ/KML/GPX/CSV (format from file extension); `kml` for KML / KMZ only. */
export async function exportTrack(
  flightId: number,
  outputPath: string,
  dbPath: string,
  kml?: TrackKmlExtras,
): Promise<void> {
  return exportTrackFile(flightId, outputPath, dbPath, kml);
}

/** Link two flights together (live ↔ blackbox). */
export async function linkFlights(
  flightA: number,
  flightB: number,
  dbPath: string,
): Promise<void> {
  return linkFlightsStore(flightA, flightB, dbPath);
}

/** Remove the link between a flight and its partner. */
export async function unlinkFlight(
  flightId: number,
  dbPath: string,
): Promise<void> {
  return unlinkFlightStore(flightId, dbPath);
}
