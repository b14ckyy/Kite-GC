// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// Aeronautical data subsystem ("Airspace Manager"): OpenAIP layers loaded per country, kept on disk
// and parsed in RAM, filtered to the reference on every request. See Dev-Docs ADR-038.

pub mod cache;
pub mod country;
pub mod openaip;

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;

/// Range (km) of the dense point layers (obstacles / airports / RC) around each fetch centre.
pub const POINT_RADIUS_KM: f64 = 50.0;
/// A failed country layer is not requested again before this, so a reference that keeps moving
/// during an outage or a rate limit does not hammer the API.
const RETRY_AFTER_MS: u64 = 2 * 60 * 1000;

/// An altitude limit normalized to metres, with a datum tag + a human label for display.
#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct AltLimit {
    pub value_m: f64,
    /// "gnd" | "msl" | "std"
    pub datum: &'static str,
    /// Original OpenAIP reading for display ("FL90", "1600 ft MSL", "0 GND").
    pub label: String,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Airspace {
    pub id: String,
    pub name: String,
    pub type_id: u16,
    pub type_name: &'static str,
    pub icao_class: i32,
    pub icao_class_name: &'static str,
    pub lower: AltLimit,
    pub upper: AltLimit,
    /// One or more outer rings (Polygon → 1, MultiPolygon → n), each a list of `[lon, lat]`.
    pub outlines: Vec<Vec<[f64; 2]>>,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct PointFeature {
    pub id: String,
    /// "obstacle" | "airport" | "rc"
    pub kind: &'static str,
    /// Raw OpenAIP `type` id (obstacle/airport); None for RC airfields. Used for zoom-density filtering.
    pub type_id: Option<u16>,
    /// Mapped type name (e.g. "Wind Turbine", "Glider Site"); empty when n/a (RC airfields have no type).
    pub subtype: &'static str,
    pub name: String,
    pub lat: f64,
    pub lon: f64,
    /// Base elevation MSL (m), if known.
    pub elevation_m: Option<f64>,
    /// AGL height (m) — obstacles → 3D column height.
    pub height_m: Option<f64>,
    /// Misc display fields (operator, permittedAltitude, propulsion, …).
    pub extra: HashMap<String, String>,
}

#[derive(Serialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct AeroData {
    pub airspaces: Vec<Airspace>,
    pub obstacles: Vec<PointFeature>,
    pub airports: Vec<PointFeature>,
    pub rc_airfields: Vec<PointFeature>,
}

impl AeroData {
    pub fn is_empty(&self) -> bool {
        self.airspaces.is_empty() && self.obstacles.is_empty() && self.airports.is_empty() && self.rc_airfields.is_empty()
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Layer {
    Airspaces,
    Obstacles,
    Airports,
    Rc,
}

impl Layer {
    /// The frontend's layer names ("rcAirfields" is the field name of `AeroData`).
    pub fn from_key(key: &str) -> Option<Self> {
        match key {
            "airspaces" => Some(Self::Airspaces),
            "obstacles" => Some(Self::Obstacles),
            "airports" => Some(Self::Airports),
            "rc" | "rcAirfields" => Some(Self::Rc),
            _ => None,
        }
    }
    pub fn key(self) -> &'static str {
        match self {
            Self::Airspaces => "airspaces",
            Self::Obstacles => "obstacles",
            Self::Airports => "airports",
            Self::Rc => "rc",
        }
    }
    pub fn endpoint(self) -> &'static str {
        match self {
            Self::Airspaces => "airspaces",
            Self::Obstacles => "obstacles",
            Self::Airports => "airports",
            Self::Rc => "rc-airfields",
        }
    }
}

/// Why data is missing. Declaration order is the priority when several layers fail (last wins).
#[derive(Serialize, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
#[serde(rename_all = "camelCase")]
pub enum AeroIssue {
    Failed,
    Offline,
    RateLimited,
    KeyRejected,
    NoCountry,
}

/// Payload of the `aero-progress` event, sent before every page request.
#[derive(Serialize, Clone)]
pub struct AeroProgress {
    pub country: String,
    pub layer: &'static str,
    pub page: u32,
    /// 0 until the first page has answered.
    pub pages: u32,
}

