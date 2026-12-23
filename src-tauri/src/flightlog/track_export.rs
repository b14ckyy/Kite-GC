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

#[derive(Debug, Clone, Copy, PartialEq)]
enum HeightRef {
    /// Mean sea level: a record's GPS height; one without it gets the launch profile plus this shift.
    /// Not the profile throughout: baro scale error puts a climb of 2 km some 50 m off at either end.
    Msl(f64),
    /// Mean sea level for a flight without one: launch heights on this terrain height of the launch point.
    Anchored(f64),
    /// The launch point: no sea-level height and no terrain height to stand on.
    Launch,
}

impl HeightRef {
    /// `launch_ground` = terrain height at `launch_point`, for a flight without sea-level heights.
    fn for_track(track: &[&TelemetryRecord], relative: bool, launch_ground: Option<f64>) -> Self {
        if !has_sea_level(track, relative) {
            return launch_ground.map_or(HeightRef::Launch, HeightRef::Anchored);
        }
        let mut shifts: Vec<f64> = track
            .iter()
            .filter_map(|r| Some(gps_alt(r)? - launch_alt(r)?))
            .filter(|d| d.is_finite())
            .collect();
        shifts.sort_by(|a, b| a.total_cmp(b));
        // The median: one bad GPS sample does not move the records that fall back to the profile.
        HeightRef::Msl(shifts.get(shifts.len() / 2).copied().unwrap_or(0.0))
    }

    fn of(self, r: &TelemetryRecord) -> f64 {
        match self {
            HeightRef::Msl(shift) => gps_alt(r).or(launch_alt(r).map(|h| h + shift)).unwrap_or(shift),
            HeightRef::Anchored(ground) => launch_alt(r).or(gps_alt(r)).unwrap_or(0.0) + ground,
            HeightRef::Launch => launch_alt(r).or(gps_alt(r)).unwrap_or(0.0),
        }
    }

    fn kml_mode(self) -> &'static str {
        match self {
            HeightRef::Msl(_) | HeightRef::Anchored(_) => "absolute",
            // Google Earth reads this as "above the ground below each point": only for a track without sea level.
            HeightRef::Launch => "relativeToGround",
        }
    }
}

/// Ramer-Douglas-Peucker in 3D on the written heights (`h.of`), so `epsilon` bounds the error of the exported track.
fn simplify_track_dp<'a>(track: &[&'a TelemetryRecord], epsilon: f64, h: HeightRef) -> Vec<&'a TelemetryRecord> {
    if track.len() <= 2 {
        return track.to_vec();
    }
    dp_recurse(track, epsilon, h)
}

