// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// ArduPilot terrain over MAVLink: Kite answers TERRAIN_REQUEST (supply.rs) and can make the FC load the terrain-
// following legs before take-off (presync.rs). ArduPilot only, never on a passive link. Dev-Docs active/ARDUPILOT_TERRAIN_SUPPLY.md.

pub mod grid;
pub mod presync;
pub mod supply;

use std::sync::mpsc;

use ::mavlink::ardupilotmega::{TERRAIN_REPORT_DATA, TERRAIN_REQUEST_DATA};

/// What the handler passes to a running pre-sync.
pub(crate) enum TerrainEvent {
    /// First event after registering: whether the vehicle is an ArduPilot that gets terrain service.
    Capable(bool),
    Request(TERRAIN_REQUEST_DATA),
    Report(TERRAIN_REPORT_DATA),
    /// The supply could not get terrain for part of this block (corner degE7, spacing).
    Unavailable(i32, i32, u16),
    Armed(bool),
}

/// The link's one pre-sync receiver. Only the token that registered may clear it.
#[derive(Default)]
pub(crate) struct TerrainSlot {
    active: Option<(u64, u8, mpsc::Sender<TerrainEvent>)>,
}

impl TerrainSlot {
    pub(crate) fn register(&mut self, sysid: u8, token: u64, tx: mpsc::Sender<TerrainEvent>) {
        if let Some((old, ..)) = self.active.replace((token, sysid, tx)) {
            log::warn!("terrain sync receiver replaced (token {} by {}, sysid={})", old, token, sysid);
        }
    }

    pub(crate) fn unregister(&mut self, token: u64) {
        if self.active.as_ref().is_some_and(|(t, ..)| *t == token) {
            self.active = None;
        }
    }

    /// `sysid` None: an event of the link (the supply), not of one vehicle.
    pub(crate) fn forward(&mut self, sysid: Option<u8>, ev: TerrainEvent) {
        let Some((_, target, tx)) = &self.active else { return };
        if sysid.is_some_and(|s| s != *target) {
            return;
        }
        if tx.send(ev).is_err() {
            self.active = None;
        }
    }

    pub(crate) fn sysid(&self) -> Option<u8> {
        self.active.as_ref().map(|(_, s, _)| *s)
    }
}
