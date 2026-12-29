// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

//! Custom map layer commands (KML / KMZ). File and parse work runs on a blocking thread; every change
//! is announced as `map-layers-changed` with the layer id (`MapLayers::set_notify`, wired in `lib.rs`).

use std::sync::Arc;

use tauri::State;

use crate::map_layers::{LayerInfo, LayerShapes, MapLayers};

type Layers<'a> = State<'a, Arc<MapLayers>>;

async fn blocking<T: Send + 'static>(
    layers: &Layers<'_>,
    f: impl FnOnce(&MapLayers) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    let layers = layers.inner().clone();
    tauri::async_runtime::spawn_blocking(move || f(&layers))
        .await
        .map_err(|e| format!("map layers task failed: {e}"))?
}

#[tauri::command]
pub async fn map_layers_list(layers: Layers<'_>) -> Result<Vec<LayerInfo>, String> {
    blocking(&layers, |l| l.list()).await
}

#[tauri::command]
pub async fn map_layers_import(src: String, layers: Layers<'_>) -> Result<LayerInfo, String> {
    blocking(&layers, move |l| l.import(&src)).await
}

#[tauri::command]
pub async fn map_layers_delete(id: String, layers: Layers<'_>) -> Result<(), String> {
    blocking(&layers, move |l| l.delete(&id)).await
}

#[tauri::command]
pub async fn map_layers_set_visible(
    id: String,
    group: Option<u32>,
    d2: bool,
    d3: bool,
    layers: Layers<'_>,
) -> Result<(), String> {
    blocking(&layers, move |l| l.set_visible(&id, group, d2, d3)).await
}

/// `add` combines the file with what the temporary layer holds; missing = replace.
#[tauri::command]
pub async fn map_layers_open_temp(src: String, add: Option<bool>, layers: Layers<'_>) -> Result<LayerInfo, String> {
    blocking(&layers, move |l| l.open_temp(&src, add.unwrap_or(false))).await
}

#[derive(serde::Serialize)]
pub struct FlightLayer {
    pub layer: LayerInfo,
    /// `[west, south, east, north]` of this flight's layer alone (track and mission), for the maps to frame.
    pub bounds: Option<[f64; 4]>,
}

/// A logbook flight's track, as the file export builds it, into the temporary layer.
#[tauri::command]
pub async fn map_layers_flight_temp(
    flight_id: i64,
    db_path: Option<String>,
    add: bool,
    kml: Option<crate::flightlog::track_kml::KmlExtras>,
    layers: Layers<'_>,
    terrain: State<'_, crate::terrain::TerrainProvider>,
) -> Result<FlightLayer, String> {
    use crate::commands::flightlog::{kml_ground, load_export_track};
    let (flight, track, alt_relative, launch_ground) = load_export_track(flight_id, db_path, &terrain).await?;
    let ground = kml_ground(&track, alt_relative, launch_ground, &terrain).await;
    let extras = kml.unwrap_or_default();
    blocking(&layers, move |l| {
        let kml = crate::flightlog::track_export::track_kml(&flight, &track, alt_relative, launch_ground, &extras, &ground)?;
        let doc = crate::map_layers::parse("track.kml", kml.as_bytes()).map_err(|e| e.to_string())?;
        // The Track folder needs two fixes; a linked mission alone is no track.
        if !doc.folders.iter().any(|f| f.name == "Track") {
            return Err("No valid GPS data in this flight.".to_string());
        }
        let bounds = doc.bounds;
        Ok(FlightLayer { layer: l.open_temp_track(doc, add)?, bounds })
    })
    .await
}

/// Async like the rest: the state lock can be held by a running import's file write.
#[tauri::command]
pub async fn map_layers_clear_temp(layers: Layers<'_>) -> Result<(), String> {
    blocking(&layers, |l| {
        l.clear_temp();
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn map_layers_shapes(id: String, view: String, layers: Layers<'_>) -> Result<LayerShapes, String> {
    blocking(&layers, move |l| l.shapes(&id, &view)).await
}

/// One embedded icon's raw bytes.
#[tauri::command]
pub async fn map_layers_icon(id: String, index: u32, layers: Layers<'_>) -> Result<tauri::ipc::Response, String> {
    blocking(&layers, move |l| l.icon(&id, index).map(tauri::ipc::Response::new)).await
}
