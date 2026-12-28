// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

//! Flight mode and vehicle identity for the relay encoders, by source. `status.flight_mode_flags` is an
//! INAV bitmask on INAV over MSP and passive S.Port; MAVLink puts the raw `custom_mode` there, passive
//! LTM / CRSF zero.

use ::mavlink::ardupilotmega::{MavAutopilot, MavModeFlag, MavType};
use num_traits::FromPrimitive;

use super::cache::TelemetryCache;
use crate::flightmode::{self as fm, FlightModeState};
use crate::mavlink_proto::vehicle::platform;
use crate::msp::types::FcInfo;

#[derive(Debug, Clone)]
pub struct SourceIdentity {
    pub variant: String,
    /// Kite's platform scale (`mavlink_proto::vehicle::platform`), 255 = unknown.
    pub platform_type: u8,
    /// Raw MAV_TYPE of the handshake heartbeat, 0 over MSP.
    pub mav_type: u8,
    pub msp_tunnel: bool,
}

/// No link: unknown platform, not platform 0 (multirotor).
impl Default for SourceIdentity {
    fn default() -> Self {
        Self { variant: String::new(), platform_type: 255, mav_type: 0, msp_tunnel: false }
    }
}

impl SourceIdentity {
    pub fn from_fc_info(info: &FcInfo) -> Self {
        Self {
            variant: info.fc_variant.clone(),
            platform_type: info.platform_type,
            mav_type: info.mav_type,
            msp_tunnel: info.features.as_ref().is_some_and(|f| f.msp_tunnel),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Source {
    InavMsp,
    /// INAV's own MAVLink port: "Generic", or "INAV" over the MSP tunnel (status carries the heartbeat).
    InavMavlink,
    ArduPilot,
    Px4,
    /// Passive links and unknown autopilots.
    Other,
}

fn source(id: &SourceIdentity) -> Source {
    match id.variant.as_str() {
        "INAV" if id.msp_tunnel => Source::InavMavlink,
        "INAV" => Source::InavMsp,
        "Generic" => Source::InavMavlink,
        "PX4" => Source::Px4,
        v if v.starts_with("Ardu") => Source::ArduPilot,
        _ => Source::Other,
    }
}

/// The INAV flight-mode bitmask for LTM / CRSF / S.Port: raw on INAV over MSP, else rebuilt from the
/// canonical mode. Without one, the raw flags only where they can be a bitmask.
pub fn inav_flags(cache: &TelemetryCache) -> u32 {
    let raw = cache.status.as_ref().map_or(0, |s| s.flight_mode_flags);
    let src = source(&cache.source);
    let Some(mode) = cache.flight_mode.as_ref() else {
        return if matches!(src, Source::InavMsp | Source::Other) { raw } else { 0 };
    };
    match src {
        Source::InavMsp => raw,
        // Passive S.Port: the raw flags are the bitmask its canonical mode was classified from.
        Source::Other if fm::classify_inav(raw) == *mode => raw,
        _ => flags_from_canonical(mode),
    }
}

/// Inverse of `flightmode::classify_inav`, plus the obvious ArduPilot / PX4 equivalents. An unknown
/// primary sets no mode bits.
fn flags_from_canonical(mode: &FlightModeState) -> u32 {
    let primary = match mode.primary.as_str() {
        "failsafe_rth" => fm::FAILSAFE | fm::NAV_RTH,
        "failsafe" => fm::FAILSAFE,
        "mission" | "ardu_auto" => fm::NAV_WP,
        "rth" | "rtl" | "qrtl" | "smartrtl" | "px4_return" => fm::NAV_RTH,
        "launch" | "takeoff" | "throw" | "px4_vtol_takeoff" => fm::NAV_LAUNCH,
        "poshold" | "loiter" | "qloiter" | "guided" | "px4_hold" | "px4_position" => fm::NAV_POSHOLD,
        "cruise" => fm::NAV_COURSE_HOLD,
        "angle" | "angle_horizon" | "stabilize" | "qstabilize" | "fbwa" | "px4_stabilized" => fm::ANGLE,
        "horizon" | "horizon_anglehold" => fm::HORIZON,
        "anglehold" => fm::ANGLEHOLD,
        "althold" | "qhover" | "fbwb" | "px4_altitude" => fm::ANGLE | fm::NAV_ALTHOLD,
        "land" | "qland" | "autoland" => fm::NAV_FW_AUTOLAND,
        "autotune" | "qautotune" => fm::ANGLE | fm::AUTO_TUNE,
        "manual" => fm::MANUAL,
        "turtle" => fm::TURTLE,
        _ => 0, // acro, qacro and everything without an INAV equivalent
    };
    mode.modifiers.iter().fold(primary, |f, m| {
        f | match m.as_str() {
            "althold" => fm::NAV_ALTHOLD,
            "headinghold" => fm::HEADING,
            "headfree" => fm::HEADFREE,
            "soaring" => fm::SOARING,
            "autotune" => fm::AUTO_TUNE,
            "flaperon" => fm::FLAPERON,
            "autoland" => fm::NAV_FW_AUTOLAND,
            _ => 0,
        }
    })
}

/// HEARTBEAT fields the source decides; the encoder adds the armed bit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HeartbeatMode {
    pub autopilot: MavAutopilot,
    pub mavtype: MavType,
    pub custom_mode: u32,
    pub base_mode: MavModeFlag,
}

/// ArduPilot / PX4 / INAV-MAVLink pass their `custom_mode` through; INAV over MSP, under the tunnel and on
/// passive links is presented as INAV 10 does on its own port. A mode without a number stays neutral.
pub fn heartbeat(cache: &TelemetryCache) -> HeartbeatMode {
    let src = &cache.source;
    let raw = cache.status.as_ref().map(|s| s.flight_mode_flags);
    let stored_type = MavType::from_u8(src.mav_type).unwrap_or(MavType::MAV_TYPE_GENERIC);
    let pass_through = |autopilot: MavAutopilot, bits: MavModeFlag| match raw {
        Some(m) => HeartbeatMode {
            autopilot,
            mavtype: stored_type,
            custom_mode: m,
            base_mode: MavModeFlag::MAV_MODE_FLAG_CUSTOM_MODE_ENABLED | bits,
        },
        None => HeartbeatMode { autopilot, mavtype: stored_type, custom_mode: 0, base_mode: MavModeFlag::empty() },
    };
    match source(src) {
        // The stored MAV_TYPE is the handshake's; an INAV VTOL changes type and number table in flight.
        Source::InavMavlink if src.msp_tunnel => inav_heartbeat(src.platform_type, cache.flight_mode.as_ref()),
        Source::ArduPilot => pass_through(MavAutopilot::MAV_AUTOPILOT_ARDUPILOTMEGA, MavModeFlag::empty()),
        Source::Px4 => pass_through(MavAutopilot::MAV_AUTOPILOT_PX4, MavModeFlag::empty()),
        Source::InavMavlink => pass_through(
            MavAutopilot::MAV_AUTOPILOT_GENERIC,
            cache.flight_mode.as_ref().and_then(inav_mode_bits).unwrap_or(MavModeFlag::empty()),
        ),
        Source::InavMsp | Source::Other => inav_heartbeat(src.platform_type, cache.flight_mode.as_ref()),
    }
}

fn inav_heartbeat(platform_type: u8, mode: Option<&FlightModeState>) -> HeartbeatMode {
    let mavtype = inav_mav_type(platform_type);
    let plane = mavtype == MavType::MAV_TYPE_FIXED_WING;
    let numbered = mode.and_then(|m| Some((inav_custom_mode(m, plane)?, inav_mode_bits(m)?)));
    let (custom_mode, base_mode) = match numbered {
        Some((n, bits)) => (n, MavModeFlag::MAV_MODE_FLAG_CUSTOM_MODE_ENABLED | bits),
        None => (0, MavModeFlag::empty()),
    };
    HeartbeatMode { autopilot: MavAutopilot::MAV_AUTOPILOT_GENERIC, mavtype, custom_mode, base_mode }
}

/// INAV 10 `mavlinkSendHeartbeat`: FIXED_WING_LEGACY (airplane, rover, boat) reports FIXED_WING, the rest
/// `mavlinkGetVehicleType()`.
fn inav_mav_type(platform_type: u8) -> MavType {
    match platform_type {
        platform::AIRPLANE | platform::ROVER | platform::BOAT => MavType::MAV_TYPE_FIXED_WING,
        platform::MULTIROTOR => MavType::MAV_TYPE_QUADROTOR,
        platform::TRICOPTER => MavType::MAV_TYPE_TRICOPTER,
        platform::HELICOPTER => MavType::MAV_TYPE_HELICOPTER,
        _ => MavType::MAV_TYPE_GENERIC,
    }
}

fn has_althold(mode: &FlightModeState) -> bool {
    mode.modifiers.iter().any(|m| m == "althold")
}

/// Reverse of `classify_inav_heartbeat`, numbers from INAV 10 `inavToArduPlaneMap` / `inavToArduCopterMap`
/// for the plain mode (no GCS, failsafe in its RTH phase). INAV ranks altitude hold above angle / horizon /
/// acro, so the modifier picks the althold number there.
fn inav_custom_mode(mode: &FlightModeState, plane: bool) -> Option<u32> {
    let below_althold = matches!(
        mode.primary.as_str(),
        "angle" | "horizon" | "anglehold" | "angle_horizon" | "horizon_anglehold" | "acro"
    ) && has_althold(mode);
    let n = if plane {
        match mode.primary.as_str() {
            _ if below_althold => 6, // FBWB
            "manual" => 0,
            "cruise" if has_althold(mode) => 7,
            "cruise" => 0, // course hold falls to the Plane default
            "horizon" | "anglehold" | "horizon_anglehold" => 2,
            "angle" | "angle_horizon" => 5,
            "acro" | "turtle" => 4,
            "mission" => 10,
            "rth" | "failsafe" | "failsafe_rth" => 11,
            "poshold" => 12,
            "launch" => 13,
            _ => return None,
        }
    } else {
        match mode.primary.as_str() {
            _ if below_althold => 2, // ALT_HOLD
            "manual" | "angle" | "horizon" | "anglehold" | "angle_horizon" | "horizon_anglehold" | "cruise" => 0,
            "acro" | "turtle" => 1,
            "mission" => 3,
            "rth" | "failsafe" | "failsafe_rth" => 6,
            "poshold" => 16,
            "launch" => 18,
            _ => return None,
        }
    };
    Some(n)
}

/// INAV 10's base_mode rule: AUTO for mission and RTH, nothing for manual and acro, STABILIZE otherwise.
/// Also takes the ArduPilot names a Generic link without the MSP tunnel classifies into.
fn inav_mode_bits(mode: &FlightModeState) -> Option<MavModeFlag> {
    let stab = MavModeFlag::MAV_MODE_FLAG_STABILIZE_ENABLED;
    Some(match mode.primary.as_str() {
        "mission" | "rth" | "ardu_auto" | "rtl" => MavModeFlag::MAV_MODE_FLAG_AUTO_ENABLED,
        "acro" if has_althold(mode) => stab,
        "manual" | "acro" | "turtle" => MavModeFlag::empty(),
        "angle" | "horizon" | "anglehold" | "angle_horizon" | "horizon_anglehold" | "cruise" | "poshold"
        | "launch" | "failsafe" | "failsafe_rth" | "stabilize" | "fbwa" | "fbwb" | "althold" | "loiter"
        | "takeoff" | "throw" | "land" | "autoland" => stab,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flightmode::{classify_inav, classify_inav_heartbeat};
    use crate::scheduler::telemetry::StatusData;

    fn status(flight_mode_flags: u32) -> StatusData {
        StatusData { arming_flags: 0, flight_mode_flags, cpu_load: 0, sensor_status: 0, msp_rc_override: false }
    }

    fn mode(primary: &str, modifiers: &[&str]) -> FlightModeState {
        FlightModeState { primary: primary.into(), modifiers: modifiers.iter().map(|m| m.to_string()).collect() }
    }

    fn cache(variant: &str, platform_type: u8, mav_type: u8, raw: Option<u32>, fm: Option<FlightModeState>) -> TelemetryCache {
        TelemetryCache {
            status: raw.map(status),
            flight_mode: fm,
            source: SourceIdentity { variant: variant.into(), platform_type, mav_type, msp_tunnel: false },
            ..TelemetryCache::default()
        }
    }

    /// Every mode either INAV table can classify, rebuilt for its platform, classifies back to itself.
    #[test]
    fn inav_heartbeat_round_trips_through_the_classifier() {
        let bases = [
            MavModeFlag::MAV_MODE_FLAG_CUSTOM_MODE_ENABLED,
            MavModeFlag::MAV_MODE_FLAG_CUSTOM_MODE_ENABLED | MavModeFlag::MAV_MODE_FLAG_STABILIZE_ENABLED,
            MavModeFlag::MAV_MODE_FLAG_CUSTOM_MODE_ENABLED | MavModeFlag::MAV_MODE_FLAG_AUTO_ENABLED,
        ];
        let mut rows = 0;
        for (platform_type, t) in [(platform::AIRPLANE, MavType::MAV_TYPE_FIXED_WING), (platform::MULTIROTOR, MavType::MAV_TYPE_QUADROTOR)] {
            for n in 0..=32 {
                for base in bases {
                    let want = classify_inav_heartbeat(n, base, t);
                    if want.primary.starts_with("inav_mode_") {
                        continue;
                    }
                    let hb = heartbeat(&cache("INAV", platform_type, 0, Some(0), Some(want.clone())));
                    assert_eq!(hb.mavtype, t);
                    assert_eq!(hb.autopilot, MavAutopilot::MAV_AUTOPILOT_GENERIC);
                    assert!(hb.base_mode.contains(MavModeFlag::MAV_MODE_FLAG_CUSTOM_MODE_ENABLED), "{want:?}");
                    assert_eq!(classify_inav_heartbeat(hb.custom_mode, hb.base_mode, hb.mavtype), want, "{t:?} {n}");
                    rows += 1;
                }
            }
        }
        assert!(rows >= 20, "only {rows} rows covered");
    }

    /// The MSP classifier's ids land on the tunnel table's numbers.
    #[test]
    fn msp_ids_take_the_inav_numbers() {
        let hb = |p, m: FlightModeState| {
            let h = heartbeat(&cache("INAV", p, 0, Some(0), Some(m)));
            (h.custom_mode, h.base_mode.contains(MavModeFlag::MAV_MODE_FLAG_STABILIZE_ENABLED))
        };
        assert_eq!(hb(platform::AIRPLANE, mode("angle", &[])), (5, true));
        assert_eq!(hb(platform::AIRPLANE, mode("horizon", &[])), (2, true));
        assert_eq!(hb(platform::AIRPLANE, mode("horizon", &["althold"])), (6, true));
        assert_eq!(hb(platform::AIRPLANE, mode("acro", &["althold"])), (6, true));
        assert_eq!(hb(platform::AIRPLANE, mode("failsafe_rth", &[])), (11, true));
        assert_eq!(hb(platform::MULTIROTOR, mode("anglehold", &[])), (0, true));
        assert_eq!(hb(platform::MULTIROTOR, mode("angle", &["althold", "headinghold"])), (2, true));
        assert_eq!(hb(platform::MULTIROTOR, mode("manual", &[])), (0, false));
        // INAV reports a rover and a boat as FIXED_WING.
        assert_eq!(heartbeat(&cache("INAV", platform::BOAT, 0, None, None)).mavtype, MavType::MAV_TYPE_FIXED_WING);
        assert_eq!(heartbeat(&cache("", 255, 0, None, None)).mavtype, MavType::MAV_TYPE_GENERIC);
    }

    #[test]
    fn modes_without_an_inav_number_stay_neutral() {
        for (p, id) in [
            (platform::AIRPLANE, "px4_orbit"),
            (platform::MULTIROTOR, "inav_mode_22"),
            (platform::AIRPLANE, "fbwa"),
            (platform::MULTIROTOR, "px4_offboard"),
        ] {
            let hb = heartbeat(&cache("", p, 0, Some(0), Some(mode(id, &[]))));
            assert_eq!((hb.custom_mode, hb.base_mode), (0, MavModeFlag::empty()), "{id}");
        }
        // No canonical mode yet.
        let hb = heartbeat(&cache("INAV", platform::AIRPLANE, 0, Some(0x10), None));
        assert_eq!((hb.custom_mode, hb.base_mode), (0, MavModeFlag::empty()));
    }

    #[test]
    fn ardupilot_and_px4_pass_custom_mode_through() {
        let hb = heartbeat(&cache("ArduPlane", platform::AIRPLANE, 21, Some(10), Some(mode("ardu_auto", &[]))));
        assert_eq!(hb.autopilot, MavAutopilot::MAV_AUTOPILOT_ARDUPILOTMEGA);
        assert_eq!(hb.mavtype, MavType::MAV_TYPE_VTOL_TILTROTOR);
        assert_eq!(hb.custom_mode, 10);
        assert_eq!(hb.base_mode, MavModeFlag::MAV_MODE_FLAG_CUSTOM_MODE_ENABLED);

        let px4 = (4 << 16) | (4 << 24);
        let hb = heartbeat(&cache("PX4", platform::MULTIROTOR, 2, Some(px4), Some(mode("mission", &[]))));
        assert_eq!((hb.autopilot, hb.mavtype, hb.custom_mode), (MavAutopilot::MAV_AUTOPILOT_PX4, MavType::MAV_TYPE_QUADROTOR, px4));
    }

    /// INAV's own MAVLink: raw number kept, AUTO / STABILIZE rebuilt, also over the MSP tunnel.
    #[test]
    fn inav_mavlink_keeps_the_number_and_rebuilds_the_bits() {
        let hb = heartbeat(&cache("Generic", platform::AIRPLANE, 1, Some(11), Some(mode("rtl", &[]))));
        assert_eq!(hb.autopilot, MavAutopilot::MAV_AUTOPILOT_GENERIC);
        assert_eq!((hb.mavtype, hb.custom_mode), (MavType::MAV_TYPE_FIXED_WING, 11));
        assert!(hb.base_mode.contains(MavModeFlag::MAV_MODE_FLAG_AUTO_ENABLED));

        let mut c = cache("INAV", platform::AIRPLANE, 1, Some(11), Some(mode("failsafe", &[])));
        c.source.msp_tunnel = true;
        let hb = heartbeat(&c);
        assert_eq!(hb.custom_mode, 11);
        assert_eq!(classify_inav_heartbeat(hb.custom_mode, hb.base_mode, hb.mavtype).primary, "failsafe");
    }

    /// Every primary `classify_inav` returns, with any modifier set, survives the bitmask rebuild.
    #[test]
    fn bitmask_round_trips_through_classify_inav() {
        let primaries = [
            0, fm::ANGLE, fm::HORIZON, fm::MANUAL, fm::TURTLE, fm::ANGLEHOLD, fm::NAV_WP, fm::NAV_RTH,
            fm::NAV_LAUNCH, fm::NAV_POSHOLD, fm::NAV_COURSE_HOLD, fm::FAILSAFE, fm::FAILSAFE | fm::NAV_RTH,
        ];
        let modifiers = [fm::NAV_ALTHOLD, fm::HEADING, fm::HEADFREE, fm::SOARING, fm::AUTO_TUNE, fm::FLAPERON, fm::NAV_FW_AUTOLAND];
        for p in primaries {
            for set in 0u32..(1 << modifiers.len()) {
                let flags = modifiers.iter().enumerate().filter(|(i, _)| set & (1 << i) != 0).fold(p, |f, (_, m)| f | m);
                let want = classify_inav(flags);
                assert_eq!(classify_inav(flags_from_canonical(&want)), want, "flags=0x{flags:X}");
            }
        }
    }

    #[test]
    fn bitmask_source_selection() {
        let wp_rth = fm::NAV_WP | fm::NAV_RTH;
        // INAV over MSP: the raw flags, bit for bit, whatever the canonical mode says.
        assert_eq!(inav_flags(&cache("INAV", platform::AIRPLANE, 0, Some(wp_rth), Some(mode("mission", &[])))), wp_rth);
        // MAVLink raw custom_mode is no bitmask.
        assert_eq!(inav_flags(&cache("ArduCopter", 0, 2, Some(6), Some(mode("rtl", &[])))), fm::NAV_RTH);
        assert_eq!(inav_flags(&cache("PX4", 0, 2, Some(0x0404_0000), Some(mode("mission", &[])))), fm::NAV_WP);
        let mut tunnel = cache("INAV", platform::AIRPLANE, 1, Some(5), Some(mode("angle", &["althold"])));
        tunnel.source.msp_tunnel = true;
        assert_eq!(inav_flags(&tunnel), fm::ANGLE | fm::NAV_ALTHOLD);
        // Passive LTM / CRSF put 0 into the status.
        assert_eq!(inav_flags(&cache("", 255, 0, Some(0), Some(mode("cruise", &[])))), fm::NAV_COURSE_HOLD);
        assert_eq!(inav_flags(&cache("ArduCopter", 0, 2, Some(6), Some(mode("circle", &[])))), 0);
        // A MAVLink status without a canonical mode yet is no bitmask either.
        assert_eq!(inav_flags(&cache("ArduCopter", 0, 2, Some(6), None)), 0);
        // Passive S.Port keeps every raw bit, also those the canonical mode drops.
        let sport = fm::ANGLE | fm::HORIZON | fm::NAV_WP | fm::NAV_RTH | fm::NAV_ALTHOLD;
        assert_eq!(inav_flags(&cache("", 255, 0, Some(sport), Some(classify_inav(sport)))), sport);
        // Neither an INAV link nor a canonical mode: the raw flags.
        assert_eq!(inav_flags(&cache("", 255, 0, Some(fm::ANGLE), None)), fm::ANGLE);
    }

    /// A MAVLink `custom_mode` never passes for the INAV bitmask its mode was classified from, so a
    /// passive MAVLink link gets the rebuilt bitmask.
    #[test]
    fn mavlink_custom_modes_never_look_like_an_inav_bitmask() {
        use crate::flightmode::classify_mavlink;
        let types = [MavType::MAV_TYPE_FIXED_WING, MavType::MAV_TYPE_QUADROTOR, MavType::MAV_TYPE_GROUND_ROVER, MavType::MAV_TYPE_SUBMARINE];
        for variant in ["ArduPlane", "ArduCopter", "ArduRover", "ArduSub", "Generic"] {
            for t in types {
                for n in 0..=64 {
                    assert_ne!(classify_inav(n), classify_mavlink(n, variant, t), "{variant} {t:?} {n}");
                }
            }
        }
        for main in 0..=10u32 {
            for sub in 0..=10u32 {
                let n = (main << 16) | (sub << 24);
                assert_ne!(classify_inav(n), classify_mavlink(n, "PX4", MavType::MAV_TYPE_QUADROTOR), "PX4 {main}/{sub}");
            }
        }
    }
}
