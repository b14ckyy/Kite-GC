// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// Flight Log Commands — Tauri commands for logbook CRUD operations

use tauri::Emitter;

use crate::flightlog::db;
use crate::flightlog::exchange;
use crate::flightlog::video_files;
use crate::flightlog::types::{
    BatteryAggregate, BatteryFile, BatteryPack, BatteryPackInput, BlackboxImportProgress,
    BlackboxImportStatus, Flight, FlightSummary, Mission, MissionInput, TelemetryRecord, Vehicle,
    MissionFile, MissionFileBody, VehicleAggregate, VehicleFile, VehicleInput, VehicleResolution,
};

/// Whether the app runs in portable mode (`.portable` marker next to the executable).
pub(crate) fn portable_mode() -> bool {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|p| p.join(".portable").exists()))
        .unwrap_or(false)
}

fn open_db(custom_path: &str) -> Result<rusqlite::Connection, String> {
    let path = db::resolve_db_path(custom_path, portable_mode());
    db::open_database(&path).map_err(|e| format!("Database error: {}", e))
}

// ── Pre-migration backup and start-up upgrade (Dev-Docs archive/DB_MIGRATIONS.md) ──

/// Metadata of the single pre-migration backup file, or absent when none exists.
#[derive(serde::Serialize)]
pub struct DbBackupInfo {
    pub path: String,
    pub size_bytes: u64,
    /// Modification time (Unix ms, 0 = unknown): tells one backup from the next for the prompt.
    pub modified_ms: u64,
}

#[tauri::command]
pub fn flightlog_backup_info(db_path: Option<String>) -> Option<DbBackupInfo> {
    let backup =
        db::backup_path_for(&db::resolve_db_path(&db_path.unwrap_or_default(), portable_mode()));
    let meta = std::fs::metadata(&backup).ok()?;
    let modified_ms = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_millis() as u64);
    Some(DbBackupInfo { path: backup.to_string_lossy().into_owned(), size_bytes: meta.len(), modified_ms })
}

/// Remove the pre-migration backup on the user's word: desktop moves it to the recycle bin / trash; if that
/// fails (none on mobile, network or removable drives, file too large, permission) it is deleted.
#[tauri::command(async)]
pub fn flightlog_backup_delete(db_path: Option<String>) -> Result<(), String> {
    trash_or_delete(&db::backup_path_for(&db::resolve_db_path(&db_path.unwrap_or_default(), portable_mode())))
}

fn trash_or_delete(file: &std::path::Path) -> Result<(), String> {
    #[cfg(not(any(target_os = "ios", target_os = "android")))]
    match move_to_trash(file) {
        Ok(()) => return Ok(()),
        Err(e) => log::warn!("[flightlog] {} not moved to the trash ({e}) — deleting it", file.display()),
    }
    std::fs::remove_file(file).map_err(|e| format!("could not delete {}: {e}", file.display()))
}

// ── Database export / import (flightlog/db_move.rs) and the export of every flight ──

/// The database file cannot be copied or replaced under a running recording.
fn transfer_refusal(state: &crate::state::AppState) -> Result<(), String> {
    if state.sessions.has_live_session() {
        return Err("a flight is being recorded — try again after the flight".into());
    }
    Ok(())
}

/// Save a copy of the whole flight database to `output_path` (a document URI on Android).
#[tauri::command(async)]
pub fn flightlog_export_database(
    output_path: String,
    db_path: Option<String>,
    state: tauri::State<'_, crate::state::AppState>,
) -> Result<(), String> {
    transfer_refusal(&state)?;
    let db_file = db::resolve_db_path(&db_path.unwrap_or_default(), portable_mode());
    crate::flightlog::db_move::export_database(&db_file, &output_path)
        .inspect_err(|e| log::warn!("[flightlog] database not exported: {e}"))
}

/// Fetch the database file the user picked and report what it holds; nothing is replaced yet.
#[tauri::command(async)]
pub fn flightlog_import_database_stage(
    file_path: String,
    db_path: Option<String>,
    state: tauri::State<'_, crate::state::AppState>,
) -> Result<crate::flightlog::db_move::FolderState, String> {
    transfer_refusal(&state)?;
    let db_file = db::resolve_db_path(&db_path.unwrap_or_default(), portable_mode());
    crate::flightlog::db_move::stage_import(&file_path, &db_file)
        .inspect_err(|e| log::warn!("[flightlog] database import refused: {e}"))
}

/// Replace the flight database with the staged one (`replace`), or drop the staged file.
#[tauri::command(async)]
pub fn flightlog_import_database_finish(
    replace: bool,
    db_path: Option<String>,
    state: tauri::State<'_, crate::state::AppState>,
) -> Result<(), String> {
    let db_file = db::resolve_db_path(&db_path.unwrap_or_default(), portable_mode());
    if !replace {
        crate::flightlog::db_move::cancel_import(&db_file);
        return Ok(());
    }
    transfer_refusal(&state)?;
    crate::flightlog::db_move::commit_import(&db_file)
        .inspect_err(|e| log::warn!("[flightlog] database not imported: {e}"))
}

#[derive(serde::Serialize)]
pub struct OriginalLogsInfo {
    pub count: i64,
    pub size_bytes: i64,
}

/// The original log files a database carries (on mobile only one that came from a desktop).
#[tauri::command(async)]
pub fn flightlog_original_logs_info(db_path: Option<String>) -> Result<OriginalLogsInfo, String> {
    let conn = open_db(&db_path.unwrap_or_default())?;
    let (count, size_bytes) = db::original_logs_total(&conn).map_err(|e| format!("Query error: {e}"))?;
    Ok(OriginalLogsInfo { count, size_bytes })
}

/// Remove every original log file from the database; flights, tracks and telemetry stay.
#[tauri::command(async)]
pub fn flightlog_original_logs_remove(
    db_path: Option<String>,
    state: tauri::State<'_, crate::state::AppState>,
) -> Result<usize, String> {
    transfer_refusal(&state)?;
    let conn = open_db(&db_path.unwrap_or_default())?;
    db::remove_original_logs(&conn).map_err(|e| format!("Delete error: {e}"))
}

/// `no-space:` is a STABLE marker the frontend matches on (`exportAllFlights` in dbTransfer.ts).
const EXPORT_NO_SPACE_ERROR: &str = "no-space:";

#[derive(serde::Serialize, Clone)]
pub struct ExportAllResult {
    pub exported: usize,
    pub total: usize,
}

/// Export every flight into one `.kflight`. Needs as much free space as the database is large (the
/// file is smaller: no vehicles, batteries or unlinked missions). Emits `flightlog-export-progress`.
#[tauri::command(async)]
pub fn flightlog_export_all(
    output_path: String,
    db_path: Option<String>,
    app_handle: tauri::AppHandle,
) -> Result<ExportAllResult, String> {
    let custom = db_path.unwrap_or_default();
    let need = std::fs::metadata(db::resolve_db_path(&custom, portable_mode())).map(|m| m.len()).unwrap_or(0);
    if let Some(free) = crate::user_file::free_bytes(&crate::user_file::write_volume(&output_path)) {
        if free < need {
            return Err(format!("{EXPORT_NO_SPACE_ERROR}{need}:{free}"));
        }
    }
    let conn = open_db(&custom)?;
    let ids = db::all_flight_ids(&conn).map_err(|e| format!("Query error: {e}"))?;
    let total = ids.len();
    let exported = crate::user_file::with_write_path(&output_path, |p| {
        exchange::export_flights_with(&conn, &ids, p, &mut flight_progress(&app_handle, EXPORT_PROGRESS))
    })
    .inspect_err(|e| log::warn!("[flightlog] export of all flights failed: {e}"))?;
    Ok(ExportAllResult { exported, total })
}

const EXPORT_PROGRESS: &str = "flightlog-export-progress";
const IMPORT_PROGRESS: &str = "flightlog-kflight-import-progress";

/// Progress callback of a `.kflight` export or import: `event` with the flights done (`exported`) and
/// their total, one per percent.
fn flight_progress<'a>(app_handle: &'a tauri::AppHandle, event: &'static str) -> impl FnMut(usize, usize) + 'a {
    let mut last = usize::MAX;
    move |done, total| {
        let percent = done * 100 / total.max(1);
        if percent != last || done == total {
            last = percent;
            let _ = app_handle.emit(event, ExportAllResult { exported: done, total });
        }
    }
}

// ── Moving the database with its folder (flightlog/db_move.rs) ──

/// Read-only look at the database folder `db_path` (empty = the default folder).
#[tauri::command(async)]
pub fn flightlog_folder_state(db_path: Option<String>) -> crate::flightlog::db_move::FolderState {
    crate::flightlog::db_move::folder_state(&db::resolve_db_path(&db_path.unwrap_or_default(), portable_mode()))
}

/// Move the database of folder `from` into folder `to`; one already there is replaced only with
/// `overwrite` and goes to the trash where there is one.
#[tauri::command(async)]
pub fn flightlog_db_move(
    from: String,
    to: String,
    overwrite: bool,
    state: tauri::State<'_, crate::state::AppState>,
) -> Result<crate::flightlog::db_move::MoveOutcome, String> {
    compact_refusal(&state)?;
    let portable = portable_mode();
    crate::flightlog::db_move::move_database(
        &db::resolve_db_path(&from, portable),
        &db::resolve_db_path(&to, portable),
        overwrite,
        &trash_or_delete,
    )
    .inspect_err(|e| log::warn!("[flightlog] database not moved: {e}"))
}

/// Take the database of folder `old` out of use: with `keep_backup` a copy goes into folder `new`
/// first (its path is returned), otherwise the old files go to the trash where there is one.
#[tauri::command(async)]
pub fn flightlog_db_retire(
    old: String,
    new: String,
    keep_backup: bool,
    state: tauri::State<'_, crate::state::AppState>,
) -> Result<Option<String>, String> {
    compact_refusal(&state)?;
    let portable = portable_mode();
    crate::flightlog::db_move::retire_database(
        &db::resolve_db_path(&old, portable),
        &db::resolve_db_path(&new, portable),
        keep_backup,
        &trash_or_delete,
    )
    .map(|copy| copy.map(|p| p.to_string_lossy().into_owned()))
    .inspect_err(|e| log::warn!("[flightlog] previous database not retired: {e}"))
}

#[cfg(not(any(target_os = "ios", target_os = "android")))]
fn move_to_trash(path: &std::path::Path) -> Result<(), String> {
    // Linux: off the home file system the crate may COPY the file into the home trash — minutes and
    // gigabytes for nothing. Such a drive counts as having no trash.
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::MetadataExt;
        let device = |p: &std::path::Path| std::fs::metadata(p).map(|m| m.dev()).ok();
        let home = dirs::home_dir().ok_or("no home directory")?;
        if device(path) != device(&home) {
            return Err("not on the home file system".into());
        }
    }
    // macOS: the crate's default drives Finder by Apple events, which needs an automation permission
    // Kite does not declare; NSFileManager moves the file without it.
    #[cfg(target_os = "macos")]
    {
        use trash::macos::{DeleteMethod, TrashContextExtMacos};
        let mut ctx = trash::TrashContext::default();
        ctx.set_delete_method(DeleteMethod::NsFileManager);
        ctx.delete(path).map_err(|e| e.to_string())
    }
    #[cfg(not(target_os = "macos"))]
    trash::delete(path).map_err(|e| e.to_string())
}

/// An existing flight database whose schema is not this build's (`db::schema_mismatch`).
#[derive(serde::Serialize)]
pub struct DbSchemaState {
    pub from_version: u32,
    pub to_version: u32,
    pub size_bytes: u64,
}

/// Read-only: `None` when there is no database at the path or it is at this build's schema.
#[tauri::command(async)]
pub fn flightlog_schema_state(db_path: Option<String>) -> Option<DbSchemaState> {
    let path = db::resolve_db_path(&db_path.unwrap_or_default(), portable_mode());
    let (from_version, to_version) = db::schema_mismatch(&path)?;
    let size_bytes = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
    Some(DbSchemaState { from_version, to_version, size_bytes })
}

/// Open the flight database once so a pending upgrade (backup, then migration) runs now. `(async)`:
/// the backup of a large database takes minutes and must not sit on the main thread.
#[tauri::command(async)]
pub fn flightlog_upgrade_run(db_path: Option<String>) -> Result<(), String> {
    open_db(&db_path.unwrap_or_default()).map(|_| ())
}

#[inline]
fn is_valid_gps_coord(lat: f64, lon: f64) -> bool {
    lat.is_finite()
        && lon.is_finite()
        && (-90.0..=90.0).contains(&lat)
        && (-180.0..=180.0).contains(&lon)
        && !(lat == 0.0 && lon == 0.0)
}

