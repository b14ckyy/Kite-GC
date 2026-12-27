// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// The planned start point's life cycle and the reference that stands in for it: one rule for every system
// (Dev-Docs active/MISSION_EDITOR_UNIFICATION.md D20). A live position is never written into the point.

import type { HomePosition } from '$lib/stores/home';
import { isValidGpsCoordinate } from './telemetry';
import { distanceM, type LatLon } from './arduTakeoffAnchor';

export interface StartSeed {
  /** No waypoint left: the point goes with the mission. */
  empty: boolean;
  /** Set while a load runs and after a replay load (the flight start stands in): nothing is seeded. */
  held: boolean;
  home: HomePosition;
  /** ArduPilot's first take-off with coordinates; it comes before the FC home. */
  takeoff?: LatLon | null;
  firstLocated: LatLon | null;
}

/** Kept once set; seeded when unset from the take-off, the FC home or the first located item, never in a replay. */
export function nextStartPoint(cur: LatLon | null, s: StartSeed): LatLon | null {
  if (s.empty) return null;
  if (cur || s.held || (s.home.set && s.home.source === 'replay')) return cur;
  if (s.takeoff) return s.takeoff;
  if (s.home.set) return { lat: s.home.lat, lon: s.home.lon };
  return s.firstLocated;
}

/** `vehicle`: a validated position while connected and before the FC reports home. */
export interface StartReference extends LatLon { kind: 'fc' | 'replay' | 'vehicle' | 'planned' }

export function resolveStartReference(home: HomePosition, vehicle: LatLon | null, planned: LatLon | null): StartReference | null {
  if (home.set) return { lat: home.lat, lon: home.lon, kind: home.source };
  if (vehicle) return { ...vehicle, kind: 'vehicle' };
  return planned ? { ...planned, kind: 'planned' } : null;
}

/** A 3D fix (2 on the unified fix scale) away from null island. */
export function validatedVehicle(t: { lat: number; lon: number; fixType: number; lastUpdate: number }): LatLon | null {
  return t.lastUpdate > 0 && t.fixType >= 2 && isValidGpsCoordinate(t.lat, t.lon) ? { lat: t.lat, lon: t.lon } : null;
}

/** Only a vehicle position has a dead band. */
export function startRefChanged(a: StartReference | null, b: StartReference | null, deadBandM: number): boolean {
  if (!a || !b) return a !== b;
  if (a.kind !== b.kind) return true;
  return a.kind === 'vehicle' ? distanceM(a, b) > deadBandM : a.lat !== b.lat || a.lon !== b.lon;
}

/** The "L": movable at the planned point, pinned at the vehicle; none at a home. */
export interface StartMarker extends LatLon { movable: boolean }

export function startMarkerOf(ref: StartReference | null, shown: boolean): StartMarker | null {
  if (!shown || !ref || (ref.kind !== 'planned' && ref.kind !== 'vehicle')) return null;
  return { lat: ref.lat, lon: ref.lon, movable: ref.kind === 'planned' };
}
