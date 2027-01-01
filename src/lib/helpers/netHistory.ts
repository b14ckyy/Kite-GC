// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2027 Marc Hoffmann (b14ckyy)

// Recent network links, one list per transport (TCP / UDP) shared by all protocols, newest first; stored in
// settings as `netHistory`.

import { netHostOrLocal, type ProtocolType } from '$lib/stores/connection';

export const NET_TAGS = ['INAV', 'ARDU', 'PX4', 'TLM', 'MAV'] as const;
export type NetTag = (typeof NET_TAGS)[number];

export interface NetHistoryEntry {
  host: string;
  port: number;
  /** What answered at the last successful connect; absent on entries stored before the tag existed. */
  tag?: NetTag;
}

/** MAV = a MAVLink autopilot the variant does not name (INAV without the MSP tunnel reports Generic). */
export function netTagOf(protocol: ProtocolType, fcVariant: string): NetTag {
  if (protocol === 'telemetry') return 'TLM';
  const v = fcVariant.toLowerCase();
  if (v === 'inav') return 'INAV';
  if (v === 'px4') return 'PX4';
  if (v.startsWith('ardu')) return 'ARDU';
  return 'MAV';
}

export type NetTransport = 'tcp' | 'udp';

export type NetHistory = Partial<Record<NetTransport, NetHistoryEntry[]>>;

export const NET_HISTORY_MAX = 5;

const isNetTransport = (t: string): t is NetTransport => t === 'tcp' || t === 'udp';

const validPort = (p: unknown): p is number => typeof p === 'number' && Number.isInteger(p) && p >= 1 && p <= 65535;

/** Host names compare case-blind; the loopback spellings are one entry (see `netHostOrLocal`). */
const sameLink = (a: NetHistoryEntry, b: NetHistoryEntry) =>
  a.port === b.port && a.host.toLowerCase() === b.host.toLowerCase();

/** `history` with the link in front of its list, once, capped. Unchanged for serial / BLE or an invalid port. */
export function withNetEntry(
  history: NetHistory,
  link: { transport: string; host: string; port: number; tag?: NetTag },
): NetHistory {
  if (!isNetTransport(link.transport) || !validPort(link.port)) return history;
  const key = link.transport;
  const entry: NetHistoryEntry = { host: netHostOrLocal(link.host), port: link.port };
  if (link.tag) entry.tag = link.tag;
  const rest = (history[key] ?? []).filter((e) => !sameLink(e, entry));
  return { ...history, [key]: [entry, ...rest].slice(0, NET_HISTORY_MAX) };
}

/** A stored value of unknown shape (hand-edited profile) → only well-formed entries, each list capped. */
export function normalizeNetHistory(raw: unknown): NetHistory {
  if (raw === null || typeof raw !== 'object' || Array.isArray(raw)) return {};
  const out: NetHistory = {};
  for (const [key, list] of Object.entries(raw as Record<string, unknown>)) {
    if (!isNetTransport(key) || !Array.isArray(list)) continue;
    const kept: NetHistoryEntry[] = [];
    for (const e of list as unknown[]) {
      const c = e as Partial<NetHistoryEntry> | null;
      if (!c || typeof c.host !== 'string' || !c.host.trim() || !validPort(c.port)) continue;
      const entry: NetHistoryEntry = { host: netHostOrLocal(c.host), port: c.port };
      if (NET_TAGS.includes(c.tag as NetTag)) entry.tag = c.tag;
      if (!kept.some((k) => sameLink(k, entry))) kept.push(entry);
    }
    if (kept.length) out[key] = kept.slice(0, NET_HISTORY_MAX);
  }
  return out;
}
