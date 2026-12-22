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
    /// `AeroCache::revision` the data was taken at.
    pub revision: u64,
}

/// `aero-interim` event: what the device already holds for a request whose download is still to run.
#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct AeroInterim {
    request_id: u32,
    revision: u64,
    data: AeroData,
}

/// Aero layers around the reference and an optional second centre (the union). Served from RAM or disk
/// when every country layer is fresh; otherwise it downloads from OpenAIP one call at a time with
/// `aero-progress` events, after handing out the older data as `aero-interim`.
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
    request_id: u32,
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
        return Ok(AeroFetchResult { data, countries, issue: Some(AeroIssue::NoCountry), revision: ram.revision() });
    }
    // A centre off the coast also sees the countries loaded earlier, as above.
    let snapshot = |ram: &aero::AeroCache| {
        let mut countries = countries.clone();
        if off_coast {
            for c in ram.countries() {
                if !countries.contains(&c) {
                    countries.push(c);
                }
            }
        }
        let data = ram.filter(&countries, &wanted, &centres, radius_km);
        (data, countries, ram.revision())
    };
    let all_fresh = || store.ram.lock().map(|ram| ram.all_fresh(&countries, &wanted, now_ms())).map_err(|e| e.to_string());
    let mut issue = None;
    if !all_fresh()? {
        aero::load_from_disk(store, cache::default_dir(), &countries, &wanted).await;
        if !all_fresh()? {
            let (data, _, revision) = snapshot(&*store.ram.lock().map_err(|e| e.to_string())?);
            // An empty answer would take the data of the previous reference off the maps.
            if !data.is_empty() {
                let _ = app.emit("aero-interim", AeroInterim { request_id, revision, data });
            }
            issue = aero::load(store, cache::default_dir(), &api_key, &countries, &wanted, |p: AeroProgress| {
                let _ = app.emit("aero-progress", p);
            })
            .await;
        }
    }
    let (data, countries, revision) = snapshot(&*store.ram.lock().map_err(|e| e.to_string())?);
    Ok(AeroFetchResult { data, countries, issue, revision })
}

#[tauri::command]
pub fn aero_cache_stats(state: State<'_, AppState>) -> Result<AeroCacheStats, String> {
    let mut stats = state.aero.ram.lock().map_err(|e| e.to_string())?.stats(now_ms());
    let dir = cache::default_dir();
    (stats.disk_bytes, stats.disk_files) = cache::disk_usage(&dir);
    stats.countries = cache::disk_countries(&dir);
    Ok(stats)
}

/// Stops a running load at its next page, then empties RAM and the disk cache.
#[tauri::command]
pub async fn aero_cache_clear(state: State<'_, AppState>) -> Result<(), String> {
    let store = &state.aero;
    store.cancel.store(true, Ordering::Relaxed);
    let _guard = store.load.lock().await;
    store.cancel.store(false, Ordering::Relaxed);
    let dir = cache::default_dir();
    let removed = tauri::async_runtime::spawn_blocking(move || cache::clear(&dir)).await.map_err(|e| e.to_string())?;
    // After the files: a disk read still running then either lands before this or is refused by it.
    store.ram.lock().map_err(|e| e.to_string())?.clear();
    log::info!("[aero] cache cleared ({removed} files)");
    Ok(())
}
