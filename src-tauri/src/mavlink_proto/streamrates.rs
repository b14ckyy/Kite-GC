// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// MAVLink stream rates on connect (ADR-043); the handler's `stream_listener` switches off the rest.
// SET_MESSAGE_INTERVAL lives in the FC's RAM per link and outlasts a reconnect until the FC reboots, so
// full mode must reset what an earlier reduced session changed.

use ::mavlink::ardupilotmega::{MavCmd, MavMessage, COMMAND_LONG_DATA};

use crate::transport::ByteTransport;

use super::codec::{self, MavSequence};

// ── Managed message IDs ──────────────────────────────────────────────────────────────────────
const ID_SYS_STATUS: f32 = 1.0;
const ID_GPS_RAW_INT: f32 = 24.0;
const ID_GPS2_RAW: f32 = 124.0;
const ID_GLOBAL_POSITION_INT: f32 = 33.0;
const ID_MISSION_CURRENT: f32 = 42.0;
const ID_RC_CHANNELS: f32 = 65.0;
const ID_VFR_HUD: f32 = 74.0;
const ID_ATTITUDE: f32 = 30.0;
const ID_BATTERY_STATUS: f32 = 147.0;
const ID_EKF_STATUS_REPORT: f32 = 193.0;
const ID_HOME_POSITION: f32 = 242.0;
const ID_WIND: f32 = 168.0;
const ID_WIND_COV: f32 = 231.0;
const ID_POSITION_TARGET_GLOBAL_INT: f32 = 87.0;
const ID_EXTENDED_SYS_STATE: f32 = 245.0;

// Rate kinds for the wanted messages (resolved against the two settings at apply time).
const R_ATTITUDE: u8 = 0;
const R_POSITION: u8 = 1;
const R_FIXED_1HZ: u8 = 2;
const R_HOME_LOW: u8 = 3;

/// Wanted messages: (message_id, rate_kind). Single source of truth — also drives the reset list.
const WANTED: &[(f32, u8)] = &[
    (ID_ATTITUDE, R_ATTITUDE),
    (ID_GLOBAL_POSITION_INT, R_POSITION),
    // The receivers contribute only fix type / sat count / HDOP (slow-changing) — position, ground
    // speed and course come from the fused GLOBAL_POSITION_INT, so 1 Hz is plenty. The FC sends
    // GPS2_RAW only with a second receiver configured.
    (ID_GPS_RAW_INT, R_FIXED_1HZ),
    (ID_GPS2_RAW, R_FIXED_1HZ),
    // VFR_HUD is consumed only for airspeed — gated on the airspeed module (see apply_stream_rates).
    (ID_VFR_HUD, R_POSITION),
    // WIND (ArduPilot EKF wind estimate) — gated on the wind module (see apply_stream_rates).
    (ID_WIND, R_FIXED_1HZ),
    // WIND_COV carries the same estimate on PX4. Only one of the two is ever requested per FC (see
    // `skip_foreign_wind`); both are gated on the wind module.
    (ID_WIND_COV, R_FIXED_1HZ),
    (ID_SYS_STATUS, R_FIXED_1HZ),
    (ID_BATTERY_STATUS, R_FIXED_1HZ),
    (ID_RC_CHANNELS, R_FIXED_1HZ), // RSSI (link quality)
    (ID_MISSION_CURRENT, R_FIXED_1HZ),
    (ID_EKF_STATUS_REPORT, R_FIXED_1HZ),
    (ID_HOME_POSITION, R_HOME_LOW),
    // FC's active navigation target → the map's Guided marker (FC-confirmed, incl. external GCS
    // changes). Small message; the frontend ignores it outside the guided mode.
    (ID_POSITION_TARGET_GLOBAL_INT, R_FIXED_1HZ),
    // Landed state: on the ground or flying, for the control panel — which switches it off once the
    // vehicle flies and on again at disarm (`mav_landed_state_stream`).
    (ID_EXTENDED_SYS_STATE, R_FIXED_1HZ),
];

/// Full mode's reset on ArduPilot beside WANTED: only ids every 4.5 build with a GPS maps, as 4.5 answers an
/// unknown id with a STATUSTEXT on all links. Build options (SIMSTATE, ESC, EFI, RPM, ADS-B, …), TERRAIN_REPORT
/// and AIRSPEED keep what an earlier reduced session set until the FC reboots.
const RESET_ARDUPILOT: &[f32] = &[
    2.0, 27.0, 29.0, 32.0, 36.0, 62.0, 116.0, 125.0, 127.0, 128.0, 129.0, 132.0, 133.0, 137.0, 143.0,
    152.0, 163.0, 165.0, 178.0, 194.0, 241.0, 11020.0,
];

