// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// Parameter descriptions and limits from outside the parameter protocol: fetched on demand, never bundled, cached
// per firmware version under the app data folder. Sources per system: Dev-Docs active/FC_CONFIG.md.

pub mod ardupilot;
pub mod inav;
pub mod px4;

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use super::{ParamValue, Target, ERR_NOT_CONNECTED_CODE, ERR_UNSUPPORTED};
use crate::state::{AppState, MavTarget};

pub const ERR_OFFLINE: &str = "offline";
pub const ERR_NOT_FOUND: &str = "not_found";
pub const ERR_PARSE: &str = "parse";

const CACHE_FOLDER: &str = "fc-params-meta";
/// The largest file is ArduPilot's apm.pdef.json, about 2 MB.
const MAX_BYTES: usize = 16 * 1024 * 1024;

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct ValueLabel {
    pub value: f64,
    pub label: String,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct BitLabel {
    pub bit: u32,
    pub label: String,
}

#[derive(Serialize, Clone, Debug, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct ParamMeta {
    pub name: String,
    pub display_name: Option<String>,
    pub description: Option<String>,
    pub units: Option<String>,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub default: Option<ParamValue>,
    pub increment: Option<f64>,
    pub decimals: Option<u32>,
    pub values: Option<Vec<ValueLabel>>,
    pub bitmask: Option<Vec<BitLabel>>,
    pub reboot_required: bool,
    pub read_only: bool,
    pub group: Option<String>,
}

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum MetaSystem {
    Inav,
    Ardupilot,
    Px4,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ParamMetaSet {
    pub system: MetaSystem,
    pub version: String,
    pub exact: bool,
    pub fetched_at: u64,
    pub entries: Vec<ParamMeta>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FwVersion {
    pub major: u32,
    pub minor: u32,
    pub patch: u32,
    /// `-dev` / `-alpha` / `-beta` / `-rc` (MAVLink handshake): the set may not match the build.
    pub prerelease: bool,
}

/// "9.1.0", "4.7.0-beta", "1.15.0-dev"; a missing patch counts as 0.
pub fn parse_version(s: &str) -> Option<FwVersion> {
    let (core, suffix) = s.trim().split_once('-').map_or((s.trim(), None), |(c, x)| (c, Some(x)));
    let mut parts = core.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    let patch = parts.next().map_or(Some(0), |p| p.parse().ok())?;
    Some(FwVersion { major, minor, patch, prerelease: suffix.is_some() })
}

/// What a metadata set is fetched for.
pub enum Request {
    Inav(FwVersion),
    ArduPilot { vehicle: &'static str, version: FwVersion },
    Px4 { t: MavTarget, version: String },
}

/// The system decision is `fc_params::resolve`'s; the version comes from the link's handshake, which describes its
/// primary vehicle only.
pub fn request_for(state: &AppState, vehicle_id: Option<&str>) -> Result<Request, String> {
    let target = super::resolve(state, vehicle_id)?;
    let vehicle = target.vehicle();
    let (fc_version, mav_type) = {
        let reg = state.links.lock().map_err(|e| e.to_string())?;
        let entry = reg.get(vehicle.link).ok_or_else(|| ERR_NOT_CONNECTED_CODE.to_string())?;
        if entry.primary != vehicle {
            log::warn!("FC params meta: {} is not its link's primary vehicle — firmware version unknown", vehicle.to_key());
            return Err(ERR_UNSUPPORTED.into());
        }
        (entry.fc_info.fc_version.clone(), entry.fc_info.mav_type)
    };
    let version = || {
        parse_version(&fc_version).ok_or_else(|| {
            log::warn!("FC params meta: firmware version '{}' not readable", fc_version);
            ERR_NOT_FOUND.to_string()
        })
    };
    match target {
        Target::Inav { .. } => Ok(Request::Inav(version()?)),
        Target::Mav { t, system: super::MavSystem::ArduPilot, .. } => {
            let vehicle = ardupilot::vehicle(&t.fc_variant, mav_type).ok_or_else(|| {
                log::warn!("FC params meta: no ArduPilot parameter set for variant '{}'", t.fc_variant);
                ERR_UNSUPPORTED.to_string()
            })?;
            Ok(Request::ArduPilot { vehicle, version: version()? })
        }
        Target::Mav { t, system: super::MavSystem::Px4, .. } => Ok(Request::Px4 { t, version: fc_version }),
    }
}

pub async fn get(req: Request, refresh: bool) -> Result<ParamMetaSet, String> {
    match req {
        Request::Inav(v) => web_set(inav::spec(v), refresh).await,
        Request::ArduPilot { vehicle, version } => web_set(ardupilot::spec(vehicle, version), refresh).await,
        Request::Px4 { t, version } => px4::get(t, version, refresh).await,
    }
}

// ── Sets from the net (INAV, ArduPilot) ──

pub struct Candidate {
    pub url: String,
    pub exact: bool,
}

pub struct WebSpec {
    pub system: MetaSystem,
    /// The version asked for, as `ParamMetaSet::version` reports it.
    pub version: String,
    pub key: String,
    /// Tried in order; a 404 moves on to the next.
    pub candidates: Vec<Candidate>,
    pub prerelease: bool,
    pub parse: fn(&str) -> Result<Vec<ParamMeta>, String>,
}

async fn web_set(spec: WebSpec, refresh: bool) -> Result<ParamMetaSet, String> {
    let build = |entries, exact, fetched_at| ParamMetaSet {
        system: spec.system,
        version: spec.version.clone(),
        exact,
        fetched_at,
        entries,
    };
    if !refresh {
        if let Some((c, entries)) = blocking(cached(spec.key.clone(), spec.parse)).await? {
            return Ok(build(entries, c.exact, c.fetched_at));
        }
    }
    for c in &spec.candidates {
        let Some(body) = http_get(&c.url).await? else { continue };
        let text = String::from_utf8(body).map_err(|_| {
            log::warn!("FC params meta: {} is not UTF-8", c.url);
            ERR_PARSE.to_string()
        })?;
        let parse = spec.parse;
        let (text, parsed) = blocking(move || {
            let p = parse(&text);
            Ok((text, p))
        })
        .await?;
        let entries = parsed.map_err(|e| {
            log::warn!("FC params meta: {} does not parse: {}", c.url, e);
            ERR_PARSE.to_string()
        })?;
        let exact = c.exact && !spec.prerelease;
        if !c.exact {
            log::warn!("FC params meta: no set for {} — took {}", spec.version, c.url);
        }
        log::info!("FC params meta: fetched {} for {} ({} entries, exact={})", c.url, spec.version, entries.len(), exact);
        let now = now_secs();
        let file = CacheFile { fetched_at: now, exact, source: c.url.clone(), body: text };
        let key = spec.key.clone();
        blocking(move || {
            store(&key, &file);
            Ok(())
        })
        .await?;
        return Ok(build(entries, exact, now));
    }
    log::warn!("FC params meta: no {:?} set for {} at any of {} source(s)", spec.system, spec.version, spec.candidates.len());
    Err(ERR_NOT_FOUND.into())
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| format!("FC params meta worker failed: {e}"))?
}

fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

// ── HTTP ──

/// `Ok(None)` for a 404 (the next candidate is tried); every other failure is `offline`.
pub async fn http_get(url: &str) -> Result<Option<Vec<u8>>, String> {
    let offline = |what: String| {
        log::warn!("FC params meta: {} — {}", url, what);
        ERR_OFFLINE.to_string()
    };
    let client = reqwest::Client::builder()
        .user_agent(crate::user_agent::user_agent("fc-params-meta"))
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(60))
        .build()
        .map_err(|e| offline(format!("HTTP client error: {e}")))?;
    let mut resp = client.get(url).send().await.map_err(|e| offline(format!("request failed: {e}")))?;
    if resp.status() == reqwest::StatusCode::NOT_FOUND {
        log::debug!("FC params meta: {} not found", url);
        return Ok(None);
    }
    if !resp.status().is_success() {
        return Err(offline(format!("HTTP {}", resp.status())));
    }
    let mut body = Vec::new();
    while let Some(chunk) = resp.chunk().await.map_err(|e| offline(format!("download failed: {e}")))? {
        body.extend_from_slice(&chunk);
        if body.len() > MAX_BYTES {
            return Err(offline(format!("larger than {} MiB", MAX_BYTES / (1024 * 1024))));
        }
    }
    Ok(Some(body))
}

// ── Cache: one file per set, the downloaded text unchanged inside ──

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CacheFile {
    pub fetched_at: u64,
    pub exact: bool,
    /// The URL (or FC URI) the body came from.
    pub source: String,
    pub body: String,
}

fn cache_path(dir: &Path, key: &str) -> PathBuf {
    let safe: String = key.chars().map(|c| if c.is_ascii_alphanumeric() || "._-".contains(c) { c } else { '_' }).collect();
    dir.join(format!("{safe}.json"))
}

fn cache_dir() -> PathBuf {
    crate::commands::flightlog::app_data_dir().join(CACHE_FOLDER)
}

/// The cached set, parsed. An unreadable file is deleted (the caller fetches again).
pub fn cached(
    key: String,
    parse: fn(&str) -> Result<Vec<ParamMeta>, String>,
) -> impl FnOnce() -> Result<Option<(CacheFile, Vec<ParamMeta>)>, String> + Send + 'static {
    move || Ok(read_cache(&cache_path(&cache_dir(), &key), parse))
}

