// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// Telemetry decoding and configuration
// Decodes raw MSP payloads into structured telemetry events.

use serde::{Deserialize, Serialize};

use crate::msp::*;

use crate::flightlog::recorder::FlightRecorder;

/// Telemetry poll group identifiers
#[derive(Debug, Clone, PartialEq)]
pub enum TelemetryGroup {
    Attitude,
    Analog,
    PositionPrimary,
    PositionSecondary,
    Status,
    LinkStats,
    Misc2,
    /// GPS quality stats (MSP_GPSSTATISTICS) — HDOP / packet counts. Slow-changing, its own low-rate slot.
    GpsStats,
    /// Wind estimate (MSP2_INAV_WIND) — INAV 10.0+, opt-in. Shifts over minutes, so its own very slow slot.
    Wind,
}

/// User-configurable telemetry polling rates
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TelemetryConfig {
    /// Attitude poll rate in Hz (1.0–5.0), default 5.0
    pub attitude_rate_hz: f64,
    /// Position primary poll rate in Hz (1.0–5.0), default 2.0
    pub position_rate_hz: f64,
    /// Enable airspeed polling (requires pitot sensor)
    pub airspeed_enabled: bool,
    /// Poll MSP2_INAV_GET_LINK_STATS (RC link RSSI/LQ/SNR) — INAV 9.1+ only. When on, the RSSI-only
    /// link derived from MSPV2_INAV_ANALOG is suppressed so this richer source is authoritative.
    #[serde(default)]
    pub link_stats_enabled: bool,
    /// Poll MSP2_INAV_WIND (wind estimate) — INAV 10.0+ only, opt-in (extra message).
    #[serde(default)]
    pub wind_enabled: bool,
}

impl Default for TelemetryConfig {
    fn default() -> Self {
        Self {
            attitude_rate_hz: 5.0,
            position_rate_hz: 2.0,
            airspeed_enabled: true,
            link_stats_enabled: false,
            wind_enabled: false,
        }
    }
}

// ── Telemetry event payloads ─────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AttitudeData {
    pub roll: f64,  // degrees, ±180
    pub pitch: f64, // degrees, ±90
    pub yaw: f64,   // heading 0–360 (degrees, decimals preserved)
}

// GPS fix scale of `GpsData::fix_type` — ONE scale for every source, INAV's `MSP_RAW_GPS` fixType
// extended by DGPS/RTK: 0 = none, 1 = 2D, 2 = 3D, 3 = DGPS/RTK. MSP delivers it natively, the MAVLink
// handler maps `GPS_FIX_TYPE` onto it (`mavlink_proto/handler.rs` GPS_RAW_INT), the passive decoders
// (`passive_telemetry/decoders/{ltm,crsf,frsky}.rs`) normalise their wire values onto it, and the
// telemetry-forward encoders (`telemetry_forward/encoders/`) map it back to each wire format. The
// flight recorder stores it as is (`TelemetryRecord::fix_type`).
pub const FIX_NONE: u8 = 0;
pub const FIX_2D: u8 = 1;
pub const FIX_3D: u8 = 2;
pub const FIX_DGPS: u8 = 3;

