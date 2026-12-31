// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// MAVLink stream plans per telemetry level (ADR-043, Dev-Docs active/MAVLINK_STREAM_RATES.md). SET_MESSAGE_INTERVAL
// lives in the FC's RAM per link and outlasts a reconnect until the FC reboots, so every level sets or resets each id
// it manages; the handler sends a plan through `stream_sender`.

use ::mavlink::ardupilotmega::{MavCmd, MavMessage, COMMAND_LONG_DATA};
use serde::{Deserialize, Serialize};

use crate::transport::ByteTransport;

use super::codec::{self, MavSequence};

/// Full: the FC's own stream rates. Standard: Kite's set at the two selectors. Low: the same two selectors, the rest slow.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TelemetryLevel {
    Full,
    Standard,
    Low,
}

impl TelemetryLevel {
    pub fn name(self) -> &'static str {
        match self {
            TelemetryLevel::Full => "full",
            TelemetryLevel::Standard => "standard",
            TelemetryLevel::Low => "low",
        }
    }
}

/// The connect-time stream shaping of a link, replayed for every vehicle discovered on it later.
#[derive(Clone, Debug)]
pub struct StreamRateConfig {
    pub level: TelemetryLevel,
    pub attitude_hz: f64,
    pub position_hz: f64,
    pub airspeed_enabled: bool,
    pub wind_enabled: bool,
}

const SYS_STATUS: u32 = 1;
const GPS_RAW_INT: u32 = 24;
const ATTITUDE: u32 = 30;
const GLOBAL_POSITION_INT: u32 = 33;
const MISSION_CURRENT: u32 = 42;
const RC_CHANNELS: u32 = 65;
const VFR_HUD: u32 = 74;
const POSITION_TARGET_GLOBAL_INT: u32 = 87;
const GPS2_RAW: u32 = 124;
const BATTERY_STATUS: u32 = 147;
const WIND: u32 = 168;
const EKF_STATUS_REPORT: u32 = 193;
const WIND_COV: u32 = 231;
const HOME_POSITION: u32 = 242;
pub(crate) const EXTENDED_SYS_STATE: u32 = 245;

/// Every id a plan manages, a gated or switched-off one included: the listener leaves these alone.
const WANTED: &[u32] = &[
    ATTITUDE, GLOBAL_POSITION_INT, GPS_RAW_INT, GPS2_RAW, VFR_HUD, WIND, WIND_COV, SYS_STATUS, BATTERY_STATUS,
    RC_CHANNELS, MISSION_CURRENT, EKF_STATUS_REPORT, HOME_POSITION, POSITION_TARGET_GLOBAL_INT, EXTENDED_SYS_STATE,
];

#[derive(Clone, Copy)]
enum Rate {
    Attitude,
    Position,
    Ms(u32),
    Off,
}

/// A gated id goes out as -1 while its module is off: an interval of an earlier session would stick.
#[derive(Clone, Copy)]
enum Gate {
    Always,
    Airspeed,
    Wind,
}

/// ArduPilot sends all messages of one interval as one burst (a bucket per interval, 10 per link, Plane's defaults
/// and terrain hold up to four), so the 1 Hz status set is spread over three intervals.
const STANDARD: &[(u32, Rate, Gate)] = &[
    (ATTITUDE, Rate::Attitude, Gate::Always),
    (GLOBAL_POSITION_INT, Rate::Position, Gate::Always),
    // Consumed for the airspeed only.
    (VFR_HUD, Rate::Position, Gate::Airspeed),
    (SYS_STATUS, Rate::Ms(900), Gate::Always),
    (RC_CHANNELS, Rate::Ms(900), Gate::Always),
    (MISSION_CURRENT, Rate::Ms(900), Gate::Always),
    (GPS_RAW_INT, Rate::Ms(1000), Gate::Always),
    (GPS2_RAW, Rate::Ms(1000), Gate::Always),
    (EKF_STATUS_REPORT, Rate::Ms(1000), Gate::Always),
    // The control panel switches it off once the vehicle flies (`mav_landed_state_stream`).
    (EXTENDED_SYS_STATE, Rate::Ms(1000), Gate::Always),
    (BATTERY_STATUS, Rate::Ms(1100), Gate::Always),
    (WIND, Rate::Ms(1100), Gate::Wind),
    (WIND_COV, Rate::Ms(1100), Gate::Wind),
    (POSITION_TARGET_GLOBAL_INT, Rate::Ms(1100), Gate::Always),
    (HOME_POSITION, Rate::Ms(5000), Gate::Always),
];

