// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// The backend's `telemetry-level` (mavlink_proto/level_fallback.rs): which MAVLink links run at Low Bandwidth by
// themselves, and a toast for each automatic change (`notify`); a re-announce after a reload carries none.

import { get, writable } from 'svelte/store';
import { listen } from '@tauri-apps/api/event';
import { t } from 'svelte-i18n';
import { links } from '$lib/stores/vehicles';
import { pushLocalStatus } from '$lib/stores/statusText';

/** STATUSTEXT warning severity — passes the default "Warning" toast filter. */
const SEVERITY_WARNING = 4;

interface TelemetryLevelEvent {
  linkId: number;
  level: 'full' | 'standard' | 'low';
  automatic: boolean;
  notify: boolean;
}

/** Link ids whose effective level is the automatic Low Bandwidth. */
export const autoLowBandwidthLinks = writable<Set<number>>(new Set());

let started = false;

export function startTelemetryLevelNotice(): void {
  if (started) return;
  started = true;
  void listen<TelemetryLevelEvent>('telemetry-level', (e) => {
    const { linkId, automatic, level, notify } = e.payload;
    autoLowBandwidthLinks.update((set) => {
      const next = new Set(set);
      if (automatic) next.add(linkId);
      else next.delete(linkId);
      return next;
    });
    if (notify) pushLocalStatus(SEVERITY_WARNING, get(t)(level === 'low' ? 'settings.telemetryLevelToLow' : 'settings.telemetryLevelToStandard'));
  });
  links.subscribe((list) => {
    const open = new Set(list.map((l) => l.linkId));
    const cur = get(autoLowBandwidthLinks);
    if ([...cur].some((id) => !open.has(id))) autoLowBandwidthLinks.set(new Set([...cur].filter((id) => open.has(id))));
  });
}
