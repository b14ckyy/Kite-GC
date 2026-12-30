// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// The own vehicle's marker on the maps (live, kept after an armed disconnect, or a replay), reported by the 2D
// map. The camera modes that lock onto the vehicle exist only while it is drawn.

import { writable } from 'svelte/store';

const shown = writable(false);
let position: { lat: number; lon: number } | null = null;

/** True while the vehicle marker is on the map. */
export const vehicleOnMap = { subscribe: shown.subscribe };

/** Its latest position, null while none is drawn. Called at telemetry rate: only a change of presence notifies. */
export function reportVehicleOnMap(lat: number | null, lon: number | null): void {
  position = lat == null || lon == null ? null : { lat, lon };
  shown.set(position !== null);
}

export function vehicleMapPosition(): { lat: number; lon: number } | null {
  return position;
}
