// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// Answers an ArduPilot vehicle's TERRAIN_REQUEST with TERRAIN_DATA from Kite's DEM: one paced task per link, started
// by the link's first request; the handler sends what it hands back.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{mpsc as std_mpsc, Arc};
use std::time::{Duration, Instant};

use ::mavlink::ardupilotmega::{MavCmd, MavMessage, COMMAND_LONG_DATA, TERRAIN_DATA_DATA, TERRAIN_REQUEST_DATA};
use serde::Serialize;
use tokio::sync::mpsc as tokio_mpsc;

use super::grid::{self, Block, BLOCK_SIZE_X, BLOCK_SIZE_Y, SUBGRID, SUBGRIDS_Y};
use crate::terrain::{TerrainProvider, TerrainSample};
use crate::vehicle_registry::emitter::VehicleEmitter;

/// TERRAIN_DATA per second and link. The FC sets no limit; other ground stations send 12.
pub const TERRAIN_DATA_PER_SECOND: u64 = 12;
/// Blocks whose heights are kept; a block with unfetchable parts is sampled again after `PARTIAL_REUSE`.
const BLOCK_CACHE: usize = 6;
const PARTIAL_REUSE: Duration = Duration::from_secs(2);

const MSG_TERRAIN_REQUEST: f32 = 133.0;

/// A block as a request names it: SW corner (degE7) and spacing.
pub(crate) type BlockKey = (i32, i32, u16);

// A MavMessage per TERRAIN_DATA, drained at once by the handler: boxing would buy nothing.
#[allow(clippy::large_enum_variant)]
pub(crate) enum SupplyOut {
    Send(MavMessage),
    /// Kite has no terrain for part of this block (fetch failed, or no real height in it): those sub-grids stay unanswered.
    Unavailable(BlockKey),
}

/// MAV_CMD_SET_MESSAGE_INTERVAL for TERRAIN_REQUEST (2 s): a copter does not stream it by default. Per link and in
/// RAM on the FC; a later REQUEST_DATA_STREAM for EXTRA3 overwrites it. A TERRAIN_CHECK is answered without a stream.
pub(crate) fn stream_requests(sysid: u8) -> [MavMessage; 1] {
    let cmd = |id: f32, interval_us: f32| MavMessage::COMMAND_LONG(COMMAND_LONG_DATA {
        target_system: sysid,
        target_component: 1, // MAV_COMP_ID_AUTOPILOT1, as streamrates.rs
        command: MavCmd::MAV_CMD_SET_MESSAGE_INTERVAL,
        confirmation: 0,
        param1: id,
        param2: interval_us,
        param3: 0.0,
        param4: 0.0,
        param5: 0.0,
        param6: 0.0,
        param7: 0.0,
    });
    [cmd(MSG_TERRAIN_REQUEST, 2_000_000.0)]
}

/// The handler's side of the link's responder task, spawned by the first request; the task ends when this is dropped.
pub(crate) struct TerrainSupply {
    emitter: VehicleEmitter,
    req_tx: Option<tokio_mpsc::UnboundedSender<TERRAIN_REQUEST_DATA>>,
    out_rx: Option<std_mpsc::Receiver<SupplyOut>>,
}

impl TerrainSupply {
    pub(crate) fn new(emitter: VehicleEmitter) -> Self {
        Self { emitter, req_tx: None, out_rx: None }
    }

    pub(crate) fn on_request(&mut self, req: &TERRAIN_REQUEST_DATA) {
        if self.req_tx.is_none() {
            let (req_tx, req_rx) = tokio_mpsc::unbounded_channel();
            let (out_tx, out_rx) = std_mpsc::channel();
            tauri::async_runtime::spawn(run(self.emitter.clone(), req_rx, out_tx));
            self.req_tx = Some(req_tx);
            self.out_rx = Some(out_rx);
        }
        if self.req_tx.as_ref().is_some_and(|tx| tx.send(req.clone()).is_err()) {
            self.req_tx = None;
            self.out_rx = None;
        }
    }

    pub(crate) fn drain(&mut self) -> Vec<SupplyOut> {
        let Some(rx) = &self.out_rx else { return Vec::new() };
        rx.try_iter().collect()
    }
}

/// Pending sub-grids per block, oldest block first. A new request for a queued block replaces its mask: the FC
/// re-sends what is still missing every 2 s.
#[derive(Default)]
pub(crate) struct RequestQueue {
    entries: VecDeque<(BlockKey, u64)>,
}