fn resolve_flight_coords(
    conn: &rusqlite::Connection,
    flight_id: i64,
    start_lat: Option<f64>,
    start_lon: Option<f64>,
) -> Result<Option<(f64, f64)>, String> {
    if let (Some(lat), Some(lon)) = (start_lat, start_lon) {
        if is_valid_gps_coord(lat, lon) {
            return Ok(Some((lat, lon)));
        }
    }

    let mut stmt = conn
        .prepare(
            "SELECT lat, lon
             FROM telemetry_records
             WHERE flight_id = ?1
               AND lat IS NOT NULL
               AND lon IS NOT NULL
             ORDER BY timestamp_ms ASC",
        )
        .map_err(|e| format!("Query error: {}", e))?;

    let mut rows = stmt
        .query_map(rusqlite::params![flight_id], |row| {
            Ok((row.get::<_, f64>(0)?, row.get::<_, f64>(1)?))
        })
        .map_err(|e| format!("Query error: {}", e))?;

    let mut fallback: Option<(f64, f64)> = None;
    while let Some(next) = rows.next().transpose().map_err(|e| format!("Query error: {}", e))? {
        let (lat, lon) = next;
        if is_valid_gps_coord(lat, lon) {
            fallback = Some((lat, lon));
            break;
        }
    }

    if let Some((lat, lon)) = fallback {
        conn.execute(
            "UPDATE flights SET start_lat = ?1, start_lon = ?2 WHERE id = ?3",
            rusqlite::params![lat, lon, flight_id],
        )
        .map_err(|e| format!("Update error: {}", e))?;
        return Ok(Some((lat, lon)));
    }

    Ok(None)
}

#[tauri::command]
pub fn flightlog_list(db_path: Option<String>) -> Result<Vec<FlightSummary>, String> {
    let conn = open_db(&db_path.unwrap_or_default())?;
    db::list_flights(&conn).map_err(|e| format!("Query error: {}", e))
}

#[tauri::command]
pub fn flightlog_get(flight_id: i64, db_path: Option<String>) -> Result<Option<Flight>, String> {
    let conn = open_db(&db_path.unwrap_or_default())?;
    db::get_flight(&conn, flight_id).map_err(|e| format!("Query error: {}", e))
}

#[tauri::command]
pub fn flightlog_get_track(
    flight_id: i64,
    db_path: Option<String>,
) -> Result<Vec<TelemetryRecord>, String> {
    let conn = open_db(&db_path.unwrap_or_default())?;
    db::get_flight_track(&conn, flight_id).map_err(|e| format!("Query error: {}", e))
}

/// Get per-instance battery samples for a flight (multi-battery). Empty for single-battery flights —
/// the frontend then synthesises a single instance from the primary battery columns.
#[tauri::command]
pub fn flightlog_get_battery_records(
    flight_id: i64,
    db_path: Option<String>,
) -> Result<Vec<crate::flightlog::types::BatteryRecord>, String> {
    let conn = open_db(&db_path.unwrap_or_default())?;
    db::get_flight_battery_records(&conn, flight_id).map_err(|e| format!("Query error: {}", e))
}

/// The weather answers recorded with a flight, oldest first. Empty for flights without any.
#[tauri::command]
pub fn flightlog_get_weather_records(
    flight_id: i64,
    db_path: Option<String>,
) -> Result<Vec<crate::flightlog::types::WeatherRecord>, String> {
    let conn = open_db(&db_path.unwrap_or_default())?;
    db::get_flight_weather_records(&conn, flight_id).map_err(|e| format!("Query error: {}", e))
}

/// The raw GPS receiver samples recorded with a flight, oldest first. Empty for flights without any.
#[tauri::command]
pub fn flightlog_get_gps_records(
    flight_id: i64,
    db_path: Option<String>,
) -> Result<Vec<crate::flightlog::types::GpsRecord>, String> {
    let conn = open_db(&db_path.unwrap_or_default())?;
    db::get_flight_gps_records(&conn, flight_id).map_err(|e| format!("Query error: {}", e))
}

/// Save a mission to the library (dedup by content hash). Returns the mission id.
#[tauri::command]
pub fn mission_db_save(mission: MissionInput, db_path: Option<String>) -> Result<i64, String> {
    let conn = open_db(&db_path.unwrap_or_default())?;
    db::upsert_mission(&conn, &mission).map_err(|e| format!("Save error: {}", e))
}

#[tauri::command]
pub fn mission_db_get(id: i64, db_path: Option<String>) -> Result<Option<Mission>, String> {
    let conn = open_db(&db_path.unwrap_or_default())?;
    db::get_mission(&conn, id).map_err(|e| format!("Query error: {}", e))
}

/// List all library missions (newest first) — for the Mission Manager.
#[tauri::command]
pub fn mission_db_list(db_path: Option<String>) -> Result<Vec<Mission>, String> {
    let conn = open_db(&db_path.unwrap_or_default())?;
    db::list_missions(&conn).map_err(|e| format!("Query error: {}", e))
}

/// Replace a library mission's content hash (an entry hashed by an older rule); `false` = the entry
/// changed meanwhile, or another entry holds that hash.
#[tauri::command]
pub fn mission_db_set_hash(id: i64, content_hash: String, old_hash: String, db_path: Option<String>) -> Result<bool, String> {
    let conn = open_db(&db_path.unwrap_or_default())?;
    db::set_mission_hash(&conn, id, &content_hash, &old_hash).map_err(|e| format!("Update error: {}", e))
}

/// Fold library mission `id` into `into` (same content under today's hash rule): flights relinked, `id` deleted.
#[tauri::command]
pub fn mission_db_merge(id: i64, into: i64, db_path: Option<String>) -> Result<(), String> {
    let conn = open_db(&db_path.unwrap_or_default())?;
    db::merge_mission(&conn, id, into).map_err(|e| format!("Update error: {}", e))
}

/// Update a mission's name + notes (Manager rename / notes edit).
#[tauri::command]
pub fn mission_db_set_meta(
    id: i64,
    name: String,
    notes: Option<String>,
    db_path: Option<String>,
) -> Result<(), String> {
    let conn = open_db(&db_path.unwrap_or_default())?;
    db::update_mission_meta(&conn, id, &name, notes.as_deref())
        .map_err(|e| format!("Update error: {}", e))
}

/// Find a library mission by content hash (import dedup-match / save NEW-vs-OVERWRITE check).
#[tauri::command]
pub fn mission_db_find_by_hash(
    content_hash: String,
    db_path: Option<String>,
) -> Result<Option<Mission>, String> {
    let conn = open_db(&db_path.unwrap_or_default())?;
    db::find_mission_by_hash(&conn, &content_hash).map_err(|e| format!("Query error: {}", e))
}

/// Overwrite an existing library mission in place (OVERWRITE on save).
#[tauri::command]
pub fn mission_db_update(
    id: i64,
    mission: MissionInput,
    db_path: Option<String>,
) -> Result<(), String> {
    let conn = open_db(&db_path.unwrap_or_default())?;
    db::update_mission(&conn, id, &mission).map_err(|e| format!("Update error: {}", e))
}

/// Fetch the mission linked to a flight (if any).
#[tauri::command]
pub fn mission_db_for_flight(
    flight_id: i64,
    db_path: Option<String>,
) -> Result<Option<Mission>, String> {
    let conn = open_db(&db_path.unwrap_or_default())?;
    db::get_mission_for_flight(&conn, flight_id).map_err(|e| format!("Query error: {}", e))
}

/// Link a recorded flight to a library mission.
#[tauri::command]
pub fn flight_link_mission(
    flight_id: i64,
    mission_id: i64,
    db_path: Option<String>,
) -> Result<(), String> {
    let conn = open_db(&db_path.unwrap_or_default())?;
    db::link_flight_mission(&conn, flight_id, mission_id)
        .map_err(|e| format!("Link error: {}", e))
}

/// Unlink a flight from its mission (Logbook unlink).
#[tauri::command]
pub fn flight_unlink_mission(flight_id: i64, db_path: Option<String>) -> Result<(), String> {
    let conn = open_db(&db_path.unwrap_or_default())?;
    db::unlink_flight_mission(&conn, flight_id).map_err(|e| format!("Unlink error: {}", e))
}

/// Delete a library mission (unlinks referencing flights first).
#[tauri::command]
pub fn mission_db_delete(id: i64, db_path: Option<String>) -> Result<(), String> {
    let conn = open_db(&db_path.unwrap_or_default())?;
    db::delete_mission(&conn, id).map_err(|e| format!("Delete error: {}", e))
}

/// List the flights that link a given mission (reverse lookup + delete warning).
#[tauri::command]
pub fn mission_db_flights(
    mission_id: i64,
    db_path: Option<String>,
) -> Result<Vec<FlightSummary>, String> {
    let conn = open_db(&db_path.unwrap_or_default())?;
    db::list_flights_for_mission(&conn, mission_id).map_err(|e| format!("Query error: {}", e))
}

/// Whether a flight's altitude is relative to the arming point; `None` when the flight stores no value.
#[tauri::command]
pub fn flight_alt_relative(flight_id: i64, db_path: Option<String>) -> Result<Option<bool>, String> {
    let conn = open_db(&db_path.unwrap_or_default())?;
    db::get_flight_alt_relative(&conn, flight_id).map_err(|e| format!("Query error: {}", e))
}

/// Read the Blackbox-header waypoint count for a flight (replay `WP N/X` fallback).
#[tauri::command]
pub fn flight_logged_wp_count(
    flight_id: i64,
    db_path: Option<String>,
) -> Result<Option<i64>, String> {
    let conn = open_db(&db_path.unwrap_or_default())?;
    db::get_flight_logged_wp_count(&conn, flight_id).map_err(|e| format!("Query error: {}", e))
}

/// Create a new battery pack (serial is UNIQUE; a duplicate surfaces as an error). Returns the id.
#[tauri::command]
pub fn battery_db_create(battery: BatteryPackInput, db_path: Option<String>) -> Result<i64, String> {
    let conn = open_db(&db_path.unwrap_or_default())?;
    db::create_battery(&conn, &battery).map_err(|e| format!("Create error: {}", e))
}

/// Update a pack's identity/spec fields (not serial, not the baseline).
#[tauri::command]
pub fn battery_db_update(
    id: i64,
    battery: BatteryPackInput,
    db_path: Option<String>,
) -> Result<(), String> {
    let conn = open_db(&db_path.unwrap_or_default())?;
    db::update_battery(&conn, id, &battery).map_err(|e| format!("Update error: {}", e))
}

/// List all battery packs (newest first) — for the Battery Manager.
#[tauri::command]
pub fn battery_db_list(db_path: Option<String>) -> Result<Vec<BatteryPack>, String> {
    let conn = open_db(&db_path.unwrap_or_default())?;
    db::list_batteries(&conn).map_err(|e| format!("Query error: {}", e))
}

#[tauri::command]
pub fn battery_db_get(id: i64, db_path: Option<String>) -> Result<Option<BatteryPack>, String> {
    let conn = open_db(&db_path.unwrap_or_default())?;
    db::get_battery(&conn, id).map_err(|e| format!("Query error: {}", e))
}

/// Find a pack by serial (link resolution / unknown-serial check).
#[tauri::command]
pub fn battery_db_find_by_serial(
    serial: String,
    db_path: Option<String>,
) -> Result<Option<BatteryPack>, String> {
    let conn = open_db(&db_path.unwrap_or_default())?;
    db::find_battery_by_serial(&conn, &serial).map_err(|e| format!("Query error: {}", e))
}

/// Delete a pack (flights keep their serial → "not in library").
#[tauri::command]
pub fn battery_db_delete(id: i64, db_path: Option<String>) -> Result<(), String> {
    let conn = open_db(&db_path.unwrap_or_default())?;
    db::delete_battery(&conn, id).map_err(|e| format!("Delete error: {}", e))
}

/// Add consumption to a pack's persistent baseline (additive only).
#[tauri::command]
pub fn battery_db_add_usage(
    id: i64,
    flight_seconds: i64,
    mah: i64,
    cycles: f64,
    charges: i64,
    db_path: Option<String>,
) -> Result<(), String> {
    let conn = open_db(&db_path.unwrap_or_default())?;
    db::add_battery_usage(&conn, id, flight_seconds, mah, cycles, charges)
        .map_err(|e| format!("Update error: {}", e))
}

/// Aggregate the flights linked to a serial (dynamic part of the lifetime).
#[tauri::command]
pub fn battery_db_aggregate(
    serial: String,
    db_path: Option<String>,
) -> Result<BatteryAggregate, String> {
    let conn = open_db(&db_path.unwrap_or_default())?;
    db::battery_aggregate(&conn, &serial).map_err(|e| format!("Query error: {}", e))
}

/// List the flights linked to a serial (Manager detail + delete warning).
#[tauri::command]
pub fn battery_db_flights(
    serial: String,
    db_path: Option<String>,
) -> Result<Vec<FlightSummary>, String> {
    let conn = open_db(&db_path.unwrap_or_default())?;
    db::list_flights_for_serial(&conn, &serial).map_err(|e| format!("Query error: {}", e))
}

/// Set (or clear, with an empty string) the soft battery-serial link on a flight.
#[tauri::command]
pub fn flight_set_battery_serial(
    flight_id: i64,
    serial: String,
    db_path: Option<String>,
) -> Result<(), String> {
    let conn = open_db(&db_path.unwrap_or_default())?;
    let s = serial.trim();
    db::set_flight_battery_serial(&conn, flight_id, if s.is_empty() { None } else { Some(s) })
        .map_err(|e| format!("Link error: {}", e))
}

/// Set a pack's baseline to absolute values (import "new" / "overwrite").
#[tauri::command]
pub fn battery_db_set_baseline(
    id: i64,
    flight_seconds: i64,
    mah: i64,
    cycles: f64,
    charges: i64,
    db_path: Option<String>,
) -> Result<(), String> {
    let conn = open_db(&db_path.unwrap_or_default())?;
    db::set_battery_baseline(&conn, id, flight_seconds, mah, cycles, charges)
        .map_err(|e| format!("Update error: {}", e))
}

