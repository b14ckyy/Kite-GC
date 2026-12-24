// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// Track export — KMZ, KML, GPX, CSV export for flight tracks

use std::io::Write;
use std::path::Path;

use chrono::Duration;

use super::track_height::{has_valid_gps, track_heights, HeightRef};
use super::types::{Flight, TelemetryRecord};

fn kml_mode(href: HeightRef) -> &'static str {
    match href {
        HeightRef::Msl | HeightRef::Anchored(_) => "absolute",
        // Google Earth reads this as "above the ground below each point": only for a track without sea level.
        HeightRef::Launch => "relativeToGround",
    }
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

/// Faster than this from the last kept point is no flight (540 km/h).
const MAX_SPEED_MS: f64 = 150.0;
/// A far-off point is a jump (a continued session's timeline leaves the link gap out), not a spike, when the
/// track stays within flyable reach of it this long. Time, not rows: one GPS sample is repeated in every
/// attitude row until the next.
const JUMP_CONFIRM_MS: i64 = 2000;

fn implied_speed(a: &TelemetryRecord, b: &TelemetryRecord) -> f64 {
    let dt_s = (b.timestamp_ms - a.timestamp_ms).max(1) as f64 / 1000.0;
    let dist = haversine_m(a.lat.unwrap_or(0.0), a.lon.unwrap_or(0.0), b.lat.unwrap_or(0.0), b.lon.unwrap_or(0.0));
    dist / dt_s
}

/// A point with less than `JUMP_CONFIRM_MS` of track after it is never confirmed.
fn carries_on(from: &[Fix]) -> bool {
    let t0 = from[0].r.timestamp_ms;
    let Some(n) = from.iter().position(|f| f.r.timestamp_ms - t0 >= JUMP_CONFIRM_MS) else { return false };
    from[1..=n].iter().all(|f| implied_speed(from[0].r, f.r) <= MAX_SPEED_MS)
}

/// Drops points that lie an unflyable distance from the last kept one, unless the track carries on from there.
fn remove_spikes<'a>(track: &[Fix<'a>]) -> Vec<Fix<'a>> {
    if track.len() <= 2 {
        return track.to_vec();
    }
    let mut result: Vec<Fix<'a>> = Vec::with_capacity(track.len());
    result.push(track[0]);

    for (i, &cur) in track.iter().enumerate().skip(1) {
        let prev = result.last().unwrap().r;
        if implied_speed(prev, cur.r) <= MAX_SPEED_MS || carries_on(&track[i..]) {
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

/// The fixes with the `track_height` heights, taken over the whole track before the position filter
/// (`launch_ground` as there), and the KML height mode that goes with them.
fn valid_fixes(
    track: &[TelemetryRecord],
    alt_relative: bool,
    launch_ground: Option<f64>,
) -> Result<(Vec<Fix<'_>>, &'static str), String> {
    let (href, heights) = track_heights(track, alt_relative, launch_ground);
    let valid: Vec<Fix> = track
        .iter()
        .zip(heights)
        .filter(|(r, _)| has_valid_gps(r))
        .map(|(r, h)| Fix { r, h })
        .collect();
    if valid.is_empty() {
        return Err("No valid GPS data in this flight.".to_string());
    }
    Ok((valid, kml_mode(href)))
}

/// Spikes removed, then simplified at 0.5 m: below the GPS's own error, so it adds nothing visible.
fn simplified_track<'a>(valid: &[Fix<'a>]) -> Vec<Fix<'a>> {
    simplify_track_dp(&remove_spikes(valid), 0.5)
}

/// The KML text the file export writes, for the map layers.
pub fn track_kml(
    flight: &Flight,
    track: &[TelemetryRecord],
    alt_relative: bool,
    launch_ground: Option<f64>,
) -> Result<String, String> {
    let (valid, mode) = valid_fixes(track, alt_relative, launch_ground)?;
    Ok(build_kml(flight, &simplified_track(&valid), mode))
}

