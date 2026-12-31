// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// MAVLink mission microprotocol (upload / download / clear), https://mavlink.io/en/services/mission.html
// Runs over the handler's command channel and never holds the AppState mutex, so a disconnect can proceed.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use ::mavlink::ardupilotmega::{
    MavFrame, MavCmd, MavMissionType, MavMissionResult, MavMessage,
    MISSION_REQUEST_LIST_DATA, MISSION_COUNT_DATA, MISSION_REQUEST_INT_DATA,
    MISSION_ITEM_INT_DATA, MISSION_ACK_DATA, MISSION_CLEAR_ALL_DATA,
};
use ::mavlink::MavlinkVersion;
use num_traits::FromPrimitive;
use serde::{Deserialize, Serialize};

use super::handler::{MavlinkCommand, MissionFrame};
use crate::state::MavTarget;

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

/// Download the mission stored on the FC. `reserve_home`: ArduPilot keeps home in item 0, which is
/// dropped here (PX4 has no home slot). `progress(current, total)` counts real waypoints: `(0, n)` once
/// the count is known, then after each item.
pub fn download(
    target: &MavTarget,
    reserve_home: bool,
    mission_type: MavMissionType,
    mut progress: impl FnMut(u16, u16),
) -> Result<Vec<ArduWaypoint>, String> {
    let (cmd_tx, fc_sysid) = (&target.cmd_tx, target.sysid);
    let session = Session::open(target)?;
    let rx = &session.rx;

    send(cmd_tx, MavMessage::MISSION_REQUEST_LIST(MISSION_REQUEST_LIST_DATA {
        target_system: fc_sysid,
        target_component: AUTOPILOT_COMPONENT,
        mission_type,
    }))?;

    let count = wait_for_count(rx, mission_type, COUNT_TIMEOUT)?;
    log::info!("MAVLink mission download: FC reports {} items", count);
    let total = count.saturating_sub(reserve_home as u16);
    progress(0, total);

    if count == 0 {
        let _ = send(cmd_tx, make_ack(fc_sysid, MavMissionResult::MAV_MISSION_ACCEPTED, mission_type));
        return Ok(vec![]);
    }

    // Seq 0 is requested even when it is the home slot (the FC answers in order) and dropped; `upload`
    // puts a home placeholder back at seq 0.
    let mut items = Vec::with_capacity(count.saturating_sub(reserve_home as u16) as usize);
    for seq in 0..count {
        send(cmd_tx, MavMessage::MISSION_REQUEST_INT(MISSION_REQUEST_INT_DATA {
            target_system: fc_sysid,
            target_component: AUTOPILOT_COMPONENT,
            seq,
            mission_type,
        }))?;

        let wp = wait_for_item(rx, seq, mission_type, ITEM_TIMEOUT)?;
        if reserve_home && seq == 0 {
            log::debug!("MAVLink download seq 0 (home slot, dropped): {wp:?}");
        } else {
            log::debug!("MAVLink download item seq {seq}: {wp:?}");
            items.push(wp);
        }
        // seq 0 with reserve_home is the home slot → stays "0 of n"; real WPs count from 1.
        progress((seq + 1).saturating_sub(reserve_home as u16), total);
    }

    let _ = send(cmd_tx, make_ack(fc_sysid, MavMissionResult::MAV_MISSION_ACCEPTED, mission_type));
    log::info!("MAVLink mission download complete: {} items", items.len());
    Ok(items)
}