fn dp_recurse<'a>(track: &[&'a TelemetryRecord], epsilon: f64, h: HeightRef) -> Vec<&'a TelemetryRecord> {
    if track.len() <= 2 {
        return track.to_vec();
    }
    let first = track.first().unwrap();
    let last = track.last().unwrap();

    let (lat0, lon0) = (first.lat.unwrap_or(0.0), first.lon.unwrap_or(0.0));
    let (lat1, lon1) = (last.lat.unwrap_or(0.0), last.lon.unwrap_or(0.0));
    let alt0 = h.of(first);
    let alt1 = h.of(last);

    let mut max_dist = 0.0f64;
    let mut max_idx = 0usize;

    for (offset, r) in track[1..track.len() - 1].iter().enumerate() {
        let lat = r.lat.unwrap_or(0.0);
        let lon = r.lon.unwrap_or(0.0);
        let alt = h.of(r);
        let d = point_to_line_distance_3d(
            lat, lon, alt, lat0, lon0, alt0, lat1, lon1, alt1,
        );
        if d > max_dist {
            max_dist = d;
            max_idx = offset + 1;
        }
    }

    if max_dist > epsilon {
        let mut left = dp_recurse(&track[..=max_idx], epsilon, h);
        let right = dp_recurse(&track[max_idx..], epsilon, h);
        left.pop(); // remove duplicate at split point
        left.extend(right);
        left
    } else {
        vec![*first, *last]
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

/// Format from the file extension. KML, KMZ and GPX state sea-level heights: the GPS heights, or for a
/// flight without them (`wants_launch_ground`) its launch heights on `launch_ground`.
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
    let h = HeightRef::for_track(&clean_track, alt_relative, launch_ground);
    // epsilon 0.5 m: removes horizontal GPS jitter; whole-metre GPS heights keep their 1 m steps.
    let simplified = simplify_track_dp(&clean_track, 0.5, h);

    let ext = output_path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();

    match ext.as_str() {
        "kmz" => export_kmz(flight, &simplified, h, output_path),
        "kml" => {
            let kml = build_kml(flight, &simplified, h);
            std::fs::write(output_path, kml)
                .map_err(|e| format!("Failed to write KML: {}", e))
        }
        "gpx" => {
            let gpx = build_gpx(flight, &simplified, h);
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
    track: &[&TelemetryRecord],
    h: HeightRef,
    output_path: &Path,
) -> Result<(), String> {
    let kml = build_kml(flight, track, h);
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

fn build_kml(flight: &Flight, track: &[&TelemetryRecord], h: HeightRef) -> String {
    let name = xml_escape(&flight_name(flight));
    let desc = xml_escape(&flight_description(flight));
    let mode = h.kml_mode();

    let mut coords = String::new();
    for r in track.iter() {
        if let (Some(lon), Some(lat)) = (r.lon, r.lat) {
            let alt = h.of(r);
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

fn build_gpx(flight: &Flight, track: &[&TelemetryRecord], h: HeightRef) -> String {
    let name = xml_escape(&flight_name(flight));
    let flight_start = flight.start_time;

    let mut trkpts = String::new();
    for r in track.iter() {
        if let (Some(lat), Some(lon)) = (r.lat, r.lon) {
            let time = flight_start + Duration::milliseconds(r.timestamp_ms);
            let time_str = time.format("%Y-%m-%dT%H:%M:%S%.3fZ");
            trkpts.push_str(&format!(
                "      <trkpt lat=\"{:.7}\" lon=\"{:.7}\">\n",
                lat, lon
            ));
            let alt = h.of(r);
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

    /// `gps` = GPS altitude, `rel` = baro altitude above the launch point.
    fn rec(gps: Option<f64>, rel: Option<f64>) -> TelemetryRecord {
        serde_json::from_value(json!({
            "id": 0, "flight_id": 0, "timestamp_ms": 0, "lat": 50.0, "lon": 8.0, "alt_m": gps, "baro_alt_m": rel,
        }))
        .expect("a telemetry record")
    }

    fn height_ref(track: &[TelemetryRecord], relative: bool) -> HeightRef {
        HeightRef::for_track(&track.iter().collect::<Vec<_>>(), relative, None)
    }

    #[test]
    fn a_sea_level_flight_exports_its_gps_heights() {
        let track = [rec(Some(300.0), Some(0.0)), rec(Some(311.0), Some(10.0)), rec(Some(329.0), Some(30.0))];
        let h = height_ref(&track, false);
        assert_eq!(h.of(&track[1]), 311.0);
        assert_eq!(h.kml_mode(), "absolute");
    }

    #[test]
    fn a_record_without_gps_height_gets_the_profile_plus_the_median_shift() {
        // One GPS outlier among five pairs must not move the shift.
        let track = [
            rec(Some(300.0), Some(0.0)),
            rec(Some(311.0), Some(10.0)),
            rec(Some(900.0), Some(20.0)),
            rec(Some(329.0), Some(30.0)),
            rec(Some(340.0), Some(40.0)),
            rec(None, Some(50.0)),
        ];
        let h = height_ref(&track, false);
        assert_eq!(h, HeightRef::Msl(300.0));
        assert_eq!(h.of(&track[5]), 350.0);
    }

    #[test]
    fn a_relative_flight_stays_on_launch_heights() {
        let track = [rec(Some(0.0), Some(0.0)), rec(Some(25.0), Some(24.0))];
        let h = height_ref(&track, true);
        assert_eq!(h, HeightRef::Launch);
        assert_eq!(h.of(&track[1]), 24.0);
        assert_eq!(h.kml_mode(), "relativeToGround");
    }

    #[test]
    fn a_relative_flight_stands_on_the_terrain_of_its_launch_point() {
        let track = [rec(Some(0.0), Some(0.0)), rec(Some(25.0), Some(24.0)), rec(Some(31.0), None)];
        let refs: Vec<&TelemetryRecord> = track.iter().collect();
        let h = HeightRef::for_track(&refs, true, Some(412.5));
        assert_eq!(h, HeightRef::Anchored(412.5));
        assert_eq!(h.of(&track[1]), 436.5);
        // Without a profile the GPS height of such a flight is a launch height too.
        assert_eq!(h.of(&track[2]), 443.5);
        assert_eq!(h.kml_mode(), "absolute");
        // The terrain height is for flights without sea level only.
        assert_eq!(HeightRef::for_track(&refs, false, Some(412.5)), HeightRef::Msl(1.0));
        assert!(wants_launch_ground(&track, true) && !wants_launch_ground(&track, false));
    }

    #[test]
    fn a_track_of_gps_heights_alone_is_sea_level() {
        let track = [rec(Some(412.0), None), rec(Some(430.5), None)];
        let h = height_ref(&track, false);
        assert_eq!(h, HeightRef::Msl(0.0));
        assert_eq!(h.of(&track[1]), 430.5);
    }

    #[test]
    fn without_a_gps_height_there_is_no_sea_level() {
        let track = [rec(None, Some(0.0)), rec(None, Some(12.0))];
        assert_eq!(height_ref(&track, false), HeightRef::Launch);
        // 0.0 throughout is the placeholder of a link that never delivered a GPS height.
        let zeros = [rec(Some(0.0), Some(0.0)), rec(Some(0.0), Some(12.0))];
        let refs: Vec<&TelemetryRecord> = zeros.iter().collect();
        assert_eq!(HeightRef::for_track(&refs, false, None), HeightRef::Launch);
        let h = HeightRef::for_track(&refs, false, Some(200.0));
        assert_eq!(h, HeightRef::Anchored(200.0));
        assert_eq!(h.of(&zeros[1]), 212.0);
    }

    #[test]
    fn a_placeholder_among_gps_heights_falls_back_to_the_profile() {
        let track = [rec(Some(0.0), Some(0.0)), rec(Some(310.0), Some(10.0)), rec(Some(320.0), Some(20.0))];
        let h = height_ref(&track, false);
        assert_eq!(h, HeightRef::Msl(300.0));
        assert_eq!(h.of(&track[0]), 300.0);
        assert_eq!(h.of(&track[2]), 320.0);
    }

    #[test]
    fn a_record_without_profile_takes_its_gps_height() {
        let track = [rec(Some(300.0), Some(0.0)), rec(Some(350.0), None)];
        let h = height_ref(&track, false);
        assert_eq!(h, HeightRef::Msl(300.0));
        assert_eq!(h.of(&track[1]), 350.0);
    }
}