pub enum LayerData {
    Airspaces(Vec<Airspace>),
    Points(Vec<PointFeature>),
}

impl LayerData {
    fn is_empty(&self) -> bool {
        match self {
            Self::Airspaces(a) => a.is_empty(),
            Self::Points(p) => p.is_empty(),
        }
    }
}

struct Loaded {
    fetched_at_ms: u64,
    data: LayerData,
    /// Per airspace `[min_lon, min_lat, max_lon, max_lat]`, parallel to `LayerData::Airspaces`.
    bboxes: Vec<[f64; 4]>,
}

struct Failure {
    at_ms: u64,
    issue: AeroIssue,
}

#[derive(Default)]
pub struct AeroCache {
    loaded: HashMap<(String, Layer), Loaded>,
    failures: HashMap<(String, Layer), Failure>,
    failures_key: String,
    /// Counts the clears: a disk read started before one must not bring its data back.
    generation: u64,
    /// Counts every change of the loaded data.
    revision: u64,
}

#[derive(Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct AeroCacheStats {
    /// Countries with at least one layer in RAM, sorted.
    pub countries: Vec<String>,
    pub airspaces: usize,
    pub obstacles: usize,
    pub airports: usize,
    pub rc_airfields: usize,
    pub total: usize,
    pub disk_bytes: u64,
    pub disk_files: usize,
    /// Age of the oldest loaded layer; 0 when nothing is loaded.
    pub age_ms: u64,
}

fn bbox(outlines: &[Vec<[f64; 2]>]) -> [f64; 4] {
    let mut b = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
    for p in outlines.iter().flatten() {
        b[0] = b[0].min(p[0]);
        b[1] = b[1].min(p[1]);
        b[2] = b[2].max(p[0]);
        b[3] = b[3].max(p[1]);
    }
    b
}

/// Distance from the reference to the nearest point of the box (0 inside it).
fn bbox_distance_km(b: &[f64; 4], lat: f64, lon: f64) -> f64 {
    // `clamp` panics on an inverted or NaN range.
    if !(b[0] <= b[2] && b[1] <= b[3]) {
        return f64::INFINITY;
    }
    haversine_km(lat, lon, lat.clamp(b[1], b[3]), lon.clamp(b[0], b[2]))
}

impl AeroCache {
    pub fn insert(&mut self, country: &str, layer: Layer, fetched_at_ms: u64, data: LayerData) {
        let bboxes = match &data {
            LayerData::Airspaces(a) => a.iter().map(|x| bbox(&x.outlines)).collect(),
            LayerData::Points(_) => Vec::new(),
        };
        self.loaded.insert((country.to_string(), layer), Loaded { fetched_at_ms, data, bboxes });
        self.revision += 1;
    }

    /// Equal revisions mean the same loaded data, so the same answer to the same request.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Disk data only fills a gap: a layer already in RAM may be a newer download.
    fn insert_from_disk(&mut self, generation: u64, country: &str, layer: Layer, fetched_at_ms: u64, data: LayerData) -> bool {
        if self.generation != generation || self.fetched_at(country, layer).is_some() {
            return false;
        }
        self.insert(country, layer, fetched_at_ms, data);
        true
    }

    fn fetched_at(&self, country: &str, layer: Layer) -> Option<u64> {
        self.loaded.get(&(country.to_string(), layer)).map(|l| l.fetched_at_ms)
    }

    pub fn all_fresh(&self, countries: &[String], layers: &[Layer], now_ms: u64) -> bool {
        countries.iter().all(|c| {
            layers.iter().all(|&l| self.fetched_at(c, l).is_some_and(|t| !cache::is_stale(t, now_ms)))
        })
    }

