// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

//! Provider catalog: map and ADS-B sources from a JSON list published with the docs site (Dev-Docs
//! `active/PROVIDER_CATALOG.md`). A bad entry is dropped on its own, never the whole file; the format
//! sample is `sample-providers.json` next to this file.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// The path carries the schema version: a breaking format change moves to `v2`, older Kites keep `v1`.
pub const CATALOG_URL: &str = "https://b14ckyy.github.io/Kite-GC/catalog/v1/providers.json";
pub const MAX_BYTES: usize = 256 * 1024;
pub const SCHEMA: u64 = 1;
/// A cached copy younger than this is not fetched again ("at most once per day").
pub const REFETCH_AFTER_SECS: u64 = 24 * 3600;
#[cfg(desktop)]
const FROZEN_FILE: &str = "providers.json";
const CACHE_FILE: &str = "provider-catalog-v1.json";

const MAX_ID: usize = 64;
const MAX_NAME: usize = 100;
const MAX_TEXT: usize = 300;
const MAX_LAYERS: usize = 16;
const MAX_ZOOM: u8 = 24;
/// Placeholders the map tile loader fills in; Leaflet throws on any other `{name}`.
const MAP_PLACEHOLDERS: [&str; 7] = ["z", "x", "y", "-y", "s", "r", "key"];
const ADSB_PLACEHOLDERS: [&str; 3] = ["lat", "lon", "dist"];
/// The only ADS-B response shape the radar decodes (`radar/sources/adsb_online.rs`).
const ADSB_FORMAT_READSB: &str = "readsb";

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Online,
    Offline,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct MapLayer {
    pub id: String,
    pub name: String,
    pub url: String,
    pub attribution: String,
    pub default: bool,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct MapEntry {
    pub id: String,
    pub name: String,
    pub url: String,
    /// Plain text; the frontend escapes it before it reaches the attribution control.
    pub attribution: String,
    pub terms: Option<String>,
    pub region: Option<String>,
    pub max_zoom: u8,
    pub max_native_zoom: Option<u8>,
    pub cesium_max_zoom: Option<u8>,
    pub tile_size: u16,
    pub dark: bool,
    pub needs_key: bool,
    pub key_help: Option<String>,
    pub layers: Vec<MapLayer>,
    pub status: Status,
    pub note: Option<String>,
    pub replaced_by: Option<String>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct AdsbEntry {
    pub id: String,
    pub name: String,
    pub url: String,
    pub format: String,
    /// `format` is one this Kite decodes; an unknown one is listed, never polled.
    pub supported: bool,
    pub min_poll_sec: Option<f64>,
    pub terms: Option<String>,
    pub status: Status,
    pub note: Option<String>,
    pub replaced_by: Option<String>,
}

#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct Catalog {
    pub updated: Option<String>,
    pub maps: Vec<MapEntry>,
    pub adsb: Vec<AdsbEntry>,
}

// Wire shapes: unknown fields are ignored (serde's default), so a newer file still loads here.
#[derive(Deserialize)]
struct RawTop {
    schema: Value,
    #[serde(default)]
    updated: Value,
    #[serde(default)]
    maps: Vec<Value>,
    #[serde(default)]
    adsb: Vec<Value>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawLayer {
    id: String,
    name: String,
    url: String,
    #[serde(default)]
    attribution: String,
    #[serde(default)]
    default: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawMap {
    id: String,
    name: String,
    url: String,
    #[serde(default)]
    attribution: String,
    terms: Option<String>,
    region: Option<String>,
    max_zoom: u8,
    max_native_zoom: Option<u8>,
    cesium_max_zoom: Option<u8>,
    tile_size: Option<u16>,
    #[serde(default)]
    dark: bool,
    #[serde(default)]
    needs_key: bool,
    key_help: Option<String>,
    #[serde(default)]
    layers: Vec<RawLayer>,
    status: Option<String>,
    note: Option<String>,
    replaced_by: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawAdsb {
    id: String,
    name: String,
    url: String,
    format: String,
    min_poll_sec: Option<f64>,
    terms: Option<String>,
    status: Option<String>,
    note: Option<String>,
    replaced_by: Option<String>,
}

/// Parse a downloaded, cached or frozen file. `Err` only when the file as a whole is unusable.
pub fn parse_bytes(bytes: &[u8]) -> Result<Catalog, String> {
    if bytes.len() > MAX_BYTES {
        return Err(format!("file larger than {} KiB", MAX_BYTES / 1024));
    }
    let text = std::str::from_utf8(bytes).map_err(|_| "file is not UTF-8".to_string())?;
    parse(text)
}

pub fn parse(text: &str) -> Result<Catalog, String> {
    let top: RawTop = serde_json::from_str(text).map_err(|e| format!("not a catalog file: {e}"))?;
    if top.schema.as_u64() != Some(SCHEMA) {
        return Err(format!("schema {} is not {SCHEMA}", top.schema));
    }
    let updated = top.updated.as_str().map(|s| clean_text(s, MAX_NAME)).filter(|s| !s.is_empty());

    let mut maps = Vec::new();
    let mut seen = HashSet::new();
    for v in top.maps {
        let id = log_id(&v);
        let entry = serde_json::from_value::<RawMap>(v).map_err(|e| e.to_string()).and_then(validate_map);
        match entry {
            Ok(m) if seen.insert(m.id.clone()) => maps.push(m),
            Ok(_) => log::warn!("provider catalog: map entry {id} dropped: duplicate id"),
            Err(e) => log::warn!("provider catalog: map entry {id} dropped: {e}"),
        }
    }

    let mut adsb = Vec::new();
    let mut seen = HashSet::new();
    for v in top.adsb {
        let id = log_id(&v);
        let entry = serde_json::from_value::<RawAdsb>(v).map_err(|e| e.to_string()).and_then(validate_adsb);
        match entry {
            Ok(a) if seen.insert(a.id.clone()) => adsb.push(a),
            Ok(_) => log::warn!("provider catalog: ADS-B entry {id} dropped: duplicate id"),
            Err(e) => log::warn!("provider catalog: ADS-B entry {id} dropped: {e}"),
        }
    }
    Ok(Catalog { updated, maps, adsb })
}

/// The entry's id for a log line, made safe to print (it comes from the file).
fn log_id(v: &Value) -> String {
    match v.get("id").and_then(Value::as_str) {
        Some(s) => format!("'{}'", clean_text(s, MAX_ID)),
        None => "(no id)".to_string(),
    }
}

fn clean_text(s: &str, max: usize) -> String {
    s.chars().filter(|c| !c.is_control()).take(max).collect::<String>().trim().to_string()
}

/// Ids key the user's settings in a JS object: a leading letter or digit keeps out `__proto__`.
fn valid_id(s: &str) -> Result<String, String> {
    let ok = s.len() <= MAX_ID
        && s.chars().next().is_some_and(|c| c.is_ascii_alphanumeric())
        && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'));
    if ok { Ok(s.to_string()) } else { Err(format!("invalid id {:?}", clean_text(s, MAX_ID))) }
}

fn required_text(s: &str, what: &str) -> Result<String, String> {
    let t = clean_text(s, MAX_NAME);
    if t.is_empty() { Err(format!("empty {what}")) } else { Ok(t) }
}

fn optional_text(s: Option<String>) -> Option<String> {
    s.map(|s| clean_text(&s, MAX_TEXT)).filter(|s| !s.is_empty())
}

fn placeholders(template: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        let after = &rest[open + 1..];
        match after.find('}') {
            Some(close) => {
                out.push(&after[..close]);
                rest = &after[close + 1..];
            }
            None => {
                out.push(after);
                break;
            }
        }
    }
    out
}

/// An https URL with a host. `allowed` placeholders are swapped for sample values before parsing;
/// any other placeholder fails.
fn https_url(s: &str, allowed: &[&str], what: &str) -> Result<String, String> {
    let s = s.trim();
    if let Some(p) = placeholders(s).into_iter().find(|p| !allowed.contains(p)) {
        return Err(format!("{what}: unknown placeholder {{{}}}", clean_text(p, MAX_ID)));
    }
    let sample = allowed.iter().fold(s.to_string(), |acc, p| acc.replace(&format!("{{{p}}}"), "a"));
    let url = reqwest::Url::parse(&sample).map_err(|_| format!("{what}: not a URL"))?;
    if url.scheme() != "https" {
        return Err(format!("{what}: not https"));
    }
    if url.host_str().is_none_or(str::is_empty) {
        return Err(format!("{what}: no host"));
    }
    Ok(s.to_string())
}

fn link(s: Option<String>, what: &str) -> Result<Option<String>, String> {
    s.map(|s| https_url(&s, &[], what)).transpose()
}

/// The last two host labels of a validated tile template: `{s}` variants and sibling hosts of one
/// service compare equal. Coarse for suffixes like `co.uk`; the list is curated.
fn site(template: &str) -> String {
    let sample = MAP_PLACEHOLDERS.iter().fold(template.to_string(), |acc, p| acc.replace(&format!("{{{p}}}"), "a"));
    let host = reqwest::Url::parse(&sample).ok().and_then(|u| u.host_str().map(str::to_ascii_lowercase)).unwrap_or_default();
    let labels: Vec<&str> = host.rsplit('.').take(2).collect();
    labels.into_iter().rev().collect::<Vec<_>>().join(".")
}

fn tile_template(s: &str, what: &str) -> Result<String, String> {
    let url = https_url(s, &MAP_PLACEHOLDERS, what)?;
    let has = |p: &str| url.contains(p);
    if !(has("{z}") && has("{x}") && (has("{y}") || has("{-y}"))) {
        return Err(format!("{what}: needs {{z}}, {{x}} and {{y}}"));
    }
    Ok(url)
}

/// `online` when missing; any value but `online` counts as offline (a later file may add states).
fn status(s: Option<&str>) -> Status {
    match s {
        None | Some("online") => Status::Online,
        Some(_) => Status::Offline,
    }
}

fn zoom(z: Option<u8>, max: u8, what: &str) -> Result<Option<u8>, String> {
    match z {
        Some(v) if v > max => Err(format!("{what} {v} above {max}")),
        other => Ok(other),
    }
}

fn validate_map(r: RawMap) -> Result<MapEntry, String> {
    let id = valid_id(&r.id)?;
    let name = required_text(&r.name, "name")?;
    let url = tile_template(&r.url, "url")?;
    if r.max_zoom == 0 || r.max_zoom > MAX_ZOOM {
        return Err(format!("maxZoom {} outside 1..={MAX_ZOOM}", r.max_zoom));
    }
    let max_native_zoom = zoom(r.max_native_zoom, r.max_zoom, "maxNativeZoom")?;
    let cesium_max_zoom = zoom(r.cesium_max_zoom, r.max_zoom, "cesiumMaxZoom")?;
    let tile_size = match r.tile_size {
        None => 256,
        Some(s @ (128 | 256 | 512)) => s,
        Some(s) => return Err(format!("tileSize {s} not 128, 256 or 512")),
    };
    // `{key}` is filled from the stored key, so it must exist exactly when a key is asked for.
    if r.needs_key != url.contains("{key}") {
        return Err("needsKey and the {key} placeholder of url disagree".into());
    }
    if r.layers.len() > MAX_LAYERS {
        return Err(format!("more than {MAX_LAYERS} layers"));
    }
    let mut layer_ids = HashSet::new();
    let mut layers = Vec::with_capacity(r.layers.len());
    for l in r.layers {
        let lid = valid_id(&l.id).map_err(|e| format!("layer: {e}"))?;
        if !layer_ids.insert(lid.clone()) {
            return Err(format!("layer '{lid}': duplicate id"));
        }
        let lurl = tile_template(&l.url, &format!("layer '{lid}' url"))?;
        if lurl.contains("{key}") && !r.needs_key {
            return Err(format!("layer '{lid}' uses {{key}} without needsKey"));
        }
        // The user's key goes to the service it was issued by, never to another one.
        if lurl.contains("{key}") && site(&lurl) != site(&url) {
            return Err(format!("layer '{lid}' sends the key to another host than the base map"));
        }
        layers.push(MapLayer {
            name: required_text(&l.name, "layer name")?,
            id: lid,
            url: lurl,
            attribution: clean_text(&l.attribution, MAX_TEXT),
            default: l.default,
        });
    }
    Ok(MapEntry {
        id,
        name,
        url,
        attribution: clean_text(&r.attribution, MAX_TEXT),
        terms: link(r.terms, "terms")?,
        region: r.region.map(|s| clean_text(&s, MAX_NAME)).filter(|s| !s.is_empty()),
        max_zoom: r.max_zoom,
        max_native_zoom,
        cesium_max_zoom,
        tile_size,
        dark: r.dark,
        needs_key: r.needs_key,
        key_help: link(r.key_help, "keyHelp")?,
        layers,
        status: status(r.status.as_deref()),
        note: optional_text(r.note),
        replaced_by: r.replaced_by.as_deref().map(valid_id).transpose().map_err(|e| format!("replacedBy: {e}"))?,
    })
}

fn validate_adsb(r: RawAdsb) -> Result<AdsbEntry, String> {
    let id = valid_id(&r.id)?;
    let name = required_text(&r.name, "name")?;
    let format = clean_text(&r.format, MAX_ID);
    let supported = format == ADSB_FORMAT_READSB;
    // An unknown format may use other placeholders; it is listed only, so its URL just has to be https.
    let url = if supported {
        let url = https_url(&r.url, &ADSB_PLACEHOLDERS, "url")?;
        if !ADSB_PLACEHOLDERS.iter().all(|p| url.contains(&format!("{{{p}}}"))) {
            return Err("url: needs {lat}, {lon} and {dist}".into());
        }
        url
    } else {
        let all: Vec<&str> = placeholders(&r.url);
        https_url(&r.url, &all, "url")?
    };
    let min_poll_sec = match r.min_poll_sec {
        Some(s) if !(s.is_finite() && s > 0.0 && s <= 3600.0) => return Err(format!("minPollSec {s} outside (0, 3600]")),
        other => other,
    };
    Ok(AdsbEntry {
        id,
        name,
        url,
        format,
        supported,
        min_poll_sec,
        terms: link(r.terms, "terms")?,
        status: status(r.status.as_deref()),
        note: optional_text(r.note),
        replaced_by: r.replaced_by.as_deref().map(valid_id).transpose().map_err(|e| format!("replacedBy: {e}"))?,
    })
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CacheFile {
    /// Unix seconds of the download.
    fetched_at: u64,
    /// The file text as downloaded (validated again on every load, so a newer Kite applies its rules).
    body: String,
}

pub struct CachedCopy {
    pub fetched_at: u64,
    pub catalog: Catalog,
}

impl CachedCopy {
    /// A clock set back by more than an hour makes the copy due as well.
    pub fn is_due(&self, now: u64) -> bool {
        now >= self.fetched_at.saturating_add(REFETCH_AFTER_SECS) || self.fetched_at > now.saturating_add(3600)
    }
}

pub fn cache_path() -> PathBuf {
    crate::commands::flightlog::app_data_dir().join(CACHE_FILE)
}

fn encode_cache(body: &str, fetched_at: u64) -> String {
    serde_json::to_string(&CacheFile { fetched_at, body: body.to_string() }).unwrap_or_default()
}

fn decode_cache(text: &str) -> Result<CachedCopy, String> {
    let file: CacheFile = serde_json::from_str(text).map_err(|e| format!("cache unreadable: {e}"))?;
    Ok(CachedCopy { fetched_at: file.fetched_at, catalog: parse_bytes(file.body.as_bytes())? })
}

/// `None` when there is no cache; an unreadable one is logged and treated as missing.
pub fn read_cache(path: &Path) -> Option<CachedCopy> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return None,
        Err(e) => {
            log::warn!("provider catalog: cache {} unreadable: {e}", path.display());
            return None;
        }
    };
    decode_cache(&text).inspect_err(|e| log::warn!("provider catalog: {e}")).ok()
}

/// Write through a temp file + rename, so a crash never leaves half a cache.
pub fn write_cache(path: &Path, body: &str, fetched_at: u64) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("cache folder: {e}"))?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, encode_cache(body, fetched_at)).map_err(|e| format!("cache write: {e}"))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("cache write: {e}"))
}

