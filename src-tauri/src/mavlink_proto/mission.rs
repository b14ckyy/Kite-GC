// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// MAVLink Mission Microprotocol
// Implements the MAVLink mission upload/download/clear handshake.
// Ref: https://mavlink.io/en/services/mission.html
//
// This module works entirely through the MavlinkCommand channel — it does NOT
// hold the AppState mutex during the operation, so disconnect can proceed safely.

use std::sync::mpsc;
use std::time::{Duration, Instant};

use ::mavlink::ardupilotmega::{
    MavFrame, MavCmd, MavMissionType, MavMissionResult, MavMessage,
    MISSION_REQUEST_LIST_DATA, MISSION_COUNT_DATA, MISSION_REQUEST_INT_DATA,
    MISSION_ITEM_INT_DATA, MISSION_ACK_DATA, MISSION_CLEAR_ALL_DATA,
};
use num_traits::FromPrimitive;
use serde::{Deserialize, Serialize};

use super::handler::MavlinkCommand;

/// Timeout per individual item request/response exchange
const ITEM_TIMEOUT: Duration = Duration::from_secs(5);
/// Timeout for the initial MISSION_COUNT after sending MISSION_REQUEST_LIST
const COUNT_TIMEOUT: Duration = Duration::from_secs(10);
/// Overall deadline for the upload handshake, plus `UPLOAD_PER_ITEM` for every item (a survey can have
/// several hundred, and a slow link needs its time; a stall is caught per message anyway).
const UPLOAD_DEADLINE: Duration = Duration::from_secs(60);
const UPLOAD_PER_ITEM: Duration = Duration::from_millis(250);

/// Address the autopilot component (MAV_COMP_ID_AUTOPILOT1) explicitly instead of broadcasting to
/// component 0. Both firmwares accept either on a direct link, but a relay in between (Mission
/// Planner's MAVLink mirror routes by target system/component) drops component-0 mission traffic
/// while forwarding our COMMAND_LONG/INT — which already target component 1 — so uploads stalled
/// with "FC stopped responding" although Take-off / Fly-Here worked. See control.rs.
const AUTOPILOT_COMPONENT: u8 = 1;

// ── Public data type ──────────────────────────────────────────────────────────

/// ArduPilot waypoint exchanged over Tauri IPC.
/// Matches the TypeScript `ArduWaypoint` interface exactly.
/// lat/lon are stored as degrees × 1e7 (i32), same internal convention as INAV.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArduWaypoint {
    pub command: u16,
    pub frame: u8,
    // f32 fields tolerate JSON `null`: NaN has no JSON form, so a NaN that slips through the frontend
    // (a `.waypoints` file with "nan", a stale download) arrives here as null — read it as 0 instead
    // of failing the whole upload.
    #[serde(deserialize_with = "f32_or_zero")]
    pub param1: f32,
    #[serde(deserialize_with = "f32_or_zero")]
    pub param2: f32,
    #[serde(deserialize_with = "f32_or_zero")]
    pub param3: f32,
    #[serde(deserialize_with = "f32_or_zero")]
    pub param4: f32,
    pub lat: i32,
    pub lon: i32,
    #[serde(deserialize_with = "f32_or_zero")]
    pub alt: f32,
    pub autocontinue: bool,
}

fn f32_or_zero<'de, D: serde::Deserializer<'de>>(d: D) -> Result<f32, D::Error> {
    Ok(Option::<f32>::deserialize(d)?.unwrap_or(0.0))
}

/// PX4 reports NaN for "not set" (a waypoint's yaw with the vehicle's yaw mode in charge, unused
/// params). NaN serialises to JSON `null`, which crashed the frontend's mission serializer and — an
/// exception inside a store subscriber — froze every store in the UI. Normalise to 0 here: the
/// planner shows 0 = "not set", and the upload path turns 0 back into NaN for PX4 (see wp_to_item).
fn finite_or_zero(v: f32) -> f32 {
    if v.is_finite() { v } else { 0.0 }
}

// ── Public protocol functions ─────────────────────────────────────────────────

