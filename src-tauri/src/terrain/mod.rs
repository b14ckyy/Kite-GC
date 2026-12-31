// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// Terrain elevation — Copernicus DEM GLO-30 (AWS Open Data COGs, 1°×1° Float32 tiles, no API key).
// Geoid-referenced (EGM2008 ≈ MSL), so directly comparable with the FC's MSL GPS altitude.

use std::collections::{HashMap, HashSet, VecDeque};
use std::io::Cursor;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;
use tiff::decoder::{Decoder, DecodingResult};
use tiff::tags::Tag;

const BASE_URL: &str = "https://copernicus-dem-30m.s3.amazonaws.com";
/// Max decoded tiles kept in memory. Each GLO-30 tile is ~3600×3600 f32 ≈ 52 MB.
const MAX_CACHED_TILES: usize = 4;
/// `sample` tries a tile whose fetch or decode failed again after this long, doubled per further failure up to
/// `FAILED_RETRY_MAX_SHIFT` times (a 404 counts as sea for the session).
const FAILED_RETRY_AFTER: Duration = Duration::from_secs(30);
const FAILED_RETRY_MAX_SHIFT: u32 = 5;
/// Below this a sample is a no-data value, not a height.
const NODATA_BELOW_M: f32 = -1000.0;

/// One DEM lookup, told apart for a consumer that must not guess (the ArduPilot terrain supply).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TerrainSample {
    Height(f32),
    /// The tile exists, the sample is a no-data value.
    Void,
    /// No tile for this degree: sea.
    NoTile,
    /// The tile could not be fetched or decoded (offline, server error).
    Unavailable,
}

/// A decoded DEM tile: full-resolution Float32 grid + geographic transform.
struct TileData {
    width: usize,
    height: usize,
    /// row-major elevation grid, length = width*height (metres, ≈ MSL)
    grid: Vec<f32>,
    /// geographic coordinate of pixel (0,0) — top-left
    origin_lon: f64,
    origin_lat: f64,
    /// degrees per pixel (always positive)
    px_lon: f64,
    px_lat: f64,
}

impl TileData {
    /// Bilinear sample at lat/lon; None outside the tile. Bounded by the tile's EXTENT (PixelIsPoint: the last
    /// sample is one pixel short of the next tile's first) — in that strip both indices clamp to the edge
    /// sample, well within the DEM's own error.
    fn sample(&self, lat: f64, lon: f64) -> Option<f32> {
        let (q, fc, fr) = self.corners(lat, lon)?;
        let top = q[0] * (1.0 - fc) + q[1] * fc;
        let bot = q[2] * (1.0 - fc) + q[3] * fc;
        Some((top * (1.0 - fr) + bot * fr) as f32)
    }

    /// `sample`, with a no-data value at any of the four corners reported as a void.
    fn sample_checked(&self, lat: f64, lon: f64) -> Option<TerrainSample> {
        let (q, ..) = self.corners(lat, lon)?;
        if q.iter().any(|v| !v.is_finite() || *v < NODATA_BELOW_M as f64) {
            return Some(TerrainSample::Void);
        }
        self.sample(lat, lon).map(TerrainSample::Height)
    }

    /// The four samples around lat/lon (top-left, top-right, bottom-left, bottom-right) and the fractions.
    fn corners(&self, lat: f64, lon: f64) -> Option<([f64; 4], f64, f64)> {
        let col = (lon - self.origin_lon) / self.px_lon;
        let row = (self.origin_lat - lat) / self.px_lat;
        if col < 0.0 || row < 0.0 || col >= self.width as f64 || row >= self.height as f64 {
            return None;
        }
        let c0 = (col.floor() as usize).min(self.width - 1);
        let r0 = (row.floor() as usize).min(self.height - 1);
        let c1 = (c0 + 1).min(self.width - 1);
        let r1 = (r0 + 1).min(self.height - 1);
        let v = |r: usize, c: usize| self.grid[r * self.width + c] as f64;
        Some(([v(r0, c0), v(r0, c1), v(r1, c0), v(r1, c1)], col - c0 as f64, row - r0 as f64))
    }
}

