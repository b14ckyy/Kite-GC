// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// One height per track record, shared by the track export and the replay (Dev-Docs ARCHITECTURE.md ADR-067).

use super::types::{Flight, TelemetryRecord};

/// Height relative to the launch point.
fn launch_alt(r: &TelemetryRecord) -> Option<f64> {
    r.nav_alt_m.or(r.baro_alt_m)
}

/// `alt_m` when it carries a value: 0.0 is also what a link stores before it has delivered a GPS height.
fn gps_alt(r: &TelemetryRecord) -> Option<f64> {
    r.alt_m.filter(|a| a.is_finite() && *a != 0.0)
}

/// `relative` = the GPS altitude counts from the arming point (`flights.alt_relative`).
fn has_sea_level(track: &[TelemetryRecord], relative: bool) -> bool {
    !relative && track.iter().any(|r| gps_alt(r).is_some())
}

/// Half the time span the GPS-minus-profile difference is averaged over. A minute: the GPS height wanders
/// by several metres within seconds (worse in aerobatics), the profile drifts over minutes and with height.
const SHIFT_HALF_WINDOW_MS: i64 = 60_000;
/// Half the span of the GPS mean the result is held to: single readings are too noisy to hold anything to.
const GPS_MEAN_HALF_WINDOW_MS: i64 = 2_500;
/// The result stays this close to that GPS mean: only a gross disagreement (a jump in the profile) is cut.
const MAX_OFF_GPS_M: f64 = 15.0;
/// A start closer than this to the terrain of the launch point is taken as standing on it; the difference
/// is GPS and terrain error. Further off, the GPS height stands (a tower, a recording begun in the air).
const LAUNCH_SNAP_M: f64 = 12.0;
/// The start height is the median of this many first records with a position: enough that one bad first
/// reading does not decide, short enough to end before a quick launch (0.5 s of a Blackbox log, 2.5 s of
/// 2 Hz telemetry).
const LAUNCH_RECORDS: usize = 5;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum HeightRef {
    /// Mean sea level: the launch profile on the GPS level of the minute around it, a start near the ground on
    /// the terrain. Not one shift for the flight: baro scale error puts a 2 km climb 50 m off at either end.
    Msl,
    /// Mean sea level for a flight without one: launch heights on this terrain height of the launch point.
    Anchored(f64),
    /// The launch point: no sea-level height and no terrain height to stand on.
    Launch,
}

impl HeightRef {
    /// `launch_ground` = terrain height at `launch_point`: what a flight without sea-level heights stands on.
    fn for_track(track: &[TelemetryRecord], relative: bool, launch_ground: Option<f64>) -> Self {
        if has_sea_level(track, relative) {
            HeightRef::Msl
        } else {
            launch_ground.map_or(HeightRef::Launch, HeightRef::Anchored)
        }
    }

    fn heights(self, track: &[TelemetryRecord]) -> Vec<f64> {
        let launch = |r: &TelemetryRecord| launch_alt(r).or(gps_alt(r)).unwrap_or(0.0);
        match self {
            HeightRef::Msl => sea_level_heights(track, SHIFT_HALF_WINDOW_MS),
            HeightRef::Anchored(ground) => track.iter().map(|r| launch(r) + ground).collect(),
            HeightRef::Launch => track.iter().map(launch).collect(),
        }
    }

    /// Wire name; `TrackHeights.reference` in `stores/flightlog.ts` must list the same three.
    pub fn name(self) -> &'static str {
        match self {
            HeightRef::Msl => "msl",
            HeightRef::Anchored(_) => "anchored",
            HeightRef::Launch => "launch",
        }
    }
}

