// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// Pre-sync: the FC loads the terrain-following legs block by block (TERRAIN_CHECK until a report shows data and
// nothing pending) and requests what its card lacks; supply.rs answers. Never an unsolicited TERRAIN_DATA: data
// arriving before the FC's disk look-up finished can be lost. One pre-sync at a time.

use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use ::mavlink::ardupilotmega::{MavMessage, TERRAIN_CHECK_DATA};
use serde::Serialize;

use super::grid::{offset_latlng, Block, BLOCK_SIZE_X, BLOCK_SIZE_Y};
use super::TerrainEvent;
use crate::mavlink_proto::handler::MavlinkCommand;
use crate::state::MavTarget;

/// The FC answers a check at once but may still be reading its card: checked again at this pace.
const RECHECK: Duration = Duration::from_millis(500);
/// No TERRAIN_REPORT for a block's check this long after the block started: the FC does not answer checks.
const NO_REPORT_AFTER: Duration = Duration::from_secs(5);
/// No request for the block and no growth of `loaded` this long while something is pending: no card.
const STALL_AFTER: Duration = Duration::from_secs(20);
/// A block not done this long is given up, also while it keeps showing progress (answers lost on the link).
const BLOCK_CEILING: Duration = Duration::from_secs(90);
/// `TERRAIN_OPTIONS` bit 0: the FC requests no terrain data from the GCS.
const OPTION_DISABLE_DOWNLOAD: i32 = 1;
/// Sample points along a leg lie at most this many grid spacings apart.
const SAMPLE_STEP_SPACINGS: f64 = 10.0;
/// `update_surrounding_tiles`: the FC keeps the blocks 0.7 block lengths around the vehicle.
const NEIGHBOUR_FRACTION: f64 = 0.7;

static RUNNING: AtomicBool = AtomicBool::new(false);
static CANCEL: AtomicBool = AtomicBool::new(false);
static NEXT_TOKEN: AtomicU64 = AtomicU64::new(1);

/// `status`: done, cancelled, armed, disconnected or failed; `error`: the failure code (mapped to a locale key in terrainSync.ts).
#[derive(Serialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PresyncResult {
    pub status: &'static str,
    pub error: Option<&'static str>,
    pub spacing: u16,
    pub blocks: u32,
}

impl PresyncResult {
    fn end(status: &'static str, spacing: u16, blocks: u32) -> Self {
        Self { status, error: None, spacing, blocks }
    }
    fn failed(code: &'static str, spacing: u16, blocks: u32) -> Self {
        Self { status: "failed", error: Some(code), spacing, blocks }
    }
}

/// Ends a running pre-sync after the message in flight.
pub fn cancel() {
    if RUNNING.load(Ordering::SeqCst) {
        CANCEL.store(true, Ordering::SeqCst);
    }
}

/// The one running pre-sync. Taken by the command before its worker starts, so a cancel that comes before `run`
/// is kept; dropping it clears both flags.
pub struct RunGuard(());

pub fn begin() -> Result<RunGuard, String> {
    if RUNNING.swap(true, Ordering::SeqCst) {
        return Err("a terrain sync is already running".into());
    }
    CANCEL.store(false, Ordering::SeqCst);
    Ok(RunGuard(()))
}

impl Drop for RunGuard {
    fn drop(&mut self) {
        CANCEL.store(false, Ordering::SeqCst);
        RUNNING.store(false, Ordering::SeqCst);
    }
}

fn cancelled() -> bool {
    CANCEL.load(Ordering::SeqCst)
}

fn haversine_m(a: (f64, f64), b: (f64, f64)) -> f64 {
    const R: f64 = 6_371_000.0;
    let (p0, p1) = (a.0.to_radians(), b.0.to_radians());
    let dlat = (b.0 - a.0).to_radians();
    let dlon = (b.1 - a.1).to_radians();
    let h = (dlat / 2.0).sin().powi(2) + p0.cos() * p1.cos() * (dlon / 2.0).sin().powi(2);
    2.0 * R * h.sqrt().asin()
}

fn wrap180(lon: f64) -> f64 {
    if lon > 180.0 {
        lon - 360.0
    } else if lon < -180.0 {
        lon + 360.0
    } else {
        lon
    }
}

