// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// Track export — KMZ, KML, GPX, CSV export for flight tracks. The KML layers are built in `track_kml.rs`.

use std::io::Write;
use std::path::Path;

use chrono::Duration;

use super::track_height::{has_valid_gps, track_heights, HeightRef};
use super::track_kml::{self, KmlExtras, KmlPoint, Units};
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
pub(super) struct Fix<'a> {
    pub r: &'a TelemetryRecord,
    pub h: f64,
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
pub(super) fn haversine_m(lat1: f64, lon1: f64, lat2: f64, lon2: f64) -> f64 {
    let r = 6_371_000.0;
    let dlat = (lat2 - lat1).to_radians();
    let dlon = (lon2 - lon1).to_radians();
    let a = (dlat / 2.0).sin().powi(2)
        + lat1.to_radians().cos() * lat2.to_radians().cos() * (dlon / 2.0).sin().powi(2);
    r * 2.0 * a.sqrt().asin()
}

/// The fixes with the `track_height` heights, taken over the whole track before the position filter
/// (`launch_ground` as there), and their reference.
fn valid_fixes(
    track: &[TelemetryRecord],
    alt_relative: bool,
    launch_ground: Option<f64>,
) -> Result<(Vec<Fix<'_>>, HeightRef), String> {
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
    Ok((valid, href))
}

/// Spikes removed, then simplified at 0.5 m: below the GPS's own error, so it adds nothing visible.
fn simplified_track<'a>(valid: &[Fix<'a>]) -> Vec<Fix<'a>> {
    simplify_track_dp(&remove_spikes(valid), 0.5)
}

/// Where the KML pieces end, for the terrain lookup of the AGL layer; empty for heights not on sea level.
pub fn kml_ground_points(track: &[TelemetryRecord], alt_relative: bool, launch_ground: Option<f64>) -> Vec<(f64, f64)> {
    let Ok((valid, href)) = valid_fixes(track, alt_relative, launch_ground) else { return Vec::new() };
    if href == HeightRef::Launch {
        return Vec::new();
    }
    track_kml::kept_fixes(&remove_spikes(&valid))
        .iter()
        .map(|f| (f.r.lat.unwrap_or(0.0), f.r.lon.unwrap_or(0.0)))
        .collect()
}

/// `ground`: terrain at `kml_ground_points`, index-aligned; anything else leaves the AGL layer out.
fn layered_kml(
    flight: &Flight,
    valid: &[Fix],
    href: HeightRef,
    extras: &KmlExtras,
    ground: &[Option<f64>],
) -> String {
    let kept = track_kml::kept_fixes(&remove_spikes(valid));
    let terrain = if href == HeightRef::Launch { None } else { track_kml::fill_ground(&kept, ground) };
    let points: Vec<KmlPoint> = kept
        .iter()
        .enumerate()
        .map(|(i, f)| KmlPoint { r: f.r, h: f.h, agl: terrain.as_ref().map(|t| f.h - t[i]) })
        .collect();
    // The plain line keeps the export's own simplification (0.5 m), finer than the pieces on a long flight.
    let line: Vec<KmlPoint> = simplified_track(valid).iter().map(|f| KmlPoint { r: f.r, h: f.h, agl: None }).collect();
    let records: Vec<&TelemetryRecord> = valid.iter().map(|f| f.r).collect();
    track_kml::build_kml(flight, &records, &points, &line, kml_mode(href), href, extras)
}

/// The KML text the file export writes, for the map layers.
pub fn track_kml(
    flight: &Flight,
    track: &[TelemetryRecord],
    alt_relative: bool,
    launch_ground: Option<f64>,
    extras: &KmlExtras,
    ground: &[Option<f64>],
) -> Result<String, String> {
    let (valid, href) = valid_fixes(track, alt_relative, launch_ground)?;
    Ok(layered_kml(flight, &valid, href, extras, ground))
}

