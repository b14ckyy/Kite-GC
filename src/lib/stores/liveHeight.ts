// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// The active vehicle's live height above sea level, as the 3D marker and the trail draw it.

import { get, writable } from 'svelte/store';
import { invoke } from '@tauri-apps/api/core';
import { telemetry, altReference, groundAnchor, type TelemetryData } from '$lib/stores/telemetry';
import { activeVehicleId } from '$lib/stores/vehicles';
import { ARMED_BIT } from '$lib/helpers/arming';
import { isValidGpsCoordinate } from '$lib/helpers/telemetry';
import { haversineDistance } from '$lib/utils/geo';
import { LiveHeight } from '$lib/helpers/liveHeight';

/** Disarmed and slower than this (m/s) is standing on the ground. */
const STANDING_MAX_SPEED = 2;
/** The terrain height under a standing aircraft is asked again once it was carried this far (m). */
const GROUND_REQUERY_M = 10;
/** A standing aircraft's estimate jumping this far (m) between two frames is its reference being reset
 *  (ArduPilot sets home at arming), not movement. */
const DATUM_STEP_M = 0.5;
/** That reset can also arrive just after the armed flag: one such jump is still taken within this long (ms). */
const ARM_SETTLE_MS = 1000;

const filter = new LiveHeight();
let ground: { lat: number; lon: number; m: number | null } | null = null;
let groundBusy = false;

/** Terrain height at the position: undefined while it is being fetched, null without terrain data. */
function groundUnder(lat: number, lon: number): number | null | undefined {
  if (ground && haversineDistance(ground.lat, ground.lon, lat, lon) < GROUND_REQUERY_M) return ground.m;
  if (!groundBusy) {
    groundBusy = true;
    invoke<number | null>('terrain_elevation', { lat, lon })
      .then((m) => { ground = { lat, lon, m }; })
      .catch((e) => {
        console.warn('[liveHeight] terrain lookup failed', e);
        ground = { lat, lon, m: null };
      })
      .finally(() => { groundBusy = false; });
  }
  return undefined;
}

// A link lost in the air keeps the ground correction for the reconnect (`inherited` until the aircraft is
// seen disarmed or the recorder reports another flight); a disarmed aircraft's does not pass to whatever
// connects next, and neither vehicle of a switch inherits the other's.
let owner: string | null = null;
let armedLast = false;
let inherited = false;
// The estimate of the frame before, while the aircraft stood disarmed or has only just armed.
let standingEst: number | null = null;
let settleUntilMs = 0;
let wasStanding = false;

export interface LiveHeightDebug {
  level: number | null;
  shift: number;
  samples: number;
  groundM: number | null;
  inherited: boolean;
}
/** The filter's state for the Debug Monitor. */
export const liveHeightDebug = writable<LiveHeightDebug>({ level: null, shift: 0, samples: 0, groundM: null, inherited: false });
function publish(): void {
  liveHeightDebug.set({ ...filter.state, groundM: ground?.m ?? null, inherited });
}

function forget(why: string): void {
  if (filter.state.level != null) console.log(`[liveHeight] state dropped (${why})`);
  filter.reset();
  ground = null;
  inherited = false;
  standingEst = null;
  settleUntilMs = 0;
  wasStanding = false;
  publish();
}
activeVehicleId.subscribe((id) => {
  if (id === owner) return;
  const switched = id !== null && owner !== null;
  if (switched) forget('vehicle switch');
  else if (!armedLast) forget('link of a disarmed aircraft');
  else if (id !== null) inherited = true;
  if (switched) armedLast = false;
  owner = id;
});

/** The recorder began a new flight: a correction kept from a link lost in the air is not its. */
export function liveHeightNewFlight(): void {
  if (inherited) forget('new flight');
  // It can report before the reconnecting vehicle is announced: nothing is kept for that connect either.
  else if (owner === null && armedLast) armedLast = false;
}

telemetry.subscribe((t) => {
  const armed = (t.armingFlags & ARMED_BIT) !== 0;
  const now = performance.now();
  if (t.statusSeen) {
    if (!armed && inherited) forget('reconnected to a disarmed aircraft');
    if (armed && !armedLast) {
      settleUntilMs = standingEst != null ? now + ARM_SETTLE_MS : 0;
      const s = filter.state;
      console.log(`[liveHeight] armed: level ${s.level?.toFixed(1) ?? 'none'} m, ground correction ${s.shift.toFixed(1)} m`);
    }
    armedLast = armed;
  }
  // Without an altitude frame `altitude` is the 0 default: nothing to take a shape from.
  const usable = get(altReference).msl && t.altitudeSeen === true;
  const fix = t.fixType >= 2 && isValidGpsCoordinate(t.lat, t.lon);
  const slow = fix && t.groundSpeed <= STANDING_MAX_SPEED;
  const standing = usable && t.statusSeen && !armed && slow;
  if (wasStanding && !standing) filter.leaveGround();
  wasStanding = standing;
  if (!usable) { standingEst = null; return; }
  const settling = armed && slow && now < settleUntilMs;
  if ((standing || settling) && standingEst != null && Math.abs(t.altitude - standingEst) > DATUM_STEP_M) {
    filter.rebase(t.altitude - standingEst);
    settleUntilMs = 0;
  }
  standingEst = standing || (armed && slow && now < settleUntilMs) ? t.altitude : null;
  // 0 is also what a link reports before it has delivered a GPS height.
  const gps = fix && Number.isFinite(t.altMsl) && t.altMsl !== 0 ? t.altMsl : null;
  filter.sample(now, gps, t.altitude);
  if (standing) {
    const g = groundUnder(t.lat, t.lon);
    if (g !== undefined) filter.standOn(now, g, t.altitude);
  }
  publish();
});

/** Sea-level height of a live sample of the active vehicle: the altitude estimate on the GPS level, on the
 *  terrain after a start from the ground; a relative-only link stands on the ground captured at arming.
 *  Null where neither is known. Not for a replayed sample. */
export function liveTrueMsl(t: TelemetryData): number | null {
  if (!get(altReference).msl) {
    const anchor = get(groundAnchor);
    return anchor == null ? null : anchor + t.altMsl;
  }
  return (t.altitudeSeen ? filter.height(t.altitude) : null) ?? liveTrueMslOfGps(t.altMsl);
}

/** What the active vehicle's heights were moved by to stand on the terrain, 0 when they were not: a height
 *  the FC counts from its own home needs the same move to stay beside the aircraft. */
export function liveGroundShift(): number {
  return get(altReference).msl ? filter.shift : 0;
}

/** The same for a height without an estimate: a track point restored from the recording carries only that. */
export function liveTrueMslOfGps(altMsl: number): number {
  if (get(altReference).msl) return altMsl + filter.shift;
  const anchor = get(groundAnchor);
  return anchor == null ? altMsl : anchor + altMsl;
}
