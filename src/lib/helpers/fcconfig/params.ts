// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// Pure helpers of the parameter list: editor choice, value comparison, range text. The FC entry wins over the
// metadata wherever both carry a field (runtime limits and lookup tables are the FC's).

import type { ParamEntry, ParamKind, ParamMeta, ParamValue } from '$lib/types/fcParams';

export interface ParamOption {
  value: number;
  label: string;
}

export type EditorSpec =
  | { type: 'text'; maxLength: number | null }
  | { type: 'select'; options: ParamOption[] }
  | { type: 'toggle'; on: number; off: number; onLabel: string | null; offLabel: string | null }
  | { type: 'bitmask'; bits: { bit: number; label: string }[] }
  | { type: 'int'; min: number; max: number; step: number }
  | { type: 'float'; min: number; max: number; step: number; decimals: number };

const INT_RANGE: Record<Exclude<ParamKind, 'float' | 'text'>, [number, number]> = {
  u8: [0, 255],
  i8: [-128, 127],
  u16: [0, 65535],
  i16: [-32768, 32767],
  u32: [0, 4294967295],
  i32: [-2147483648, 2147483647],
};

export function errorCode(e: unknown): string {
  if (typeof e === 'string') return e;
  if (e instanceof Error) return e.message;
  return String(e);
}

export function numOf(v: ParamValue | null | undefined): number | null {
  return v && v.type !== 'text' ? v.value : null;
}

/** Floats travel as f32: equal within its precision, so a decimal from the docs matches the FC's value. */
export function valuesEqual(a: ParamValue | null, b: ParamValue | null): boolean {
  if (!a || !b) return a === b;
  if (a.type === 'text' || b.type === 'text') return a.type === b.type && a.value === b.value;
  if (a.value === b.value) return true;
  if (a.type === 'int' && b.type === 'int') return false;
  return Math.abs(a.value - b.value) <= 1.2e-7 * Math.max(Math.abs(a.value), Math.abs(b.value)) + 1e-12;
}

export function makeValue(kind: ParamKind, n: number): ParamValue {
  if (kind === 'float') return { type: 'float', value: n };
  if (kind === 'text') return { type: 'text', value: String(n) };
  return { type: 'int', value: Math.round(n) };
}

/** The value of `rejected:<v>`, read for the parameter's kind; null when the code carries none. */
export function parseRejected(code: string, kind: ParamKind): ParamValue | null {
  const i = code.indexOf(':');
  if (i < 0) return null;
  const s = code.slice(i + 1);
  if (kind === 'text') return { type: 'text', value: s };
  const n = Number(s);
  if (s.trim() === '' || !Number.isFinite(n)) return null;
  return makeValue(kind, n);
}

export function optionsOf(entry: ParamEntry | null, meta: ParamMeta | null): ParamOption[] | null {
  if (entry?.options?.length) {
    const base = entry.min ?? 0;
    return entry.options.map((label, i) => ({ value: base + i, label }));
  }
  return meta?.values?.length ? meta.values : null;
}

function decimalsOf(increment: number | null | undefined): number | null {
  if (increment == null || !(increment > 0)) return null;
  const s = String(increment);
  const exp = s.indexOf('e-');
  if (exp >= 0) return Math.min(7, Number(s.slice(exp + 2)));
  const dot = s.indexOf('.');
  return dot < 0 ? 0 : Math.min(7, s.length - dot - 1);
}

