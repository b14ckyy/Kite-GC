// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// A vehicle's `extra_json`: a free JSON object. Read defensively; a write keeps every key it does not own.
// A key never changes its shape in a later version (older builds rewrite it): new data gets a new key.

export const CUSTOM_SENSOR_MAX_LEN = 24;

type ExtraObject = Record<string, unknown>;

/** The stored object, or null for no value, invalid JSON or anything but an object. */
function parseExtra(json: string | null | undefined): ExtraObject | null {
  if (!json) return null;
  try {
    const v: unknown = JSON.parse(json);
    return v != null && typeof v === 'object' && !Array.isArray(v) ? (v as ExtraObject) : null;
  } catch {
    return null;
  }
}

/** Trimmed, inner whitespace collapsed, at most `CUSTOM_SENSOR_MAX_LEN` characters ('' = not a name). */
export function normalizeSensorName(name: string): string {
  const collapsed = name.trim().replace(/\s+/g, ' ');
  return Array.from(collapsed).slice(0, CUSTOM_SENSOR_MAX_LEN).join('').trim();
}

/** `list` plus `name` — unchanged when the name is empty or already in it (case-insensitive). */
export function addCustomSensor(list: string[], name: string): string[] {
  const n = normalizeSensorName(name);
  if (!n || list.some((x) => x.toLowerCase() === n.toLowerCase())) return list;
  return [...list, n];
}

/** The custom sensor names stored in `json`, normalised; a missing or malformed list is empty. */
export function customSensorsOf(json: string | null | undefined): string[] {
  const raw = parseExtra(json)?.custom_sensors;
  if (!Array.isArray(raw)) return [];
  return raw.reduce<string[]>((out, x) => (typeof x === 'string' ? addCustomSensor(out, x) : out), []);
}

/** `json` with `custom_sensors` set to `sensors` (an empty list drops the key). An unchanged list returns
 *  `json` byte for byte; an object left without keys becomes null. */
export function withCustomSensors(json: string | null, sensors: string[]): string | null {
  const current = customSensorsOf(json);
  if (current.length === sensors.length && current.every((s, i) => s === sensors[i])) return json;
  const parsed = parseExtra(json);
  const obj: ExtraObject = { ...(parsed ?? {}) };
  if (sensors.length) obj.custom_sensors = sensors;
  else delete obj.custom_sensors;
  return Object.keys(obj).length ? JSON.stringify(obj) : null;
}

/** Distinct custom sensor names over `extras` (first spelling wins), sorted, minus `taken` (case-insensitive). */
export function customSensorChoices(extras: (string | null)[], taken: string[]): string[] {
  const seen = new Set(taken.map((x) => x.toLowerCase()));
  const out: string[] = [];
  for (const json of extras) {
    for (const name of customSensorsOf(json)) {
      const key = name.toLowerCase();
      if (!seen.has(key)) {
        seen.add(key);
        out.push(name);
      }
    }
  }
  return out.sort((a, b) => a.localeCompare(b, undefined, { sensitivity: 'base' }));
}
