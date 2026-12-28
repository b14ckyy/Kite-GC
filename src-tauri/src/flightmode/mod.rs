// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// Unified flight-mode model (docs/active/FLIGHT_MODE_UNIFIED.md): every protocol adapter classifies into
// a canonical FlightModeState (`primary` + `modifiers`); nothing downstream knows the protocol.

use ::mavlink::ardupilotmega::{MavModeFlag, MavType};
use serde::{Deserialize, Serialize};

/// Canonical, protocol-agnostic flight mode: a dominant `primary` mode + active `modifiers`
/// (INAV-style stacking; empty for single-mode protocols like ArduPilot).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct FlightModeState {
    pub primary: String,
    #[serde(default)]
    pub modifiers: Vec<String>,
}

impl FlightModeState {
    fn primary(id: &str) -> Self {
        Self { primary: id.to_string(), modifiers: Vec::new() }
    }
}

/// Synthetic INAV "arming disabled" bits the passive decoders set on disarmed telemetry (ready vs
/// not-ready). Safe: real INAV armingFlags never use bits 0/1 (ARMED = bit 2); the frontend maps them in
/// `helpers/arming.ts`.
pub const ARM_DISABLE_INITIALISING: u32 = 1 << 0; // CRSF "WAIT" (still initialising)
pub const ARM_DISABLE_BLOCKED: u32 = 1 << 1; // CRSF "!ERR" / S.Port arming-disabled

// ── INAV (normalized FLIGHT_MODE bitmask from scheduler::telemetry) ──────────────────────────
// Bit layout matches `box_id_to_flight_mode_bit` / `trackColors.ts` FLIGHT_MODE.
pub(crate) const ANGLE: u32 = 1 << 0;
pub(crate) const HORIZON: u32 = 1 << 1;
pub(crate) const HEADING: u32 = 1 << 2;
pub(crate) const NAV_ALTHOLD: u32 = 1 << 3;
pub(crate) const NAV_RTH: u32 = 1 << 4;
pub(crate) const NAV_POSHOLD: u32 = 1 << 5;
pub(crate) const HEADFREE: u32 = 1 << 6;
pub(crate) const NAV_LAUNCH: u32 = 1 << 7;
pub(crate) const MANUAL: u32 = 1 << 8;
pub(crate) const FAILSAFE: u32 = 1 << 9;
pub(crate) const AUTO_TUNE: u32 = 1 << 10;
pub(crate) const NAV_WP: u32 = 1 << 11;
pub(crate) const NAV_COURSE_HOLD: u32 = 1 << 12;
pub(crate) const FLAPERON: u32 = 1 << 13;
pub(crate) const TURTLE: u32 = 1 << 15;
pub(crate) const SOARING: u32 = 1 << 16;
pub(crate) const ANGLEHOLD: u32 = 1 << 17;
pub(crate) const NAV_FW_AUTOLAND: u32 = 1 << 18;

/// Classify the normalized INAV flight-mode bitmask into the canonical model.
/// Primary follows the same priority order as the old frontend `MODES` list (most specific first);
/// modifiers are the stackable boxes shown as chips.
pub fn classify_inav(flags: u32) -> FlightModeState {
    let primary = if flags & FAILSAFE != 0 && flags & NAV_RTH != 0 {
        "failsafe_rth"
    } else if flags & FAILSAFE != 0 {
        "failsafe"
    } else if flags & NAV_WP != 0 {
        "mission"
    } else if flags & NAV_RTH != 0 {
        "rth"
    } else if flags & NAV_LAUNCH != 0 {
        "launch"
    } else if flags & NAV_POSHOLD != 0 {
        "poshold"
    } else if flags & NAV_COURSE_HOLD != 0 {
        "cruise"
    } else if flags & ANGLE != 0 {
        "angle"
    } else if flags & HORIZON != 0 {
        "horizon"
    } else if flags & MANUAL != 0 {
        "manual"
    } else if flags & TURTLE != 0 {
        "turtle"
    } else if flags & ANGLEHOLD != 0 {
        "anglehold"
    } else {
        "acro"
    };

    let mut modifiers = Vec::new();
    if flags & NAV_ALTHOLD != 0 { modifiers.push("althold".to_string()); }
    if flags & HEADING != 0 { modifiers.push("headinghold".to_string()); }
    if flags & HEADFREE != 0 { modifiers.push("headfree".to_string()); }
    if flags & SOARING != 0 { modifiers.push("soaring".to_string()); }
    if flags & AUTO_TUNE != 0 { modifiers.push("autotune".to_string()); }
    if flags & FLAPERON != 0 { modifiers.push("flaperon".to_string()); }
    if flags & NAV_FW_AUTOLAND != 0 { modifiers.push("autoland".to_string()); }

    FlightModeState { primary: primary.to_string(), modifiers }
}

