// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// Raw-log parser → logbook (ADR-049): .rawmsp (mwptools v2 MSP) and .tlog (MAVLink) replayed through the
// live parsers and split into LIVE flights at arm/disarm with the recorder's 5 s grace — FILLED here, as
// the raw log has those bytes. Stored as `source = "live"` (no blackbox auto-linking), duplicates skipped.

use std::path::Path;

use chrono::{Local, NaiveDateTime, TimeZone, Utc};
use rusqlite::Connection;
use serde::Serialize;

use ::mavlink::ardupilotmega::{MavAutopilot, MavMessage, MavModeFlag, MavType};

use super::db;
use super::timezone;
use super::types::{Flight, TelemetryRecord};
use crate::mavlink_proto::parser::{MavFrame, MavParser};
use crate::msp::{
    MspParser, MSPV2_INAV_AIR_SPEED, MSPV2_INAV_ANALOG, MSPV2_INAV_MIXER, MSPV2_INAV_STATUS,
    MSP_ALTITUDE, MSP_ATTITUDE, MSP_BOARD_INFO, MSP_FC_VARIANT, MSP_FC_VERSION, MSP_GPSSTATISTICS,
    MSP_NAME, MSP_NAV_STATUS, MSP_RAW_GPS, MSP_SENSOR_STATUS,
};
use crate::scheduler::telemetry::{decode_telemetry, TelemetryPayload};

/// INAV-style re-arm grace (matches the live recorder, ADR-041): re-arm within this window = one flight.
const GRACE_MS: i64 = 5000;
/// Bit 2 of arming_flags = ARMED (MSP).
const ARMED_FLAG: u32 = 0x04;
/// Duplicate-detection window: a parsed flight matching an existing one by craft + start_time within
/// this many ms is treated as already present and skipped.
const DEDUP_WINDOW_MS: i64 = 15_000;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RawImportResult {
    pub imported: usize,
    pub skipped: usize,
    pub flight_ids: Vec<i64>,
}

/// Latest-known telemetry values, accumulated across messages (mirrors the recorder's snapshot).
#[derive(Default, Clone)]
struct Snap {
    roll: Option<f64>,
    pitch: Option<f64>,
    yaw: Option<f64>,
    lat: Option<f64>,
    lon: Option<f64>,
    alt_gps: Option<f64>,
    speed: Option<f64>,
    heading: Option<f64>,
    fix_type: Option<u8>,
    num_sat: Option<u8>,
    alt_baro: Option<f64>,
    vario: Option<f64>,
    voltage: Option<f64>,
    current: Option<f64>,
    mah: Option<u32>,
    rssi: Option<u16>,
    batt_pct: Option<u8>,
    cpu_load: Option<u16>,
    flight_mode_flags: Option<u32>,
    mode_primary: Option<String>,
    mode_modifiers: Option<String>,
    active_wp: Option<i32>,
    nav_state: Option<i32>,
    hdop: Option<f64>,
    eph: Option<f64>,
    epv: Option<f64>,
    wind_n: Option<f64>,
    wind_e: Option<f64>,
    target: Option<(f64, f64, f64)>,
}

/// Vehicle identity recovered from the log (MSP handshake frames, if captured — continuous mode — or
/// the MAVLink HEARTBEAT). Written to the imported flight's metadata.
#[derive(Default)]
struct Identity {
    craft: Option<String>,
    fc_variant: Option<String>,
    fc_version: String,
    board: String,
    platform_type: u8,
}

/// One emitted telemetry sample at an absolute time, with the armed state at that instant.
struct Sample {
    t_ms: i64, // absolute epoch milliseconds
    rec: TelemetryRecord,
    armed: bool,
}

fn is_valid_gps(lat: f64, lon: f64) -> bool {
    lat.is_finite() && lon.is_finite() && (-90.0..=90.0).contains(&lat) && (-180.0..=180.0).contains(&lon) && !(lat == 0.0 && lon == 0.0)
}

fn snap_to_record(s: &Snap, t_ms: i64) -> TelemetryRecord {
    TelemetryRecord {
        id: 0,
        flight_id: 0,
        timestamp_ms: t_ms,
        lat: s.lat,
        lon: s.lon,
        alt_m: s.alt_gps,
        speed_ms: s.speed,
        airspeed_ms: None, // MSP2_INAV_AIR_SPEED not yet parsed in the raw-import path
        throttle_pct: None, // throttle not yet parsed in the raw-import path
        heading: s.heading,
        vario_ms: s.vario,
        voltage: s.voltage,
        current_a: s.current,
        mah_drawn: s.mah,
        rssi: s.rssi,
        battery_percentage: s.batt_pct,
        roll: s.roll,
        pitch: s.pitch,
        yaw: s.yaw,
        fix_type: s.fix_type,
        num_sat: s.num_sat,
        cpu_load: s.cpu_load,
        link_quality: None,
        baro_alt_m: s.alt_baro,
        gps_hdop: s.hdop,
        gps_eph: s.eph,
        gps_epv: s.epv,
        active_wp_number: s.active_wp,
        active_flight_mode_flags: s.flight_mode_flags.map(|f| f as i64),
        state_flags: None,
        nav_state: s.nav_state,
        nav_flags: None,
        rx_signal_received: None,
        hw_health_status: None,
        baro_temperature: None,
        wind_n_ms: s.wind_n,
        wind_e_ms: s.wind_e,
        wind_d_ms: None, // no column is fed from WIND.speed_z live either
        rc_data_json: None,
        rc_command_json: None,
        nav_lat: None,
        nav_lon: None,
        nav_alt_m: None,
        target_lat: s.target.map(|t| t.0),
        target_lon: s.target.map(|t| t.1),
        target_alt_m: s.target.map(|t| t.2),
        mode_primary: s.mode_primary.clone(),
        mode_modifiers: s.mode_modifiers.clone(),
        link_snr: None,
        link_rssi_dbm: None,
        wall_ms: None,
    }
}

