// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// Pure mission-geometry helpers shared by the 2D and 3D map mission rendering
// (display numbering, flight-path filtering, mission-end detection, modifiers).
// Keeping these in one place avoids divergent copies between the renderers.

import { WpAction, hasLocation, isModifier, WP_FLAG_FBH, type Waypoint } from '$lib/helpers/inavMissionTypes';
import { wrapLng } from '$lib/utils/geo';

/** Waypoint actions that INAV allows the Fly-by-Home flag on (since INAV 4.0). */
export const FBH_ACTIONS: WpAction[] = [WpAction.Waypoint, WpAction.PosholdTime, WpAction.Land];

/** Fly-by-Home waypoint: a WAYPOINT/POSHOLD_TIME/LAND that has no own coordinates and
 *  executes at the home/launch point at its altitude. Mirrors the backend
 *  `Waypoint::is_fly_by_home` (flag 0x48, or lat/lon both zero), restricted to the
 *  actions INAV supports FBH on. */
export function isFlyByHome(wp: Waypoint): boolean {
  return FBH_ACTIONS.includes(wp.action) && (wp.flag === WP_FLAG_FBH || (wp.lat === 0 && wp.lon === 0));
}

/** A marker at its own coordinate: no modifier, no fly-by-home (drawn on its home leg), nothing at 0/0. */
export function hasOwnPosition(wp: Waypoint): boolean {
  return hasLocation(wp.action) && !isFlyByHome(wp) && !(wp.lat === 0 && wp.lon === 0);
}

/** Moves the waypoints among `only` that have an own position by a 1e7-degree delta; the rest are copied. */
export function translateInavWaypoints(wps: readonly Waypoint[], only: ReadonlySet<number>, dLat1e7: number, dLon1e7: number): Waypoint[] {
  return wps.map((w, i) => {
    if (!only.has(i) || !hasOwnPosition(w)) return { ...w };
    return { ...w, lat: w.lat + dLat1e7, lon: Math.round(wrapLng((w.lon + dLon1e7) / 1e7) * 1e7) };
  });
}

/** Map waypoint index → displayed WP number (modifiers don't get a number). */
export function buildDisplayNumbers(waypoints: Waypoint[]): Map<number, number> {
  const nums = new Map<number, number>();
  let dn = 1;
  for (let i = 0; i < waypoints.length; i++) {
    if (!isModifier(waypoints[i].action)) nums.set(i, dn++);
  }
  return nums;
}

/** A jump's `p1` is its target's list position, where modifiers count; the UI shows the displayed WP
 *  number. A position past the end counts on from the last waypoint (a target not placed yet); 0 when
 *  the position holds a modifier. */
export function jumpTargetDisplayNum(waypoints: Waypoint[], p1: number): number {
  const nums = buildDisplayNumbers(waypoints);
  if (p1 > waypoints.length) return nums.size + (p1 - waypoints.length);
  return nums.get(p1 - 1) ?? 0;
}

/** The `p1` of a jump to the waypoint shown as `displayNum`; a number past the last waypoint gives a
 *  position past the end of the list. 0 below 1. */
export function jumpTargetFromDisplayNum(waypoints: Waypoint[], displayNum: number): number {
  const nums = buildDisplayNumbers(waypoints);
  for (const [idx, dn] of nums) if (dn === displayNum) return idx + 1;
  return displayNum > nums.size ? waypoints.length + (displayNum - nums.size) : 0;
}

/** Modifier waypoints (Jump/RTH/SetHead) attached after a geo-waypoint. */
export function getModifiersForWp(waypoints: Waypoint[], geoIdx: number): { wp: Waypoint; idx: number }[] {
  const mods: { wp: Waypoint; idx: number }[] = [];
  for (let j = geoIdx + 1; j < waypoints.length; j++) {
    if (isModifier(waypoints[j].action)) mods.push({ wp: waypoints[j], idx: j });
    else break;
  }
  return mods;
}

/** Whether a waypoint contributes to the drawn flight path (geo, excluding POI). */
export function isFlightPathWp(action: WpAction): boolean {
  return hasLocation(action) && action !== WpAction.SetPoi;
}

