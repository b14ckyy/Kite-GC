// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// Live counterpart of the track height method (Dev-Docs ARCHITECTURE.md ADR-067): shape from the FC's
// altitude estimate, level from the GPS height. It only has the past, so it trails the replay by a few metres.

/** The GPS-minus-estimate difference is averaged over this much of the past, as `SHIFT_HALF_WINDOW_MS` in
 *  `flightlog/track_height.rs`. */
const LEVEL_WINDOW_MS = 60_000;
/** The level stays within `MAX_OFF_GPS_M` of the difference's mean over this much: a jump in the estimate. */
const RECENT_WINDOW_MS = 2_500;
const MAX_OFF_GPS_M = 15;
/** One sample per this long: the store updates with every frame of any kind, the heights at a few Hz. */
const SAMPLE_INTERVAL_MS = 200;
/** Standing closer than this to the terrain is standing on it: GPS and terrain error (`LAUNCH_SNAP_M`). */
const GROUND_SNAP_M = 12;
/** A standing aircraft held at the bound for this long, its recent difference holding still: the past is
 *  another reference (a restarted FC, heights from before the EKF had its origin) and the level starts over
 *  from what came since. Not in flight: there the bound is a climb on a scaled estimate, and it closes by itself. */
const REGIME_MS = 5_000;
const REGIME_STILL_M = 1.5;

export class LiveHeight {
  private times: number[] = [];
  private diffs: number[] = [];
  private gps: number[] = [];
  private sum = 0;
  private lastSampleMs = -Infinity;
  private level: number | null = null;
  private groundShift = 0;
  private boundSinceMs: number | null = null;
  private boundRecent = 0;
  private standSinceMs: number | null = null;
  private standGround: number | null = null;

  /** One telemetry sample at `nowMs` (monotonic). `gpsM` = null while the receiver has no height. */
  sample(nowMs: number, gpsM: number | null, estimateM: number): void {
    if (nowMs - this.lastSampleMs < SAMPLE_INTERVAL_MS) return;
    this.lastSampleMs = nowMs;
    while (this.times.length && this.times[0] < nowMs - LEVEL_WINDOW_MS) {
      this.times.shift();
      this.gps.shift();
      this.sum -= this.diffs.shift() as number;
    }
    if (gpsM != null && Number.isFinite(estimateM)) {
      this.times.push(nowMs);
      this.gps.push(gpsM);
      this.diffs.push(gpsM - estimateM);
      this.sum += gpsM - estimateM;
    }
    // An empty window (no GPS height for a minute) keeps the last level.
    if (!this.times.length) { this.sum = 0; return; }
    let recent = 0;
    let n = 0;
    for (let i = this.times.length - 1; i >= 0 && this.times[i] >= nowMs - RECENT_WINDOW_MS; i--) {
      recent += this.diffs[i];
      n++;
    }
    let mean = this.sum / this.times.length;
    if (n === 0) { this.level = mean; this.boundSinceMs = null; return; }
    recent /= n;
    if (Math.abs(mean - recent) <= MAX_OFF_GPS_M) {
      this.boundSinceMs = null;
    } else if (this.boundSinceMs == null || Math.abs(recent - this.boundRecent) > REGIME_STILL_M) {
      this.boundSinceMs = nowMs;
      this.boundRecent = recent;
    } else if (this.standSinceMs != null && nowMs - this.boundSinceMs >= REGIME_MS) {
      const keep = this.times.findIndex((t) => t >= (this.boundSinceMs as number));
      this.times.splice(0, keep);
      this.gps.splice(0, keep);
      this.diffs.splice(0, keep);
      this.sum = this.diffs.reduce((a, d) => a + d, 0);
      mean = this.sum / this.times.length;
      this.boundSinceMs = null;
    }
    this.level = Math.min(Math.max(mean, recent - MAX_OFF_GPS_M), recent + MAX_OFF_GPS_M);
  }

  /** Sea-level height for `estimateM`; null before the first GPS height. */
  height(estimateM: number): number | null {
    return this.level == null ? null : estimateM + this.level + this.groundShift;
  }

  /** The aircraft stands on terrain of height `groundM` (null = no terrain data): near it the height is held
   *  on it. Call per frame while it stands, then `leaveGround`. */
  standOn(nowMs: number, groundM: number | null, estimateM: number): void {
    if (this.level == null) return;
    this.standSinceMs ??= nowMs;
    const off = groundM == null ? null : groundM - (estimateM + this.level);
    this.standGround = off != null && Math.abs(off) < GROUND_SNAP_M ? groundM : null;
    this.groundShift = this.standGround == null ? 0 : (off as number);
  }

  /** Standing is over: the correction kept for the flight is the terrain minus the mean GPS height of the
   *  standing time. Taken from the GPS alone, a level still settling after a moved estimate (a reference
   *  reset, the aircraft carried) costs a passing error instead of one frozen in. */
  leaveGround(): void {
    const since = this.standSinceMs;
    this.standSinceMs = null;
    if (since == null || this.standGround == null) return;
    let sum = 0;
    let n = 0;
    for (let i = this.times.length - 1; i >= 0 && this.times[i] >= since; i--) {
      sum += this.gps[i];
      n++;
    }
    if (n) this.groundShift = this.standGround - sum / n;
  }

  /** What the heights are moved by: the part that also applies to a height without an estimate. */
  get shift(): number {
    return this.groundShift;
  }

  /** The estimate's reference moved by `stepM` (home reset at arming): the level follows, the height stays. */
  rebase(stepM: number): void {
    if (this.level == null) return;
    for (let i = 0; i < this.diffs.length; i++) this.diffs[i] -= stepM;
    this.sum -= stepM * this.diffs.length;
    this.level -= stepM;
  }

  /** For the Debug Monitor. */
  get state(): { level: number | null; shift: number; samples: number } {
    return { level: this.level, shift: this.groundShift, samples: this.times.length };
  }

  reset(): void {
    this.times = [];
    this.diffs = [];
    this.gps = [];
    this.sum = 0;
    this.lastSampleMs = -Infinity;
    this.level = null;
    this.groundShift = 0;
    this.boundSinceMs = null;
    this.standSinceMs = null;
    this.standGround = null;
  }
}
