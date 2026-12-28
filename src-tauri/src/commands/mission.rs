// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// Mission Commands — Tauri command handlers for mission planning operations

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use tauri::{Emitter, Manager, State};

use crate::mavlink_proto::{self, ArduWaypoint};
use crate::mission::store::{MissionStore, mission_from_xml, mission_to_xml};
use crate::mission::types::{HomePt, Mission, MissionInfo, Waypoint, WpAction, ALT_MODE_AGL, ALT_MODE_AMSL, ALT_MODE_REL, P3_ALT_TYPE, WP_FLAG_NORMAL, WP_FLAG_LAST, WP_FLAG_FBH};
use crate::mission::codec;
use crate::terrain::TerrainProvider;

/// Apply the GCS altitude mode to a waypoint. When `alt_mode` is provided it is
/// authoritative and the p3 alt-type bit is kept consistent for REL/AMSL (AGL
/// leaves p3 untouched — it is resolved to AMSL on export). When absent (older
/// callers), the mode is derived from the existing p3 bit so behaviour is
/// unchanged.
fn apply_alt_mode(wp: &mut Waypoint, alt_mode: Option<u8>) {
    match alt_mode {
        Some(ALT_MODE_AMSL) => { wp.alt_mode = ALT_MODE_AMSL; wp.p3 |= P3_ALT_TYPE as i16; }
        Some(ALT_MODE_REL)  => { wp.alt_mode = ALT_MODE_REL;  wp.p3 &= !(P3_ALT_TYPE as i16); }
        Some(m)             => { wp.alt_mode = m; } // AGL — p3 resolved at export
        None                => { wp.alt_mode = wp.alt_mode_from_p3(); }
    }
}
use crate::msp::types::{MSP_WP, MSP_WP_GETINFO, MSP_WP_MISSION_LOAD, MSP_WP_MISSION_SAVE, MSP_SET_WP};
use crate::state::{with_msp, with_msp_blocking, AppState};

/// Waypoint-transfer progress, emitted as `mission-download-progress` / `mission-upload-progress`
/// during an FC download/upload (both MSP and MAVLink) so the Mission Manager shows an "x of n"
/// counter for each direction.
#[derive(Clone, serde::Serialize)]
struct MissionTransferProgress {
    current: u16,
    total: u16,
}

const MISSION_DOWNLOAD_PROGRESS: &str = "mission-download-progress";
const MISSION_UPLOAD_PROGRESS: &str = "mission-upload-progress";

/// Get the current mission snapshot
#[tauri::command]
pub fn mission_get(store: State<'_, MissionStore>) -> Mission {
    store.snapshot()
}

/// Clear the current mission
#[tauri::command]
pub fn mission_clear(store: State<'_, MissionStore>) {
    store.clear();
}

/// Replace the entire active-mission waypoint list in one call. Preserves every field (including
/// `alt_mode`) and does not renumber: the caller passes a numbered, flagged list.
#[tauri::command]
pub fn mission_set(waypoints: Vec<Waypoint>, store: State<'_, MissionStore>) -> Mission {
    store.set_waypoints(waypoints);
    store.snapshot()
}

/// Add a waypoint to the mission
#[tauri::command]
#[allow(clippy::too_many_arguments)] // Tauri command — args map to frontend invoke() params
pub fn mission_add_wp(
    action: u8,
    lat: i32,
    lon: i32,
    altitude: i32,
    p1: i16,
    p2: i16,
    p3: i16,
    alt_mode: Option<u8>,
    store: State<'_, MissionStore>,
) -> Mission {
    let wp_action = WpAction::from_u8(action).unwrap_or(WpAction::Waypoint);
    let mut wp = Waypoint::new(0, wp_action, lat, lon, altitude);
    wp.p1 = p1;
    wp.p2 = p2;
    wp.p3 = p3;
    apply_alt_mode(&mut wp, alt_mode);
    store.push(wp);
    store.snapshot()
}

/// Insert a waypoint at a specific index
#[tauri::command]
#[allow(clippy::too_many_arguments)] // Tauri command — args map to frontend invoke() params
pub fn mission_insert_wp(
    index: usize,
    action: u8,
    lat: i32,
    lon: i32,
    altitude: i32,
    p1: i16,
    p2: i16,
    p3: i16,
    alt_mode: Option<u8>,
    store: State<'_, MissionStore>,
) -> Mission {
    let wp_action = WpAction::from_u8(action).unwrap_or(WpAction::Waypoint);
    let mut wp = Waypoint::new(0, wp_action, lat, lon, altitude);
    wp.p1 = p1;
    wp.p2 = p2;
    wp.p3 = p3;
    apply_alt_mode(&mut wp, alt_mode);
    store.insert(index, wp);
    store.snapshot()
}