/// Download the mission stored on the FC.
///
/// `reserve_home` reflects the firmware's home-slot convention: ArduPilot stores the home location as
/// mission item 0 (dropped here so the planner only edits real waypoints), while PX4 has no home slot
/// (item 0 is the first real waypoint). See `ardu_mission_download`.
/// `progress(current, total)` is invoked once with `(0, count)` as soon as the FC reports its item
/// count, then after each item is received — so callers can surface an "x of n" download indicator.
/// Pass `|_, _| {}` when no progress reporting is needed (fence/rally).
pub fn download(
    cmd_tx: &mpsc::Sender<MavlinkCommand>,
    fc_sysid: u8,
    reserve_home: bool,
    mission_type: MavMissionType,
    mut progress: impl FnMut(u16, u16),
) -> Result<Vec<ArduWaypoint>, String> {
    let rx = register(cmd_tx, fc_sysid)?;

    // 1. Request mission list
    send(cmd_tx, MavMessage::MISSION_REQUEST_LIST(MISSION_REQUEST_LIST_DATA {
        target_system: fc_sysid,
        target_component: AUTOPILOT_COMPONENT,
        mission_type,
    }))?;

    // 2. Wait for item count
    let count = match wait_for_count(&rx, COUNT_TIMEOUT) {
        Ok(c) => c,
        Err(e) => { unregister(cmd_tx); return Err(e); }
    };
    log::info!("MAVLink mission download: FC reports {} items", count);
    // Report progress in terms of *real* waypoints: ArduPilot's seq-0 home slot (reserve_home) is
    // dropped from the result, so it's excluded from the count too — keeping "x of n" consistent with
    // the final waypoint total across MSP/PX4/ArduPilot.
    let total = count.saturating_sub(reserve_home as u16);
    progress(0, total);

    if count == 0 {
        let _ = send(cmd_tx, make_ack(fc_sysid, MavMissionResult::MAV_MISSION_ACCEPTED, mission_type));
        unregister(cmd_tx);
        return Ok(vec![]);
    }

    // 3. Request and receive each item.
    // ArduPilot mission slot 0 is ALWAYS the home location, not a real waypoint — every item the
    // operator authored is at seq 1..count. We still request seq 0 (the FC streams items in order),
    // but drop it from the returned list so the planner shows/edits only real waypoints. `upload`
    // mirrors this by re-injecting a home placeholder at seq 0. PX4 has no home slot: every item
    // (including seq 0) is a real waypoint, so when `reserve_home` is false nothing is dropped.
    let mut items = Vec::with_capacity(count.saturating_sub(reserve_home as u16) as usize);
    for seq in 0..count {
        if let Err(e) = send(cmd_tx, MavMessage::MISSION_REQUEST_INT(MISSION_REQUEST_INT_DATA {
            target_system: fc_sysid,
            target_component: AUTOPILOT_COMPONENT,
            seq,
            mission_type,
        })) {
            unregister(cmd_tx);
            return Err(e);
        }

        match wait_for_item(&rx, seq, ITEM_TIMEOUT) {
            Ok(wp) => {
                if reserve_home && seq == 0 {
                    log::debug!("MAVLink download seq 0 (home slot, dropped): {wp:?}");
                } else {
                    log::debug!("MAVLink download item seq {seq}: {wp:?}");
                    items.push(wp);
                }
            }
            Err(e) => { unregister(cmd_tx); return Err(e); }
        }
        // seq 0 with reserve_home is the home slot → stays "0 of n"; real WPs count from 1.
        progress((seq + 1).saturating_sub(reserve_home as u16), total);
    }

    // 4. Acknowledge
    let _ = send(cmd_tx, make_ack(fc_sysid, MavMissionResult::MAV_MISSION_ACCEPTED, mission_type));
    unregister(cmd_tx);
    log::info!("MAVLink mission download complete: {} items", items.len());
    Ok(items)
}

/// Upload waypoints to the FC, replacing its current mission.
// `#[allow(deprecated)]`: ArduPilot can request items with the deprecated `MISSION_REQUEST` (float)
// variant instead of `MISSION_REQUEST_INT` — we must answer both or the FC stalls and cancels.
#[allow(deprecated)]
pub fn upload(
    cmd_tx: &mpsc::Sender<MavlinkCommand>,
    fc_sysid: u8,
    waypoints: &[ArduWaypoint],
    reserve_home: bool,
    mission_type: MavMissionType,
    px4: bool,
    mut progress: impl FnMut(u16, u16),
) -> Result<(), String> {
    let rx = register(cmd_tx, fc_sysid)?;
    // Progress is reported in real-waypoint terms (the home slot, seq 0 when reserve_home, is excluded),
    // mirroring `download`. `|_, _| {}` is passed when no reporting is wanted (fence/rally).
    let progress_total = waypoints.len() as u16;
    progress(0, progress_total);
    // ArduPilot reserves mission slot 0 for home, so the wire count is waypoints + 1: seq 0 is a
    // home placeholder and the operator's waypoints follow at seq 1.. (download dropped slot 0). PX4
    // has no home slot: the waypoints map straight to seq 0..len.
    let count = waypoints.len() as u16 + reserve_home as u16;

    // 1. Announce item count
    log::info!(
        "MAVLink mission upload start: announcing {} items ({} waypoints{})",
        count, waypoints.len(), if reserve_home { " + home slot" } else { "" }
    );
    if let Err(e) = send(cmd_tx, MavMessage::MISSION_COUNT(MISSION_COUNT_DATA {
        target_system: fc_sysid,
        target_component: AUTOPILOT_COMPONENT,
        count,
        mission_type,
        opaque_id: 0,
    })) {
        unregister(cmd_tx);
        return Err(e);
    }

    // 2. Respond to the FC's item requests (MISSION_REQUEST_INT *or* the deprecated MISSION_REQUEST)
    //    until we receive MISSION_ACK.
    let deadline = Instant::now() + UPLOAD_DEADLINE + UPLOAD_PER_ITEM * waypoints.len() as u32;
    loop {
        if Instant::now() > deadline {
            unregister(cmd_tx);
            return Err("Upload timed out waiting for FC".into());
        }
        match rx.recv_timeout(ITEM_TIMEOUT) {
            Ok(MavMessage::MISSION_REQUEST_INT(req)) => {
                if let Err(e) = respond_item(cmd_tx, req.seq, waypoints, fc_sysid, reserve_home, mission_type, px4) {
                    unregister(cmd_tx);
                    return Err(e);
                }
                progress((req.seq + 1).saturating_sub(reserve_home as u16), progress_total);
            }
            Ok(MavMessage::MISSION_REQUEST(req)) => {
                // Deprecated float-coordinate request — still answer with MISSION_ITEM_INT (the FC
                // accepts it). Without this the upload stalls → MAV_MISSION_OPERATION_CANCELLED.
                // (ArduPilot SITL uses this variant.)
                if let Err(e) = respond_item(cmd_tx, req.seq, waypoints, fc_sysid, reserve_home, mission_type, px4) {
                    unregister(cmd_tx);
                    return Err(e);
                }
                progress((req.seq + 1).saturating_sub(reserve_home as u16), progress_total);
            }
            Ok(MavMessage::MISSION_ACK(ack)) => {
                unregister(cmd_tx);
                return if ack.mavtype == MavMissionResult::MAV_MISSION_ACCEPTED {
                    log::info!("MAVLink mission upload complete: {} items accepted", count);
                    Ok(())
                } else {
                    Err(format!("FC rejected upload: {:?}", ack.mavtype))
                };
            }
            Ok(other) => {
                // Anything else on the mission channel during an upload is unexpected (e.g. another GCS
                // starting its own mission op → the FC cancels ours). Log it so we can tell.
                log::warn!("MAVLink upload: unexpected mission msg during upload: {other:?}");
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                unregister(cmd_tx);
                return Err("FC stopped responding during upload".into());
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                return Err("MAVLink handler stopped".into());
            }
        }
    }
}

