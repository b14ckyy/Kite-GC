// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// MAVLink decoder for passive telemetry: one vehicle's frames go through the MAVLink link's own
// `dispatch_message`, so the events match an active connection. It holds no transport and sends nothing.

use std::collections::BTreeMap;
use std::time::Instant;

use ::mavlink::ardupilotmega::{MavAutopilot, MavMessage, HEARTBEAT_DATA};

use crate::flightlog::recorder::FlightRecorderHandle;
use crate::mavlink_proto::codec::GCS_SYSTEM_ID;
use crate::mavlink_proto::handler::{dispatch_message, AnalogState, FusedPos};
use crate::mavlink_proto::parser::{MavFrame, MavParser};
use crate::scheduler::telemetry::BatteryInstanceData;
use crate::vehicle_registry::emitter::VehicleEmitter;

/// MAV_COMP_ID_AUTOPILOT1.
const AUTOPILOT_COMPID: u8 = 1;

/// The followed vehicle. Until its autopilot HEARTBEAT (`heartbeat`), the first autopilot-component
/// frame pins it, so a downlink that carries heartbeats rarely is decoded from its first frame.
struct Vehicle {
    sysid: u8,
    compid: u8,
    heartbeat: bool,
}

pub struct MavlinkDecoder {
    parser: MavParser,
    vehicle: Option<Vehicle>,
    /// Empty until the HEARTBEAT lock: frames before it decode as a non-PX4 vehicle (mode, MISSION_CURRENT numbering).
    fc_variant: String,
    analog: AnalogState,
    batteries: BTreeMap<u8, BatteryInstanceData>,
    fused: FusedPos,
    quadplane_seen: bool,
    /// Last frame from the followed vehicle's autopilot component — drives FC-link-alive.
    last_fc: Option<Instant>,
}

/// Same acceptance rule as the handshake: gimbals and companions report autopilot INVALID from compid ≠ 1.
fn is_autopilot(hb: &HEARTBEAT_DATA, compid: u8) -> bool {
    hb.autopilot != MavAutopilot::MAV_AUTOPILOT_INVALID || compid == AUTOPILOT_COMPID
}

impl MavlinkDecoder {
    pub fn new() -> Self {
        Self {
            parser: MavParser::new(),
            vehicle: None,
            fc_variant: String::new(),
            analog: AnalogState::default(),
            batteries: BTreeMap::new(),
            fused: FusedPos::default(),
            quadplane_seen: false,
            last_fc: None,
        }
    }

    /// Age (ms) of the last frame from the followed vehicle's autopilot, or None if none seen yet.
    pub fn fc_age_ms(&self) -> Option<u128> {
        self.last_fc.map(|t| t.elapsed().as_millis())
    }

    pub fn push_bytes(&mut self, data: &[u8], app: &VehicleEmitter, recorder: &Option<FlightRecorderHandle>) {
        for frame in self.accept(data) {
            dispatch_message(
                &frame.header, &frame.message, &self.fc_variant, app,
                &mut self.analog, &mut self.batteries, &mut self.fused, &mut self.quadplane_seen,
                recorder, true, false,
            );
        }
    }

    fn accept(&mut self, data: &[u8]) -> Vec<MavFrame> {
        self.parser.parse_bytes(data).into_iter().filter(|f| self.admit(f)).collect()
    }

    fn admit(&mut self, frame: &MavFrame) -> bool {
        let (sysid, compid) = (frame.header.system_id, frame.header.component_id);
        if sysid == GCS_SYSTEM_ID {
            return false;
        }
        if let MavMessage::HEARTBEAT(ref hb) = frame.message {
            if !self.vehicle.as_ref().is_some_and(|v| v.heartbeat) && is_autopilot(hb, compid) {
                self.lock(sysid, compid, hb);
            }
            // Only the autopilot's own HEARTBEAT drives mode and armed; peripherals share its sysid.
            if !self.vehicle.as_ref().is_some_and(|v| v.heartbeat && v.sysid == sysid && v.compid == compid) {
                return false;
            }
        } else {
            match &self.vehicle {
                Some(v) if v.sysid == sysid => {}
                None if compid == AUTOPILOT_COMPID => {
                    self.vehicle = Some(Vehicle { sysid, compid, heartbeat: false });
                }
                _ => return false,
            }
        }
        if self.vehicle.as_ref().is_some_and(|v| v.compid == compid) {
            self.last_fc = Some(Instant::now());
        }
        // A PARAM_VALUE answers another GCS's request; dispatching it would edit this link's FcInfo.
        !matches!(frame.message, MavMessage::PARAM_VALUE(_))
    }

