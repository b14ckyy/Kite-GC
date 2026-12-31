// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// FC Config parameter commands (INAV, ArduPilot, PX4). Errors are short codes (`fc_params::ERR_*`, `rejected:<v>`,
// `incomplete:<n>`); a new read of the same kind or `fc_params_cancel` ends the running one.

use tauri::{AppHandle, Emitter, State};

use crate::fc_params::meta::{self, ParamMetaSet};
use crate::fc_params::{self, ParamBlock, ParamEntry, ParamValue, Progress, Run, Target};
use crate::state::AppState;
use crate::vehicle_registry::emitter::{FIELD_LINK, FIELD_VEHICLE};

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| format!("FC params worker failed: {e}"))?
}

#[tauri::command]
pub async fn fc_params_blocks(vehicle_id: Option<String>, state: State<'_, AppState>) -> Result<Vec<ParamBlock>, String> {
    let target = fc_params::resolve(&state, vehicle_id.as_deref())?;
    let run = Run::alongside_full();
    blocking(move || fc_params::blocks(&target, &run)).await
}

/// `block: None` = every parameter. Emits `fc-params-progress { done, total }` with the vehicle ids.
#[tauri::command]
pub async fn fc_params_read(
    vehicle_id: Option<String>,
    block: Option<String>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Vec<ParamEntry>, String> {
    let target = fc_params::resolve(&state, vehicle_id.as_deref())?;
    let run = Run::full();
    blocking(move || {
        let vehicle = target.vehicle();
        let mut progress = Progress::new(move |done, total| {
            let mut v = serde_json::json!({ "done": done, "total": total });
            v[FIELD_VEHICLE] = vehicle.to_key().into();
            v[FIELD_LINK] = vehicle.link.into();
            let _ = app.emit(fc_params::PROGRESS_EVENT, v);
        });
        let r = fc_params::read(&target, block.as_deref(), &run, &mut progress);
        if let Err(e) = &r {
            if e != fc_params::ERR_CANCELLED {
                log::warn!("FC params: read of {} failed: {}", block.as_deref().unwrap_or("all"), e);
            }
        }
        r
    })
    .await
}

/// Exactly these settings, in this order; names the FC does not know are left out.
#[tauri::command]
pub async fn fc_params_read_names(
    vehicle_id: Option<String>,
    names: Vec<String>,
    state: State<'_, AppState>,
) -> Result<Vec<ParamEntry>, String> {
    let target = fc_params::resolve(&state, vehicle_id.as_deref())?;
    let run = Run::names();
    blocking(move || fc_params::read_names(&target, &names, &run)).await
}

/// INAV: `count` settings from index `first` (cheap on the FC, unlike by name); others `unsupported`. Supersedes a
/// running read by names or range, like `fc_params_read_names`.
#[tauri::command]
pub async fn fc_params_read_range(
    vehicle_id: Option<String>,
    first: u32,
    count: u32,
    state: State<'_, AppState>,
) -> Result<Vec<ParamEntry>, String> {
    let target = fc_params::resolve(&state, vehicle_id.as_deref())?;
    let run = Run::names();
    blocking(move || fc_params::read_range(&target, first, count, &run)).await
}

#[tauri::command]
pub fn fc_params_cancel() {
    fc_params::cancel_all();
}

/// The value the FC holds after the write.
#[tauri::command]
pub async fn fc_params_write(
    vehicle_id: Option<String>,
    name: String,
    value: ParamValue,
    state: State<'_, AppState>,
) -> Result<ParamValue, String> {
    let target: Target = fc_params::resolve(&state, vehicle_id.as_deref())?;
    blocking(move || {
        let r = fc_params::write(&target, &name, &value);
        if let Err(e) = &r {
            log::warn!("FC params: write {} = {} failed: {}", name, value, e);
        }
        r
    })
    .await
}

/// Descriptions and limits for the FC's firmware: the cached set, or (`refresh`, or none cached) a fresh fetch.
/// Errors: `offline`, `not_found`, `not_connected`, `unsupported`, `parse`, `cancelled` (PX4 download, `fc_params_cancel`).
#[tauri::command]
pub async fn fc_params_meta(vehicle_id: Option<String>, refresh: bool, state: State<'_, AppState>) -> Result<ParamMetaSet, String> {
    let req = meta::request_for(&state, vehicle_id.as_deref())?;
    meta::get(req, refresh).await
}

/// INAV: EEPROM write (refused while armed). ArduPilot / PX4 store every write by themselves.
#[tauri::command]
pub async fn fc_params_save(vehicle_id: Option<String>, state: State<'_, AppState>) -> Result<(), String> {
    let target = fc_params::resolve(&state, vehicle_id.as_deref())?;
    blocking(move || fc_params::save(&target)).await
}