/// Dispatch a HEARTBEAT `custom_mode` by `fc_variant`: PX4 packs main + sub mode into it, ArduPilot uses
/// a flat per-vehicle table. Any other autopilot (INAV reports GENERIC) gets its table from `mav_type`,
/// which must be the CURRENT heartbeat's: an INAV VTOL switches type and table with the mixer profile.
pub fn classify_mavlink(custom_mode: u32, variant: &str, mav_type: MavType) -> FlightModeState {
    if variant.eq_ignore_ascii_case("PX4") {
        classify_px4(custom_mode)
    } else if names_ardupilot(variant) {
        classify_ardupilot(custom_mode, variant)
    } else {
        classify_ardupilot(custom_mode, if inav_plane_table(mav_type) { "ArduPlane" } else { "ArduCopter" })
    }
}

/// The ArduPilot spellings of a live or stored variant ("ArduPlane", DataFlash "Plane" / "Copter"): those
/// pick their table by name, whatever the MAV_TYPE.
fn names_ardupilot(variant: &str) -> bool {
    let v = variant.trim().to_ascii_lowercase();
    v.starts_with("ardu") || matches!(v.as_str(), "plane" | "copter" | "rover" | "boat" | "sub")
}

/// INAV fills `custom_mode` from the ArduPlane table on airplanes, rovers and boats (FIXED_WING_LEGACY),
/// else from ArduCopter's. It never reports a VTOL type.
fn inav_plane_table(mav_type: MavType) -> bool {
    matches!(
        mav_type,
        MavType::MAV_TYPE_FIXED_WING | MavType::MAV_TYPE_GROUND_ROVER | MavType::MAV_TYPE_SURFACE_BOAT
    )
}

/// A HEARTBEAT of a link known to be INAV (MSP tunnel up) to INAV's own mode ids. Numbers as INAV 10 sends them
/// (`mavlink_modes.c`); `base_mode` splits shared numbers: AUTO = RTH (else failsafe), no STABILIZE = Manual.
/// A number shared by several modes gets one id for all of them.
pub fn classify_inav_heartbeat(custom_mode: u32, base_mode: MavModeFlag, mav_type: MavType) -> FlightModeState {
    let auto = base_mode.contains(MavModeFlag::MAV_MODE_FLAG_AUTO_ENABLED);
    let stabilize = base_mode.contains(MavModeFlag::MAV_MODE_FLAG_STABILIZE_ENABLED);
    let id = if inav_plane_table(mav_type) {
        match custom_mode {
            // COURSE HOLD falls to the Plane default (MANUAL); MSP names it "cruise".
            0 if stabilize => "cruise",
            0 => "manual",
            2 => "horizon_anglehold",
            4 => "acro",
            5 => "angle",
            // Altitude hold is a modifier on every other INAV link.
            6 => return FlightModeState { primary: "angle".into(), modifiers: vec!["althold".into()] },
            // INAV's CRUISE = course hold + altitude hold, the same pair an MSP link reports.
            7 => return FlightModeState { primary: "cruise".into(), modifiers: vec!["althold".into()] },
            10 => "mission",
            11 if auto => "rth",
            11 | 26 => "failsafe",
            12 | 15 => "poshold",
            13 => "launch",
            n => return FlightModeState::primary(&format!("inav_mode_{n}")),
        }
    } else {
        match custom_mode {
            0 if stabilize => "angle_horizon",
            0 => "manual",
            1 => "acro",
            2 => return FlightModeState { primary: "angle_horizon".into(), modifiers: vec!["althold".into()] },
            3 => "mission",
            4 | 16 => "poshold",
            6 if auto => "rth",
            6 | 9 => "failsafe",
            18 => "launch",
            n => return FlightModeState::primary(&format!("inav_mode_{n}")),
        }
    };
    FlightModeState::primary(id)
}