/// Full mode's reset on PX4 beside WANTED: every stream of PX4's link modes (1.15, 1.18) and the former
/// ballast list. PX4 takes 0 as the mode's default and removes a stream its mode does not carry.
const RESET_PX4: &[f32] = &[
    2.0, 4.0, 8.0, 25.0, 26.0, 27.0, 29.0, 31.0, 32.0, 36.0, 49.0, 62.0, 69.0, 83.0, 85.0, 105.0, 106.0,
    112.0, 116.0, 125.0, 129.0, 132.0, 136.0, 137.0, 141.0, 143.0, 152.0, 163.0, 165.0, 178.0, 192.0,
    225.0, 230.0, 235.0, 241.0, 246.0, 247.0, 250.0, 251.0, 254.0, 263.0, 265.0, 281.0, 284.0, 285.0,
    286.0, 290.0, 291.0, 296.0, 330.0, 331.0, 332.0, 339.0, 350.0, 360.0, 371.0, 380.0, 436.0, 441.0,
    10001.0, 10002.0, 12901.0, 12904.0, 12918.0, 12920.0,
];

/// Whether `msg_id` is one the connect plan sets (a gated one included): the listener leaves it alone.
pub(crate) fn is_wanted(msg_id: u32) -> bool {
    WANTED.iter().any(|&(id, _)| id as u32 == msg_id)
}

/// WIND (168) is ArduPilot's, WIND_COV (231) PX4's: the foreign id is never sent, an unknown id earns a
/// "No ap_message for mavlink id" STATUSTEXT on ArduPilot.
fn skip_foreign_wind(msg_id: f32, is_px4: bool) -> bool {
    (msg_id == ID_WIND && is_px4) || (msg_id == ID_WIND_COV && !is_px4)
}

/// Resolve a rate kind to Hz against the two settings.
fn rate_hz(kind: u8, attitude_hz: f64, position_hz: f64) -> f32 {
    match kind {
        R_ATTITUDE => attitude_hz as f32,
        R_POSITION => position_hz as f32,
        R_HOME_LOW => 0.2,
        _ => 1.0, // R_FIXED_1HZ
    }
}

/// Convert a desired rate (Hz) to a SET_MESSAGE_INTERVAL interval in microseconds.
/// 0 / negative → -1 (disable the message).
fn hz_to_interval_us(hz: f32) -> f32 {
    if hz > 0.0 {
        1_000_000.0 / hz
    } else {
        -1.0
    }
}

/// Reduced mode (the default): the wanted messages at the two knobs, fire-and-forget.
pub fn apply_stream_rates(
    transport: &mut dyn ByteTransport,
    fc_sysid: u8,
    attitude_hz: f64,
    position_hz: f64,
    airspeed_enabled: bool,
    wind_enabled: bool,
    is_px4: bool,
) {
    let header = codec::gcs_header();
    let mut seq = MavSequence::new();

    let mut sent = 0usize;
    for &(msg_id, kind) in WANTED {
        if skip_foreign_wind(msg_id, is_px4) {
            continue;
        }
        // VFR_HUD (airspeed) and the wind estimate each cost an extra message and are gated on their
        // module — sent as -1 when off (not skipped) because SET_MESSAGE_INTERVAL is sticky FC-side
        // across sessions.
        let interval = if (msg_id == ID_VFR_HUD && !airspeed_enabled)
            || ((msg_id == ID_WIND || msg_id == ID_WIND_COV) && !wind_enabled)
        {
            -1.0
        } else {
            hz_to_interval_us(rate_hz(kind, attitude_hz, position_hz))
        };
        if send_set_interval(transport, &header, &mut seq, fc_sysid, msg_id, interval) {
            sent += 1;
        }
    }

    log::info!(
        "MAVLink stream rates (reduced) for sysid={}: attitude={:.0}Hz, position={:.0}Hz, airspeed={}, wind={}, {} SET_MESSAGE_INTERVAL sent",
        fc_sysid, attitude_hz, position_hz, airspeed_enabled, wind_enabled, sent
    );
}

/// The ids full mode resets beside WANTED; the handler sends them paced (`stream_listener`).
pub(crate) fn reset_extra_ids(is_px4: bool) -> impl Iterator<Item = u32> {
    let ids = if is_px4 { RESET_PX4 } else { RESET_ARDUPILOT };
    ids.iter().map(|&id| id as u32)
}

/// Full mode: WANTED back to the FC default (interval 0) in one burst, so the operator's own stream returns;
/// `reset_extra_ids` follows paced.
pub fn reset_stream_rates(transport: &mut dyn ByteTransport, fc_sysid: u8, is_px4: bool) {
    let header = codec::gcs_header();
    let mut seq = MavSequence::new();

    let mut sent = 0usize;
    for &(msg_id, _) in WANTED {
        if skip_foreign_wind(msg_id, is_px4) {
            continue;
        }
        if send_set_interval(transport, &header, &mut seq, fc_sysid, msg_id, 0.0) {
            sent += 1;
        }
    }

    log::info!(
        "MAVLink stream rates (full telemetry) for sysid={}: {} messages reset to the FC default (interval 0), {} more follow paced",
        fc_sysid, sent, reset_extra_ids(is_px4).count()
    );
}