    /// The loaded features of `countries` near any of the `(lat, lon)` centres, de-duplicated by id.
    pub fn filter(&self, countries: &[String], layers: &[Layer], centres: &[(f64, f64)], radius_km: f64) -> AeroData {
        let point_km = radius_km.min(POINT_RADIUS_KM);
        let near_box = |b: &[f64; 4]| centres.iter().any(|&(lat, lon)| bbox_distance_km(b, lat, lon) <= radius_km);
        let near_point = |p: &PointFeature| centres.iter().any(|&(lat, lon)| haversine_km(lat, lon, p.lat, p.lon) <= point_km);
        let mut out = AeroData::default();
        let mut seen: HashSet<(Layer, &str)> = HashSet::new();
        for c in countries {
            for &layer in layers {
                let Some(l) = self.loaded.get(&(c.clone(), layer)) else { continue };
                match &l.data {
                    LayerData::Airspaces(list) => {
                        for (a, b) in list.iter().zip(&l.bboxes) {
                            if near_box(b) && seen.insert((layer, a.id.as_str())) {
                                out.airspaces.push(a.clone());
                            }
                        }
                    }
                    LayerData::Points(list) => {
                        let dest = match layer {
                            Layer::Obstacles => &mut out.obstacles,
                            Layer::Airports => &mut out.airports,
                            _ => &mut out.rc_airfields,
                        };
                        for p in list {
                            if near_point(p) && seen.insert((layer, p.id.as_str())) {
                                dest.push(p.clone());
                            }
                        }
                    }
                }
            }
        }
        out
    }

    /// Countries with at least one layer in RAM, sorted.
    pub fn countries(&self) -> Vec<String> {
        let mut countries: Vec<String> = self.loaded.keys().map(|(c, _)| c.clone()).collect();
        countries.sort();
        countries.dedup();
        countries
    }

    pub fn stats(&self, now_ms: u64) -> AeroCacheStats {
        let mut s = AeroCacheStats { countries: self.countries(), ..Default::default() };
        let mut oldest: Option<u64> = None;
        for ((_, layer), l) in &self.loaded {
            let n = match &l.data {
                LayerData::Airspaces(a) => a.len(),
                LayerData::Points(p) => p.len(),
            };
            match layer {
                Layer::Airspaces => s.airspaces += n,
                Layer::Obstacles => s.obstacles += n,
                Layer::Airports => s.airports += n,
                Layer::Rc => s.rc_airfields += n,
            }
            oldest = Some(oldest.map_or(l.fetched_at_ms, |o| o.min(l.fetched_at_ms)));
        }
        s.total = s.airspaces + s.obstacles + s.airports + s.rc_airfields;
        s.age_ms = oldest.map_or(0, |o| now_ms.saturating_sub(o));
        s
    }

    pub fn clear(&mut self) {
        self.loaded.clear();
        self.failures.clear();
        self.generation += 1;
        self.revision += 1;
    }

    /// A failure recorded under another key says nothing about the current one.
    fn reset_failures_for_key(&mut self, api_key: &str) {
        if self.failures_key != api_key {
            self.failures.clear();
            self.failures_key = api_key.to_string();
        }
    }

    fn recent_failure(&self, country: &str, layer: Layer, now_ms: u64) -> Option<AeroIssue> {
        self.failures
            .get(&(country.to_string(), layer))
            .filter(|f| now_ms.saturating_sub(f.at_ms) < RETRY_AFTER_MS)
            .map(|f| f.issue)
    }
}

/// The RAM cache (short locks only) and the lock that serialises loads (held across awaits).
#[derive(Default)]
pub struct AeroStore {
    pub ram: Mutex<AeroCache>,
    pub load: tokio::sync::Mutex<()>,
    /// One disk read per country at a time: two requests never parse the same files side by side, and a
    /// large country does not hold up another one.
    disk: Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>,
    /// Set by a cache clear: a running load stops at its next page.
    pub cancel: AtomicBool,
}

fn lock_ram(store: &AeroStore) -> std::sync::MutexGuard<'_, AeroCache> {
    store.ram.lock().unwrap_or_else(|e| e.into_inner())
}