    fn lock(&mut self, sysid: u8, compid: u8, hb: &HEARTBEAT_DATA) {
        if self.vehicle.as_ref().is_some_and(|v| v.sysid != sysid) {
            self.analog = AnalogState::default();
            self.batteries.clear();
            self.fused = FusedPos::default();
        }
        self.fc_variant = crate::mavlink_proto::vehicle::identify(hb.autopilot, hb.mavtype).0;
        self.vehicle = Some(Vehicle { sysid, compid, heartbeat: true });
        log::info!(
            "Passive telemetry locked: MAVLink vehicle sysid={} compid={} ({})",
            sysid, compid, self.fc_variant
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ::mavlink::ardupilotmega::{MavModeFlag, MavState, MavType, ATTITUDE_DATA, PARAM_VALUE_DATA};
    use ::mavlink::MavHeader;

    use crate::mavlink_proto::codec::{serialize_v2, MavSequence};
    use crate::scheduler::telemetry::{
        AltitudeData, AnalogData, AttitudeData, GpsData, StatusData, FIX_3D,
    };
    use crate::telemetry_forward::cache::TelemetryCache;
    use crate::telemetry_forward::encoders::mavlink::MavlinkEncoder;
    use crate::telemetry_forward::encoders::Encoder;

    fn relay_cache() -> TelemetryCache {
        TelemetryCache {
            attitude: Some(AttitudeData { roll: 12.0, pitch: -5.0, yaw: 270.0 }),
            gps: Some(GpsData {
                fix_type: FIX_3D,
                num_sat: 14,
                lat: 48.1234567,
                lon: 11.7654321,
                alt_msl: 520.0,
                ground_speed: 15.0,
                course: 90.0,
            }),
            altitude: Some(AltitudeData { altitude: 42.0, vario: 1.5 }),
            analog: Some(AnalogData {
                voltage: 16.4,
                mah_drawn: 300,
                rssi: 0,
                current: 12.0,
                power: 0.0,
                battery_percentage: 80,
                cell_count: 4,
            }),
            status: Some(StatusData {
                arming_flags: 0x04,
                flight_mode_flags: 0,
                cpu_load: 0,
                sensor_status: 0,
                msp_rc_override: false,
            }),
            airspeed: None,
            ..TelemetryCache::default()
        }
    }

    fn frame(sysid: u8, compid: u8, msg: &MavMessage) -> Vec<u8> {
        serialize_v2(&MavHeader { system_id: sysid, component_id: compid, sequence: 0 }, msg, &mut MavSequence::new())
    }

    fn heartbeat(autopilot: MavAutopilot) -> MavMessage {
        MavMessage::HEARTBEAT(HEARTBEAT_DATA {
            custom_mode: 0,
            mavtype: MavType::MAV_TYPE_FIXED_WING,
            autopilot,
            base_mode: MavModeFlag::empty(),
            system_status: MavState::MAV_STATE_STANDBY,
            mavlink_version: 3,
        })
    }

    fn attitude() -> MavMessage {
        MavMessage::ATTITUDE(ATTITUDE_DATA { roll: 0.1, ..Default::default() })
    }

    fn feed(dec: &mut MavlinkDecoder, bytes: &[u8]) -> Vec<MavFrame> {
        // Small chunks, as a serial or BLE link delivers them.
        bytes.chunks(7).flat_map(|c| dec.accept(c)).collect()
    }

    #[test]
    fn relay_stream_yields_attitude_and_position() {
        let mut enc = MavlinkEncoder::new();
        let mut dec = MavlinkDecoder::new();
        let frames = feed(&mut dec, &enc.frame_set(&relay_cache()));

        let v = dec.vehicle.as_ref().expect("locked");
        assert_eq!((v.sysid, v.compid, v.heartbeat), (1, 1, true));
        assert_eq!(dec.fc_variant, "Generic");
        assert!(dec.fc_age_ms().is_some_and(|ms| ms < 1000));

        let att = frames.iter().find_map(|f| match &f.message {
            MavMessage::ATTITUDE(a) => Some(a),
            _ => None,
        });
        let att = att.expect("ATTITUDE decoded");
        assert!((att.roll.to_degrees() - 12.0).abs() < 0.01);
        assert!((att.yaw.to_degrees() - 270.0).abs() < 0.01);

        let pos = frames.iter().find_map(|f| match &f.message {
            MavMessage::GLOBAL_POSITION_INT(p) => Some(p),
            _ => None,
        });
        let pos = pos.expect("GLOBAL_POSITION_INT decoded");
        assert_eq!((pos.lat, pos.lon), (481234567, 117654321));
        assert_eq!(pos.relative_alt, 42000);

        for want in ["HEARTBEAT", "GPS_RAW_INT", "VFR_HUD", "SYS_STATUS"] {
            assert!(
                frames.iter().any(|f| format!("{:?}", f.message).starts_with(want)),
                "{} not admitted",
                want
            );
        }
    }

    #[test]
    fn telemetry_before_heartbeat_is_decoded() {
        let mut enc = MavlinkEncoder::new();
        let _ = enc.frame_set(&relay_cache()); // carries the 1 Hz heartbeat
        let no_heartbeat = enc.frame_set(&relay_cache());
        let mut dec = MavlinkDecoder::new();
        let frames = feed(&mut dec, &no_heartbeat);
        assert!(frames.iter().any(|f| matches!(f.message, MavMessage::ATTITUDE(_))));
        assert!(frames.iter().any(|f| matches!(f.message, MavMessage::GLOBAL_POSITION_INT(_))));
        let v = dec.vehicle.as_ref().expect("pinned");
        assert_eq!((v.sysid, v.heartbeat), (1, false));
        assert!(dec.fc_age_ms().is_some());
    }

    #[test]
    fn heartbeat_pins_the_vehicle() {
        let mut dec = MavlinkDecoder::new();
        // A peripheral's frame pins nothing and is dropped.
        assert!(feed(&mut dec, &frame(1, 154, &attitude())).is_empty());
        // Provisional pin from the autopilot component of sysid 1.
        assert_eq!(feed(&mut dec, &frame(1, 1, &attitude())).len(), 1);
        // A non-autopilot heartbeat neither locks nor is dispatched.
        assert!(feed(&mut dec, &frame(1, 154, &heartbeat(MavAutopilot::MAV_AUTOPILOT_INVALID))).is_empty());
        assert!(!dec.vehicle.as_ref().unwrap().heartbeat);
        // The autopilot heartbeat of sysid 3 wins over the provisional pin.
        assert_eq!(feed(&mut dec, &frame(3, 1, &heartbeat(MavAutopilot::MAV_AUTOPILOT_ARDUPILOTMEGA))).len(), 1);
        assert_eq!(dec.fc_variant, "ArduPlane");
        // After the lock: other systems, other GCSs and later autopilot heartbeats elsewhere are dropped.
        assert!(feed(&mut dec, &frame(1, 1, &attitude())).is_empty());
        assert!(feed(&mut dec, &frame(2, 1, &heartbeat(MavAutopilot::MAV_AUTOPILOT_PX4))).is_empty());
        assert!(feed(&mut dec, &frame(GCS_SYSTEM_ID, 190, &heartbeat(MavAutopilot::MAV_AUTOPILOT_INVALID))).is_empty());
        assert_eq!(dec.vehicle.as_ref().map(|v| v.sysid), Some(3));
        // A peripheral on the vehicle's sysid: its telemetry passes, its heartbeat does not.
        assert_eq!(feed(&mut dec, &frame(3, 154, &attitude())).len(), 1);
        assert!(feed(&mut dec, &frame(3, 154, &heartbeat(MavAutopilot::MAV_AUTOPILOT_INVALID))).is_empty());
    }

    #[test]
    fn gcs_frames_are_ignored() {
        let mut dec = MavlinkDecoder::new();
        assert!(feed(&mut dec, &frame(GCS_SYSTEM_ID, 1, &attitude())).is_empty());
        assert!(dec.vehicle.is_none());
        assert!(dec.fc_age_ms().is_none());
    }

    #[test]
    fn param_value_refreshes_age_but_is_not_dispatched() {
        let mut dec = MavlinkDecoder::new();
        feed(&mut dec, &frame(1, 1, &heartbeat(MavAutopilot::MAV_AUTOPILOT_ARDUPILOTMEGA)));
        dec.last_fc = None;
        let pv = MavMessage::PARAM_VALUE(PARAM_VALUE_DATA { param_value: 1.0, ..Default::default() });
        assert!(feed(&mut dec, &frame(1, 1, &pv)).is_empty());
        assert!(dec.fc_age_ms().is_some());
    }
}