/// Decode an mwptools v2 raw log; `base_ms` anchors the per-record offsets to an absolute epoch (from
/// the filename's local time). MSP raw logs carry no platform type (0 = unknown).
fn decode_rawmsp(bytes: &[u8], base_ms: i64) -> (Vec<Sample>, Identity) {
    let mut i = if bytes.starts_with(b"v2\n") { 3 } else { 0 };
    let mut parser = MspParser::new();
    let mut snap = Snap::default();
    let mut armed = false;
    let mut samples = Vec::new();
    let mut id = Identity::default();

    while i + 11 <= bytes.len() {
        let offset = f64::from_le_bytes(bytes[i..i + 8].try_into().unwrap());
        let size = u16::from_le_bytes([bytes[i + 8], bytes[i + 9]]) as usize;
        let dir = bytes[i + 10];
        i += 11;
        if i + size > bytes.len() {
            break;
        }
        let payload = &bytes[i..i + size];
        i += size;
        if dir != b'i' {
            continue; // only incoming (FC→GCS) reconstructs telemetry; outgoing requests are ignored
        }
        let t_ms = base_ms + (offset * 1000.0) as i64;
        for &b in payload {
            if let Some(msg) = parser.push(b) {
                update_from_msp(msg.code, &msg.payload, &mut snap, &mut armed, &mut id);
                if msg.code == MSP_ATTITUDE || msg.code == MSP_RAW_GPS {
                    samples.push(Sample { t_ms, rec: snap_to_record(&snap, t_ms), armed });
                }
            }
        }
    }
    (samples, id)
}

fn update_from_msp(code: u16, payload: &[u8], s: &mut Snap, armed: &mut bool, id: &mut Identity) {
    // Identity frames (no telemetry decoder) — present only when the handshake is in the log
    // (continuous mode). Best-effort, for the flight's metadata + dedup.
    if code == MSP_NAME {
        if id.craft.is_none() {
            let n = String::from_utf8_lossy(payload).trim_matches('\0').trim().to_string();
            if !n.is_empty() {
                id.craft = Some(n);
            }
        }
        return;
    }
    if code == MSP_FC_VARIANT {
        if id.fc_variant.is_none() && payload.len() >= 4 {
            id.fc_variant = Some(String::from_utf8_lossy(&payload[..4]).trim().to_string());
        }
        return;
    }
    if code == MSP_FC_VERSION {
        if id.fc_version.is_empty() && payload.len() >= 3 {
            id.fc_version = format!("{}.{}.{}", payload[0], payload[1], payload[2]);
        }
        return;
    }
    if code == MSP_BOARD_INFO {
        if id.board.is_empty() && payload.len() >= 4 {
            id.board = String::from_utf8_lossy(&payload[..4]).trim_matches('\0').trim().to_string();
        }
        return;
    }
    if code == MSPV2_INAV_MIXER {
        if id.platform_type == 0 && payload.len() >= 4 {
            id.platform_type = payload[3];
        }
        return;
    }
    // Only feed codes `decode_telemetry` actually handles (its fallback returns a zeroed Attitude,
    // which would corrupt the snapshot for unrelated codes).
    match code {
        MSP_ATTITUDE | MSP_RAW_GPS | MSP_ALTITUDE | MSPV2_INAV_ANALOG | MSPV2_INAV_STATUS
        | MSP_SENSOR_STATUS | MSPV2_INAV_AIR_SPEED | MSP_GPSSTATISTICS | MSP_NAV_STATUS => {}
        _ => return,
    }
    match decode_telemetry(code, payload, &[]) {
        TelemetryPayload::Attitude(a) => {
            s.roll = Some(a.roll);
            s.pitch = Some(a.pitch);
            s.yaw = Some(a.yaw);
        }
        TelemetryPayload::Gps(g) => {
            s.lat = Some(g.lat);
            s.lon = Some(g.lon);
            s.alt_gps = Some(g.alt_msl);
            s.speed = Some(g.ground_speed);
            s.heading = Some(g.course);
            s.fix_type = Some(g.fix_type);
            s.num_sat = Some(g.num_sat);
        }
        TelemetryPayload::Altitude(al) => {
            s.alt_baro = Some(al.altitude);
            s.vario = Some(al.vario);
        }
        TelemetryPayload::Analog(an) => {
            s.voltage = Some(an.voltage);
            s.current = Some(an.current);
            s.mah = Some(an.mah_drawn);
            s.rssi = Some(an.rssi);
            s.batt_pct = if an.battery_percentage > 0 { Some(an.battery_percentage) } else { None };
        }
        TelemetryPayload::Status(st) => {
            *armed = st.arming_flags & ARMED_FLAG != 0;
            s.cpu_load = Some(st.cpu_load);
            s.flight_mode_flags = Some(st.flight_mode_flags);
            let fm = crate::flightmode::classify_inav(st.flight_mode_flags);
            s.mode_primary = Some(fm.primary);
            s.mode_modifiers = if fm.modifiers.is_empty() { None } else { Some(fm.modifiers.join(",")) };
        }
        TelemetryPayload::GpsStats(gs) => {
            s.hdop = Some(gs.hdop);
            s.eph = gs.eph;
            s.epv = gs.epv;
        }
        TelemetryPayload::NavStatus(ns) => {
            s.active_wp = Some(ns.active_wp_number as i32);
            s.nav_state = Some(ns.nav_state as i32);
        }
        _ => {}
    }
}

// ── MAVLink (.tlog) ──────────────────────────────────────────────────────────

/// Length of the MAVLink frame whose header starts `b`, STX through CRC (a signature not counted).
fn mav_frame_len(b: &[u8]) -> Option<usize> {
    let payload = *b.get(1)? as usize;
    match b[0] {
        0xFE => Some(8 + payload),
        0xFD => Some(12 + payload),
        _ => None,
    }
}

/// The tlog record at `pos`: its frame and the offset behind it (a MAVLink 2 signature not counted).
fn tlog_record(bytes: &[u8], pos: usize) -> Option<(&[u8], usize)> {
    let start = pos.checked_add(8)?;
    let len = mav_frame_len(bytes.get(start..)?)?;
    Some((bytes.get(start..start + len)?, start + len))
}

/// `None` for a damaged frame, a message outside the typed dialect and a TUNNEL frame alike.
fn parse_frame(frame: &[u8]) -> Option<MavFrame> {
    let mut parser = MavParser::new();
    frame.iter().find_map(|&b| parser.push(b))
}