/// The wait after the `failures`-th failed load (1-based): 30 s, 60 s, … up to 16 min.
fn retry_after(failures: u32) -> Duration {
    FAILED_RETRY_AFTER * (1 << failures.saturating_sub(1).min(FAILED_RETRY_MAX_SHIFT))
}

/// Why a tile load gave no tile.
enum TileMiss {
    /// 404: the degree has no tile (sea).
    NoTile,
    /// Network, server or decode failure.
    Failed,
}

#[derive(Serialize, Clone)]
pub struct ProfileSample {
    /// cumulative distance from the route start, metres
    pub dist_m: f64,
    pub lat: f64,
    pub lon: f64,
    /// terrain elevation (≈ MSL), null if unavailable (ocean tile / out of range)
    pub elev_m: Option<f32>,
}

/// Polar terrain sampling over a forward fan — for the terrain-radar widget.
#[derive(Serialize, Clone)]
pub struct TerrainFan {
    pub ang_cells: usize,
    pub rad_cells: usize,
    pub range_m: f64,
    /// cell-centre elevations (≈ MSL), row-major `[ang_cell * rad_cells + rad_cell]`;
    /// `null` where the tile is missing (ocean / out of coverage)
    pub elev: Vec<Option<f32>>,
}

struct CacheState {
    tiles: HashMap<String, Arc<TileData>>,
    missing: HashSet<String>, // tiles known to not exist (ocean)
    failed: HashMap<String, (Instant, u32)>, // last failed fetch / decode and the failures so far
    order: VecDeque<String>,  // insertion order for simple eviction
}

pub struct TerrainProvider {
    client: reqwest::Client,
    cache_dir: PathBuf,
    state: Mutex<CacheState>,
    /// Serializes tile loads so concurrent requests coalesce (no redundant
    /// decode of the same tile) and CPU/IO load stays bounded.
    load_lock: tokio::sync::Mutex<()>,
}

impl TerrainProvider {
    pub fn new() -> Self {
        let cache_dir = resolve_terrain_cache_dir();
        std::fs::create_dir_all(&cache_dir).ok();
        TerrainProvider {
            client: reqwest::Client::builder()
                .user_agent(crate::user_agent::user_agent("terrain"))
                // Bound every DEM fetch: a stalled connection must NOT hang forever while
                // holding `load_lock` (which serializes all tile loads) — that would freeze
                // every terrain call (both HUD widgets + mission + geoid) for the whole replay.
                .connect_timeout(Duration::from_secs(8))
                .timeout(Duration::from_secs(60))
                .build()
                .unwrap_or_default(),
            cache_dir,
            state: Mutex::new(CacheState {
                tiles: HashMap::new(),
                missing: HashSet::new(),
                failed: HashMap::new(),
                order: VecDeque::new(),
            }),
            load_lock: tokio::sync::Mutex::new(()),
        }
    }

    fn cached(&self, key: &str) -> Option<Arc<TileData>> {
        self.state.lock().unwrap().tiles.get(key).cloned()
    }

    /// Known sea, or a failed tile (`retry`: only inside its retry window).
    fn known_miss(&self, key: &str, retry: bool) -> Option<TileMiss> {
        let st = self.state.lock().unwrap();
        if st.missing.contains(key) {
            return Some(TileMiss::NoTile);
        }
        st.failed.get(key).filter(|(at, n)| !retry || at.elapsed() < retry_after(*n)).map(|_| TileMiss::Failed)
    }

    fn insert_tile(&self, key: String, tile: Arc<TileData>) {
        let mut st = self.state.lock().unwrap();
        st.tiles.insert(key.clone(), tile);
        st.order.push_back(key);
        while st.order.len() > MAX_CACHED_TILES {
            if let Some(old) = st.order.pop_front() {
                st.tiles.remove(&old);
            }
        }
    }