/// Where a frozen copy is looked for: the executable's folder; inside an AppImage the folder of the
/// `.AppImage` file (the executable sits in a read-only mount); on macOS also the folder holding the
/// `.app` bundle (a file inside the bundle would break its signature).
#[cfg(desktop)]
pub fn frozen_candidates() -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    #[cfg(target_os = "linux")]
    if let Some(app_image) = std::env::var_os("APPIMAGE") {
        if let Some(dir) = Path::new(&app_image).parent() {
            dirs.push(dir.to_path_buf());
        }
    }
    if let Some(exe_dir) = std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf)) {
        #[cfg(target_os = "macos")]
        if let Some(outside) = exe_dir.ancestors().find(|d| d.extension().is_some_and(|e| e == "app")).and_then(Path::parent) {
            dirs.push(outside.to_path_buf());
        }
        dirs.insert(0, exe_dir);
    }
    dirs.into_iter().map(|d| d.join(FROZEN_FILE)).collect()
}

/// The first frozen copy that exists. A broken one is logged and skipped.
#[cfg(desktop)]
pub fn read_frozen() -> Option<Catalog> {
    for path in frozen_candidates() {
        let Ok(meta) = std::fs::metadata(&path) else { continue };
        if meta.len() > MAX_BYTES as u64 {
            log::warn!("provider catalog: frozen copy {} ignored: larger than {} KiB", path.display(), MAX_BYTES / 1024);
            continue;
        }
        let bytes = match std::fs::read(&path) {
            Ok(bytes) => bytes,
            Err(e) => {
                log::warn!("provider catalog: frozen copy {} ignored: {e}", path.display());
                continue;
            }
        };
        match parse_bytes(&bytes) {
            Ok(c) => return Some(c),
            Err(e) => log::warn!("provider catalog: frozen copy {} ignored: {e}", path.display()),
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn file(maps: Value, adsb: Value) -> String {
        json!({ "schema": 1, "updated": "2026-12-30", "maps": maps, "adsb": adsb }).to_string()
    }

    fn osm_like(id: &str) -> Value {
        json!({ "id": id, "name": "Map", "url": "https://{s}.tiles.example.com/{z}/{x}/{y}.png", "maxZoom": 18 })
    }

    fn map_ids(c: &Catalog) -> Vec<&str> {
        c.maps.iter().map(|m| m.id.as_str()).collect()
    }

    #[test]
    fn the_sample_file_loads_complete() {
        let c = parse(include_str!("sample-providers.json")).expect("sample parses");
        assert_eq!(c.updated.as_deref(), Some("2026-12-30"));
        assert_eq!(map_ids(&c), ["opentopomap"]);
        let otm = &c.maps[0];
        assert_eq!(otm.url, "https://{s}.tile.opentopomap.org/{z}/{x}/{y}.png");
        assert_eq!((otm.max_zoom, otm.tile_size, otm.status), (17, 256, Status::Online));
        assert!(!otm.needs_key && otm.layers.is_empty());
        assert_eq!(c.adsb.len(), 1);
        let fi = &c.adsb[0];
        assert_eq!(fi.id, "adsb.fi");
        assert_eq!(fi.url, "https://opendata.adsb.fi/api/v3/lat/{lat}/lon/{lon}/dist/{dist}");
        assert!(fi.supported);
    }

    #[test]
    fn a_keyed_layer_on_another_site_drops_the_entry() {
        let entry = |layer_url: &str| {
            json!([{
                "id": "k", "name": "K", "url": "https://{s}.tiles.example.com/{z}/{x}/{y}.png?key={key}",
                "attribution": "x", "maxZoom": 18, "needsKey": true, "status": "online",
                "layers": [{ "id": "l", "name": "L", "url": layer_url, "default": true }]
            }])
        };
        let maps = |layer_url: &str| parse(&file(entry(layer_url), json!([]))).expect("parses").maps.len();
        assert_eq!(maps("https://labels.example.com/{z}/{x}/{y}.png?key={key}"), 1);
        assert_eq!(maps("https://tiles.other.net/{z}/{x}/{y}.png?key={key}"), 0);
        assert_eq!(maps("https://tiles.other.net/{z}/{x}/{y}.png"), 1);
    }

    #[test]
    fn a_keyed_multi_layer_entry_loads() {
        let text = file(
            json!([{
                "id": "example-keyed", "name": "Example with key and layers",
                "url": "https://tiles.example.com/base/{z}/{x}/{y}.png?key={key}",
                "attribution": "© Example", "terms": "https://example.com/terms", "region": "Norway",
                "maxZoom": 20, "maxNativeZoom": 18, "cesiumMaxZoom": 18, "tileSize": 256, "dark": false,
                "needsKey": true, "keyHelp": "https://example.com/get-a-key",
                "layers": [
                    { "id": "labels", "name": "Labels", "url": "https://tiles.example.com/labels/{z}/{x}/{y}.png?key={key}", "default": true },
                    { "id": "roads", "name": "Roads", "url": "https://tiles.example.com/roads/{z}/{x}/{y}.png?key={key}", "default": false }
                ],
                "status": "online"
            }]),
            json!([]),
        );
        let c = parse(&text).expect("parses");
        let m = &c.maps[0];
        assert!(m.needs_key);
        assert_eq!((m.max_native_zoom, m.cesium_max_zoom), (Some(18), Some(18)));
        assert_eq!(m.layers.iter().map(|l| (l.id.as_str(), l.default)).collect::<Vec<_>>(), [("labels", true), ("roads", false)]);
        assert_eq!(m.key_help.as_deref(), Some("https://example.com/get-a-key"));
    }

    #[test]
    fn a_bad_entry_is_dropped_alone() {
        let mut bad = Vec::new();
        let mut with = |patch: Value| {
            let mut v = osm_like(&format!("bad{}", bad.len()));
            for (k, val) in patch.as_object().expect("object") {
                v[k] = val.clone();
            }
            bad.push(v);
        };
        with(json!({ "url": "http://tiles.example.com/{z}/{x}/{y}.png" }));
        with(json!({ "url": "https://tiles.example.com/{z}/{x}.png" }));
        with(json!({ "url": "https://tiles.example.com/{z}/{x}/{y}/{token}.png" }));
        with(json!({ "url": "https://tiles.example.com/{z}/{x}/{y}.png?k={key}" })); // {key} without needsKey
        with(json!({ "needsKey": true })); // needsKey without {key}
        with(json!({ "name": "  " }));
        with(json!({ "id": "a b" }));
        with(json!({ "id": "__proto__" }));
        with(json!({ "maxZoom": 30 }));
        with(json!({ "maxZoom": 300 }));
        with(json!({ "maxNativeZoom": 19 }));
        with(json!({ "tileSize": 300 }));
        with(json!({ "terms": "http://example.com/terms" }));
        with(json!({ "layers": [{ "id": "x", "name": "X", "url": "ftp://example.com/{z}/{x}/{y}" }] }));
        with(json!({ "layers": [
            { "id": "x", "name": "X", "url": "https://example.com/{z}/{x}/{y}" },
            { "id": "x", "name": "Y", "url": "https://example.com/{z}/{x}/{y}" }
        ] }));
        with(json!({ "replacedBy": "no spaces allowed" }));
        let mut maps = vec![osm_like("good")];
        maps.extend(bad);
        maps.push(json!({ "id": "missing-url", "name": "X", "maxZoom": 10 }));
        maps.push(json!("not an object"));
        maps.push(osm_like("good")); // duplicate id: the first one stays
        let c = parse(&file(Value::Array(maps), json!([]))).expect("file stays usable");
        assert_eq!(map_ids(&c), ["good"]);
    }

    #[test]
    fn unknown_fields_are_ignored_and_status_defaults() {
        let mut m = osm_like("a");
        m["futureField"] = json!({ "nested": true });
        let mut off = osm_like("b");
        off["status"] = json!("offline");
        off["note"] = json!("Server gone");
        off["replacedBy"] = json!("a");
        let mut odd = osm_like("c");
        odd["status"] = json!("degraded");
        let mut text: Value = serde_json::from_str(&file(json!([m, off, odd]), json!([]))).expect("json");
        text["newTopLevel"] = json!([1, 2, 3]);
        let c = parse(&text.to_string()).expect("parses");
        assert_eq!(c.maps.iter().map(|m| m.status).collect::<Vec<_>>(), [Status::Online, Status::Offline, Status::Offline]);
        assert_eq!(c.maps[1].note.as_deref(), Some("Server gone"));
        assert_eq!(c.maps[1].replaced_by.as_deref(), Some("a"));
    }

    #[test]
    fn attribution_and_names_lose_control_characters_only() {
        let mut m = osm_like("a");
        m["attribution"] = json!("<b>© A</b>\u{0007}");
        let c = parse(&file(json!([m]), json!([]))).expect("parses");
        // Escaping is the frontend's job; the text arrives as written, minus control characters.
        assert_eq!(c.maps[0].attribution, "<b>© A</b>");
    }

    #[test]
    fn adsb_entries_are_checked_by_format() {
        let adsb = json!([
            { "id": "ok", "name": "OK", "url": "https://a.example.com/{lat}/{lon}/{dist}", "format": "readsb", "minPollSec": 2 },
            { "id": "future", "name": "Future", "url": "https://b.example.com/{bbox}", "format": "opensky" },
            { "id": "no-dist", "name": "X", "url": "https://c.example.com/{lat}/{lon}", "format": "readsb" },
            { "id": "plain-http", "name": "X", "url": "http://d.example.com/{lat}/{lon}/{dist}", "format": "readsb" },
            { "id": "no-format", "name": "X", "url": "https://e.example.com/{lat}/{lon}/{dist}" },
            { "id": "poll", "name": "X", "url": "https://f.example.com/{lat}/{lon}/{dist}", "format": "readsb", "minPollSec": -1 }
        ]);
        let c = parse(&file(json!([]), adsb)).expect("parses");
        let got: Vec<(&str, bool)> = c.adsb.iter().map(|a| (a.id.as_str(), a.supported)).collect();
        assert_eq!(got, [("ok", true), ("future", false)]);
        assert_eq!(c.adsb[0].min_poll_sec, Some(2.0));
    }

    #[test]
    fn the_whole_file_fails_only_when_its_frame_is_wrong() {
        assert!(parse("not json").is_err());
        assert!(parse(r#"{"maps": []}"#).is_err(), "schema is required");
        assert!(parse(r#"{"schema": 2, "maps": []}"#).is_err());
        assert!(parse(r#"{"schema": 1, "maps": {}}"#).is_err());
        let empty = parse(r#"{"schema": 1}"#).expect("an empty catalog is valid");
        assert!(empty.maps.is_empty() && empty.adsb.is_empty() && empty.updated.is_none());
        let big = format!(r#"{{"schema": 1, "pad": "{}"}}"#, "x".repeat(MAX_BYTES));
        assert!(parse_bytes(big.as_bytes()).is_err(), "size limit");
        assert!(parse_bytes(&[0xff, 0xfe]).is_err());
    }

    #[test]
    fn the_cache_round_trips_and_ages() {
        let body = include_str!("sample-providers.json");
        let copy = decode_cache(&encode_cache(body, 1_000_000)).expect("decodes");
        assert_eq!(copy.fetched_at, 1_000_000);
        assert_eq!(copy.catalog.maps.len(), 1);
        assert!(!copy.is_due(1_000_000 + REFETCH_AFTER_SECS - 1));
        assert!(copy.is_due(1_000_000 + REFETCH_AFTER_SECS));
        assert!(copy.is_due(1_000_000 - 7200), "clock set back");
        assert!(decode_cache("{}").is_err());
    }
}