/// Format from the file extension. KML, KMZ and GPX write the heights of `valid_fixes`; `extras` and
/// `ground` count for KML and KMZ only.
pub fn export_track(
    flight: &Flight,
    track: &[TelemetryRecord],
    alt_relative: bool,
    launch_ground: Option<f64>,
    extras: &KmlExtras,
    ground: &[Option<f64>],
    output_path: &Path,
) -> Result<(), String> {
    let (valid, href) = valid_fixes(track, alt_relative, launch_ground)?;

    let ext = output_path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();

    match ext.as_str() {
        "kmz" => export_kmz(&layered_kml(flight, &valid, href, extras, ground), output_path),
        "kml" => {
            let kml = layered_kml(flight, &valid, href, extras, ground);
            std::fs::write(output_path, kml)
                .map_err(|e| format!("Failed to write KML: {}", e))
        }
        "gpx" => {
            let gpx = build_gpx(flight, &simplified_track(&valid));
            std::fs::write(output_path, gpx)
                .map_err(|e| format!("Failed to write GPX: {}", e))
        }
        "csv" => export_csv(flight, &valid.iter().map(|f| f.r).collect::<Vec<_>>(), output_path),
        _ => Err(format!("Unsupported export format: .{}", ext)),
    }
}

// ── KMZ (zipped KML) ───────────────────────────────────────────────

fn export_kmz(kml: &str, output_path: &Path) -> Result<(), String> {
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

pub(super) fn flight_name(flight: &Flight) -> String {
    let date = flight.start_time.format("%Y-%m-%d %H:%M");
    let craft = if flight.craft_name.is_empty() {
        "Unknown"
    } else {
        &flight.craft_name
    };
    format!("{} — {}", craft, date)
}

pub(super) fn flight_description(flight: &Flight, units: &Units) -> String {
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
        parts.push(format!("Max Alt: {:.0} {}", alt * units.altitude.factor, units.altitude.label));
    }
    if let Some(spd) = flight.max_speed_ms {
        parts.push(format!("Max Speed: {:.1} {}", spd * units.speed.factor, units.speed.label));
    }
    if let Some(dist) = flight.total_distance_m {
        let long = &units.distance_long;
        if dist * long.factor >= 1.0 {
            parts.push(format!("Total Distance: {:.2} {}", dist * long.factor, long.label));
        } else {
            parts.push(format!("Total Distance: {:.0} {}", dist * units.distance.factor, units.distance.label));
        }
    }
    parts.join("\n")
}

