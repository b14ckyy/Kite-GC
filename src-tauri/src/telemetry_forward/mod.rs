// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

//! Telemetry relay: re-encodes the live inbound telemetry into another wire protocol for a second link
//! (trackers, other GCS). Taps the unified `telemetry-*` events, so no producer knows of it; live only.
//! Design: Dev-Docs `archive/TELEMETRY_FORWARDING.md`.

pub mod cache;
pub mod encoders;
pub mod mode;
pub mod output;
pub mod relay;

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Listener, State};

use crate::flightmode::FlightModeState;
use crate::scheduler::telemetry::{
    AirspeedData, AltitudeData, AnalogData, AttitudeData, GpsData, StatusData,
};

use cache::{TelemKind, TelemetryCache};
use mode::SourceIdentity;
use relay::{Relay, RelayConfig, RelayStatusInfo};

/// Result of (re)configuring one relay, returned to the frontend so it can show device-missing/errors.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RelayResult {
    pub id: String,
    pub ok: bool,
    pub error: Option<String>,
    pub target: Option<String>,
}

/// Shared relay state, managed by Tauri. Listeners + stats thread are started once (lazily, on the first
/// `relay_configure`, which has the `AppHandle`).
pub struct RelayHub {
    cache: Arc<Mutex<TelemetryCache>>,
    relays: Arc<Mutex<Vec<Relay>>>,
    started: AtomicBool,
}

impl RelayHub {
    pub fn new() -> Self {
        Self {
            cache: Arc::new(Mutex::new(TelemetryCache::default())),
            relays: Arc::new(Mutex::new(Vec::new())),
            started: AtomicBool::new(false),
        }
    }

    fn ensure_started(&self, app: &AppHandle) {
        if self.started.swap(true, Ordering::SeqCst) {
            return;
        }

        macro_rules! tap {
            ($event:literal, $ty:ty, $field:ident, $kind:expr) => {{
                let cache = self.cache.clone();
                let relays = self.relays.clone();
                let app_for_filter = app.clone();
                app.listen($event, move |ev| {
                    // Multi-vehicle: relay the ACTIVE vehicle only (one outbound stream, one aircraft).
                    if !crate::vehicle_registry::payload_is_active(&app_for_filter, ev.payload()) {
                        return;
                    }
                    if let Ok(d) = serde_json::from_str::<$ty>(ev.payload()) {
                        cache.lock().unwrap().$field = Some(d);
                        dispatch(&app_for_filter, &cache, &relays, $kind);
                    }
                });
            }};
        }
        tap!("telemetry-attitude", AttitudeData, attitude, TelemKind::Attitude);
        tap!("telemetry-gps", GpsData, gps, TelemKind::Gps);
        tap!("telemetry-altitude", AltitudeData, altitude, TelemKind::Altitude);
        tap!("telemetry-analog", AnalogData, analog, TelemKind::Analog);
        tap!("telemetry-status", StatusData, status, TelemKind::Status);
        tap!("telemetry-airspeed", AirspeedData, airspeed, TelemKind::Airspeed);
        tap!("telemetry-flightmode", FlightModeState, flight_mode, TelemKind::FlightMode);

        // Status and mode are read by the source's identity: the previous vehicle's must not meet the new one's.
        let cache = self.cache.clone();
        app.listen("active-vehicle-changed", move |_| {
            let mut c = cache.lock().unwrap();
            c.status = None;
            c.flight_mode = None;
        });

        let relays = self.relays.clone();
        let app = app.clone();
        std::thread::spawn(move || {
            let mut last: HashMap<String, u64> = HashMap::new();
            loop {
                std::thread::sleep(Duration::from_secs(1));
                let infos: Vec<RelayStatusInfo> = {
                    let r = relays.lock().unwrap();
                    r.iter()
                        .map(|relay| {
                            let prev = last.insert(relay.id.clone(), relay.bytes_out).unwrap_or(relay.bytes_out);
                            RelayStatusInfo {
                                id: relay.id.clone(),
                                protocol: relay.protocol.clone(),
                                target: relay.target.clone(),
                                ok: relay.ok,
                                waiting: relay.pending(),
                                bytes_per_sec: relay.bytes_out.saturating_sub(prev),
                                frames_out: relay.frames_out,
                                errors: relay.errors,
                            }
                        })
                        .collect()
                };
                let _ = app.emit("relay-stats", &infos);
            }
        });
    }