/// Points along each path (degrees), consecutive ones at most `SAMPLE_STEP_SPACINGS` spacings apart, both ends of
/// every segment included.
pub fn sample_points(paths: &[Vec<(f64, f64)>], spacing: u16) -> Vec<(f64, f64)> {
    let step = SAMPLE_STEP_SPACINGS * spacing.max(1) as f64;
    let mut out = Vec::new();
    for path in paths {
        let Some(&last) = path.last() else { continue };
        for w in path.windows(2) {
            let (a, b) = (w[0], w[1]);
            let dlon = wrap180(b.1 - a.1);
            let n = (haversine_m(a, b) / step).ceil().max(1.0) as usize;
            for k in 0..n {
                let t = k as f64 / n as f64;
                out.push((a.0 + (b.0 - a.0) * t, wrap180(a.1 + dlon * t)));
            }
        }
        out.push((last.0, wrap180(last.1)));
    }
    out
}

/// Every block the FC loads along the paths (its 3 x 3 neighbourhood at each sample point), in route order, once.
pub fn block_list(paths: &[Vec<(f64, f64)>], spacing: u16) -> Vec<Block> {
    let s = spacing.max(1) as f64;
    let north = BLOCK_SIZE_X as f64 * NEIGHBOUR_FRACTION * s;
    let east = BLOCK_SIZE_Y as f64 * NEIGHBOUR_FRACTION * s;
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for (lat, lon) in sample_points(paths, spacing) {
        let (lat, lon) = ((lat * 1e7).round() as i32, (lon * 1e7).round() as i32);
        for x in -1..=1 {
            for y in -1..=1 {
                let (l2, o2) = offset_latlng(lat, lon, x as f64 * north, y as f64 * east);
                let b = Block::containing(l2, o2, spacing);
                if seen.insert(b) {
                    out.push(b);
                }
            }
        }
    }
    out
}

/// The handler's terrain receiver for this run; unregisters by its own token on every return path.
struct Session<'a> {
    cmd_tx: &'a mpsc::Sender<MavlinkCommand>,
    token: u64,
    rx: mpsc::Receiver<TerrainEvent>,
}

impl<'a> Session<'a> {
    fn open(target: &'a MavTarget) -> Result<Self, String> {
        let token = NEXT_TOKEN.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = mpsc::channel();
        target.cmd_tx.send(MavlinkCommand::RegisterTerrainReceiver { sysid: target.sysid, token, tx })
            .map_err(|_| "MAVLink handler stopped".to_string())?;
        Ok(Self { cmd_tx: &target.cmd_tx, token, rx })
    }
}

impl Drop for Session<'_> {
    fn drop(&mut self) {
        let _ = self.cmd_tx.send(MavlinkCommand::UnregisterTerrainReceiver { token: self.token });
    }
}

fn send_check(cmd_tx: &mpsc::Sender<MavlinkCommand>, (lat, lon): (i32, i32)) -> bool {
    let (reply_tx, reply_rx) = mpsc::channel();
    let msg = MavMessage::TERRAIN_CHECK(TERRAIN_CHECK_DATA { lat, lon });
    cmd_tx.send(MavlinkCommand::SendMessage { msg, reply: reply_tx }).is_ok()
        && matches!(reply_rx.recv_timeout(Duration::from_secs(5)), Ok(Ok(())))
}