/// EXTENDED_SYS_STATE stays with `mav_landed_state_stream`.
const LOW: &[(u32, Rate, Gate)] = &[
    (ATTITUDE, Rate::Attitude, Gate::Always),
    (GLOBAL_POSITION_INT, Rate::Position, Gate::Always),
    (VFR_HUD, Rate::Ms(1000), Gate::Airspeed),
    (BATTERY_STATUS, Rate::Ms(2300), Gate::Always),
    (GPS_RAW_INT, Rate::Ms(2600), Gate::Always),
    (SYS_STATUS, Rate::Ms(2900), Gate::Always),
    (RC_CHANNELS, Rate::Ms(2900), Gate::Always),
    (MISSION_CURRENT, Rate::Ms(3900), Gate::Always),
    (EKF_STATUS_REPORT, Rate::Ms(3900), Gate::Always),
    (HOME_POSITION, Rate::Ms(30_000), Gate::Always),
    (WIND, Rate::Ms(30_000), Gate::Wind),
    (WIND_COV, Rate::Ms(30_000), Gate::Wind),
    (GPS2_RAW, Rate::Off, Gate::Always),
    (POSITION_TARGET_GLOBAL_INT, Rate::Off, Gate::Always),
];

/// ArduPilot stream members Kite does not read, off at Standard and Low and reset by Full: only ids every 4.5 build
/// with a GPS maps (4.5.7 `mavlink_id_to_ap_message_id`), as 4.5 answers an unknown id with a STATUSTEXT on all links.
/// A silent member (nothing to send) still holds a bucket, and the plan's own intervals would be merged.
const ARDUPILOT_UNUSED: &[u32] = &[
    2, 27, 29, 32, 35, 36, 62, 116, 125, 127, 128, 129, 132, 137, 143, 152, 163, 178, 194, 241, 11020,
];

/// The rest of the 4.6 / 4.7 Plane and Copter stream tables, for a known 4.6+ only: it answers an unknown id with
/// DENIED, where a 4.5 build without the option raises the STATUSTEXT. MCU_STATUS always has data: the listener's.
const ARDUPILOT_UNUSED_46: &[u32] = &[
    100, 136, 162, 164, 173, 191, 192, 195, 225, 226, 246, 285, 295, 301, 373, 9005, 11030,
];

/// HWSTATUS, which earlier Kite versions switched off: in no stream table, so Full alone resets it (4.7 has no id).
const RESET_ARDUPILOT_ONLY: &[u32] = &[165];

/// Full mode's reset on PX4 beside WANTED: every stream of PX4's link modes (1.15, 1.18) and the former
/// ballast list. PX4 takes 0 as the mode's default and removes a stream its mode does not carry.
const RESET_PX4: &[u32] = &[
    2, 4, 8, 25, 26, 27, 29, 31, 32, 36, 49, 62, 69, 83, 85, 105, 106, 112, 116, 125, 129, 132, 136, 137, 141, 143,
    152, 163, 165, 178, 192, 225, 230, 235, 241, 246, 247, 250, 251, 254, 263, 265, 281, 284, 285, 286, 290, 291,
    296, 330, 331, 332, 339, 350, 360, 371, 380, 436, 441, 10001, 10002, 12901, 12904, 12918, 12920,
];