/// Remove a waypoint by index
#[tauri::command]
pub fn mission_remove_wp(index: usize, store: State<'_, MissionStore>) -> Mission {
    store.remove(index);
    store.snapshot()
}

/// Update a waypoint at index
#[tauri::command]
#[allow(clippy::too_many_arguments)] // Tauri command — args map to frontend invoke() params
pub fn mission_update_wp(
    index: usize,
    action: u8,
    lat: i32,
    lon: i32,
    altitude: i32,
    p1: i16,
    p2: i16,
    p3: i16,
    flag: u8,
    alt_mode: Option<u8>,
    store: State<'_, MissionStore>,
) -> Mission {
    let wp_action = WpAction::from_u8(action).unwrap_or(WpAction::Waypoint);
    let mut wp = Waypoint {
        number: 0, // will be renumbered
        action: wp_action,
        lat,
        lon,
        altitude,
        p1,
        p2,
        p3,
        flag,
        alt_mode: ALT_MODE_REL,
    };
    apply_alt_mode(&mut wp, alt_mode);
    store.update(index, wp);
    store.snapshot()
}

/// Reorder a waypoint from one index to another
#[tauri::command]
pub fn mission_reorder_wp(from: usize, to: usize, store: State<'_, MissionStore>) -> Mission {
    store.reorder(from, to);
    store.snapshot()
}

/// Download mission from FC via MSP
/// Runs on a blocking worker (`with_msp_blocking`) — each MSP_WP request blocks on the scheduler, so a
/// large mission over a slow telemetry link would otherwise freeze the UI / park an async worker.
#[tauri::command]
pub async fn mission_download(from_eeprom: bool, app: tauri::AppHandle) -> Result<Mission, String> {
    // Direct MSP or the MSP-over-MAVLink tunnel (INAV 10.0+); a plain MAVLink link uses ardu_mission_*.
    with_msp_blocking(&app, move |app, handle| {
        let store = app.state::<MissionStore>();
        // Optional: load from EEPROM first
        if from_eeprom {
            handle.msp_request(MSP_WP_MISSION_LOAD, &[0])?;
        }

        // Get mission info
        let info_payload = handle.msp_request(MSP_WP_GETINFO, &[])?;
        let info = codec::decode_wp_getinfo(&info_payload)?;

        log::info!(
            "MSP mission download start: max={}, valid={}, count={}",
            info.max_waypoints, info.is_valid, info.wp_count
        );

        // Download each waypoint
        let mut mission = Mission::new();
        mission.info = info.clone();

        let total = info.wp_count as u16;
        let _ = app.emit(MISSION_DOWNLOAD_PROGRESS, MissionTransferProgress { current: 0, total });
        for i in 1..=info.wp_count {
            let wp_payload = handle.msp_request(MSP_WP, &[i])?;
            let wp = codec::decode_wp(&wp_payload)?;
            log::debug!("MSP download WP {i}/{total}: {wp:?}");
            mission.waypoints.push(wp);
            let _ = app.emit(MISSION_DOWNLOAD_PROGRESS, MissionTransferProgress { current: i as u16, total });
        }
        mission.dirty = false;
        log::info!("MSP mission download complete: {} waypoints", mission.waypoints.len());

        store.set(mission.clone());
        Ok(mission)
    })
    .await
}

/// Query the FC's mission info (MSP_WP_GETINFO) without downloading the waypoints.
/// Used on connect to decide whether to offer downloading the FC's mission.
/// `(async)` — the MSP_WP_GETINFO request blocks on the scheduler; keep it off the main thread.
#[tauri::command(async)]
pub fn mission_fc_info(state: State<'_, AppState>) -> Result<MissionInfo, String> {
    with_msp(&state, |handle| {
        let info_payload = handle.msp_request(MSP_WP_GETINFO, &[])?;
        codec::decode_wp_getinfo(&info_payload)
    })
}