/** `enforceRange` false: min / max are advisory and the field keeps only the data type's limits. */
export function editorFor(entry: ParamEntry, meta: ParamMeta | null, enforceRange = true): EditorSpec {
  if (entry.kind === 'text') return { type: 'text', maxLength: entry.max };
  const opts = optionsOf(entry, meta);
  if (opts) {
    const off = opts.find((o) => o.label.trim().toUpperCase() === 'OFF');
    const on = opts.find((o) => o.label.trim().toUpperCase() === 'ON');
    if (opts.length === 2 && off && on) return { type: 'toggle', on: on.value, off: off.value, onLabel: on.label, offLabel: off.label };
    return { type: 'select', options: opts };
  }
  const isInt = entry.kind !== 'float';
  if (isInt && meta?.bitmask?.length) return { type: 'bitmask', bits: meta.bitmask };
  const min = entry.min ?? meta?.min ?? null;
  const max = entry.max ?? meta?.max ?? null;
  if (entry.kind !== 'float') {
    if (min === 0 && max === 1) return { type: 'toggle', on: 1, off: 0, onLabel: null, offLabel: null };
    const [lo, hi] = INT_RANGE[entry.kind];
    const inc = meta?.increment;
    const step = inc != null && inc >= 1 && Number.isInteger(inc) ? inc : 1;
    return { type: 'int', min: enforceRange ? min ?? lo : lo, max: enforceRange ? max ?? hi : hi, step };
  }
  const decimals = meta?.decimals ?? decimalsOf(meta?.increment) ?? 3;
  const step = meta?.increment != null && meta.increment > 0 ? meta.increment : 10 ** -decimals;
  return { type: 'float', min: (enforceRange ? min : null) ?? -Infinity, max: (enforceRange ? max : null) ?? Infinity, step, decimals };
}

/** The default as a value of the entry's kind; a lookup default given by its label becomes the option's value. */
export function defaultOf(entry: ParamEntry | null, meta: ParamMeta | null): ParamValue | null {
  const d = entry?.default ?? meta?.default ?? null;
  if (!d || d.type !== 'text' || !entry || entry.kind === 'text') return d;
  const want = d.value.trim().toLowerCase();
  const hit = optionsOf(entry, meta)?.find((o) => o.label.trim().toLowerCase() === want);
  if (hit) return { type: 'int', value: hit.value };
  const n = Number(d.value);
  return d.value.trim() !== '' && Number.isFinite(n) ? makeValue(entry.kind, n) : null;
}

/** null: value or default unknown. */
export function isNonDefault(entry: ParamEntry | null, meta: ParamMeta | null): boolean | null {
  if (!entry) return null;
  const d = defaultOf(entry, meta);
  return d ? !valuesEqual(entry.value, d) : null;
}

export function fmtNum(n: number): string {
  if (Number.isInteger(n)) return String(n);
  return String(Number(n.toPrecision(7)));
}

/** A value as the row shows it outside the editor: the option label where there is one. */
export function valueLabel(v: ParamValue, spec: EditorSpec | null): string {
  if (v.type === 'text') return v.value;
  if (spec?.type === 'select') return spec.options.find((o) => o.value === v.value)?.label ?? fmtNum(v.value);
  if (spec?.type === 'toggle') {
    const label = v.value === spec.on ? spec.onLabel : v.value === spec.off ? spec.offLabel : null;
    return label ?? fmtNum(v.value);
  }
  return fmtNum(v.value);
}

/** `min … max`, `≥ min` or `≤ max` for plain numbers; null for text, enums, switches and bitmasks. */
export function rangeText(entry: ParamEntry | null, meta: ParamMeta | null, spec: EditorSpec | null): string | null {
  if (spec && spec.type !== 'int' && spec.type !== 'float') return null;
  if (entry?.kind === 'text') return null;
  const min = entry?.min ?? meta?.min ?? null;
  const max = entry?.max ?? meta?.max ?? null;
  if (min == null) return max == null ? null : `≤ ${fmtNum(max)}`;
  if (max == null) return `≥ ${fmtNum(min)}`;
  return `${fmtNum(min)} … ${fmtNum(max)}`;
}

/** A number outside the min / max of the entry (metadata as fallback). */
export function outsideRange(v: ParamValue | null, entry: ParamEntry | null, meta: ParamMeta | null): boolean {
  const n = numOf(v);
  if (n == null || entry?.kind === 'text') return false;
  const min = entry?.min ?? meta?.min ?? null;
  const max = entry?.max ?? meta?.max ?? null;
  return (min != null && n < min) || (max != null && n > max);
}

export function firstLine(text: string | null | undefined): string {
  if (!text) return '';
  const i = text.indexOf('\n');
  return (i < 0 ? text : text.slice(0, i)).trim();
}
