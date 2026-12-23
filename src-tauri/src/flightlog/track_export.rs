// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// Track export — KMZ, KML, GPX, CSV export for flight tracks

use std::io::Write;
use std::path::Path;

use chrono::Duration;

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
fn has_sea_level(track: &[&TelemetryRecord], relative: bool) -> bool {
    !relative && track.iter().any(|r| gps_alt(r).is_some())
}

/// Half the time span the GPS-minus-profile difference is averaged over: long enough to level whole-metre
/// GPS heights, short enough that a baro reading bent by airspeed or throttle does not carry the track off.
const SHIFT_HALF_WINDOW_MS: i64 = 2_500;
/// The written height stays this close to a record's GPS height, whatever the profile says there.
const MAX_OFF_GPS_M: f64 = 5.0;

#[derive(Debug, Clone, Copy, PartialEq)]
enum HeightRef {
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
    fn for_track(track: &[&TelemetryRecord], relative: bool, launch_ground: Option<f64>) -> Self {
        if has_sea_level(track, relative) {
            HeightRef::Msl
        } else {
            launch_ground.map_or(HeightRef::Launch, HeightRef::Anchored)
        }
    }

    /// The written height of every record, in track order.
    fn heights(self, track: &[&TelemetryRecord]) -> Vec<f64> {
        let launch = |r: &&TelemetryRecord| launch_alt(r).or(gps_alt(r)).unwrap_or(0.0);
        match self {
            HeightRef::Msl => sea_level_heights(track, SHIFT_HALF_WINDOW_MS),
            HeightRef::Anchored(ground) => track.iter().map(|r| launch(r) + ground).collect(),
            HeightRef::Launch => track.iter().map(launch).collect(),
        }
    }

    fn kml_mode(self) -> &'static str {
        match self {
            HeightRef::Msl | HeightRef::Anchored(_) => "absolute",
            // Google Earth reads this as "above the ground below each point": only for a track without sea level.
            HeightRef::Launch => "relativeToGround",
        }
    }
}

/// Profile plus the mean of (GPS minus profile) within `half_window_ms` of the record, kept within
/// `MAX_OFF_GPS_M` of its GPS height; a record without a profile has its GPS height. Timestamps must
/// not decrease.
fn sea_level_heights(track: &[&TelemetryRecord], half_window_ms: i64) -> Vec<f64> {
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
    let mut last = track.iter().find_map(|r| gps_alt(r)).unwrap_or(0.0);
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

/// A record with the height the export writes for it.
#[derive(Clone, Copy)]
struct Fix<'a> {
    r: &'a TelemetryRecord,
    h: f64,
}

/// Ramer-Douglas-Peucker in 3D on the written heights, so `epsilon` bounds the error of the exported track.
fn simplify_track_dp<'a>(track: &[Fix<'a>], epsilon: f64) -> Vec<Fix<'a>> {
    if track.len() <= 2 {
        return track.to_vec();
    }
    dp_recurse(track, epsilon)
}

fn dp_recurse<'a>(track: &[Fix<'a>], epsilon: f64) -> Vec<Fix<'a>> {
    if track.len() <= 2 {
        return track.to_vec();
    }
    let first = track[0];
    let last = track[track.len() - 1];

    let (lat0, lon0) = (first.r.lat.unwrap_or(0.0), first.r.lon.unwrap_or(0.0));
    let (lat1, lon1) = (last.r.lat.unwrap_or(0.0), last.r.lon.unwrap_or(0.0));

    let mut max_dist = 0.0f64;
    let mut max_idx = 0usize;

    for (offset, f) in track[1..track.len() - 1].iter().enumerate() {
        let lat = f.r.lat.unwrap_or(0.0);
        let lon = f.r.lon.unwrap_or(0.0);
        let d = point_to_line_distance_3d(
            lat, lon, f.h, lat0, lon0, first.h, lat1, lon1, last.h,
        );
        if d > max_dist {
            max_dist = d;
            max_idx = offset + 1;
        }
    }

    if max_dist > epsilon {
        let mut left = dp_recurse(&track[..=max_idx], epsilon);
        let right = dp_recurse(&track[max_idx..], epsilon);
        left.pop(); // remove duplicate at split point
        left.extend(right);
        left
    } else {
        vec![first, last]
    }
}