/// Send the mission item the FC requested for `seq`. With `reserve_home` (ArduPilot): seq 0 = home
/// placeholder, seq 1..=len = the operator's waypoints. Without it (PX4): seq 0..len map straight to
/// the waypoints. Always replies with MISSION_ITEM_INT (the FC accepts it for either request variant).
fn respond_item(
    cmd_tx: &mpsc::Sender<MavlinkCommand>,
    seq: u16,
    waypoints: &[ArduWaypoint],
    fc_sysid: u8,
    reserve_home: bool,
    mission_type: MavMissionType,
    px4: bool,
) -> Result<(), String> {
    let item = if reserve_home && seq == 0 {
        log::debug!("MAVLink upload seq 0 (home placeholder)");
        home_item(waypoints, fc_sysid)
    } else {
        let idx = seq as usize - reserve_home as usize;
        if idx >= waypoints.len() {
            return Err(format!("FC requested WP {} but mission has only {}", seq, waypoints.len()));
        }
        log::debug!("MAVLink upload item seq {seq}: {:?}", waypoints[idx]);
        wp_to_item(&waypoints[idx], seq, fc_sysid, mission_type, px4)
    };
    send(cmd_tx, MavMessage::MISSION_ITEM_INT(item))
}

/// Clear all missions stored on the FC.
pub fn clear(
    cmd_tx: &mpsc::Sender<MavlinkCommand>,
    fc_sysid: u8,
    mission_type: MavMissionType,
) -> Result<(), String> {
    let rx = register(cmd_tx, fc_sysid)?;

    if let Err(e) = send(cmd_tx, MavMessage::MISSION_CLEAR_ALL(MISSION_CLEAR_ALL_DATA {
        target_system: fc_sysid,
        target_component: AUTOPILOT_COMPONENT,
        mission_type,
    })) {
        unregister(cmd_tx);
        return Err(e);
    }

    match rx.recv_timeout(ITEM_TIMEOUT) {
        Ok(MavMessage::MISSION_ACK(ack)) => {
            unregister(cmd_tx);
            if ack.mavtype == MavMissionResult::MAV_MISSION_ACCEPTED {
                Ok(())
            } else {
                Err(format!("FC rejected clear: {:?}", ack.mavtype))
            }
        }
        Ok(_) => { unregister(cmd_tx); Err("Unexpected response during clear".into()) }
        Err(e) => { unregister(cmd_tx); Err(format!("Clear failed: {}", e)) }
    }
}

// ── Internal helpers ──────────────────────────────────────────────────────────

fn register(cmd_tx: &mpsc::Sender<MavlinkCommand>, sysid: u8) -> Result<mpsc::Receiver<MavMessage>, String> {
    let (tx, rx) = mpsc::channel();
    cmd_tx.send(MavlinkCommand::RegisterMissionReceiver { sysid, tx })
        .map_err(|_| "MAVLink handler stopped".to_string())?;
    // Small sleep to ensure handler loop picks up the registration before we send the first message.
    // Without this there is a tiny race where the first FC response arrives before registration.
    std::thread::sleep(Duration::from_millis(10));
    Ok(rx)
}

fn unregister(cmd_tx: &mpsc::Sender<MavlinkCommand>) {
    let _ = cmd_tx.send(MavlinkCommand::UnregisterMissionReceiver);
}