/// Classify a PX4 `custom_mode` (`px4_custom_mode`: main_mode bits 16-23, sub_mode bits 24-31; sub_mode
/// only refines AUTO and POSCTL). Ids mirror the frontend `MODE_REGISTRY`.
pub fn classify_px4(custom_mode: u32) -> FlightModeState {
    let main_mode = ((custom_mode >> 16) & 0xFF) as u8;
    let sub_mode = ((custom_mode >> 24) & 0xFF) as u8;
    match px4_mode_id(main_mode, sub_mode) {
        Some(id) => FlightModeState::primary(id),
        None => FlightModeState::primary(&format!("px4_mode_{}_{}", main_mode, sub_mode)),
    }
}

/// PX4_CUSTOM_MAIN_MODE_* (+ PX4_CUSTOM_SUB_MODE_AUTO_* / _POSCTL_*) → canonical id.
/// Values from PX4 `commander/px4_custom_mode.h`; labels match the QGC mode names.
fn px4_mode_id(main_mode: u8, sub_mode: u8) -> Option<&'static str> {
    Some(match main_mode {
        1 => "manual",            // MANUAL
        2 => "px4_altitude",      // ALTCTL
        3 => match sub_mode {     // POSCTL
            1 => "px4_orbit",     //   POSCTL_ORBIT
            _ => "px4_position",  //   POSCTL_POSCTL / _SLOW
        },
        4 => match sub_mode {     // AUTO
            1 => "px4_ready",         //   AUTO_READY
            2 => "takeoff",           //   AUTO_TAKEOFF
            3 => "px4_hold",          //   AUTO_LOITER  → "Hold"
            4 => "mission",           //   AUTO_MISSION
            5 => "px4_return",        //   AUTO_RTL     → "Return"
            6 => "land",              //   AUTO_LAND
            8 => "px4_follow_me",     //   AUTO_FOLLOW_TARGET
            9 => "px4_precland",      //   AUTO_PRECLAND
            10 => "px4_vtol_takeoff", //   AUTO_VTOL_TAKEOFF
            _ => return None,
        },
        5 => "acro",              // ACRO
        6 => "px4_offboard",      // OFFBOARD
        7 => "px4_stabilized",    // STABILIZED
        8 => "px4_rattitude",     // RATTITUDE
        10 => "px4_termination",  // TERMINATION
        _ => return None,
    })
}

/// Classify a PX4 ULog `vehicle_status.nav_state` (NAVIGATION_STATE_*, not the HEARTBEAT union) onto the
/// same canonical ids. Values from PX4 VehicleStatus.msg (v1.14+); pre-1.14 states in the gaps (6-9, 16)
/// fall through to the raw-id form.
pub fn classify_px4_nav_state(nav_state: u8) -> FlightModeState {
    let id = match nav_state {
        0 => "manual",            // MANUAL
        1 => "px4_altitude",      // ALTCTL
        2 => "px4_position",      // POSCTL
        3 => "mission",           // AUTO_MISSION
        4 => "px4_hold",          // AUTO_LOITER -> "Hold"
        5 => "px4_return",        // AUTO_RTL -> "Return"
        6 => "px4_position",      // POSITION_SLOW
        10 => "acro",             // ACRO
        12 => "land",             // DESCEND
        13 => "px4_termination",  // TERMINATION
        14 => "px4_offboard",     // OFFBOARD
        15 => "px4_stabilized",   // STAB
        17 => "takeoff",          // AUTO_TAKEOFF
        18 => "land",             // AUTO_LAND
        19 => "px4_follow_me",    // AUTO_FOLLOW_TARGET
        20 => "px4_precland",     // AUTO_PRECLAND
        21 => "px4_orbit",        // ORBIT
        22 => "px4_vtol_takeoff", // AUTO_VTOL_TAKEOFF
        n => return FlightModeState::primary(&format!("px4_nav_{}", n)),
    };
    FlightModeState::primary(id)
}