    /// Elevation (metres ≈ MSL) at lat/lon, or None if unavailable. A tile that failed is not tried again here.
    pub async fn elevation(&self, lat: f64, lon: f64) -> Option<f32> {
        self.tile(&tile_name(lat, lon), false).await.ok()?.sample(lat, lon)
    }

    /// Like `elevation`, telling sea, a void and a failed fetch apart; a failed tile is tried again after
    /// `FAILED_RETRY_AFTER`.
    pub async fn sample(&self, lat: f64, lon: f64) -> TerrainSample {
        match self.tile(&tile_name(lat, lon), true).await {
            // A point past the extent of the tile named after it counts as a void (the consumer fills it).
            Ok(t) => t.sample_checked(lat, lon).unwrap_or(TerrainSample::Void),
            Err(TileMiss::NoTile) => TerrainSample::NoTile,
            Err(TileMiss::Failed) => TerrainSample::Unavailable,
        }
    }

    async fn tile(&self, key: &str, retry: bool) -> Result<Arc<TileData>, TileMiss> {
        // Fast path: cached, sea, or failed inside its retry window (no blocking, no await)
        if let Some(t) = self.cached(key) {
            return Ok(t);
        }
        if let Some(miss) = self.known_miss(key, retry) {
            return Err(miss);
        }

        // Slow path: serialize loads so concurrent callers coalesce.
        let _guard = self.load_lock.lock().await;
        // Re-check — another task may have loaded it while we waited for the lock.
        if let Some(t) = self.cached(key) {
            return Ok(t);
        }
        if let Some(miss) = self.known_miss(key, retry) {
            return Err(miss);
        }

        let loaded = self.load_tile(key).await;
        let mut st = self.state.lock().unwrap();
        match loaded {
            Ok(tile) => {
                st.failed.remove(key);
                drop(st);
                self.insert_tile(key.to_string(), tile.clone());
                Ok(tile)
            }
            Err(TileMiss::NoTile) => {
                st.missing.insert(key.to_string());
                Err(TileMiss::NoTile)
            }
            Err(TileMiss::Failed) => {
                let n = st.failed.get(key).map_or(0, |(_, n)| *n);
                st.failed.insert(key.to_string(), (Instant::now(), n.saturating_add(1)));
                Err(TileMiss::Failed)
            }
        }
    }

