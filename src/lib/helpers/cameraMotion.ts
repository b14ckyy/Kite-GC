// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

import { get } from 'svelte/store';
import { isMobile } from '$lib/platform';
import { lowPowerActive } from '$lib/stores/lowPower';

/** Map camera changes animate, except on mobile, in power saving and with reduced motion: there they cut. */
export function cameraMotionAllowed(): boolean {
  if (isMobile || get(lowPowerActive)) return false;
  return !(typeof window !== 'undefined' && window.matchMedia?.('(prefers-reduced-motion: reduce)').matches);
}