/// Runs to the end (blocking). `progress(done, total, on_card)`: `on_card` = the block was complete without a
/// request for it.
pub fn run(
    _guard: RunGuard,
    target: &MavTarget,
    paths: &[Vec<(f64, f64)>],
    mut progress: impl FnMut(u32, u32, bool),
) -> Result<PresyncResult, String> {
    if target.is_px4() || !target.fc_variant.starts_with("Ardu") {
        return Ok(PresyncResult::failed("not_ardupilot", 0, 0));
    }
    let session = Session::open(target)?;
    match session.rx.recv_timeout(Duration::from_secs(2)) {
        Ok(TerrainEvent::Capable(true)) => {}
        Ok(TerrainEvent::Capable(false)) => return Ok(PresyncResult::failed("not_ardupilot", 0, 0)),
        Err(mpsc::RecvTimeoutError::Disconnected) => return Ok(PresyncResult::end("disconnected", 0, 0)),
        _ => {
            log::warn!("Terrain sync: the MAVLink handler did not take the terrain receiver within 2 s");
            return Ok(PresyncResult::failed("no_check_reply", 0, 0));
        }
    }

    let params = crate::mavlink_proto::params_rt::read_params(
        &target.cmd_tx, target.sysid, &["TERRAIN_ENABLE", "TERRAIN_SPACING", "TERRAIN_OPTIONS"],
    );
    if cancelled() {
        return Ok(PresyncResult::end("cancelled", 0, 0));
    }
    let (Some(enable), Some(spacing)) = (params.get("TERRAIN_ENABLE"), params.get("TERRAIN_SPACING")) else {
        log::warn!("Terrain sync: TERRAIN_ENABLE / TERRAIN_SPACING not reported by sysid={}", target.sysid);
        return Ok(PresyncResult::failed("params_unreadable", 0, 0));
    };
    if enable.round() as i32 == 0 {
        return Ok(PresyncResult::failed("terrain_disabled", 0, 0));
    }
    // Older firmware has no TERRAIN_OPTIONS: then nothing is switched off.
    if params.get("TERRAIN_OPTIONS").is_some_and(|o| o.round() as i32 & OPTION_DISABLE_DOWNLOAD != 0) {
        return Ok(PresyncResult::failed("download_disabled", 0, 0));
    }
    let spacing = spacing.round();
    if !(1.0..=u16::MAX as f32).contains(&spacing) {
        return Ok(PresyncResult::failed("params_unreadable", 0, 0));
    }
    let spacing = spacing as u16;

    let blocks = block_list(paths, spacing);
    let total = blocks.len() as u32;
    log::info!("Terrain sync: {} blocks at spacing {} m for sysid={}", total, spacing, target.sysid);
    progress(0, total, false);

    let started = Instant::now();
    let mut on_card_count = 0u32;
    // Corners this vehicle asked for during the run: only for those does a "no terrain in Kite" end it.
    let mut asked: HashSet<(i32, i32, u16)> = HashSet::new();
    for (n, block) in blocks.iter().enumerate() {
        let check = block.check_point();
        let block_start = Instant::now();
        let mut next_check = block_start;
        let mut progress_at = block_start;
        let mut reported = false;
        let mut prev_loaded: Option<u16> = None;
        let mut pending: u16 = 0;
        let mut requested = false;
        loop {
            if cancelled() {
                log::info!("Terrain sync: cancelled after {} of {} blocks", n, total);
                return Ok(PresyncResult::end("cancelled", spacing, n as u32));
            }
            if Instant::now() >= next_check {
                if !send_check(&target.cmd_tx, check) {
                    log::warn!("Terrain sync: TERRAIN_CHECK could not be sent, stopped after {} of {} blocks", n, total);
                    return Ok(PresyncResult::end("disconnected", spacing, n as u32));
                }
                next_check = Instant::now() + RECHECK;
            }
            match session.rx.recv_timeout(next_check.saturating_duration_since(Instant::now())) {
                Ok(TerrainEvent::Report(r)) if (r.lat, r.lon) == check => {
                    reported = true;
                    if r.spacing != 0 && r.spacing != spacing {
                        log::warn!("Terrain sync: TERRAIN_SPACING changed from {} to {} m during the sync", spacing, r.spacing);
                        return Ok(PresyncResult::failed("spacing_changed", spacing, n as u32));
                    }
                    if prev_loaded.is_some_and(|l| r.loaded > l) {
                        progress_at = Instant::now();
                    }
                    prev_loaded = Some(r.loaded);
                    pending = r.pending;
                    if r.spacing != 0 && r.pending == 0 {
                        break;
                    }
                }
                Ok(TerrainEvent::Request(q)) => {
                    asked.insert((q.lat, q.lon, q.grid_spacing));
                    if block.matches_corner(q.lat, q.lon, q.grid_spacing) {
                        requested = true;
                        progress_at = Instant::now();
                    }
                }
                Ok(TerrainEvent::Unavailable(lat, lon, s)) if asked.contains(&(lat, lon, s)) => {
                    log::warn!("Terrain sync: stopped, no terrain data in Kite for the block at {:.5},{:.5} (spacing {} m)", lat as f64 * 1e-7, lon as f64 * 1e-7, s);
                    return Ok(PresyncResult::failed("no_terrain_data", spacing, n as u32));
                }
                Ok(TerrainEvent::Armed(true)) => {
                    log::info!("Terrain sync: vehicle armed, stopped after {} of {} blocks (the rest streams in flight)", n, total);
                    return Ok(PresyncResult::end("armed", spacing, n as u32));
                }
                Ok(_) | Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => return Ok(PresyncResult::end("disconnected", spacing, n as u32)),
            }
            if !reported && block_start.elapsed() >= NO_REPORT_AFTER {
                log::warn!("Terrain sync: sysid={} sent no TERRAIN_REPORT for block {} within {} s", target.sysid, n + 1, NO_REPORT_AFTER.as_secs());
                return Ok(PresyncResult::failed("no_check_reply", spacing, n as u32));
            }
            if block_start.elapsed() >= BLOCK_CEILING {
                log::warn!("Terrain sync: block {} of {} not done after {} s ({} pending)", n + 1, total, BLOCK_CEILING.as_secs(), pending);
                return Ok(PresyncResult::failed("block_timeout", spacing, n as u32));
            }
            if reported && pending > 0 && progress_at.elapsed() >= STALL_AFTER {
                log::warn!(
                    "Terrain sync: no progress for {} s at block {} of {} ({} pending, no request) — no SD card?",
                    STALL_AFTER.as_secs(), n + 1, total, pending,
                );
                return Ok(PresyncResult::failed("no_storage", spacing, n as u32));
            }
        }
        if !requested {
            on_card_count += 1;
        }
        progress(n as u32 + 1, total, !requested);
    }
    log::info!("Terrain sync: {} blocks done ({} already on the card) in {} s", total, on_card_count, started.elapsed().as_secs());
    Ok(PresyncResult::end("done", spacing, total))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn samples_are_close_enough_and_keep_both_ends() {
        let path = vec![(47.0, 11.0), (47.0, 11.1), (47.05, 11.1)];
        let pts = sample_points(std::slice::from_ref(&path), 30);
        assert_eq!(pts.first(), Some(&path[0]));
        assert_eq!(pts.last(), Some(&path[2]));
        assert!(pts.contains(&path[1]), "a corner of the path is a sample");
        for w in pts.windows(2) {
            assert!(haversine_m(w[0], w[1]) <= 300.0 + 1e-6, "{:?}", w);
        }
    }

    #[test]
    fn samples_cross_the_antimeridian_the_short_way() {
        let pts = sample_points(&[vec![(-16.0, 179.99), (-16.0, -179.99)]], 100);
        assert!(pts.iter().all(|p| p.1.abs() > 179.9), "{:?}", pts);
    }

    #[test]
    fn a_point_in_the_middle_of_a_block_loads_its_3x3_neighbourhood() {
        let centre = Block::containing(474_200_000, 105_000_000, 100);
        let (lat, lon) = centre.point(12.0, 14.0);
        let blocks = block_list(&[vec![(lat, lon)]], 100);
        assert_eq!(blocks.len(), 9);
        assert!(blocks.contains(&centre));
        for b in &blocks {
            assert!(b.gx.abs_diff(centre.gx) <= 1 && b.gy.abs_diff(centre.gy) <= 1, "{b:?}");
        }
    }

    #[test]
    fn blocks_are_listed_once_in_route_order() {
        let leg = vec![(47.40, 10.90), (47.40, 11.05)];
        let once = block_list(std::slice::from_ref(&leg), 100);
        let twice = block_list(&[leg.clone(), leg.clone()], 100);
        assert_eq!(once, twice, "a leg flown twice adds nothing");
        let set: HashSet<_> = once.iter().collect();
        assert_eq!(set.len(), once.len(), "no duplicates");
        // West to east: the first blocks are the start's, the end's block is listed after them.
        let start = Block::containing(474_000_000, 109_000_000, 100);
        let end = Block::containing(474_000_000, 110_500_000, 100);
        let pos = |b: &Block| once.iter().position(|x| x == b).unwrap();
        assert!(pos(&start) < 9);
        assert!(pos(&end) > pos(&start));
        // The reversed leg covers the same blocks.
        let back: HashSet<_> = block_list(&[vec![leg[1], leg[0]]], 100).into_iter().collect();
        assert_eq!(back, once.into_iter().collect());
    }

    #[test]
    fn every_sample_point_is_covered_by_a_listed_block() {
        let leg = vec![(-33.9, -70.2), (-33.7, -70.0)];
        for spacing in [30u16, 100] {
            let blocks: HashSet<_> = block_list(std::slice::from_ref(&leg), spacing).into_iter().collect();
            for (lat, lon) in sample_points(std::slice::from_ref(&leg), spacing) {
                let b = Block::containing((lat * 1e7).round() as i32, (lon * 1e7).round() as i32, spacing);
                assert!(blocks.contains(&b), "{lat},{lon} s{spacing}");
            }
        }
    }

    #[test]
    fn an_empty_path_list_has_no_blocks() {
        assert!(block_list(&[], 100).is_empty());
        assert!(block_list(&[vec![]], 100).is_empty());
    }
}
