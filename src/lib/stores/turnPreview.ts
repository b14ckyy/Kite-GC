// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// Turn settings of the connected fixed wing for the mission turn preview (2D and 3D); controllers/turnPreview.ts reads them.

import { derived, writable, type Readable } from 'svelte/store';
import { connection, linkHasMsp, linkIsArduPilot } from './connection';
import { autopilotSystem, type AutopilotSystem } from './autopilotSystem';
import { arduVehicleClass } from './missionArdupilot';
import { settings } from './settings';
import { PLATFORM_AIRPLANE } from '$lib/helpers/uavIcons';
import { turnSettingsSystem, type TurnCorner, type TurnSettings } from '$lib/helpers/turnPreviewModels';

/** As read from the FC; null before the read, after a failed one and without a connection. */
export const turnSettings = writable<TurnSettings | null>(null);

/** The connected vehicle's system while the preview applies to it: a fixed wing, and the planner shows its system. */
export const turnPreviewSystem: Readable<AutopilotSystem | null> = derived(
  [connection, autopilotSystem, arduVehicleClass],
  ([c, sys, cls]) => {
    if (c.status !== 'connected' || !c.fcInfo) return null;
    if (linkHasMsp(c)) return sys === 'inav' && c.fcInfo.platform_type === PLATFORM_AIRPLANE ? 'inav' : null;
    if (!linkIsArduPilot(c) || cls !== 'plane') return null;
    const v = c.fcInfo.fc_variant.toLowerCase();
    const fc: AutopilotSystem | null = v === 'px4' ? 'px4' : v.startsWith('ardu') ? 'ardupilot' : null;
    return fc === sys ? fc : null;
  },
);

// A primitive: `settings` emits on every map pan.
export const turnPreviewEnabled = derived(settings, (s) => s.turnPreview);

/** Dev builds only (`import.meta.env.DEV`): the corners the 2D mission layer drew last, for the Debug Monitor. */
export const turnPreviewDebug = writable<TurnCorner[]>([]);

/** What the mission layers draw with. */
export const activeTurnSettings: Readable<TurnSettings | null> = derived(
  [turnSettings, turnPreviewSystem, turnPreviewEnabled],
  ([s, sys, on]) => (on && s && sys === turnSettingsSystem(s) ? s : null),
);
