// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// PX4's MIS_TKO_LAND_REQ arming check over a mission. A take-off counts anywhere, a landing anywhere but the
// first item; RTL or a loiter at the end is no landing.

import type { ArduWaypoint } from '$lib/helpers/arduMissionTypes';
import { CMD } from '$lib/helpers/arduCommandCatalog';

export type Px4RequirementGap = 'takeoff' | 'landing' | 'both' | 'pair';

/** What the mission lacks for `req`; null when met, unknown or empty. 5 is judged as on the ground (as 4). */
export function px4RequirementUnmet(req: number | null, wps: readonly ArduWaypoint[]): Px4RequirementGap | null {
  if (req == null || wps.length === 0) return null;
  const takeoff = wps.some((w) => w.command === CMD.NAV_TAKEOFF || w.command === CMD.NAV_VTOL_TAKEOFF);
  const landing = wps.some((w, i) => i > 0 && (w.command === CMD.NAV_LAND || w.command === CMD.NAV_VTOL_LAND));
  switch (req) {
    case 1: return takeoff ? null : 'takeoff';
    case 2: return landing ? null : 'landing';
    case 3: return takeoff && landing ? null : takeoff ? 'landing' : landing ? 'takeoff' : 'both';
    case 4:
    case 5: return takeoff === landing ? null : 'pair';
    default: return null;
  }
}