/// The reference and one height per record of `track`, in its order. `track` = every stored row of the
/// flight (`db::get_flight_track`), also those without a position; timestamps must not decrease.
/// `launch_ground` = terrain height at `launch_point`, None when there is no terrain data.
pub fn track_heights(
    track: &[TelemetryRecord],
    alt_relative: bool,
    launch_ground: Option<f64>,
) -> (HeightRef, Vec<f64>) {
    let href = HeightRef::for_track(track, alt_relative, launch_ground);
    let mut heights = href.heights(track);
    if let (HeightRef::Msl, Some(ground)) = (href, launch_ground) {
        if let Some(shift) = launch_snap(track, &heights, ground) {
            heights.iter_mut().for_each(|h| *h += shift);
        }
    }
    (href, heights)
}

/// The shift that stands the start of the track on `ground`, when it is within `LAUNCH_SNAP_M` of it.
fn launch_snap(track: &[TelemetryRecord], heights: &[f64], ground: f64) -> Option<f64> {
    let mut start: Vec<f64> = track
        .iter()
        .zip(heights)
        .filter(|(r, _)| has_valid_gps(r))
        .take(LAUNCH_RECORDS)
        .map(|(_, h)| *h)
        .collect();
    start.sort_by(f64::total_cmp);
    let shift = ground - start.get(start.len() / 2)?;
    (shift.abs() < LAUNCH_SNAP_M).then_some(shift)
}

/// Means of `(time, value)` samples around query times that must not decrease.
struct WindowMean<'a> {
    samples: &'a [(i64, f64)],
    sums: Vec<f64>,
    half_ms: i64,
    lo: usize,
    hi: usize,
}

impl<'a> WindowMean<'a> {
    fn new(samples: &'a [(i64, f64)], half_ms: i64) -> Self {
        let mut sums = Vec::with_capacity(samples.len() + 1);
        sums.push(0.0);
        for (_, v) in samples {
            sums.push(sums[sums.len() - 1] + v);
        }
        Self { samples, sums, half_ms, lo: 0, hi: 0 }
    }

    /// Mean of the samples within `half_ms` of `t`, None when there is none.
    fn at(&mut self, t: i64) -> Option<f64> {
        while self.hi < self.samples.len() && self.samples[self.hi].0 <= t + self.half_ms {
            self.hi += 1;
        }
        while self.lo < self.hi && self.samples[self.lo].0 < t - self.half_ms {
            self.lo += 1;
        }
        (self.hi > self.lo).then(|| (self.sums[self.hi] - self.sums[self.lo]) / (self.hi - self.lo) as f64)
    }

    /// After an empty `at(t)`: the nearer of the sample before and the sample after `t`.
    fn nearest(&self, t: i64) -> Option<f64> {
        let before = self.lo.checked_sub(1).map(|i| self.samples[i]);
        let after = self.samples.get(self.hi).copied();
        match (before, after) {
            (Some(b), Some(a)) => Some(if t - b.0 <= a.0 - t { b.1 } else { a.1 }),
            (b, a) => b.or(a).map(|p| p.1),
        }
    }
}

/// Profile plus the mean of (GPS minus profile) within `half_window_ms` of the record, kept within
/// `MAX_OFF_GPS_M` of the GPS mean around it; a record without a profile has its GPS height. Timestamps
/// must not decrease.
fn sea_level_heights(track: &[TelemetryRecord], half_window_ms: i64) -> Vec<f64> {
    let pairs: Vec<(i64, f64)> = track
        .iter()
        .filter_map(|r| Some((r.timestamp_ms, gps_alt(r)? - launch_alt(r)?)))
        .filter(|(_, d)| d.is_finite())
        .collect();
    let fixes: Vec<(i64, f64)> = track.iter().filter_map(|r| Some((r.timestamp_ms, gps_alt(r)?))).collect();
    let mut shifts = WindowMean::new(&pairs, half_window_ms);
    let mut gps_means = WindowMean::new(&fixes, GPS_MEAN_HALF_WINDOW_MS);
    // What a leading record without either height gets: the first GPS height, not sea level.
    let mut last = fixes.first().map_or(0.0, |f| f.1);
    track
        .iter()
        .map(|r| {
            let t = r.timestamp_ms;
            let shift = shifts.at(t).or_else(|| shifts.nearest(t));
            let gps_mean = gps_means.at(t);
            last = match (launch_alt(r), shift) {
                (Some(profile), Some(shift)) => match gps_mean {
                    Some(gps) => gps + (profile + shift - gps).clamp(-MAX_OFF_GPS_M, MAX_OFF_GPS_M),
                    None => profile + shift,
                },
                (profile, _) => gps_alt(r).or(profile).unwrap_or(last),
            };
            last
        })
        .collect()
}