/** Index of the first Land/RTH (mission end); waypoints after it are "greyed". */
export function findMissionEndIndex(waypoints: Waypoint[]): number {
  for (let i = 0; i < waypoints.length; i++) {
    if (waypoints[i].action === WpAction.Land || waypoints[i].action === WpAction.Rth) return i;
  }
  return -1;
}

/** A waypoint with what belongs to it: its modifiers and its fly-by-home child. */
export function inavWpGroups(waypoints: Waypoint[]): Waypoint[][] {
  const groups: Waypoint[][] = [];
  for (const w of waypoints) {
    if ((isModifier(w.action) || isFlyByHome(w)) && groups.length > 0) groups[groups.length - 1].push(w);
    else groups.push([w]);
  }
  return groups;
}

export function inavGroupIndexOf(groups: Waypoint[][], idx: number): number {
  let start = 0;
  for (let g = 0; g < groups.length; g++) {
    if (idx < start + groups[g].length) return g;
    start += groups[g].length;
  }
  return -1;
}

const endsMission = (g: Waypoint[]) => g.some((w) => w.action === WpAction.Rth);

/** An RTH ends the mission. Its group trades places with none: a waypoint moved behind it is out of reach. */
export function canMoveInavGroup(waypoints: Waypoint[], idx: number, dir: -1 | 1): boolean {
  const groups = inavWpGroups(waypoints);
  const from = inavGroupIndexOf(groups, idx);
  const to = from + dir;
  return from >= 0 && to >= 0 && to < groups.length && !endsMission(groups[from]) && !endsMission(groups[to]);
}

/** The group of `fromIdx` in front of (`after`: behind) the group of `toIdx`, as that many single moves would
 *  put it: never across an RTH group. A jump follows the waypoint it pointed at. Null when nothing moves. */
export function moveInavGroup(
  waypoints: Waypoint[], fromIdx: number, toIdx: number, after: boolean,
): { waypoints: Waypoint[]; newIdx: number } | null {
  const groups = inavWpGroups(waypoints);
  const from = inavGroupIndexOf(groups, fromIdx);
  const to = inavGroupIndexOf(groups, toIdx);
  if (from < 0 || to < 0) return null;
  const slot = after ? to + 1 : to;
  if (slot === from || slot === from + 1) return null;
  const passed = slot > from ? groups.slice(from + 1, slot) : groups.slice(slot, from);
  if (endsMission(groups[from]) || passed.some(endsMission)) return null;
  const [moved] = groups.splice(from, 1);
  const at = slot > from ? slot - 1 : slot;
  groups.splice(at, 0, moved);
  const order = groups.flat();
  const next = order.map((w) => {
    if (w.action !== WpAction.Jump) return w;
    const target = waypoints[w.p1 - 1];
    const pos = target ? order.indexOf(target) : -1;
    return pos >= 0 ? { ...w, p1: pos + 1 } : w;
  });
  return { waypoints: next, newIdx: groups.slice(0, at).reduce((n, g) => n + g.length, 0) };
}

/** The waypoint whose map editor shows item `idx`: itself, or the waypoint a modifier or a fly-by-home child
 *  hangs on. -1 when none does (a modifier at the head of the list, one behind a fly-by-home child). */
export function inavEditorOwner(waypoints: Waypoint[], idx: number): number {
  const wp = waypoints[idx];
  if (!wp) return -1;
  if (!isModifier(wp.action) && !isFlyByHome(wp)) return idx;
  let j = idx - 1;
  while (j >= 0 && isModifier(waypoints[j].action)) j--;
  if (j < 0 || isFlyByHome(waypoints[j]) || !hasLocation(waypoints[j].action)) return -1;
  return j;
}

/** Nearest geo-waypoint before `fromIndex` (for Jump/RTH connector origins). */
export function findPreviousGeoWp(waypoints: Waypoint[], fromIndex: number): Waypoint | null {
  for (let i = fromIndex - 1; i >= 0; i--) {
    if (hasLocation(waypoints[i].action)) return waypoints[i];
  }
  return null;
}