/// Format from the file extension. KML, KMZ and GPX write the heights of `valid_fixes`.
pub fn export_track(
    flight: &Flight,
    track: &[TelemetryRecord],
    alt_relative: bool,
    launch_ground: Option<f64>,
    output_path: &Path,
) -> Result<(), String> {
    let (valid, mode) = valid_fixes(track, alt_relative, launch_ground)?;
    let simplified = simplified_track(&valid);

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
        "csv" => export_csv(flight, &valid.iter().map(|f| f.r).collect::<Vec<_>>(), output_path),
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

    /// Record `i` at `i` seconds, with a whole-metre GPS height and a baro profile reading 5 % short.
    fn rec(i: i64, pos: Option<(f64, f64)>) -> TelemetryRecord {
        let t = i as f64;
        serde_json::from_value(json!({
            "id": i, "flight_id": 0, "timestamp_ms": i * 1000,
            "lat": pos.map(|p| p.0), "lon": pos.map(|p| p.1),
            "alt_m": (300.0 + 2.0 * t).round(), "baro_alt_m": 1.9 * t,
        }))
        .expect("a telemetry record")
    }

    /// `(lat, ele)` of every `<trkpt>`, as written.
    fn gpx_points(gpx: &str) -> Vec<(String, String)> {
        gpx.split("<trkpt lat=\"")
            .skip(1)
            .map(|p| {
                let lat = p.split('"').next().unwrap_or_default().to_string();
                let ele = p.split("<ele>").nth(1).and_then(|e| e.split("</ele>").next()).unwrap_or_default();
                (lat, ele.to_string())
            })
            .collect()
    }

    #[test]
    fn kml_mode_follows_the_reference() {
        assert_eq!(kml_mode(HeightRef::Msl), "absolute");
        assert_eq!(kml_mode(HeightRef::Anchored(412.5)), "absolute");
        assert_eq!(kml_mode(HeightRef::Launch), "relativeToGround");
    }

    #[test]
    fn a_jump_the_track_carries_on_from_is_kept_and_a_spike_is_not() {
        // Four rows a second, 11 m/s northwards; from row 40 on 5.5 km further (a link gap the timeline leaves
        // out). Row 20 is a spike of one row, rows 60..=63 are one bad GPS sample held by four rows.
        let spike = |k: i64| k == 20 || (60..=63).contains(&k);
        let track: Vec<TelemetryRecord> = (0..80)
            .map(|k| {
                let lat = 50.0 + k as f64 * 2.5e-5 + if k >= 40 { 0.05 } else { 0.0 };
                let mut r = rec(k, Some(if spike(k) { (51.0, 8.0) } else { (lat, 8.0) }));
                r.timestamp_ms = k * 250;
                r
            })
            .collect();
        let fixes: Vec<Fix> = track.iter().map(|r| Fix { r, h: 0.0 }).collect();
        let kept: Vec<i64> = remove_spikes(&fixes).iter().map(|f| f.r.timestamp_ms / 250).collect();
        let want: Vec<i64> = (0..80).filter(|k| !spike(*k)).collect();
        assert_eq!(kept, want);

        // Less than the confirmation time of track after the jump: it stays out.
        assert_eq!(remove_spikes(&fixes[..44]).len(), 39);
    }

    #[test]
    fn the_layer_parser_reads_the_track_kml_on_sea_level_heights() {
        use crate::map_layers::{parse, AltRef, Geometry};
        let track: Vec<TelemetryRecord> =
            (0..8).map(|i| rec(i, Some((50.0 + i as f64 * 1e-4, if i % 2 == 0 { 8.0 } else { 8.0002 })))).collect();
        let flight: Flight = serde_json::from_value(json!({
            "id": 0, "start_time": "2026-01-01T00:00:00Z", "source": "live", "craft_name": "Wing",
            "fc_variant": "INAV", "fc_version": "8.0.0", "board_id": "", "platform_type": 1, "protocol": "MSP",
        }))
        .expect("a flight");
        let kml = track_kml(&flight, &track, false, None).expect("the KML");
        let doc = parse("track.kml", kml.as_bytes()).expect("a layer document");
        assert_eq!(doc.shapes.len(), 1);
        assert_eq!(doc.shapes[0].alt, AltRef::Msl);
        let Geometry::Line { pts } = &doc.shapes[0].geom else { panic!("the track is a line") };
        assert!(pts.len() >= 4, "{} vertices", pts.len());
        assert!((pts[0][2] - 300.0).abs() < 5.0, "first height {}", pts[0][2]);
    }

    #[test]
    fn the_export_writes_the_heights_of_the_whole_track() {
        // A zig-zag the simplification keeps; row 5 has no position, row 10 is a position spike. Both read 4 m
        // high on GPS, so whether they count moves the heights of their neighbours.
        let mut track: Vec<TelemetryRecord> = (0..20)
            .map(|i| match i {
                5 => rec(i, None),
                10 => rec(i, Some((51.0, 8.0))),
                _ => rec(i, Some((50.0 + i as f64 * 1e-4, if i % 2 == 0 { 8.0 } else { 8.0002 }))),
            })
            .collect();
        for i in [5, 10] {
            track[i].alt_m = track[i].alt_m.map(|a| a + 4.0);
        }
        let (_, heights) = track_heights(&track, false, None);
        let flight: Flight = serde_json::from_value(json!({
            "id": 0, "start_time": "2026-01-01T00:00:00Z", "source": "live", "craft_name": "Wing",
            "fc_variant": "INAV", "fc_version": "8.0.0", "board_id": "", "platform_type": 1, "protocol": "MSP",
        }))
        .expect("a flight");
        let path = std::env::temp_dir().join(format!("kite-track-export-test-{}.gpx", std::process::id()));
        export_track(&flight, &track, false, None, &path).expect("the export");
        let gpx = std::fs::read_to_string(&path).expect("the exported file");
        let _ = std::fs::remove_file(&path);

        let points = gpx_points(&gpx);
        assert!(points.len() >= 15, "{} points written", points.len());
        for (lat, ele) in points {
            let i = track
                .iter()
                .position(|r| r.lat.map(|l| format!("{l:.7}")).as_deref() == Some(lat.as_str()))
                .expect("every written point is a track record");
            assert_ne!(i, 10, "the spike is written");
            assert_eq!(ele, format!("{:.1}", heights[i]), "record {i}");
        }
    }
}