/// The Android picker has no type filter for Kite's own formats and also offers videos: a document with
/// another extension is refused before it is copied and read.
fn refuse_foreign_document(src: &str, ext: &str, what: &str) -> Result<(), String> {
    if !src.starts_with("content://") {
        return Ok(());
    }
    let name = crate::user_file::picked_name(src);
    match std::path::Path::new(&name).extension() {
        Some(e) if !e.eq_ignore_ascii_case(ext) => Err(format!("Not a {what} file: {name}")),
        _ => Ok(()),
    }
}

#[tauri::command]
pub fn battery_file_write(path: String, file: BatteryFile) -> Result<(), String> {
    let json = serde_json::to_string_pretty(&file).map_err(|e| format!("Serialize error: {}", e))?;
    crate::user_file::with_write_path(&path, |p| {
        std::fs::write(p, &json).map_err(|e| format!("Write error: {}", e))
    })
}

#[tauri::command]
pub fn battery_file_read(path: String) -> Result<BatteryFile, String> {
    refuse_foreign_document(&path, "kbatt", "battery")?;
    let text = crate::user_file::with_read_path(&path, |p| {
        std::fs::read_to_string(p).map_err(|e| format!("Read error: {}", e))
    })
    .inspect_err(|e| log::warn!("[logbook] {} not read: {e}", crate::user_file::picked_name(&path)))?;
    let file: BatteryFile =
        serde_json::from_str(&text).map_err(|e| format!("Parse error: {}", e))?;
    if file.format != "kbatt" {
        return Err(format!("Not a battery file (format: {})", file.format));
    }
    Ok(file)
}

#[tauri::command]
pub fn vehicle_db_create(vehicle: VehicleInput, db_path: Option<String>) -> Result<i64, String> {
    let conn = open_db(&db_path.unwrap_or_default())?;
    db::create_vehicle(&conn, &vehicle).map_err(|e| format!("Create error: {}", e))
}

#[tauri::command]
pub fn vehicle_db_update(
    id: i64,
    vehicle: VehicleInput,
    db_path: Option<String>,
) -> Result<(), String> {
    let conn = open_db(&db_path.unwrap_or_default())?;
    db::update_vehicle(&conn, id, &vehicle).map_err(|e| format!("Update error: {}", e))
}

/// List all vehicles (newest first) — for the Vehicle Manager.
#[tauri::command]
pub fn vehicle_db_list(db_path: Option<String>) -> Result<Vec<Vehicle>, String> {
    let conn = open_db(&db_path.unwrap_or_default())?;
    db::list_vehicles(&conn).map_err(|e| format!("Query error: {}", e))
}

#[tauri::command]
pub fn vehicle_db_get(id: i64, db_path: Option<String>) -> Result<Option<Vehicle>, String> {
    let conn = open_db(&db_path.unwrap_or_default())?;
    db::get_vehicle(&conn, id).map_err(|e| format!("Query error: {}", e))
}

/// Find a vehicle by craft name (link resolution / "create from craft name" check).
#[tauri::command]
pub fn vehicle_db_find_by_craft_name(
    craft_name: String,
    db_path: Option<String>,
) -> Result<Option<Vehicle>, String> {
    let conn = open_db(&db_path.unwrap_or_default())?;
    db::find_vehicle_by_craft_name(&conn, &craft_name).map_err(|e| format!("Query error: {}", e))
}

/// Find a vehicle by FC hardware id (UAV Info panel: "in library" check / "View in library").
#[tauri::command]
pub fn vehicle_db_find_by_fc_uid(
    fc_uid: String,
    db_path: Option<String>,
) -> Result<Option<Vehicle>, String> {
    let conn = open_db(&db_path.unwrap_or_default())?;
    db::find_vehicle_by_fc_uid(&conn, &fc_uid).map_err(|e| format!("Query error: {}", e))
}

/// Delete a vehicle. Its flights are un-linked (→ "not in library"), never deleted.
#[tauri::command]
pub fn vehicle_db_delete(id: i64, db_path: Option<String>) -> Result<(), String> {
    let conn = open_db(&db_path.unwrap_or_default())?;
    db::delete_vehicle(&conn, id).map_err(|e| format!("Delete error: {}", e))
}

/// Aggregate the flights linked to a vehicle (totals + records).
#[tauri::command]
pub fn vehicle_db_aggregate(vehicle_id: i64, db_path: Option<String>) -> Result<VehicleAggregate, String> {
    let conn = open_db(&db_path.unwrap_or_default())?;
    db::vehicle_aggregate(&conn, vehicle_id).map_err(|e| format!("Query error: {}", e))
}

/// List the flights linked to a vehicle (Manager detail + the delete warning's count).
#[tauri::command]
pub fn vehicle_db_flights(vehicle_id: i64, db_path: Option<String>) -> Result<Vec<FlightSummary>, String> {
    let conn = open_db(&db_path.unwrap_or_default())?;
    db::list_flights_for_vehicle(&conn, vehicle_id).map_err(|e| format!("Query error: {}", e))
}

/// Resolve a flight identity to its library vehicle (the End-Flight screen): the vehicle storing the
/// FC hardware id, else the one carrying the craft name, with how it matched and whether a craft-name
/// match conflicts with the vehicle's stored FC id.
#[tauri::command]
pub fn vehicle_db_resolve(
    fc_uid: Option<String>,
    craft_name: Option<String>,
    db_path: Option<String>,
) -> Result<VehicleResolution, String> {
    let conn = open_db(&db_path.unwrap_or_default())?;
    db::resolve_vehicle(&conn, fc_uid.as_deref(), craft_name.as_deref().unwrap_or(""))
        .map_err(|e| format!("Query error: {}", e))
}

/// Link every flight flown with `craft_name` and/or `fc_uid` to vehicle `vehicle_id` (back-filling old
/// flights after the user agreed); `only_unlinked` leaves flights of other vehicles alone. Returns the
/// number linked.
#[tauri::command]
pub fn vehicle_db_link_flights(
    vehicle_id: i64,
    craft_name: Option<String>,
    fc_uid: Option<String>,
    only_unlinked: bool,
    db_path: Option<String>,
) -> Result<usize, String> {
    let conn = open_db(&db_path.unwrap_or_default())?;
    db::link_flights_to_vehicle(&conn, vehicle_id, craft_name.as_deref(), fc_uid.as_deref(), only_unlinked)
        .map_err(|e| format!("Link error: {}", e))
}

/// Dry run of `vehicle_db_link_flights`: how many flights it would link ("link N flights?").
#[tauri::command]
pub fn vehicle_db_link_flights_count(
    vehicle_id: i64,
    craft_name: Option<String>,
    fc_uid: Option<String>,
    only_unlinked: bool,
    db_path: Option<String>,
) -> Result<usize, String> {
    let conn = open_db(&db_path.unwrap_or_default())?;
    db::count_linkable_flights(&conn, vehicle_id, craft_name.as_deref(), fc_uid.as_deref(), only_unlinked)
        .map_err(|e| format!("Query error: {}", e))
}

/// Give vehicle `vehicle_id` the FC hardware id `fc_uid` (null / empty clears it) and take it off every
/// other vehicle that stores it — an FC id belongs to one vehicle. Returns how many other vehicles lost it.
#[tauri::command]
pub fn vehicle_db_set_fc_uid(vehicle_id: i64, fc_uid: Option<String>, db_path: Option<String>) -> Result<usize, String> {
    let conn = open_db(&db_path.unwrap_or_default())?;
    db::set_vehicle_fc_uid(&conn, vehicle_id, fc_uid.as_deref()).map_err(|e| format!("Update error: {}", e))
}

/// Move all flights of vehicle `from_id` to vehicle `to_id` (before deleting a replaced aircraft).
/// Returns the number moved.
#[tauri::command]
pub fn vehicle_db_transfer_flights(from_id: i64, to_id: i64, db_path: Option<String>) -> Result<usize, String> {
    let conn = open_db(&db_path.unwrap_or_default())?;
    db::transfer_vehicle_flights(&conn, from_id, to_id).map_err(|e| format!("Transfer error: {}", e))
}

/// Link a flight to a library vehicle, or un-link it (`vehicle_id` null). Its craft name and FC id
/// stay as flown.
#[tauri::command]
pub fn flight_set_vehicle(flight_id: i64, vehicle_id: Option<i64>, db_path: Option<String>) -> Result<(), String> {
    let conn = open_db(&db_path.unwrap_or_default())?;
    match db::set_flight_vehicle(&conn, flight_id, vehicle_id) {
        Ok(true) => Ok(()),
        Ok(false) => Err(format!("Flight {} not found", flight_id)),
        Err(e) => Err(format!("Link error: {}", e)),
    }
}

#[tauri::command]
pub fn vehicle_file_write(path: String, file: VehicleFile) -> Result<(), String> {
    let json = serde_json::to_string_pretty(&file).map_err(|e| format!("Serialize error: {}", e))?;
    crate::user_file::with_write_path(&path, |p| {
        std::fs::write(p, &json).map_err(|e| format!("Write error: {}", e))
    })
}

/// Set a vehicle's lifetime baseline to absolute values (adopt FC `stats` totals / `.kvehicle` import).
#[tauri::command]
pub fn vehicle_db_set_baseline(
    id: i64,
    flight_count: i64,
    total_time_s: i64,
    total_dist_m: i64,
    total_energy: i64,
    db_path: Option<String>,
) -> Result<(), String> {
    let conn = open_db(&db_path.unwrap_or_default())?;
    db::set_vehicle_baseline(&conn, id, flight_count, total_time_s, total_dist_m, total_energy)
        .map_err(|e| format!("Update error: {}", e))
}

#[tauri::command]
pub fn vehicle_file_read(path: String) -> Result<VehicleFile, String> {
    refuse_foreign_document(&path, "kvehicle", "vehicle")?;
    let text = crate::user_file::with_read_path(&path, |p| {
        std::fs::read_to_string(p).map_err(|e| format!("Read error: {}", e))
    })
    .inspect_err(|e| log::warn!("[logbook] {} not read: {e}", crate::user_file::picked_name(&path)))?;
    let file: VehicleFile =
        serde_json::from_str(&text).map_err(|e| format!("Parse error: {}", e))?;
    if file.format != "kvehicle" {
        return Err(format!("Not a vehicle file (format: {})", file.format));
    }
    Ok(file)
}

/// Current `.kmission` layout. A file with a higher number has a layout this build does not know.
const KMISSION_VERSION: u32 = 1;

fn mission_to_file(m: Mission, app_version: String) -> Result<MissionFile, String> {
    use serde_json::value::RawValue;
    let raw = |what: &str, text: String| {
        RawValue::from_string(text).map_err(|e| format!("Stored {what} is not valid JSON: {e}"))
    };
    Ok(MissionFile {
        format: "kmission".into(),
        version: KMISSION_VERSION,
        exported_at: chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        app_version,
        mission: MissionFileBody {
            name: m.name,
            format: m.format,
            content_hash: m.content_hash,
            waypoints: raw("waypoints", m.waypoints_json)?,
            source_xml: m.source_xml,
            home_lat: m.home_lat,
            home_lon: m.home_lon,
            notes: m.notes,
            created_at: Some(m.created_at),
            location_name: m.location_name,
            vehicle_class: m.vehicle_class,
            extra: m.extra_json.map(|t| raw("extra data", t)).transpose()?,
        },
    })
}

/// Unknown keys are ignored, never an error.
fn parse_mission_file(text: &str) -> Result<MissionFile, String> {
    let file: MissionFile = serde_json::from_str(text).map_err(|e| format!("Parse error: {}", e))?;
    if file.format != "kmission" {
        return Err(format!("Not a mission file (format: {})", file.format));
    }
    if file.version > KMISSION_VERSION {
        return Err(format!(
            "This mission file needs a newer Kite (file version {}, this build reads up to {KMISSION_VERSION})",
            file.version
        ));
    }
    if !file.mission.waypoints.get().trim_start().starts_with('[') {
        return Err("Not a mission file (no waypoint list)".into());
    }
    Ok(file)
}

#[tauri::command]
pub fn mission_file_write(
    path: String,
    id: i64,
    db_path: Option<String>,
    app: tauri::AppHandle,
) -> Result<(), String> {
    let conn = open_db(&db_path.unwrap_or_default())?;
    let m = db::get_mission(&conn, id)
        .map_err(|e| format!("Query error: {}", e))?
        .ok_or_else(|| format!("Mission {id} not found"))?;
    let file = mission_to_file(m, app.package_info().version.to_string())?;
    let json = serde_json::to_string_pretty(&file).map_err(|e| format!("Serialize error: {}", e))?;
    crate::user_file::with_write_path(&path, |p| {
        std::fs::write(p, &json).map_err(|e| format!("Write error: {}", e))
    })
}

/// A `.kmission` as read: `extra_json` repeats `file.mission.extra` as text, so the frontend stores it
/// without parsing it (JavaScript would round integers above 2^53).
#[derive(serde::Serialize)]
pub struct MissionFileRead {
    pub file: MissionFile,
    pub extra_json: Option<String>,
}

#[tauri::command]
pub fn mission_file_read(path: String) -> Result<MissionFileRead, String> {
    let text = crate::user_file::with_read_path(&path, |p| {
        std::fs::read_to_string(p).map_err(|e| format!("Read error: {}", e))
    })?;
    let file = parse_mission_file(&text)?;
    let extra_json = file.mission.extra.as_ref().map(|raw| raw.get().to_string());
    if extra_json.as_deref().is_some_and(|t| !t.trim_start().starts_with('{')) {
        return Err("Not a mission file (extra data is not an object)".into());
    }
    Ok(MissionFileRead { file, extra_json })
}