/// Upload mission to FC via MSP (AGL waypoints resolved to AMSL first)
#[tauri::command]
pub async fn mission_upload(
    save_eeprom: bool,
    app: tauri::AppHandle,
    store: State<'_, MissionStore>,
    terrain: State<'_, TerrainProvider>,
) -> Result<Mission, String> {
    let mission = store.snapshot();
    if mission.waypoints.is_empty() {
        return Err("No waypoints to upload".into());
    }

    // Resolve AGL → AMSL before touching the serial handle (async terrain lookup).
    let resolved = resolve_agl(&mission, &terrain).await?;

    with_msp_blocking(&app, move |app, handle| {
        let store = app.state::<MissionStore>();
        let total = resolved.waypoints.len();
        log::info!("MSP mission upload start: {total} waypoints, save_eeprom={save_eeprom}");

        // Upload each waypoint, emitting live "x of n" progress (mirrors the download counter).
        let _ = app.emit(MISSION_UPLOAD_PROGRESS, MissionTransferProgress { current: 0, total: total as u16 });
        for (i, wp) in resolved.waypoints.iter().enumerate() {
            log::debug!("MSP upload WP {}/{}: {wp:?}", i + 1, total);
            let payload = codec::encode_wp(wp);
            handle.msp_request(MSP_SET_WP, &payload)?;
            let _ = app.emit(MISSION_UPLOAD_PROGRESS, MissionTransferProgress { current: (i + 1) as u16, total: total as u16 });
        }

        // Optional: save to EEPROM (mission ID byte reserved → 0).
        if save_eeprom {
            handle.msp_request(MSP_WP_MISSION_SAVE, &[0])?;
        }

        // Verify by reading back mission info
        let info_payload = handle.msp_request(MSP_WP_GETINFO, &[])?;
        let info = codec::decode_wp_getinfo(&info_payload)?;
        log::info!(
            "MSP mission upload complete: FC reports valid={} wpCount={}{}",
            info.is_valid, info.wp_count, if save_eeprom { " (EEPROM saved)" } else { "" }
        );
        store.set_info(info);
        store.mark_clean();

        Ok(store.snapshot())
    })
    .await
}

/// One INAV multi-mission list, numbered through. INAV ends a mission on 0xA5 only: a stray one inside is
/// cleared, fly-by-home (0x48) stays inside. On the last WP that byte is taken, so fly-by-home goes as
/// lat/lon 0, INAV's other home marker. Resolve AGL before this: (0,0) has no terrain.
fn assemble_multi_mission(missions: &[Vec<Waypoint>]) -> Vec<Waypoint> {
    let mut out: Vec<Waypoint> = Vec::new();
    for seg in missions {
        if seg.is_empty() {
            continue;
        }
        let last = seg.len() - 1;
        for (i, wp) in seg.iter().enumerate() {
            let mut w = wp.clone();
            if i == last {
                if w.flag == WP_FLAG_FBH {
                    w.lat = 0;
                    w.lon = 0;
                }
                w.flag = WP_FLAG_LAST;
            } else if w.flag == WP_FLAG_LAST {
                w.flag = WP_FLAG_NORMAL;
            }
            out.push(w);
        }
    }
    for (i, w) in out.iter_mut().enumerate() {
        w.number = (i + 1) as u8;
    }
    out
}

/// Prefix of a `mission_upload_multi` refusal before anything went to the FC; the frontend strips it.
const NOT_SENT_ERROR: &str = "not-sent:";

