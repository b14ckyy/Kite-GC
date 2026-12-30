// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

//! Provider catalog command: a frozen copy beside the program wins (desktop), else the cached copy,
//! refreshed from the network when asked and due. See `crate::catalog`.

use crate::catalog::{self, AdsbEntry, Catalog, MapEntry};
use serde::{Deserialize, Serialize};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[derive(Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum FetchMode {
    /// Cache or frozen copy only — no network.
    Never,
    /// Fetch when there is no cache or it is a day old.
    Due,
    /// Fetch now (the Settings "Refresh").
    Now,
}

#[derive(Serialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    Network,
    Cache,
    Frozen,
    None,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogReply {
    pub source: Source,
    /// The file's own `updated` date, as written there.
    pub updated: Option<String>,
    /// When Kite downloaded this copy (unix ms); none for a frozen copy.
    pub fetched_at: Option<u64>,
    pub maps: Vec<MapEntry>,
    pub adsb: Vec<AdsbEntry>,
    /// Why the fetch asked for failed (the reply then serves the cache, if any).
    pub error: Option<String>,
}

fn reply(source: Source, catalog: Catalog, fetched_at: Option<u64>, error: Option<String>) -> CatalogReply {
    log::info!(
        "provider catalog loaded (source {}, {} maps, {} ADS-B feeds)",
        match source {
            Source::Network => "network",
            Source::Cache => "cache",
            Source::Frozen => "frozen",
            Source::None => "none",
        },
        catalog.maps.len(),
        catalog.adsb.len()
    );
    CatalogReply {
        source,
        updated: catalog.updated,
        fetched_at: fetched_at.map(|s| s * 1000),
        maps: catalog.maps,
        adsb: catalog.adsb,
        error,
    }
}

fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// The raw file text, refused above the size limit (also while streaming: a server may send no length).
async fn download() -> Result<String, String> {
    let client = reqwest::Client::builder()
        .user_agent(crate::user_agent::user_agent("catalog"))
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|e| format!("HTTP client error: {e}"))?;
    let mut resp = client
        .get(catalog::CATALOG_URL)
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(|e| format!("request failed: {e}"))?;
    let too_large = || format!("file larger than {} KiB", catalog::MAX_BYTES / 1024);
    if resp.content_length().is_some_and(|n| n > catalog::MAX_BYTES as u64) {
        return Err(too_large());
    }
    let mut body = Vec::new();
    while let Some(chunk) = resp.chunk().await.map_err(|e| format!("download failed: {e}"))? {
        body.extend_from_slice(&chunk);
        if body.len() > catalog::MAX_BYTES {
            return Err(too_large());
        }
    }
    String::from_utf8(body).map_err(|_| "file is not UTF-8".to_string())
}

/// The current catalog; `fetch` says whether the network may be asked. Never fails: without any copy
/// the reply is empty with source `none`.
#[tauri::command(async)]
pub async fn provider_catalog_get(fetch: FetchMode) -> Result<CatalogReply, String> {
    #[cfg(desktop)]
    if let Some(frozen) = tauri::async_runtime::spawn_blocking(catalog::read_frozen).await.ok().flatten() {
        return Ok(reply(Source::Frozen, frozen, None, None));
    }

    let path = catalog::cache_path();
    let read_path = path.clone();
    let cached = tauri::async_runtime::spawn_blocking(move || catalog::read_cache(&read_path)).await.ok().flatten();
    let now = now_secs();
    let due = match fetch {
        FetchMode::Never => false,
        FetchMode::Now => true,
        FetchMode::Due => cached.as_ref().is_none_or(|c| c.is_due(now)),
    };

    let mut error = None;
    if due {
        match download().await.and_then(|text| catalog::parse(&text).map(|c| (text, c))) {
            Ok((text, fresh)) => {
                let written = tauri::async_runtime::spawn_blocking(move || catalog::write_cache(&path, &text, now)).await;
                if let Ok(Err(e)) = written {
                    log::warn!("provider catalog: {e}");
                }
                return Ok(reply(Source::Network, fresh, Some(now), None));
            }
            Err(e) => {
                log::warn!("provider catalog: fetch failed: {e}");
                error = Some(e);
            }
        }
    }

    Ok(match cached {
        Some(c) => reply(Source::Cache, c.catalog, Some(c.fetched_at), error),
        None => reply(Source::None, Catalog::default(), None, error),
    })
}