#[tauri::command]
pub fn mission_db_set_extra(id: i64, extra_json: Option<String>, db_path: Option<String>) -> Result<(), String> {
    let conn = open_db(&db_path.unwrap_or_default())?;
    db::set_mission_extra(&conn, id, extra_json.as_deref()).map_err(|e| format!("Update error: {}", e))
}

#[cfg(test)]
mod mission_file_tests {
    use super::*;

    fn mission(waypoints_json: &str, extra_json: Option<&str>) -> Mission {
        Mission {
            id: 7,
            content_hash: "h".into(),
            name: "Survey".into(),
            format: "px4".into(),
            waypoints_json: waypoints_json.into(),
            source_xml: None,
            wp_count: 1,
            total_distance_m: None,
            alt_diff_m: None,
            max_alt_m: None,
            min_alt_m: None,
            bndbox_min_lat: None,
            bndbox_min_lon: None,
            bndbox_max_lat: None,
            bndbox_max_lon: None,
            location_name: Some("Somewhere".into()),
            created_at: "2026-01-02 03:04:05".into(),
            notes: Some("n".into()),
            home_lat: None,
            home_lon: None,
            vehicle_class: Some("copter".into()),
            extra_json: extra_json.map(Into::into),
        }
    }

    /// The JSON text of waypoints and extra data goes through write + read character for character:
    /// `1.0000000000000007` is a double the default float parser hands back one bit off.
    #[test]
    fn waypoints_and_extra_pass_through_as_text() {
        let wps = r#"[{"command":16,"alt":1.0000000000000007,"lat":501234567,"lon":81234567}]"#;
        let extra = r#"{"z":1.0000000000000007,"a":{"big":123456789012345678901234567890}}"#;
        let file = mission_to_file(mission(wps, Some(extra)), "2.0.0".into()).unwrap();
        let text = serde_json::to_string_pretty(&file).unwrap();
        let back = parse_mission_file(&text).unwrap();
        assert_eq!(back.mission.waypoints.get(), wps);
        assert_eq!(back.mission.extra.as_ref().unwrap().get(), extra);
        assert_eq!(back.mission.vehicle_class.as_deref(), Some("copter"));
        assert_eq!(back.app_version, "2.0.0");
    }