/// Brings the disk file of every (country, layer) missing in RAM into RAM, a stale one included. Takes
/// no load lock, so it does not wait behind a running download.
pub async fn load_from_disk(store: &AeroStore, dir: PathBuf, countries: &[String], layers: &[Layer]) {
    for country in countries {
        let lock = store.disk.lock().unwrap_or_else(|e| e.into_inner()).entry(country.clone()).or_default().clone();
        let _guard = lock.lock().await;
        for &layer in layers {
            let generation = {
                let ram = lock_ram(store);
                if ram.fetched_at(country, layer).is_some() {
                    continue;
                }
                ram.generation
            };
            let (d, c) = (dir.clone(), country.clone());
            let disk = tauri::async_runtime::spawn_blocking(move || {
                cache::read(&d, &c, layer.endpoint()).map(|f| (f.fetched_at_ms, openaip::parse_layer(layer, &f.items)))
            })
            .await
            .ok()
            .flatten();
            if let Some((fetched_at, data)) = disk {
                lock_ram(store).insert_from_disk(generation, country, layer, fetched_at, data);
            }
        }
    }
}

/// Bring every (country, layer) into RAM: fresh disk file, else download, else a stale file. One load at
/// a time; returns the most severe issue met.
pub async fn load(
    store: &AeroStore,
    dir: PathBuf,
    api_key: &str,
    countries: &[String],
    layers: &[Layer],
    progress: impl Fn(AeroProgress),
) -> Option<AeroIssue> {
    let _guard = store.load.lock().await;
    lock_ram(store).reset_failures_for_key(api_key);
    let mut worst: Option<AeroIssue> = None;
    // Once the key is refused, the network is gone or the API throttles, the remaining requests would
    // only fail the same way.
    let mut network_down: Option<AeroIssue> = None;
    let mut client: Option<reqwest::Client> = None;
    for country in countries {
        for &layer in layers {
            if store.cancel.load(Ordering::Relaxed) {
                return worst;
            }
            let now = now_ms();
            let in_ram = lock_ram(store).fetched_at(country, layer);
            if in_ram.is_some_and(|t| !cache::is_stale(t, now)) {
                continue;
            }
            if in_ram.is_none() {
                let (d, c) = (dir.clone(), country.clone());
                let disk = tauri::async_runtime::spawn_blocking(move || {
                    cache::read(&d, &c, layer.endpoint()).map(|f| (f.fetched_at_ms, openaip::parse_layer(layer, &f.items)))
                })
                .await
                .ok()
                .flatten();
                if let Some((fetched_at, data)) = disk {
                    lock_ram(store).insert(country, layer, fetched_at, data);
                    if !cache::is_stale(fetched_at, now) {
                        continue;
                    }
                }
            }
            if let Some(issue) = network_down.or_else(|| lock_ram(store).recent_failure(country, layer, now)) {
                worst = worst.max(Some(issue));
                continue;
            }
            if client.is_none() {
                match openaip::client() {
                    Ok(c) => client = Some(c),
                    Err(e) => {
                        log::warn!("[aero] http client: {e}");
                        return Some(AeroIssue::Failed);
                    }
                }
            }
            let Some(http) = client.as_ref() else { break };
            let fetched = openaip::fetch_country(http, api_key, country, layer, &store.cancel, |page, pages| {
                progress(AeroProgress { country: country.clone(), layer: layer.key(), page, pages })
            })
            .await;
            match fetched {
                Ok(items) => {
                    let fetched_at = now_ms();
                    let (d, c) = (dir.clone(), country.clone());
                    let parsed = tauri::async_runtime::spawn_blocking(move || {
                        if let Err(e) = cache::write(&d, &c, layer.endpoint(), fetched_at, &items) {
                            log::warn!("[aero] cache write {c} {}: {e}", layer.endpoint());
                        }
                        let data = openaip::parse_layer(layer, &items);
                        if data.is_empty() && !items.is_empty() {
                            log::warn!("[aero] {c} {}: none of {} items could be read", layer.endpoint(), items.len());
                        }
                        data
                    })
                    .await;
                    let mut ram = lock_ram(store);
                    ram.failures.remove(&(country.clone(), layer));
                    match parsed {
                        Ok(data) => ram.insert(country, layer, fetched_at, data),
                        Err(e) => log::warn!("[aero] parse {country} {}: {e}", layer.endpoint()),
                    }
                }
                Err(openaip::FetchError::Cancelled) => return worst,
                Err(openaip::FetchError::Http(issue, detail)) => {
                    log::warn!("[aero] OpenAIP fetch failed ({issue:?}): {detail}");
                    lock_ram(store).failures.insert((country.clone(), layer), Failure { at_ms: now_ms(), issue });
                    if issue != AeroIssue::Failed {
                        network_down = Some(issue);
                    }
                    worst = worst.max(Some(issue));
                }
            }
        }
    }
    worst
}

