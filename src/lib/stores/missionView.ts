// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// Mission visibility on the maps. Plain writables with no dependency, read by widgets and controllers.

import { writable } from 'svelte/store';

/** Whether the app is in blackbox-replay mode (mirrors +page `showPlayer`).
 *  In replay the mission visibility follows `showMission`; outside replay
 *  (planning / live) a loaded mission is always shown. */
export const replayActive = writable<boolean>(false);

/** Replay-only toggle for showing the loaded mission on the maps (2D + 3D).
 *  Only consulted while `replayActive`; default on. */
export const showMission = writable<boolean>(true);
