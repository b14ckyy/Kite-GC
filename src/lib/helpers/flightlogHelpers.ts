// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

import type {
  FlightSummary,
  FlightTree,
  FlightTreeTopLevel,
  FlightTreeSecondLevel,
  LogbookSortMode,
  LogbookSortDimension,
} from '$lib/stores/flightlogTypes';

// ── Flight-local time (ADR-048) ── `start_time` is UTC; shift the epoch by `utc_offset_min` and read the UTC
// components → the flight-local wall clock, independent of the browser's timezone. Unknown offset → UTC, marked.

const pad2 = (n: number) => String(n).padStart(2, '0');

/** The flight-local `Date` (read its `getUTC*` parts), or null if the timestamp is unparseable. */
export function flightLocalDate(isoUtc: string, offsetMin: number | null | undefined): Date | null {
  const baseMs = new Date(isoUtc).getTime();
  if (!Number.isFinite(baseMs)) return null;
  return new Date(baseMs + (offsetMin ?? 0) * 60_000);
}

/** Timezone label, e.g. `UTC+02:00`, or `UTC` when the offset is unknown. */
export function flightTzLabel(offsetMin: number | null | undefined): string {
  if (offsetMin == null) return 'UTC';
  const sign = offsetMin < 0 ? '-' : '+';
  const a = Math.abs(offsetMin);
  return `UTC${sign}${pad2(Math.floor(a / 60))}:${pad2(a % 60)}`;
}

/** `YYYY-MM-DD HH:MM` in flight-local time (no timezone label — pair with {@link flightTzLabel}). */
export function formatFlightDateTime(isoUtc: string, offsetMin: number | null | undefined): string {
  const d = flightLocalDate(isoUtc, offsetMin);
  if (!d) return '-';
  return `${d.getUTCFullYear()}-${pad2(d.getUTCMonth() + 1)}-${pad2(d.getUTCDate())} ${pad2(d.getUTCHours())}:${pad2(d.getUTCMinutes())}`;
}

/** `HH:MM:SS` in flight-local time (for the replay clock readout). */
export function formatFlightClock(isoUtc: string, offsetMin: number | null | undefined): string | null {
  const d = flightLocalDate(isoUtc, offsetMin);
  if (!d) return null;
  return `${pad2(d.getUTCHours())}:${pad2(d.getUTCMinutes())}:${pad2(d.getUTCSeconds())}`;
}

/** Date-only grouping key (`YYYY-MM-DD`) in flight-local time, so a late-evening flight groups under
 *  its local date rather than the UTC one. */
function dateKey(ts: string, offsetMin?: number | null): string {
  const d = flightLocalDate(ts, offsetMin);
  if (!d) return ts.slice(0, 10);
  return `${d.getUTCFullYear()}-${pad2(d.getUTCMonth() + 1)}-${pad2(d.getUTCDate())}`;
}

function getModeDimensions(
  mode: LogbookSortMode,
): [LogbookSortDimension, LogbookSortDimension, LogbookSortDimension] {
  if (mode === 'aircraft-location-date') return ['aircraft', 'location', 'date'];
  if (mode === 'location-date-aircraft') return ['location', 'date', 'aircraft'];
  if (mode === 'date-location-aircraft') return ['date', 'location', 'aircraft'];
  return ['aircraft', 'date', 'location'];
}

interface FlightTreeLabels {
  vehicleNames: Map<number, string>;
  unknownAircraft: string;
  unknownLocation: string;
}

interface DimensionValue {
  key: string;
  label: string;
}

const UNKNOWN_KEY = '';

/** Aircraft is the vehicle a flight is linked to, never its recorded craft name: an ArduPilot / PX4 log
 *  carries a file name there, and two aircraft can share one. Unlinked flights form one group. */
function getDimensionValue(f: FlightSummary, dim: LogbookSortDimension, labels: FlightTreeLabels): DimensionValue {
  if (dim === 'aircraft') {
    const name = f.vehicle_id != null ? labels.vehicleNames.get(f.vehicle_id) : undefined;
    return name !== undefined
      ? { key: `v:${f.vehicle_id}`, label: name }
      : { key: UNKNOWN_KEY, label: labels.unknownAircraft };
  }
  if (dim === 'location') {
    const place = (f.location_name ?? '').trim();
    return place ? { key: place, label: place } : { key: UNKNOWN_KEY, label: labels.unknownLocation };
  }
  const day = dateKey(f.start_time, f.utc_offset_min);
  return { key: day, label: day };
}

function compareDimensionValues(a: DimensionValue, b: DimensionValue, dim: LogbookSortDimension): number {
  if (dim === 'date') return b.key.localeCompare(a.key);
  if (dim === 'aircraft' && (a.key === UNKNOWN_KEY) !== (b.key === UNKNOWN_KEY)) return a.key === UNKNOWN_KEY ? 1 : -1;
  return a.label.localeCompare(b.label, undefined, { sensitivity: 'base' }) || a.key.localeCompare(b.key);
}

function compareByThirdThenTime(
  a: FlightSummary,
  b: FlightSummary,
  third: LogbookSortDimension,
  labels: FlightTreeLabels,
): number {
  const thirdCmp = compareDimensionValues(
    getDimensionValue(a, third, labels),
    getDimensionValue(b, third, labels),
    third,
  );
  if (thirdCmp !== 0) return thirdCmp;
  return new Date(b.start_time).getTime() - new Date(a.start_time).getTime();
}