pub fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

fn haversine_km(lat1: f64, lon1: f64, lat2: f64, lon2: f64) -> f64 {
    let dlat = (lat2 - lat1).to_radians();
    let dlon = (lon2 - lon1).to_radians();
    let a = (dlat / 2.0).sin().powi(2)
        + lat1.to_radians().cos() * lat2.to_radians().cos() * (dlon / 2.0).sin().powi(2);
    6371.0 * 2.0 * a.sqrt().atan2((1.0 - a).sqrt())
}

// ── OpenAIP enum tables (verified against the live schemas) ──────────────────
pub fn airspace_type_name(t: u16) -> &'static str {
    match t {
        0 => "Other", 1 => "Restricted", 2 => "Danger", 3 => "Prohibited", 4 => "CTR", 5 => "TMZ",
        6 => "RMZ", 7 => "TMA", 8 => "TRA", 9 => "TSA", 10 => "FIR", 11 => "UIR", 12 => "ADIZ",
        13 => "ATZ", 14 => "MATZ", 15 => "Airway", 16 => "MTR", 17 => "Alert Area", 18 => "Warning Area",
        19 => "Protected Area", 20 => "HTZ", 21 => "Gliding Sector", 22 => "TRP", 23 => "TIZ", 24 => "TIA",
        25 => "MTA", 26 => "CTA", 27 => "ACC Sector", 28 => "Aerial Sporting/Recreational",
        29 => "Low-Alt Overflight Restriction", 30 => "MRT", 31 => "TFR", 32 => "VFR Sector",
        33 => "FIS Sector", 34 => "LTA", 35 => "UTA", 36 => "MCTR", _ => "Airspace",
    }
}
pub fn icao_class_name(c: i32) -> &'static str {
    match c { 0 => "A", 1 => "B", 2 => "C", 3 => "D", 4 => "E", 5 => "F", 6 => "G", 8 => "Unclassified/SUA", _ => "?" }
}
pub fn obstacle_type_name(t: u16) -> &'static str {
    match t { 0 => "Obstacle", 1 => "Chimney", 2 => "Building", 3 => "Wind Turbine", 4 => "Tower", _ => "Obstacle" }
}
pub fn airport_type_name(t: u16) -> &'static str {
    match t {
        0 => "Airport", 1 => "Glider Site", 2 => "Airfield", 3 => "International Airport",
        4 => "Heliport (mil)", 5 => "Military Aerodrome", 6 => "Ultralight Site", 7 => "Heliport",
        8 => "Aerodrome (closed)", 9 => "Airfield IFR", 10 => "Water Airfield", 11 => "Landing Strip",
        12 => "Agricultural Strip", 13 => "Altiport", _ => "Airport",
    }
}

