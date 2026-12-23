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

/// Half the time span the GPS-minus-profile difference is averaged over: long enough to level whole-metre
/// GPS heights, short enough that a baro reading bent by airspeed or throttle does not carry the track off.
const SHIFT_HALF_WINDOW_MS: i64 = 2_500;
/// The written height stays this close to a record's GPS height, whatever the profile says there.
const MAX_OFF_GPS_M: f64 = 5.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum HeightRef {
    /// Mean sea level: the GPS heights, with the launch profile filling in the shape between their steps.
    /// Not the profile on one shift for the flight: baro scale error puts a 2 km climb 50 m off at either end.
    Msl,
    /// Mean sea level for a flight without one: launch heights on this terrain height of the launch point.
    Anchored(f64),
    /// The launch point: no sea-level height and no terrain height to stand on.
    Launch,
}

impl HeightRef {
    /// `launch_ground` = terrain height at `launch_point`, for a flight without sea-level heights.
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
pub fn track_heights(
    track: &[TelemetryRecord],
    alt_relative: bool,
    launch_ground: Option<f64>,
) -> (HeightRef, Vec<f64>) {
    let href = HeightRef::for_track(track, alt_relative, launch_ground);
    (href, href.heights(track))
}

/// Profile plus the mean of (GPS minus profile) within `half_window_ms` of the record, kept within
/// `MAX_OFF_GPS_M` of its GPS height; a record without a profile has its GPS height. Timestamps must
/// not decrease.
fn sea_level_heights(track: &[TelemetryRecord], half_window_ms: i64) -> Vec<f64> {
    let pairs: Vec<(i64, f64)> = track
        .iter()
        .filter_map(|r| Some((r.timestamp_ms, gps_alt(r)? - launch_alt(r)?)))
        .filter(|(_, d)| d.is_finite())
        .collect();
    let mut sums = Vec::with_capacity(pairs.len() + 1);
    sums.push(0.0);
    for (_, d) in &pairs {
        sums.push(sums[sums.len() - 1] + d);
    }
    let (mut lo, mut hi) = (0usize, 0usize);
    // What a leading record without either height gets: the first GPS height, not sea level.
    let mut last = track.iter().find_map(gps_alt).unwrap_or(0.0);
    track
        .iter()
        .map(|r| {
            while hi < pairs.len() && pairs[hi].0 <= r.timestamp_ms + half_window_ms {
                hi += 1;
            }
            while lo < hi && pairs[lo].0 < r.timestamp_ms - half_window_ms {
                lo += 1;
            }
            let shift = if hi > lo {
                Some((sums[hi] - sums[lo]) / (hi - lo) as f64)
            } else {
                // A gap in the pairs: the nearer of the pair before and the pair after.
                let before = lo.checked_sub(1).map(|i| pairs[i]);
                let after = pairs.get(hi).copied();
                match (before, after) {
                    (Some(b), Some(a)) => Some(if r.timestamp_ms - b.0 <= a.0 - r.timestamp_ms { b.1 } else { a.1 }),
                    (b, a) => b.or(a).map(|p| p.1),
                }
            };
            last = match (launch_alt(r), shift, gps_alt(r)) {
                (Some(profile), Some(shift), Some(gps)) => {
                    gps + (profile + shift - gps).clamp(-MAX_OFF_GPS_M, MAX_OFF_GPS_M)
                }
                (Some(profile), Some(shift), None) => profile + shift,
                (profile, _, gps) => gps.or(profile).unwrap_or(last),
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

/// Whether the heights need the terrain height at `launch_point`: the flight has no sea-level heights.
pub fn wants_launch_ground(track: &[TelemetryRecord], alt_relative: bool) -> bool {
    !has_sea_level(track, alt_relative)
}

/// Where the heights of a flight without sea level count from: the arming position, else the first fix.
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
            assert!((out[i] - want).abs() < 1.0, "record {i}: {} for {want}", out[i]);
        }
    }

    #[test]
    fn a_profile_that_starts_off_does_not_move_the_rest() {
        // The estimator settles during the first 5 s: 71 m low, then right.
        let track = climb(300, |t| 300.0 + t, |t| if t < 5.0 { t - 71.0 } else { t });
        let (_, out) = written(&track, false, None);
        assert!((out[600] - 420.0).abs() < 0.01, "two minutes in: {}", out[600]);
        assert!((out[0] - 300.0).abs() <= MAX_OFF_GPS_M, "first record: {}", out[0]);
    }

    #[test]
    fn a_bent_baro_reading_stays_near_the_gps_height() {
        // Throttle up at 60 s: the baro reads 20 m high for one second.
        let track = climb(120, |t| 300.0 + t, |t| if (60.0..61.0).contains(&t) { t + 20.0 } else { t });
        let (_, out) = written(&track, false, None);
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
        // A terrain height is for flights without sea level only.
        assert_eq!(written(&track, false, Some(99.0)).0, HeightRef::Msl);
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
        assert!(wants_launch_ground(&track, true) && !wants_launch_ground(&track, false));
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
        assert!(!wants_launch_ground(&track, false));
        assert_eq!(written(&track, false, None).0, HeightRef::Msl);
    }
}