fn read_cache(path: &Path, parse: fn(&str) -> Result<Vec<ParamMeta>, String>) -> Option<(CacheFile, Vec<ParamMeta>)> {
    let text = std::fs::read_to_string(path).ok()?;
    let parsed = serde_json::from_str::<CacheFile>(&text)
        .map_err(|e| e.to_string())
        .and_then(|c| parse(&c.body).map(|entries| (c, entries)));
    match parsed {
        Ok(v) => Some(v),
        Err(e) => {
            log::warn!("FC params meta: cache {} unreadable ({}) — deleted, fetching again", path.display(), e);
            let _ = std::fs::remove_file(path);
            None
        }
    }
}

pub fn store(key: &str, file: &CacheFile) {
    write_cache(&cache_path(&cache_dir(), key), file);
}

/// Written beside and renamed, so a reader never sees half a file. A failure only costs the next fetch.
fn write_cache(path: &Path, file: &CacheFile) {
    let tmp = path.with_extension("json.tmp");
    let r = (|| -> Result<(), String> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        let text = serde_json::to_string(file).map_err(|e| e.to_string())?;
        std::fs::write(&tmp, text).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, path).map_err(|e| e.to_string())
    })();
    if let Err(e) = r {
        log::warn!("FC params meta: cache {} not written: {}", path.display(), e);
        let _ = std::fs::remove_file(&tmp);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_parse_with_and_without_suffix() {
        let v = parse_version("9.1.0").unwrap();
        assert_eq!((v.major, v.minor, v.patch, v.prerelease), (9, 1, 0, false));
        let v = parse_version("4.7.0-beta").unwrap();
        assert_eq!((v.major, v.minor, v.patch, v.prerelease), (4, 7, 0, true));
        assert_eq!(parse_version("1.15").map(|v| v.patch), Some(0));
        assert!(parse_version("unknown").is_none());
        assert!(parse_version("").is_none());
    }

    #[test]
    fn meta_serialises_to_the_frontend_contract() {
        let set = ParamMetaSet {
            system: MetaSystem::Ardupilot,
            version: "Plane-4.6".into(),
            exact: true,
            fetched_at: 7,
            entries: vec![ParamMeta {
                name: "A".into(),
                default: Some(ParamValue::Int(3)),
                values: Some(vec![ValueLabel { value: 1.0, label: "x".into() }]),
                bitmask: Some(vec![BitLabel { bit: 2, label: "y".into() }]),
                reboot_required: true,
                ..Default::default()
            }],
        };
        let v = serde_json::to_value(&set).unwrap();
        assert_eq!(v["system"], "ardupilot");
        assert_eq!(v["fetchedAt"], 7);
        let e = &v["entries"][0];
        for k in ["displayName", "description", "units", "min", "max", "increment", "decimals", "group"] {
            assert!(e[k].is_null(), "{k} present and null");
        }
        assert_eq!(e["default"], serde_json::json!({ "type": "int", "value": 3 }));
        assert_eq!(e["values"][0], serde_json::json!({ "value": 1.0, "label": "x" }));
        assert_eq!(e["bitmask"][0], serde_json::json!({ "bit": 2, "label": "y" }));
        assert_eq!((e["rebootRequired"].as_bool(), e["readOnly"].as_bool()), (Some(true), Some(false)));
        assert_eq!(serde_json::to_value(MetaSystem::Inav).unwrap(), "inav");
        assert_eq!(serde_json::to_value(MetaSystem::Px4).unwrap(), "px4");
    }

    fn one_entry(body: &str) -> Result<Vec<ParamMeta>, String> {
        if body == "ok" { Ok(vec![ParamMeta { name: "X".into(), ..Default::default() }]) } else { Err("bad".into()) }
    }

    #[test]
    fn cache_round_trips_and_a_corrupt_file_is_deleted() {
        let dir = std::env::temp_dir().join(format!("kite-fc-meta-test-{}", std::process::id()));
        let path = cache_path(&dir, "ardupilot-Plane/4.6");
        assert_eq!(path.file_name().unwrap(), "ardupilot-Plane_4.6.json");
        assert!(read_cache(&path, one_entry).is_none(), "no file yet");

        write_cache(&path, &CacheFile { fetched_at: 42, exact: false, source: "u".into(), body: "ok".into() });
        let (c, entries) = read_cache(&path, one_entry).expect("cached");
        assert_eq!((c.fetched_at, c.exact, c.source.as_str(), entries.len()), (42, false, "u", 1));
        assert!(!path.with_extension("json.tmp").exists());

        write_cache(&path, &CacheFile { fetched_at: 43, exact: true, source: "u".into(), body: "not the format".into() });
        assert!(read_cache(&path, one_entry).is_none(), "body that does not parse");
        assert!(!path.exists(), "deleted");
        std::fs::write(&path, "{ half a file").unwrap();
        assert!(read_cache(&path, one_entry).is_none());
        assert!(!path.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