/// Check if a GPS coordinate is valid (not 0,0 / NaN / out of range).
fn is_valid_gps(lat: f64, lon: f64) -> bool {
    lat.is_finite()
        && lon.is_finite()
        && (-90.0..=90.0).contains(&lat)
        && (-180.0..=180.0).contains(&lon)
        && !(lat == 0.0 && lon == 0.0)
}

pub(super) fn has_valid_gps(r: &TelemetryRecord) -> bool {
    matches!((r.lat, r.lon), (Some(la), Some(lo)) if is_valid_gps(la, lo))
}

/// Where a flight starts: the arming position, else the first fix. Its terrain height is `launch_ground`.
pub fn launch_point(flight: &Flight, track: &[TelemetryRecord]) -> Option<(f64, f64)> {
    match (flight.start_lat, flight.start_lon) {
        (Some(lat), Some(lon)) if is_valid_gps(lat, lon) => Some((lat, lon)),
        _ => track.iter().find(|r| has_valid_gps(r)).and_then(|r| Some((r.lat?, r.lon?))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// `t` = seconds into the flight, `gps` = GPS altitude, `rel` = baro altitude above the launch point.
    fn rec(t: f64, gps: Option<f64>, rel: Option<f64>) -> TelemetryRecord {
        serde_json::from_value(json!({
            "id": 0, "flight_id": 0, "timestamp_ms": (t * 1000.0).round() as i64, "lat": 50.0, "lon": 8.0,
            "alt_m": gps, "baro_alt_m": rel,
        }))
        .expect("a telemetry record")
    }

    fn written(track: &[TelemetryRecord], relative: bool, ground: Option<f64>) -> (HeightRef, Vec<f64>) {
        track_heights(track, relative, ground)
    }

    /// `seconds` of records at 5 Hz with the given GPS and profile heights over time.
    fn climb(seconds: usize, gps: impl Fn(f64) -> f64, profile: impl Fn(f64) -> f64) -> Vec<TelemetryRecord> {
        (0..seconds * 5)
            .map(|i| {
                let t = i as f64 / 5.0;
                rec(t, Some(gps(t)), Some(profile(t)))
            })
            .collect()
    }

    #[test]
    fn whole_metre_gps_heights_leave_no_steps() {
        let track = climb(300, |t| (300.0 + t).round(), |t| t);
        let (h, out) = written(&track, false, None);
        assert_eq!(h, HeightRef::Msl);
        for (i, w) in out.windows(2).enumerate() {
            assert!((w[1] - w[0] - 0.2).abs() < 0.1, "step {} at record {i}", w[1] - w[0]);
        }
        assert!((out[750] - 450.0).abs() < 0.3, "mid flight {}", out[750]);
    }

    #[test]
    fn a_profile_with_a_scale_error_stays_on_the_gps_heights() {
        // The profile reads 5 % short: one shift for the flight would be 50 m off at either end of this climb.
        let track = climb(2000, |t| 300.0 + t, |t| 0.95 * t);
        let (_, out) = written(&track, false, None);
        for (i, r) in track.iter().enumerate() {
            let want = r.alt_m.unwrap();
            // Inside the flight the window is centred; at either end it is one-sided and 1.5 m off.
            let tol = if (300..9700).contains(&i) { 0.01 } else { 1.6 };
            assert!((out[i] - want).abs() < tol, "record {i}: {} for {want}", out[i]);
        }
    }

    #[test]
    fn a_gps_height_that_wanders_for_seconds_does_not_carry_the_track_off() {
        // Inverted in a roll from 60 s to 70 s: the receiver reads 10 m low, the estimate stays right.
        let track = climb(120, |t| if (60.0..70.0).contains(&t) { 290.0 + t } else { 300.0 + t }, |t| t);
        let (_, out) = written(&track, false, None);
        for (i, h) in out.iter().enumerate() {
            let truth = 300.0 + i as f64 / 5.0;
            assert!((h - truth).abs() < 1.7, "record {i}: {h} for {truth}");
        }
    }

    #[test]
    fn a_jump_in_the_profile_stays_within_the_bound_of_the_gps_heights() {
        // The estimator resets at 5 s: 71 m low before, right after.
        let track = climb(300, |t| 300.0 + t, |t| if t < 5.0 { t - 71.0 } else { t });
        let (_, out) = written(&track, false, None);
        assert!((out[600] - 420.0).abs() < 0.01, "two minutes in: {}", out[600]);
        for (i, r) in track.iter().enumerate() {
            let off = (out[i] - r.alt_m.unwrap()).abs();
            assert!(off <= MAX_OFF_GPS_M + 1e-9, "record {i}: {off} m off its GPS height");
        }
    }

    #[test]
    fn records_missing_one_of_the_two_heights() {
        let mut track = climb(120, |t| 300.0 + t, |t| t);
        track[100].baro_alt_m = None;
        track[100].alt_m = Some(333.0);
        track[200].alt_m = None;
        // 0.0 is what a link stores before it has a GPS height.
        track[300].alt_m = Some(0.0);
        let (_, out) = written(&track, false, None);
        assert_eq!(out[100], 333.0);
        assert!((out[200] - 340.0).abs() < 0.01, "{}", out[200]);
        assert!((out[300] - 360.0).abs() < 0.01, "{}", out[300]);
    }

    #[test]
    fn a_gap_in_the_gps_heights_takes_the_nearest_shift() {
        // GPS minus profile is 300 before the gap (100 s to 500 s) and 310 after it.
        let mut track = climb(600, |t| if t < 300.0 { 300.0 + t } else { 310.0 + t }, |t| t);
        for r in &mut track[500..2500] {
            r.alt_m = None;
        }
        let (_, out) = written(&track, false, None);
        assert!((out[1000] - 500.0).abs() < 0.01, "200 s, nearer the start of the gap: {}", out[1000]);
        assert!((out[2000] - 710.0).abs() < 0.01, "400 s, nearer its end: {}", out[2000]);
    }

    #[test]
    fn a_leading_record_without_any_height_starts_at_the_first_gps_height() {
        let mut track = climb(10, |t| 300.0 + t, |t| t);
        track[0].alt_m = Some(0.0);
        track[0].baro_alt_m = None;
        let (_, out) = written(&track, false, None);
        assert_eq!(out[0], 300.2);
    }

    #[test]
    fn a_track_of_gps_heights_alone_is_written_as_it_is() {
        let track = [rec(0.0, Some(412.0), None), rec(1.0, Some(430.5), None)];
        let (h, out) = written(&track, false, None);
        assert_eq!(h, HeightRef::Msl);
        assert_eq!(out, [412.0, 430.5]);
        // Far off the terrain height of the launch point: the GPS heights stand.
        assert_eq!(written(&track, false, Some(99.0)), (HeightRef::Msl, vec![412.0, 430.5]));
    }

    #[test]
    fn a_relative_flight_stays_on_launch_heights_without_terrain() {
        let track = [rec(0.0, Some(0.0), Some(0.0)), rec(1.0, Some(25.0), Some(24.0))];
        let (h, out) = written(&track, true, None);
        assert_eq!(h, HeightRef::Launch);
        assert_eq!(out, [0.0, 24.0]);
    }

    #[test]
    fn a_relative_flight_stands_on_the_terrain_of_its_launch_point() {
        let track = [rec(0.0, Some(0.0), Some(0.0)), rec(1.0, Some(25.0), Some(24.0)), rec(2.0, Some(31.0), None)];
        let (h, out) = written(&track, true, Some(412.5));
        assert_eq!(h, HeightRef::Anchored(412.5));
        // Without a profile the GPS height of such a flight is a launch height too.
        assert_eq!(out, [412.5, 436.5, 443.5]);
    }

    #[test]
    fn without_a_gps_height_there_is_no_sea_level() {
        let track = [rec(0.0, None, Some(0.0)), rec(1.0, None, Some(12.0))];
        assert_eq!(written(&track, false, None).0, HeightRef::Launch);
        // 0.0 throughout is the placeholder of a link that never delivered a GPS height.
        let zeros = [rec(0.0, Some(0.0), Some(0.0)), rec(1.0, Some(0.0), Some(12.0))];
        assert_eq!(written(&zeros, false, None).0, HeightRef::Launch);
        let (h, out) = written(&zeros, false, Some(200.0));
        assert_eq!(h, HeightRef::Anchored(200.0));
        assert_eq!(out[1], 212.0);
    }

    #[test]
    fn rows_without_a_position_count_for_the_sea_level_decision() {
        let mut track = [rec(0.0, Some(412.0), Some(0.0)), rec(1.0, Some(0.0), Some(12.0))];
        track[0].lat = None;
        track[0].lon = None;
        assert_eq!(written(&track, false, None).0, HeightRef::Msl);
    }

    #[test]
    fn a_start_near_the_terrain_of_the_launch_point_stands_on_it() {
        // Ten seconds on the ground, then a climb; the GPS reads 7 m above the terrain height.
        let flight = |gps0: f64| climb(60, move |t| gps0 + (t - 10.0).max(0.0), |t| (t - 10.0).max(0.0));
        let (h, out) = written(&flight(307.0), false, Some(300.0));
        assert_eq!(h, HeightRef::Msl);
        assert!((out[0] - 300.0).abs() < 0.01, "start {}", out[0]);
        assert!((out[299] - 349.8).abs() < 0.01, "the whole track moves with it: {}", out[299]);
        // Below the ground works the same way.
        assert!((written(&flight(295.0), false, Some(300.0)).1[0] - 300.0).abs() < 0.01);
        // 12 m or more off: a tower, a hill the terrain data does not show, a recording begun in the air.
        assert!((written(&flight(312.0), false, Some(300.0)).1[0] - 312.0).abs() < 0.01);
        assert!((written(&flight(280.0), false, Some(300.0)).1[0] - 280.0).abs() < 0.01);
        // No terrain data: nothing to stand on.
        assert!((written(&flight(307.0), false, None).1[0] - 307.0).abs() < 0.01);
    }

    #[test]
    fn one_bad_first_reading_does_not_decide_the_start() {
        let mut track = climb(60, |t| 307.0 + (t - 10.0).max(0.0), |t| (t - 10.0).max(0.0));
        track[0].alt_m = Some(250.0);
        // Without a profile the record's height is that reading itself.
        track[0].baro_alt_m = None;
        let (_, out) = written(&track, false, Some(300.0));
        assert!((out[10] - 300.0).abs() < 0.5, "two seconds in: {}", out[10]);
    }

    #[test]
    fn a_launch_one_second_after_arming_still_starts_on_the_ground() {
        // On the ground for one second (five records), then climbing at 5 m/s; the GPS reads 7 m high.
        let track = climb(60, |t| 307.0 + 5.0 * (t - 1.0).max(0.0), |t| 5.0 * (t - 1.0).max(0.0));
        let (_, out) = written(&track, false, Some(300.0));
        assert!((out[0] - 300.0).abs() < 0.01, "start {}", out[0]);
    }
}