    #[test]
    fn refuses_other_formats_newer_versions_and_a_missing_list() {
        let body = r#""mission":{"name":"M","format":"inav","waypoints":[]}"#;
        assert!(parse_mission_file(&format!(r#"{{"format":"kmission","version":1,{body}}}"#)).is_ok());
        assert!(parse_mission_file(&format!(r#"{{"format":"kvehicle","version":1,{body}}}"#)).is_err());
        assert!(parse_mission_file(&format!(r#"{{"format":"kmission","version":2,{body}}}"#)).is_err());
        let no_list = r#"{"format":"kmission","version":1,"mission":{"name":"M","format":"inav","waypoints":{}}}"#;
        assert!(parse_mission_file(no_list).is_err());
        // Keys a later version adds are skipped.
        let more = r#"{"format":"kmission","version":1,"later":true,"mission":{"name":"M","format":"inav","waypoints":[],"later":1}}"#;
        assert!(parse_mission_file(more).is_ok());
    }
}

/// Reverse-geocode a mission's location (bounding-box centroid) and store it; skipped when it already
/// has a name, so each mission is geocoded once.
#[tauri::command]
pub async fn mission_db_geocode(
    id: i64,
    lang: Option<String>,
    db_path: Option<String>,
) -> Result<Option<String>, String> {
    let conn = open_db(&db_path.unwrap_or_default())?;
    let mission = db::get_mission(&conn, id)
        .map_err(|e| format!("Query error: {}", e))?
        .ok_or("Mission not found")?;

    if mission.location_name.is_some() {
        return Ok(mission.location_name);
    }

    let (lat, lon) = match (
        mission.bndbox_min_lat,
        mission.bndbox_min_lon,
        mission.bndbox_max_lat,
        mission.bndbox_max_lon,
    ) {
        (Some(min_lat), Some(min_lon), Some(max_lat), Some(max_lon)) => {
            ((min_lat + max_lat) / 2.0, (min_lon + max_lon) / 2.0)
        }
        _ => return Ok(None), // no geo waypoints → nothing to geocode
    };

    let lang_str = lang.as_deref().unwrap_or("en");
    let location = crate::flightlog::geocode::reverse_geocode(lat, lon, lang_str).await;

    if let Some(ref name) = location {
        conn.execute(
            "UPDATE missions SET location_name = ?1 WHERE id = ?2",
            rusqlite::params![name, id],
        )
        .map_err(|e| format!("Update error: {}", e))?;
    }

    Ok(location)
}

#[tauri::command]
pub fn flightlog_delete(flight_id: i64, db_path: Option<String>) -> Result<bool, String> {
    let conn = open_db(&db_path.unwrap_or_default())?;
    db::delete_flight(&conn, flight_id).map_err(|e| format!("Delete error: {}", e))
}

#[tauri::command]
pub fn flightlog_update_notes(
    flight_id: i64,
    notes: String,
    db_path: Option<String>,
) -> Result<(), String> {
    let conn = open_db(&db_path.unwrap_or_default())?;
    db::update_flight_notes(&conn, flight_id, &notes).map_err(|e| format!("Update error: {}", e))
}

/// Update craft name on a flight (a correction; the vehicle link stays — see `flight_set_vehicle`).
#[tauri::command]
pub fn flightlog_update_craft_name(
    flight_id: i64,
    craft_name: String,
    db_path: Option<String>,
) -> Result<(), String> {
    let conn = open_db(&db_path.unwrap_or_default())?;
    db::update_flight_craft_name(&conn, flight_id, &craft_name).map_err(|e| format!("Update error: {}", e))
}

/// Update the UAV platform type on a flight (manual override; drives the map replay symbol).
#[tauri::command]
pub fn flightlog_update_platform_type(
    flight_id: i64,
    platform_type: u8,
    db_path: Option<String>,
) -> Result<(), String> {
    let conn = open_db(&db_path.unwrap_or_default())?;
    db::update_flight_platform_type(&conn, flight_id, platform_type)
        .map_err(|e| format!("Update error: {}", e))
}

/// Update pilot metadata (name + id) on a flight. Empty strings → NULL.
#[tauri::command]
pub fn flightlog_update_pilot(
    flight_id: i64,
    pilot_name: String,
    pilot_id: String,
    db_path: Option<String>,
) -> Result<(), String> {
    let conn = open_db(&db_path.unwrap_or_default())?;
    let name = pilot_name.trim();
    let pid = pilot_id.trim();
    db::update_flight_pilot(
        &conn,
        flight_id,
        if name.is_empty() { None } else { Some(name) },
        if pid.is_empty() { None } else { Some(pid) },
    )
    .map_err(|e| format!("Update error: {}", e))
}

#[tauri::command]
pub fn flightlog_update_weather(
    flight_id: i64,
    temp_c: Option<f64>,
    wind_ms: Option<f64>,
    wind_deg: Option<i32>,
    description: Option<String>,
    db_path: Option<String>,
) -> Result<(), String> {
    let conn = open_db(&db_path.unwrap_or_default())?;
    conn.execute(
        "UPDATE flights SET weather_temp_c = ?1, weather_wind_ms = ?2, weather_wind_deg = ?3, weather_desc = ?4 WHERE id = ?5",
        rusqlite::params![temp_c, wind_ms, wind_deg, description, flight_id],
    ).map_err(|e| format!("Update error: {}", e))?;
    Ok(())
}

#[tauri::command]
pub async fn flightlog_geocode(
    flight_id: i64,
    db_path: Option<String>,
    lang: Option<String>,
) -> Result<Option<String>, String> {
    let conn = open_db(&db_path.unwrap_or_default())?;
    let flight = db::get_flight(&conn, flight_id)
        .map_err(|e| format!("Query error: {}", e))?
        .ok_or("Flight not found")?;

    let (lat, lon) = match resolve_flight_coords(&conn, flight_id, flight.start_lat, flight.start_lon)? {
        Some(coords) => coords,
        None => return Ok(None),
    };

    let lang_str = lang.as_deref().unwrap_or("en");
    let location = crate::flightlog::geocode::flight_location(lat, lon, lang_str).await;

    if let Some(ref name) = location {
        conn.execute(
            "UPDATE flights SET location_name = ?1 WHERE id = ?2",
            rusqlite::params![name, flight_id],
        )
        .map_err(|e| format!("Update error: {}", e))?;
    }

    Ok(location)
}

#[tauri::command]
pub async fn flightlog_fetch_weather(
    flight_id: i64,
    db_path: Option<String>,
) -> Result<(), String> {
    let conn = open_db(&db_path.unwrap_or_default())?;
    let flight = db::get_flight(&conn, flight_id)
        .map_err(|e| format!("Query error: {}", e))?
        .ok_or("Flight not found")?;

    let (lat, lon) = match resolve_flight_coords(&conn, flight_id, flight.start_lat, flight.start_lon)? {
        Some(coords) => coords,
        None => return Ok(()),
    };

    // Current weather is only meaningful for MSP-recorded flights.
    // Pure Blackbox imports should not be backfilled with "now" conditions.
    if flight.source == "blackbox" {
        return Ok(());
    }

    if let Some(weather) = crate::flightlog::weather::fetch_weather(lat, lon).await {
        conn.execute(
            "UPDATE flights SET weather_temp_c = ?1, weather_wind_ms = ?2, weather_wind_deg = ?3, weather_desc = ?4 WHERE id = ?5",
            rusqlite::params![weather.temp_c, weather.wind_ms, weather.wind_deg, weather.description, flight_id],
        ).map_err(|e| format!("Update error: {}", e))?;
    }

    Ok(())
}

#[tauri::command]
pub fn flightlog_default_db_path() -> String {
    let portable = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|p| p.join(".portable").exists()))
        .unwrap_or(false);
    let path = db::resolve_db_path("", portable);
    path.parent()
        .unwrap_or(std::path::Path::new("."))
        .to_string_lossy()
        .to_string()
}

/// Default raw-log directory (separate from the DB folder) — shown in Settings when no override is set.
#[tauri::command]
pub fn flightlog_default_raw_log_path() -> String {
    let portable = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|p| p.join(".portable").exists()))
        .unwrap_or(false);
    db::resolve_raw_log_dir("", portable)
        .to_string_lossy()
        .to_string()
}

/// How many flight logs a Blackbox file holds, so the importer can walk them by index.
#[tauri::command(async)]
pub fn flightlog_blackbox_log_count(file_path: String) -> Result<u32, String> {
    crate::user_file::with_picked_file(&file_path, crate::flightlog::blackbox::count_logs)
}

/// `with_picked_file` for an import: a failure is written to the log, as the error toast is the only
/// other place it shows. Debug level adds the start of the file.
fn with_import_file<T, F>(picked: &str, f: F) -> Result<T, String>
where
    F: FnOnce(&std::path::Path) -> Result<T, String>,
{
    let logged = std::cell::Cell::new(false);
    let report = |err: &String, read_from: Option<&std::path::Path>| {
        if logged.replace(true) {
            return;
        }
        let name = crate::user_file::picked_name(picked);
        log::warn!("[import] {name} not imported: {err} (picked: {picked})");
        if let Some(head) = read_from.filter(|_| log::log_enabled!(log::Level::Debug)).and_then(file_head) {
            log::debug!("[import] {name} starts with:\n{head}");
        }
    };
    crate::user_file::with_picked_file(picked, |p| f(p).inspect_err(|e| report(e, Some(p))))
        .inspect_err(|e| report(e, None))
}

/// The start of a log file for the debug log: the text header of an INAV Blackbox log (its `H ` lines),
/// else the first bytes as hex (DataFlash and ULog are binary from the first byte).
fn file_head(path: &std::path::Path) -> Option<String> {
    use std::io::Read;
    const TEXT_MAX: usize = 8192;
    let mut buf = vec![0u8; TEXT_MAX];
    let n = std::fs::File::open(path).ok()?.read(&mut buf).ok()?;
    buf.truncate(n);
    if !buf.starts_with(b"H ") {
        let hex: Vec<String> = buf.iter().take(64).map(|b| format!("{b:02x}")).collect();
        return Some(format!("{} ({n} bytes read)", hex.join(" ")));
    }
    // Header lines only: the frames after them are binary.
    let mut end = 0;
    while buf[end..].starts_with(b"H ") {
        match buf[end..].iter().position(|&b| b == b'\n') {
            Some(len) => end += len + 1,
            None => {
                end = buf.len();
                break;
            }
        }
    }
    Some(String::from_utf8_lossy(&buf[..end]).chars().map(|c| if c.is_control() && c != '\n' { '?' } else { c }).collect())
}

/// A picked document is imported from a scratch copy: the flight's note names the file, not the copy.
fn name_scratch_note(
    conn: &rusqlite::Connection,
    status: &BlackboxImportStatus,
    read_from: &std::path::Path,
    picked: &str,
) {
    let BlackboxImportStatus::Success { flight_id, .. } = status else { return };
    if read_from == std::path::Path::new(picked) {
        return;
    }
    let name = read_from.file_name().unwrap_or_default().to_string_lossy();
    if let Err(e) = conn.execute(
        "UPDATE flights SET notes = REPLACE(notes, ?1, ?2) WHERE id = ?3",
        rusqlite::params![read_from.display().to_string(), name, flight_id],
    ) {
        log::warn!("[flightlog] note of imported flight {flight_id} not updated: {e}");
    }
}

#[tauri::command]
pub async fn flightlog_import_blackbox(
    file_path: String,
    db_path: Option<String>,
    log_index: Option<u32>,
    force_import: bool,
    lang: Option<String>,
    app_handle: tauri::AppHandle,
) -> Result<BlackboxImportStatus, String> {
    let db_path = db_path.unwrap_or_default();
    let db_path_for_import = db_path.clone();

    let result = tauri::async_runtime::spawn_blocking(move || {
        let emit_progress = |progress: u8, stage: &str, message: &str| {
            let _ = app_handle.emit(
                "flightlog-import-progress",
                BlackboxImportProgress {
                    stage: stage.to_string(),
                    progress,
                    message: message.to_string(),
                },
            );
        };

        emit_progress(0, "start", "Preparing Blackbox import...");
        let conn = open_db(&db_path_for_import)?;
        with_import_file(&file_path, |p| {
            let status = crate::flightlog::blackbox::import_blackbox_log_with_progress(
                &conn,
                p,
                log_index,
                force_import,
                emit_progress,
            )?;
            name_scratch_note(&conn, &status, p, &file_path);
            Ok(status)
        })
    })
    .await
    .map_err(|e| format!("Blackbox import task failed: {}", e))??;

    if let BlackboxImportStatus::Success { flight_id, rows_imported } = &result {
        let conn = open_db(&db_path)?;
        if let Some(flight) = db::get_flight(&conn, *flight_id)
            .map_err(|e| format!("Query error: {}", e))?
        {
            if flight.location_name.as_deref().unwrap_or("").trim().is_empty() {
                if let (Some(lat), Some(lon)) = (flight.start_lat, flight.start_lon) {
                    if let Some(name) = crate::flightlog::geocode::flight_location(lat, lon, lang.as_deref().unwrap_or("en")).await {
                        // The flight is stored already: a failed location update must not fail the import.
                        if let Err(e) = conn.execute(
                            "UPDATE flights SET location_name = ?1 WHERE id = ?2",
                            rusqlite::params![name, flight_id],
                        ) {
                            log::warn!("[flightlog] location name of imported flight {flight_id} not stored: {e}");
                        }
                    }
                }
            }

            // Check if a linkable live flight exists (same craft ±60s, or — for craft-name-less
            // telemetry recordings — a near-identical duration within the window)
            if let Ok(Some(linkable)) = db::find_linkable_live_flight(&conn, &flight.craft_name, flight.start_time, flight.duration_sec.unwrap_or(0)) {
                eprintln!("[LINK-AUTO] Found linkable live flight {} for blackbox import {}", linkable.id, flight_id);
                return Ok(BlackboxImportStatus::SuccessLinkable {
                    flight_id: *flight_id,
                    rows_imported: *rows_imported,
                    linkable_flight_id: linkable.id,
                });
            }
        }
    }

    Ok(result)
}

/// True when INAV Blackbox logs are decoded by the external `blackbox_decode` (`KITE_BLACKBOX_LEGACY=1`)
/// instead of the built-in decoder. Only then does the frontend check for, offer or show the tool.
#[tauri::command]
pub fn blackbox_legacy_mode() -> Result<bool, String> {
    Ok(crate::flightlog::blackbox::legacy_decoder_requested())
}

/// True when `blackbox_decode` is available (PATH, exe dir or our download dir); in legacy mode the
/// frontend offers an auto-download otherwise.
#[tauri::command]
pub fn blackbox_decoder_available() -> bool {
    crate::flightlog::decoder::available()
}

/// Version string of the installed decoder (`blackbox_decode --version`, e.g. "9.0.0 INAV 1918a75"),
/// or `None` if it's not installed. Lets the user see whether it needs updating for a new INAV version.
#[tauri::command]
pub fn blackbox_decoder_version() -> Option<String> {
    crate::flightlog::decoder::version()
}

/// Download `blackbox_decode` from the latest blackbox-tools release into the app-data `bin/` dir
/// (progress as `flightlog-import-progress`); returns the installed path.
#[tauri::command]
pub async fn download_blackbox_decode(app_handle: tauri::AppHandle) -> Result<String, String> {
    let report = |progress: u8, message: &str| {
        let _ = app_handle.emit(
            "flightlog-import-progress",
            BlackboxImportProgress {
                stage: "decoder-download".to_string(),
                progress,
                message: message.to_string(),
            },
        );
    };
    let path = crate::flightlog::decoder::download(report).await?;
    Ok(path.to_string_lossy().to_string())
}

/// Parse a recorded raw serial log (.rawmsp = MSP, .tlog = MAVLink) into the logbook as LIVE
/// flights, split at arm/disarm (ADR-049). Emits `flightlog-import-progress` while running.
#[tauri::command]
pub async fn flightlog_import_raw(
    file_path: String,
    db_path: Option<String>,
    app_handle: tauri::AppHandle,
) -> Result<crate::flightlog::raw_import::RawImportResult, String> {
    let db_path = db_path.unwrap_or_default();

    tauri::async_runtime::spawn_blocking(move || {
        let emit_progress = |progress: u8, stage: &str, message: &str| {
            let _ = app_handle.emit(
                "flightlog-import-progress",
                BlackboxImportProgress {
                    stage: stage.to_string(),
                    progress,
                    message: message.to_string(),
                },
            );
        };
        emit_progress(0, "start", "Preparing raw-log import...");
        let conn = open_db(&db_path)?;
        with_import_file(&file_path, |p| {
            crate::flightlog::raw_import::import_raw_log_with_progress(&conn, p, emit_progress)
        })
    })
    .await
    .map_err(|e| format!("Raw import task failed: {}", e))?
}

/// Format from the file extension (KMZ / KML / GPX / CSV). `kml`: the frontend's part of the KML layers, sent
/// for KML and KMZ; without it the KML has no AGL layer, neutral mode colours and metric units.
#[tauri::command]
pub async fn flightlog_export_track(
    flight_id: i64,
    output_path: String,
    db_path: Option<String>,
    kml: Option<crate::flightlog::track_kml::KmlExtras>,
    terrain: tauri::State<'_, crate::terrain::TerrainProvider>,
) -> Result<(), String> {
    use crate::flightlog::track_export;
    let (flight, track, alt_relative, launch_ground) = load_export_track(flight_id, db_path, &terrain).await?;
    let ground = match kml {
        Some(_) => kml_ground(&track, alt_relative, launch_ground, &terrain).await,
        None => Vec::new(),
    };
    let kml = kml.unwrap_or_default();
    tauri::async_runtime::spawn_blocking(move || {
        crate::user_file::with_write_path(&output_path, |p| {
            track_export::export_track(&flight, &track, alt_relative, launch_ground, &kml, &ground, p)
        })
    })
    .await
    .map_err(|e| format!("Track export task failed: {}", e))?
}

/// A flight and its track with what `track_height` needs: whether the stored heights are launch-relative,
/// and the launch point's terrain height.
pub(crate) async fn load_export_track(
    flight_id: i64,
    db_path: Option<String>,
    terrain: &crate::terrain::TerrainProvider,
) -> Result<(Flight, Vec<TelemetryRecord>, bool, Option<f64>), String> {
    let (flight, track, alt_relative) = tauri::async_runtime::spawn_blocking(move || {
        let conn = open_db(&db_path.unwrap_or_default())?;
        let flight = db::get_flight(&conn, flight_id)
            .map_err(|e| format!("DB error: {}", e))?
            .ok_or_else(|| "Flight not found".to_string())?;
        let track = db::get_flight_track(&conn, flight_id)
            .map_err(|e| format!("DB error: {}", e))?;
        let alt_relative = db::flight_alt_is_relative(&conn, flight_id)
            .map_err(|e| format!("DB error: {}", e))?;
        Ok::<_, String>((flight, track, alt_relative))
    })
    .await
    .map_err(|e| format!("Track load task failed: {}", e))??;
    let launch_ground = launch_ground(&flight, &track, terrain).await;
    Ok((flight, track, alt_relative, launch_ground))
}

/// Terrain under the KML pieces for the AGL layer, index-aligned with them (None where there is no data).
pub(crate) async fn kml_ground(
    track: &[TelemetryRecord],
    alt_relative: bool,
    launch_ground: Option<f64>,
    terrain: &crate::terrain::TerrainProvider,
) -> Vec<Option<f64>> {
    let points = crate::flightlog::track_export::kml_ground_points(track, alt_relative, launch_ground);
    terrain.elevations(&points).await.into_iter().map(|e| e.map(f64::from)).collect()
}

/// Terrain height at the launch point, which the track heights stand on or start from (None offline, uncached).
async fn launch_ground(
    flight: &Flight,
    track: &[TelemetryRecord],
    terrain: &crate::terrain::TerrainProvider,
) -> Option<f64> {
    let (lat, lon) = crate::flightlog::track_height::launch_point(flight, track)?;
    terrain.elevation(lat, lon).await.map(f64::from)
}

#[derive(serde::Serialize)]
pub struct TrackHeights {
    /// `msl`, `anchored` (launch heights on the launch point's terrain) or `launch` (relative).
    pub reference: &'static str,
    pub heights: Vec<f64>,
}

/// One height per record of `flightlog_get_track` (same rows, same order), by the export's method.
#[tauri::command]
pub async fn flightlog_get_track_heights(
    flight_id: i64,
    db_path: Option<String>,
    terrain: tauri::State<'_, crate::terrain::TerrainProvider>,
) -> Result<TrackHeights, String> {
    use crate::flightlog::track_height;
    let (_, track, alt_relative, launch_ground) = load_export_track(flight_id, db_path, &terrain).await?;
    let (href, heights) = track_height::track_heights(&track, alt_relative, launch_ground);
    log::info!(
        "Flight {flight_id}: track heights {} for {} rows, launch terrain {launch_ground:?}",
        href.name(),
        heights.len()
    );
    if href == track_height::HeightRef::Launch {
        log::warn!("Flight {flight_id}: no sea-level heights and no terrain height for the launch point, the replay stays on launch-relative heights");
    }
    Ok(TrackHeights { reference: href.name(), heights })
}

#[tauri::command]
pub fn flightlog_export_blackbox(
    flight_id: i64,
    output_path: String,
    db_path: Option<String>,
) -> Result<String, String> {
    let conn = open_db(&db_path.unwrap_or_default())?;
    let (filename, data) = db::get_blackbox_file(&conn, flight_id)
        .map_err(|e| format!("DB error: {}", e))?
        .ok_or_else(|| "No blackbox file attached to this flight".to_string())?;
    crate::user_file::with_write_path(&output_path, |p| {
        std::fs::write(p, &data).map_err(|e| format!("Failed to write file: {}", e))
    })?;
    Ok(filename)
}

/// Info about the original blackbox file stored for a flight (filename + size), or null if none.
/// Gates the export / delete buttons and supplies the size shown next to them.
#[derive(serde::Serialize)]
pub struct BlackboxFileInfo {
    pub filename: String,
    pub size_bytes: i64,
}

#[tauri::command]
pub fn flightlog_blackbox_file_info(
    flight_id: i64,
    db_path: Option<String>,
) -> Result<Option<BlackboxFileInfo>, String> {
    let conn = open_db(&db_path.unwrap_or_default())?;
    let info = db::blackbox_file_info(&conn, flight_id).map_err(|e| format!("DB error: {}", e))?;
    Ok(info.map(|(filename, size_bytes)| BlackboxFileInfo { filename, size_bytes }))
}

/// Estimated database size of a flight's rows and of its linked partner's (`db::flight_data_sizes`).
#[tauri::command(async)]
pub fn flightlog_flight_data_sizes(flight_id: i64, db_path: Option<String>) -> Result<Vec<db::FlightDataSize>, String> {
    let conn = open_db(&db_path.unwrap_or_default())?;
    db::flight_data_sizes(&conn, flight_id).map_err(|e| format!("DB error: {}", e))
}

/// Delete the stored original blackbox file, keeping the parsed flight; returns its original filename.
#[tauri::command]
pub fn flightlog_delete_blackbox_file(
    flight_id: i64,
    db_path: Option<String>,
) -> Result<Option<String>, String> {
    let conn = open_db(&db_path.unwrap_or_default())?;
    db::delete_blackbox_file(&conn, flight_id).map_err(|e| format!("DB error: {}", e))
}

/// Error of a compact refused because a flight is being recorded. The `compact-recording:` prefix is a
/// STABLE marker the frontend matches on (`compactDb` in +page.svelte) — change both together.
const COMPACT_RECORDING_ERROR: &str =
    "compact-recording: a flight is being recorded — compact the database after the flight";

/// Compact the flight-log database with a full VACUUM, off the main thread; returns the size before
/// and after, in bytes. Refused while a flight is being recorded: the VACUUM holds the database for
/// its whole duration and the recording's save would run into it.
#[tauri::command]
pub async fn flightlog_compact_db(
    db_path: Option<String>,
    state: tauri::State<'_, crate::state::AppState>,
) -> Result<db::CompactStats, String> {
    // Not offered on mobile (the Settings row is hidden there): the VACUUM's working copy is held in
    // memory on Android. Refused here too, so no other caller can start one.
    if cfg!(mobile) {
        return Err("Compact Database is not available on this platform".into());
    }
    compact_refusal(&state)?;
    let db_path = db_path.unwrap_or_default();
    tauri::async_runtime::spawn_blocking(move || {
        let conn = open_db(&db_path)?;
        db::compact_database(&conn)
    })
    .await
    .map_err(|e| format!("Compact task failed: {}", e))?
}

/// Why a compact must not start now, if it must not (testable without a Tauri runtime).
fn compact_refusal(state: &crate::state::AppState) -> Result<(), String> {
    if state.sessions.has_live_session() {
        return Err(COMPACT_RECORDING_ERROR.to_string());
    }
    Ok(())
}

#[tauri::command(async)]
pub fn flightlog_export(
    flight_ids: Vec<i64>,
    output_path: String,
    db_path: Option<String>,
    app_handle: tauri::AppHandle,
) -> Result<usize, String> {
    let conn = open_db(&db_path.unwrap_or_default())?;
    crate::user_file::with_write_path(&output_path, |p| {
        exchange::export_flights_with(&conn, &flight_ids, p, &mut flight_progress(&app_handle, EXPORT_PROGRESS))
    })
}

/// Emits `flightlog-kflight-import-progress` (flights of the file handled, one event per percent).
#[tauri::command(async)]
pub fn flightlog_import_kflight(
    file_path: String,
    db_path: Option<String>,
    app_handle: tauri::AppHandle,
) -> Result<exchange::ImportResult, String> {
    let conn = open_db(&db_path.unwrap_or_default())?;
    with_import_file(&file_path, |p| {
        exchange::import_flights_with(&conn, p, &mut flight_progress(&app_handle, IMPORT_PROGRESS))
    })
}

/// Progress of a recording copy: event `flightlog-video-copy-progress` in bytes, one per percent.
fn video_copy_progress(app_handle: &tauri::AppHandle) -> impl FnMut(u64, u64) + '_ {
    #[derive(serde::Serialize, Clone)]
    struct Copied {
        done: u64,
        total: u64,
    }
    let mut last = u64::MAX;
    move |done, total| {
        let percent = done * 100 / total.max(1);
        if percent != last || done == total {
            last = percent;
            let _ = app_handle.emit("flightlog-video-copy-progress", Copied { done, total });
        }
    }
}

/// `no-space:` when `dir` lacks room for `need` bytes (the marker of `EXPORT_NO_SPACE_ERROR`).
fn need_space(dir: &std::path::Path, need: u64) -> Result<(), String> {
    match crate::user_file::free_bytes(dir) {
        Some(free) if free < need => Err(format!("{EXPORT_NO_SPACE_ERROR}{need}:{free}")),
        _ => Ok(()),
    }
}

/// The recordings an export of these flights (`None` = all) could take along.
#[tauri::command(async)]
pub fn flightlog_export_videos_info(
    flight_ids: Option<Vec<i64>>,
    db_path: Option<String>,
    video_dir: Option<String>,
) -> Result<video_files::VideoSet, String> {
    let conn = open_db(&db_path.unwrap_or_default())?;
    let root = crate::commands::video::record_dir(video_dir.as_deref());
    video_files::export_set(&conn, flight_ids.as_deref(), &root).map_err(|e| format!("Database error: {e}"))
}

/// Copy the flights' recordings into the folder `<name>_video` beside the `.kflight` at `output_path`.
#[tauri::command(async)]
pub fn flightlog_export_videos(
    flight_ids: Option<Vec<i64>>,
    output_path: String,
    db_path: Option<String>,
    video_dir: Option<String>,
    app_handle: tauri::AppHandle,
) -> Result<video_files::VideoSet, String> {
    let conn = open_db(&db_path.unwrap_or_default())?;
    let root = crate::commands::video::record_dir(video_dir.as_deref());
    let kflight = std::path::Path::new(&output_path);
    let set = video_files::export_set(&conn, flight_ids.as_deref(), &root).map_err(|e| format!("Database error: {e}"))?;
    need_space(kflight.parent().unwrap_or(kflight), set.bytes)?;
    video_files::export_videos(&conn, flight_ids.as_deref(), &root, kflight, &mut video_copy_progress(&app_handle))
        .inspect_err(|e| log::warn!("[flightlog] export of the recordings failed: {e}"))
}

/// The recordings beside the `.kflight` at `file_path` that flights of this database miss, and how many
/// recordings of the just imported flights were in the video folder already.
#[tauri::command(async)]
pub fn flightlog_import_videos_info(
    file_path: String,
    imported_ids: Vec<i64>,
    db_path: Option<String>,
    video_dir: Option<String>,
) -> Result<video_files::VideoSet, String> {
    let conn = open_db(&db_path.unwrap_or_default())?;
    let root = crate::commands::video::record_dir(video_dir.as_deref());
    video_files::import_set(&conn, std::path::Path::new(&file_path), &root, &imported_ids)
        .map_err(|e| format!("Database error: {e}"))
}

/// Copy those recordings into the video folder and link their flights to them.
#[tauri::command(async)]
pub fn flightlog_import_videos(
    file_path: String,
    db_path: Option<String>,
    video_dir: Option<String>,
    app_handle: tauri::AppHandle,
) -> Result<video_files::VideoSet, String> {
    let conn = open_db(&db_path.unwrap_or_default())?;
    let root = crate::commands::video::record_dir(video_dir.as_deref());
    let kflight = std::path::Path::new(&file_path);
    let set = video_files::import_set(&conn, kflight, &root, &[]).map_err(|e| format!("Database error: {e}"))?;
    // The folder may not exist yet: its nearest existing parent tells the volume.
    let volume = root.ancestors().find(|p| p.exists()).unwrap_or(&root).to_path_buf();
    need_space(&volume, set.bytes)?;
    video_files::import_videos(&conn, kflight, &root, &mut video_copy_progress(&app_handle))
        .inspect_err(|e| log::warn!("[flightlog] import of the recordings failed: {e}"))
}

/// Remove recording files (trash where there is one) and report what went.
fn remove_recordings(root: &std::path::Path, files: &[std::path::PathBuf]) -> video_files::VideoSet {
    let mut gone = Vec::new();
    for file in files {
        let size = std::fs::metadata(file).map(|m| m.len()).unwrap_or(0);
        match trash_or_delete(file) {
            Ok(()) => gone.push((file.clone(), size)),
            Err(e) => log::warn!("[flightlog] recording not removed: {e}"),
        }
    }
    video_files::drop_empty_flight_dirs(root, &gone.iter().map(|(f, _)| f.clone()).collect::<Vec<_>>());
    video_files::VideoSet { count: gone.len(), bytes: gone.iter().map(|(_, s)| s).sum(), ..Default::default() }
}

/// The recordings that only these flights are linked to — what deleting the flights would leave behind.
/// Once the flights are gone, `flightlog_orphan_videos_delete` removes them by the names given here.
#[tauri::command(async)]
pub fn flightlog_delete_videos_info(
    flight_ids: Vec<i64>,
    db_path: Option<String>,
    video_dir: Option<String>,
) -> Result<video_files::VideoSet, String> {
    let conn = open_db(&db_path.unwrap_or_default())?;
    let root = crate::commands::video::record_dir(video_dir.as_deref());
    let files = video_files::files_of_only(&conn, &flight_ids, &root).map_err(|e| format!("Database error: {e}"))?;
    Ok(video_files::set_of(&root, &files))
}

fn orphan_recordings(
    db_path: Option<String>,
    video_dir: Option<String>,
    only: Option<&[String]>,
    native_rtsp: &crate::video::rtsp_native::NativeRtsp,
) -> Result<(std::path::PathBuf, Vec<std::path::PathBuf>), String> {
    let custom = db_path.unwrap_or_default();
    let conn = open_db(&custom)?;
    let root = crate::commands::video::record_dir(video_dir.as_deref());
    let mut keep = crate::flightlog::video_link::waiting_uids(&db::resolve_db_path(&custom, portable_mode()))
        .ok_or("The list of recordings that wait for their flight cannot be read — nothing is removed")?;
    let recorder = native_rtsp.recorder();
    keep.extend(recorder.pending_uids());
    // The status keeps the last file's name after the recording has stopped.
    let status = recorder.status();
    let busy = status.file.filter(|_| status.recording).map(std::path::PathBuf::from);
    let files = video_files::orphans(&conn, &root, &keep, busy.as_deref(), only).map_err(|e| format!("Database error: {e}"))?;
    Ok((root, files))
}

/// Kite's recordings in the video folder that no flight of this database is linked to.
#[tauri::command(async)]
pub fn flightlog_orphan_videos_info(
    db_path: Option<String>,
    video_dir: Option<String>,
    native_rtsp: tauri::State<'_, crate::video::rtsp_native::NativeRtsp>,
) -> Result<video_files::VideoSet, String> {
    let (root, files) = orphan_recordings(db_path, video_dir, None, &native_rtsp)?;
    Ok(video_files::set_of(&root, &files))
}

/// Remove the recordings in `names` (as an info call listed them) that are unlinked NOW: one that found
/// its flight since stays, and nothing the user was not shown goes.
#[tauri::command(async)]
pub fn flightlog_orphan_videos_delete(
    names: Vec<String>,
    db_path: Option<String>,
    video_dir: Option<String>,
    native_rtsp: tauri::State<'_, crate::video::rtsp_native::NativeRtsp>,
) -> Result<video_files::VideoSet, String> {
    let (root, files) = orphan_recordings(db_path, video_dir, Some(&names), &native_rtsp)?;
    Ok(remove_recordings(&root, &files))
}

#[tauri::command]
pub fn flightlog_kflight_list(file_path: String) -> Result<Vec<FlightSummary>, String> {
    exchange::list_flights_in_file(std::path::Path::new(&file_path))
}

#[tauri::command]
pub fn flightlog_kflight_get(
    file_path: String,
    flight_id: i64,
) -> Result<Option<Flight>, String> {
    exchange::get_flight_from_file(std::path::Path::new(&file_path), flight_id)
}

#[tauri::command]
pub fn flightlog_kflight_track(
    file_path: String,
    flight_id: i64,
) -> Result<Vec<TelemetryRecord>, String> {
    exchange::get_track_from_file(std::path::Path::new(&file_path), flight_id)
}

use crate::flightlog::ardupilot;
use serde::Serialize;

/// Inventory the FMT records of an ArduPilot .bin — what data is there before a full import.
#[tauri::command(async)]
pub fn flightlog_probe_ardupilot(file_path: String) -> Result<Vec<ArdupilotMsgTypeInfo>, String> {
    let data = crate::user_file::with_picked_file(&file_path, |p| {
        std::fs::read(p).map_err(|e| format!("Failed to read file '{}': {}", file_path, e))
    })?;

    let defs = ardupilot::probe_message_types(&data);
    let result = defs
        .into_iter()
        .map(|d| ArdupilotMsgTypeInfo {
            type_id: d.type_id,
            name: d.name,
            format: d.format,
            columns: d.columns,
        })
        .collect();
    Ok(result)
}

#[derive(Debug, Clone, Serialize)]
pub struct ArdupilotMsgTypeInfo {
    pub type_id: u8,
    pub name: String,
    pub format: String,
    pub columns: Vec<String>,
}

/// Decode an ArduPilot .bin into a normalized CSV at `out_csv_path`; returns a summary for verification.
#[tauri::command(async)]
pub fn flightlog_decode_ardupilot_csv(
    file_path: String,
    out_csv_path: String,
) -> Result<ArdupilotDecodeStats, String> {
    let data = crate::user_file::with_picked_file(&file_path, |p| {
        std::fs::read(p).map_err(|e| format!("Failed to read file '{}': {}", file_path, e))
    })?;

    let stats = ardupilot::decode_to_normalized_csv(&data, std::path::Path::new(&out_csv_path))?;

    Ok(ArdupilotDecodeStats {
        total_records: stats.total_records,
        gps_rows: stats.gps_rows,
        vehicle_type: stats.vehicle_type,
        fw_version: stats.fw_version,
        first_fix_time: stats.first_fix_time.map(|t| t.to_rfc3339()),
        last_fix_time: stats.last_fix_time.map(|t| t.to_rfc3339()),
        arm_count: stats.arm_count,
        disarm_count: stats.disarm_count,
        message_type_counts: stats.message_type_counts,
    })
}

#[derive(Debug, Clone, Serialize)]
pub struct ArdupilotDecodeStats {
    pub total_records: usize,
    pub gps_rows: usize,
    pub vehicle_type: Option<String>,
    pub fw_version: Option<String>,
    pub first_fix_time: Option<String>,
    pub last_fix_time: Option<String>,
    pub arm_count: usize,
    pub disarm_count: usize,
    pub message_type_counts: std::collections::HashMap<String, usize>,
}

/// Import an ArduPilot DataFlash .bin; emits `flightlog-import-progress`.
#[tauri::command]
pub async fn flightlog_import_ardupilot(
    file_path: String,
    db_path: Option<String>,
    force_import: bool,
    lang: Option<String>,
    app_handle: tauri::AppHandle,
) -> Result<BlackboxImportStatus, String> {
    let db_path = db_path.unwrap_or_default();
    let db_path_for_import = db_path.clone();

    let result = tauri::async_runtime::spawn_blocking(move || {
        let emit_progress = |progress: u8, stage: &str, message: &str| {
            let _ = app_handle.emit(
                "flightlog-import-progress",
                BlackboxImportProgress {
                    stage: stage.to_string(),
                    progress,
                    message: message.to_string(),
                },
            );
        };

        emit_progress(0, "start", "Preparing ArduPilot import...");
        let conn = open_db(&db_path_for_import)?;
        with_import_file(&file_path, |p| {
            let status = ardupilot::import_ardupilot_log_with_progress(&conn, p, force_import, emit_progress)?;
            name_scratch_note(&conn, &status, p, &file_path);
            Ok(status)
        })
    })
    .await
    .map_err(|e| format!("ArduPilot import task failed: {}", e))??;

    if let BlackboxImportStatus::Success { flight_id, rows_imported } = &result {
        let conn = open_db(&db_path)?;
        if let Some(flight) = db::get_flight(&conn, *flight_id)
            .map_err(|e| format!("Query error: {}", e))?
        {
            if flight.location_name.as_deref().unwrap_or("").trim().is_empty() {
                if let (Some(lat), Some(lon)) = (flight.start_lat, flight.start_lon) {
                    if let Some(name) = crate::flightlog::geocode::flight_location(
                        lat, lon,
                        lang.as_deref().unwrap_or("en"),
                    ).await {
                        conn.execute(
                            "UPDATE flights SET location_name = ?1 WHERE id = ?2",
                            rusqlite::params![name, flight_id],
                        )
                        .map_err(|e| format!("Update error: {}", e))?;
                    }
                }
            }

            // Check if a linkable live flight exists (same craft ±60s, or — for craft-name-less
            // telemetry recordings — a near-identical duration within the window)
            if let Ok(Some(linkable)) = db::find_linkable_live_flight(&conn, &flight.craft_name, flight.start_time, flight.duration_sec.unwrap_or(0)) {
                eprintln!("[LINK-AUTO] Found linkable live flight {} for ArduPilot import {}", linkable.id, flight_id);
                return Ok(BlackboxImportStatus::SuccessLinkable {
                    flight_id: *flight_id,
                    rows_imported: *rows_imported,
                    linkable_flight_id: linkable.id,
                });
            }
        }
    }

    Ok(result)
}

#[tauri::command]
pub async fn flightlog_import_ulog(
    file_path: String,
    db_path: Option<String>,
    force_import: bool,
    lang: Option<String>,
    app_handle: tauri::AppHandle,
) -> Result<BlackboxImportStatus, String> {
    let db_path = db_path.unwrap_or_default();
    let db_path_for_import = db_path.clone();

    let result = tauri::async_runtime::spawn_blocking(move || {
        let emit_progress = |progress: u8, stage: &str, message: &str| {
            let _ = app_handle.emit(
                "flightlog-import-progress",
                BlackboxImportProgress {
                    stage: stage.to_string(),
                    progress,
                    message: message.to_string(),
                },
            );
        };

        emit_progress(0, "start", "Preparing PX4 ULog import...");
        let conn = open_db(&db_path_for_import)?;
        with_import_file(&file_path, |p| {
            let status =
                crate::flightlog::ulog::import_ulog_log_with_progress(&conn, p, force_import, emit_progress)?;
            name_scratch_note(&conn, &status, p, &file_path);
            Ok(status)
        })
    })
    .await
    .map_err(|e| format!("ULog import task failed: {}", e))??;

    // Same post-processing as the ArduPilot import: geocode + offer linking against a live recording.
    if let BlackboxImportStatus::Success { flight_id, rows_imported } = &result {
        let conn = open_db(&db_path)?;
        if let Some(flight) = db::get_flight(&conn, *flight_id)
            .map_err(|e| format!("Query error: {}", e))?
        {
            if flight.location_name.as_deref().unwrap_or("").trim().is_empty() {
                if let (Some(lat), Some(lon)) = (flight.start_lat, flight.start_lon) {
                    if let Some(name) = crate::flightlog::geocode::flight_location(
                        lat, lon,
                        lang.as_deref().unwrap_or("en"),
                    ).await {
                        conn.execute(
                            "UPDATE flights SET location_name = ?1 WHERE id = ?2",
                            rusqlite::params![name, flight_id],
                        )
                        .map_err(|e| format!("Update error: {}", e))?;
                    }
                }
            }

            if let Ok(Some(linkable)) = db::find_linkable_live_flight(&conn, &flight.craft_name, flight.start_time, flight.duration_sec.unwrap_or(0)) {
                log::info!("[LINK-AUTO] Found linkable live flight {} for ULog import {}", linkable.id, flight_id);
                return Ok(BlackboxImportStatus::SuccessLinkable {
                    flight_id: *flight_id,
                    rows_imported: *rows_imported,
                    linkable_flight_id: linkable.id,
                });
            }
        }
    }

    Ok(result)
}

/// Link two flights (live recording ↔ blackbox import): each points at the other, source becomes "both".
#[tauri::command]
pub fn flightlog_link_flights(
    flight_a: i64,
    flight_b: i64,
    db_path: Option<String>,
) -> Result<(), String> {
    let conn = open_db(&db_path.unwrap_or_default())?;
    db::link_flights(&conn, flight_a, flight_b).map_err(|e| format!("Link error: {}", e))
}

/// Remove the link between two flights. Resets source to "live" or "blackbox".
#[tauri::command]
pub fn flightlog_unlink_flight(
    flight_id: i64,
    db_path: Option<String>,
) -> Result<(), String> {
    let conn = open_db(&db_path.unwrap_or_default())?;
    db::unlink_flight(&conn, flight_id).map_err(|e| format!("Unlink error: {}", e))
}

/// Find a live flight that could be auto-linked to a blackbox import.
#[tauri::command]
pub fn flightlog_find_linkable(
    craft_name: String,
    start_time: String,
    duration_sec: i64,
    db_path: Option<String>,
) -> Result<Option<FlightSummary>, String> {
    let conn = open_db(&db_path.unwrap_or_default())?;
    let dt = chrono::DateTime::parse_from_rfc3339(&start_time)
        .map(|t| t.with_timezone(&chrono::Utc))
        .map_err(|e| format!("Invalid timestamp: {}", e))?;
    db::find_linkable_live_flight(&conn, &craft_name, dt, duration_sec)
        .map_err(|e| format!("Query error: {}", e))
}

// ── Deferred-commit: resolve the pending live-recording session (ADR-041) ──────────────

/// Commit the pending live-recording session into the main DB (the End-Flight dialog's **Save**) and
/// return the new flight id. `vehicle_id` picks that vehicle's session (else the only one pending). A
/// failed commit puts the session back (Save can be retried) and keeps its temp file protected.
#[tauri::command]
pub fn flightlog_commit_pending_session(
    vehicle_id: Option<String>,
    state: tauri::State<'_, crate::state::AppState>,
) -> Result<i64, String> {
    commit_pending_in(&state, vehicle_id.as_deref())
}

/// `flightlog_commit_pending_session` on the plain app state (testable without a Tauri runtime).
fn commit_pending_in(state: &crate::state::AppState, vehicle_id: Option<&str>) -> Result<i64, String> {
    let (key, session) = state
        .sessions
        .take_pending_keyed(vehicle_id)?
        .ok_or_else(|| "No pending recording session to commit".to_string())?;
    let result = state.sessions.commit_protected(&session);
    if let Err(e) = &result {
        log::error!("Save failed — recording {} kept: {}", session.temp_path.display(), e);
        state.sessions.restore_failed_pending(&key, session);
    }
    result
}

/// Discard the pending live-recording session (the End-Flight dialog's **Discard Recording**) —
/// the temp file is deleted and nothing reaches the main DB. `vehicle_id` as for the commit.
#[tauri::command]
pub fn flightlog_discard_pending_session(
    vehicle_id: Option<String>,
    state: tauri::State<'_, crate::state::AppState>,
) -> Result<(), String> {
    let session = state.sessions.take_pending(vehicle_id.as_deref())?;
    if let Some(session) = session {
        let dir = session.temp_path.parent().map(|p| p.to_path_buf());
        crate::flightlog::recorder::discard_pending_session(session);
        // Discard means "no temp log left": sweep any straggler from an earlier crash as well.
        if let Some(dir) = dir {
            let swept = db::sweep_temp_sessions(&dir, &protected_temp_paths(&state));
            if swept > 0 {
                log::info!("Discard: swept {} leftover temp session(s)", swept);
            }
        }
    }
    Ok(())
}

/// Continue-on-reconnect (ADR-042): move the pending session into the resume queue for the next
/// connection's recorder. Returns whether a session was queued.
#[tauri::command]
pub fn flightlog_continue_pending_session(
    vehicle_id: Option<String>,
    state: tauri::State<'_, crate::state::AppState>,
) -> Result<bool, String> {
    let key = vehicle_id.clone();
    let Some(session) = state.sessions.take_pending(vehicle_id.as_deref())? else {
        return Ok(false);
    };
    let key = key.unwrap_or_else(|| session.temp_path.to_string_lossy().to_string());
    state.sessions.put_resume(key, session)?;
    Ok(true)
}

// ── Recovery of an orphan temp session left by a crash/close (ADR-042) ──────────────────

/// Summary of an orphan temp `.ktmp` for the recovery prompt.
#[derive(serde::Serialize)]
pub struct OrphanInfo {
    pub temp_path: String,
    pub craft_name: String,
    pub start_time: String,
    pub duration_sec: i64,
    pub sample_count: i64,
}

fn resolve_main_db_path(custom: &str) -> std::path::PathBuf {
    let portable = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|p| p.join(".portable").exists()))
        .unwrap_or(false);
    db::resolve_db_path(custom, portable)
}

/// Where orphan sessions can lie: the app's own sessions folder, and the one next to a user-chosen
/// database, where Kite up to 2.0-b1 kept them.
fn orphan_session_dirs(custom: &str) -> Vec<std::path::PathBuf> {
    let mut dirs = vec![db::sessions_dir(portable_mode())];
    let legacy = resolve_main_db_path(custom).parent().unwrap_or(std::path::Path::new(".")).join("sessions");
    if !dirs.contains(&legacy) {
        dirs.push(legacy);
    }
    dirs
}

// ── Hi-res replay cache (Dev-Docs active/HIRES_REPLAY.md) ────────────────────────────────

/// The app's own data folder: work files stay here whatever database folder is chosen — the space
/// comes back, and the profile drive is normally the fast one (hi-res scrubbing reads the cache).
pub(crate) fn app_data_dir() -> std::path::PathBuf {
    resolve_main_db_path("").parent().unwrap_or(std::path::Path::new(".")).to_path_buf()
}

/// Cache files are named by flight id, so the scratch store's flights get a cache folder of their own.
fn hires_cache_dir(custom: &str) -> std::path::PathBuf {
    let scratch = scratch_dir();
    if std::path::Path::new(custom) == scratch { scratch } else { app_data_dir() }.join("hires-cache")
}

/// Gates the HI-RES toggle in the replay player and feeds the parse popup's size estimate.
#[derive(serde::Serialize)]
pub struct HiresInfo {
    /// An archived original log exists (partner fallback included) and its format is parseable.
    pub available: bool,
    pub filename: Option<String>,
    /// Size of the archived original (the cache will be roughly 5–6× this).
    pub blob_size_bytes: Option<i64>,
    /// A cache file from an earlier toggle already exists → re-enabling skips the parse.
    pub cache_path: Option<String>,
}

#[tauri::command]
pub fn flightlog_hires_info(flight_id: i64, db_path: Option<String>) -> Result<HiresInfo, String> {
    let custom = db_path.unwrap_or_default();
    let conn = open_db(&custom)?;
    let info = db::blackbox_file_info(&conn, flight_id).map_err(|e| format!("Query error: {}", e))?;
    match info {
        Some((filename, size)) if crate::flightlog::hires::supported_extension(&filename) => {
            let cache = crate::flightlog::hires::cache_path_for(&hires_cache_dir(&custom), flight_id);
            Ok(HiresInfo {
                available: true,
                filename: Some(filename),
                blob_size_bytes: Some(size),
                cache_path: cache.exists().then(|| cache.to_string_lossy().to_string()),
            })
        }
        _ => Ok(HiresInfo { available: false, filename: None, blob_size_bytes: None, cache_path: None }),
    }
}

/// Re-parse the flight's archived log at full rate into the per-flight cache DB. Emits
/// `flightlog-hires-progress` (own event — a hi-res parse must not fight the import bar).
#[tauri::command]
pub async fn flightlog_hires_parse(
    flight_id: i64,
    db_path: Option<String>,
    app_handle: tauri::AppHandle,
) -> Result<crate::flightlog::hires::HiresParseOutcome, String> {
    let custom = db_path.unwrap_or_default();
    tauri::async_runtime::spawn_blocking(move || {
        let emit_progress = |progress: u8, stage: &str, message: &str| {
            let _ = app_handle.emit(
                "flightlog-hires-progress",
                BlackboxImportProgress {
                    stage: stage.to_string(),
                    progress,
                    message: message.to_string(),
                },
            );
        };
        let conn = open_db(&custom)?;
        crate::flightlog::hires::parse_to_cache(&conn, flight_id, &hires_cache_dir(&custom), emit_progress)
    })
    .await
    .map_err(|e| format!("Hi-res parse task failed: {}", e))?
}

/// Latest hi-res row at or before `timestamp_ms` — the per-tick value source while HI-RES is on.
/// `None` before the first row (the player falls back to the 10 Hz sample).
#[tauri::command]
pub fn flightlog_hires_sample(
    cache_path: String,
    timestamp_ms: i64,
) -> Result<Option<TelemetryRecord>, String> {
    let conn = rusqlite::Connection::open_with_flags(
        std::path::Path::new(&cache_path),
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )
    .map_err(|e| format!("Cannot open hi-res cache: {}", e))?;
    db::get_hires_sample(&conn, timestamp_ms).map_err(|e| format!("Hi-res sample error: {}", e))
}

/// Delete a flight's hi-res cache (flight deselected / player closed). Toggling HI-RES off keeps it.
#[tauri::command]
pub fn flightlog_hires_drop(flight_id: i64, db_path: Option<String>) {
    let cache = crate::flightlog::hires::cache_path_for(
        &hires_cache_dir(&db_path.unwrap_or_default()),
        flight_id,
    );
    db::remove_temp_session(&cache);
}

/// Wipe the hi-res cache (app start, database folder changed): every cache is reproducible on demand,
/// and its files are named by flight id only. Also clears the work folders Kite up to 2.0-b1 kept
/// next to a user-chosen database.
#[tauri::command]
pub fn flightlog_hires_cleanup(db_path: Option<String>) {
    crate::flightlog::hires::cleanup_cache_dir(&app_data_dir().join("hires-cache"));
    let db_dir = resolve_main_db_path(&db_path.unwrap_or_default());
    let db_dir = db_dir.parent().unwrap_or(std::path::Path::new("."));
    if db_dir != app_data_dir() {
        crate::flightlog::hires::remove_cache_dir(&db_dir.join("hires-cache"));
        let _ = std::fs::remove_dir_all(db_dir.join("scratch"));
    }
}

// ── Scratch store: open a log WITHOUT importing it (Dev-Docs active/OPEN_LOG_WITHOUT_IMPORT.md) ──
// A throwaway flight DB under `<app data>/scratch/`, wiped before each open, on close and at app start.

fn scratch_dir() -> std::path::PathBuf {
    let dir = app_data_dir().join("scratch");
    // Every caller of the scratch store gets its directory from here, so this is where it is kept out
    // of the free-page reclaim (throwaway data; on Windows the wipe fails while a reclaim holds the file).
    db::exclude_from_reclaim(&dir);
    dir
}

/// The scratch directory to pass as `db_path` for an opened (not imported) log.
#[tauri::command]
pub fn flightlog_scratch_dir() -> String {
    scratch_dir().to_string_lossy().to_string()
}

/// Delete the scratch directory (flight DB, its hires cache, everything).
#[tauri::command]
pub fn flightlog_scratch_clear() {
    let dir = scratch_dir();
    if dir.exists() {
        if let Err(e) = std::fs::remove_dir_all(&dir) {
            log::warn!("Failed to clear scratch dir {}: {}", dir.display(), e);
        }
    }
}

/// Temp sessions that belong to a live workflow in this process — being recorded, pending, continued,
/// group members, or a failed commit kept for the next start. The orphan scan and the discard sweeps
/// must never touch these.
fn protected_temp_paths(state: &crate::state::AppState) -> Vec<std::path::PathBuf> {
    state.sessions.protected_paths()
}

/// An empty temp session younger than this is not a leftover: a previous instance may still be
/// shutting down and filling it.
const EMPTY_TEMP_GRACE: std::time::Duration = std::time::Duration::from_secs(60);

/// Scan the sessions folders for an orphan `.ktmp` left by a crash/close: sessions live in this
/// process are skipped, stale empty ones deleted in passing, the newest non-empty one returned.
#[tauri::command]
pub fn flightlog_scan_orphan_sessions(
    db_path: Option<String>,
    state: tauri::State<'_, crate::state::AppState>,
) -> Result<Option<OrphanInfo>, String> {
    let dirs = orphan_session_dirs(&db_path.unwrap_or_default());
    let keep = protected_temp_paths(&state);
    let mut candidates = 0usize;
    let mut best: Option<OrphanInfo> = None;
    // A folder that does not exist yet has nothing to recover.
    for entry in dirs.iter().filter_map(|dir| std::fs::read_dir(dir).ok()).flatten().flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("ktmp") || keep.contains(&path) {
            continue;
        }
        candidates += 1;
        let conn = match db::open_temp_session(&path) {
            Ok(c) => c,
            Err(e) => {
                log::warn!("Orphan scan: cannot open {}: {} — left alone", path.display(), e);
                continue;
            }
        };
        // A read failure is not "empty": never delete what could not be inspected.
        let count = match db::temp_session_row_count(&conn) {
            Ok(c) => c,
            Err(e) => {
                log::warn!("Orphan scan: cannot read {}: {} — left alone", path.display(), e);
                continue;
            }
        };
        if count == 0 {
            drop(conn);
            let age = entry.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok());
            match age {
                Some(a) if a < EMPTY_TEMP_GRACE => log::info!(
                    "Orphan scan: {} is empty but only {}s old — left alone (another instance may still be writing it)",
                    path.display(), a.as_secs(),
                ),
                _ => {
                    log::info!("Orphan scan: removing empty temp session {}", path.display());
                    db::remove_temp_session(&path);
                }
            }
            continue;
        }
        let meta = db::read_session_meta(&conn).ok().flatten();
        let max_ts: i64 = conn
            .query_row("SELECT COALESCE(MAX(timestamp_ms), 0) FROM telemetry_records", [], |r| r.get(0))
            .unwrap_or(0);
        let (craft_name, start_time) = match meta {
            Some(m) => (m.craft_name, m.start_time),
            None => (String::new(), String::new()),
        };
        let info = OrphanInfo {
            temp_path: path.to_string_lossy().to_string(),
            craft_name,
            start_time,
            duration_sec: max_ts / 1000,
            sample_count: count,
        };
        // Keep the newest by start_time (RFC3339 sorts lexicographically).
        best = match best {
            Some(b) if b.start_time >= info.start_time => Some(b),
            _ => Some(info),
        };
    }
    match &best {
        Some(b) => log::info!(
            "Orphan scan: {} candidate(s), offering {} ({} samples)",
            candidates, b.temp_path, b.sample_count,
        ),
        None => log::debug!("Orphan scan: nothing to recover in {:?}", dirs),
    }
    Ok(best)
}