/** Of a linked live + log pair only the earlier record, when both are in `flights`: the pair is one
 *  flight wherever flights are listed or counted. */
export function withoutPairPartners(flights: FlightSummary[]): FlightSummary[] {
  const ids = new Set(flights.map((f) => f.id));
  return flights.filter((f) => !(f.linked_flight_id && f.linked_flight_id < f.id && ids.has(f.linked_flight_id)));
}

/** The listed record (`withoutPairPartners`) of the flight in `flights` that started at `value`, an ISO
 *  time of either record of a pair: the totals take a pair's log record, the lists show its earlier one. */
export function listedFlightAt(flights: FlightSummary[], value: string | null): number | null {
  const at = value ? Date.parse(value) : NaN;
  if (Number.isNaN(at)) return null;
  const hit = flights.find((f) => Math.abs(Date.parse(f.start_time ?? '') - at) < 1000);
  if (!hit) return null;
  return withoutPairPartners(flights).some((f) => f.id === hit.id) ? hit.id : hit.linked_flight_id;
}

const LOG_PROTOCOLS = ['BLACKBOX', 'DATAFLASH', 'ULOG'];

/** Whether `flight`, not `partner`, is the record of their linked pair the lifetime totals count
 *  (`once_per_pair` in db.rs): the log, and of two of a kind the earlier one. */
export function countsForPair(flight: { id: number; protocol: string }, partner: { id: number; protocol: string }): boolean {
  const [log, partnerLog] = [flight, partner].map((f) => LOG_PROTOCOLS.includes(f.protocol));
  return log !== partnerLog ? log : flight.id < partner.id;
}

export function buildFlightTree(flights: FlightSummary[], mode: LogbookSortMode, labels: FlightTreeLabels): FlightTree {
  const dimensions = getModeDimensions(mode);
  const [topDim, secondDim, thirdDim] = dimensions;
  const topMap = new Map<string, { value: DimensionValue; second: Map<string, { value: DimensionValue; flights: FlightSummary[] }> }>();

  // Hide linked partner flights: the later-created flight (higher id) is the secondary one.
  const visibleFlights = flights.filter(
    (f) => !(f.linked_flight_id && f.linked_flight_id < f.id),
  );

  for (const flight of visibleFlights) {
    const top = getDimensionValue(flight, topDim, labels);
    const second = getDimensionValue(flight, secondDim, labels);
    let topEntry = topMap.get(top.key);
    if (!topEntry) {
      topEntry = { value: top, second: new Map() };
      topMap.set(top.key, topEntry);
    }
    const secondEntry = topEntry.second.get(second.key);
    if (secondEntry) {
      secondEntry.flights.push(flight);
    } else {
      topEntry.second.set(second.key, { value: second, flights: [flight] });
    }
  }

  const groups: FlightTreeTopLevel[] = [...topMap.values()]
    .sort((a, b) => compareDimensionValues(a.value, b.value, topDim))
    .map((topEntry) => {
      const children: FlightTreeSecondLevel[] = [...topEntry.second.values()]
        .sort((a, b) => compareDimensionValues(a.value, b.value, secondDim))
        .map((secondEntry) => {
          const flights = [...secondEntry.flights].sort((a, b) => compareByThirdThenTime(a, b, thirdDim, labels));
          return {
            key: secondEntry.value.key,
            label: secondEntry.value.label,
            flights,
            sum_duration_sec: flights.reduce((s, f) => s + (f.duration_sec ?? 0), 0),
            sum_distance_m: flights.reduce((s, f) => s + (f.total_distance_m ?? 0), 0),
          };
        });

      return {
        key: topEntry.value.key,
        label: topEntry.value.label,
        children,
        flight_count: children.reduce((sum, child) => sum + child.flights.length, 0),
        sum_duration_sec: children.reduce((sum, child) => sum + child.sum_duration_sec, 0),
        sum_distance_m: children.reduce((sum, child) => sum + child.sum_distance_m, 0),
      };
    });

  return { dimensions, groups };
}

/** The reason of a failed log of a multi-log Blackbox file without the backend's own `Log N: ` prefix
 *  (1-based, `blackbox.rs`) — the caller puts the number in front once, through the locale. Errors
 *  without the prefix (legacy decoder, storage) come back unchanged. */
export function stripLogNumber(error: string, logNumber: number): string {
  const own = `Log ${logNumber}: `;
  return error.startsWith(own) ? error.slice(own.length) : error;
}

/** Firmware line of a flight; a Blackbox header's version already starts with the variant. */
export function flightFirmware(variant: string | null | undefined, version: string | null | undefined): string {
  const va = (variant ?? '').trim();
  const ve = (version ?? '').trim();
  if (!va || ve.toLowerCase().startsWith(va.toLowerCase())) return ve || va;
  return `${va} ${ve}`.trim();
}

export function formatDurationSec(durationSec: number | null): string {
  if (durationSec == null || durationSec <= 0) return '0m';
  const h = Math.floor(durationSec / 3600);
  const m = Math.floor((durationSec % 3600) / 60);
  const s = durationSec % 60;

  if (h > 0) return `${h}h ${m}m ${s}s`;
  if (m > 0) return `${m}m ${s}s`;
  return `${s}s`;
}