/// Decode a MAVLink tlog: a sequence of `[u64 BE µs][raw frame]`.
fn decode_tlog(bytes: &[u8]) -> (Vec<Sample>, Identity) {
    let mut snap = Snap::default();
    let mut armed = false;
    let mut samples = Vec::new();
    // Vehicle identity from the (continuously streamed) HEARTBEAT — defaults until the first one.
    let mut variant = "ArduCopter".to_string();
    let mut platform: u8 = 0;
    // The autopilot's (system, component) id, locked onto the first HEARTBEAT that identifies one.
    let mut fc_id: Option<(u8, u8)> = None;
    let mut i = 0usize;
    let mut in_sync = true;
    let mut last_us = 0u64;
    let mut skipped = 0usize;

    let readable = |pos: usize| tlog_record(bytes, pos).and_then(|(frame, _)| parse_frame(frame)).is_some();
    let follows = |pos: usize| pos == bytes.len() || tlog_record(bytes, pos).is_some();

    while i < bytes.len() {
        // Records are cut by the frame's own length, so a frame the parser cannot read is still one
        // record, but only while the next record lines up behind it. After damage the walk resumes at
        // the first frame that parses and whose timestamp is not a day behind (damage reaching into it).
        let record = tlog_record(bytes, i).and_then(|(frame, end)| {
            let ts_us = u64::from_be_bytes(bytes[i..i + 8].try_into().unwrap());
            // A signed frame carries a 13-byte signature. Kite's own recording keeps the flag but not
            // the signature, so both shapes occur.
            let signed = frame[0] == 0xFD && frame[2] & 0x01 != 0;
            let next = if signed && follows(end + 13) && !readable(end) { end + 13 } else { end };
            let parsed = parse_frame(frame);
            let resumes = parsed.is_some() && ts_us.saturating_add(86_400_000_000) >= last_us;
            (if in_sync { parsed.is_some() || follows(next) } else { resumes }).then_some((ts_us, parsed, next))
        });
        let Some((ts_us, parsed, next)) = record else {
            in_sync = false;
            skipped += 1;
            i += 1;
            continue;
        };
        in_sync = true;
        last_us = ts_us;
        let t_ms = (ts_us / 1000) as i64;
        i = next;
        let Some(frame) = parsed else { continue };

        // A tlog carries every component: peripherals on the vehicle's sysid (camera, gimbal) send their own
        // HEARTBEATs, which would make the mode flap and overwrite `variant` (the mode table). Lock onto the
        // autopilot like the live handshake; other message types stay unfiltered, as in the live handler.
        let mut consume = true;
        if let MavMessage::HEARTBEAT(hb) = &frame.message {
            let id = (frame.header.system_id, frame.header.component_id);
            let is_autopilot = hb.mavtype != MavType::MAV_TYPE_GCS
                && (hb.autopilot != MavAutopilot::MAV_AUTOPILOT_INVALID || id.1 == 1);
            if fc_id.is_none() && is_autopilot {
                fc_id = Some(id);
            }
            consume = fc_id == Some(id);
            if consume {
                let (v, p) = crate::mavlink_proto::vehicle::identify(hb.autopilot, hb.mavtype);
                variant = v;
                platform = p;
            }
        } else if let Some((sysid, _)) = fc_id {
            // A tlog of a link shared by several vehicles carries every vehicle's frames: once the
            // autopilot is locked, another system id's telemetry is not this flight's.
            consume = frame.header.system_id == sysid;
        }
        if consume && update_from_mav(&frame.message, &mut snap, &mut armed, &variant) {
            samples.push(Sample { t_ms, rec: snap_to_record(&snap, t_ms), armed });
        }
    }
    if skipped > 0 {
        log::warn!("tlog import: skipped {} unreadable bytes", skipped);
    }
    let fc_variant = if variant.is_empty() { None } else { Some(variant) };
    (samples, Identity { fc_variant, platform_type: platform, ..Default::default() })
}

/// `battery_remaining` in percent; 0 is stored as "no value", as the live recorder does.
fn battery_pct(remaining: i8) -> Option<u8> {
    u8::try_from(remaining).ok().filter(|p| *p > 0)
}

/// Update the snapshot from a MAVLink message; returns true if this is a high-rate message that should
/// emit a sample (ATTITUDE / GLOBAL_POSITION_INT). `variant`, and for a non-ArduPilot autopilot each
/// HEARTBEAT's MAV_TYPE, selects the mode table.
fn update_from_mav(msg: &MavMessage, s: &mut Snap, armed: &mut bool, variant: &str) -> bool {
    match msg {
        MavMessage::HEARTBEAT(hb) => {
            // The caller already restricts heartbeats to the locked autopilot component; this keeps the
            // GCS guard as a second line (our own heartbeat would flap `armed` false).
            if hb.mavtype != MavType::MAV_TYPE_GCS {
                *armed = hb.base_mode.bits() & MavModeFlag::MAV_MODE_FLAG_SAFETY_ARMED.bits() != 0;
                s.flight_mode_flags = Some(hb.custom_mode);
                let fm = crate::flightmode::classify_mavlink(hb.custom_mode, variant, hb.mavtype);
                // As in the live recorder: a target does not outlive the mode it was reported in.
                if s.mode_primary.as_deref() != Some(fm.primary.as_str()) {
                    s.target = None;
                }
                s.mode_primary = Some(fm.primary);
                s.mode_modifiers = if fm.modifiers.is_empty() { None } else { Some(fm.modifiers.join(",")) };
            }
            false
        }
        MavMessage::ATTITUDE(a) => {
            s.roll = Some(a.roll.to_degrees() as f64);
            // MAVLink pitch is nose-up positive, the stored pitch nose-down positive.
            s.pitch = Some(-(a.pitch.to_degrees() as f64));
            s.yaw = Some((a.yaw.to_degrees() as f64).rem_euclid(360.0));
            true
        }
        MavMessage::GLOBAL_POSITION_INT(g) => {
            s.lat = Some(g.lat as f64 / 1e7);
            s.lon = Some(g.lon as f64 / 1e7);
            s.alt_gps = Some(g.alt as f64 / 1000.0);
            s.alt_baro = Some(g.relative_alt as f64 / 1000.0);
            // `heading` is the course-over-ground column (the FC heading is `yaw` from ATTITUDE); `g.hdg` is the
            // HEADING and would hide every crab angle. Course from the fused velocity, like the live handler; below
            // walking pace that is velocity noise, so the previous value is held.
            let ground_speed = ((g.vx as f64).powi(2) + (g.vy as f64).powi(2)).sqrt() / 100.0;
            if ground_speed > 0.5 {
                s.heading = Some((g.vy as f64).atan2(g.vx as f64).to_degrees().rem_euclid(360.0));
            }
            true
        }
        MavMessage::GPS_RAW_INT(gps) => {
            s.fix_type = Some(crate::mavlink_proto::handler::unified_fix(gps.fix_type));
            s.num_sat = Some(gps.satellites_visible);
            if gps.eph != u16::MAX {
                s.hdop = Some(gps.eph as f64 / 100.0);
            }
            false
        }
        MavMessage::VFR_HUD(h) => {
            s.speed = Some(h.groundspeed as f64);
            s.vario = Some(h.climb as f64);
            false
        }
        MavMessage::WIND(w) => {
            // ArduPilot WIND `direction` is where the wind blows FROM; store the TOWARD vector as N/E components,
            // exactly as the live recorder does (`Recorder::on_wind`). `speed_z` has no column.
            let toward = (w.direction as f64 + 180.0).to_radians();
            s.wind_n = Some(w.speed as f64 * toward.cos());
            s.wind_e = Some(w.speed as f64 * toward.sin());
            false
        }
        MavMessage::WIND_COV(w) => {
            // PX4's wind estimate. `wind_x`/`wind_y` are already the north/east components of the
            // vector the air moves TOWARD — exactly what this column pair holds — so they go in
            // unchanged. Either field reads NaN while the estimate is unknown.
            if w.wind_x.is_finite() && w.wind_y.is_finite() {
                s.wind_n = Some(w.wind_x as f64);
                s.wind_e = Some(w.wind_y as f64);
            }
            false
        }
        MavMessage::SYS_STATUS(sys) => {
            s.voltage = Some(sys.voltage_battery as f64 / 1000.0);
            if sys.current_battery >= 0 {
                s.current = Some(sys.current_battery as f64 / 100.0);
            }
            if sys.battery_remaining >= 0 {
                s.batt_pct = battery_pct(sys.battery_remaining);
            }
            false
        }
        // Monitor 0 is the flight battery, as in the live handler; a second monitor has its own counter.
        MavMessage::BATTERY_STATUS(bat) if bat.id == 0 => {
            if bat.current_consumed >= 0 {
                s.mah = Some(bat.current_consumed as u32);
            }
            if bat.battery_remaining >= 0 {
                s.batt_pct = battery_pct(bat.battery_remaining);
            }
            false
        }
        MavMessage::POSITION_TARGET_GLOBAL_INT(pt) => {
            s.target = super::nav_target(pt.lat_int, pt.lon_int, pt.alt);
            false
        }
        _ => false,
    }
}