impl RequestQueue {
    pub(crate) fn accept(&mut self, key: BlockKey, mask: u64) {
        let mask = mask & grid::ALL_BITS;
        match self.entries.iter().position(|(k, _)| *k == key) {
            Some(i) if mask == 0 => {
                self.entries.remove(i);
            }
            Some(i) => self.entries[i].1 = mask,
            None if mask != 0 => self.entries.push_back((key, mask)),
            None => {}
        }
    }

    /// The front block and its lowest pending bit.
    pub(crate) fn next(&self) -> Option<(BlockKey, u8)> {
        self.entries.front().map(|(k, m)| (*k, m.trailing_zeros() as u8))
    }

    pub(crate) fn clear(&mut self, key: BlockKey, bits: u64) {
        if let Some(i) = self.entries.iter().position(|(k, _)| *k == key) {
            self.entries[i].1 &= !bits;
            if self.entries[i].1 == 0 {
                self.entries.remove(i);
            }
        }
    }

    pub(crate) fn mask(&self, key: BlockKey) -> u64 {
        self.entries.iter().find(|(k, _)| *k == key).map_or(0, |(_, m)| *m)
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// `cells[i * 32 + j]`, i north, j east.
fn cell_index(i: u32, j: u32) -> usize {
    (i * BLOCK_SIZE_Y + j) as usize
}

/// Only a real height counts. A point without a tile is bridged like a void: at a coast the neighbours err high, the
/// safe side, and a land area the data set lacks gets its neighbours' heights instead of sea level.
fn known(s: TerrainSample) -> Option<f64> {
    match s {
        TerrainSample::Height(h) => Some(h as f64),
        TerrainSample::NoTile | TerrainSample::Void | TerrainSample::Unavailable => None,
    }
}

/// The 16 heights of sub-grid `bit` in TERRAIN_DATA order, whole metres. None when part of it could not be fetched
/// or the block holds no real height at all. A gap takes the inverse-distance mean of the sub-grid's known points,
/// else the block's nearest known point.
pub(crate) fn subgrid_heights(cells: &[TerrainSample], bit: u8) -> Option<[i16; 16]> {
    if !cells.iter().any(|s| known(*s).is_some()) {
        return None;
    }
    let (row, col) = (bit as u32 / SUBGRIDS_Y, bit as u32 % SUBGRIDS_Y);
    let at = |x: u32, y: u32| cells[cell_index(SUBGRID * row + x, SUBGRID * col + y)];
    let mut sub = [(0u32, 0u32, TerrainSample::Void); 16];
    for x in 0..SUBGRID {
        for y in 0..SUBGRID {
            sub[(SUBGRID * x + y) as usize] = (x, y, at(x, y));
        }
    }
    if sub.iter().any(|(.., s)| *s == TerrainSample::Unavailable) {
        return None;
    }
    let mut out = [0i16; 16];
    for (k, &(x, y, s)) in sub.iter().enumerate() {
        let h = match known(s) {
            Some(h) => h,
            None => {
                let (mut wsum, mut vsum) = (0.0, 0.0);
                for &(x2, y2, s2) in &sub {
                    if let Some(v) = known(s2) {
                        let w = 1.0 / ((x2 as f64 - x as f64).powi(2) + (y2 as f64 - y as f64).powi(2));
                        wsum += w;
                        vsum += w * v;
                    }
                }
                if wsum > 0.0 {
                    vsum / wsum
                } else {
                    nearest_known(cells, SUBGRID * row + x, SUBGRID * col + y)?
                }
            }
        };
        out[k] = h.round().clamp(i16::MIN as f64, i16::MAX as f64) as i16;
    }
    Some(out)
}

fn nearest_known(cells: &[TerrainSample], i: u32, j: u32) -> Option<f64> {
    let mut best: Option<(u32, f64)> = None;
    for i2 in 0..BLOCK_SIZE_X {
        for j2 in 0..BLOCK_SIZE_Y {
            let Some(v) = known(cells[cell_index(i2, j2)]) else { continue };
            let d = i.abs_diff(i2).pow(2) + j.abs_diff(j2).pow(2);
            if best.is_none_or(|(bd, _)| d < bd) {
                best = Some((d, v));
            }
        }
    }
    best.map(|(_, v)| v)
}

async fn sample_block(provider: &TerrainProvider, block: &Block) -> Vec<TerrainSample> {
    let mut cells = Vec::with_capacity((BLOCK_SIZE_X * BLOCK_SIZE_Y) as usize);
    for i in 0..BLOCK_SIZE_X {
        for j in 0..BLOCK_SIZE_Y {
            let (lat, lon) = block.point(i as f64, j as f64);
            cells.push(provider.sample(lat, lon).await);
        }
    }
    cells
}

/// Debug Monitor snapshot (`debug-terrain-supply`), per link.
#[derive(Serialize, Default, Clone)]
#[serde(rename_all = "camelCase")]
struct SupplyStats {
    requests: u64,
    messages: u64,
    blocks_completed: u64,
    blocks_unavailable: u64,
    last_request: Option<LastRequest>,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct LastRequest {
    lat: f64,
    lon: f64,
    spacing: u16,
    bits: u32,
}

struct CachedBlock {
    key: BlockKey,
    cells: Arc<Vec<TerrainSample>>,
    complete: bool,
    at: Instant,
}

#[derive(Default)]
struct Responder {
    queue: RequestQueue,
    cache: VecDeque<CachedBlock>,
    sent: HashMap<BlockKey, u64>,
    completed: HashSet<BlockKey>,
    warned: HashSet<BlockKey>,
    answering: bool,
    stats: SupplyStats,
}

impl Responder {
    fn accept(&mut self, r: &TERRAIN_REQUEST_DATA) {
        self.queue.accept((r.lat, r.lon, r.grid_spacing), r.mask);
        self.stats.requests += 1;
        self.stats.last_request = Some(LastRequest {
            lat: r.lat as f64 * 1e-7,
            lon: r.lon as f64 * 1e-7,
            spacing: r.grid_spacing,
            bits: (r.mask & grid::ALL_BITS).count_ones(),
        });
    }

    async fn cells(&mut self, provider: &TerrainProvider, key: BlockKey, block: &Block) -> Arc<Vec<TerrainSample>> {
        if let Some(i) = self.cache.iter().position(|c| c.key == key && (c.complete || c.at.elapsed() < PARTIAL_REUSE)) {
            return self.cache[i].cells.clone();
        }
        let cells = Arc::new(sample_block(provider, block).await);
        self.cache.retain(|c| c.key != key);
        let complete = !cells.contains(&TerrainSample::Unavailable);
        self.cache.push_back(CachedBlock { key, cells: cells.clone(), complete, at: Instant::now() });
        while self.cache.len() > BLOCK_CACHE {
            self.cache.pop_front();
        }
        cells
    }

    /// Returns whether the block has now had every sub-grid answered once.
    fn note_sent(&mut self, key: BlockKey, bit: u8) -> bool {
        self.stats.messages += 1;
        let sent = self.sent.entry(key).or_default();
        *sent |= 1 << bit;
        if *sent != grid::ALL_BITS {
            return false;
        }
        // Also for a block answered in full before (requested again): its entry must not linger.
        self.sent.remove(&key);
        let first = self.completed.insert(key);
        if first {
            self.stats.blocks_completed += 1;
        }
        first
    }
}

fn emit_stats(emitter: &VehicleEmitter, stats: &SupplyStats) {
    if crate::debug_mode::enabled() {
        let _ = emitter.emit("debug-terrain-supply", stats);
    }
}

async fn run(
    emitter: VehicleEmitter,
    mut req_rx: tokio_mpsc::UnboundedReceiver<TERRAIN_REQUEST_DATA>,
    out_tx: std_mpsc::Sender<SupplyOut>,
) {
    use tauri::Manager;
    let app = emitter.app().clone();
    let Some(provider) = app.try_state::<TerrainProvider>() else {
        log::warn!("Terrain supply: no terrain provider, TERRAIN_REQUEST stays unanswered");
        return;
    };
    let period = Duration::from_millis(1000 / TERRAIN_DATA_PER_SECOND);
    let mut st = Responder::default();
    loop {
        if st.queue.is_empty() {
            match req_rx.recv().await {
                Some(r) => st.accept(&r),
                None => return,
            }
            emit_stats(&emitter, &st.stats);
        }
        loop {
            match req_rx.try_recv() {
                Ok(r) => {
                    st.accept(&r);
                    emit_stats(&emitter, &st.stats);
                }
                Err(tokio_mpsc::error::TryRecvError::Empty) => break,
                Err(tokio_mpsc::error::TryRecvError::Disconnected) => return,
            }
        }
        let Some((key, bit)) = st.queue.next() else { continue };
        let Some(block) = Block::from_corner(key.0, key.1, key.2) else {
            if st.warned.insert(key) {
                log::warn!("Terrain supply: TERRAIN_REQUEST for {},{} spacing {} names no block corner Kite knows, not answered", key.0, key.1, key.2);
            }
            st.queue.clear(key, grid::ALL_BITS);
            continue;
        };
        let cells = st.cells(&provider, key, &block).await;
        match subgrid_heights(&cells, bit) {
            Some(data) => {
                let msg = MavMessage::TERRAIN_DATA(TERRAIN_DATA_DATA { lat: key.0, lon: key.1, grid_spacing: key.2, data, gridbit: bit });
                if out_tx.send(SupplyOut::Send(msg)).is_err() {
                    return;
                }
                st.queue.clear(key, 1 << bit);
                if !st.answering {
                    st.answering = true;
                    log::info!(
                        "Terrain supply: answering TERRAIN_REQUEST on L{} (first block {:.5},{:.5}, spacing {} m)",
                        emitter.link_id(), key.0 as f64 * 1e-7, key.1 as f64 * 1e-7, key.2,
                    );
                }
                if st.note_sent(key, bit) {
                    log::debug!("Terrain supply: block {:.5},{:.5} spacing {} m answered in full", key.0 as f64 * 1e-7, key.1 as f64 * 1e-7, key.2);
                    emit_stats(&emitter, &st.stats);
                }
                tokio::time::sleep(period).await;
            }
            None => {
                // Every sub-grid of this request Kite cannot answer, at once; the FC asks again in 2 s.
                let missing = (0..56u8)
                    .filter(|b| st.queue.mask(key) & (1 << b) != 0 && subgrid_heights(&cells, *b).is_none())
                    .fold(0u64, |m, b| m | (1 << b));
                st.queue.clear(key, missing);
                if st.warned.insert(key) {
                    st.stats.blocks_unavailable += 1;
                    log::warn!(
                        "Terrain supply: no terrain data for the block at {:.5},{:.5} (spacing {} m, {} sub-grids), not answered — the FC asks again",
                        key.0 as f64 * 1e-7, key.1 as f64 * 1e-7, key.2, missing.count_ones(),
                    );
                    emit_stats(&emitter, &st.stats);
                }
                if out_tx.send(SupplyOut::Unavailable(key)).is_err() {
                    return;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY_A: BlockKey = (470_000_000, 110_000_000, 100);
    const KEY_B: BlockKey = (470_215_000, 110_000_000, 100);

    #[test]
    fn a_new_request_for_the_same_block_replaces_its_mask() {
        let mut q = RequestQueue::default();
        q.accept(KEY_A, 0b1111);
        q.accept(KEY_B, 0b1);
        q.accept(KEY_A, 0b1100);
        assert_eq!(q.next(), Some((KEY_A, 2)), "the block keeps its place, lowest pending bit first");
        assert_eq!(q.mask(KEY_A), 0b1100);
        q.clear(KEY_A, 0b0100);
        assert_eq!(q.next(), Some((KEY_A, 3)));
        q.clear(KEY_A, 0b1000);
        assert_eq!(q.next(), Some((KEY_B, 0)), "other blocks queue behind");
        q.accept(KEY_B, 0);
        assert!(q.is_empty(), "an empty mask drops the block");
    }

    #[test]
    fn a_block_answered_again_is_counted_once_and_leaves_no_entry() {
        let mut r = Responder::default();
        let all = |r: &mut Responder| (0..56u8).map(|b| r.note_sent(KEY_A, b)).filter(|d| *d).count();
        assert_eq!(all(&mut r), 1);
        assert!(r.sent.is_empty());
        assert_eq!(all(&mut r), 0, "a second full pass is no new block");
        assert!(r.sent.is_empty());
        assert_eq!((r.stats.blocks_completed, r.stats.messages), (1, 112));
    }

    #[test]
    fn the_mask_is_limited_to_56_bits() {
        let mut q = RequestQueue::default();
        q.accept(KEY_A, u64::MAX);
        assert_eq!(q.mask(KEY_A), grid::ALL_BITS);
        q.accept(KEY_B, 1 << 60);
        assert_eq!(q.mask(KEY_B), 0);
    }

    fn block_of(f: impl Fn(u32, u32) -> TerrainSample) -> Vec<TerrainSample> {
        let mut v = Vec::new();
        for i in 0..BLOCK_SIZE_X {
            for j in 0..BLOCK_SIZE_Y {
                v.push(f(i, j));
            }
        }
        v
    }

    #[test]
    fn heights_are_rounded_in_data_order() {
        let cells = block_of(|i, j| TerrainSample::Height(i as f32 * 100.0 + j as f32 + 0.6));
        // Bit 9: row 1, column 1 → points (4..8, 4..8).
        let d = subgrid_heights(&cells, 9).unwrap();
        assert_eq!(d[0], 405);
        assert_eq!(d[1], 406, "y east is the fast index");
        assert_eq!(d[4], 505, "x north steps by 4");
        assert_eq!(d[15], 708);
    }

    #[test]
    fn heights_clamp() {
        let cells = block_of(|_, _| TerrainSample::Height(99_999.0));
        assert_eq!(subgrid_heights(&cells, 8).unwrap(), [i16::MAX; 16]);
        let cells = block_of(|_, _| TerrainSample::Height(-99_999.0));
        assert_eq!(subgrid_heights(&cells, 8).unwrap(), [i16::MIN; 16]);
    }

    #[test]
    fn a_half_tileless_block_is_bridged_from_the_known_half() {
        // West half (j < 16) lies in a degree without a tile.
        let cells = block_of(|_, j| if j < 16 { TerrainSample::NoTile } else { TerrainSample::Height(400.0 + j as f32) });
        let deep = subgrid_heights(&cells, 0).unwrap();
        assert_eq!(deep[3], 416, "(0,3) takes the nearest known point, (0,16)");
        assert!(deep.iter().all(|h| *h >= 416), "no zero anywhere: {deep:?}");
        // A sub-grid straddling nothing known in it still gets the nearest real height.
        assert!(subgrid_heights(&cells, 3).unwrap().iter().all(|h| *h == 416), "column 3 ends at j = 15");
        assert_eq!(subgrid_heights(&cells, 4).unwrap()[0], 416);
    }

    #[test]
    fn a_block_without_one_real_height_is_not_answered() {
        for gap in [TerrainSample::Void, TerrainSample::NoTile] {
            let cells = block_of(|_, _| gap);
            assert!((0..56u8).all(|b| subgrid_heights(&cells, b).is_none()), "{gap:?}");
        }
        let mixed = block_of(|i, _| if i % 2 == 0 { TerrainSample::NoTile } else { TerrainSample::Void });
        assert!(subgrid_heights(&mixed, 0).is_none());
    }

    #[test]
    fn a_void_is_filled_from_its_subgrid() {
        let cells = block_of(|i, j| if (i, j) == (1, 1) { TerrainSample::Void } else { TerrainSample::Height(200.0) });
        assert_eq!(subgrid_heights(&cells, 0).unwrap()[5], 200);
    }

    #[test]
    fn a_void_subgrid_takes_the_nearest_known_point() {
        let cells = block_of(|i, j| if i < 4 && j < 4 { TerrainSample::Void } else if j == 4 { TerrainSample::Height(321.0) } else { TerrainSample::Height(999.0) });
        assert_eq!(subgrid_heights(&cells, 0).unwrap()[3], 321, "(0,3) is next to column 4");
    }

    #[test]
    fn an_unfetchable_point_leaves_its_subgrid_unanswered() {
        let cells = block_of(|i, j| if (i, j) == (5, 9) { TerrainSample::Unavailable } else { TerrainSample::Height(10.0) });
        assert!(subgrid_heights(&cells, 8 + 2).is_none(), "(5,9) is in row 1, column 2");
        assert!(subgrid_heights(&cells, 8 + 1).is_some());
    }

    #[test]
    fn the_stream_request_names_133() {
        let [m] = stream_requests(7);
        let MavMessage::COMMAND_LONG(c) = m else { panic!("not a COMMAND_LONG") };
        assert_eq!(c.command, MavCmd::MAV_CMD_SET_MESSAGE_INTERVAL);
        assert_eq!((c.target_system, c.param1, c.param2), (7, 133.0, 2_000_000.0));
    }
}