/// Whether `msg_id` is one a plan manages: the listener leaves it alone.
pub(crate) fn is_wanted(msg_id: u32) -> bool {
    WANTED.contains(&msg_id)
}

/// Which autopilot a plan is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Autopilot {
    Px4,
    /// `from_46` only for a parsed 4.6 or later: an unknown version counts as 4.5.
    ArduPilot { from_46: bool },
    Other,
}

impl Autopilot {
    pub(crate) fn of(fc_variant: &str, fc_version: Option<&str>) -> Self {
        if fc_variant == "PX4" {
            Autopilot::Px4
        } else if fc_variant.starts_with("Ardu") {
            Autopilot::ArduPilot { from_46: fc_version.is_some_and(is_46_or_later) }
        } else {
            Autopilot::Other
        }
    }
}

/// "4.6.3", "4.7.0-dev" count; "unknown" or anything unparsed does not.
pub(crate) fn is_46_or_later(version: &str) -> bool {
    let mut parts = version.split('.').map(|p| p.parse::<u32>().ok());
    matches!((parts.next().flatten(), parts.next().flatten()), (Some(major), Some(minor)) if (major, minor) >= (4, 6))
}

/// The ArduPilot ids a Standard or Low plan switches off.
fn unused_ids(ap: Autopilot) -> impl Iterator<Item = u32> {
    let (base, extra): (&[u32], &[u32]) = match ap {
        Autopilot::ArduPilot { from_46: true } => (ARDUPILOT_UNUSED, ARDUPILOT_UNUSED_46),
        Autopilot::ArduPilot { from_46: false } => (ARDUPILOT_UNUSED, &[]),
        _ => (&[], &[]),
    };
    base.iter().chain(extra).copied()
}

/// WIND (168) is ArduPilot's, WIND_COV (231) PX4's: the foreign id is never sent, an unknown id earns a
/// "No ap_message for mavlink id" STATUSTEXT on ArduPilot.
fn skip_foreign_wind(msg_id: u32, is_px4: bool) -> bool {
    (msg_id == WIND && is_px4) || (msg_id == WIND_COV && !is_px4)
}

/// A rate in Hz as a SET_MESSAGE_INTERVAL interval in µs; 0 / negative → -1 (stop).
fn hz_to_interval_us(hz: f64) -> f32 {
    if hz > 0.0 {
        (1_000_000.0 / hz) as f32
    } else {
        -1.0
    }
}

/// The ids full mode resets beside WANTED: everything a Standard or Low plan may have switched off.
fn reset_extra_ids(ap: Autopilot) -> Vec<u32> {
    match ap {
        Autopilot::Px4 => RESET_PX4.to_vec(),
        Autopilot::ArduPilot { .. } => unused_ids(ap).chain(RESET_ARDUPILOT_ONLY.iter().copied()).collect(),
        Autopilot::Other => ARDUPILOT_UNUSED.iter().chain(RESET_ARDUPILOT_ONLY).copied().collect(),
    }
}