/// Upload all slots as one INAV multi-mission (`assemble_multi_mission`); the FC's active mission
/// index is not written. `(async)` off the main thread — the AGL resolve awaits terrain, then the MSP
/// exchange blocks.
#[tauri::command]
pub async fn mission_upload_multi(
    missions: Vec<Vec<Waypoint>>,
    save_eeprom: bool,
    app: tauri::AppHandle,
    terrain: State<'_, TerrainProvider>,
) -> Result<Mission, String> {
    // AGL → AMSL per mission, before the serial handle is taken (async terrain lookup) and before the
    // assembly moves a final fly-by-home to lat/lon 0.
    let mut amsl: Vec<Vec<Waypoint>> = Vec::with_capacity(missions.len());
    for (k, seg) in missions.iter().enumerate() {
        let m = Mission { waypoints: seg.clone(), info: MissionInfo::default(), dirty: false, home: None };
        let resolved = resolve_agl(&m, &terrain).await;
        // The waypoint number in the error counts within its mission.
        amsl.push(resolved.map_err(|e| {
            let e = if missions.len() > 1 { format!("Mission {}: {e}", k + 1) } else { e };
            format!("{NOT_SENT_ERROR}{e}")
        })?.waypoints);
    }
    let combined = assemble_multi_mission(&amsl);
    if combined.is_empty() {
        return Err(format!("{NOT_SENT_ERROR}No waypoints to upload"));
    }
    let mission_count = missions.iter().filter(|m| !m.is_empty()).count();
    let resolved = Mission { waypoints: combined, info: MissionInfo::default(), dirty: false, home: None };

    // `with_msp` refuses (not connected, no MSP) before it runs the closure, i.e. before the first send.
    let entered = Arc::new(AtomicBool::new(false));
    let entered_in = entered.clone();
    with_msp_blocking(&app, move |app, handle| {
        entered_in.store(true, Ordering::Relaxed);
        let store = app.state::<MissionStore>();
        let total = resolved.waypoints.len();
        log::info!(
            "MSP multi-mission upload start: {} mission(s), {total} waypoints, save_eeprom={save_eeprom}",
            mission_count
        );
        let _ = app.emit(MISSION_UPLOAD_PROGRESS, MissionTransferProgress { current: 0, total: total as u16 });
        for (i, wp) in resolved.waypoints.iter().enumerate() {
            log::debug!("MSP upload WP {}/{}: {wp:?}", i + 1, total);
            handle.msp_request(MSP_SET_WP, &codec::encode_wp(wp))?;
            let _ = app.emit(MISSION_UPLOAD_PROGRESS, MissionTransferProgress { current: (i + 1) as u16, total: total as u16 });
        }

        // Optional: save to EEPROM (mission ID byte reserved → 0).
        if save_eeprom {
            handle.msp_request(MSP_WP_MISSION_SAVE, &[0])?;
        }

        let info_payload = handle.msp_request(MSP_WP_GETINFO, &[])?;
        let info = codec::decode_wp_getinfo(&info_payload)?;
        log::info!(
            "MSP multi-mission upload complete: FC reports valid={} wpCount={}{}",
            info.is_valid, info.wp_count, if save_eeprom { " (EEPROM saved)" } else { "" }
        );
        store.set_info(info);
        store.mark_clean();

        Ok(store.snapshot())
    })
    .await
    .map_err(|e| if entered.load(Ordering::Relaxed) { e } else { format!("{NOT_SENT_ERROR}{e}") })
}

/// Read the FC's active multi-mission index (`nav_wp_multi_mission_index`). Defaults to 1 when the
/// setting is absent (single-mission / older firmware); a failed read (timeout, link gone) is an error —
/// never a silent 1 while the FC flies another mission. `(async)` — the setting read blocks on the
/// scheduler.
#[tauri::command(async)]
pub fn mission_get_active_index(state: State<'_, AppState>) -> Result<u8, String> {
    with_msp(&state, |handle| {
        Ok(crate::commands::fc_settings::try_read_uint_setting(handle, "nav_wp_multi_mission_index")?.unwrap_or(1) as u8)
    })
}

/// Resolve AGL for the FC and the `.mission` file, which only know REL / AMSL: `AMSL = terrain + AGL`; a
/// fly-by-home goes as REL (`agl_over_home`). Fails where terrain data is missing — sent unresolved, the
/// AGL number would be flown as a height above home.
async fn resolve_agl(mission: &Mission, terrain: &TerrainProvider) -> Result<Mission, String> {
    let mut out = mission.clone();
    // The number the planner shows: Jump, RTH and Set Heading are not counted.
    let mut shown = 0;
    for wp in out.waypoints.iter_mut() {
        if !matches!(wp.action, WpAction::Jump | WpAction::Rth | WpAction::SetHead) {
            shown += 1;
        }
        if wp.alt_mode == ALT_MODE_AGL && wp.action.has_location() {
            if agl_over_home(wp) {
                continue;
            }
            let ground = terrain.elevation(wp.lat_deg(), wp.lon_deg()).await;
            if !agl_to_amsl(wp, ground) {
                return Err(format!(
                    "No terrain data for waypoint {shown} (no internet connection, or none for this \
                     location): its AGL altitude cannot be converted. Nothing was sent or written."
                ));
            }
        }
    }
    Ok(out)
}

