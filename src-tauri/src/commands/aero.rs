// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// Airspace Manager (aeronautical data) commands: per-country load + filter, cache stats and clear.

use std::sync::atomic::Ordering;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::aero::{self, cache, country, now_ms, AeroCacheStats, AeroData, AeroIssue, AeroProgress, Layer};
use crate::state::AppState;

#[derive(Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct AeroFetchResult {
    pub data: AeroData,
    /// Countries the data was taken from.
    pub countries: Vec<String>,
    pub issue: Option<AeroIssue>,
}

/// Aero layers around the reference and an optional second centre (the union). Served from RAM when every
/// country layer is fresh; otherwise loads (disk, then OpenAIP) one call at a time and reports progress as
/// `aero-progress`.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn aero_fetch(
    provider: String,
    api_key: String,
    lat: f64,
    lon: f64,
    radius_km: f64,
    layers: Vec<String>,
    extra_lat: Option<f64>,
    extra_lon: Option<f64>,
    app: AppHandle,
) -> Result<AeroFetchResult, String> {
    let mut wanted: Vec<Layer> = Vec::new();
    for l in layers.iter().filter_map(|k| Layer::from_key(k)) {
        if !wanted.contains(&l) {
            wanted.push(l);
        }
    }
    if provider == "none" || provider.is_empty() || wanted.is_empty() {
        return Ok(AeroFetchResult::default());
    }
    if provider != "openaip" {
        return Err(format!("unknown aero provider: {provider}"));
    }
    // A 2D map panned around the world hands over longitudes beyond ±180.
    let wrap = |lon: f64| (lon + 180.0).rem_euclid(360.0) - 180.0;
    let mut centres = vec![(lat, wrap(lon))];
    if let (Some(elat), Some(elon)) = (extra_lat, extra_lon) {
        centres.push((elat, wrap(elon)));
    }
    let probe = centres.clone();
    // The timezone finder is built on first use, which takes a moment.
    let (countries, off_coast) = tauri::async_runtime::spawn_blocking(move || {
        country::countries_near_any(&probe, country::NEIGHBOUR_RADIUS_KM)
    })
    .await
    .map_err(|e| e.to_string())?;
    let state = app.state::<AppState>();
    let store = &state.aero;
    // Off the coast: nothing to load, but airspaces of countries loaded earlier still reach out there.
    if countries.is_empty() {
        let ram = store.ram.lock().map_err(|e| e.to_string())?;
        let countries = ram.countries();
        let data = ram.filter(&countries, &wanted, &centres, radius_km);
        return Ok(AeroFetchResult { data, countries, issue: Some(AeroIssue::NoCountry) });
    }
    let ready = store.ram.lock().map_err(|e| e.to_string())?.all_fresh(&countries, &wanted, now_ms());
    let issue = if ready {
        None
    } else {
        aero::load(store, cache::default_dir(), &api_key, &countries, &wanted, |p: AeroProgress| {
            let _ = app.emit("aero-progress", p);
        })
        .await
    };
    let ram = store.ram.lock().map_err(|e| e.to_string())?;
    let mut countries = countries;
    // A centre off the coast also sees the countries loaded earlier, as above.
    if off_coast {
        for c in ram.countries() {
            if !countries.contains(&c) {
                countries.push(c);
            }
        }
    }
    let data = ram.filter(&countries, &wanted, &centres, radius_km);
    Ok(AeroFetchResult { data, countries, issue })
}

#[tauri::command]
pub fn aero_cache_stats(state: State<'_, AppState>) -> Result<AeroCacheStats, String> {
    let mut stats = state.aero.ram.lock().map_err(|e| e.to_string())?.stats(now_ms());
    (stats.disk_bytes, stats.disk_files) = cache::disk_usage(&cache::default_dir());
    Ok(stats)
}

/// Stops a running load at its next page, then empties RAM and the disk cache.
#[tauri::command]
pub async fn aero_cache_clear(state: State<'_, AppState>) -> Result<(), String> {
    let store = &state.aero;
    store.cancel.store(true, Ordering::Relaxed);
    let _guard = store.load.lock().await;
    store.cancel.store(false, Ordering::Relaxed);
    store.ram.lock().map_err(|e| e.to_string())?.clear();
    let dir = cache::default_dir();
    let removed = tauri::async_runtime::spawn_blocking(move || cache::clear(&dir)).await.map_err(|e| e.to_string())?;
    log::info!("[aero] cache cleared ({removed} files)");
    Ok(())
}