/// (message id, interval µs) of `level`: -1 stops a message, 0 returns it to the FC default. A switch during the
/// session (`at_connect` false) leaves EXTENDED_SYS_STATE alone, which the control panel turns off in flight.
pub(crate) fn plan(level: TelemetryLevel, rates: &StreamRateConfig, ap: Autopilot, at_connect: bool) -> Vec<(u32, f32)> {
    let is_px4 = ap == Autopilot::Px4;
    let table = match level {
        TelemetryLevel::Full => {
            return WANTED
                .iter()
                .copied()
                .filter(|&id| !skip_foreign_wind(id, is_px4) && (at_connect || id != EXTENDED_SYS_STATE))
                .chain(reset_extra_ids(ap))
                .map(|id| (id, 0.0))
                .collect();
        }
        TelemetryLevel::Standard => STANDARD,
        TelemetryLevel::Low => LOW,
    };
    let mut entries: Vec<(u32, f32)> = table
        .iter()
        .filter(|&&(id, ..)| !skip_foreign_wind(id, is_px4) && (at_connect || id != EXTENDED_SYS_STATE))
        .map(|&(id, rate, gate)| {
            let on = match gate {
                Gate::Always => true,
                Gate::Airspeed => rates.airspeed_enabled,
                Gate::Wind => rates.wind_enabled,
            };
            let interval = match rate {
                _ if !on => -1.0,
                Rate::Attitude => hz_to_interval_us(rates.attitude_hz),
                Rate::Position => hz_to_interval_us(rates.position_hz),
                Rate::Ms(ms) => ms as f32 * 1000.0,
                Rate::Off => -1.0,
            };
            (id, interval)
        })
        .collect();
    // After the wanted entries, which go out first. An interval set while every bucket was taken was merged into the
    // nearest one; set again once the unused ids have freed theirs, it gets its own.
    let again: Vec<(u32, f32)> = entries.iter().copied().filter(|e| e.1 > 0.0).collect();
    let before = entries.len();
    entries.extend(unused_ids(ap).map(|id| (id, -1.0)));
    if entries.len() > before {
        entries.extend(again);
    }
    entries
}