/// MAV_CMD_SET_MESSAGE_INTERVAL (511) to the autopilot. param3..7 stay 0: PX4 1.15 takes param3 as a
/// data rate, ArduPilot 4.6+ denies a non-zero one.
pub(crate) fn set_interval_msg(fc_sysid: u8, msg_id: f32, interval_us: f32) -> MavMessage {
    MavMessage::COMMAND_LONG(COMMAND_LONG_DATA {
        target_system: fc_sysid,
        target_component: 1, // MAV_COMP_ID_AUTOPILOT1
        command: MavCmd::MAV_CMD_SET_MESSAGE_INTERVAL,
        confirmation: 0,
        param1: msg_id,
        param2: interval_us,
        param3: 0.0,
        param4: 0.0,
        param5: 0.0,
        param6: 0.0,
        param7: 0.0,
    })
}

/// Build + write one MAV_CMD_SET_MESSAGE_INTERVAL. Returns true on a successful write.
fn send_set_interval(
    transport: &mut dyn ByteTransport,
    header: &::mavlink::MavHeader,
    seq: &mut MavSequence,
    fc_sysid: u8,
    msg_id: f32,
    interval_us: f32,
) -> bool {
    let cmd = set_interval_msg(fc_sysid, msg_id, interval_us);
    let frame = codec::serialize_v2(header, &cmd, seq);
    match transport.write_bytes(&frame) {
        Ok(()) => true,
        Err(e) => {
            log::warn!("Failed to send SET_MESSAGE_INTERVAL for msg {}: {}", msg_id as u32, e);
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// ArduPilot 4.6 stream members (Dev-Docs active/MAVLINK_STREAM_RATES.md) plus HWSTATUS, which
    /// earlier Kite versions switched off.
    const DOCUMENTED: &[u32] = &[
        27, 116, 129, 29, 137, 143, 295, 1, 125, 11039, 152, 42, 24, 127, 124, 128, 62, 162, 87, 33, 32,
        36, 65, 30, 164, 178, 226, 11020, 194, 195, 11030, 225, 74, 163, 168, 173, 132, 2, 136, 133, 147,
        285, 100, 192, 191, 193, 241, 373, 9005, 246, 301, 165,
    ];

    #[test]
    fn ardupilot_reset_stays_inside_the_documented_tables() {
        for &id in RESET_ARDUPILOT {
            assert!(DOCUMENTED.contains(&(id as u32)), "{} is not in the documented stream tables", id);
            assert!(!is_wanted(id as u32), "{} is reset through WANTED already", id);
        }
        // Unknown to 4.5 or a build option there: each would raise a STATUSTEXT on 4.5.
        for id in [136.0, 295.0, 164.0, 11030.0, 225.0, 226.0, 246.0, 11039.0] {
            assert!(!RESET_ARDUPILOT.contains(&id), "{} must not be reset on ArduPilot", id);
        }
    }

    #[test]
    fn px4_reset_covers_the_former_ballast_and_spares_protected_ids() {
        for id in [2.0, 27.0, 29.0, 36.0, 116.0, 125.0, 129.0, 136.0, 137.0, 143.0, 152.0, 163.0, 165.0, 178.0, 241.0] {
            assert!(RESET_PX4.contains(&id), "{}", id);
        }
        for id in reset_extra_ids(true).chain(reset_extra_ids(false)) {
            assert!(super::super::stream_listener::may_disable(id), "{} is protected or wanted", id);
        }
    }

    #[test]
    fn set_interval_leaves_param3_to_7_zero() {
        let MavMessage::COMMAND_LONG(c) = set_interval_msg(7, 164.0, -1.0) else { panic!("COMMAND_LONG") };
        assert_eq!((c.target_system, c.target_component), (7, 1));
        assert_eq!(c.command, MavCmd::MAV_CMD_SET_MESSAGE_INTERVAL);
        assert_eq!((c.param1, c.param2), (164.0, -1.0));
        assert_eq!([c.param3, c.param4, c.param5, c.param6, c.param7], [0.0; 5]);
    }

    #[test]
    fn wanted_covers_the_gated_ids() {
        for id in [30, 33, 74, 168, 231, 245, 242, 87] {
            assert!(is_wanted(id), "{} must be the plan's", id);
        }
        assert!(!is_wanted(164) && !is_wanted(11030) && !is_wanted(253));
    }
}