/// Raw fix number in MAVLink's `GPS_FIX_TYPE` numbering onto the unified scale. ArduPilot's
/// `GPS.Status` uses the same numbers; PX4's `sensor_gps.fix_type` too, except 8 = extrapolated.
pub fn unified_fix_from_raw(raw: u8) -> u8 {
    match raw {
        0 | 1 => FIX_NONE,
        2 => FIX_2D,
        3 => FIX_3D,
        _ => FIX_DGPS,
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GpsData {
    /// Unified fix scale, see `FIX_NONE` … `FIX_DGPS`.
    pub fix_type: u8,
    pub num_sat: u8,
    pub lat: f64,         // decimal degrees
    pub lon: f64,         // decimal degrees
    pub alt_msl: f64,     // meters
    pub ground_speed: f64, // cm/s → m/s
    pub course: f64,      // degrees * 10 → degrees
}

/// One physical receiver's own raw values, where `telemetry-gps` carries the fused position: the
/// `telemetry-gps-receivers` event (MAVLink GPS_RAW_INT = id 0, GPS2_RAW = id 1) and a log import's
/// sample (the log's receiver instance).
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct GpsReceiverData {
    pub id: u8,
    /// Unified fix scale, see `FIX_NONE` … `FIX_DGPS`.
    pub fix_type: u8,
    /// MAVLink `GPS_FIX_TYPE` as sent: 0 no receiver, 1 no fix, 2 2D, 3 3D, 4 DGPS, 5 RTK float,
    /// 6 RTK fixed, 7 static, 8 PPP.
    pub fix_raw: u8,
    pub num_sat: u8,
    pub hdop: Option<f64>,
    pub lat: f64,     // decimal degrees
    pub lon: f64,     // decimal degrees
    pub alt_msl: f64, // meters
    // The rest is `None` where the receiver or the firmware does not report it.
    pub vdop: Option<f64>,
    pub h_acc_m: Option<f64>,
    pub v_acc_m: Option<f64>,
    pub speed_ms: Option<f64>,
    pub course_deg: Option<f64>,
    /// Heading of a dual-antenna receiver.
    pub yaw_deg: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AltitudeData {
    pub altitude: f64, // cm → meters
    pub vario: f64,    // cm/s → m/s
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AnalogData {
    pub voltage: f64,     // V (0.01V units → V)
    pub mah_drawn: u32,
    pub rssi: u16,
    pub current: f64,     // A (0.01A units → A)
    pub power: f64,       // W (0.01W units → W)
    pub battery_percentage: u8,
    pub cell_count: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StatusData {
    pub arming_flags: u32,
    pub flight_mode_flags: u32,
    pub cpu_load: u16,
    pub sensor_status: u16,
    /// MSP RC OVERRIDE box (permanent ID 50) currently active. Not a flight mode, so it never appears
    /// in `flight_mode_flags` — surfaced separately as the RC-control engage trigger (serial RX: we
    /// start streaming RAW_RC when the pilot flips this on the TX). `#[serde(default)]` keeps older
    /// recorded payloads loadable.
    #[serde(default)]
    pub msp_rc_override: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct SensorStatusData {
    pub gyro: u8,        // hardwareSensorStatus_e: 0=NONE, 1=OK, 2=UNAVAILABLE, 3=UNHEALTHY
    pub acc: u8,
    pub mag: u8,
    pub baro: u8,
    pub gps: u8,
    pub rangefinder: u8,
    pub pitot: u8,
    pub opflow: u8,
    /// Pre-arm readiness (MAVLink only, from SYS_STATUS PREARM_CHECK bit): 0=unknown, 1=ready, 2=blocked.
    /// INAV leaves this 0 — it reports arming-blockers via the armingFlags bitfield instead.
    pub prearm: u8,
    /// RC receiver health (MAVLink only, from SYS_STATUS RC_RECEIVER sensor bit): 0=none/absent,
    /// 1=OK (live valid RC input — any source, incl. a MAVLink-RC override like SIYI), 3=unhealthy
    /// (failsafe / stale). INAV leaves this 0 (MSP has no equivalent bit; its RC presence is handled via
    /// MSP RC OVERRIDE). Used to unlock stick-flown modes when a real transmitter drives the FC.
    pub rc_receiver: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AirspeedData {
    pub airspeed: f64, // cm/s → m/s
}

/// One battery monitor instance for the `telemetry-batteries` event. ArduPilot/PX4 report several of
/// these in parallel (one per configured monitor, keyed by `id`); INAV has a single battery. See
/// docs/active/MULTI_BATTERY.md.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BatteryInstanceData {
    pub id: u8,
    pub voltage: f64,
    pub current: f64,
    pub mah_drawn: u32,
    pub percentage: u8,
    pub cell_count: u8,
    pub temperature: Option<f64>, // °C, when the monitor reports it
}

/// MSP2_INAV_MISC2 (0x203A): FC throttle output + timers. Small message added to the regular poller —
/// `throttle_pct` drives the Speed widget's throttle bar; `uptime_s`/`flight_time_s` ride along for
/// upcoming flight-timer use.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Misc2Data {
    pub throttle_pct: u8,   // 0–100, getThrottlePercent(true)
    pub auto_throttle: bool, // navigation is controlling throttle
    pub uptime_s: u32,       // seconds since boot
    pub flight_time_s: u32,  // seconds since first arm
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WindData {
    /// Bearing the wind blows FROM, degrees (meteorological convention; ArduPilot WIND.direction).
    pub direction_from_deg: f64,
    /// Horizontal wind speed (m/s).
    pub speed_ms: f64,
}

/// Unified RC-link statistics (RC Link widget). Every field is optional: each protocol fills only what
/// it can (LTM/MAVLink/INAV-pre-9.1 = RSSI only; SmartPort = RSSI + LQ; CRSF = RSSI dBm + LQ + SNR), and
/// the widget shows present fields and hides the rest. `rssi_percent` is normalized at the source (which
/// knows its own raw scale) so the frontend never has to guess the protocol's RSSI range.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LinkStatsData {
    pub rssi_percent: Option<f32>, // 0–100, normalized
    pub rssi_dbm: Option<i16>,     // raw dBm (negative), when the protocol reports it (CRSF, INAV 9.1+)
    pub lq: Option<u8>,            // link quality 0–100
    pub snr_db: Option<i8>,        // signal-to-noise ratio, dB (CRSF, INAV 9.1+)
}

impl LinkStatsData {
    /// RSSI-only link from a 0–1023 INAV-scale value (INAV `MSPV2_INAV_ANALOG`; LTM after its
    /// 0–254→0–1023 mapping). Out-of-range values are clamped.
    pub fn from_rssi_1023(rssi: u16) -> Self {
        Self {
            rssi_percent: Some((rssi.min(1023) as f32) / 1023.0 * 100.0),
            ..Default::default()
        }
    }

    /// Map a CRSF/ELRS uplink RSSI in dBm to a 0–100 percentage. Linear over the usable window
    /// −50 dBm (close, 100 %) … −120 dBm (sensitivity floor, 0 %) — the convention OpenTX/Yaapu use.
    pub fn dbm_to_percent(dbm: i16) -> f32 {
        (((dbm as f32) + 120.0) / 70.0 * 100.0).clamp(0.0, 100.0)
    }
}

/// GPS quality statistics (from MSP_GPSSTATISTICS 166)
#[derive(Debug, Clone, Serialize)]
pub struct GpsStatsData {
    pub hdop: f64,
    /// Estimated horizontal/vertical position error (raw INAV units, cm). `None` if the firmware's
    /// payload is too short to contain them.
    pub eph: Option<f64>,
    pub epv: Option<f64>,
}

/// Navigation status (from MSP_NAV_STATUS 121) — the currently targeted waypoint.
#[derive(Debug, Clone, Serialize)]
pub struct NavStatusData {
    pub active_wp_number: u8, // FC's current target WP (0 = not navigating a mission)
    pub nav_state: u8,
}

/// Generic telemetry payload wrapper for Tauri events
#[derive(Debug, Clone, Serialize)]
#[serde(untagged)]
pub enum TelemetryPayload {
    Attitude(AttitudeData),
    Gps(GpsData),
    Altitude(AltitudeData),
    Analog(AnalogData),
    Status(StatusData),
    SensorStatus(SensorStatusData),
    Airspeed(AirspeedData),
    GpsStats(GpsStatsData),
    NavStatus(NavStatusData),
    LinkStats(LinkStatsData),
    Wind(WindData),
    Misc2(Misc2Data),
}

/// Map MSP code to Tauri event name
pub fn event_name_for_code(code: u16) -> String {
    match code {
        MSP_ATTITUDE => "telemetry-attitude".into(),
        MSP_RAW_GPS => "telemetry-gps".into(),
        MSP_ALTITUDE => "telemetry-altitude".into(),
        MSPV2_INAV_ANALOG => "telemetry-analog".into(),
        MSPV2_INAV_STATUS => "telemetry-status".into(),
        MSP_SENSOR_STATUS => "telemetry-sensor-status".into(),
        MSPV2_INAV_AIR_SPEED => "telemetry-airspeed".into(),
        MSP_GPSSTATISTICS => "telemetry-gps-stats".into(),
        MSP_NAV_STATUS => "telemetry-nav-status".into(),
        MSP2_INAV_GET_LINK_STATS => "telemetry-linkstats".into(),
        MSP2_INAV_WIND => "telemetry-wind".into(),
        MSP2_INAV_MISC2 => "telemetry-misc2".into(),
        _ => format!("telemetry-0x{:04X}", code),
    }
}

/// Decode a raw MSP payload into a structured telemetry event
pub fn decode_telemetry(code: u16, payload: &[u8], box_ids: &[u8]) -> TelemetryPayload {
    match code {
        MSP_ATTITUDE => decode_attitude(payload),
        MSP_RAW_GPS => decode_gps(payload),
        MSP_ALTITUDE => decode_altitude(payload),
        MSPV2_INAV_ANALOG => decode_analog(payload),
        MSPV2_INAV_STATUS => decode_status(payload, box_ids),
        MSP_SENSOR_STATUS => decode_sensor_status(payload),
        MSPV2_INAV_AIR_SPEED => decode_airspeed(payload),
        MSP_GPSSTATISTICS => decode_gps_statistics(payload),
        MSP_NAV_STATUS => decode_nav_status_event(payload),
        MSP2_INAV_GET_LINK_STATS => decode_link_stats(payload),
        MSP2_INAV_WIND => decode_wind(payload),
        MSP2_INAV_MISC2 => decode_misc2(payload),
        _ => {
            log::warn!("No decoder for MSP 0x{:04X}", code);
            TelemetryPayload::Attitude(AttitudeData {
                roll: 0.0,
                pitch: 0.0,
                yaw: 0.0,
            })
        }
    }
}

// ── Decoders ─────────────────────────────────────────────────────────

/// MSP_NAV_STATUS (121): the FC's current navigation/target-waypoint state. Reuses the
/// mission codec's decoder; on a malformed payload, reports "not navigating" (0).
fn decode_nav_status_event(payload: &[u8]) -> TelemetryPayload {
    match crate::mission::codec::decode_nav_status(payload) {
        Ok(s) => TelemetryPayload::NavStatus(NavStatusData {
            active_wp_number: s.active_wp_number,
            nav_state: s.nav_state,
        }),
        Err(_) => TelemetryPayload::NavStatus(NavStatusData { active_wp_number: 0, nav_state: 0 }),
    }
}

/// MSP2_INAV_GET_LINK_STATS (0x2103, INAV 9.1+): [uplinkRSSI:u8 (=−dBm), uplinkLQ:u8 (%), uplinkSNR:i8 (dB)].
/// INAV sends the RSSI as the negated magnitude (`(uint8_t)-uplinkRSSI`), so the true dBm is −byte0.
fn decode_link_stats(payload: &[u8]) -> TelemetryPayload {
    if payload.len() < 3 {
        return TelemetryPayload::LinkStats(LinkStatsData::default());
    }
    let rssi_dbm = -(payload[0] as i16);
    let lq = payload[1];
    let snr = payload[2] as i8;
    TelemetryPayload::LinkStats(LinkStatsData {
        rssi_percent: Some(LinkStatsData::dbm_to_percent(rssi_dbm)),
        rssi_dbm: Some(rssi_dbm),
        lq: Some(lq),
        snr_db: Some(snr),
    })
}

fn read_i16(buf: &[u8], offset: usize) -> i16 {
    if offset + 1 < buf.len() {
        i16::from_le_bytes([buf[offset], buf[offset + 1]])
    } else {
        0
    }
}

fn read_u16(buf: &[u8], offset: usize) -> u16 {
    if offset + 1 < buf.len() {
        u16::from_le_bytes([buf[offset], buf[offset + 1]])
    } else {
        0
    }
}

fn read_i32(buf: &[u8], offset: usize) -> i32 {
    if offset + 3 < buf.len() {
        i32::from_le_bytes([buf[offset], buf[offset + 1], buf[offset + 2], buf[offset + 3]])
    } else {
        0
    }
}

fn read_u32(buf: &[u8], offset: usize) -> u32 {
    if offset + 3 < buf.len() {
        u32::from_le_bytes([buf[offset], buf[offset + 1], buf[offset + 2], buf[offset + 3]])
    } else {
        0
    }
}

/// MSP_ATTITUDE (108): [roll:i16, pitch:i16, yaw:i16] — tenths of degrees
fn decode_attitude(payload: &[u8]) -> TelemetryPayload {
    TelemetryPayload::Attitude(AttitudeData {
        roll: read_i16(payload, 0) as f64 / 10.0,
        pitch: read_i16(payload, 2) as f64 / 10.0,
        yaw: read_i16(payload, 4) as f64, // MSP yaw is whole degrees
    })
}

/// MSP_RAW_GPS (106): [fixType:u8, numSat:u8, lat:i32, lon:i32, alt:i16, speed:u16, cog:u16]
fn decode_gps(payload: &[u8]) -> TelemetryPayload {
    let fix_type = if !payload.is_empty() { payload[0] } else { 0 };
    let num_sat = if payload.len() > 1 { payload[1] } else { 0 };

    TelemetryPayload::Gps(GpsData {
        fix_type,
        num_sat,
        lat: read_i32(payload, 2) as f64 / 1e7,
        lon: read_i32(payload, 6) as f64 / 1e7,
        alt_msl: read_i16(payload, 10) as f64, // meters
        ground_speed: read_u16(payload, 12) as f64 / 100.0, // cm/s → m/s
        course: read_u16(payload, 14) as f64 / 10.0, // decidegrees → degrees
    })
}

/// MSP_ALTITUDE (109): [altitude:i32, vario:i16] — cm, cm/s
fn decode_altitude(payload: &[u8]) -> TelemetryPayload {
    TelemetryPayload::Altitude(AltitudeData {
        altitude: read_i32(payload, 0) as f64 / 100.0, // cm → m
        vario: read_i16(payload, 4) as f64 / 100.0,    // cm/s → m/s
    })
}

/// MSPV2_INAV_ANALOG (0x2002): Extended battery/power data
/// Layout: [batteryFlags:u8, vbat:u16, amperage:i16, powerDraw:u32,
///          mAhDrawn:u32, mWhDrawn:u32, remainingCapacity:u32,
///          percentageRemaining:u8, rssi:u16]
fn decode_analog(payload: &[u8]) -> TelemetryPayload {
    let battery_flags = if !payload.is_empty() { payload[0] } else { 0 };
    let cell_count = (battery_flags >> 4) & 0x0F;

    TelemetryPayload::Analog(AnalogData {
        voltage: read_u16(payload, 1) as f64 / 100.0,     // 0.01V → V
        current: read_i16(payload, 3) as f64 / 100.0,     // 0.01A → A
        power: read_u32(payload, 5) as f64 / 100.0,       // 0.01W → W
        mah_drawn: read_u32(payload, 9),                    // mAh
        battery_percentage: if payload.len() > 21 { payload[21] } else { 0 },
        rssi: read_u16(payload, 22),
        cell_count,
    })
}

/// Map an INAV **permanent box ID** to our FLIGHT_MODE bitmask position.
///
/// CRITICAL: MSP_BOXIDS (and therefore the active-modes bitmask) reports the **`permanentId`**
/// field from INAV `fc/fc_msp_box.c` `boxes[]` — NOT the `boxId_e` enum ordinal. The two differ
/// for most boxes (e.g. BOXNAVWP: enum 19 but permanentId 28; BOXTURNASSIST: enum 26 but
/// permanentId 35). The permanentId is STABLE across releases (that is its entire purpose), so a
/// permanentId table is version-robust. Output bits match `runtime_config.h` flightModeFlags_e and
/// `trackColors.ts` FLIGHT_MODE. (An earlier version used the enum ordinals → NAV_WP decoded as
/// AUTO_TUNE and TURN_ASSIST as NAV_COURSE_HOLD, so a flown mission showed "Cruise" not "Mission".)
fn box_id_to_flight_mode_bit(box_id: usize) -> Option<u32> {
    match box_id {
        1  => Some(1 << 0),   // BOXANGLE         → ANGLE_MODE
        2  => Some(1 << 1),   // BOXHORIZON       → HORIZON_MODE
        5  => Some(1 << 2),   // BOXHEADINGHOLD   → HEADING_MODE
        3  => Some(1 << 3),   // BOXNAVALTHOLD    → NAV_ALTHOLD_MODE
        10 => Some(1 << 4),   // BOXNAVRTH        → NAV_RTH_MODE
        11 => Some(1 << 5),   // BOXNAVPOSHOLD    → NAV_POSHOLD_MODE
        6  => Some(1 << 6),   // BOXHEADFREE      → HEADFREE_MODE
        36 => Some(1 << 7),   // BOXNAVLAUNCH     → NAV_LAUNCH_MODE
        12 => Some(1 << 8),   // BOXMANUAL        → MANUAL_MODE
        27 => Some(1 << 9),   // BOXFAILSAFE      → FAILSAFE_MODE
        21 => Some(1 << 10),  // BOXAUTOTUNE      → AUTO_TUNE
        28 => Some(1 << 11),  // BOXNAVWP         → NAV_WP_MODE
        45 => Some(1 << 12),  // BOXNAVCOURSEHOLD → NAV_COURSE_HOLD_MODE
        53 => Some(1 << 12),  // BOXNAVCRUISE     → NAV_COURSE_HOLD_MODE (cruise = course hold + alt; shares display)
        34 => Some(1 << 13),  // BOXFLAPERON      → FLAPERON
        35 => Some(1 << 14),  // BOXTURNASSIST    → TURN_ASSISTANT
        52 => Some(1 << 15),  // BOXTURTLE        → TURTLE_MODE
        56 => Some(1 << 16),  // BOXSOARING       → SOARING_MODE
        64 => Some(1 << 17),  // BOXANGLEHOLD     → ANGLEHOLD_MODE
        // NAV_FW_AUTOLAND (1<<18) has no box → not detectable live; appears only in logged flags (replay).
        _  => None,
    }
}

/// Parse the activeModes packed bitmask from MSPV2_INAV_STATUS payload
/// and convert INAV box IDs to our FLIGHT_MODE bitmask.
///
/// IMPORTANT: INAV packs activeModes by INDEX into the configured box list,
/// NOT by permanent box ID. We need the box_ids mapping from MSP_BOXIDS (119)
/// to correctly translate bit positions → permanent IDs → flight mode flags.
///
/// Payload layout: [...13 bytes header...][activeModes bytes][mixerProfile:u8]
fn parse_active_modes(payload: &[u8], box_ids: &[u8]) -> u32 {
    if payload.len() < 15 {
        return 0; // Payload too short to contain activeModes
    }
    let modes_start = 13;
    let modes_end = payload.len() - 1; // last byte is mixerProfile
    let modes_bytes = &payload[modes_start..modes_end];

    let mut flags: u32 = 0;
    let mut active_box_ids: Vec<usize> = Vec::new();
    for (byte_idx, &byte) in modes_bytes.iter().enumerate() {
        for bit in 0..8usize {
            if byte & (1 << bit) != 0 {
                let bit_index = byte_idx * 8 + bit;
                // Translate bit index → permanent box ID using the MSP_BOXIDS mapping. Without the
                // mapping (BOXIDS not received yet) a bit index is NOT a permanent ID — the old
                // index-as-ID fallback produced confidently wrong modes (whatever box the pilot
                // configured at that position), so we report no mode instead until BOXIDS arrives.
                if bit_index >= box_ids.len() {
                    continue;
                }
                let permanent_id = box_ids[bit_index] as usize;
                active_box_ids.push(permanent_id);
                if let Some(flag) = box_id_to_flight_mode_bit(permanent_id) {
                    flags |= flag;
                }
            }
        }
    }
    log::debug!("[MSP-MODES] payload_len={}, modes_bytes={}, active_box_ids={:?}, flags=0x{:05X}",
        payload.len(), modes_bytes.len(), active_box_ids, flags);

    // Mirror INAV firmware logic from processRcModes():
    // When a NAV mode (ALTHOLD, POSHOLD, RTH, WP, LAUNCH) is active but no explicit
    // stabilization mode (ANGLE, HORIZON, MANUAL) was selected via RC switch,
    // INAV implicitly enables ANGLE_MODE for safety.
    const ANGLE: u32      = 1 << 0;
    const HORIZON: u32    = 1 << 1;
    const NAV_ALTHOLD: u32 = 1 << 3;
    const NAV_RTH: u32    = 1 << 4;
    const NAV_POSHOLD: u32 = 1 << 5;
    const NAV_LAUNCH: u32 = 1 << 7;
    const MANUAL: u32     = 1 << 8;
    const NAV_WP: u32     = 1 << 11;

    let has_nav = flags & (NAV_ALTHOLD | NAV_RTH | NAV_POSHOLD | NAV_LAUNCH | NAV_WP) != 0;
    let has_stab = flags & (ANGLE | HORIZON | MANUAL) != 0;
    if has_nav && !has_stab {
        flags |= ANGLE;
        log::debug!("[MSP-MODES] Implicit ANGLE from NAV mode, flags=0x{:05X}", flags);
    }

    flags
}

/// INAV permanent box ID for MSP RC OVERRIDE (the box that makes the FC accept MSP-injected RC).
const BOX_MSP_RC_OVERRIDE: usize = 50;

/// Whether a given permanent box ID is currently active, read from the MSPV2_INAV_STATUS activeModes
/// bitset (indexed by MSP_BOXIDS order, translated to permanent IDs). Used for the RC-control engage
/// trigger: the override box is not a flight mode, so `parse_active_modes` (which keeps only flight
/// modes) drops it — we check it directly here.
fn box_active(payload: &[u8], box_ids: &[u8], target: usize) -> bool {
    if payload.len() < 15 {
        return false;
    }
    let modes_bytes = &payload[13..payload.len() - 1];
    for (byte_idx, &byte) in modes_bytes.iter().enumerate() {
        for bit in 0..8usize {
            if byte & (1 << bit) != 0 {
                let bit_index = byte_idx * 8 + bit;
                // Same rule as parse_active_modes: no BOXIDS mapping → no claim (a raw bit index is
                // not a permanent ID, and a false OVERRIDE positive would start RC streaming).
                if bit_index >= box_ids.len() {
                    continue;
                }
                if box_ids[bit_index] as usize == target {
                    return true;
                }
            }
        }
    }
    false
}

/// MSPV2_INAV_STATUS (0x2000): comprehensive FC status
/// Layout: [cycleTime:u16, i2cErrors:u16, sensorStatus:u16, cpuLoad:u16,
///          profileAndBattProfile:u8, armingFlags:u32, activeModes:..., mixerProfile:u8]
fn decode_status(payload: &[u8], box_ids: &[u8]) -> TelemetryPayload {
    let sensor_status = read_u16(payload, 4);
    let cpu_load = read_u16(payload, 6);
    let arming_flags = read_u32(payload, 9);
    let flight_mode_flags = parse_active_modes(payload, box_ids);

    TelemetryPayload::Status(StatusData {
        arming_flags,
        flight_mode_flags,
        cpu_load,
        sensor_status,
        msp_rc_override: box_active(payload, box_ids, BOX_MSP_RC_OVERRIDE),
    })
}

/// What the FC Config Status tab needs from MSPV2_INAV_STATUS beyond `telemetry-status` (event `telemetry-system`).
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct InavSystemData {
    pub cycle_time_us: u16,
    pub i2c_errors: u16,
    /// Permanent box ids of every active mode; empty until MSP_BOXIDS has answered.
    pub active_boxes: Vec<u8>,
}

/// Permanent ids of the boxes set in an activeModes bitset (indexed in MSP_BOXIDS order).
pub fn active_box_ids(modes: &[u8], box_ids: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    for (byte_idx, &byte) in modes.iter().enumerate() {
        for bit in 0..8usize {
            if byte & (1 << bit) != 0 {
                if let Some(&id) = box_ids.get(byte_idx * 8 + bit) {
                    out.push(id);
                }
            }
        }
    }
    out
}

pub fn decode_inav_system(payload: &[u8], box_ids: &[u8]) -> InavSystemData {
    let modes = if payload.len() >= 15 { &payload[13..payload.len() - 1] } else { &[][..] };
    InavSystemData {
        cycle_time_us: read_u16(payload, 0),
        i2c_errors: read_u16(payload, 2),
        active_boxes: active_box_ids(modes, box_ids),
    }
}

/// MSP_SENSOR_STATUS (151): per-sensor hardware health
/// Layout: [overallHealth:u8, gyro:u8, acc:u8, mag:u8, baro:u8,
///          gps:u8, rangefinder:u8, pitot:u8, opflow:u8]
/// Values: 0=NONE, 1=OK, 2=UNAVAILABLE, 3=UNHEALTHY
fn decode_sensor_status(payload: &[u8]) -> TelemetryPayload {
    TelemetryPayload::SensorStatus(SensorStatusData {
        gyro: if payload.len() > 1 { payload[1] } else { 0 },
        acc: if payload.len() > 2 { payload[2] } else { 0 },
        mag: if payload.len() > 3 { payload[3] } else { 0 },
        baro: if payload.len() > 4 { payload[4] } else { 0 },
        gps: if payload.len() > 5 { payload[5] } else { 0 },
        rangefinder: if payload.len() > 6 { payload[6] } else { 0 },
        pitot: if payload.len() > 7 { payload[7] } else { 0 },
        opflow: if payload.len() > 8 { payload[8] } else { 0 },
        prearm: 0, // INAV signals arming-blockers via armingFlags, not the sensor status
        rc_receiver: 0, // MAVLink-only signal (SYS_STATUS); INAV RC presence is via MSP RC OVERRIDE
    })
}

/// MSPV2_INAV_AIR_SPEED (0x2009): [airspeed:i32] — cm/s
fn decode_airspeed(payload: &[u8]) -> TelemetryPayload {
    TelemetryPayload::Airspeed(AirspeedData {
        airspeed: read_i32(payload, 0) as f64 / 100.0, // cm/s → m/s
    })
}

/// MSP2_INAV_WIND (0x2231): [speed:u16 cm/s, angle:u16 deg, flags:u8] — INAV 10.0+ (PR #11611).
/// `angle` is the bearing the air moves TOWARD: `getEstimatedHorizontalWindSpeed()` takes `atan2` over
/// the earth-frame wind *velocity* vector (X = north, Y = east) and the OSD arrow points that way
/// unchanged. Everything here — like ArduPilot's WIND.direction — speaks the meteorological FROM
/// bearing, so it is turned around. Speed reads 0 while the estimate is invalid (flags bit 0 clear).
fn decode_wind(payload: &[u8]) -> TelemetryPayload {
    TelemetryPayload::Wind(WindData {
        direction_from_deg: (read_u16(payload, 2) as f64 + 180.0) % 360.0,
        speed_ms: if wind_estimate_valid(payload) {
            read_u16(payload, 0) as f64 / 100.0
        } else {
            0.0
        },
    })
}

/// Bit 0 of the MSP2_INAV_WIND flags byte — the FC's `isEstimatedWindSpeedValid()`.
fn wind_estimate_valid(payload: &[u8]) -> bool {
    payload.len() > 4 && (payload[4] & 0x01) != 0
}

/// MSP2_INAV_MISC2 (0x203A): [uptime_s:u32, flight_time_s:u32, throttle_pct:u8, auto_throttle:u8].
/// Throttle is the FC's applied output percent (incl. nav-controlled). 10-byte payload.
fn decode_misc2(payload: &[u8]) -> TelemetryPayload {
    TelemetryPayload::Misc2(Misc2Data {
        uptime_s: read_u32(payload, 0),
        flight_time_s: read_u32(payload, 4),
        throttle_pct: if payload.len() > 8 { payload[8] } else { 0 },
        auto_throttle: payload.len() > 9 && payload[9] != 0,
    })
}

/// MSP_GPSSTATISTICS (166): [lastMessageDt:u16, errors:u32, timeouts:u32, packetCount:u32,
///                            hdop:u16, eph:u16, epv:u16, hwVersion:u8]
/// HDOP is a raw u16, scaled * 100 by INAV (e.g. 100 = HDOP 1.00).
///
/// `lastMessageDt` is a **u16**, not a u32 (INAV `src/main/fc/fc_msp.c`, unchanged from 7.0 to
/// master, which only appends `hwVersion`). Reading it as 32 bits shifted every later field by two
/// bytes, so `eph` was reported as the HDOP.
fn decode_gps_statistics(payload: &[u8]) -> TelemetryPayload {
    let hdop_raw = read_u16(payload, 14); // bytes 14–15
    let hdop = hdop_raw as f64 / 100.0;
    // eph (16–17) / epv (18–19) ride along in the same message — captured for the recorder.
    let eph = if payload.len() >= 18 { Some(read_u16(payload, 16) as f64) } else { None };
    let epv = if payload.len() >= 20 { Some(read_u16(payload, 18) as f64) } else { None };
    log::debug!("[GPS-STATS] hdop_raw={} hdop={:.2} eph={:?} epv={:?}", hdop_raw, hdop, eph, epv);
    TelemetryPayload::GpsStats(GpsStatsData { hdop, eph, epv })
}

/// Feed decoded telemetry data to the flight recorder.
/// Decodes the raw payload again (cheap) to pass typed data to the recorder.
pub fn feed_recorder(code: u16, payload: &[u8], recorder: &mut FlightRecorder, box_ids: &[u8]) {
    match code {
        MSP_ATTITUDE => {
            let data = AttitudeData {
                roll: read_i16(payload, 0) as f64 / 10.0,
                pitch: read_i16(payload, 2) as f64 / 10.0,
                yaw: read_i16(payload, 4) as f64, // MSP yaw is whole degrees
            };
            recorder.on_attitude(&data);
        }
        MSP_RAW_GPS => {
            let data = GpsData {
                fix_type: if !payload.is_empty() { payload[0] } else { 0 },
                num_sat: if payload.len() > 1 { payload[1] } else { 0 },
                lat: read_i32(payload, 2) as f64 / 1e7,
                lon: read_i32(payload, 6) as f64 / 1e7,
                alt_msl: read_i16(payload, 10) as f64,
                ground_speed: read_u16(payload, 12) as f64 / 100.0,
                course: read_u16(payload, 14) as f64 / 10.0,
            };
            recorder.on_gps(&data);
        }
        MSP_ALTITUDE => {
            let data = AltitudeData {
                altitude: read_i32(payload, 0) as f64 / 100.0,
                vario: read_i16(payload, 4) as f64 / 100.0,
            };
            recorder.on_altitude(&data);
        }
        MSPV2_INAV_ANALOG => {
            let data = AnalogData {
                voltage: read_u16(payload, 1) as f64 / 100.0,
                current: read_i16(payload, 3) as f64 / 100.0,
                power: read_u32(payload, 5) as f64 / 100.0,
                mah_drawn: read_u32(payload, 9),
                battery_percentage: if payload.len() > 21 { payload[21] } else { 0 },
                rssi: read_u16(payload, 22),
                cell_count: if !payload.is_empty() { (payload[0] >> 4) & 0x0F } else { 0 },
            };
            recorder.on_analog(&data);
        }
        MSPV2_INAV_STATUS => {
            let data = StatusData {
                arming_flags: read_u32(payload, 9),
                flight_mode_flags: parse_active_modes(payload, box_ids),
                cpu_load: read_u16(payload, 6),
                sensor_status: read_u16(payload, 4),
                msp_rc_override: box_active(payload, box_ids, BOX_MSP_RC_OVERRIDE),
            };
            recorder.on_status(&data);
        }
        MSPV2_INAV_AIR_SPEED => {
            let data = AirspeedData {
                airspeed: read_i32(payload, 0) as f64 / 100.0,
            };
            recorder.on_airspeed(&data);
        }
        MSP2_INAV_MISC2 => {
            if let TelemetryPayload::Misc2(data) = decode_misc2(payload) {
                recorder.on_misc2(&data);
            }
        }
        MSP2_INAV_WIND => {
            // Only a valid estimate is worth storing: an invalid one decodes to 0 m/s, which would read
            // back on replay as a measured dead calm.
            if wind_estimate_valid(payload) {
                if let TelemetryPayload::Wind(data) = decode_wind(payload) {
                    recorder.on_wind(&data);
                }
            }
        }
        MSP_NAV_STATUS => {
            // Mission context (target WP + nav state) — recorded so replay matches the live map.
            if let Ok(s) = crate::mission::codec::decode_nav_status(payload) {
                recorder.on_nav_status(&NavStatusData {
                    active_wp_number: s.active_wp_number,
                    nav_state: s.nav_state,
                });
            }
        }
        MSP_GPSSTATISTICS => {
            if let TelemetryPayload::GpsStats(data) = decode_gps_statistics(payload) {
                recorder.on_gps_stats(&data);
            }
        }
        MSP_SENSOR_STATUS => {
            if let TelemetryPayload::SensorStatus(data) = decode_sensor_status(payload) {
                recorder.on_sensor_status(&data);
            }
        }
        MSP2_INAV_GET_LINK_STATS => {
            // INAV 9.1+ real RC link stats (dBm / LQ / SNR) → recorded for replay.
            if let TelemetryPayload::LinkStats(data) = decode_link_stats(payload) {
                recorder.on_linkstats(&data);
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wind_angle_is_turned_from_inav_toward_into_a_from_bearing() {
        // 3.20 m/s (320 cm/s) blowing toward 090° → the wind comes FROM 270°.
        let payload = [0x40, 0x01, 0x5A, 0x00, 0x01];
        match decode_telemetry(MSP2_INAV_WIND, &payload, &[]) {
            TelemetryPayload::Wind(w) => {
                assert!((w.speed_ms - 3.2).abs() < 1e-9, "speed {}", w.speed_ms);
                assert!((w.direction_from_deg - 270.0).abs() < 1e-9, "dir {}", w.direction_from_deg);
            }
            other => panic!("expected Wind, got {other:?}"),
        }
        // Wrap, and an invalid estimate: toward 200° → from 020°, speed suppressed.
        let payload = [0x00, 0x00, 0xC8, 0x00, 0x00];
        match decode_telemetry(MSP2_INAV_WIND, &payload, &[]) {
            TelemetryPayload::Wind(w) => {
                assert_eq!(w.speed_ms, 0.0, "invalid estimate must not report a speed");
                assert!((w.direction_from_deg - 20.0).abs() < 1e-9, "dir {}", w.direction_from_deg);
            }
            other => panic!("expected Wind, got {other:?}"),
        }
    }

    #[test]
    fn test_decode_attitude() {
        // roll=45.0° (450), pitch=-10.5° (-105), yaw=270
        let payload = [
            0xC2, 0x01, // 450 → 45.0°
            0x97, 0xFF, // -105 → -10.5°
            0x0E, 0x01, // 270
        ];
        match decode_telemetry(MSP_ATTITUDE, &payload, &[]) {
            TelemetryPayload::Attitude(a) => {
                assert!((a.roll - 45.0).abs() < 0.01);
                assert!((a.pitch - (-10.5)).abs() < 0.01);
                assert_eq!(a.yaw, 270.0);
            }
            _ => panic!("Expected Attitude"),
        }
    }

    #[test]
    fn test_decode_gps() {
        // fixType=2, numSat=12, lat=51.505*1e7, lon=-0.09*1e7, alt=100m, speed=500cm/s, cog=1800
        let mut payload = vec![2u8, 12];
        payload.extend_from_slice(&515050000i32.to_le_bytes()); // lat
        payload.extend_from_slice(&(-900000i32).to_le_bytes()); // lon
        payload.extend_from_slice(&100i16.to_le_bytes());       // alt
        payload.extend_from_slice(&500u16.to_le_bytes());       // speed
        payload.extend_from_slice(&1800u16.to_le_bytes());      // cog

        match decode_telemetry(MSP_RAW_GPS, &payload, &[]) {
            TelemetryPayload::Gps(g) => {
                assert_eq!(g.fix_type, 2);
                assert_eq!(g.num_sat, 12);
                assert!((g.lat - 51.505).abs() < 0.001);
                assert!((g.lon - (-0.09)).abs() < 0.001);
                assert_eq!(g.alt_msl as i16, 100);
                assert!((g.ground_speed - 5.0).abs() < 0.01);
                assert!((g.course - 180.0).abs() < 0.01);
            }
            _ => panic!("Expected Gps"),
        }
    }

    #[test]
    fn test_decode_altitude() {
        // altitude=15000cm (150m), vario=250cm/s (2.5m/s)
        let mut payload = Vec::new();
        payload.extend_from_slice(&15000i32.to_le_bytes());
        payload.extend_from_slice(&250i16.to_le_bytes());

        match decode_telemetry(MSP_ALTITUDE, &payload, &[]) {
            TelemetryPayload::Altitude(a) => {
                assert!((a.altitude - 150.0).abs() < 0.01);
                assert!((a.vario - 2.5).abs() < 0.01);
            }
            _ => panic!("Expected Altitude"),
        }
    }

    #[test]
    fn test_event_names() {
        assert_eq!(event_name_for_code(MSP_ATTITUDE), "telemetry-attitude");
        assert_eq!(event_name_for_code(MSP_RAW_GPS), "telemetry-gps");
        assert_eq!(event_name_for_code(MSPV2_INAV_ANALOG), "telemetry-analog");
        assert_eq!(event_name_for_code(0xFFFF), "telemetry-0xFFFF");
    }

    #[test]
    fn test_default_config() {
        let config = TelemetryConfig::default();
        assert_eq!(config.attitude_rate_hz, 5.0);
        assert_eq!(config.position_rate_hz, 2.0);
        assert!(config.airspeed_enabled);
    }

    #[test]
    fn test_decode_analog_v2() {
        // MSP2_INAV_ANALOG (0x2002) — correct format with batteryFlags at offset 0
        // batteryFlags=0x31 (cellCount=3 in bits 4-7, state in bits 2-3)
        // vbat=1164 (11.64V), amperage=1994 (19.94A), powerDraw=23200 (232.00W)
        // mAhDrawn=500, mWhDrawn=5820, remainingCapacity=4500
        // percentageRemaining=90, rssi=512
        let mut payload = vec![0x31u8]; // batteryFlags: 3 cells, state bits
        payload.extend_from_slice(&1164u16.to_le_bytes());    // vbat = 11.64V
        payload.extend_from_slice(&1994i16.to_le_bytes());    // amperage = 19.94A
        payload.extend_from_slice(&23200u32.to_le_bytes());   // powerDraw = 232.00W
        payload.extend_from_slice(&500u32.to_le_bytes());     // mAhDrawn
        payload.extend_from_slice(&5820u32.to_le_bytes());    // mWhDrawn
        payload.extend_from_slice(&4500u32.to_le_bytes());    // remainingCapacity
        payload.push(90);                                       // percentageRemaining
        payload.extend_from_slice(&512u16.to_le_bytes());     // rssi

        match decode_telemetry(MSPV2_INAV_ANALOG, &payload, &[]) {
            TelemetryPayload::Analog(a) => {
                assert!((a.voltage - 11.64).abs() < 0.01, "voltage: {}", a.voltage);
                assert!((a.current - 19.94).abs() < 0.01, "current: {}", a.current);
                assert!((a.power - 232.0).abs() < 0.01, "power: {}", a.power);
                assert_eq!(a.mah_drawn, 500);
                assert_eq!(a.battery_percentage, 90);
                assert_eq!(a.rssi, 512);
                assert_eq!(a.cell_count, 3);
            }
            _ => panic!("Expected Analog"),
        }
    }

    #[test]
    fn test_decode_status_v2() {
        // MSP2_INAV_STATUS (0x2000) — correct offsets
        let mut payload = Vec::new();
        payload.extend_from_slice(&500u16.to_le_bytes());    // cycleTime
        payload.extend_from_slice(&0u16.to_le_bytes());      // i2cErrors
        payload.extend_from_slice(&0x000Fu16.to_le_bytes()); // sensorStatus (ACC+BARO+MAG+GPS)
        payload.extend_from_slice(&25u16.to_le_bytes());     // cpuLoad
        payload.push(0x00);                                    // profileAndBattProfile
        payload.extend_from_slice(&4u32.to_le_bytes());      // armingFlags (bit 2 = ARMED)

        match decode_telemetry(MSPV2_INAV_STATUS, &payload, &[]) {
            TelemetryPayload::Status(s) => {
                assert_eq!(s.cpu_load, 25);
                assert_eq!(s.arming_flags, 4); // ARMED
                assert_eq!(s.sensor_status, 0x000F);
            }
            _ => panic!("Expected Status"),
        }
    }

    #[test]
    fn test_decode_misc2() {
        // MSP2_INAV_MISC2 (0x203A): uptime_s:u32, flight_time_s:u32, throttle_pct:u8, auto_throttle:u8
        let mut payload = Vec::new();
        payload.extend_from_slice(&3600u32.to_le_bytes()); // uptime = 1h
        payload.extend_from_slice(&125u32.to_le_bytes());  // flight time = 125s
        payload.push(73);                                    // throttle 73%
        payload.push(1);                                     // auto-throttle on

        match decode_telemetry(MSP2_INAV_MISC2, &payload, &[]) {
            TelemetryPayload::Misc2(m) => {
                assert_eq!(m.uptime_s, 3600);
                assert_eq!(m.flight_time_s, 125);
                assert_eq!(m.throttle_pct, 73);
                assert!(m.auto_throttle);
            }
            _ => panic!("Expected Misc2"),
        }
    }

    #[test]
    fn test_decode_sensor_status() {
        // MSP_SENSOR_STATUS (151)
        let payload = [
            1, // overallHealth = OK
            1, // gyro = OK
            1, // acc = OK
            1, // mag = OK
            1, // baro = OK
            1, // gps = OK
            0, // rangefinder = NONE
            0, // pitot = NONE
            0, // opflow = NONE
        ];
        match decode_telemetry(MSP_SENSOR_STATUS, &payload, &[]) {
            TelemetryPayload::SensorStatus(s) => {
                assert_eq!(s.gyro, 1);
                assert_eq!(s.acc, 1);
                assert_eq!(s.mag, 1);
                assert_eq!(s.baro, 1);
                assert_eq!(s.gps, 1);
                assert_eq!(s.rangefinder, 0);
                assert_eq!(s.pitot, 0);
                assert_eq!(s.opflow, 0);
            }
            _ => panic!("Expected SensorStatus"),
        }
    }

    #[test]
    fn test_parse_active_modes_requires_boxids() {
        // MSPV2_INAV_STATUS payload: 13 header bytes + activeModes bytes + mixerProfile.
        let mut payload = vec![0u8; 13];
        payload.push(0b0000_1010); // bit index 1 + 3 set
        payload.push(0); // mixerProfile
        // Without the BOXIDS mapping a bit index is not a permanent ID → no modes, never guessed ones.
        assert_eq!(parse_active_modes(&payload, &[]), 0);
        // With the mapping: index 1 → box 1 (ANGLE), index 3 → box 10 (NAV RTH).
        let box_ids = [0u8, 1, 2, 10];
        assert_eq!(parse_active_modes(&payload, &box_ids), (1 << 0) | (1 << 4));
    }

    #[test]
    fn inav_system_reads_timing_and_active_boxes() {
        let mut payload = Vec::new();
        payload.extend_from_slice(&1000u16.to_le_bytes()); // cycle time
        payload.extend_from_slice(&3u16.to_le_bytes()); // i2c errors
        payload.extend_from_slice(&[0; 9]); // sensors, load, profiles, arming flags
        payload.push(0b0000_0101); // box index 0 + 2
        payload.push(0); // mixer profile
        let s = decode_inav_system(&payload, &[0, 1, 50]);
        assert_eq!(s, InavSystemData { cycle_time_us: 1000, i2c_errors: 3, active_boxes: vec![0, 50] });
        assert!(decode_inav_system(&payload, &[]).active_boxes.is_empty());
    }

    #[test]
    fn test_box_active_requires_boxids() {
        let mut payload = vec![0u8; 13];
        payload.push(0b0000_0100); // bit index 2 set
        payload.push(0);
        assert!(!box_active(&payload, &[], BOX_MSP_RC_OVERRIDE));
        assert!(box_active(&payload, &[0, 1, 50], BOX_MSP_RC_OVERRIDE));
    }
}