fn send(cmd_tx: &mpsc::Sender<MavlinkCommand>, msg: MavMessage) -> Result<(), String> {
    let (reply_tx, reply_rx) = mpsc::channel();
    cmd_tx.send(MavlinkCommand::SendMessage { msg, reply: reply_tx })
        .map_err(|_| "MAVLink handler stopped".to_string())?;
    reply_rx.recv_timeout(Duration::from_secs(5))
        .map_err(|_| "MAVLink send timed out".to_string())?
}

fn make_ack(target: u8, result: MavMissionResult, mission_type: MavMissionType) -> MavMessage {
    MavMessage::MISSION_ACK(MISSION_ACK_DATA {
        target_system: target,
        target_component: AUTOPILOT_COMPONENT,
        mavtype: result,
        mission_type,
        opaque_id: 0,
    })
}

fn wait_for_count(rx: &mpsc::Receiver<MavMessage>, timeout: Duration) -> Result<u16, String> {
    let deadline = Instant::now() + timeout;
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err("Timeout waiting for MISSION_COUNT from FC".into());
        }
        match rx.recv_timeout(remaining) {
            Ok(MavMessage::MISSION_COUNT(mc)) => return Ok(mc.count),
            Ok(_) => continue,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                return Err("Timeout waiting for MISSION_COUNT from FC".into());
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                return Err("MAVLink handler stopped".into());
            }
        }
    }
}

fn wait_for_item(
    rx: &mpsc::Receiver<MavMessage>,
    expected_seq: u16,
    timeout: Duration,
) -> Result<ArduWaypoint, String> {
    let deadline = Instant::now() + timeout;
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(format!("Timeout waiting for MISSION_ITEM_INT seq={}", expected_seq));
        }
        match rx.recv_timeout(remaining) {
            Ok(MavMessage::MISSION_ITEM_INT(item)) if item.seq == expected_seq => {
                return Ok(item_to_wp(&item));
            }
            Ok(_) => continue, // wrong seq or other mission msg — skip
            Err(mpsc::RecvTimeoutError::Timeout) => {
                return Err(format!("Timeout for MISSION_ITEM_INT seq={}", expected_seq));
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                return Err("MAVLink handler stopped".into());
            }
        }
    }
}

// ── MAVLink ↔ ArduWaypoint conversion ────────────────────────────────────────

fn item_to_wp(item: &MISSION_ITEM_INT_DATA) -> ArduWaypoint {
    ArduWaypoint {
        command: item.command as u16,
        frame:   item.frame as u8,
        param1:  finite_or_zero(item.param1),
        param2:  finite_or_zero(item.param2),
        param3:  finite_or_zero(item.param3),
        param4:  finite_or_zero(item.param4),
        lat:     item.x,
        lon:     item.y,
        alt:     finite_or_zero(item.z),
        autocontinue: item.autocontinue != 0,
    }
}

/// Home placeholder for mission slot 0. ArduPilot replaces slot 0 with the vehicle's actual home on
/// upload, so the coordinates are nominal — we seed them from the first authored waypoint (a sane,
/// in-area fallback) so a firmware that *does* keep them never lands on 0/0 in the ocean.
fn home_item(waypoints: &[ArduWaypoint], target: u8) -> MISSION_ITEM_INT_DATA {
    let (lat, lon) = waypoints.first().map(|w| (w.lat, w.lon)).unwrap_or((0, 0));
    MISSION_ITEM_INT_DATA {
        target_system:    target,
        target_component: AUTOPILOT_COMPONENT,
        seq:              0,
        frame:            MavFrame::MAV_FRAME_GLOBAL,
        command:          MavCmd::MAV_CMD_NAV_WAYPOINT,
        current:          1, // slot 0 is the "current"/home item
        autocontinue:     1,
        param1: 0.0, param2: 0.0, param3: 0.0, param4: 0.0,
        x: lat, y: lon, z: 0.0,
        mission_type: MavMissionType::MAV_MISSION_TYPE_MISSION,
    }
}

fn wp_to_item(wp: &ArduWaypoint, seq: u16, target: u8, mission_type: MavMissionType, px4: bool) -> MISSION_ITEM_INT_DATA {
    // PX4 reads param4 of a position item as a FIXED yaw when it is a number — 0 means "hold north the
    // whole leg" — and only applies its yaw mode (MPC_YAW_MODE: face the waypoint / along track) when
    // param4 is NaN. The planner's default yaw is 0 = "not set", so send NaN there (what QGC does).
    // ArduPilot ignores param4 on these items unless WP_YAW_BEHAVIOR asks for it, so leave it alone.
    let param4 = if px4 && wp.param4 == 0.0 && cmd_yaw_in_param4(wp.command) { f32::NAN } else { wp.param4 };
    MISSION_ITEM_INT_DATA {
        target_system:    target,
        target_component: AUTOPILOT_COMPONENT,
        seq,
        // The frame is the planner's business: the frontend puts pure action items (DO_* / CONDITION_*)
        // into MAV_FRAME_MISSION before a MISSION upload (missionArdupilot.ts, framesForUpload); fence
        // and rally items keep the global frames their editors set. Passed through unchanged here.
        frame:        u8_to_frame(wp.frame),
        command:      u16_to_cmd(wp.command),
        // `current` flags the active waypoint of a real mission (slot 0); meaningless for fence/rally.
        current:      if seq == 0 && mission_type == MavMissionType::MAV_MISSION_TYPE_MISSION { 1 } else { 0 },
        autocontinue: wp.autocontinue as u8,
        param1:       wp.param1,
        param2:       wp.param2,
        param3:       wp.param3,
        param4,
        x:            wp.lat,
        y:            wp.lon,
        z:            wp.alt,
        mission_type,
    }
}