    /// Total bytes + file count of the on-disk terrain tile cache (`*.tif`).
    pub fn cache_stats(&self) -> (u64, usize) {
        let mut bytes = 0u64;
        let mut count = 0usize;
        if let Ok(entries) = std::fs::read_dir(&self.cache_dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().and_then(|e| e.to_str()) == Some("tif") {
                    if let Ok(meta) = entry.metadata() {
                        bytes += meta.len();
                        count += 1;
                    }
                }
            }
        }
        (bytes, count)
    }

    /// Delete all on-disk terrain tiles and clear the in-memory caches. Returns files removed.
    pub fn clear_cache(&self) -> usize {
        let mut removed = 0usize;
        if let Ok(entries) = std::fs::read_dir(&self.cache_dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().and_then(|e| e.to_str()) == Some("tif")
                    && std::fs::remove_file(&path).is_ok()
                {
                    removed += 1;
                }
            }
        }
        // Drop decoded tiles and the sea / failed marks so cleared tiles re-download on demand.
        if let Ok(mut st) = self.state.lock() {
            st.tiles.clear();
            st.missing.clear();
            st.failed.clear();
            st.order.clear();
        }
        removed
    }

    /// Elevations (m ≈ MSL) of many points in one IPC round-trip; loads stay serialized via `elevation()`'s
    /// `load_lock`, so points sharing a tile never race duplicate 42 MB downloads.
    pub async fn elevations(&self, points: &[(f64, f64)]) -> Vec<Option<f32>> {
        let mut out = Vec::with_capacity(points.len());
        for &(lat, lon) in points {
            out.push(self.elevation(lat, lon).await);
        }
        out
    }

    /// Sample terrain along a polyline of waypoints at `spacing_m` ground spacing.
    /// Returns cumulative-distance samples (including the exact waypoint positions).
    pub async fn profile(&self, points: &[(f64, f64)], spacing_m: f64) -> Vec<ProfileSample> {
        let mut out: Vec<ProfileSample> = Vec::new();
        if points.is_empty() {
            return out;
        }
        let spacing = spacing_m.max(1.0);
        let mut cumulative = 0.0_f64;

        // first point
        out.push(ProfileSample {
            dist_m: 0.0,
            lat: points[0].0,
            lon: points[0].1,
            elev_m: self.elevation(points[0].0, points[0].1).await,
        });

        for w in points.windows(2) {
            let (lat0, lon0) = w[0];
            let (lat1, lon1) = w[1];
            let seg = haversine_m(lat0, lon0, lat1, lon1);
            let steps = (seg / spacing).floor() as usize;
            for s in 1..=steps {
                let t = (s as f64 * spacing) / seg;
                if t >= 1.0 {
                    break;
                }
                let lat = lat0 + (lat1 - lat0) * t;
                let lon = lon0 + (lon1 - lon0) * t;
                out.push(ProfileSample {
                    dist_m: cumulative + s as f64 * spacing,
                    lat,
                    lon,
                    elev_m: self.elevation(lat, lon).await,
                });
            }
            cumulative += seg;
            out.push(ProfileSample {
                dist_m: cumulative,
                lat: lat1,
                lon: lon1,
                elev_m: self.elevation(lat1, lon1).await,
            });
        }
        out
    }

    /// Sample terrain over a forward fan (polar grid) for the terrain-radar widget.
    /// `heading_deg` is true bearing; the fan spans ±`half_angle_deg`. Each cell is
    /// sampled at its angular + radial centre. Row-major `[ang_cell][rad_cell]`.
    #[allow(clippy::too_many_arguments)] // fan geometry params mirror the terrain_fan command
    pub async fn fan(
        &self,
        lat: f64,
        lon: f64,
        heading_deg: f64,
        half_angle_deg: f64,
        range_m: f64,
        ang_cells: usize,
        rad_cells: usize,
    ) -> TerrainFan {
        let ang = ang_cells.max(1);
        let rad = rad_cells.max(1);
        let range = range_m.max(1.0);
        let mut elev = Vec::with_capacity(ang * rad);
        for a in 0..ang {
            // angular centre of this cell, 0..1 across the fan (left → right)
            let frac = (a as f64 + 0.5) / ang as f64;
            let bearing = heading_deg - half_angle_deg + 2.0 * half_angle_deg * frac;
            for b in 0..rad {
                let dist = range * (b as f64 + 0.5) / rad as f64;
                let (clat, clon) = dest_point(lat, lon, bearing, dist);
                elev.push(self.elevation(clat, clon).await);
            }
        }
        TerrainFan { ang_cells: ang, rad_cells: rad, range_m: range, elev }
    }

    /// Fetch (disk-cached) + decode a tile. The CPU-bound decode runs on the blocking thread pool so it never
    /// stalls the async runtime's worker threads.
    async fn load_tile(&self, key: &str) -> Result<Arc<TileData>, TileMiss> {
        let bytes = self.tile_bytes(key).await?;
        let key_owned = key.to_string();
        let decoded = tauri::async_runtime::spawn_blocking(move || decode_tile(&bytes)).await;
        match decoded {
            Ok(Ok(t)) => Ok(Arc::new(t)),
            Ok(Err(e)) => {
                eprintln!("[terrain] decode failed for {key_owned}: {e}");
                log::warn!("Terrain tile {key_owned} not decoded: {e}");
                Err(TileMiss::Failed)
            }
            Err(e) => {
                eprintln!("[terrain] decode task failed for {key_owned}: {e}");
                log::warn!("Terrain tile {key_owned} not decoded: {e}");
                Err(TileMiss::Failed)
            }
        }
    }

    /// Raw .tif bytes for a tile: disk cache → else HTTP GET (and cache to disk).
    /// Blocking disk I/O (≈42 MB) is offloaded to the blocking thread pool.
    async fn tile_bytes(&self, key: &str) -> Result<Vec<u8>, TileMiss> {
        let path = self.cache_dir.join(format!("{key}.tif"));

        let read_path = path.clone();
        if let Ok(Ok(b)) =
            tauri::async_runtime::spawn_blocking(move || std::fs::read(&read_path)).await
        {
            return Ok(b);
        }

        let url = format!("{BASE_URL}/{key}/{key}.tif");
        eprintln!("[terrain] fetching {url}");
        // The error text without its URL: the tile name says which one.
        let failed = |cause: &dyn std::fmt::Display| {
            log::warn!("Terrain tile {key} not fetched: {cause}");
            TileMiss::Failed
        };
        let resp = self.client.get(&url).send().await.map_err(|e| failed(&e.without_url()))?;
        let status = resp.status();
        if !status.is_success() {
            // The bucket answers 404 for a degree without a tile (ocean); a 403 is a proxy or a blocked host.
            if status == reqwest::StatusCode::NOT_FOUND {
                return Err(TileMiss::NoTile);
            }
            return Err(failed(&format_args!("HTTP {status}")));
        }
        let bytes = resp.bytes().await.map_err(|e| failed(&e.without_url()))?.to_vec();

        let write_path = path.clone();
        let write_bytes = bytes.clone();
        tauri::async_runtime::spawn_blocking(move || {
            std::fs::write(&write_path, &write_bytes).ok();
        })
        .await
        .ok();

        Ok(bytes)
    }
}

