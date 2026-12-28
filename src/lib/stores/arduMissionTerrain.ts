// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// AGL items of the ArduPilot / PX4 planner without terrain data (INAV: missionTerrain.ts). They cannot be
// resolved for the FC or a `.waypoints` file: the planner marks them and locks upload and export.

import { derived, get, readable, type Readable } from 'svelte/store';
import { autopilotSystem } from './autopilotSystem';
import { arduMission } from './missionArdupilot';
import { arduTakeoffAnchorCoarse, arduTakeoffFallback } from './arduTakeoffAnchor';
import { arduClimbOut } from './startPoint';
import { arduPosContext } from '$lib/helpers/arduTakeoffAnchor';
import { arduAglGaps } from '$lib/helpers/arduAglResolve';

const inputs = derived([arduMission, autopilotSystem, arduTakeoffAnchorCoarse, arduTakeoffFallback, arduClimbOut], (v) => v);

/** Item numbers (1-based), in mission order. Checked only while subscribed. */
export const arduAglTerrainGaps: Readable<number[]> = readable<number[]>([], (set) => {
  let run = 0;
  let timer: ReturnType<typeof setTimeout> | undefined;
  // A restarted readable still holds its last value: the first check sets it either way.
  let cur: number[] | null = null;
  const check = async () => {
    const my = ++run;
    const [wps, system, anchor, fallback, climbOut] = get(inputs);
    const next = await arduAglGaps(wps, arduPosContext(system, wps, anchor, fallback, climbOut));
    if (my !== run) return;
    if (cur && next.length === cur.length && next.every((n, k) => n === cur?.[k])) return;
    cur = next;
    set(next);
  };
  // Edits arrive in bursts (stepper clicks, undo, anchor moves): one lookup after they settle.
  const stop = inputs.subscribe(() => {
    run++;
    clearTimeout(timer);
    timer = setTimeout(() => void check(), 300);
  });
  return () => { stop(); clearTimeout(timer); run++; };
});
