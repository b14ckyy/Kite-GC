// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// Home is only what the FC reports ('fc') or a replay's start ('replay'); the planned start point lives with
// the mission (stores/startPoint.ts).

import { writable, derived } from 'svelte/store';

/** FC home of every connected vehicle (multi-vehicle), keyed by vehicle id. `homePosition` below stays
 *  the ACTIVE vehicle's home; switching vehicles re-seeds it from here (connectionController). */
export interface VehicleHome { lat: number; lon: number; alt: number }
export const vehicleHomes = writable<ReadonlyMap<string, VehicleHome>>(new Map());

export function setVehicleHome(vehicleId: string, lat: number, lon: number, alt: number): void {
  vehicleHomes.update((m) => {
    const cur = m.get(vehicleId);
    // Same ~0.5 m / 1 m dedup as the active path — HOME_POSITION is re-broadcast with jitter.
    if (cur && Math.abs(cur.lat - lat) < 5e-6 && Math.abs(cur.lon - lon) < 5e-6 && Math.abs(cur.alt - alt) < 1) return m;
    const next = new Map(m);
    next.set(vehicleId, { lat, lon, alt });
    return next;
  });
}

export function clearVehicleHomes(): void {
  vehicleHomes.set(new Map());
}

export type HomeSource = 'fc' | 'replay';

export interface HomePosition {
  lat: number;
  lon: number;
  alt: number;
  set: boolean;
  source: HomeSource;
}

const NO_HOME: HomePosition = { lat: 0, lon: 0, alt: 0, set: false, source: 'fc' };

export const homePosition = writable<HomePosition>({ ...NO_HOME });

export function clearHome(): void {
  homePosition.set({ ...NO_HOME });
}

/** FC home → the green "H" is the reference; no "L". */
export const homeLocked = derived(homePosition, ($h) => $h.set && $h.source === 'fc');

/** The green "H": the FC home or a replay's start. */
export const homeMarkerShown = derived(homePosition, ($h) => $h.set);