// Round-trip-faithful int → enum: the MavCmd/MavFrame enums (ardupilotmega dialect) cover every
// command/frame ArduPilot emits, so we map by their numeric discriminant via FromPrimitive instead
// of a hand-maintained whitelist. This preserves any command the FC sends — including ones Kite has
// no dedicated editor for yet — on download→upload, instead of silently rewriting them to a plain
// waypoint. Truly-unknown values (not in the dialect) fall back to a safe default.
/// Position items whose param4 PX4 reads as a yaw angle (`parse_mavlink_mission_item`): WAYPOINT,
/// LOITER_UNLIM, LAND, TAKEOFF, VTOL_TAKEOFF/LAND — and LOITER_TIME: the dialect says "xtrack location"
/// there, but PX4 up to 1.17 reads param4 as the loiter yaw as well (`yaw = wrap_2pi(radians(param4))`,
/// fixed in 1.18 by PX4 #27455), so a 0 makes a multicopter turn north for the loiter; NaN gives no yaw
/// and xtrack 0 on every version. Not LOITER_TURNS / SPLINE_WAYPOINT (PX4 rejects both as UNSUPPORTED).
/// Only consulted on the PX4 path (see `wp_to_item`).
fn cmd_yaw_in_param4(cmd: u16) -> bool {
    matches!(cmd, 16 | 17 | 19 | 21 | 22 | 84 | 85)
}

fn u8_to_frame(v: u8) -> MavFrame {
    MavFrame::from_u8(v).unwrap_or(MavFrame::MAV_FRAME_GLOBAL_RELATIVE_ALT)
}

fn u16_to_cmd(v: u16) -> MavCmd {
    MavCmd::from_u16(v).unwrap_or(MavCmd::MAV_CMD_NAV_WAYPOINT)
}

#[cfg(test)]
mod param4_tests {
    use super::*;

    fn wp(command: u16, param4: f32) -> ArduWaypoint {
        ArduWaypoint {
            command, frame: 3, param1: 0.0, param2: 0.0, param3: 0.0, param4,
            lat: 0, lon: 0, alt: 50.0, autocontinue: true,
        }
    }

    fn param4_out(command: u16, param4: f32, px4: bool) -> f32 {
        wp_to_item(&wp(command, param4), 1, 1, MavMissionType::MAV_MISSION_TYPE_MISSION, px4).param4
    }

    #[test]
    fn px4_unset_yaw_goes_out_as_nan_on_yaw_items_including_loiter_time() {
        for cmd in [16u16, 17, 19, 21, 22, 84, 85] {
            assert!(param4_out(cmd, 0.0, true).is_nan(), "cmd {cmd}");
        }
    }

    #[test]
    fn px4_explicit_yaw_and_non_yaw_items_pass_through() {
        assert_eq!(param4_out(16, 90.0, true), 90.0);
        assert_eq!(param4_out(31, 0.0, true), 0.0); // LOITER_TO_ALT: param4 = xtrack only
        assert_eq!(param4_out(178, 0.0, true), 0.0); // DO_CHANGE_SPEED
    }

    #[test]
    fn ardupilot_param4_is_never_touched() {
        assert_eq!(param4_out(16, 0.0, false), 0.0);
        assert_eq!(param4_out(19, 0.0, false), 0.0);
    }
}