    /// Reconcile the active relays with the given configs. Relays whose config is **unchanged** are reused
    /// as-is — so editing one relay never rebinds another's TCP port or drops its connected clients.
    /// Removed/changed relays are dropped **first** (freeing their ports/sockets), then the new/changed
    /// ones are built. A short pause between the two lets a just-closed TCP listener fully release its
    /// port before the same port is potentially re-bound. (Build is async — no lock held across `.await`.)
    async fn configure(&self, configs: Vec<RelayConfig>) -> Vec<RelayResult> {
        let mut existing: Vec<Relay> = std::mem::take(&mut *self.relays.lock().unwrap());
        let mut built: Vec<Relay> = Vec::new();
        let mut to_build: Vec<RelayConfig> = Vec::new();
        let mut results = Vec::new();

        // First pass: keep exact-match relays, queue the rest for (re)building.
        for cfg in configs.into_iter().filter(|c| c.enabled) {
            if let Some(pos) = existing.iter().position(|r| r.config == cfg) {
                let relay = existing.remove(pos);
                results.push(RelayResult { id: cfg.id.clone(), ok: true, error: None, target: Some(relay.target.clone()) });
                built.push(relay);
            } else {
                to_build.push(cfg);
            }
        }

        // Drop the removed/changed relays now (releases ports/sockets), then pause so a closed TCP
        // listener's port is free before we possibly re-bind it.
        let had_removed = !existing.is_empty();
        drop(existing);
        if had_removed && !to_build.is_empty() {
            tokio::time::sleep(Duration::from_millis(120)).await;
        }

        for cfg in &to_build {
            match Relay::build(cfg).await {
                Ok(relay) => {
                    results.push(RelayResult { id: cfg.id.clone(), ok: true, error: None, target: Some(relay.target.clone()) });
                    built.push(relay);
                }
                Err(e) => {
                    log::warn!("[RELAY {}] not started: {}", cfg.id, e);
                    results.push(RelayResult { id: cfg.id.clone(), ok: false, error: Some(e), target: None });
                }
            }
        }

        *self.relays.lock().unwrap() = built;
        results
    }

    /// Tear down all relays (on primary disconnect).
    fn clear(&self) {
        self.relays.lock().unwrap().clear();
        *self.cache.lock().unwrap() = TelemetryCache::default();
    }
}

impl Default for RelayHub {
    fn default() -> Self {
        Self::new()
    }
}

/// Paced on the attitude update (the highest-rate field), so the output follows the real data rate, not the
/// input's republish cadence (SmartPort re-emits every field at 10 Hz); attitude-less sources pace on GPS.
fn dispatch(app: &AppHandle, cache: &Mutex<TelemetryCache>, relays: &Mutex<Vec<Relay>>, kind: TelemKind) {
    let mut snapshot = cache.lock().unwrap().clone();
    let pace = match kind {
        TelemKind::Attitude => true,
        TelemKind::Gps => snapshot.attitude.is_none(),
        _ => false, // other updates only refresh the cache
    };
    if !pace {
        return;
    }
    let mut active = relays.lock().unwrap();
    if active.is_empty() {
        return;
    }
    snapshot.source = source_identity(app);
    for relay in active.iter_mut() {
        relay.emit_set(&snapshot);
    }
}

/// The link's FcInfo describes its primary vehicle only: an active secondary gets the unknown identity.
fn source_identity(app: &AppHandle) -> SourceIdentity {
    use tauri::Manager;
    let st = app.state::<crate::state::AppState>();
    let Ok(reg) = st.links.lock() else { return SourceIdentity::default() };
    match reg.active_entry() {
        Some(e) if reg.active() == Some(&e.primary) => SourceIdentity::from_fc_info(&e.fc_info),
        _ => SourceIdentity::default(),
    }
}

// ── Tauri commands ───────────────────────────────────────────────────────────

/// (Re)configure the relays — called by the frontend on primary connect with the persisted configs.
#[tauri::command]
pub async fn relay_configure(app: AppHandle, hub: State<'_, RelayHub>, configs: Vec<RelayConfig>) -> Result<Vec<RelayResult>, String> {
    hub.ensure_started(&app);
    Ok(hub.configure(configs).await)
}

/// Tear down all relays — called on primary disconnect.
#[tauri::command]
pub fn relay_clear(hub: State<RelayHub>) {
    hub.clear();
}