/// Perpendicular distance from point P to the line segment A→B in approximate meters.
/// Uses a local flat-earth approximation (good enough for short segments).
#[allow(clippy::too_many_arguments)] // three 3D points (P, A, B) = 9 scalar coordinates
fn point_to_line_distance_3d(
    plat: f64, plon: f64, palt: f64,
    alat: f64, alon: f64, aalt: f64,
    blat: f64, blon: f64, balt: f64,
) -> f64 {
    // Convert to approximate local meters
    let lat_mid = (alat + blat) / 2.0;
    let m_per_deg_lat = 111_320.0;
    let m_per_deg_lon = 111_320.0 * lat_mid.to_radians().cos();

    let ax = 0.0;
    let ay = 0.0;
    let az = aalt;
    let bx = (blon - alon) * m_per_deg_lon;
    let by = (blat - alat) * m_per_deg_lat;
    let bz = balt;
    let px = (plon - alon) * m_per_deg_lon;
    let py = (plat - alat) * m_per_deg_lat;
    let pz = palt;

    // Vector AB and AP
    let abx = bx - ax;
    let aby = by - ay;
    let abz = bz - az;
    let apx = px - ax;
    let apy = py - ay;
    let apz = pz - az;

    let ab_len2 = abx * abx + aby * aby + abz * abz;
    if ab_len2 < 1e-12 {
        return (apx * apx + apy * apy + apz * apz).sqrt();
    }

    let t = (apx * abx + apy * aby + apz * abz) / ab_len2;
    let t = t.clamp(0.0, 1.0);
    let dx = apx - t * abx;
    let dy = apy - t * aby;
    let dz = apz - t * abz;
    (dx * dx + dy * dy + dz * dz).sqrt()
}

/// Check if a GPS coordinate is valid (not 0,0 / NaN / out of range).
fn is_valid_gps(lat: f64, lon: f64) -> bool {
    lat.is_finite()
        && lon.is_finite()
        && (-90.0..=90.0).contains(&lat)
        && (-180.0..=180.0).contains(&lon)
        && !(lat == 0.0 && lon == 0.0)
}

/// Filter track to only records with valid raw GPS coordinates.
fn filter_valid_gps(track: &[TelemetryRecord]) -> Vec<&TelemetryRecord> {
    track
        .iter()
        .filter(|r| {
            matches!((r.lat, r.lon), (Some(la), Some(lo)) if is_valid_gps(la, lo))
        })
        .collect()
}

/// Remove position spikes: points where the distance from the previous point
/// implies an unreasonable speed (> 150 m/s ≈ 540 km/h).
fn remove_spikes<'a>(track: &[&'a TelemetryRecord]) -> Vec<&'a TelemetryRecord> {
    if track.len() <= 2 {
        return track.to_vec();
    }
    let mut result = Vec::with_capacity(track.len());
    result.push(track[0]);

    for &cur in &track[1..] {
        let prev = result.last().unwrap();
        let (lat0, lon0) = (prev.lat.unwrap_or(0.0), prev.lon.unwrap_or(0.0));
        let (lat1, lon1) = (cur.lat.unwrap_or(0.0), cur.lon.unwrap_or(0.0));
        let dt_s = (cur.timestamp_ms - prev.timestamp_ms).max(1) as f64 / 1000.0;
        let dist = haversine_m(lat0, lon0, lat1, lon1);
        let speed = dist / dt_s;
        // Skip points implying > 150 m/s (540 km/h) — clearly erroneous
        if speed <= 150.0 {
            result.push(cur);
        }
    }
    result
}

/// Simple haversine distance in meters.
fn haversine_m(lat1: f64, lon1: f64, lat2: f64, lon2: f64) -> f64 {
    let r = 6_371_000.0;
    let dlat = (lat2 - lat1).to_radians();
    let dlon = (lon2 - lon1).to_radians();
    let a = (dlat / 2.0).sin().powi(2)
        + lat1.to_radians().cos() * lat2.to_radians().cos() * (dlon / 2.0).sin().powi(2);
    r * 2.0 * a.sqrt().asin()
}

/// Whether the export needs the terrain height at `launch_point`: the flight has no sea-level heights.
pub fn wants_launch_ground(track: &[TelemetryRecord], alt_relative: bool) -> bool {
    !has_sea_level(&filter_valid_gps(track), alt_relative)
}

/// Where the heights of a flight without sea level count from: the arming position, else the first fix.
pub fn launch_point(flight: &Flight, track: &[TelemetryRecord]) -> Option<(f64, f64)> {
    match (flight.start_lat, flight.start_lon) {
        (Some(lat), Some(lon)) if is_valid_gps(lat, lon) => Some((lat, lon)),
        _ => filter_valid_gps(track).first().and_then(|r| Some((r.lat?, r.lon?))),
    }
}