/// Writes a plan in one burst (the INAV MSP tunnel link, which keeps its connect-time behaviour).
pub fn send_burst(transport: &mut dyn ByteTransport, fc_sysid: u8, entries: &[(u32, f32)]) -> usize {
    let header = codec::gcs_header();
    let mut seq = MavSequence::new();
    let mut sent = 0usize;
    for &(id, interval) in entries {
        let frame = codec::serialize_v2(&header, &set_interval_msg(fc_sysid, id as f32, interval), &mut seq);
        match transport.write_bytes(&frame) {
            Ok(()) => sent += 1,
            Err(e) => log::warn!("Failed to send SET_MESSAGE_INTERVAL for msg {}: {}", id, e),
        }
    }
    sent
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    /// ArduPilot 4.6 stream members (Dev-Docs active/MAVLINK_STREAM_RATES.md) plus HWSTATUS, which earlier Kite
    /// versions switched off, and the RC_CHAN / RAW_CTRL members RC_CHANNELS_RAW and RC_CHANNELS_SCALED.
    const DOCUMENTED: &[u32] = &[
        27, 116, 129, 29, 137, 143, 295, 1, 125, 11039, 152, 42, 24, 127, 124, 128, 62, 162, 87, 33, 32,
        36, 65, 30, 164, 178, 226, 11020, 194, 195, 11030, 225, 74, 163, 168, 173, 132, 2, 136, 133, 147,
        285, 100, 192, 191, 193, 241, 373, 9005, 246, 301, 165, 34, 35,
    ];
    /// Behind a build option in 4.5.7's id map, or not in it: a STATUSTEXT on 4.5.
    const NOT_IN_EVERY_45: &[u32] = &[100, 136, 162, 164, 173, 191, 192, 195, 225, 226, 246, 285, 295, 301, 373, 9005, 11030, 11039];
    const AUTOPILOTS: [Autopilot; 4] =
        [Autopilot::Px4, Autopilot::ArduPilot { from_46: false }, Autopilot::ArduPilot { from_46: true }, Autopilot::Other];
    const AP45: Autopilot = Autopilot::ArduPilot { from_46: false };
    const AP46: Autopilot = Autopilot::ArduPilot { from_46: true };
    /// The selector values of Settings → Telemetry.
    const SELECTOR_HZ: [f64; 4] = [1.0, 2.0, 3.0, 5.0];
    /// Buckets ArduPilot may hold beside a plan: TERRAIN_REQUEST (2 s), Plane's 1 s streams and 200 ms ADS-B
    /// defaults, 4.7's 100 ms AVAILABLE_MODES.
    const FC_BUCKETS_MS: [u32; 4] = [2000, 1000, 200, 100];

    fn rates(attitude_hz: f64, position_hz: f64, airspeed: bool, wind: bool) -> StreamRateConfig {
        StreamRateConfig { level: TelemetryLevel::Standard, attitude_hz, position_hz, airspeed_enabled: airspeed, wind_enabled: wind }
    }

    fn interval(p: &[(u32, f32)], id: u32) -> Option<f32> {
        p.iter().find(|e| e.0 == id).map(|e| e.1)
    }

    /// Distinct positive intervals in ms, as ArduPilot truncates them.
    fn buckets(p: &[(u32, f32)]) -> BTreeSet<u32> {
        p.iter().filter(|e| e.1 > 0.0).map(|e| (e.1 / 1000.0) as u32).collect()
    }

    fn every_combination(mut f: impl FnMut(&StreamRateConfig, Autopilot)) {
        for a in SELECTOR_HZ {
            for p in SELECTOR_HZ {
                for (air, wind) in [(false, false), (true, false), (false, true), (true, true)] {
                    for ap in AUTOPILOTS {
                        f(&rates(a, p, air, wind), ap);
                    }
                }
            }
        }
    }

    #[test]
    fn ardupilot_unused_lists_stay_inside_the_documented_tables_and_off_kites_ids() {
        for &id in ARDUPILOT_UNUSED.iter().chain(ARDUPILOT_UNUSED_46).chain(RESET_ARDUPILOT_ONLY) {
            assert!(DOCUMENTED.contains(&id), "{} is not in the documented stream tables", id);
            assert!(super::super::stream_listener::may_disable(id), "{} is wanted or protected", id);
            assert_ne!(id, 133);
        }
        for &id in ARDUPILOT_UNUSED {
            assert!(!NOT_IN_EVERY_45.contains(&id), "{} would raise a STATUSTEXT on 4.5", id);
            assert!(!ARDUPILOT_UNUSED_46.contains(&id), "{} twice", id);
        }
        // Not in 4.7's id map: a STATUSTEXT on SITL, DENIED on hardware. A streaming 34 or 11039 is the listener's.
        for id in [34, 165, 11039] {
            assert!(!unused_ids(AP46).any(|u| u == id), "{}", id);
        }
    }

    #[test]
    fn px4_reset_covers_the_former_ballast_and_spares_protected_ids() {
        for id in [2, 27, 29, 36, 116, 125, 129, 136, 137, 143, 152, 163, 165, 178, 241] {
            assert!(RESET_PX4.contains(&id), "{}", id);
        }
        for ap in AUTOPILOTS {
            for id in reset_extra_ids(ap) {
                assert!(super::super::stream_listener::may_disable(id), "{} is protected or wanted", id);
            }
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
    fn plans_set_wanted_ids_and_switch_off_only_the_unused_lists() {
        for id in [30, 33, 74, 168, 231, 245, 242, 87, 124] {
            assert!(is_wanted(id), "{} must be the plan's", id);
        }
        assert!(!is_wanted(164) && !is_wanted(11030) && !is_wanted(253) && !is_wanted(133));
        every_combination(|r, ap| {
            for level in [TelemetryLevel::Standard, TelemetryLevel::Low] {
                for (id, iv) in plan(level, r, ap, true) {
                    let unused = unused_ids(ap).any(|u| u == id);
                    assert!(is_wanted(id) || (unused && iv == -1.0), "{:?} {:?} sets {}", level, ap, id);
                }
            }
        });
    }

    #[test]
    fn version_gating_of_the_unused_lists() {
        assert_eq!(Autopilot::of("ArduPlane", Some("4.6.3")), AP46);
        assert_eq!(Autopilot::of("ArduCopter", Some("4.7.0-dev")), AP46);
        for v in [Some("4.5.7"), Some("unknown"), Some(""), None] {
            assert_eq!(Autopilot::of("ArduPlane", v), AP45, "{:?}", v);
        }
        assert_eq!(Autopilot::of("PX4", Some("1.15.4")), Autopilot::Px4);
        assert_eq!(Autopilot::of("Generic", Some("4.7.0")), Autopilot::Other);
        let r = rates(5.0, 1.0, true, false);
        for level in [TelemetryLevel::Standard, TelemetryLevel::Low] {
            let p45 = plan(level, &r, AP45, true);
            assert!(p45.iter().all(|e| !ARDUPILOT_UNUSED_46.contains(&e.0)), "4.5 gets the safe list only");
            assert!(ARDUPILOT_UNUSED.iter().all(|&id| interval(&p45, id) == Some(-1.0)));
            let p46 = plan(level, &r, AP46, true);
            assert!(ARDUPILOT_UNUSED.iter().chain(ARDUPILOT_UNUSED_46).all(|&id| interval(&p46, id) == Some(-1.0)));
            // The wanted entries first, then the unused ids, then the wanted intervals again.
            let n = p46.iter().position(|e| !is_wanted(e.0)).expect("off entries");
            let off = ARDUPILOT_UNUSED.len() + ARDUPILOT_UNUSED_46.len();
            assert!(p46[n..n + off].iter().all(|e| !is_wanted(e.0) && e.1 == -1.0));
            let again: Vec<_> = p46[..n].iter().copied().filter(|e| e.1 > 0.0).collect();
            assert_eq!(&p46[n + off..], &again[..]);
            for ap in [Autopilot::Px4, Autopilot::Other] {
                assert!(plan(level, &r, ap, true).iter().all(|e| is_wanted(e.0)), "{:?} gets no extra ids", ap);
            }
        }
    }

    #[test]
    fn full_resets_what_standard_and_low_switch_off() {
        every_combination(|r, ap| {
            let full = plan(TelemetryLevel::Full, r, ap, true);
            for level in [TelemetryLevel::Standard, TelemetryLevel::Low] {
                for (id, iv) in plan(level, r, ap, true) {
                    if iv == -1.0 {
                        assert_eq!(interval(&full, id), Some(0.0), "{:?} {:?}: {} is not reset", level, ap, id);
                    }
                }
            }
        });
    }

    #[test]
    fn standard_plan() {
        let r = rates(5.0, 2.0, true, true);
        let p = plan(TelemetryLevel::Standard, &r, AP45, true);
        assert_eq!(interval(&p, ATTITUDE), Some(200_000.0));
        assert_eq!(interval(&p, GLOBAL_POSITION_INT), Some(500_000.0));
        assert_eq!(interval(&p, VFR_HUD), Some(500_000.0));
        for id in [SYS_STATUS, RC_CHANNELS, MISSION_CURRENT] {
            assert_eq!(interval(&p, id), Some(900_000.0), "{}", id);
        }
        for id in [GPS_RAW_INT, GPS2_RAW, EKF_STATUS_REPORT, EXTENDED_SYS_STATE] {
            assert_eq!(interval(&p, id), Some(1_000_000.0), "{}", id);
        }
        for id in [BATTERY_STATUS, WIND, POSITION_TARGET_GLOBAL_INT] {
            assert_eq!(interval(&p, id), Some(1_100_000.0), "{}", id);
        }
        assert_eq!(interval(&p, HOME_POSITION), Some(5_000_000.0));
        assert_eq!(interval(&p, WIND_COV), None, "PX4's wind id is never sent to ArduPilot");
        assert_eq!(p.len(), 14 + ARDUPILOT_UNUSED.len() + 14, "every Standard id is on here, so all 14 go again");
        let px4 = plan(TelemetryLevel::Standard, &r, Autopilot::Px4, true);
        assert_eq!((interval(&px4, WIND), interval(&px4, WIND_COV)), (None, Some(1_100_000.0)));
        assert_eq!(px4.len(), 14);
    }

    #[test]
    fn low_plan() {
        let r = rates(3.0, 1.0, true, true);
        let p = plan(TelemetryLevel::Low, &r, AP45, true);
        assert_eq!(interval(&p, ATTITUDE), Some(1_000_000.0 / 3.0));
        assert_eq!(interval(&p, GLOBAL_POSITION_INT), Some(1_000_000.0));
        assert_eq!(interval(&p, VFR_HUD), Some(1_000_000.0));
        assert_eq!(interval(&p, BATTERY_STATUS), Some(2_300_000.0));
        assert_eq!(interval(&p, GPS_RAW_INT), Some(2_600_000.0));
        assert_eq!((interval(&p, SYS_STATUS), interval(&p, RC_CHANNELS)), (Some(2_900_000.0), Some(2_900_000.0)));
        assert_eq!((interval(&p, MISSION_CURRENT), interval(&p, EKF_STATUS_REPORT)), (Some(3_900_000.0), Some(3_900_000.0)));
        assert_eq!((interval(&p, HOME_POSITION), interval(&p, WIND)), (Some(30_000_000.0), Some(30_000_000.0)));
        assert_eq!((interval(&p, GPS2_RAW), interval(&p, POSITION_TARGET_GLOBAL_INT)), (Some(-1.0), Some(-1.0)));
        assert_eq!(interval(&p, EXTENDED_SYS_STATE), None, "left to the landed-state switch");
        assert_eq!(interval(&p, 133), None, "TERRAIN_REQUEST is the terrain supply's");
    }

    #[test]
    fn gated_ids_go_out_as_stop_when_their_module_is_off() {
        for level in [TelemetryLevel::Standard, TelemetryLevel::Low] {
            let p = plan(level, &rates(5.0, 2.0, false, false), AP45, true);
            assert_eq!((interval(&p, VFR_HUD), interval(&p, WIND)), (Some(-1.0), Some(-1.0)), "{:?}", level);
            let p = plan(level, &rates(5.0, 2.0, false, false), Autopilot::Px4, true);
            assert_eq!(interval(&p, WIND_COV), Some(-1.0), "{:?}", level);
        }
    }

    #[test]
    fn full_plan_resets_to_the_fc_default() {
        let r = rates(5.0, 2.0, false, false);
        let p = plan(TelemetryLevel::Full, &r, AP45, true);
        assert!(p.iter().all(|e| e.1 == 0.0));
        assert_eq!(p.len(), WANTED.len() - 1 + ARDUPILOT_UNUSED.len() + 1);
        assert!(interval(&p, WIND).is_some() && interval(&p, WIND_COV).is_none() && interval(&p, 165) == Some(0.0));
        assert_eq!(plan(TelemetryLevel::Full, &r, AP46, true).len(), WANTED.len() - 1 + ARDUPILOT_UNUSED.len() + ARDUPILOT_UNUSED_46.len() + 1);
        assert_eq!(plan(TelemetryLevel::Full, &r, Autopilot::Other, true).len(), WANTED.len() - 1 + ARDUPILOT_UNUSED.len() + 1);
        let p = plan(TelemetryLevel::Full, &r, Autopilot::Px4, true);
        assert_eq!(p.len(), WANTED.len() - 1 + RESET_PX4.len());
    }

    #[test]
    fn a_switch_during_the_session_leaves_the_landed_state_alone() {
        for level in [TelemetryLevel::Full, TelemetryLevel::Standard, TelemetryLevel::Low] {
            let p = plan(level, &rates(5.0, 2.0, true, true), AP46, false);
            assert_eq!(interval(&p, EXTENDED_SYS_STATE), None, "{:?}", level);
        }
    }

    #[test]
    fn bucket_counts_fit_ardupilot_for_every_selector_value() {
        every_combination(|r, ap| {
            let standard = plan(TelemetryLevel::Standard, r, ap, true);
            let mut all = buckets(&standard);
            all.extend(FC_BUCKETS_MS);
            assert!(all.len() <= 10, "Standard {:?}: {:?}", r, all);
            let low = buckets(&plan(TelemetryLevel::Low, r, ap, true));
            assert!(low.len() <= 8, "Low {:?}: {:?}", r, low);
        });
    }
}
