// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// Disk cache of the raw OpenAIP items, one gzip JSON file per country and layer. The items stay raw so
// the parse functions in `openaip.rs` remain the only place that knows their shape.

use std::fs::File;
use std::io::{BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};

use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use flate2::Compression;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Bump when the stored item shape changes (e.g. the `fields` lists): older files then count as absent.
pub const FORMAT_VERSION: u32 = 1;
pub const REFRESH_AFTER_MS: u64 = 7 * 24 * 3600 * 1000;
const EXT: &str = "json.gz";

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CacheFile {
    pub version: u32,
    pub fetched_at_ms: u64,
    pub items: Vec<Value>,
}

/// `<app data>/aero-cache`: the folder of the flight database's default location (portable, Android, iOS).
pub fn default_dir() -> PathBuf {
    let db = crate::flightlog::db::resolve_db_path("", crate::commands::flightlog::portable_mode());
    db.parent().unwrap_or(Path::new(".")).join("aero-cache")
}

fn file_path(dir: &Path, country: &str, endpoint: &str) -> PathBuf {
    dir.join(format!("openaip_{country}_{endpoint}.{EXT}"))
}

pub fn is_stale(fetched_at_ms: u64, now_ms: u64) -> bool {
    now_ms.saturating_sub(fetched_at_ms) >= REFRESH_AFTER_MS
}

/// The cached items, or None when there is no readable file of the current format.
pub fn read(dir: &Path, country: &str, endpoint: &str) -> Option<CacheFile> {
    let path = file_path(dir, country, endpoint);
    let file = File::open(&path).ok()?;
    match serde_json::from_reader::<_, CacheFile>(GzDecoder::new(BufReader::new(file))) {
        Ok(c) if c.version == FORMAT_VERSION => Some(c),
        Ok(_) => None,
        Err(e) => {
            log::warn!("[aero] unreadable cache file {}: {e}", path.display());
            None
        }
    }
}

/// Atomic: written to a temp file and renamed, so a crash never leaves a half file behind.
pub fn write(dir: &Path, country: &str, endpoint: &str, fetched_at_ms: u64, items: &[Value]) -> std::io::Result<()> {
    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    struct Out<'a> {
        version: u32,
        fetched_at_ms: u64,
        items: &'a [Value],
    }
    std::fs::create_dir_all(dir)?;
    let path = file_path(dir, country, endpoint);
    let tmp = path.with_extension("tmp");
    let result = (|| {
        let mut gz = GzEncoder::new(BufWriter::new(File::create(&tmp)?), Compression::default());
        serde_json::to_writer(&mut gz, &Out { version: FORMAT_VERSION, fetched_at_ms, items })?;
        let mut inner = gz.finish()?;
        inner.flush()?;
        inner.get_ref().sync_all()?;
        drop(inner);
        std::fs::rename(&tmp, &path)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

fn is_cache_file(path: &Path) -> bool {
    path.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("openaip_") && (n.ends_with(EXT) || n.ends_with(".tmp")))
}

/// Total bytes and number of cache files on disk.
pub fn disk_usage(dir: &Path) -> (u64, usize) {
    let mut bytes = 0u64;
    let mut count = 0usize;
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        if is_cache_file(&entry.path()) {
            if let Ok(meta) = entry.metadata() {
                bytes += meta.len();
                count += 1;
            }
        }
    }
    (bytes, count)
}

/// Countries with at least one cache file, sorted.
pub fn disk_countries(dir: &Path) -> Vec<String> {
    let mut countries: Vec<String> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            let rest = name.strip_prefix("openaip_")?.strip_suffix(EXT)?;
            Some(rest.split('_').next()?.to_string())
        })
        .collect();
    countries.sort();
    countries.dedup();
    countries
}

/// Delete every cache file; returns how many were removed.
pub fn clear(dir: &Path) -> usize {
    let mut removed = 0usize;
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if is_cache_file(&path) && std::fs::remove_file(&path).is_ok() {
            removed += 1;
        }
    }
    removed
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("kite-aero-cache-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn round_trip_and_stale_decision() {
        let dir = temp_dir("rt");
        let items = vec![json!({"_id": "a1", "name": "X"}), json!({"_id": "a2"})];
        assert!(read(&dir, "DE", "airspaces").is_none());
        write(&dir, "DE", "airspaces", 1_000, &items).unwrap();
        let back = read(&dir, "DE", "airspaces").unwrap();
        assert_eq!(back.version, FORMAT_VERSION);
        assert_eq!(back.fetched_at_ms, 1_000);
        assert_eq!(back.items, items);
        assert!(read(&dir, "AT", "airspaces").is_none());
        assert!(!is_stale(back.fetched_at_ms, 1_000 + REFRESH_AFTER_MS - 1));
        assert!(is_stale(back.fetched_at_ms, 1_000 + REFRESH_AFTER_MS));
        // No temp file left behind; the stats see exactly the one file.
        let (bytes, count) = disk_usage(&dir);
        assert_eq!(count, 1);
        assert!(bytes > 0);
        assert_eq!(disk_countries(&dir), vec!["DE".to_string()]);
        write(&dir, "DE", "airspaces", 2_000, &items[..1]).unwrap();
        assert_eq!(read(&dir, "DE", "airspaces").unwrap().items.len(), 1);
        assert_eq!(disk_usage(&dir).1, 1);
        assert_eq!(clear(&dir), 1);
        assert!(read(&dir, "DE", "airspaces").is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn other_format_version_counts_as_absent() {
        let dir = temp_dir("ver");
        std::fs::create_dir_all(&dir).unwrap();
        let mut gz = GzEncoder::new(File::create(file_path(&dir, "DE", "obstacles")).unwrap(), Compression::default());
        serde_json::to_writer(&mut gz, &json!({"version": FORMAT_VERSION + 1, "fetchedAtMs": 1, "items": []})).unwrap();
        gz.finish().unwrap();
        assert!(read(&dir, "DE", "obstacles").is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