/// OpenAIP `{value, unit}` → metres. unit: 0 = m, 1 = ft, 6 = FL (hundreds of ft).
pub fn to_meters(value: f64, unit: i64) -> f64 {
    match unit { 0 => value, 1 => value * 0.3048, 6 => value * 100.0 * 0.3048, _ => value }
}
pub fn datum_name(d: i64) -> &'static str {
    match d { 0 => "gnd", 1 => "msl", 2 => "std", _ => "msl" }
}
pub fn alt_label(value: f64, unit: i64, datum: i64) -> String {
    let d = match datum { 0 => "GND", 1 => "MSL", _ => "" };
    let v = value as i64;
    match unit {
        6 => format!("FL{v}"),
        1 => format!("{v} ft {d}").trim().to_string(),
        0 => format!("{v} m {d}").trim().to_string(),
        _ => format!("{v} {d}").trim().to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn airspace(id: &str, ring: &[[f64; 2]]) -> Airspace {
        let lim = AltLimit { value_m: 0.0, datum: "gnd", label: String::new() };
        Airspace {
            id: id.into(), name: id.into(), type_id: 4, type_name: "CTR", icao_class: 3, icao_class_name: "D",
            lower: lim.clone(), upper: lim, outlines: vec![ring.to_vec()],
        }
    }

    fn point(id: &str, kind: &'static str, lat: f64, lon: f64) -> PointFeature {
        PointFeature {
            id: id.into(), kind, type_id: None, subtype: "", name: id.into(), lat, lon,
            elevation_m: None, height_m: None, extra: HashMap::new(),
        }
    }

    /// A square of `half` degrees around (lat, lon), as `[lon, lat]`.
    fn square(lat: f64, lon: f64, half: f64) -> Vec<[f64; 2]> {
        vec![[lon - half, lat - half], [lon + half, lat - half], [lon + half, lat + half], [lon - half, lat + half]]
    }

    #[test]
    fn disk_data_never_replaces_or_survives_a_clear() {
        let mut c = AeroCache::default();
        let points = || LayerData::Points(vec![point("o", "obstacle", 50.0, 8.0)]);
        let generation = c.generation;
        assert!(c.insert_from_disk(generation, "DE", Layer::Obstacles, 5, points()));
        assert!(!c.insert_from_disk(generation, "DE", Layer::Obstacles, 1, points()), "the layer is loaded already");
        assert_eq!(c.fetched_at("DE", Layer::Obstacles), Some(5));
        c.clear();
        assert!(!c.insert_from_disk(generation, "DE", Layer::Obstacles, 5, points()), "read before the clear");
        assert!(c.countries().is_empty());
        assert!(c.insert_from_disk(c.generation, "DE", Layer::Obstacles, 5, points()));
    }

    #[test]
    fn radius_filter_and_dedup() {
        let mut c = AeroCache::default();
        let (lat, lon) = (50.0, 8.0);
        // Under the reference, ~1.5° (~167 km) north, ~4° (~445 km) north.
        let near = airspace("near", &square(lat, lon, 0.1));
        let mid = airspace("mid", &square(lat + 1.5, lon, 0.1));
        let far = airspace("far", &square(lat + 4.0, lon, 0.1));
        c.insert("DE", Layer::Airspaces, 1, LayerData::Airspaces(vec![near.clone(), mid, far]));
        // The same airspace again from the neighbour country.
        c.insert("FR", Layer::Airspaces, 1, LayerData::Airspaces(vec![near]));
        c.insert("DE", Layer::Obstacles, 1, LayerData::Points(vec![
            point("o-close", "obstacle", lat + 0.1, lon), // ~11 km
            point("o-out", "obstacle", lat + 0.6, lon),   // ~67 km
        ]));
        c.insert("FR", Layer::Obstacles, 1, LayerData::Points(vec![point("o-close", "obstacle", lat + 0.1, lon)]));
        let countries = vec!["DE".to_string(), "FR".to_string()];
        let layers = [Layer::Airspaces, Layer::Obstacles];

        let d = c.filter(&countries, &layers, &[(lat, lon)], 200.0);
        let ids: Vec<&str> = d.airspaces.iter().map(|a| a.id.as_str()).collect();
        assert_eq!(ids, vec!["near", "mid"]);
        assert_eq!(d.obstacles.len(), 1, "point layers stop at {POINT_RADIUS_KM} km and are de-duplicated");

        let d = c.filter(&countries, &layers, &[(lat, lon)], 20.0);
        assert_eq!(d.airspaces.len(), 1);
        assert_eq!(d.obstacles.len(), 1);

        // Only the requested countries and layers.
        let d = c.filter(&["FR".to_string()], &[Layer::Obstacles], &[(lat, lon)], 200.0);
        assert!(d.airspaces.is_empty());
        assert_eq!(d.obstacles.len(), 1);
    }

    #[test]
    fn two_centres_union_without_duplicates() {
        let mut c = AeroCache::default();
        let (lat, lon) = (50.0, 8.0);
        let (lat2, lon2) = (lat + 3.4, lon); // ~378 km north
        c.insert("DE", Layer::Airspaces, 1, LayerData::Airspaces(vec![
            airspace("a", &square(lat, lon, 0.1)),
            airspace("between", &square(lat + 1.7, lon, 0.1)), // box edge ~178 km from each centre
            airspace("b", &square(lat2, lon2, 0.1)),
            airspace("beyond", &square(lat2 + 4.0, lon2, 0.1)),
        ]));
        c.insert("DE", Layer::Obstacles, 1, LayerData::Points(vec![
            point("o-a", "obstacle", lat + 0.1, lon),
            point("o-b", "obstacle", lat2 - 0.1, lon2),
            point("o-mid", "obstacle", lat + 1.7, lon), // ~189 km from both: beyond the point range
        ]));
        let countries = vec!["DE".to_string()];
        let layers = [Layer::Airspaces, Layer::Obstacles];

        let d = c.filter(&countries, &layers, &[(lat, lon)], 200.0);
        let ids: Vec<&str> = d.airspaces.iter().map(|a| a.id.as_str()).collect();
        assert_eq!(ids, vec!["a", "between"]);

        let d = c.filter(&countries, &layers, &[(lat, lon), (lat2, lon2)], 200.0);
        let ids: Vec<&str> = d.airspaces.iter().map(|a| a.id.as_str()).collect();
        assert_eq!(ids, vec!["a", "between", "b"], "in range of both centres, listed once");
        let ids: Vec<&str> = d.obstacles.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(ids, vec!["o-a", "o-b"]);

        assert!(c.filter(&countries, &layers, &[], 200.0).airspaces.is_empty());
    }

    #[test]
    fn reference_inside_a_large_airspace() {
        let mut c = AeroCache::default();
        c.insert("DE", Layer::Airspaces, 1, LayerData::Airspaces(vec![airspace("fir", &square(50.0, 8.0, 3.0))]));
        let d = c.filter(&["DE".to_string()], &[Layer::Airspaces], &[(50.0, 8.0)], 1.0);
        assert_eq!(d.airspaces.len(), 1);
    }

    #[test]
    fn freshness_and_stats() {
        let mut c = AeroCache::default();
        let now = 10 * cache::REFRESH_AFTER_MS;
        let countries = vec!["DE".to_string()];
        assert!(!c.all_fresh(&countries, &[Layer::Airports], now));
        c.insert("DE", Layer::Airports, now - 1000, LayerData::Points(vec![point("a", "airport", 50.0, 8.0)]));
        assert!(c.all_fresh(&countries, &[Layer::Airports], now));
        assert!(!c.all_fresh(&countries, &[Layer::Airports, Layer::Rc], now));
        assert!(!c.all_fresh(&countries, &[Layer::Airports], now - 1000 + cache::REFRESH_AFTER_MS));
        let s = c.stats(now);
        assert_eq!(s.countries, vec!["DE".to_string()]);
        assert_eq!((s.airports, s.total, s.age_ms), (1, 1, 1000));
        c.clear();
        assert_eq!(c.stats(now).total, 0);
    }

    #[test]
    fn failures_expire_and_follow_the_key() {
        let mut c = AeroCache::default();
        c.reset_failures_for_key("k1");
        c.failures.insert(("DE".into(), Layer::Airspaces), Failure { at_ms: 1000, issue: AeroIssue::RateLimited });
        assert_eq!(c.recent_failure("DE", Layer::Airspaces, 1000 + RETRY_AFTER_MS - 1), Some(AeroIssue::RateLimited));
        assert_eq!(c.recent_failure("DE", Layer::Airspaces, 1000 + RETRY_AFTER_MS), None);
        c.reset_failures_for_key("k1");
        assert!(c.recent_failure("DE", Layer::Airspaces, 1000).is_some());
        c.reset_failures_for_key("k2");
        assert!(c.recent_failure("DE", Layer::Airspaces, 1000).is_none());
    }

    #[test]
    fn issue_priority() {
        assert!(AeroIssue::KeyRejected > AeroIssue::RateLimited);
        assert!(AeroIssue::RateLimited > AeroIssue::Offline);
        assert!(AeroIssue::Offline > AeroIssue::Failed);
        assert_eq!(None.max(Some(AeroIssue::Failed)), Some(AeroIssue::Failed));
    }
}