/// `false` without a ground elevation; the waypoint is then left as it is.
fn agl_to_amsl(wp: &mut Waypoint, ground_m: Option<f32>) -> bool {
    let Some(ground) = ground_m else { return false };
    let amsl_m = ground as f64 + wp.altitude as f64 / 100.0;
    wp.altitude = (amsl_m * 100.0).round() as i32;
    wp.p3 |= P3_ALT_TYPE as i16;
    wp.alt_mode = ALT_MODE_AMSL;
    true
}

/// A fly-by-home waypoint (flag 0x48, or lat / lon 0) is flown over home whatever it stores, at its
/// altitude against the take-off altitude: above ground there is above home. Sent as REL, no terrain read.
fn agl_over_home(wp: &mut Waypoint) -> bool {
    if wp.flag != WP_FLAG_FBH && (wp.lat != 0 || wp.lon != 0) {
        return false;
    }
    wp.p3 &= !(P3_ALT_TYPE as i16);
    wp.alt_mode = ALT_MODE_REL;
    true
}

/// Error marker of `mission_resolve_agl`, followed by the waypoint number as the planner shows it.
const NO_TERRAIN_ERROR: &str = "no-terrain:";

/// The waypoints as they go to the FC — AGL resolved to AMSL — for the library's content hash. Fails
/// where terrain data is missing: a hash over a half-resolved mission would name another mission.
#[tauri::command]
pub async fn mission_resolve_agl(
    waypoints: Vec<Waypoint>,
    terrain: State<'_, TerrainProvider>,
) -> Result<Vec<Waypoint>, String> {
    let mut out = waypoints;
    let mut shown = 0;
    for wp in out.iter_mut() {
        if !matches!(wp.action, WpAction::Jump | WpAction::Rth | WpAction::SetHead) {
            shown += 1;
        }
        if wp.alt_mode != ALT_MODE_AGL || !wp.action.has_location() {
            continue;
        }
        if agl_over_home(wp) {
            continue;
        }
        let ground = terrain.elevation(wp.lat_deg(), wp.lon_deg()).await;
        if !agl_to_amsl(wp, ground) {
            return Err(format!("{NO_TERRAIN_ERROR}{shown}"));
        }
    }
    Ok(out)
}

/// Export mission as MW XML string (AGL waypoints resolved to AMSL).
/// `home` is the planning-time launch point [lat, lon], written as <mwp> meta.
#[tauri::command]
pub async fn mission_export_xml(
    home: Option<(f64, f64)>,
    store: State<'_, MissionStore>,
    terrain: State<'_, TerrainProvider>,
) -> Result<String, String> {
    let mission = store.snapshot();
    let mut resolved = resolve_agl(&mission, &terrain).await?;
    if let Some((lat, lon)) = home {
        resolved.home = Some(HomePt { lat, lon });
    }
    Ok(mission_to_xml(&resolved))
}

/// Export a *library* mission (given its canonical waypoints JSON) to a `.mission` file, without
/// touching the loaded map mission. AGL waypoints are resolved to AMSL, like `mission_save_file`.
#[tauri::command]
pub async fn mission_save_file_from_json(
    path: String,
    waypoints_json: String,
    terrain: State<'_, TerrainProvider>,
) -> Result<(), String> {
    let waypoints: Vec<Waypoint> = serde_json::from_str(&waypoints_json)
        .map_err(|e| format!("Invalid mission JSON: {e}"))?;
    let mission = Mission { waypoints, info: MissionInfo::default(), dirty: false, home: None };
    let resolved = resolve_agl(&mission, &terrain).await?;
    let xml = mission_to_xml(&resolved);
    crate::user_file::with_write_path(&path, |p| std::fs::write(p, &xml).map_err(|e| format!("Failed to save: {e}")))
}

/// Import mission from MW XML string
#[tauri::command]
pub fn mission_import_xml(xml: String, store: State<'_, MissionStore>) -> Result<Mission, String> {
    let mission = mission_from_xml(&xml)?;
    store.set(mission.clone());
    Ok(mission)
}

/// Save mission to a .mission file (AGL waypoints resolved to AMSL).
/// `home` is the planning-time launch point [lat, lon], written as <mwp> meta.
#[tauri::command]
pub async fn mission_save_file(
    path: String,
    home: Option<(f64, f64)>,
    store: State<'_, MissionStore>,
    terrain: State<'_, TerrainProvider>,
) -> Result<(), String> {
    let mission = store.snapshot();
    let mut resolved = resolve_agl(&mission, &terrain).await?;
    if let Some((lat, lon)) = home {
        resolved.home = Some(HomePt { lat, lon });
    }
    let xml = mission_to_xml(&resolved);
    crate::user_file::with_write_path(&path, |p| {
        std::fs::write(p, &xml).map_err(|e| format!("Failed to save: {e}"))
    })?;
    store.mark_clean();
    Ok(())
}

