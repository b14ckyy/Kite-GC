// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// ArduPilot: the whole list in one read (MAVFTP param.pck where the FC offers it); PARAM_SET stores by itself.

import type { FcSystemHelper } from './system';

export const ardupilotHelper: FcSystemHelper = {
  system: 'ardupilot',
  labelKey: 'fcConfig.system.ardupilot',
  load: 'full',
  hasSave: false,
  enforceRange: false,
  order: 'name',
  armedBannerKey: 'fcConfig.banner.armed',
  // SYS_STATUS: errors_comm = MAVLink packets dropped on the link, errors_count1/2 = internal error flags,
  // errors_count3 = dropped log messages, errors_count4 = internal error count (GCS_Common send_sys_status).
  status: {
    source: 'telemetry',
    system: ['cpuLoad', 'commErrors', 'internalErrors'],
    storage: ['logging', 'logDropped'],
  },
};