/// Classify an ArduPilot HEARTBEAT custom_mode into the canonical model (no modifiers). The table is
/// picked from fc_variant in every spelling that reaches here ("ArduPlane", DataFlash "Plane",
/// passthrough "plane", …); anything else uses the Copter table.
pub fn classify_ardupilot(custom_mode: u32, variant: &str) -> FlightModeState {
    let v = variant.trim().to_ascii_lowercase();
    let table: fn(u32) -> Option<&'static str> = if v.contains("plane") {
        ardu_plane_mode_id
    } else {
        match v.strip_prefix("ardu").unwrap_or(&v) {
            // A boat is a Rover frame and runs the Rover mode table.
            "rover" | "boat" => ardu_rover_mode_id,
            "sub" => ardu_sub_mode_id,
            _ => ardu_copter_mode_id,
        }
    };
    match table(custom_mode) {
        Some(id) => FlightModeState::primary(id),
        None => FlightModeState::primary(&format!("ardu_mode_{}", custom_mode)),
    }
}

fn ardu_plane_mode_id(mode: u32) -> Option<&'static str> {
    Some(match mode {
        0 => "manual",
        1 => "circle",
        2 => "stabilize",
        3 => "training",
        4 => "acro",
        5 => "fbwa",
        6 => "fbwb",
        7 => "cruise",
        8 => "autotune",
        10 => "ardu_auto",
        11 => "rtl",
        12 => "loiter",
        13 => "takeoff",
        14 => "avoid_adsb",
        15 => "guided",
        16 => "initialising",
        17 => "qstabilize",
        18 => "qhover",
        19 => "qloiter",
        20 => "qland",
        21 => "qrtl",
        22 => "qautotune",
        23 => "qacro",
        24 => "thermal",
        25 => "loiter_qland",
        26 => "autoland", // AUTOLAND, Plane 4.7+
        _ => return None,
    })
}

fn ardu_copter_mode_id(mode: u32) -> Option<&'static str> {
    Some(match mode {
        0 => "stabilize",
        1 => "acro",
        2 => "althold",
        3 => "ardu_auto",
        4 => "guided",
        5 => "loiter",
        6 => "rtl",
        7 => "circle",
        9 => "land",
        11 => "drift",
        13 => "sport",
        14 => "flip",
        15 => "autotune",
        16 => "poshold",
        17 => "brake",
        18 => "throw",
        19 => "avoid_adsb",
        20 => "guided_nogps",
        21 => "smartrtl",
        22 => "flowhold",
        23 => "follow",
        24 => "zigzag",
        25 => "systemid",
        26 => "autorotate",
        27 => "autortl",
        28 => "turtle",
        _ => return None,
    })
}

/// ArduRover Mode::Number (also Boat).
fn ardu_rover_mode_id(mode: u32) -> Option<&'static str> {
    Some(match mode {
        0 => "manual",
        1 => "acro",
        3 => "steering",
        4 => "rover_hold",
        5 => "loiter",
        6 => "follow",
        7 => "simple",
        8 => "dock",
        9 => "circle",
        10 => "ardu_auto",
        11 => "rtl",
        12 => "smartrtl",
        15 => "guided",
        16 => "initialising",
        _ => return None,
    })
}

