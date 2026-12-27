// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// ArduPilot / PX4 rally points (MAVLink `MAV_MISSION_TYPE_RALLY`). Companion to the geofence
// (commands/fence.rs) — the same mission microprotocol, a different mission_type. Rally points are RTL
// divert/return locations: on RTL the vehicle returns to the nearest rally point (within RALLY_LIMIT_KM)
// instead of home. Geometry is just points (lat/lon/alt); enforcement is the global RALLY_* params
// (ArduPilot only; PX4 has "safe points" via the same items but no RALLY_* params). See docs/active/GEOFENCE.md.

use serde::{Deserialize, Serialize};
use tauri::State;

use ::mavlink::ardupilotmega::MavMissionType;

use crate::mavlink_proto::{self, control, params_rt, mission::ArduWaypoint};
use crate::state::AppState;

// MAV_CMD for a rally point.
const CMD_RALLY_POINT: u16 = 5100;
// MAV_FRAME_GLOBAL_RELATIVE_ALT — rally altitude is relative to home (ArduPilot convention).
const FRAME_GLOBAL_REL_ALT: u8 = 3;

/// Curated rally params (read best-effort; only those the FC reports are returned). ArduPilot only.
const RALLY_PARAM_NAMES: &[&str] = &["RALLY_LIMIT_KM", "RALLY_INCL_HOME"];

/// One rally point: lat/lon in degrees × 1e7, altitude in cm (relative to home).
#[derive(Serialize, Deserialize, Clone)]
pub struct RallyPoint {
    pub lat: i32,
    pub lon: i32,
    pub alt_cm: i32,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct RallyParam {
    pub name: String,
    pub value: f32,
}

/// Full rally snapshot for the frontend.
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct RallyConfig {
    pub points: Vec<RallyPoint>,
    pub params: Vec<RallyParam>,
    /// True when a MAVLink (ArduPilot/PX4) FC is connected — drives the UI's visibility.
    pub has_rally: bool,
}

/// Read the rally points + core params from the FC. Returns `has_rally=false` (empty) when not on a
/// MAVLink link, so the frontend can always call it on connect.
#[tauri::command(async)]
pub fn rally_read_all(vehicle_id: Option<String>, state: State<'_, AppState>) -> Result<RallyConfig, String> {
    let Some(t) = state.mav_target_opt(vehicle_id.as_deref())? else {
        return Ok(RallyConfig::default());
    };
    let items = mavlink_proto::mission::download(&t, false, MavMissionType::MAV_MISSION_TYPE_RALLY, |_, _| {})?;
    let points = decode_rally(&items);
    // PX4 has no RALLY_* params (its safe points are the items alone) — asking would only make its
    // console log `Unknown param name` and cost a timeout per name.
    let names: &[&str] = if t.is_px4() { &[] } else { RALLY_PARAM_NAMES };
    let pmap = params_rt::read_params(&t.cmd_tx, t.sysid, names);
    let params = names.iter()
        .filter_map(|n| pmap.get(*n).map(|v| RallyParam { name: (*n).to_string(), value: *v }))
        .collect();
    eprintln!("[RALLY] read {} point(s), {} params", points.len(), pmap.len());
    Ok(RallyConfig { points, params, has_rally: true })
}

/// "Save to FC": the rally points (cleared when empty), then the params. Returns the params NOT written
/// (`NAME: reason`) as a warning: the points are already on the vehicle by then, so a slow or unknown
/// param (PX4 `set_param` reads the type first) must not fail the save.
#[tauri::command(async)]
pub fn rally_write_all(vehicle_id: Option<String>, config: RallyConfig, state: State<'_, AppState>) -> Result<Vec<String>, String> {
    let Some(t) = state.mav_target_opt(vehicle_id.as_deref())? else {
        return Err("FC is not running MAVLink".into());
    };
    let items = encode_rally(&config);
    if items.is_empty() {
        mavlink_proto::mission::clear(&t, MavMissionType::MAV_MISSION_TYPE_RALLY)?;
    } else {
        mavlink_proto::mission::upload(&t, &items, false, MavMissionType::MAV_MISSION_TYPE_RALLY, false, |_, _| {})?;
    }
    let mut warnings = Vec::new();
    for p in &config.params {
        if let Err(e) = control::set_param(&t.cmd_tx, t.sysid, &p.name, p.value, t.is_px4()) {
            log::warn!("[RALLY] parameter {} not written: {}", p.name, e);
            warnings.push(format!("{}: {}", p.name, e));
        }
    }
    eprintln!("[RALLY] saved {} point(s) + {} params to FC ({} not written)", config.points.len(), config.params.len(), warnings.len());
    Ok(warnings)
}

/// Each rally MISSION item is one point (`MAV_CMD_NAV_RALLY_POINT`, x/y = lat/lon, z = alt m).
fn decode_rally(items: &[ArduWaypoint]) -> Vec<RallyPoint> {
    items.iter()
        .filter(|it| it.command == CMD_RALLY_POINT)
        .map(|it| RallyPoint { lat: it.lat, lon: it.lon, alt_cm: (it.alt * 100.0).round() as i32 })
        .collect()
}

/// Flatten the rally points back into MISSION items.
fn encode_rally(config: &RallyConfig) -> Vec<ArduWaypoint> {
    config.points.iter().map(|p| ArduWaypoint {
        command: CMD_RALLY_POINT, frame: FRAME_GLOBAL_REL_ALT,
        param1: 0.0, param2: 0.0, param3: 0.0, param4: 0.0,
        lat: p.lat, lon: p.lon, alt: p.alt_cm as f32 / 100.0, autocontinue: true,
    }).collect()
}