pub(super) fn xml_escape(s: &str) -> String {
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

    fn flight() -> Flight {
        serde_json::from_value(json!({
            "id": 0, "start_time": "2026-01-01T00:00:00Z", "source": "live", "craft_name": "Wing",
            "fc_variant": "INAV", "fc_version": "8.0.0", "board_id": "", "platform_type": 1, "protocol": "MSP",
        }))
        .expect("a flight")
    }

    #[test]
    fn the_layer_parser_reads_the_track_kml_on_sea_level_heights() {
        use crate::map_layers::{parse, AltRef, Geometry};
        let track: Vec<TelemetryRecord> =
            (0..8).map(|i| rec(i, Some((50.0 + i as f64 * 1e-4, if i % 2 == 0 { 8.0 } else { 8.0002 })))).collect();
        let kml = track_kml(&flight(), &track, false, None, &KmlExtras::default(), &[]).expect("the KML");
        assert!(kml.lines().nth(1).is_some_and(|l| l.contains("flightlog2kml by Jonathan Hudson")), "credit line");
        let doc = parse("track.kml", kml.as_bytes()).expect("a layer document");
        // No speed, signal or terrain in this track: the plain line, flight mode and altitude, one piece per kept fix.
        let folders: Vec<(&str, bool)> = doc.folders[1..].iter().map(|f| (f.name.as_str(), f.visible)).collect();
        assert_eq!(folders, [("Track", true), ("Flight mode", false), ("Altitude", false)]);
        assert_eq!(doc.shapes.len(), 1 + 2 * 7);
        assert!(doc.shapes.iter().all(|s| s.alt == AltRef::Msl));
        let Geometry::Line { pts } = &doc.shapes[0].geom else { panic!("the track is a line") };
        assert_eq!(pts.len(), 8);
        assert!((pts[0][2] - 300.0).abs() < 5.0, "first height {}", pts[0][2]);
        assert_eq!(doc.styles[doc.shapes[0].style as usize].line, None, "the track line has no colour");
        let Geometry::Line { pts: piece } = &doc.shapes[1].geom else { panic!("a piece is a line") };
        assert_eq!(piece.len(), 2);
        assert!(doc.shapes[1].text.contains("Flight mode: N/A"), "{}", doc.shapes[1].text);
    }

    /// `minutes` at 10 Hz and 20 m/s northwards, climbing to 100 m, with speed, LQ and battery.
    fn flown(minutes: i64) -> Vec<TelemetryRecord> {
        (0..minutes * 600)
            .map(|i| {
                let mut r = rec(0, Some((50.0 + i as f64 * 2.0 / 111_195.0, 8.0)));
                r.timestamp_ms = i * 100;
                r.alt_m = Some(400.0 + (i as f64 / 50.0).min(100.0));
                r.baro_alt_m = Some((i as f64 / 50.0).min(100.0));
                r.speed_ms = Some(20.0);
                r.link_quality = Some(100 - (i / 600 % 50) as u8);
                r.voltage = Some(16.4 - i as f64 * 1e-4);
                r.current_a = Some(12.5);
                r.mode_primary = Some(if i < 600 { "angle" } else { "cruise" }.to_string());
                r
            })
            .collect()
    }

    fn extras(mission: bool) -> KmlExtras {
        let mut x: KmlExtras = serde_json::from_value(json!({
            "modes": {
                "angle": { "label": "Angle", "color": "#59aa29" },
                "cruise": { "label": "Cruise", "color": "#ff8c00" },
                "": { "label": "N/A", "color": "#808080" },
            },
            "warnAltitudeM": 120.0,
            "units": {
                "altitude": { "factor": 3.280839895, "label": "ft" },
                "speed": { "factor": 3.6, "label": "km/h" },
                "distance": { "factor": 3.280839895, "label": "ft" },
                "distanceLong": { "factor": 0.000621371, "label": "mi" },
            },
            "mission": {
                "name": "Survey & back", "heights": "msl", "color": "#00e0ff",
                "points": [
                    { "lat": 50.0, "lon": 8.0, "height": 450.0, "label": "WP 1", "rows": [["Type", "Waypoint"], ["Altitude", "164.0 ft REL"]] },
                    { "lat": 50.01, "lon": 8.0, "height": 450.0, "label": "WP 2", "rows": [["Type", "Land"]] },
                ],
                "paths": [[{ "lat": 50.0, "lon": 8.0, "height": 450.0 }, { "lat": 50.01, "lon": 8.0, "height": 450.0 }]],
            },
        }))
        .expect("the frontend's payload");
        if !mission {
            x.mission = None;
        }
        x
    }

    fn flat_ground(track: &[TelemetryRecord]) -> Vec<Option<f64>> {
        kml_ground_points(track, false, Some(400.0)).iter().map(|_| Some(400.0)).collect()
    }

    #[test]
    fn the_full_export_reads_back_with_its_folders_switched_as_written() {
        use crate::map_layers::{parse, AltRef, Geometry};
        let track = flown(2);
        let kml = track_kml(&flight(), &track, false, Some(400.0), &extras(true), &flat_ground(&track)).expect("the KML");
        let doc = parse("track.kml", kml.as_bytes()).expect("a layer document");
        let folders: Vec<(&str, bool)> = doc.folders[1..].iter().map(|f| (f.name.as_str(), f.visible)).collect();
        assert_eq!(
            folders,
            [
                ("Track", true),
                ("Flight mode", false),
                ("Altitude", false),
                ("AGL", false),
                ("Speed", false),
                ("Signal", false),
                ("Mission", true)
            ]
        );
        let in_folder = |k: u32| doc.shapes.iter().filter(|s| s.folder == k).count();
        assert_eq!(in_folder(1), 1);
        let pieces = in_folder(2);
        assert!(pieces > 100, "{pieces} pieces");
        assert!((3..=6).all(|k| in_folder(k) == pieces));
        // Path and two waypoints, the waypoints on sea-level heights with their drop lines.
        assert_eq!(in_folder(7), 3);
        let wp = doc.shapes.iter().find(|s| s.name == "WP 1").expect("a waypoint");
        assert_eq!((wp.alt, wp.extrude, wp.text.as_str()), (AltRef::Msl, true, "Type: Waypoint\nAltitude: 164.0 ft REL"));
        assert_eq!(wp.geom, Geometry::Point { pos: [8.0, 50.0, 450.0] });

        let piece = &doc.shapes[1 + pieces / 2];
        for want in ["Flight mode: ", "Altitude MSL: ", " ft", "AGL: ", "Ground speed: 72.0 km/h", "LQ: ", "Voltage: ", "Current: 12.5 A"] {
            assert!(piece.text.contains(want), "{want} in {}", piece.text);
        }
        let line = |s: &crate::map_layers::Shape| doc.styles[s.style as usize].line;
        assert_eq!(line(&doc.shapes[0]), None);
        assert_eq!(line(&doc.shapes[1]), Some([0x59, 0xaa, 0x29, 0xff]));
        assert_eq!(line(&doc.shapes[pieces]), Some([0xff, 0x8c, 0x00, 0xff]));
    }

    #[test]
    fn a_run_of_missing_terrain_leaves_the_agl_folder_out() {
        use crate::map_layers::parse;
        let track = flown(1);
        let mut ground = flat_ground(&track);
        ground[10] = None;
        ground[11] = None;
        let kml = track_kml(&flight(), &track, false, Some(400.0), &extras(false), &ground).expect("the KML");
        let doc = parse("track.kml", kml.as_bytes()).expect("a layer document");
        let names: Vec<&str> = doc.folders[1..].iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["Track", "Flight mode", "Altitude", "Speed", "Signal"]);
        // A single gap is bridged.
        ground[11] = Some(400.0);
        let kml = track_kml(&flight(), &track, false, Some(400.0), &extras(false), &ground).expect("the KML");
        assert!(kml.contains("<name>AGL</name>"));
        // Launch-relative heights have no sea level to subtract the terrain from.
        assert!(kml_ground_points(&track, true, None).is_empty());
    }

    #[test]
    fn an_hour_at_ten_hertz_stays_within_the_piece_cap() {
        use crate::map_layers::parse;
        let track = flown(60);
        let ground = flat_ground(&track);
        let dir = std::env::temp_dir();
        let (kml_path, kmz_path) = (
            dir.join(format!("kite-track-cap-{}.kml", std::process::id())),
            dir.join(format!("kite-track-cap-{}.kmz", std::process::id())),
        );
        for p in [&kml_path, &kmz_path] {
            export_track(&flight(), &track, false, Some(400.0), &extras(true), &ground, p).expect("the export");
        }
        let (kml_bytes, kmz_bytes) = (std::fs::metadata(&kml_path).unwrap().len(), std::fs::metadata(&kmz_path).unwrap().len());
        let doc = parse("cap.kmz", &std::fs::read(&kmz_path).unwrap()).expect("the KMZ reads back");
        let _ = std::fs::remove_file(&kml_path);
        let _ = std::fs::remove_file(&kmz_path);
        let pieces = doc.shapes.iter().filter(|s| s.folder == 2).count();
        println!(
            "{} records -> {pieces} pieces per layer, {} shapes, KML {kml_bytes} bytes, KMZ {kmz_bytes} bytes",
            track.len(),
            doc.shapes.len()
        );
        assert!(pieces <= track_kml::MAX_PIECES && pieces > track_kml::MAX_PIECES * 8 / 10, "{pieces}");
        assert!(doc.shapes.len() <= 1 + 5 * track_kml::MAX_PIECES + 3);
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
        let path = std::env::temp_dir().join(format!("kite-track-export-test-{}.gpx", std::process::id()));
        export_track(&flight(), &track, false, None, &KmlExtras::default(), &[], &path).expect("the export");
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