/// Replaces the FC's items of `mission_type`.
// `#[allow(deprecated)]`: ArduPilot can request items with the deprecated `MISSION_REQUEST` (float)
// variant instead of `MISSION_REQUEST_INT` — we must answer both or the FC stalls and cancels.
#[allow(deprecated)]
pub fn upload(
    target: &MavTarget,
    waypoints: &[ArduWaypoint],
    reserve_home: bool,
    mission_type: MavMissionType,
    px4: bool,
    mut progress: impl FnMut(u16, u16),
) -> Result<(), String> {
    if let Some((i, id)) = unknown_command(waypoints) {
        return Err(format!(
            "Item {} uses mission command {}, which this version of Kite cannot send. Nothing was uploaded.",
            i + 1, id
        ));
    }
    let (cmd_tx, fc_sysid) = (&target.cmd_tx, target.sysid);
    let session = Session::open(target)?;
    let rx = &session.rx;
    // Progress counts real waypoints (the home slot is excluded), as in `download`. This first call stays
    // ahead of the first send: `ardu_mission_upload` tells a refusal from a broken upload by it.
    let progress_total = waypoints.len() as u16;
    progress(0, progress_total);
    // ArduPilot reserves mission slot 0 for home, so the wire count is waypoints + 1: seq 0 is a
    // home placeholder and the operator's waypoints follow at seq 1.. (download dropped slot 0). PX4
    // has no home slot: the waypoints map straight to seq 0..len.
    let count = waypoints.len() as u16 + reserve_home as u16;

    log::info!(
        "MAVLink mission upload start: announcing {} items ({} waypoints{})",
        count, waypoints.len(), if reserve_home { " + home slot" } else { "" }
    );
    send(cmd_tx, MavMessage::MISSION_COUNT(MISSION_COUNT_DATA {
        target_system: fc_sysid,
        target_component: AUTOPILOT_COMPONENT,
        count,
        mission_type,
        opaque_id: 0,
    }))?;

    let deadline = Instant::now() + UPLOAD_DEADLINE + UPLOAD_PER_ITEM * waypoints.len() as u32;
    // An ACCEPTED before the FC asked for the last item is a late ACK of an earlier transfer.
    let mut last_requested = count == 0;
    loop {
        if Instant::now() > deadline {
            return Err("Upload timed out waiting for FC".into());
        }
        match recv_own(rx, mission_type, ITEM_TIMEOUT, true) {
            Ok(MavMessage::MISSION_REQUEST_INT(req)) => {
                respond_item(cmd_tx, req.seq, waypoints, fc_sysid, reserve_home, mission_type, px4)?;
                last_requested |= req.seq + 1 == count;
                progress((req.seq + 1).saturating_sub(reserve_home as u16), progress_total);
            }
            Ok(MavMessage::MISSION_REQUEST(req)) => {
                respond_item(cmd_tx, req.seq, waypoints, fc_sysid, reserve_home, mission_type, px4)?;
                last_requested |= req.seq + 1 == count;
                progress((req.seq + 1).saturating_sub(reserve_home as u16), progress_total);
            }
            Ok(MavMessage::MISSION_ACK(ack))
                if ack.mavtype == MavMissionResult::MAV_MISSION_ACCEPTED && !last_requested =>
            {
                log::debug!("MAVLink upload: ACCEPTED before the last item was requested, ignored");
            }
            Ok(MavMessage::MISSION_ACK(ack)) => {
                return if ack.mavtype == MavMissionResult::MAV_MISSION_ACCEPTED {
                    log::info!("MAVLink mission upload complete: {} items accepted", count);
                    Ok(())
                } else {
                    Err(format!("FC rejected upload: {:?}", ack.mavtype))
                };
            }
            Ok(other) => {
                // Unexpected here, e.g. another GCS starting its own mission op (the FC then cancels ours).
                log::warn!("MAVLink upload: unexpected mission msg during upload: {other:?}");
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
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

/// MISSION_CLEAR_ALL acts on `mission_type` only (mission, fence or rally).
pub fn clear(target: &MavTarget, mission_type: MavMissionType) -> Result<(), String> {
    let (cmd_tx, fc_sysid) = (&target.cmd_tx, target.sysid);
    let session = Session::open(target)?;

    send(cmd_tx, MavMessage::MISSION_CLEAR_ALL(MISSION_CLEAR_ALL_DATA {
        target_system: fc_sysid,
        target_component: AUTOPILOT_COMPONENT,
        mission_type,
    }))?;

    match recv_own(&session.rx, mission_type, ITEM_TIMEOUT, true) {
        Ok(MavMessage::MISSION_ACK(ack)) => {
            if ack.mavtype == MavMissionResult::MAV_MISSION_ACCEPTED {
                Ok(())
            } else {
                Err(format!("FC rejected clear: {:?}", ack.mavtype))
            }
        }
        Ok(_) => Err("Unexpected response during clear".into()),
        Err(e) => Err(format!("Clear failed: {}", e)),
    }
}

// ── Internal helpers ──────────────────────────────────────────────────────────

/// One link's mission-operation gate (the handler has one receiver slot): a second operation waits,
/// nothing is rejected, every holder ends by its own timeouts. Never waited on while params_rt::PARAM_SLOT is held
/// (is_busy only peeks).
#[derive(Clone, Default)]
pub struct MissionGate(Arc<Mutex<()>>);

impl MissionGate {
    fn acquire(&self) -> MutexGuard<'_, ()> {
        self.0.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// A transfer holds the gate right now. Peeks only: callers that yield to transfers never wait on it.
    pub fn is_busy(&self) -> bool {
        matches!(self.0.try_lock(), Err(std::sync::TryLockError::WouldBlock))
    }
}

static NEXT_TOKEN: AtomicU64 = AtomicU64::new(1);

/// One operation's hold on the link's mission receiver: the gate, then the registration; on drop the
/// unregister with its own token goes out before the gate is released, on every return path.
struct Session<'a> {
    cmd_tx: &'a mpsc::Sender<MavlinkCommand>,
    token: u64,
    rx: mpsc::Receiver<MissionFrame>,
    _gate: MutexGuard<'a, ()>,
}

impl<'a> Session<'a> {
    fn open(target: &'a MavTarget) -> Result<Self, String> {
        let gate = target.mission_gate.acquire();
        let token = NEXT_TOKEN.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = mpsc::channel();
        target.cmd_tx.send(MavlinkCommand::RegisterMissionReceiver { sysid: target.sysid, token, tx })
            .map_err(|_| "MAVLink handler stopped".to_string())?;
        // Let the handler loop pick up the registration before the first FC answer can arrive.
        std::thread::sleep(Duration::from_millis(10));
        Ok(Self { cmd_tx: &target.cmd_tx, token, rx, _gate: gate })
    }
}

impl Drop for Session<'_> {
    fn drop(&mut self) {
        let _ = self.cmd_tx.send(MavlinkCommand::UnregisterMissionReceiver { token: self.token });
    }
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

#[allow(deprecated)]
fn mission_type_of(msg: &MavMessage) -> Option<MavMissionType> {
    match msg {
        MavMessage::MISSION_COUNT(m) => Some(m.mission_type),
        MavMessage::MISSION_ITEM_INT(m) => Some(m.mission_type),
        MavMessage::MISSION_ITEM(m) => Some(m.mission_type),
        MavMessage::MISSION_REQUEST_INT(m) => Some(m.mission_type),
        MavMessage::MISSION_REQUEST(m) => Some(m.mission_type),
        MavMessage::MISSION_ACK(m) => Some(m.mission_type),
        _ => None,
    }
}

/// Next message of this transfer within `timeout`. ArduPilot and PX4 stamp a MAVLink 2 reply with the
/// transfer's `mission_type`; another type belongs to another transfer. Passed regardless: a MAVLink 1 frame
/// (no type field) and, for an upload or clear (`type0_refusal`), a non-accepted ACK typed MISSION (PX4).
fn recv_own(
    rx: &mpsc::Receiver<MissionFrame>,
    mission_type: MavMissionType,
    timeout: Duration,
    type0_refusal: bool,
) -> Result<MavMessage, mpsc::RecvTimeoutError> {
    let deadline = Instant::now() + timeout;
    loop {
        let (msg, version) = rx.recv_timeout(deadline.saturating_duration_since(Instant::now()))?;
        let rejection = type0_refusal && matches!(&msg, MavMessage::MISSION_ACK(a)
            if a.mavtype != MavMissionResult::MAV_MISSION_ACCEPTED
                && a.mission_type == MavMissionType::MAV_MISSION_TYPE_MISSION);
        match mission_type_of(&msg) {
            Some(t) if t != mission_type && version == MavlinkVersion::V2 && !rejection => {
                log::warn!("MAVLink mission: {t:?} frame ignored during a {mission_type:?} transfer: {msg:?}")
            }
            _ => return Ok(msg),
        }
    }
}

/// A refusal instead of the list or an item: ArduPilot answers a fence or rally request on a MAVLink 1 port
/// with MAV_MISSION_UNSUPPORTED ("Need mavlink2 for item transfer").
fn rejected_download(mission_type: MavMissionType, result: MavMissionResult) -> String {
    log::warn!("MAVLink {mission_type:?} download refused by the FC: {result:?}");
    format!("FC rejected download: {:?}", result)
}

fn wait_for_count(
    rx: &mpsc::Receiver<MissionFrame>,
    mission_type: MavMissionType,
    timeout: Duration,
) -> Result<u16, String> {
    let deadline = Instant::now() + timeout;
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err("Timeout waiting for MISSION_COUNT from FC".into());
        }
        match recv_own(rx, mission_type, remaining, false) {
            Ok(MavMessage::MISSION_COUNT(mc)) => return Ok(mc.count),
            Ok(MavMessage::MISSION_ACK(a)) if a.mavtype != MavMissionResult::MAV_MISSION_ACCEPTED => {
                return Err(rejected_download(mission_type, a.mavtype));
            }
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
    rx: &mpsc::Receiver<MissionFrame>,
    expected_seq: u16,
    mission_type: MavMissionType,
    timeout: Duration,
) -> Result<ArduWaypoint, String> {
    let deadline = Instant::now() + timeout;
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(format!("Timeout waiting for MISSION_ITEM_INT seq={}", expected_seq));
        }
        match recv_own(rx, mission_type, remaining, false) {
            Ok(MavMessage::MISSION_ITEM_INT(item)) if item.seq == expected_seq => {
                return Ok(item_to_wp(&item));
            }
            Ok(MavMessage::MISSION_ACK(a)) if a.mavtype != MavMissionResult::MAV_MISSION_ACCEPTED => {
                return Err(rejected_download(mission_type, a.mavtype));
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
        // into MAV_FRAME_MISSION before a MISSION upload (helpers/arduStoredForm.ts, framesForUpload); fence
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

/// The first item whose command the MAVLink dialect does not define (a newer firmware's command, a file
/// from another ground station): `u16_to_cmd` could only send it as a waypoint.
fn unknown_command(waypoints: &[ArduWaypoint]) -> Option<(usize, u16)> {
    waypoints.iter().enumerate().find(|(_, w)| MavCmd::from_u16(w.command).is_none()).map(|(i, w)| (i, w.command))
}

#[cfg(test)]
mod unknown_command_tests {
    use super::*;

    fn wp(command: u16) -> ArduWaypoint {
        ArduWaypoint {
            command, frame: 3, param1: 0.0, param2: 0.0, param3: 0.0, param4: 0.0,
            lat: 0, lon: 0, alt: 0.0, autocontinue: true,
        }
    }

    #[test]
    fn commands_of_the_dialect_pass() {
        // Mission, fence and rally items as Kite sends them, DO_SET_REVERSE (194) among them.
        let known = [16, 19, 22, 177, 178, 194, 600, 3000, 5001, 5003, 5100];
        assert_eq!(unknown_command(&known.map(wp)), None);
    }

    #[test]
    fn an_id_outside_the_dialect_is_named_with_its_position() {
        assert_eq!(unknown_command(&[wp(16), wp(594), wp(65000)]), Some((1, 594)));
    }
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
    use super::super::handler::MissionSlot;
    use std::collections::HashMap;
    use std::sync::atomic::AtomicBool;
    use std::thread;

    use ::mavlink::ardupilotmega::{MISSION_REQUEST_DATA, MISSION_REQUEST_INT_DATA as REQ_INT};
    use ::mavlink::{Message, MessageData};

    const SYSID: u8 = 1;
    const MISSION: MavMissionType = MavMissionType::MAV_MISSION_TYPE_MISSION;
    const FENCE: MavMissionType = MavMissionType::MAV_MISSION_TYPE_FENCE;
    const RALLY: MavMissionType = MavMissionType::MAV_MISSION_TYPE_RALLY;

    #[derive(Debug, Clone, PartialEq)]
    enum Ev {
        Register(u64),
        Unregister(u64),
        Sent(u32),
    }

    #[derive(Debug, Clone, Copy, PartialEq)]
    enum Fault {
        /// The handler fails the send of this message id.
        SendFails(u32),
        /// The FC never answers this message id.
        Ignore(u32),
        /// The handler drops the mission receiver instead of answering this message id.
        DropReceiver(u32),
    }

    #[derive(Clone)]
    struct Fc {
        store: HashMap<u32, Vec<MISSION_ITEM_INT_DATA>>,
        float_requests: bool,
        upload_result: MavMissionResult,
        clear_result: MavMissionResult,
        clear_unexpected: bool,
        request_past_end: bool,
        fault: Option<Fault>,
        delay: Duration,
        /// Before answering the first message with this id, wait (up to 2 s) for the flag, then 50 ms.
        hold: Option<(u32, Arc<AtomicBool>)>,
        /// Set when a mission receiver registers on this link.
        on_register: Option<Arc<AtomicBool>>,
        /// Forwarded ahead of the answer to the first message with this id (late frames of a transfer).
        inject: Option<(u32, Vec<MavMessage>)>,
        /// Every frame to Kite goes out as MAVLink 1, so its `mission_type` arrives as MISSION.
        v1: bool,
        /// Upload and clear ACKs carry this type instead of the transfer's.
        ack_type: Option<MavMissionType>,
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
                fault: None,
                delay: Duration::ZERO,
                hold: None,
                on_register: None,
                inject: None,
                v1: false,
                ack_type: None,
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
        /// Whether the hold's flag was set in time (`None` without a hold or before it came up).
        hold_seen: Option<bool>,
    }

    struct Fake {
        fc: Fc,
        slot: MissionSlot,
        upload: Option<(MavMissionType, u16, Vec<MISSION_ITEM_INT_DATA>)>,
        log: Arc<Mutex<Vec<Ev>>>,
        gcs: Vec<MavMessage>,
        replaced: usize,
        hold_seen: Option<bool>,
    }

    struct FakeLink {
        join: thread::JoinHandle<End>,
    }

    impl FakeLink {
        /// Drops the caller's sender, so the fake drains its queue and ends.
        fn finish(self, target: MavTarget) -> End {
            drop(target);
            self.join.join().expect("fake handler panicked")
        }
    }

    fn spawn(fc: Fc) -> (MavTarget, FakeLink) {
        let (tx, rx) = mpsc::channel();
        let log = Arc::new(Mutex::new(Vec::new()));
        let fake = Fake { fc, slot: MissionSlot::default(), upload: None, log, gcs: Vec::new(), replaced: 0, hold_seen: None };
        let target = MavTarget {
            cmd_tx: tx, sysid: SYSID, fc_variant: "ArduCopter".into(), mission_gate: MissionGate::default(), link: 1,
        };
        (target, FakeLink { join: thread::spawn(move || fake.run(rx)) })
    }

    impl Fake {
        fn note(&self, ev: Ev) {
            self.log.lock().unwrap().push(ev);
        }

        fn run(mut self, rx: mpsc::Receiver<MavlinkCommand>) -> End {
            while let Ok(cmd) = rx.recv() {
                match cmd {
                    MavlinkCommand::RegisterMissionReceiver { sysid, token, tx } => {
                        self.note(Ev::Register(token));
                        if let Some(f) = &self.fc.on_register {
                            f.store(true, Ordering::SeqCst);
                        }
                        if self.slot.is_active() {
                            self.replaced += 1;
                        }
                        self.slot.register(sysid, token, tx);
                    }
                    MavlinkCommand::UnregisterMissionReceiver { token } => {
                        self.note(Ev::Unregister(token));
                        self.slot.unregister(token);
                    }
                    MavlinkCommand::SendMessage { msg, reply } => {
                        let id = msg.message_id();
                        self.note(Ev::Sent(id));
                        self.gcs.push(msg.clone());
                        if self.fc.fault == Some(Fault::SendFails(id)) {
                            let _ = reply.send(Err("MAVLink send failed: fake".into()));
                            continue;
                        }
                        let _ = reply.send(Ok(()));
                        match self.fc.fault {
                            Some(Fault::Ignore(f)) if f == id => continue,
                            Some(Fault::DropReceiver(f)) if f == id => {
                                self.slot = MissionSlot::default();
                                continue;
                            }
                            _ => {}
                        }
                        if let Some((_, flag)) = self.fc.hold.take_if(|(h, _)| *h == id) {
                            let deadline = Instant::now() + Duration::from_secs(2);
                            while !flag.load(Ordering::SeqCst) && Instant::now() < deadline {
                                thread::sleep(Duration::from_millis(1));
                            }
                            self.hold_seen = Some(flag.load(Ordering::SeqCst));
                            thread::sleep(Duration::from_millis(50));
                        }
                        if !self.fc.delay.is_zero() {
                            thread::sleep(self.fc.delay);
                        }
                        if let Some((_, frames)) = self.fc.inject.take_if(|(i, _)| *i == id) {
                            for f in frames {
                                self.forward(f);
                            }
                        }
                        for answer in self.answer(&msg) {
                            self.forward(answer);
                        }
                    }
                    _ => {}
                }
            }
            End {
                slot_empty: !self.slot.is_active(),
                fc: self.fc,
                gcs: self.gcs,
                replaced: self.replaced,
                log: self.log.lock().unwrap().clone(),
                hold_seen: self.hold_seen,
            }
        }

        fn forward(&mut self, msg: MavMessage) {
            if self.fc.v1 {
                self.slot.forward(SYSID, &through_v1(&msg), MavlinkVersion::V1);
            } else {
                self.slot.forward(SYSID, &msg, MavlinkVersion::V2);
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
                    .map(|it| MavMessage::MISSION_ITEM_INT(MISSION_ITEM_INT_DATA {
                        seq: r.seq,
                        mission_type: r.mission_type,
                        ..it.clone()
                    }))
                    .into_iter().collect(),
                MavMessage::MISSION_COUNT(c) => {
                    self.upload = Some((c.mission_type, c.count, Vec::new()));
                    vec![self.request(0, c.mission_type)]
                }
                MavMessage::MISSION_ITEM_INT(it) => {
                    let Some((t, count, mut got)) = self.upload.take() else { return vec![] };
                    got.push(it.clone());
                    if it.seq + 1 < count {
                        self.upload = Some((t, count, got));
                        vec![self.request(it.seq + 1, t)]
                    } else if self.fc.request_past_end {
                        self.upload = Some((t, count, got));
                        vec![self.request(count, t)]
                    } else {
                        if self.fc.upload_result == MavMissionResult::MAV_MISSION_ACCEPTED {
                            self.fc.store.insert(t as u32, got);
                        }
                        vec![Self::ack(self.fc.upload_result, self.fc.ack_type.unwrap_or(t))]
                    }
                }
                MavMessage::MISSION_CLEAR_ALL(c) => {
                    if self.fc.clear_unexpected {
                        return vec![MavMessage::MISSION_COUNT(MISSION_COUNT_DATA {
                            mission_type: c.mission_type,
                            ..Default::default()
                        })];
                    }
                    if self.fc.clear_result == MavMissionResult::MAV_MISSION_ACCEPTED {
                        self.fc.store.remove(&(c.mission_type as u32));
                    }
                    vec![Self::ack(self.fc.clear_result, self.fc.ack_type.unwrap_or(c.mission_type))]
                }
                _ => vec![],
            }
        }
    }

    /// The message as a MAVLink 1 frame decodes: without the extension fields.
    fn through_v1(msg: &MavMessage) -> MavMessage {
        let mut buf = [0u8; 255];
        let n = msg.ser(MavlinkVersion::V1, &mut buf);
        MavMessage::parse(MavlinkVersion::V1, msg.message_id(), &buf[..n]).expect("MAVLink 1 round trip")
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
        let regs: Vec<u64> = end.log.iter().filter_map(|e| match e { Ev::Register(t) => Some(*t), _ => None }).collect();
        let unregs: Vec<u64> = end.log.iter().filter_map(|e| match e { Ev::Unregister(t) => Some(*t), _ => None }).collect();
        assert_eq!(regs, unregs, "every register is matched by its own unregister: {:?}", end.log);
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
        let wps = download(&tx, true, MISSION, |c, t| progress.push((c, t))).unwrap();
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
        let wps = download(&tx, false, MISSION, |c, t| progress.push((c, t))).unwrap();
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
        let wps = download(&tx, true, FENCE, |c, t| progress.push((c, t))).unwrap();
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
        upload(&tx, &wps, true, MISSION, false, |c, t| progress.push((c, t))).unwrap();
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
        upload(&tx, &wps, false, MISSION, true, |c, t| progress.push((c, t))).unwrap();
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
        clear(&tx, FENCE).unwrap();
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
        let err = upload(&tx, &[wp(16, 2, 2, 20.0)], true, MISSION, false, |_, _| {}).unwrap_err();
        let end = link.finish(tx);

        assert_eq!(err, "FC rejected upload: MAV_MISSION_NO_SPACE");
        assert_eq!(end.fc.items(MISSION).len(), 1, "FC keeps its mission");
        assert_clean(&end);
    }

    #[test]
    fn upload_with_an_unknown_command_sends_nothing() {
        let (tx, link) = spawn(Fc::default());
        let err = upload(&tx, &[wp(16, 1, 1, 10.0), wp(594, 0, 0, 0.0)], true, MISSION, false, |_, _| {}).unwrap_err();
        let end = link.finish(tx);

        assert!(err.contains("Item 2") && err.contains("594"), "{err}");
        assert!(end.log.is_empty(), "nothing may reach the handler: {:?}", end.log);
    }

    // ── Error paths: each one leaves the slot empty and unregisters its own token ──

    fn mission3(fault: Option<Fault>) -> Fc {
        Fc { fault, ..Fc::default() }.with(MISSION, vec![
            item(16, 0, 0, 0.0, 0.0), item(16, 1, 1, 10.0, 0.0), item(16, 2, 2, 20.0, 0.0),
        ])
    }

    fn fails_clean(fc: Fc, op: impl FnOnce(&MavTarget) -> Result<(), String>) -> String {
        let (t, link) = spawn(fc);
        let err = op(&t).expect_err("operation must fail");
        let end = link.finish(t);
        assert_clean(&end);
        err
    }

    fn dl(t: &MavTarget) -> Result<(), String> {
        download(t, true, MISSION, |_, _| {}).map(|_| ())
    }

    fn ul(t: &MavTarget) -> Result<(), String> {
        upload(t, &[wp(16, 1, 1, 10.0), wp(16, 2, 2, 20.0)], true, MISSION, false, |_, _| {})
    }

    fn cl(t: &MavTarget) -> Result<(), String> {
        clear(t, FENCE)
    }

    #[test]
    fn download_list_send_failure_unregisters() {
        let err = fails_clean(mission3(Some(Fault::SendFails(MISSION_REQUEST_LIST_DATA::ID))), dl);
        assert_eq!(err, "MAVLink send failed: fake");
    }

    #[test]
    fn download_item_send_failure_unregisters() {
        let err = fails_clean(mission3(Some(Fault::SendFails(REQ_INT::ID))), dl);
        assert_eq!(err, "MAVLink send failed: fake");
    }

    #[test]
    fn download_receiver_gone_before_count_unregisters() {
        let err = fails_clean(mission3(Some(Fault::DropReceiver(MISSION_REQUEST_LIST_DATA::ID))), dl);
        assert_eq!(err, "MAVLink handler stopped");
    }

    #[test]
    fn download_receiver_gone_before_item_unregisters() {
        let err = fails_clean(mission3(Some(Fault::DropReceiver(REQ_INT::ID))), dl);
        assert_eq!(err, "MAVLink handler stopped");
    }

    #[test]
    fn download_count_timeout_unregisters() {
        let err = fails_clean(mission3(Some(Fault::Ignore(MISSION_REQUEST_LIST_DATA::ID))), dl);
        assert_eq!(err, "Timeout waiting for MISSION_COUNT from FC");
    }

    #[test]
    fn download_item_timeout_unregisters() {
        let err = fails_clean(mission3(Some(Fault::Ignore(REQ_INT::ID))), dl);
        assert_eq!(err, "Timeout for MISSION_ITEM_INT seq=0");
    }

    #[test]
    fn upload_count_send_failure_unregisters() {
        let err = fails_clean(mission3(Some(Fault::SendFails(MISSION_COUNT_DATA::ID))), ul);
        assert_eq!(err, "MAVLink send failed: fake");
    }

    #[test]
    fn upload_item_send_failure_unregisters() {
        let err = fails_clean(mission3(Some(Fault::SendFails(MISSION_ITEM_INT_DATA::ID))), ul);
        assert_eq!(err, "MAVLink send failed: fake");
    }

    #[test]
    fn upload_receiver_gone_unregisters() {
        let err = fails_clean(mission3(Some(Fault::DropReceiver(MISSION_COUNT_DATA::ID))), ul);
        assert_eq!(err, "MAVLink handler stopped");
    }

    #[test]
    fn upload_silent_fc_unregisters() {
        let err = fails_clean(mission3(Some(Fault::Ignore(MISSION_COUNT_DATA::ID))), ul);
        assert_eq!(err, "FC stopped responding during upload");
    }

    #[test]
    fn upload_request_past_the_end_unregisters() {
        let err = fails_clean(Fc { request_past_end: true, ..Fc::default() }, ul);
        assert_eq!(err, "FC requested WP 3 but mission has only 2");
    }

    #[test]
    fn clear_send_failure_unregisters() {
        let err = fails_clean(Fc { fault: Some(Fault::SendFails(MISSION_CLEAR_ALL_DATA::ID)), ..Fc::default() }, cl);
        assert_eq!(err, "MAVLink send failed: fake");
    }

    #[test]
    fn clear_rejected_unregisters() {
        let err = fails_clean(Fc { clear_result: MavMissionResult::MAV_MISSION_DENIED, ..Fc::default() }, cl);
        assert_eq!(err, "FC rejected clear: MAV_MISSION_DENIED");
    }

    #[test]
    fn clear_unexpected_reply_unregisters() {
        let err = fails_clean(Fc { clear_unexpected: true, ..Fc::default() }, cl);
        assert_eq!(err, "Unexpected response during clear");
    }

    #[test]
    fn clear_receiver_gone_unregisters() {
        let err = fails_clean(Fc { fault: Some(Fault::DropReceiver(MISSION_CLEAR_ALL_DATA::ID)), ..Fc::default() }, cl);
        assert!(err.starts_with("Clear failed: "), "{err}");
    }

    #[test]
    fn clear_timeout_unregisters() {
        let err = fails_clean(Fc { fault: Some(Fault::Ignore(MISSION_CLEAR_ALL_DATA::ID)), ..Fc::default() }, cl);
        assert!(err.starts_with("Clear failed: "), "{err}");
    }

    /// Registrations on one link never overlap, and each is closed by its own token.
    fn assert_serialised(log: &[Ev]) {
        let mut open: Option<u64> = None;
        for e in log {
            match e {
                Ev::Register(t) => {
                    assert_eq!(open, None, "register {t} while another holds the slot: {log:?}");
                    open = Some(*t);
                }
                Ev::Unregister(t) => {
                    assert_eq!(open, Some(*t), "unregister {t} out of turn: {log:?}");
                    open = None;
                }
                Ev::Sent(_) => {}
            }
        }
    }

    /// Returns once another thread holds the gate (after 2 s regardless, so a broken gate fails, not hangs).
    fn wait_until_held(gate: &MissionGate) {
        let deadline = Instant::now() + Duration::from_secs(2);
        while gate.0.try_lock().is_ok() && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(1));
        }
    }

    fn fence2() -> Vec<MISSION_ITEM_INT_DATA> {
        vec![item(5003, 470000000, 80000000, 0.0, 0.0), item(5000, 470001000, 80001000, 0.0, 0.0)]
    }

    #[test]
    fn a_second_operation_on_one_link_waits_and_completes() {
        let b_called = Arc::new(AtomicBool::new(false));
        let fc = Fc {
            delay: Duration::from_millis(10),
            hold: Some((MISSION_REQUEST_LIST_DATA::ID, b_called.clone())),
            ..mission3(None)
        }.with(FENCE, fence2());
        let (t, link) = spawn(fc);
        let (a, b) = thread::scope(|s| {
            let a = s.spawn(|| download(&t, true, MISSION, |_, _| {}));
            let b = s.spawn(|| {
                wait_until_held(&t.mission_gate);
                b_called.store(true, Ordering::SeqCst);
                download(&t, false, FENCE, |_, _| {})
            });
            (a.join().unwrap(), b.join().unwrap())
        });
        let end = link.finish(t);

        assert_eq!(a.unwrap().iter().map(|w| w.lat).collect::<Vec<_>>(), vec![1, 2], "first transfer intact");
        assert_eq!(b.unwrap().iter().map(|w| w.command).collect::<Vec<_>>(), vec![5003, 5000], "second complete");
        assert_eq!(end.hold_seen, Some(true), "the second call started while the first ran");
        assert_serialised(&end.log);
        assert_clean(&end);
    }

    #[test]
    fn an_error_in_the_holder_frees_the_gate() {
        let b_called = Arc::new(AtomicBool::new(false));
        let fc = Fc {
            clear_result: MavMissionResult::MAV_MISSION_DENIED,
            hold: Some((MISSION_CLEAR_ALL_DATA::ID, b_called.clone())),
            ..mission3(None)
        };
        let (t, link) = spawn(fc);
        let (a, b) = thread::scope(|s| {
            let a = s.spawn(|| clear(&t, FENCE));
            let b = s.spawn(|| {
                wait_until_held(&t.mission_gate);
                b_called.store(true, Ordering::SeqCst);
                upload(&t, &[wp(16, 5, 5, 15.0)], true, MISSION, false, |_, _| {})
            });
            (a.join().unwrap(), b.join().unwrap())
        });
        let end = link.finish(t);

        assert_eq!(a.unwrap_err(), "FC rejected clear: MAV_MISSION_DENIED");
        b.expect("the waiting upload runs once the failed clear let go");
        assert_eq!(end.fc.items(MISSION).len(), 2);
        assert_eq!(end.hold_seen, Some(true));
        assert_serialised(&end.log);
        assert_clean(&end);
    }

    #[test]
    fn a_panic_in_the_holder_leaves_the_gate_usable() {
        let (t, link) = spawn(mission3(None));
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            download(&t, true, MISSION, |c, _| assert!(c < 1, "progress callback panics"))
        }));
        assert!(r.is_err());
        assert!(t.mission_gate.0.is_poisoned());
        let wps = download(&t, true, MISSION, |_, _| {}).expect("a poisoned gate still opens");
        assert_eq!(wps.len(), 2);
        let end = link.finish(t);
        assert_serialised(&end.log);
        assert_clean(&end);
    }

    #[test]
    fn two_links_run_in_parallel() {
        let reg1 = Arc::new(AtomicBool::new(false));
        let reg2 = Arc::new(AtomicBool::new(false));
        // Each FC answers its count only once the OTHER link has registered too.
        let fc1 = Fc {
            on_register: Some(reg1.clone()),
            hold: Some((MISSION_REQUEST_LIST_DATA::ID, reg2.clone())),
            ..mission3(None)
        };
        let fc2 = Fc {
            on_register: Some(reg2),
            hold: Some((MISSION_REQUEST_LIST_DATA::ID, reg1)),
            ..mission3(None)
        };
        let (t1, l1) = spawn(fc1);
        let (t2, l2) = spawn(fc2);
        let (a, b) = thread::scope(|s| {
            let a = s.spawn(|| download(&t1, true, MISSION, |_, _| {}));
            let b = s.spawn(|| download(&t2, true, MISSION, |_, _| {}));
            (a.join().unwrap(), b.join().unwrap())
        });
        let (e1, e2) = (l1.finish(t1), l2.finish(t2));

        assert_eq!(a.unwrap().len(), 2);
        assert_eq!(b.unwrap().len(), 2);
        assert_eq!((e1.hold_seen, e2.hold_seen), (Some(true), Some(true)), "both transfers were open at once");
        assert_clean(&e1);
        assert_clean(&e2);
    }

    fn late(id: u32, frames: Vec<MavMessage>) -> Option<(u32, Vec<MavMessage>)> {
        Some((id, frames))
    }

    fn upload2(fc: Fc) -> (Result<(), String>, End) {
        let (t, link) = spawn(fc);
        let r = upload(&t, &[wp(16, 1, 1, 10.0), wp(16, 2, 2, 20.0)], true, MISSION, false, |_, _| {});
        (r, link.finish(t))
    }

    #[test]
    fn upload_ignores_foreign_frames_ahead_of_the_first_request() {
        let (r, end) = upload2(Fc {
            inject: late(MISSION_COUNT_DATA::ID, vec![
                Fake::ack(MavMissionResult::MAV_MISSION_ACCEPTED, FENCE),
                Fake::ack(MavMissionResult::MAV_MISSION_DENIED, RALLY),
                MavMessage::MISSION_REQUEST_INT(REQ_INT { seq: 9, mission_type: FENCE, ..Default::default() }),
            ]),
            ..Fc::default()
        });
        r.expect("foreign frames do not end the upload");
        assert_eq!(end.fc.items(MISSION).len(), 3);
        assert_eq!(count_sent(&end.gcs, MISSION_ITEM_INT_DATA::ID), 3, "no item for the foreign request");
        assert_clean(&end);
    }

    #[test]
    fn upload_ignores_a_same_type_accepted_ahead_of_the_first_request() {
        let (r, end) = upload2(Fc {
            inject: late(MISSION_COUNT_DATA::ID, vec![Fake::ack(MavMissionResult::MAV_MISSION_ACCEPTED, MISSION)]),
            ..Fc::default()
        });
        r.expect("an early ACCEPTED does not end the upload");
        assert_eq!(end.fc.items(MISSION).len(), 3);
        assert_eq!(count_sent(&end.gcs, MISSION_ITEM_INT_DATA::ID), 3);
        assert_clean(&end);
    }

    #[test]
    fn upload_rejection_ahead_of_the_first_request_fails_at_once() {
        let (r, end) = upload2(Fc {
            inject: late(MISSION_COUNT_DATA::ID, vec![Fake::ack(MavMissionResult::MAV_MISSION_NO_SPACE, MISSION)]),
            ..Fc::default()
        });
        assert_eq!(r.unwrap_err(), "FC rejected upload: MAV_MISSION_NO_SPACE");
        assert_eq!(count_sent(&end.gcs, MISSION_ITEM_INT_DATA::ID), 0);
        assert_clean(&end);
    }

    #[test]
    fn download_ignores_a_foreign_count() {
        let fc = Fc {
            inject: late(MISSION_REQUEST_LIST_DATA::ID, vec![MavMessage::MISSION_COUNT(MISSION_COUNT_DATA {
                count: 7, mission_type: FENCE, ..Default::default()
            })]),
            ..mission3(None)
        };
        let (t, link) = spawn(fc);
        let wps = download(&t, true, MISSION, |_, _| {}).expect("download with the real count");
        let end = link.finish(t);

        assert_eq!(wps.len(), 2);
        assert_eq!(count_sent(&end.gcs, REQ_INT::ID), 3);
        assert_clean(&end);
    }

    #[test]
    fn download_skips_a_foreign_item_with_the_awaited_seq() {
        let fc = Fc {
            inject: late(REQ_INT::ID, vec![MavMessage::MISSION_ITEM_INT(MISSION_ITEM_INT_DATA {
                seq: 0, mission_type: FENCE, ..item(5003, 99, 99, 0.0, 0.0)
            })]),
            ..mission3(None)
        };
        let (t, link) = spawn(fc);
        let wps = download(&t, false, MISSION, |_, _| {}).unwrap();
        let end = link.finish(t);

        assert_eq!(wps.iter().map(|w| w.lat).collect::<Vec<_>>(), vec![0, 1, 2]);
        assert_clean(&end);
    }

    #[test]
    fn clear_ignores_a_foreign_ack() {
        let fc = Fc {
            inject: late(MISSION_CLEAR_ALL_DATA::ID, vec![Fake::ack(MavMissionResult::MAV_MISSION_DENIED, RALLY)]),
            ..Fc::default()
        }.with(FENCE, fence2());
        let (t, link) = spawn(fc);
        clear(&t, FENCE).expect("the foreign rejection is not the clear's answer");
        let end = link.finish(t);

        assert!(end.fc.items(FENCE).is_empty());
        assert_clean(&end);
    }

    #[test]
    fn clear_is_decided_by_the_matching_ack() {
        let err = fails_clean(Fc {
            clear_result: MavMissionResult::MAV_MISSION_DENIED,
            inject: late(MISSION_CLEAR_ALL_DATA::ID, vec![Fake::ack(MavMissionResult::MAV_MISSION_ACCEPTED, RALLY)]),
            ..Fc::default()
        }, cl);
        assert_eq!(err, "FC rejected clear: MAV_MISSION_DENIED");
    }

    #[test]
    fn fence_and_rally_round_trip_with_their_type() {
        for (t, cmd) in [(FENCE, 5003u16), (RALLY, 5100)] {
            let (target, link) = spawn(Fc::default().with(MISSION, vec![item(16, 7, 7, 10.0, 0.0)]));
            let wps = [wp(cmd, 470000000, 80000000, 0.0), wp(cmd, 470001000, 80001000, 0.0)];
            upload(&target, &wps, false, t, false, |_, _| {}).unwrap_or_else(|e| panic!("{t:?} upload: {e}"));
            let back = download(&target, false, t, |_, _| {}).unwrap_or_else(|e| panic!("{t:?} download: {e}"));
            let end = link.finish(target);

            assert_eq!(back.iter().map(|w| (w.command, w.lat)).collect::<Vec<_>>(),
                vec![(cmd, 470000000), (cmd, 470001000)], "{t:?}");
            assert!(end.fc.items(t).iter().all(|i| i.mission_type == t), "{t:?} items carry their type");
            assert_eq!(end.fc.items(MISSION).len(), 1, "{t:?} leaves the mission alone");
            assert_addressed(&end.gcs);
            assert_clean(&end);
        }
    }

    #[test]
    fn fence_and_rally_round_trip_against_a_mavlink1_fc() {
        assert_eq!(mission_type_of(&through_v1(&Fake::ack(MavMissionResult::MAV_MISSION_ACCEPTED, FENCE))),
            Some(MISSION), "a MAVLink 1 frame carries no mission_type");
        for (t, cmd) in [(FENCE, 5003u16), (RALLY, 5100)] {
            let (target, link) = spawn(Fc { v1: true, ..Fc::default() });
            let wps = [wp(cmd, 470000000, 80000000, 0.0), wp(cmd, 470001000, 80001000, 0.0)];
            upload(&target, &wps, false, t, false, |_, _| {}).unwrap_or_else(|e| panic!("{t:?} upload: {e}"));
            let back = download(&target, false, t, |_, _| {}).unwrap_or_else(|e| panic!("{t:?} download: {e}"));
            let end = link.finish(target);

            assert_eq!(back.iter().map(|w| (w.command, w.lat)).collect::<Vec<_>>(),
                vec![(cmd, 470000000), (cmd, 470001000)], "{t:?}");
            assert_eq!(end.fc.items(t).len(), 2, "{t:?} stored under its type");
            assert_clean(&end);
        }
    }

    #[test]
    fn fence_download_ignores_a_late_mavlink2_mission_count() {
        let fc = Fc {
            inject: late(MISSION_REQUEST_LIST_DATA::ID, vec![
                MavMessage::MISSION_COUNT(MISSION_COUNT_DATA { count: 7, mission_type: MISSION, ..Default::default() }),
                Fake::ack(MavMissionResult::MAV_MISSION_ACCEPTED, MISSION),
            ]),
            ..Fc::default()
        }.with(FENCE, fence2());
        let (t, link) = spawn(fc);
        let wps = download(&t, false, FENCE, |_, _| {}).expect("download with the fence's count");
        let end = link.finish(t);

        assert_eq!(wps.iter().map(|w| w.command).collect::<Vec<_>>(), vec![5003, 5000]);
        assert_eq!(count_sent(&end.gcs, REQ_INT::ID), 2);
        assert_clean(&end);
    }

    #[test]
    fn fence_download_ignores_a_mavlink2_refusal_typed_mission() {
        // ArduPilot stamps a refusal with the request's type: this one belongs to another transfer.
        let fc = Fc {
            inject: late(MISSION_REQUEST_LIST_DATA::ID, vec![Fake::ack(MavMissionResult::MAV_MISSION_DENIED, MISSION)]),
            ..Fc::default()
        }.with(FENCE, fence2());
        let (t, link) = spawn(fc);
        let wps = download(&t, false, FENCE, |_, _| {}).expect("the fence, not the stray refusal");
        let end = link.finish(t);

        assert_eq!(wps.len(), 2);
        assert_clean(&end);
    }

    #[test]
    fn fence_download_refused_on_a_mavlink1_port_reports_the_rejection() {
        let fc = Fc {
            v1: true,
            inject: late(MISSION_REQUEST_LIST_DATA::ID, vec![Fake::ack(MavMissionResult::MAV_MISSION_UNSUPPORTED, FENCE)]),
            ..Fc::default()
        }.with(FENCE, fence2());
        let (t, link) = spawn(fc);
        let err = download(&t, false, FENCE, |_, _| {}).unwrap_err();
        let end = link.finish(t);

        assert_eq!(err, "FC rejected download: MAV_MISSION_UNSUPPORTED");
        assert_clean(&end);
    }

    #[test]
    fn fence_upload_ignores_a_late_mavlink2_mission_accepted_after_the_last_request() {
        // One item: the last request comes first, so only the type check stands between the late ACK
        // and a false success over the FC's real refusal.
        let fc = Fc {
            upload_result: MavMissionResult::MAV_MISSION_NO_SPACE,
            inject: late(MISSION_ITEM_INT_DATA::ID, vec![Fake::ack(MavMissionResult::MAV_MISSION_ACCEPTED, MISSION)]),
            ..Fc::default()
        };
        let (t, link) = spawn(fc);
        let err = upload(&t, &[wp(5003, 1, 1, 0.0)], false, FENCE, false, |_, _| {}).unwrap_err();
        let end = link.finish(t);

        assert_eq!(err, "FC rejected upload: MAV_MISSION_NO_SPACE");
        assert_clean(&end);
    }

    #[test]
    fn fence_upload_rejection_typed_mission_reports_the_rejection() {
        let err = fails_clean(Fc {
            upload_result: MavMissionResult::MAV_MISSION_DENIED,
            ack_type: Some(MISSION),
            ..Fc::default()
        }, |t| upload(t, &[wp(5003, 1, 1, 0.0), wp(5003, 2, 2, 0.0)], false, FENCE, false, |_, _| {}));
        assert_eq!(err, "FC rejected upload: MAV_MISSION_DENIED");
    }

    #[test]
    fn rally_clear_rejection_typed_mission_reports_the_rejection() {
        let err = fails_clean(Fc {
            clear_result: MavMissionResult::MAV_MISSION_DENIED,
            ack_type: Some(MISSION),
            ..Fc::default()
        }, |t| clear(t, RALLY));
        assert_eq!(err, "FC rejected clear: MAV_MISSION_DENIED");
    }
}
