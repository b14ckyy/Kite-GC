// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// PX4: the whole list in one PARAM_REQUEST_LIST; PARAM_SET stores by itself (with flash params after disarm).

import type { FcSystemHelper } from './system';

export const px4Helper: FcSystemHelper = {
  system: 'px4',
  labelKey: 'fcConfig.system.px4',
  load: 'full',
  hasSave: false,
  enforceRange: false,
  order: 'name',
  armedBannerKey: 'fcConfig.banner.armed',
  // SYS_STATUS carries the CPU load only; its error counters stay 0.
  status: { source: 'telemetry', system: ['cpuLoad'], storage: ['logging'] },
};