/// Recovery prompt → **Discard**: delete the orphan AND every other leftover in the sessions dir (live
/// sessions excepted), so stragglers cannot come back one per launch.
#[tauri::command]
pub fn flightlog_recover_discard(
    temp_path: String,
    state: tauri::State<'_, crate::state::AppState>,
) -> Result<(), String> {
    let path = std::path::PathBuf::from(&temp_path);
    db::remove_temp_session(&path);
    let swept = path
        .parent()
        .map(|dir| db::sweep_temp_sessions(dir, &protected_temp_paths(&state)))
        .unwrap_or(0);
    log::info!(
        "Recovery: discarded {} and swept {} further leftover temp session(s)",
        path.display(), swept,
    );
    Ok(())
}

/// Recovery prompt → **Save Incomplete**: commit the orphan (`end_time` = last sample) and return the
/// new flight id. On failure the temp file is kept for the next start.
#[tauri::command]
pub fn flightlog_recover_save_incomplete(
    temp_path: String,
    db_path: Option<String>,
    state: tauri::State<'_, crate::state::AppState>,
) -> Result<i64, String> {
    let path = std::path::PathBuf::from(&temp_path);
    let main_db = resolve_main_db_path(&db_path.unwrap_or_default());
    let result = crate::flightlog::recorder::summarize_temp_session(
        path.clone(),
        main_db,
        &crate::flightlog::recorder::SystemClock,
    )
    .and_then(|(session, _count)| crate::flightlog::recorder::commit_pending_session(&session));
    if let Err(e) = &result {
        log::error!("Recovery: saving {} failed — kept for the next start: {}", path.display(), e);
        state.sessions.keep_path(&path);
    }
    result
}

