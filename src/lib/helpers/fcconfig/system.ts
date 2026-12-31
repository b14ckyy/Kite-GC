// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// What differs between INAV, ArduPilot and PX4 in the FC Config panel; the UI is one. Dev-Docs active/FC_CONFIG.md.

import { linkHasMsp, linkIsArduPilot, type ConnectionInfo } from '$lib/stores/connection';
import { inavHelper } from './inav';
import { ardupilotHelper } from './ardupilot';
import { px4Helper } from './px4';

export type FcSystem = 'inav' | 'ardupilot' | 'px4';

export type StatusSystemField = 'cpuLoad' | 'cycleTime' | 'i2cErrors' | 'commErrors' | 'internalErrors';
export type StatusStorageField = 'logging' | 'logDevice' | 'flash' | 'sd' | 'logDropped';

export interface FcStatusSpec {
  /** `msp`: the tab polls the FC, through the MSP tunnel too; `telemetry`: the MAVLink stream carries everything. */
  source: 'msp' | 'telemetry';
  /** Rows of the System and Storage cards this firmware reports. */
  system: StatusSystemField[];
  storage: StatusStorageField[];
}

export interface FcSystemHelper {
  system: FcSystem;
  /** i18n key of the system name. */
  labelKey: string;
  /** `full`: one `fc_params_read`. `lazy`: the list from the metadata, values for the rows on screen;
   *  block by block without metadata. */
  load: 'full' | 'lazy';
  /** Writes land in RAM and need an explicit save (EEPROM); else the FC stores every write itself. */
  hasSave: boolean;
  /** Order of a full read's list: by name, or as the FC sends it. */
  order: 'name' | 'fc';
  /** min / max are hard limits the FC enforces; else advisory (the editor only keeps the data type's limits). */
  enforceRange: boolean;
  armedBannerKey: string;
  status: FcStatusSpec;
}

const HELPERS: Record<FcSystem, FcSystemHelper> = {
  inav: inavHelper,
  ardupilot: ardupilotHelper,
  px4: px4Helper,
};

export function helperFor(system: FcSystem): FcSystemHelper {
  return HELPERS[system];
}

function familyOf(variant: string): FcSystem | null {
  if (variant.toLowerCase() === 'px4') return 'px4';
  return variant.startsWith('Ardu') ? 'ardupilot' : null;
}

/** Mirrors the backend's `fc_params::resolve`: MSP (direct or tunnelled) to the link's primary → INAV; on MAVLink
 *  `PX4` or an `Ardu…` variant. The backend picks the system by the link's variant: a fleet secondary of another
 *  family gets no parameter path. `rcPlatform` is null on a tunnel link. */
export function systemOf(c: ConnectionInfo, vehicle: { fcVariant: string; primary: boolean } | null): FcSystem | null {
  if (linkHasMsp(c) && (vehicle?.primary ?? true)) return 'inav';
  if (!linkIsArduPilot(c)) return null;
  const link = familyOf(c.fcInfo?.fc_variant ?? '');
  const own = vehicle?.fcVariant ? familyOf(vehicle.fcVariant) : link;
  if (vehicle && !vehicle.primary && own !== link) return null;
  return own;
}