impl Default for TerrainProvider {
    fn default() -> Self {
        Self::new()
    }
}

/// Copernicus GLO-30 tile name for the 1° cell containing lat/lon.
/// e.g. (47.5, 11.2) → "Copernicus_DSM_COG_10_N47_00_E011_00_DEM"
fn tile_name(lat: f64, lon: f64) -> String {
    let lat_i = lat.floor() as i32;
    let lon_i = lon.floor() as i32;
    let ns = if lat_i >= 0 { 'N' } else { 'S' };
    let ew = if lon_i >= 0 { 'E' } else { 'W' };
    format!(
        "Copernicus_DSM_COG_10_{}{:02}_00_{}{:03}_00_DEM",
        ns,
        lat_i.unsigned_abs(),
        ew,
        lon_i.unsigned_abs()
    )
}

/// Decode a GeoTIFF DEM tile into a Float32 grid + geographic transform.
fn decode_tile(bytes: &[u8]) -> Result<TileData, String> {
    let mut dec = Decoder::new(Cursor::new(bytes)).map_err(|e| e.to_string())?;
    let (width, height) = dec.dimensions().map_err(|e| e.to_string())?;

    // GeoTIFF georeferencing tags (non-baseline → read by numeric id):
    //   33550 ModelPixelScaleTag  = [scaleX, scaleY, scaleZ]
    //   33922 ModelTiepointTag     = [i, j, k, x, y, z]  (pixel i,j → geo x,y)
    let scale = dec
        .find_tag(Tag::ModelPixelScaleTag)
        .map_err(|e| e.to_string())?
        .ok_or("missing ModelPixelScaleTag")?
        .into_f64_vec()
        .map_err(|e| e.to_string())?;
    let tie = dec
        .find_tag(Tag::ModelTiepointTag)
        .map_err(|e| e.to_string())?
        .ok_or("missing ModelTiepointTag")?
        .into_f64_vec()
        .map_err(|e| e.to_string())?;

    if scale.len() < 2 || tie.len() < 6 {
        return Err("malformed geo tags".into());
    }
    let px_lon = scale[0].abs();
    let px_lat = scale[1].abs();
    // pixel (tie[0],tie[1]) maps to (tie[3],tie[4]); GLO-30 has i=j=0 → top-left
    let origin_lon = tie[3] - tie[0] * px_lon;
    let origin_lat = tie[4] + tie[1] * px_lat;

    let grid = match dec.read_image().map_err(|e| e.to_string())? {
        DecodingResult::F32(v) => v,
        DecodingResult::F64(v) => v.into_iter().map(|x| x as f32).collect(),
        DecodingResult::I16(v) => v.into_iter().map(|x| x as f32).collect(),
        DecodingResult::U16(v) => v.into_iter().map(|x| x as f32).collect(),
        _ => return Err("unexpected DEM sample format".into()),
    };

    let (w, h) = (width as usize, height as usize);
    if grid.len() != w * h {
        return Err(format!("grid size {} != {}×{}", grid.len(), w, h));
    }

    Ok(TileData {
        width: w,
        height: h,
        grid,
        origin_lon,
        origin_lat,
        px_lon,
        px_lat,
    })
}