/// Load mission from a .mission file
#[tauri::command]
pub fn mission_load_file(path: String, store: State<'_, MissionStore>) -> Result<Mission, String> {
    let xml = crate::user_file::with_read_path(&path, |p| {
        std::fs::read_to_string(p).map_err(|e| format!("Failed to read: {e}"))
    })?;
    let mission = mission_from_xml(&xml)?;
    store.set(mission.clone());
    Ok(mission)
}

/// Download ArduPilot mission from FC via MAVLink mission microprotocol.
/// Returns the mission as a flat Vec<ArduWaypoint> for the frontend store.
///
/// `(async)` runs this on a worker thread: the mission microprotocol blocks while waiting for each
/// MISSION_ITEM (up to seconds each over a slow SiK link). A plain sync command would run on the
/// main thread and freeze the whole UI for the duration of the download.
#[tauri::command(async)]
pub fn ardu_mission_download(vehicle_id: Option<String>, app: tauri::AppHandle, state: State<'_, AppState>) -> Result<Vec<ArduWaypoint>, String> {
    // Resolve the target (frontend "L1:S1" key, None = active vehicle) while holding the registry
    // mutex briefly. The actual protocol exchange runs after the lock is released.
    // PX4 has no home mission-slot (item 0 is a real waypoint); ArduPilot reserves slot 0 for home.
    let t = state.mav_target(vehicle_id.as_deref())?;
    let (cmd_tx, fc_sysid, reserve_home) = (t.cmd_tx, t.sysid, !t.fc_variant.eq_ignore_ascii_case("px4"));
    mavlink_proto::mission::download(
        &cmd_tx,
        fc_sysid,
        reserve_home,
        ::mavlink::ardupilotmega::MavMissionType::MAV_MISSION_TYPE_MISSION,
        |current, total| {
            let _ = app.emit(MISSION_DOWNLOAD_PROGRESS, MissionTransferProgress { current, total });
        },
    )
}

/// Upload an ArduPilot mission to the FC via MAVLink mission microprotocol.
/// `(async)` runs this off the main thread — the upload handshake blocks (same reasoning as
/// `ardu_mission_download`).
#[tauri::command(async)]
pub fn ardu_mission_upload(
    vehicle_id: Option<String>,
    waypoints: Vec<ArduWaypoint>,
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    if waypoints.is_empty() {
        return Err("No waypoints to upload".into());
    }
    // PX4 has no home mission-slot (item 0 is a real waypoint); ArduPilot reserves slot 0 for home.
    let t = state.mav_target(vehicle_id.as_deref())?;
    let (cmd_tx, fc_sysid, reserve_home) = (t.cmd_tx, t.sysid, !t.fc_variant.eq_ignore_ascii_case("px4"));
    mavlink_proto::mission::upload(
        &cmd_tx,
        fc_sysid,
        &waypoints,
        reserve_home,
        ::mavlink::ardupilotmega::MavMissionType::MAV_MISSION_TYPE_MISSION,
        !reserve_home, // PX4 (no home slot) → unset yaw goes out as NaN, see wp_to_item
        |current, total| {
            let _ = app.emit(MISSION_UPLOAD_PROGRESS, MissionTransferProgress { current, total });
        },
    )
}

/// Read a text file from disk (used for .waypoints and similar formats)
#[tauri::command]
pub fn read_text_file(path: String) -> Result<String, String> {
    crate::user_file::with_read_path(&path, |p| {
        std::fs::read_to_string(p).map_err(|e| format!("Failed to read file: {e}"))
    })
}

