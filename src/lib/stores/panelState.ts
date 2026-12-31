// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// Per-panel UI view state (open tab, compact vs advanced) in a module-level store, so it survives panel
// switches (inactive panels unmount) and, via localStorage, restarts.

import { writable } from 'svelte/store';

const SETTINGS_TABS = ['interface', 'map', 'data'] as const;
export type SettingsTab = (typeof SETTINGS_TABS)[number];
const FC_CONFIG_TABS = ['status', 'parameters'] as const;
export type FcConfigTab = (typeof FC_CONFIG_TABS)[number];

export interface PanelState {
  /** Radar panel: compact (info) vs advanced (full) view. */
  radarCompact: boolean;
  /** Settings panel: which tab was last open. */
  settingsTab: SettingsTab;
  /** FC Config panel: which tab was last open. */
  fcConfigTab: FcConfigTab;
}

const DEFAULTS: PanelState = {
  radarCompact: false,
  settingsTab: 'interface',
  fcConfigTab: 'status',
};

const STORAGE_KEY = 'kite-gc-panelstate';

function load(): PanelState {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (raw) {
      const merged = { ...DEFAULTS, ...(JSON.parse(raw) as Partial<PanelState>) };
      // A tab that no longer exists (or a hand-edited value) falls back to the first one.
      if (!SETTINGS_TABS.includes(merged.settingsTab)) merged.settingsTab = DEFAULTS.settingsTab;
      if (!FC_CONFIG_TABS.includes(merged.fcConfigTab)) merged.fcConfigTab = DEFAULTS.fcConfigTab;
      return merged;
    }
  } catch {
    // ignore parse errors → defaults
  }
  return { ...DEFAULTS };
}

function createPanelState() {
  const { subscribe, update } = writable<PanelState>(load());
  return {
    subscribe,
    /** Patch one or more fields and persist. */
    patch(partial: Partial<PanelState>) {
      update((current) => {
        const next = { ...current, ...partial };
        try { localStorage.setItem(STORAGE_KEY, JSON.stringify(next)); } catch { /* ignore */ }
        return next;
      });
    },
  };
}

export const panelState = createPanelState();