/// Destination point from (lat, lon) along `bearing_deg` (true) at `dist_m`,
/// great-circle (matches the frontend's `destPoint`).
fn dest_point(lat: f64, lon: f64, bearing_deg: f64, dist_m: f64) -> (f64, f64) {
    const R: f64 = 6_371_000.0;
    let br = bearing_deg.to_radians();
    let p1 = lat.to_radians();
    let l1 = lon.to_radians();
    let dr = dist_m / R;
    let p2 = (p1.sin() * dr.cos() + p1.cos() * dr.sin() * br.cos()).asin();
    let l2 = l1 + (br.sin() * dr.sin() * p1.cos()).atan2(dr.cos() - p1.sin() * p2.sin());
    (p2.to_degrees(), l2.to_degrees())
}

/// Great-circle distance in metres.
fn haversine_m(lat0: f64, lon0: f64, lat1: f64, lon1: f64) -> f64 {
    const R: f64 = 6_371_000.0;
    let (p0, p1) = (lat0.to_radians(), lat1.to_radians());
    let dlat = (lat1 - lat0).to_radians();
    let dlon = (lon1 - lon0).to_radians();
    let a = (dlat / 2.0).sin().powi(2) + p0.cos() * p1.cos() * (dlon / 2.0).sin().powi(2);
    2.0 * R * a.sqrt().asin()
}