/// Recovery prompt → **Continue on Reconnect**: load the orphan into the resume queue; the
/// next connection's recorder resumes it (armed) or finalizes it (disarmed) on its first poll.
#[tauri::command]
pub fn flightlog_recover_continue(
    temp_path: String,
    db_path: Option<String>,
    state: tauri::State<'_, crate::state::AppState>,
) -> Result<(), String> {
    let main_db = resolve_main_db_path(&db_path.unwrap_or_default());
    let (session, _count) = crate::flightlog::recorder::summarize_temp_session(
        std::path::PathBuf::from(&temp_path),
        main_db,
        &crate::flightlog::recorder::SystemClock,
    )?;
    // A recovered orphan belongs to no connected vehicle yet — queued under its own path.
    state.sessions.put_resume(temp_path, session)
}

/// The videos attached to a flight, for the flight details. A file that was renamed or moved below the
/// video folder is found by its id and linked again.
#[tauri::command(async)]
pub fn flightlog_flight_videos(
    flight_id: i64,
    db_path: Option<String>,
    video_dir: Option<String>,
) -> Result<Vec<crate::flightlog::video_link::FlightVideo>, String> {
    let conn = open_db(&db_path.unwrap_or_default())?;
    let root = crate::commands::video::record_dir(video_dir.as_deref());
    crate::flightlog::video_link::list_for_flight(&conn, flight_id, &root).map_err(|e| format!("Database error: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Without a recording a compact may start, and the refusal text carries the marker the frontend
    /// matches. The refusing side is covered in `recorder::tests::has_live_session_follows_every_recorder`.
    #[test]
    fn compact_allowed_without_recording_and_refusal_has_marker() {
        let state = crate::state::AppState::new();
        assert!(compact_refusal(&state).is_ok());
        assert!(COMPACT_RECORDING_ERROR.starts_with("compact-recording:"));
    }

    /// A temp session whose commit failed in this run is protected: the discard sweep keeps it.
    #[test]
    fn discard_sweep_keeps_a_session_whose_commit_failed() {
        let dir = std::env::temp_dir().join(format!("kite-kept-sweep-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (kept, straggler) = (dir.join("active_kept.ktmp"), dir.join("active_old.ktmp"));
        for p in [&kept, &straggler] {
            drop(db::open_temp_session(p).unwrap());
        }
        let state = crate::state::AppState::new();
        state.sessions.keep_path(&kept);

        assert_eq!(db::sweep_temp_sessions(&dir, &protected_temp_paths(&state)), 1);
        assert!(kept.exists(), "the unsaved recording must survive the sweep");
        assert!(!straggler.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A failed Save puts the session back into its vehicle's slot (another vehicle's pending session
    /// is untouched) and keeps its path protected; a retry against a reachable database commits it and
    /// empties the slot.
    #[test]
    fn failed_save_goes_back_into_the_vehicle_slot_and_a_retry_commits_it() {
        let dir = std::env::temp_dir().join(format!("kite-commit-retry-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let temp_path = dir.join("sessions").join("active_test.ktmp");
        {
            let conn = db::open_temp_session(&temp_path).unwrap();
            db::write_session_meta(
                &conn, &chrono::Utc::now(), "TestCraft", "INAV", "8.0.0", "TEST", 1, None, "MSP", None, None,
            )
            .unwrap();
            conn.execute_batch(
                "INSERT INTO telemetry_records (flight_id, timestamp_ms) VALUES (0, 0), (0, 100);",
            )
            .unwrap();
        }
        // The main DB's folder is a plain file: opening it fails on every OS.
        let blocker = dir.join("not-a-folder");
        std::fs::write(&blocker, b"x").unwrap();
        let summarize = |db: std::path::PathBuf| {
            crate::flightlog::recorder::summarize_temp_session(
                temp_path.clone(),
                db,
                &crate::flightlog::recorder::SystemClock,
            )
            .unwrap()
            .0
        };
        let state = crate::state::AppState::new();
        state.sessions.park_pending("L1:S1", summarize(blocker.join("flights.db")));
        // A second vehicle's pending session (never committed here: its file is not touched).
        let mut other = summarize(blocker.join("flights.db"));
        other.temp_path = dir.join("sessions").join("other.ktmp");
        state.sessions.park_pending("L2:S1", other);

        assert!(commit_pending_in(&state, Some("L1:S1")).is_err());
        assert!(temp_path.exists());
        assert!(protected_temp_paths(&state).contains(&temp_path));
        let back = state.sessions.take_pending_for("L1:S1").expect("the session is back in its vehicle's slot");
        assert_eq!(back.temp_path, temp_path);
        assert!(state.sessions.has_pending_for("L2:S1"), "the other vehicle's session is untouched");

        let mut back = back;
        back.db_path = dir.join("main").join("flights.db");
        state.sessions.park_pending("L1:S1", back);
        assert!(commit_pending_in(&state, Some("L1:S1")).is_ok());
        assert!(!state.sessions.has_pending_for("L1:S1"), "the slot is empty after the commit");
        assert!(!temp_path.exists());
        assert!(!protected_temp_paths(&state).contains(&temp_path), "released after the commit");
        assert!(
            commit_pending_in(&state, Some("L1:S1")).unwrap_err().contains("No pending recording session to commit"),
            "the frontend's nothing-to-save text is unchanged",
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn file_head_is_the_text_header_or_hex() {
        let dir = std::env::temp_dir().join(format!("kite-head-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let bbl = dir.join("a.bbl");
        std::fs::write(&bbl, b"H Product:Blackbox\nH Data version:2\n\x00\xd8\x13binary").unwrap();
        assert_eq!(super::file_head(&bbl).unwrap(), "H Product:Blackbox\nH Data version:2\n");
        let bin = dir.join("a.bin");
        std::fs::write(&bin, [0xa3u8, 0x95, 0x80]).unwrap();
        assert_eq!(super::file_head(&bin).unwrap(), "a3 95 80 (3 bytes read)");
        assert!(super::file_head(&dir.join("missing")).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