/// ArduSub Mode::Number.
fn ardu_sub_mode_id(mode: u32) -> Option<&'static str> {
    Some(match mode {
        0 => "stabilize",
        1 => "acro",
        2 => "depth_hold", // ALT_HOLD, named "Depth Hold" by the firmware
        3 => "ardu_auto",
        4 => "guided",
        7 => "circle",
        9 => "surface",
        16 => "poshold",
        19 => "manual",
        20 => "motor_detect",
        21 => "surftrak",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Build a PX4 custom_mode the way the firmware packs it: main_mode in bits 16-23,
    /// sub_mode in bits 24-31.
    fn px4_mode(main: u8, sub: u8) -> u32 {
        ((sub as u32) << 24) | ((main as u32) << 16)
    }

    #[test]
    fn px4_main_modes() {
        assert_eq!(classify_px4(px4_mode(1, 0)).primary, "manual");
        assert_eq!(classify_px4(px4_mode(2, 0)).primary, "px4_altitude");
        assert_eq!(classify_px4(px4_mode(3, 0)).primary, "px4_position");
        assert_eq!(classify_px4(px4_mode(5, 0)).primary, "acro");
        assert_eq!(classify_px4(px4_mode(6, 0)).primary, "px4_offboard");
        assert_eq!(classify_px4(px4_mode(7, 0)).primary, "px4_stabilized");
    }

    #[test]
    fn px4_auto_sub_modes() {
        assert_eq!(classify_px4(px4_mode(4, 2)).primary, "takeoff");
        assert_eq!(classify_px4(px4_mode(4, 3)).primary, "px4_hold");
        assert_eq!(classify_px4(px4_mode(4, 4)).primary, "mission");
        assert_eq!(classify_px4(px4_mode(4, 5)).primary, "px4_return");
        assert_eq!(classify_px4(px4_mode(4, 6)).primary, "land");
        assert_eq!(classify_px4(px4_mode(3, 1)).primary, "px4_orbit");
    }

    #[test]
    fn px4_unknown_falls_back() {
        assert_eq!(classify_px4(px4_mode(99, 0)).primary, "px4_mode_99_0");
        assert_eq!(classify_px4(px4_mode(4, 99)).primary, "px4_mode_4_99");
    }

    const QUAD: MavType = MavType::MAV_TYPE_QUADROTOR;
    const WING: MavType = MavType::MAV_TYPE_FIXED_WING;

    #[test]
    fn dispatch_routes_by_variant() {
        // PX4 variant → PX4 table (main=4/sub=4 = Mission).
        assert_eq!(classify_mavlink(px4_mode(4, 4), "PX4", QUAD).primary, "mission");
        // ArduPilot variant → flat table (raw custom_mode 4 = Guided on Copter).
        assert_eq!(classify_mavlink(4, "ArduCopter", QUAD).primary, "guided");
        // The same raw value 4 under PX4 is main_mode 0 (no high bytes) → unknown.
        assert_eq!(classify_mavlink(4, "PX4", QUAD).primary, "px4_mode_0_0");
    }

    /// INAV's GENERIC heartbeat: fixed wing, rover and boat use the ArduPlane numbers, the rest Copter's.
    #[test]
    fn generic_autopilot_picks_the_table_by_mav_type() {
        let g = |mode, t| classify_mavlink(mode, "Generic", t).primary;
        assert_eq!(g(0, WING), "manual");
        assert_eq!(g(4, WING), "acro");
        assert_eq!(g(5, WING), "fbwa");
        assert_eq!(g(10, WING), "ardu_auto");
        assert_eq!(g(10, MavType::MAV_TYPE_GROUND_ROVER), "ardu_auto");
        assert_eq!(g(5, MavType::MAV_TYPE_SURFACE_BOAT), "fbwa");
        assert_eq!(g(3, QUAD), "ardu_auto");
        assert_eq!(g(5, QUAD), "loiter");
        assert_eq!(g(3, MavType::MAV_TYPE_TRICOPTER), "ardu_auto");
        // No VTOL rule for a generic autopilot: Copter table.
        assert_eq!(g(5, MavType::MAV_TYPE_VTOL_TILTROTOR), "loiter");
        // "INAV" names no ArduPilot vehicle: the MAV_TYPE picks the table.
        assert_eq!(classify_mavlink(5, "INAV", WING).primary, "fbwa");
    }

    /// ArduPilot and PX4 ignore `mav_type`: the variant alone picks the table.
    #[test]
    fn ardupilot_and_px4_ignore_mav_type() {
        assert_eq!(classify_mavlink(5, "ArduCopter", WING).primary, "loiter");
        assert_eq!(classify_mavlink(5, "Copter", WING).primary, "loiter");
        assert_eq!(classify_mavlink(4, "ArduRover", WING).primary, "rover_hold");
        assert_eq!(classify_mavlink(px4_mode(4, 4), "PX4", WING).primary, "mission");
    }

    // INAV 10 base_mode values: CUSTOM_MODE 1, MANUAL_INPUT 64, STABILIZE 16, GUIDED 8, AUTO 4.
    const ARMED: u8 = 128;
    const BM_MANUAL: u8 = 1 | 64; // MANUAL, ACRO
    const BM_STAB: u8 = 1 | 64 | 16; // ANGLE, HORIZON, ALTHOLD, CRUISE, LAUNCH, POSHOLD without GCS
    const BM_GUIDED: u8 = 1 | 64 | 8; // POSHOLD with a GCS
    const BM_AUTO: u8 = 1 | 4; // MISSION, RTH
    const BM_FAILSAFE: u8 = 1 | 16;

    fn inav(mode: u32, base: u8, t: MavType) -> FlightModeState {
        classify_inav_heartbeat(mode, MavModeFlag::from_bits_truncate(base), t)
    }

    fn inav_id(mode: u32, base: u8, t: MavType) -> String {
        inav(mode, base, t).primary
    }

    #[test]
    fn inav_heartbeat_fixed_wing_table() {
        for t in [WING, MavType::MAV_TYPE_GROUND_ROVER, MavType::MAV_TYPE_SURFACE_BOAT] {
            assert_eq!(inav_id(0, BM_MANUAL, t), "manual", "{t:?}");
            assert_eq!(inav_id(0, BM_STAB, t), "cruise", "{t:?}");
            assert_eq!(inav_id(2, BM_STAB, t), "horizon_anglehold", "{t:?}");
            assert_eq!(inav_id(4, BM_MANUAL, t), "acro", "{t:?}");
            assert_eq!(inav_id(5, BM_STAB, t), "angle", "{t:?}");
            let alt = inav(6, BM_STAB, t);
            assert_eq!((alt.primary.as_str(), alt.modifiers), ("angle", vec!["althold".to_string()]));
            let cruise = inav(7, BM_STAB, t);
            assert_eq!((cruise.primary.as_str(), cruise.modifiers), ("cruise", vec!["althold".to_string()]));
            // 133 = ARMED | AUTO | CUSTOM_MODE: INAV 10 in a mission.
            assert_eq!(inav_id(10, 133, t), "mission", "{t:?}");
            assert_eq!(inav_id(11, ARMED | BM_AUTO, t), "rth", "{t:?}");
            assert_eq!(inav_id(11, ARMED | BM_FAILSAFE, t), "failsafe", "{t:?}");
            assert_eq!(inav_id(12, BM_STAB, t), "poshold", "{t:?}");
            assert_eq!(inav_id(15, BM_GUIDED, t), "poshold", "{t:?}");
            assert_eq!(inav_id(13, BM_STAB, t), "launch", "{t:?}");
            assert_eq!(inav_id(26, ARMED | BM_FAILSAFE, t), "failsafe", "{t:?}");
        }
    }

    #[test]
    fn inav_heartbeat_multirotor_table() {
        for t in [QUAD, MavType::MAV_TYPE_TRICOPTER, MavType::MAV_TYPE_HELICOPTER, MavType::MAV_TYPE_GENERIC] {
            assert_eq!(inav_id(0, BM_MANUAL, t), "manual", "{t:?}");
            assert_eq!(inav_id(0, BM_STAB, t), "angle_horizon", "{t:?}");
            assert_eq!(inav_id(1, BM_MANUAL, t), "acro", "{t:?}");
            let alt = inav(2, BM_STAB, t);
            assert_eq!((alt.primary.as_str(), alt.modifiers), ("angle_horizon", vec!["althold".to_string()]));
            assert_eq!(inav_id(3, ARMED | BM_AUTO, t), "mission", "{t:?}");
            assert_eq!(inav_id(4, BM_GUIDED, t), "poshold", "{t:?}");
            assert_eq!(inav_id(16, BM_STAB, t), "poshold", "{t:?}");
            assert_eq!(inav_id(6, ARMED | BM_AUTO, t), "rth", "{t:?}");
            assert_eq!(inav_id(6, ARMED | BM_FAILSAFE, t), "failsafe", "{t:?}");
            assert_eq!(inav_id(9, ARMED | BM_FAILSAFE, t), "failsafe", "{t:?}");
            assert_eq!(inav_id(18, BM_STAB, t), "launch", "{t:?}");
        }
    }

    /// A number INAV 10 never sends keeps an INAV-flavoured raw id, not an ArduPilot name.
    #[test]
    fn inav_heartbeat_unknown_numbers() {
        assert_eq!(inav_id(23, BM_STAB, WING), "inav_mode_23");
        assert_eq!(inav_id(22, BM_STAB, QUAD), "inav_mode_22");
        assert_eq!(inav_id(5, BM_STAB, QUAD), "inav_mode_5");
    }

    /// INAV VTOL: the table follows each heartbeat's type.
    #[test]
    fn inav_heartbeat_table_follows_each_heartbeat() {
        assert_eq!(inav_id(5, ARMED | BM_STAB, WING), "angle");
        assert_eq!(inav_id(0, ARMED | BM_STAB, QUAD), "angle_horizon");
        assert_eq!(inav_id(5, ARMED | BM_STAB, WING), "angle");
    }

    /// Without the INAV knowledge a Generic link keeps the ArduPilot names.
    #[test]
    fn generic_link_without_inav_knowledge_keeps_ardupilot_ids() {
        assert_eq!(classify_mavlink(5, "Generic", WING).primary, "fbwa");
        assert_eq!(classify_mavlink(10, "Generic", WING).primary, "ardu_auto");
        assert_eq!(classify_mavlink(0, "Generic", QUAD).primary, "stabilize");
    }

    /// The table follows each heartbeat, not the type latched at connect (INAV VTOL profile switch).
    #[test]
    fn generic_table_follows_each_heartbeat() {
        use ::mavlink::ardupilotmega::MavAutopilot;
        let (variant, _) = crate::mavlink_proto::vehicle::identify(MavAutopilot::MAV_AUTOPILOT_GENERIC, WING);
        assert_eq!(classify_mavlink(5, &variant, WING).primary, "fbwa");
        assert_eq!(classify_mavlink(5, &variant, QUAD).primary, "loiter");
        assert_eq!(classify_mavlink(5, &variant, WING).primary, "fbwa");
    }

    fn ap(mode: u32, variant: &str) -> String {
        classify_ardupilot(mode, variant).primary
    }

    #[test]
    fn rover_modes_use_the_rover_table() {
        assert_eq!(ap(4, "ArduRover"), "rover_hold"); // was "guided" through the Copter table
        assert_eq!(ap(3, "ArduRover"), "steering");
        assert_eq!(ap(10, "ArduRover"), "ardu_auto");
        assert_eq!(ap(15, "ArduRover"), "guided");
        assert_eq!(ap(0, "ArduRover"), "manual");
        assert_eq!(ap(11, "ArduRover"), "rtl");
        assert_eq!(ap(12, "ArduRover"), "smartrtl");
        assert_eq!(ap(16, "ArduRover"), "initialising");
    }

    #[test]
    fn sub_modes_use_the_sub_table() {
        assert_eq!(ap(19, "ArduSub"), "manual"); // was "avoid_adsb" through the Copter table
        assert_eq!(ap(4, "ArduSub"), "guided");
        assert_eq!(ap(3, "ArduSub"), "ardu_auto");
        assert_eq!(ap(2, "ArduSub"), "depth_hold");
        assert_eq!(ap(9, "ArduSub"), "surface");
        assert_eq!(ap(16, "ArduSub"), "poshold");
        assert_eq!(ap(21, "ArduSub"), "surftrak");
        // Rover-only numbers do not exist on a Sub.
        assert_eq!(ap(15, "ArduSub"), "ardu_mode_15");
    }

    #[test]
    fn copter_and_plane_tables() {
        assert_eq!(ap(4, "ArduCopter"), "guided");
        assert_eq!(ap(2, "ArduCopter"), "althold");
        assert_eq!(ap(19, "ArduCopter"), "avoid_adsb");
        assert_eq!(ap(27, "ArduCopter"), "autortl");
        assert_eq!(ap(28, "ArduCopter"), "turtle");
        assert_eq!(ap(15, "ArduPlane"), "guided");
        assert_eq!(ap(19, "ArduPlane"), "qloiter");
        assert_eq!(ap(25, "ArduPlane"), "loiter_qland");
        assert_eq!(ap(16, "ArduPlane"), "initialising");
        assert_eq!(ap(26, "ArduPlane"), "autoland");
    }

    #[test]
    fn unknown_numbers_keep_the_raw_form() {
        assert_eq!(ap(99, "ArduCopter"), "ardu_mode_99");
        assert_eq!(ap(99, "ArduPlane"), "ardu_mode_99");
        assert_eq!(ap(2, "ArduRover"), "ardu_mode_2");
        assert_eq!(ap(5, "ArduSub"), "ardu_mode_5");
    }

    /// Every variant spelling a caller passes (live "Ardu*", DataFlash, passthrough lower case). Rover
    /// 4 = Hold, Sub 19 = Manual, Plane 19 = QLoiter and Copter 4 = Guided tell the tables apart.
    #[test]
    fn variant_spellings_select_the_right_table() {
        for v in ["ArduRover", "rover", "boat", "ARDUROVER"] {
            assert_eq!(ap(4, v), "rover_hold", "{v}");
        }
        for v in ["ArduSub", "sub"] {
            assert_eq!(ap(19, v), "manual", "{v}");
        }
        for v in ["ArduPlane", "Plane", "plane"] {
            assert_eq!(ap(19, v), "qloiter", "{v}");
        }
        for v in ["ArduCopter", "Copter", "copter", "ArduBlimp", "ArduPilot", "Generic", ""] {
            assert_eq!(ap(4, v), "guided", "{v}");
        }
        // Through the MAVLink dispatcher, as the live handler, tlog import and stored-flight read do.
        assert_eq!(classify_mavlink(4, "ArduRover", MavType::MAV_TYPE_GROUND_ROVER).primary, "rover_hold");
        assert_eq!(classify_mavlink(19, "ArduSub", MavType::MAV_TYPE_SUBMARINE).primary, "manual");
    }

    /// The live handshake and the tlog importer derive the variant from HEARTBEAT; a rover, boat and
    /// sub must reach their own tables end to end.
    #[test]
    fn heartbeat_identity_reaches_the_vehicle_table() {
        use ::mavlink::ardupilotmega::MavAutopilot;
        let mode = |custom_mode, t| {
            let variant = crate::mavlink_proto::vehicle::identify(MavAutopilot::MAV_AUTOPILOT_ARDUPILOTMEGA, t).0;
            classify_mavlink(custom_mode, &variant, t).primary
        };
        assert_eq!(mode(4, MavType::MAV_TYPE_GROUND_ROVER), "rover_hold");
        assert_eq!(mode(4, MavType::MAV_TYPE_SURFACE_BOAT), "rover_hold");
        assert_eq!(mode(19, MavType::MAV_TYPE_SUBMARINE), "manual");
    }
}