/// Terrain tile cache directory. Mirrors the DB path policy: portable marker
/// next to the exe → `<exe>/data/terrain`, else platform AppData.
fn resolve_terrain_cache_dir() -> PathBuf {
    if let Some(exe_dir) = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|p| p.to_path_buf()))
    {
        if exe_dir.join(".portable").exists() {
            return exe_dir.join("data").join("terrain");
        }
    }
    #[cfg(target_os = "windows")]
    {
        if let Ok(appdata) = std::env::var("APPDATA") {
            return PathBuf::from(appdata).join("kite-gc").join("terrain");
        }
    }
    #[cfg(target_os = "linux")]
    {
        if let Ok(home) = std::env::var("HOME") {
            return PathBuf::from(home)
                .join(".local")
                .join("share")
                .join("kite-gc")
                .join("terrain");
        }
    }
    // iOS shares the macOS layout; `HOME` is the app sandbox container root there.
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    {
        if let Ok(home) = std::env::var("HOME") {
            return PathBuf::from(home)
                .join("Library")
                .join("Application Support")
                .join("kite-gc")
                .join("terrain");
        }
    }
    // Android: app-private storage — see `android::app_data_dir`. The DEM tile cache is the largest
    // thing Kite writes, and app-private storage is also what gets cleared by "Clear cache" / uninstall.
    #[cfg(target_os = "android")]
    {
        return crate::android::app_data_dir().join("terrain");
    }
    #[allow(unreachable_code)]
    PathBuf::from("terrain")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tile_naming() {
        assert_eq!(tile_name(47.5, 11.2), "Copernicus_DSM_COG_10_N47_00_E011_00_DEM");
        assert_eq!(tile_name(-0.5, -4.3), "Copernicus_DSM_COG_10_S01_00_W005_00_DEM");
        assert_eq!(tile_name(0.0, 0.0), "Copernicus_DSM_COG_10_N00_00_E000_00_DEM");
    }

    /// 4×4 tile with 0.25° pixels covering exactly 1°: the last sample sits at
    /// 0.75°, the tile's extent ends at 1.0°.
    fn quarter_degree_tile() -> TileData {
        let mut grid = vec![0.0f32; 16];
        for (i, v) in grid.iter_mut().enumerate() {
            *v = 100.0 + i as f32; // every sample distinct
        }
        TileData { width: 4, height: 4, grid, origin_lon: 11.0, origin_lat: 48.0, px_lon: 0.25, px_lat: 0.25 }
    }

    #[test]
    fn sample_covers_the_last_pixel_strip() {
        let t = quarter_degree_tile();
        // Beyond the last sample but inside the tile's extent → the edge sample, not a hole.
        assert_eq!(t.sample(47.05, 11.9), Some(115.0));
        // The edges of that strip clamp too.
        assert_eq!(t.sample(48.0, 11.9), Some(103.0));
        assert_eq!(t.sample(47.05, 11.0), Some(112.0));
        // On the next tile's first sample → not ours.
        assert_eq!(t.sample(47.05, 12.0), None);
        assert_eq!(t.sample(47.0, 11.5), None);
        assert_eq!(t.sample(48.1, 11.5), None);
        // Ordinary interior point still interpolates.
        assert_eq!(t.sample(47.875, 11.125), Some(102.5));
    }

    #[test]
    fn a_nodata_corner_makes_a_void() {
        let mut t = quarter_degree_tile();
        t.grid[5] = -32767.0; // row 1, column 1
        assert_eq!(t.sample_checked(47.7, 11.3), Some(TerrainSample::Void), "(5) is a corner of this cell");
        assert_eq!(t.sample_checked(47.1, 11.8), Some(TerrainSample::Height(t.sample(47.1, 11.8).unwrap())));
        t.grid[5] = f32::NAN;
        assert_eq!(t.sample_checked(47.7, 11.3), Some(TerrainSample::Void));
        assert_eq!(t.sample_checked(46.5, 11.3), None, "outside the tile");
    }

    #[test]
    fn failed_tiles_back_off_up_to_a_cap() {
        let secs: Vec<u64> = (1..=8).map(|n| retry_after(n).as_secs()).collect();
        assert_eq!(secs, vec![30, 60, 120, 240, 480, 960, 960, 960]);
        assert_eq!(retry_after(0).as_secs(), 30, "no failure yet counts as the first");
    }

    #[test]
    fn haversine_sanity() {
        // ~111 km per degree of latitude
        let d = haversine_m(48.0, 11.0, 49.0, 11.0);
        assert!((d - 111_195.0).abs() < 500.0, "got {d}");
    }

    // Network spike: fetch + decode a real Copernicus GLO-30 tile and sample a
    // known point. Validates DEFLATE + floating-point predictor (PREDICTOR=3)
    // decoding end-to-end. Run with: cargo test -- --ignored --nocapture
    #[tokio::test]
    #[ignore]
    async fn decode_real_tile_zugspitze() {
        let p = TerrainProvider::new();
        // Zugspitze summit ≈ 47.421°N, 10.985°E, ~2962 m
        let e = p.elevation(47.421, 10.985).await;
        println!("Zugspitze elevation sample: {e:?}");
        let v = e.expect("expected an elevation sample");
        assert!((2000.0..3200.0).contains(&v), "implausible elevation {v}");
    }
}