/// Split the sample stream into per-flight index ranges by arm/disarm, merging runs whose disarmed
/// gap is ≤ 5 s (grace) into one flight — the in-between (disarmed) samples are kept (grace fill).
fn split_flights(samples: &[Sample]) -> Vec<std::ops::Range<usize>> {
    // Contiguous armed runs as (first_armed_idx, last_armed_idx).
    let mut runs: Vec<(usize, usize)> = Vec::new();
    let mut cur: Option<usize> = None;
    for (idx, s) in samples.iter().enumerate() {
        if s.armed {
            if cur.is_none() {
                cur = Some(idx);
            }
        } else if let Some(start) = cur.take() {
            runs.push((start, idx.saturating_sub(1)));
        }
    }
    if let Some(start) = cur {
        runs.push((start, samples.len() - 1));
    }

    // Merge consecutive runs with a ≤ grace disarmed gap (the merged range spans the gap → fill).
    let mut merged: Vec<(usize, usize)> = Vec::new();
    for r in runs {
        if let Some(last) = merged.last_mut() {
            if samples[r.0].t_ms - samples[last.1].t_ms <= GRACE_MS {
                last.1 = r.1;
                continue;
            }
        }
        merged.push(r);
    }
    merged.into_iter().map(|(a, b)| a..b + 1).collect()
}

fn haversine_m(lat1: f64, lon1: f64, lat2: f64, lon2: f64) -> f64 {
    const R: f64 = 6_371_000.0;
    let d_lat = (lat2 - lat1).to_radians();
    let d_lon = (lon2 - lon1).to_radians();
    let a = (d_lat / 2.0).sin().powi(2)
        + lat1.to_radians().cos() * lat2.to_radians().cos() * (d_lon / 2.0).sin().powi(2);
    R * 2.0 * a.sqrt().asin()
}

/// Anchor epoch (ms) for a `.rawmsp` file, parsed from its `YYYY-MM-DD_HHMMSS` filename prefix
/// (written in local time, ADR-048) → interpreted via the local timezone. Falls back to now.
fn rawmsp_base_ms(path: &Path) -> i64 {
    let stem = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
    if stem.len() >= 17 {
        if let Ok(naive) = NaiveDateTime::parse_from_str(&stem[..17], "%Y-%m-%d_%H%M%S") {
            if let Some(local) = Local.from_local_datetime(&naive).single() {
                return local.with_timezone(&Utc).timestamp_millis();
            }
        }
    }
    Utc::now().timestamp_millis()
}

