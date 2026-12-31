// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// INAV over MSP: one request per setting, so a full read is slow on a radio link; SET_SETTING writes RAM only.

import type { FcSystemHelper } from './system';

export const inavHelper: FcSystemHelper = {
  system: 'inav',
  labelKey: 'fcConfig.system.inav',
  load: 'lazy',
  hasSave: true,
  enforceRange: true,
  order: 'fc',
  armedBannerKey: 'fcConfig.banner.armedInav',
  status: {
    source: 'msp',
    system: ['cpuLoad', 'cycleTime', 'i2cErrors'],
    storage: ['logging', 'logDevice', 'flash', 'sd'],
  },
};