/// Write text content to a file (used for .waypoints and similar formats)
#[tauri::command]
pub fn write_text_file(path: String, content: String) -> Result<(), String> {
    crate::user_file::with_write_path(&path, |p| {
        std::fs::write(p, &content).map_err(|e| format!("Failed to write file: {e}"))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wp(action: WpAction, flag: u8) -> Waypoint {
        let mut w = Waypoint::new(0, action, 0, 0, 0);
        w.flag = flag;
        w
    }

    #[test]
    fn assemble_multi_mission_flags_and_numbering() {
        // Two missions: each segment's last WP must become 0xA5, all others 0x00, numbered globally 1..N.
        let m1 = vec![wp(WpAction::Waypoint, WP_FLAG_NORMAL), wp(WpAction::Waypoint, WP_FLAG_LAST)];
        let m2 = vec![
            wp(WpAction::Waypoint, WP_FLAG_NORMAL),
            wp(WpAction::Waypoint, WP_FLAG_NORMAL),
            wp(WpAction::Waypoint, WP_FLAG_LAST),
        ];
        let out = assemble_multi_mission(&[m1, m2]);

        assert_eq!(out.len(), 5);
        let nums: Vec<u8> = out.iter().map(|w| w.number).collect();
        assert_eq!(nums, vec![1, 2, 3, 4, 5]);
        let flags: Vec<u8> = out.iter().map(|w| w.flag).collect();
        assert_eq!(
            flags,
            vec![WP_FLAG_NORMAL, WP_FLAG_LAST, WP_FLAG_NORMAL, WP_FLAG_NORMAL, WP_FLAG_LAST]
        );
    }

    #[test]
    fn assemble_multi_mission_fbh_and_empty() {
        let mut fbh_last = Waypoint::new(0, WpAction::Land, 501234567, 81234567, 0);
        fbh_last.flag = WP_FLAG_FBH;
        let m1 = vec![
            wp(WpAction::Waypoint, WP_FLAG_LAST), // stray terminator inside → cleared
            wp(WpAction::Waypoint, WP_FLAG_FBH),  // fly-by-home inside → kept
            fbh_last,                             // fly-by-home last → 0xA5 at lat/lon 0
        ];
        let empty: Vec<Waypoint> = vec![];
        let m2 = vec![wp(WpAction::Waypoint, WP_FLAG_NORMAL)];
        let out = assemble_multi_mission(&[m1, empty, m2]);

        assert_eq!(out.len(), 4);
        assert_eq!(out[0].flag, WP_FLAG_NORMAL);
        assert_eq!(out[1].flag, WP_FLAG_FBH);
        assert_eq!((out[2].flag, out[2].lat, out[2].lon), (WP_FLAG_LAST, 0, 0));
        assert_eq!(out[3].flag, WP_FLAG_LAST);
        assert_eq!(out.iter().map(|w| w.number).collect::<Vec<_>>(), vec![1, 2, 3, 4]);
    }

    #[test]
    fn agl_waypoint_becomes_amsl_over_the_terrain() {
        let mut w = Waypoint::new(3, WpAction::Waypoint, 0, 0, 3000);
        w.alt_mode = ALT_MODE_AGL;
        assert!(agl_to_amsl(&mut w, Some(50.0)));
        assert_eq!((w.altitude, w.alt_mode), (8000, ALT_MODE_AMSL));
        assert_ne!(w.p3 & P3_ALT_TYPE as i16, 0);
    }

    #[test]
    fn agl_fly_by_home_goes_as_rel_with_its_number() {
        let mut flagged = Waypoint::new(3, WpAction::Waypoint, 471_000_000, 81_000_000, 3000);
        flagged.alt_mode = ALT_MODE_AGL;
        flagged.flag = WP_FLAG_FBH;
        flagged.p3 = 1;
        assert!(agl_over_home(&mut flagged));
        assert_eq!((flagged.altitude, flagged.alt_mode, flagged.p3 & P3_ALT_TYPE as i16), (3000, ALT_MODE_REL, 0));

        let mut at_zero = Waypoint::new(4, WpAction::Waypoint, 0, 0, 3000);
        at_zero.alt_mode = ALT_MODE_AGL;
        assert!(agl_over_home(&mut at_zero));

        let mut placed = Waypoint::new(5, WpAction::Waypoint, 471_000_000, 81_000_000, 3000);
        placed.alt_mode = ALT_MODE_AGL;
        assert!(!agl_over_home(&mut placed));
        assert_eq!(placed.alt_mode, ALT_MODE_AGL);
    }

    #[test]
    fn agl_waypoint_without_terrain_is_refused_untouched() {
        let mut w = Waypoint::new(3, WpAction::Waypoint, 0, 0, 3000);
        w.alt_mode = ALT_MODE_AGL;
        assert!(!agl_to_amsl(&mut w, None));
        assert_eq!((w.altitude, w.alt_mode, w.p3 & P3_ALT_TYPE as i16), (3000, ALT_MODE_AGL, 0));
    }
}