/// Format from the file extension. KML, KMZ and GPX state sea-level heights: the launch profile on the
/// GPS heights, or for a flight without them (`wants_launch_ground`) on `launch_ground`.
pub fn export_track(
    flight: &Flight,
    track: &[TelemetryRecord],
    alt_relative: bool,
    launch_ground: Option<f64>,
    output_path: &Path,
) -> Result<(), String> {
    let valid_track = filter_valid_gps(track);
    if valid_track.is_empty() {
        return Err("No valid GPS data in this flight.".to_string());
    }

    let clean_track = remove_spikes(&valid_track);
    let href = HeightRef::for_track(&clean_track, alt_relative, launch_ground);
    let fixes: Vec<Fix> =
        clean_track.iter().zip(href.heights(&clean_track)).map(|(r, h)| Fix { r, h }).collect();
    let mode = href.kml_mode();
    // epsilon 0.5 m: below the GPS's own error, so the simplification adds nothing visible.
    let simplified = simplify_track_dp(&fixes, 0.5);

    let ext = output_path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();

    match ext.as_str() {
        "kmz" => export_kmz(flight, &simplified, mode, output_path),
        "kml" => {
            let kml = build_kml(flight, &simplified, mode);
            std::fs::write(output_path, kml)
                .map_err(|e| format!("Failed to write KML: {}", e))
        }
        "gpx" => {
            let gpx = build_gpx(flight, &simplified);
            std::fs::write(output_path, gpx)
                .map_err(|e| format!("Failed to write GPX: {}", e))
        }
        "csv" => export_csv(flight, &valid_track, output_path),
        _ => Err(format!("Unsupported export format: .{}", ext)),
    }
}

// ── KMZ (zipped KML) ───────────────────────────────────────────────

fn export_kmz(
    flight: &Flight,
    track: &[Fix],
    mode: &str,
    output_path: &Path,
) -> Result<(), String> {
    let kml = build_kml(flight, track, mode);
    let file = std::fs::File::create(output_path)
        .map_err(|e| format!("Failed to create KMZ file: {}", e))?;
    let mut zip = zip::ZipWriter::new(file);
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    zip.start_file("doc.kml", options)
        .map_err(|e| format!("Failed to start KML entry in KMZ: {}", e))?;
    zip.write_all(kml.as_bytes())
        .map_err(|e| format!("Failed to write KML to KMZ: {}", e))?;
    zip.finish()
        .map_err(|e| format!("Failed to finalize KMZ: {}", e))?;
    Ok(())
}

// ── KML ─────────────────────────────────────────────────────────────

fn build_kml(flight: &Flight, track: &[Fix], mode: &str) -> String {
    let name = xml_escape(&flight_name(flight));
    let desc = xml_escape(&flight_description(flight));

    let mut coords = String::new();
    for f in track.iter() {
        if let (Some(lon), Some(lat)) = (f.r.lon, f.r.lat) {
            let alt = f.h;
            if !coords.is_empty() {
                coords.push(' ');
            }
            coords.push_str(&format!("{:.7},{:.7},{:.1}", lon, lat, alt));
        }
    }

    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<kml xmlns="http://www.opengis.net/kml/2.2">
  <Document>
    <name>{name}</name>
    <description>{desc}</description>
    <Style id="flightPath">
      <LineStyle>
        <color>ff0080ff</color>
        <width>3</width>
      </LineStyle>
    </Style>
    <Placemark>
      <name>Flight Track</name>
      <styleUrl>#flightPath</styleUrl>
      <LineString>
        <altitudeMode>{mode}</altitudeMode>
        <coordinates>{coords}</coordinates>
      </LineString>
    </Placemark>
  </Document>
</kml>
"#
    )
}

// ── GPX ─────────────────────────────────────────────────────────────

fn build_gpx(flight: &Flight, track: &[Fix]) -> String {
    let name = xml_escape(&flight_name(flight));
    let flight_start = flight.start_time;

    let mut trkpts = String::new();
    for f in track.iter() {
        let r = f.r;
        if let (Some(lat), Some(lon)) = (r.lat, r.lon) {
            let time = flight_start + Duration::milliseconds(r.timestamp_ms);
            let time_str = time.format("%Y-%m-%dT%H:%M:%S%.3fZ");
            trkpts.push_str(&format!(
                "      <trkpt lat=\"{:.7}\" lon=\"{:.7}\">\n",
                lat, lon
            ));
            let alt = f.h;
            trkpts.push_str(&format!("        <ele>{:.1}</ele>\n", alt));
            trkpts.push_str(&format!("        <time>{}</time>\n", time_str));
            if let Some(spd) = r.speed_ms {
                trkpts.push_str(&format!(
                    "        <extensions><speed>{:.2}</speed></extensions>\n",
                    spd
                ));
            }
            trkpts.push_str("      </trkpt>\n");
        }
    }

    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<gpx version="1.1" creator="KiteGC"
     xmlns="http://www.topografix.com/GPX/1/1">
  <metadata>
    <name>{name}</name>
    <time>{time}</time>
  </metadata>
  <trk>
    <name>{name}</name>
    <trkseg>
{trkpts}    </trkseg>
  </trk>
</gpx>
"#,
        time = flight_start.format("%Y-%m-%dT%H:%M:%S%.3fZ"),
    )
}

