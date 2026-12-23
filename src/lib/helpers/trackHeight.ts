// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

import type { TelemetryRecord } from '$lib/stores/flightlog';

/** `height_msl` at `ts`, linear between the neighbouring records of `track` (sorted by `timestamp_ms`, same
 *  clock as `ts`); the end record's outside the track, undefined where neither neighbour has one. */
export function heightMslAt(track: TelemetryRecord[], ts: number): number | undefined {
  let lo = 0;
  let hi = track.length;
  while (lo < hi) {
    const mid = (lo + hi) >> 1;
    if (track[mid].timestamp_ms <= ts) lo = mid + 1;
    else hi = mid;
  }
  const a = track[lo - 1];
  const b = track[lo];
  const ha = a?.height_msl;
  const hb = b?.height_msl;
  if (ha == null || hb == null) return ha ?? hb;
  const span = b.timestamp_ms - a.timestamp_ms;
  return span > 0 ? ha + ((hb - ha) * (ts - a.timestamp_ms)) / span : ha;
}
