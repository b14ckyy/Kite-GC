// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2027 Marc Hoffmann (b14ckyy)

// Augmented HUD over the full-size video: switches and the camera alignment, one profile per FC hardware id
// (Dev-Docs active/VIDEO_AUGMENTED.md). Own localStorage key; align mode is transient.

import { derived, get, writable } from 'svelte/store';
import { activeFcUid } from './vehicles';

export interface AugmentProfile {
  /** Horizontal field of view of the camera (deg). */
  fov: number;
  /** Mount offsets (deg). + = camera up. */
  pitch: number;
  /** + = camera right. */
  yaw: number;
  /** + = right side down. */
  roll: number;
}

export interface AugmentSettings {
  enabled: boolean;
  fpvHud: boolean;
  waypoints: boolean;
  /** Keyed by FC hardware id; `fallback` is used while no id is known. */
  profiles: Record<string, AugmentProfile>;
  fallback: AugmentProfile;
}

export const AUGMENT_FOV_MIN = 30;
export const AUGMENT_FOV_MAX = 150;
export const AUGMENT_OFFSET_MAX = 30;

const DEFAULT_PROFILE: AugmentProfile = { fov: 90, pitch: 0, yaw: 0, roll: 0 };

const DEFAULTS: AugmentSettings = {
  enabled: false,
  fpvHud: true,
  waypoints: true,
  profiles: {},
  fallback: { ...DEFAULT_PROFILE },
};

const STORAGE_KEY = 'kite-gc-video-augment';

const clamp = (v: unknown, lo: number, hi: number, dflt: number) =>
  typeof v === 'number' && Number.isFinite(v) ? Math.min(hi, Math.max(lo, v)) : dflt;

function normalizeProfile(p: Partial<AugmentProfile> | undefined): AugmentProfile {
  const o = AUGMENT_OFFSET_MAX;
  return {
    fov: clamp(p?.fov, AUGMENT_FOV_MIN, AUGMENT_FOV_MAX, DEFAULT_PROFILE.fov),
    pitch: clamp(p?.pitch, -o, o, 0),
    yaw: clamp(p?.yaw, -o, o, 0),
    roll: clamp(p?.roll, -o, o, 0),
  };
}

function load(): AugmentSettings {
  try {
    const raw = typeof localStorage !== 'undefined' ? localStorage.getItem(STORAGE_KEY) : null;
    if (raw) {
      const p = JSON.parse(raw) as Partial<AugmentSettings>;
      const profiles: Record<string, AugmentProfile> = {};
      if (p.profiles && typeof p.profiles === 'object') {
        for (const [uid, prof] of Object.entries(p.profiles)) profiles[uid] = normalizeProfile(prof);
      }
      return {
        enabled: p.enabled === true,
        fpvHud: p.fpvHud !== false,
        waypoints: p.waypoints !== false,
        profiles,
        fallback: normalizeProfile(p.fallback),
      };
    }
  } catch {
    /* defaults */
  }
  return { ...DEFAULTS, fallback: { ...DEFAULT_PROFILE } };
}

function createStore() {
  const { subscribe, update } = writable<AugmentSettings>(load());
  return {
    subscribe,
    patch(partial: Partial<AugmentSettings>) {
      update((current) => {
        const next = { ...current, ...partial };
        try { localStorage.setItem(STORAGE_KEY, JSON.stringify(next)); } catch { /* ignore */ }
        return next;
      });
    },
  };
}

export const videoAugment = createStore();

/** Align mode: map imagery on the outer thirds of the overlay. Never persisted, off with the feature. */
export const augmentAlign = writable(false);

/** The profile of the active FC; an id without a stored profile starts from the defaults. */
export const augmentProfile = derived([videoAugment, activeFcUid], ([$s, $uid]) =>
  $uid ? ($s.profiles[$uid] ?? DEFAULT_PROFILE) : $s.fallback
);

export function setAugmentEnabled(on: boolean): void {
  videoAugment.patch({ enabled: on });
  if (!on) augmentAlign.set(false);
}

/** Writes into the profile of the FC that is active now. */
export function setAugmentProfile(partial: Partial<AugmentProfile>): void {
  const uid = get(activeFcUid);
  const s = get(videoAugment);
  const next = normalizeProfile({ ...(uid ? (s.profiles[uid] ?? DEFAULT_PROFILE) : s.fallback), ...partial });
  if (uid) videoAugment.patch({ profiles: { ...s.profiles, [uid]: next } });
  else videoAugment.patch({ fallback: next });
}