// ── CSV ─────────────────────────────────────────────────────────────

fn export_csv(
    flight: &Flight,
    track: &[&TelemetryRecord],
    output_path: &Path,
) -> Result<(), String> {
    let mut wtr = csv::Writer::from_path(output_path)
        .map_err(|e| format!("Failed to create CSV: {}", e))?;

    wtr.write_record([
        "timestamp_ms",
        "time_utc",
        "lat",
        "lon",
        "alt_m",
        "baro_alt_m",
        "nav_lat",
        "nav_lon",
        "nav_alt_m",
        "speed_ms",
        "heading",
        "vario_ms",
        "roll",
        "pitch",
        "yaw",
        "voltage",
        "current_a",
        "mah_drawn",
        "rssi",
        "link_quality",
        "fix_type",
        "num_sat",
        "gps_hdop",
    ])
    .map_err(|e| format!("CSV header error: {}", e))?;

    let flight_start = flight.start_time;

    for r in track {
        let time = flight_start + Duration::milliseconds(r.timestamp_ms);
        wtr.write_record(&[
            r.timestamp_ms.to_string(),
            time.format("%Y-%m-%dT%H:%M:%S%.3fZ").to_string(),
            opt_f64(r.lat),
            opt_f64(r.lon),
            opt_f64(r.alt_m),
            opt_f64(r.baro_alt_m),
            opt_f64(r.nav_lat),
            opt_f64(r.nav_lon),
            opt_f64(r.nav_alt_m),
            opt_f64(r.speed_ms),
            opt_f64(r.heading),
            opt_f64(r.vario_ms),
            opt_f64(r.roll),
            opt_f64(r.pitch),
            opt_f64(r.yaw),
            opt_f64(r.voltage),
            opt_f64(r.current_a),
            r.mah_drawn.map_or(String::new(), |v| v.to_string()),
            r.rssi.map_or(String::new(), |v| v.to_string()),
            r.link_quality.map_or(String::new(), |v| v.to_string()),
            r.fix_type.map_or(String::new(), |v| v.to_string()),
            r.num_sat.map_or(String::new(), |v| v.to_string()),
            opt_f64(r.gps_hdop),
        ])
        .map_err(|e| format!("CSV write error: {}", e))?;
    }

    wtr.flush().map_err(|e| format!("CSV flush error: {}", e))?;
    Ok(())
}

// ── Helpers ─────────────────────────────────────────────────────────

fn flight_name(flight: &Flight) -> String {
    let date = flight.start_time.format("%Y-%m-%d %H:%M");
    let craft = if flight.craft_name.is_empty() {
        "Unknown"
    } else {
        &flight.craft_name
    };
    format!("{} — {}", craft, date)
}

fn flight_description(flight: &Flight) -> String {
    let mut parts = Vec::new();
    if let Some(ref loc) = flight.location_name {
        parts.push(format!("Location: {}", loc));
    }
    if let Some(dur) = flight.duration_sec {
        let m = dur / 60;
        let s = dur % 60;
        parts.push(format!("Duration: {}m {}s", m, s));
    }
    if let Some(alt) = flight.max_alt_m {
        parts.push(format!("Max Alt: {:.0} m", alt));
    }
    if let Some(spd) = flight.max_speed_ms {
        parts.push(format!("Max Speed: {:.1} m/s", spd));
    }
    if let Some(dist) = flight.total_distance_m {
        parts.push(format!("Total Distance: {:.0} m", dist));
    }
    parts.join("\n")
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

fn opt_f64(v: Option<f64>) -> String {
    v.map_or(String::new(), |f| format!("{:.6}", f))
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
        let refs: Vec<&TelemetryRecord> = track.iter().collect();
        let h = HeightRef::for_track(&refs, relative, ground);
        (h, h.heights(&refs))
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
        assert_eq!(h.kml_mode(), "absolute");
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
        assert_eq!(h.kml_mode(), "relativeToGround");
    }

    #[test]
    fn a_relative_flight_stands_on_the_terrain_of_its_launch_point() {
        let track = [rec(0.0, Some(0.0), Some(0.0)), rec(1.0, Some(25.0), Some(24.0)), rec(2.0, Some(31.0), None)];
        let (h, out) = written(&track, true, Some(412.5));
        assert_eq!(h, HeightRef::Anchored(412.5));
        // Without a profile the GPS height of such a flight is a launch height too.
        assert_eq!(out, [412.5, 436.5, 443.5]);
        assert_eq!(h.kml_mode(), "absolute");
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
}