/// A fake handler thread with a scripted FC behind it: it owns the command receiver like the real
/// handler, answers every send, and replies through the registered mission receiver.
#[cfg(test)]
#[allow(deprecated)] // the scripted FC requests items with the deprecated MISSION_REQUEST as well
mod fake_link_tests {
    use super::*;
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};
    use std::thread;

    use ::mavlink::ardupilotmega::{MISSION_REQUEST_DATA, MISSION_REQUEST_INT_DATA as REQ_INT};
    use ::mavlink::{Message, MessageData};

    const SYSID: u8 = 1;
    const MISSION: MavMissionType = MavMissionType::MAV_MISSION_TYPE_MISSION;
    const FENCE: MavMissionType = MavMissionType::MAV_MISSION_TYPE_FENCE;

    #[derive(Debug, Clone, PartialEq)]
    enum Ev {
        Register,
        Unregister,
        Sent(u32),
    }

    #[derive(Clone)]
    struct Fc {
        store: HashMap<u32, Vec<MISSION_ITEM_INT_DATA>>,
        float_requests: bool,
        upload_result: MavMissionResult,
        clear_result: MavMissionResult,
        clear_unexpected: bool,
        request_past_end: bool,
        delay: Duration,
    }

    impl Default for Fc {
        fn default() -> Self {
            Self {
                store: HashMap::new(),
                float_requests: false,
                upload_result: MavMissionResult::MAV_MISSION_ACCEPTED,
                clear_result: MavMissionResult::MAV_MISSION_ACCEPTED,
                clear_unexpected: false,
                request_past_end: false,
                delay: Duration::ZERO,
            }
        }
    }

    impl Fc {
        fn with(mut self, t: MavMissionType, items: Vec<MISSION_ITEM_INT_DATA>) -> Self {
            self.store.insert(t as u32, items);
            self
        }
        fn items(&self, t: MavMissionType) -> &[MISSION_ITEM_INT_DATA] {
            self.store.get(&(t as u32)).map(Vec::as_slice).unwrap_or(&[])
        }
    }

    struct End {
        fc: Fc,
        gcs: Vec<MavMessage>,
        slot_empty: bool,
        replaced: usize,
        log: Vec<Ev>,
    }

    struct Fake {
        fc: Fc,
        slot: Option<(u8, mpsc::Sender<MavMessage>)>,
        upload: Option<(u32, u16, Vec<MISSION_ITEM_INT_DATA>)>,
        log: Arc<Mutex<Vec<Ev>>>,
        gcs: Vec<MavMessage>,
        replaced: usize,
    }

    struct FakeLink {
        join: thread::JoinHandle<End>,
    }

    impl FakeLink {
        /// Drops the caller's sender, so the fake drains its queue and ends.
        fn finish(self, cmd_tx: mpsc::Sender<MavlinkCommand>) -> End {
            drop(cmd_tx);
            self.join.join().expect("fake handler panicked")
        }
    }

    fn spawn(fc: Fc) -> (mpsc::Sender<MavlinkCommand>, FakeLink) {
        let (tx, rx) = mpsc::channel();
        let log = Arc::new(Mutex::new(Vec::new()));
        let fake = Fake { fc, slot: None, upload: None, log, gcs: Vec::new(), replaced: 0 };
        (tx, FakeLink { join: thread::spawn(move || fake.run(rx)) })
    }

    impl Fake {
        fn note(&self, ev: Ev) {
            self.log.lock().unwrap().push(ev);
        }

        fn run(mut self, rx: mpsc::Receiver<MavlinkCommand>) -> End {
            while let Ok(cmd) = rx.recv() {
                match cmd {
                    MavlinkCommand::RegisterMissionReceiver { sysid, tx } => {
                        self.note(Ev::Register);
                        if self.slot.replace((sysid, tx)).is_some() {
                            self.replaced += 1;
                        }
                    }
                    MavlinkCommand::UnregisterMissionReceiver => {
                        self.note(Ev::Unregister);
                        self.slot = None;
                    }
                    MavlinkCommand::SendMessage { msg, reply } => {
                        let id = msg.message_id();
                        self.note(Ev::Sent(id));
                        self.gcs.push(msg.clone());
                        let _ = reply.send(Ok(()));
                        if !self.fc.delay.is_zero() {
                            thread::sleep(self.fc.delay);
                        }
                        for answer in self.answer(&msg) {
                            self.forward(answer);
                        }
                    }
                    _ => {}
                }
            }
            End {
                slot_empty: self.slot.is_none(),
                fc: self.fc,
                gcs: self.gcs,
                replaced: self.replaced,
                log: self.log.lock().unwrap().clone(),
            }
        }

        fn forward(&mut self, msg: MavMessage) {
            if let Some((target, tx)) = &self.slot {
                if *target == SYSID && tx.send(msg).is_err() {
                    self.slot = None;
                }
            }
        }

        fn request(&self, seq: u16, mission_type: MavMissionType) -> MavMessage {
            if self.fc.float_requests {
                MavMessage::MISSION_REQUEST(MISSION_REQUEST_DATA { seq, mission_type, ..Default::default() })
            } else {
                MavMessage::MISSION_REQUEST_INT(REQ_INT { seq, mission_type, ..Default::default() })
            }
        }

        fn ack(result: MavMissionResult, mission_type: MavMissionType) -> MavMessage {
            MavMessage::MISSION_ACK(MISSION_ACK_DATA { mavtype: result, mission_type, ..Default::default() })
        }

        fn answer(&mut self, msg: &MavMessage) -> Vec<MavMessage> {
            match msg {
                MavMessage::MISSION_REQUEST_LIST(r) => vec![MavMessage::MISSION_COUNT(MISSION_COUNT_DATA {
                    count: self.fc.items(r.mission_type).len() as u16,
                    mission_type: r.mission_type,
                    ..Default::default()
                })],
                MavMessage::MISSION_REQUEST_INT(r) => self.fc.items(r.mission_type).get(r.seq as usize)
                    .map(|it| MavMessage::MISSION_ITEM_INT(MISSION_ITEM_INT_DATA { seq: r.seq, ..it.clone() }))
                    .into_iter().collect(),
                MavMessage::MISSION_COUNT(c) => {
                    self.upload = Some((c.mission_type as u32, c.count, Vec::new()));
                    vec![self.request(0, c.mission_type)]
                }
                MavMessage::MISSION_ITEM_INT(it) => {
                    let Some((t, count, mut got)) = self.upload.take() else { return vec![] };
                    got.push(it.clone());
                    if it.seq + 1 < count {
                        self.upload = Some((t, count, got));
                        vec![self.request(it.seq + 1, it.mission_type)]
                    } else if self.fc.request_past_end {
                        self.upload = Some((t, count, got));
                        vec![self.request(count, it.mission_type)]
                    } else {
                        if self.fc.upload_result == MavMissionResult::MAV_MISSION_ACCEPTED {
                            self.fc.store.insert(t, got);
                        }
                        vec![Self::ack(self.fc.upload_result, it.mission_type)]
                    }
                }
                MavMessage::MISSION_CLEAR_ALL(c) => {
                    if self.fc.clear_unexpected {
                        return vec![MavMessage::MISSION_COUNT(MISSION_COUNT_DATA::default())];
                    }
                    if self.fc.clear_result == MavMissionResult::MAV_MISSION_ACCEPTED {
                        self.fc.store.remove(&(c.mission_type as u32));
                    }
                    vec![Self::ack(self.fc.clear_result, c.mission_type)]
                }
                _ => vec![],
            }
        }
    }

    fn item(command: u16, lat: i32, lon: i32, alt: f32, param4: f32) -> MISSION_ITEM_INT_DATA {
        MISSION_ITEM_INT_DATA {
            command: u16_to_cmd(command),
            frame: MavFrame::MAV_FRAME_GLOBAL_RELATIVE_ALT,
            x: lat,
            y: lon,
            z: alt,
            param4,
            autocontinue: 1,
            ..Default::default()
        }
    }

    fn wp(command: u16, lat: i32, lon: i32, alt: f32) -> ArduWaypoint {
        ArduWaypoint {
            command, frame: 3, param1: 0.0, param2: 0.0, param3: 0.0, param4: 0.0,
            lat, lon, alt, autocontinue: true,
        }
    }

    /// Every mission message Kite sent addresses the FC's autopilot component.
    fn assert_addressed(gcs: &[MavMessage]) {
        for m in gcs {
            let (s, c) = match m {
                MavMessage::MISSION_REQUEST_LIST(d) => (d.target_system, d.target_component),
                MavMessage::MISSION_REQUEST_INT(d) => (d.target_system, d.target_component),
                MavMessage::MISSION_COUNT(d) => (d.target_system, d.target_component),
                MavMessage::MISSION_ITEM_INT(d) => (d.target_system, d.target_component),
                MavMessage::MISSION_ACK(d) => (d.target_system, d.target_component),
                MavMessage::MISSION_CLEAR_ALL(d) => (d.target_system, d.target_component),
                other => panic!("unexpected GCS message {other:?}"),
            };
            assert_eq!((s, c), (SYSID, AUTOPILOT_COMPONENT), "{m:?}");
        }
    }

    fn final_ack(gcs: &[MavMessage]) -> Option<(MavMissionResult, MavMissionType)> {
        match gcs.last() {
            Some(MavMessage::MISSION_ACK(a)) => Some((a.mavtype, a.mission_type)),
            _ => None,
        }
    }

    fn count_sent(gcs: &[MavMessage], id: u32) -> usize {
        gcs.iter().filter(|m| m.message_id() == id).count()
    }

    fn assert_clean(end: &End) {
        assert!(end.slot_empty, "mission receiver left registered: {:?}", end.log);
        assert_eq!(end.replaced, 0, "a register replaced another receiver");
        let regs = end.log.iter().filter(|e| **e == Ev::Register).count();
        let unregs = end.log.iter().filter(|e| **e == Ev::Unregister).count();
        assert_eq!(regs, unregs, "every register is matched by an unregister: {:?}", end.log);
    }

    #[test]
    fn download_drops_the_home_slot() {
        let fc = Fc::default().with(MISSION, vec![
            item(16, 0, 0, 0.0, 0.0),
            item(22, 470000000, 80000000, 30.0, 0.0),
            item(16, 470010000, 80010000, 50.0, 0.0),
        ]);
        let (tx, link) = spawn(fc);
        let mut progress = Vec::new();
        let wps = download(&tx, SYSID, true, MISSION, |c, t| progress.push((c, t))).unwrap();
        let end = link.finish(tx);

        assert_eq!(wps.iter().map(|w| (w.command, w.lat, w.lon)).collect::<Vec<_>>(),
            vec![(22, 470000000, 80000000), (16, 470010000, 80010000)]);
        assert_eq!(progress, vec![(0, 2), (0, 2), (1, 2), (2, 2)]);
        assert_eq!(count_sent(&end.gcs, REQ_INT::ID), 3);
        assert_eq!(final_ack(&end.gcs), Some((MavMissionResult::MAV_MISSION_ACCEPTED, MISSION)));
        assert_addressed(&end.gcs);
        assert_clean(&end);
    }

    #[test]
    fn download_without_home_slot_keeps_seq0_and_zeroes_nan() {
        let fc = Fc::default().with(MISSION, vec![
            item(22, 470000000, 80000000, 30.0, f32::NAN),
            item(16, 470010000, 80010000, 50.0, 0.0),
        ]);
        let (tx, link) = spawn(fc);
        let mut progress = Vec::new();
        let wps = download(&tx, SYSID, false, MISSION, |c, t| progress.push((c, t))).unwrap();
        let end = link.finish(tx);

        assert_eq!(wps.len(), 2);
        assert_eq!((wps[0].command, wps[0].param4), (22, 0.0));
        assert_eq!(progress, vec![(0, 2), (1, 2), (2, 2)]);
        assert_eq!(final_ack(&end.gcs), Some((MavMissionResult::MAV_MISSION_ACCEPTED, MISSION)));
        assert_addressed(&end.gcs);
        assert_clean(&end);
    }

    #[test]
    fn empty_download_acks_without_item_requests() {
        let (tx, link) = spawn(Fc::default());
        let mut progress = Vec::new();
        let wps = download(&tx, SYSID, true, FENCE, |c, t| progress.push((c, t))).unwrap();
        let end = link.finish(tx);

        assert!(wps.is_empty());
        assert_eq!(progress, vec![(0, 0)]);
        assert_eq!(count_sent(&end.gcs, REQ_INT::ID), 0);
        assert_eq!(final_ack(&end.gcs), Some((MavMissionResult::MAV_MISSION_ACCEPTED, FENCE)));
        assert_clean(&end);
    }

    #[test]
    fn upload_answers_the_deprecated_request_with_a_home_placeholder() {
        let fc = Fc { float_requests: true, ..Fc::default() };
        let (tx, link) = spawn(fc);
        let wps = [wp(22, 470000000, 80000000, 30.0), wp(16, 470010000, 80010000, 50.0)];
        let mut progress = Vec::new();
        upload(&tx, SYSID, &wps, true, MISSION, false, |c, t| progress.push((c, t))).unwrap();
        let end = link.finish(tx);

        let got = end.fc.items(MISSION);
        assert_eq!(got.len(), 3);
        assert_eq!((got[0].seq, got[0].current, got[0].x, got[0].y), (0, 1, 470000000, 80000000));
        assert_eq!(got[0].frame, MavFrame::MAV_FRAME_GLOBAL);
        assert_eq!(got[1..].iter().map(|i| (i.seq, i.command as u16, i.z)).collect::<Vec<_>>(),
            vec![(1, 22, 30.0), (2, 16, 50.0)]);
        assert_eq!(got[1].param4, 0.0, "ArduPilot keeps yaw 0");
        assert_eq!(progress, vec![(0, 2), (0, 2), (1, 2), (2, 2)]);
        match &end.gcs[0] {
            MavMessage::MISSION_COUNT(c) => assert_eq!((c.count, c.mission_type), (3, MISSION)),
            other => panic!("upload must start with MISSION_COUNT, got {other:?}"),
        }
        assert_addressed(&end.gcs);
        assert_clean(&end);
    }

    #[test]
    fn upload_answers_request_int_without_home_slot_and_px4_nan_yaw() {
        let (tx, link) = spawn(Fc::default());
        let wps = [wp(22, 470000000, 80000000, 30.0), wp(16, 470010000, 80010000, 50.0)];
        let mut progress = Vec::new();
        upload(&tx, SYSID, &wps, false, MISSION, true, |c, t| progress.push((c, t))).unwrap();
        let end = link.finish(tx);

        let got = end.fc.items(MISSION);
        assert_eq!(got.iter().map(|i| (i.seq, i.command as u16)).collect::<Vec<_>>(), vec![(0, 22), (1, 16)]);
        assert!(got.iter().all(|i| i.param4.is_nan()), "PX4 unset yaw goes out as NaN");
        assert_eq!(got[0].current, 1);
        assert_eq!(progress, vec![(0, 2), (1, 2), (2, 2)]);
        assert_addressed(&end.gcs);
        assert_clean(&end);
    }

    #[test]
    fn clear_removes_the_fc_store() {
        let fc = Fc::default().with(FENCE, vec![item(5003, 470000000, 80000000, 0.0, 0.0)]);
        let (tx, link) = spawn(fc);
        clear(&tx, SYSID, FENCE).unwrap();
        let end = link.finish(tx);

        assert!(end.fc.items(FENCE).is_empty());
        assert_eq!(end.gcs.len(), 1);
        match &end.gcs[0] {
            MavMessage::MISSION_CLEAR_ALL(c) => assert_eq!(c.mission_type, FENCE),
            other => panic!("clear sends MISSION_CLEAR_ALL, got {other:?}"),
        }
        assert_addressed(&end.gcs);
        assert_clean(&end);
    }

    #[test]
    fn upload_rejected_by_ack_reports_the_result() {
        let old = vec![item(16, 1, 1, 10.0, 0.0)];
        let fc = Fc { upload_result: MavMissionResult::MAV_MISSION_NO_SPACE, ..Fc::default() }.with(MISSION, old);
        let (tx, link) = spawn(fc);
        let err = upload(&tx, SYSID, &[wp(16, 2, 2, 20.0)], true, MISSION, false, |_, _| {}).unwrap_err();
        let end = link.finish(tx);

        assert_eq!(err, "FC rejected upload: MAV_MISSION_NO_SPACE");
        assert_eq!(end.fc.items(MISSION).len(), 1, "FC keeps its mission");
        assert_clean(&end);
    }
}