/// Parse a raw log file and import its flights into the DB. `emit` reports progress (0–100).
pub fn import_raw_log_with_progress<F: Fn(u8, &str, &str)>(
    conn: &Connection,
    path: &Path,
    emit: F,
) -> Result<RawImportResult, String> {
    emit(2, "read", "Reading raw log...");
    let bytes = std::fs::read(path).map_err(|e| format!("Cannot read raw log: {}", e))?;
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();

    emit(15, "decode", "Decoding frames...");
    let (samples, id, protocol) = if ext == "tlog" {
        let (s, id) = decode_tlog(&bytes);
        (s, id, "MAVLink")
    } else {
        // .rawmsp (or unknown → try MSP v2)
        let (s, id) = decode_rawmsp(&bytes, rawmsp_base_ms(path));
        (s, id, "MSP")
    };

    if samples.is_empty() {
        return Err("No telemetry decoded from the raw log".into());
    }

    let craft_name = id.craft.clone().unwrap_or_else(|| format!("Imported ({})", protocol));
    let fc_variant = id.fc_variant.clone().unwrap_or_default();
    let file_label = path.file_name().unwrap_or_default().to_string_lossy().to_string();

    emit(45, "split", "Splitting into flights...");
    let ranges = split_flights(&samples);
    if ranges.is_empty() {
        return Err("No armed flight segments found in the raw log".into());
    }

    let existing = db::list_flights(conn).unwrap_or_default();

    let mut result = RawImportResult { imported: 0, skipped: 0, flight_ids: Vec::new() };
    let total = ranges.len();
    for (n, range) in ranges.into_iter().enumerate() {
        emit(45 + (45 * n / total.max(1)) as u8, "store", "Storing flights...");
        let seg = &samples[range];
        let first_t = seg[0].t_ms;
        let last_t = seg[seg.len() - 1].t_ms;
        let start_time = Utc.timestamp_millis_opt(first_t).single().unwrap_or_else(Utc::now);
        let end_time = Utc.timestamp_millis_opt(last_t).single();

        let dup = existing.iter().any(|e| {
            e.craft_name == craft_name
                && (e.start_time.timestamp_millis() - first_t).abs() <= DEDUP_WINDOW_MS
        });
        if dup {
            result.skipped += 1;
            continue;
        }

        let mut max_alt = 0.0f64;
        let mut max_speed = 0.0f64;
        let mut max_distance = 0.0f64;
        let mut total_distance = 0.0f64;
        let mut start_lat = None;
        let mut start_lon = None;
        let mut last_ll: Option<(f64, f64)> = None;
        let mut start_mah: Option<u32> = None;
        let mut end_mah: Option<u32> = None;

        for s in seg.iter() {
            if let Some(a) = s.rec.baro_alt_m.or(s.rec.alt_m) {
                if a > max_alt {
                    max_alt = a;
                }
            }
            if let Some(v) = s.rec.speed_ms {
                if v > max_speed {
                    max_speed = v;
                }
            }
            if let Some(m) = s.rec.mah_drawn {
                if start_mah.is_none() {
                    start_mah = Some(m);
                }
                end_mah = Some(m);
            }
            if let (Some(la), Some(lo)) = (s.rec.lat, s.rec.lon) {
                if is_valid_gps(la, lo) {
                    if start_lat.is_none() {
                        start_lat = Some(la);
                        start_lon = Some(lo);
                    }
                    if let Some((pla, plo)) = last_ll {
                        total_distance += haversine_m(pla, plo, la, lo);
                    }
                    if let (Some(sla), Some(slo)) = (start_lat, start_lon) {
                        let d = haversine_m(sla, slo, la, lo);
                        if d > max_distance {
                            max_distance = d;
                        }
                    }
                    last_ll = Some((la, lo));
                }
            }
        }

        let battery_used = match (start_mah, end_mah) {
            (Some(a), Some(b)) if b >= a => Some(b - a),
            _ => None,
        };
        let utc_offset_min = match (start_lat, start_lon) {
            (Some(la), Some(lo)) => timezone::offset_min_at(la, lo, start_time),
            _ => None,
        };

        let flight = Flight {
            id: 0,
            start_time,
            end_time,
            duration_sec: Some(((last_t - first_t) / 1000).max(0)),
            source: "live".into(),
            craft_name: craft_name.clone(),
            fc_variant: fc_variant.clone(),
            fc_version: id.fc_version.clone(),
            board_id: id.board.clone(),
            platform_type: id.platform_type,
            fc_uid: None,
            group_id: None,
            vehicle_id: None,
            protocol: protocol.to_string(),
            start_lat,
            start_lon,
            location_name: None,
            weather_temp_c: None,
            weather_wind_ms: None,
            weather_wind_deg: None,
            weather_desc: None,
            max_alt_m: Some(max_alt),
            max_speed_ms: Some(max_speed),
            max_distance_m: if max_distance > 0.0 { Some(max_distance) } else { None },
            total_distance_m: if total_distance > 0.0 { Some(total_distance) } else { None },
            battery_used_mah: battery_used,
            notes: Some(format!("Parsed from {}", file_label)),
            linked_flight_id: None,
            pilot_name: None,
            pilot_id: None,
            battery_serial: None,
            utc_offset_min,
        };

        let flight_id = db::insert_flight(conn, &flight)
            .map_err(|e| format!("Failed to insert parsed flight: {}", e))?;

        let rows: Vec<TelemetryRecord> = seg
            .iter()
            .map(|s| {
                let mut r = s.rec.clone();
                r.flight_id = flight_id;
                r.timestamp_ms = s.t_ms - first_t;
                r
            })
            .collect();
        db::insert_telemetry_batch(conn, &rows)
            .map_err(|e| format!("Failed to insert parsed telemetry: {}", e))?;

        result.imported += 1;
        result.flight_ids.push(flight_id);
    }

    emit(100, "done", "Raw log import complete.");
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    use ::mavlink::ardupilotmega::{
        MavState, ATTITUDE_DATA, GLOBAL_POSITION_INT_DATA, HEARTBEAT_DATA, WIND_COV_DATA, WIND_DATA,
    };
    use ::mavlink::MavHeader;

    use crate::mavlink_proto::codec::{serialize_v2, MavSequence};

    fn heartbeat(mavtype: MavType, autopilot: MavAutopilot, custom_mode: u32) -> MavMessage {
        MavMessage::HEARTBEAT(HEARTBEAT_DATA {
            custom_mode,
            mavtype,
            autopilot,
            base_mode: MavModeFlag::MAV_MODE_FLAG_SAFETY_ARMED,
            system_status: MavState::MAV_STATE_ACTIVE,
            mavlink_version: 3,
        })
    }

    /// Wrap frames in the tlog container: `[u64 BE µs][frame]`, one second apart.
    fn tlog(frames: Vec<(u8, u8, MavMessage)>) -> Vec<u8> {
        let mut seq = MavSequence::new();
        let mut out = Vec::new();
        for (n, (system_id, component_id, msg)) in frames.into_iter().enumerate() {
            out.extend_from_slice(&((n as u64 + 1) * 1_000_000).to_be_bytes());
            let header = MavHeader { system_id, component_id, sequence: 0 };
            out.extend_from_slice(&serialize_v2(&header, &msg, &mut seq));
        }
        out
    }

    /// Camera and gimbal HEARTBEATs under the vehicle's own sysid (a SIYI-style link) must not drive the
    /// flight mode or the variant — only the autopilot's do.
    #[test]
    fn peripheral_heartbeats_do_not_drive_mode_or_identity() {
        let log = tlog(vec![
            // ArduPlane in GUIDED (plane custom_mode 15).
            (1, 1, heartbeat(MavType::MAV_TYPE_FIXED_WING, MavAutopilot::MAV_AUTOPILOT_ARDUPILOTMEGA, 15)),
            // Gimbal: custom_mode 0, which a copter table would read as "stabilize".
            (1, 154, heartbeat(MavType::MAV_TYPE_GIMBAL, MavAutopilot::MAV_AUTOPILOT_INVALID, 0)),
            // Camera: custom_mode 65535, which matches no mode at all.
            (1, 100, heartbeat(MavType::MAV_TYPE_CAMERA, MavAutopilot::MAV_AUTOPILOT_INVALID, 65535)),
            // Our own GCS heartbeat, echoed back into the log by the link.
            (255, 190, heartbeat(MavType::MAV_TYPE_GCS, MavAutopilot::MAV_AUTOPILOT_INVALID, 0)),
            // ATTITUDE emits the sample that carries the mode.
            (1, 1, MavMessage::ATTITUDE(ATTITUDE_DATA::default())),
        ]);

        let (samples, identity) = decode_tlog(&log);

        assert_eq!(identity.fc_variant.as_deref(), Some("ArduPlane"));
        assert_eq!(identity.platform_type, 1);
        let sample = samples.last().expect("ATTITUDE should emit a sample");
        assert_eq!(sample.rec.mode_primary.as_deref(), Some("guided"));
        assert!(sample.armed, "the autopilot heartbeat is armed");
    }

    /// INAV (GENERIC) VTOL switching mixer profiles: each HEARTBEAT's MAV_TYPE picks the table for its
    /// own custom_mode (5 = FBWA on the Plane table, Loiter on Copter's).
    #[test]
    fn generic_heartbeats_are_decoded_by_their_own_mav_type() {
        let generic = MavAutopilot::MAV_AUTOPILOT_GENERIC;
        let att = || MavMessage::ATTITUDE(ATTITUDE_DATA::default());
        let log = tlog(vec![
            (1, 1, heartbeat(MavType::MAV_TYPE_FIXED_WING, generic, 5)),
            (1, 1, att()),
            (1, 1, heartbeat(MavType::MAV_TYPE_QUADROTOR, generic, 5)),
            (1, 1, att()),
            (1, 1, heartbeat(MavType::MAV_TYPE_FIXED_WING, generic, 10)),
            (1, 1, att()),
        ]);
        let (samples, identity) = decode_tlog(&log);
        assert_eq!(identity.fc_variant.as_deref(), Some("Generic"));
        let modes: Vec<_> = samples.iter().map(|s| s.rec.mode_primary.as_deref()).collect();
        assert_eq!(modes, [Some("fbwa"), Some("loiter"), Some("ardu_auto")]);
    }

    /// A tlog of a link shared by two vehicles (fleet mode): once the first autopilot is locked from its
    /// HEARTBEAT, the other vehicle's telemetry is skipped — only the first vehicle's samples remain.
    #[test]
    fn a_second_vehicle_in_the_tlog_is_skipped() {
        let att = |roll: f32| MavMessage::ATTITUDE(ATTITUDE_DATA { roll, ..Default::default() });
        let log = tlog(vec![
            (1, 1, heartbeat(MavType::MAV_TYPE_FIXED_WING, MavAutopilot::MAV_AUTOPILOT_ARDUPILOTMEGA, 15)),
            (2, 1, heartbeat(MavType::MAV_TYPE_QUADROTOR, MavAutopilot::MAV_AUTOPILOT_PX4, 0)),
            (1, 1, att(0.1)),
            (2, 1, att(0.9)),
            (1, 1, att(0.2)),
            (2, 1, att(0.8)),
        ]);
        let (samples, identity) = decode_tlog(&log);
        assert_eq!(identity.fc_variant.as_deref(), Some("ArduPlane"));
        let rolls: Vec<f64> = samples.iter().map(|s| (s.rec.roll.unwrap() * 100.0).round() / 100.0).collect();
        let expected: Vec<f64> = [0.1f32, 0.2].iter().map(|r| (r.to_degrees() as f64 * 100.0).round() / 100.0).collect();
        assert_eq!(rolls, expected);
        assert_eq!(samples.iter().map(|s| s.t_ms).collect::<Vec<_>>(), [3000, 5000]);
    }

    /// ATTITUDE pitch is nose-up positive on the wire; the record stores it nose-down positive,
    /// as the live handler does.
    #[test]
    fn attitude_pitch_is_stored_nose_down_positive() {
        let log = tlog(vec![
            (1, 1, heartbeat(MavType::MAV_TYPE_FIXED_WING, MavAutopilot::MAV_AUTOPILOT_ARDUPILOTMEGA, 15)),
            (1, 1, MavMessage::ATTITUDE(ATTITUDE_DATA { roll: 0.1, pitch: 0.35, ..Default::default() })),
        ]);
        let (samples, _) = decode_tlog(&log);
        let rec = &samples.last().expect("ATTITUDE should emit a sample").rec;
        assert!((rec.pitch.unwrap() + 0.35f32.to_degrees() as f64).abs() < 1e-6);
        assert!((rec.roll.unwrap() - 0.1f32.to_degrees() as f64).abs() < 1e-6);
    }

    /// A tunnel link records Kite's MSP-over-MAVLink TUNNEL frames (INAV 10.0+) into the tlog. The typed
    /// parser skips them; the importer must still treat each as one complete record, or it reads on
    /// into the next record's timestamp and loses the frame boundary for the rest of the log.
    #[test]
    fn tunnel_frames_in_a_tlog_keep_the_importer_in_sync() {
        use crate::mavlink_proto::{codec, tunnel};
        let mut log = tlog(vec![(
            1,
            1,
            heartbeat(MavType::MAV_TYPE_FIXED_WING, MavAutopilot::MAV_AUTOPILOT_ARDUPILOTMEGA, 15),
        )]);
        let mut seq = MavSequence::new();
        for (n, from) in [(255u8, 190u8), (1, 1)].into_iter().enumerate() {
            log.extend_from_slice(&((n as u64 + 2) * 1_000_000).to_be_bytes());
            let header = MavHeader { system_id: from.0, component_id: from.1, sequence: 0 };
            let payload = tunnel::encode_chunk(1, 1, &[0x24, 0x58, 0x3C, 0x00, 0x01, 0x00, 0x00, 0x00, 0x8F]);
            log.extend_from_slice(&codec::serialize_raw_v2(
                &header,
                tunnel::TUNNEL_MSG_ID,
                tunnel::TUNNEL_CRC_EXTRA,
                &payload,
                &mut seq,
            ));
        }
        log.extend_from_slice(&4_000_000u64.to_be_bytes());
        let att_header = MavHeader { system_id: 1, component_id: 1, sequence: 0 };
        log.extend_from_slice(&serialize_v2(&att_header, &MavMessage::ATTITUDE(ATTITUDE_DATA::default()), &mut seq));

        let (samples, identity) = decode_tlog(&log);
        assert_eq!(identity.fc_variant.as_deref(), Some("ArduPlane"));
        assert_eq!(samples.len(), 1, "the ATTITUDE after the TUNNEL records must still be decoded");
        assert_eq!(samples[0].t_ms, 4000);
    }

    #[test]
    fn the_position_target_is_recorded_and_zero_means_none() {
        let target = |lat_int: i32, lon_int: i32| {
            MavMessage::POSITION_TARGET_GLOBAL_INT(::mavlink::ardupilotmega::POSITION_TARGET_GLOBAL_INT_DATA {
                lat_int,
                lon_int,
                alt: 120.0,
                ..Default::default()
            })
        };
        let att = || MavMessage::ATTITUDE(ATTITUDE_DATA::default());
        let log = tlog(vec![
            (1, 1, heartbeat(MavType::MAV_TYPE_FIXED_WING, MavAutopilot::MAV_AUTOPILOT_ARDUPILOTMEGA, 15)),
            (1, 1, target(481_000_000, 115_000_000)),
            (1, 1, att()),
            (1, 1, target(0, 0)),
            (1, 1, att()),
            (1, 1, target(481_000_000, 115_000_000)),
            (1, 1, att()),
            // A mode change (15 guided → 10 auto): the old mode's target does not carry over.
            (1, 1, heartbeat(MavType::MAV_TYPE_FIXED_WING, MavAutopilot::MAV_AUTOPILOT_ARDUPILOTMEGA, 10)),
            (1, 1, att()),
        ]);
        let (samples, _) = decode_tlog(&log);
        let targets: Vec<_> = samples.iter().map(|s| (s.rec.target_lat, s.rec.target_lon, s.rec.target_alt_m)).collect();
        let set = (Some(48.1), Some(11.5), Some(120.0));
        assert_eq!(targets, [set, (None, None, None), set, (None, None, None)]);
    }

    /// The `heading` column is course over ground, not the vehicle heading — `GLOBAL_POSITION_INT.hdg`
    /// is the latter, so deriving the course from the fused velocity is what keeps a replayed crab
    /// angle honest. WIND rides along here because both are read off the same message stream.
    #[test]
    fn course_comes_from_velocity_and_wind_is_captured() {
        // Heading due east, but travelling due north: a 90° crab that `hdg` alone would hide.
        let gpi = MavMessage::GLOBAL_POSITION_INT(GLOBAL_POSITION_INT_DATA {
            time_boot_ms: 0,
            lat: 42_700_000,
            lon: 22_880_000,
            alt: 200_000,
            relative_alt: 100_000,
            vx: 1500, // cm/s north
            vy: 0,
            vz: 0,
            hdg: 9000, // 90.00° heading
        });
        let wind = MavMessage::WIND(WIND_DATA { direction: 60.0, speed: 6.0, speed_z: 0.0 });

        let log = tlog(vec![
            (1, 1, heartbeat(MavType::MAV_TYPE_FIXED_WING, MavAutopilot::MAV_AUTOPILOT_ARDUPILOTMEGA, 15)),
            (1, 1, wind),
            (1, 1, gpi),
        ]);

        let (samples, _) = decode_tlog(&log);
        let rec = &samples.last().expect("GLOBAL_POSITION_INT should emit a sample").rec;

        let course = rec.heading.expect("course recorded");
        assert!(course < 0.5 || course > 359.5, "course should follow the velocity (0°), got {course}");

        // Wind blows FROM 60°, so the vector points TOWARD 240°: north −3.0, east −5.196.
        let (n, e) = (rec.wind_n_ms.expect("wind north"), rec.wind_e_ms.expect("wind east"));
        assert!((n - -3.0).abs() < 0.01, "wind north {n}");
        assert!((e - -5.196).abs() < 0.01, "wind east {e}");
    }

    /// PX4 has no WIND: its estimate arrives as WIND_COV, whose `wind_x`/`wind_y` are already the
    /// north/east components of the vector the air moves toward — the same thing these two columns
    /// hold. They must land unchanged, not be turned around a second time as the ArduPilot bearing is.
    #[test]
    fn px4_wind_cov_lands_as_the_toward_vector() {
        let wind = MavMessage::WIND_COV(WIND_COV_DATA {
            wind_x: -3.0,
            wind_y: -5.196,
            ..Default::default()
        });

        let log = tlog(vec![
            (1, 1, heartbeat(MavType::MAV_TYPE_FIXED_WING, MavAutopilot::MAV_AUTOPILOT_PX4, 0)),
            (1, 1, wind),
            (1, 1, MavMessage::ATTITUDE(ATTITUDE_DATA::default())),
        ]);

        let (samples, _) = decode_tlog(&log);
        let rec = &samples.last().expect("ATTITUDE should emit a sample").rec;

        let (n, e) = (rec.wind_n_ms.expect("wind north"), rec.wind_e_ms.expect("wind east"));
        assert!((n - -3.0).abs() < 0.01, "wind north {n}");
        assert!((e - -5.196).abs() < 0.01, "wind east {e}");
    }

    /// Epoch timestamp (µs) of the records below; none of its bytes is a MAVLink start byte.
    const T0_US: u64 = 1_795_000_000_000_000;
    const ATTITUDE_CRC_EXTRA: u8 = 39;

    fn record(log: &mut Vec<u8>, ts_us: u64, frame: &[u8]) {
        log.extend_from_slice(&ts_us.to_be_bytes());
        log.extend_from_slice(frame);
    }

    /// One ATTITUDE frame from the autopilot, its header patched by `edit` and the checksum redone.
    fn attitude_frame(seq: &mut MavSequence, roll: f32, edit: impl FnOnce(&mut Vec<u8>), crc_extra: u8) -> Vec<u8> {
        let fc = MavHeader { system_id: 1, component_id: 1, sequence: 0 };
        let msg = MavMessage::ATTITUDE(ATTITUDE_DATA { roll, ..Default::default() });
        let mut f = serialize_v2(&fc, &msg, seq);
        edit(&mut f);
        let n = f.len();
        let mut crc: u16 = 0xFFFF;
        for &b in f[1..n - 2].iter().chain([crc_extra].iter()) {
            let mut t = b ^ (crc as u8);
            t ^= t << 4;
            crc = (crc >> 8) ^ ((t as u16) << 8) ^ ((t as u16) << 3) ^ ((t as u16) >> 4);
        }
        f[n - 2..].copy_from_slice(&crc.to_le_bytes());
        f
    }

    fn sample_times(log: &[u8]) -> Vec<i64> {
        decode_tlog(log).0.iter().map(|s| s.t_ms).collect()
    }

    fn ms(times_us: &[u64]) -> Vec<i64> {
        times_us.iter().map(|us| (us / 1000) as i64).collect()
    }

    /// A message outside the typed dialect (MLRS_RADIO_LINK_STATS, id 60045) is still one whole record:
    /// the records behind it keep their own timestamps, also when a timestamp holds 0xFD (MAVLink 2 STX).
    #[test]
    fn frames_outside_the_dialect_keep_the_record_boundary() {
        let mut seq = MavSequence::new();
        let plain = |seq: &mut MavSequence, roll| attitude_frame(seq, roll, |_| {}, ATTITUDE_CRC_EXTRA);
        let unknown = |seq: &mut MavSequence| {
            attitude_frame(seq, 0.0, |f| f[7..10].copy_from_slice(&60045u32.to_le_bytes()[..3]), 14)
        };
        let ts_with_stx = ((T0_US + 200_000) & !0xFF) | 0xFD;

        let mut log = Vec::new();
        record(&mut log, T0_US + 100_000, &unknown(&mut seq));
        record(&mut log, ts_with_stx, &plain(&mut seq, 0.1));
        record(&mut log, T0_US + 300_000, &plain(&mut seq, 0.2));
        record(&mut log, T0_US + 400_000, &unknown(&mut seq));
        record(&mut log, T0_US + 500_000, &plain(&mut seq, 0.3));

        assert_eq!(sample_times(&log), ms(&[ts_with_stx, T0_US + 300_000, T0_US + 500_000]));
    }

    /// A log cut by a crash can hold a zero-filled block, and its last record can be incomplete: the
    /// records behind the block are still imported, but not one whose timestamp the block reaches into.
    #[test]
    fn a_damaged_block_does_not_end_the_import() {
        let mut seq = MavSequence::new();
        let plain = |seq: &mut MavSequence, roll| attitude_frame(seq, roll, |_| {}, ATTITUDE_CRC_EXTRA);

        let mut log = Vec::new();
        record(&mut log, T0_US + 100_000, &plain(&mut seq, 0.1));
        log.extend_from_slice(&[0u8; 4096]);
        let reached = log.len();
        record(&mut log, T0_US + 4_900_000, &plain(&mut seq, 0.15));
        log[reached..reached + 2].fill(0);
        record(&mut log, T0_US + 5_000_000, &plain(&mut seq, 0.2));
        record(&mut log, T0_US + 5_100_000, &plain(&mut seq, 0.3));
        let cut = plain(&mut seq, 0.4);
        record(&mut log, T0_US + 5_200_000, &cut[..cut.len() - 5]);

        assert_eq!(sample_times(&log), ms(&[T0_US + 100_000, T0_US + 5_000_000, T0_US + 5_100_000]));
    }

    /// A signed link: Kite's own recording keeps the signed flag without the 13-byte signature, a
    /// log of another ground station carries the signature. Both keep every record and its time, also
    /// when a start byte sits where the record behind a signature would begin.
    #[test]
    fn signed_frames_with_and_without_the_signature() {
        for with_signature in [false, true] {
            let mut seq = MavSequence::new();
            let mut log = Vec::new();
            let mut expected = Vec::new();
            for k in 1..=6u64 {
                let mut f = attitude_frame(&mut seq, 0.1 * k as f32, |f| (f[2], f[13], f[14]) = (1, 0xFD, 0), ATTITUDE_CRC_EXTRA);
                if with_signature {
                    f.extend_from_slice(&[0xFD, 0xFE, 3, 4, 5, 6, 7, 8, 0xFD, 10, 11, 12, 13]);
                }
                record(&mut log, T0_US + k * 100_000, &f);
                expected.push(T0_US + k * 100_000);
            }
            assert_eq!(sample_times(&log), ms(&expected), "signature present: {with_signature}");
        }
    }

    /// A second battery monitor must not overwrite the flight battery's consumption or percentage.
    #[test]
    fn only_battery_monitor_zero_feeds_consumption_and_percentage() {
        use ::mavlink::ardupilotmega::BATTERY_STATUS_DATA;
        let bat = |id: u8, current_consumed: i32, battery_remaining: i8| {
            MavMessage::BATTERY_STATUS(BATTERY_STATUS_DATA { id, current_consumed, battery_remaining, ..Default::default() })
        };
        let att = || MavMessage::ATTITUDE(ATTITUDE_DATA::default());
        let log = tlog(vec![
            (1, 1, heartbeat(MavType::MAV_TYPE_FIXED_WING, MavAutopilot::MAV_AUTOPILOT_ARDUPILOTMEGA, 15)),
            (1, 1, bat(0, 400, 80)),
            (1, 1, bat(1, 9000, 10)),
            (1, 1, att()),
            (1, 1, bat(0, 450, -1)),
            (1, 1, att()),
            (1, 1, bat(0, 500, 0)),
            (1, 1, att()),
        ]);
        let (samples, _) = decode_tlog(&log);
        let got: Vec<_> = samples.iter().map(|s| (s.rec.mah_drawn, s.rec.battery_percentage)).collect();
        assert_eq!(got, [(Some(400), Some(80)), (Some(450), Some(80)), (Some(500), None)]);
    }

    /// SYS_STATUS carries the percentage too; STATIC and PPP are position fixes like DGPS.
    #[test]
    fn sys_status_percentage_and_static_ppp_fix_are_recorded() {
        use ::mavlink::ardupilotmega::{GpsFixType, GPS_RAW_INT_DATA, SYS_STATUS_DATA};
        let gps = |fix_type| MavMessage::GPS_RAW_INT(GPS_RAW_INT_DATA { fix_type, ..Default::default() });
        let att = || MavMessage::ATTITUDE(ATTITUDE_DATA::default());
        let log = tlog(vec![
            (1, 1, heartbeat(MavType::MAV_TYPE_FIXED_WING, MavAutopilot::MAV_AUTOPILOT_ARDUPILOTMEGA, 15)),
            (1, 1, MavMessage::SYS_STATUS(SYS_STATUS_DATA { battery_remaining: 64, ..Default::default() })),
            (1, 1, gps(GpsFixType::GPS_FIX_TYPE_PPP)),
            (1, 1, att()),
            (1, 1, MavMessage::SYS_STATUS(SYS_STATUS_DATA { battery_remaining: -1, ..Default::default() })),
            (1, 1, gps(GpsFixType::GPS_FIX_TYPE_STATIC)),
            (1, 1, att()),
        ]);
        let (samples, _) = decode_tlog(&log);
        let got: Vec<_> = samples.iter().map(|s| (s.rec.battery_percentage, s.rec.fix_type)).collect();
        assert_eq!(got, [(Some(64), Some(3)), (Some(64), Some(3))]);
    }
}
