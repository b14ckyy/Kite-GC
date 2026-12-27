// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// Flight Recorder — detects arm/disarm transitions and records telemetry.
// Designed to be called from the scheduler thread with each decoded telemetry payload.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use chrono::{DateTime, Utc};
use rusqlite::Connection;

use super::db;
use super::group::{ArmReport, FirstStatusReport, GroupCoordinator, GroupDirective, MemberFile};
use super::group_store;
use super::msp_raw_logger::{MspRawLogger, MspRawSink};
use super::tlog_logger::TlogLogger;
use super::types::{BatteryRecord, Flight, FlightEvent, FlightLogSettings, TelemetryRecord};
use crate::link_status::{TrackPoint, MAX_TRACK_POINTS, MIN_TRACK_SPACING_M};
use crate::msp::FcInfo;
use crate::vehicle_registry::emitter::VehicleEmitter;
use crate::scheduler::telemetry::{
    AirspeedData, AltitudeData, AnalogData, AttitudeData, BatteryInstanceData, GpsData, GpsReceiverData,
    GpsStatsData,
    LinkStatsData, Misc2Data, NavStatusData, SensorStatusData, StatusData, WindData,
};

/// Bit 2 in arming_flags indicates ARMED state
const ARMED_FLAG: u32 = 0x04; // bit 2

/// INAV-style disarm→re-arm grace: a re-arm within this window continues the SAME log (an accidental
/// disarm in flight is one flight, not two). Beyond it, the previous flight is committed and a new
/// session starts. See ADR-041. The group end uses the same grace (`group::GROUP_END_GRACE`).
pub(crate) const REARM_GRACE: Duration = Duration::from_secs(5);

/// Timeline event kinds written to `session_events` (→ `flight_events` at commit).
pub const EVENT_ARM: &str = "arm";
pub const EVENT_DISARM: &str = "disarm";
/// The member's link went away while its group ran (the recorder was suspended, GROUP_FLIGHTS.md §3.2).
pub const EVENT_LINK_LOST: &str = "link_lost";
/// The same aircraft came back and its new recorder adopted the suspended session.
pub const EVENT_LINK_BACK: &str = "link_back";

/// `session_meta.role` values.
const ROLE_SINGLE: &str = "single";
const ROLE_MEMBER: &str = "member";

/// Lowest `GpsData::fix_type` counting as a position fix (3D on the unified `FIX_*` scale). Needed by the
/// group INITIATOR (§5b) and a single flight's recording start (§5e: an arm without it waits armed;
/// continuous raw logging records anyway); it sets the home reference. Group members record regardless.
const MIN_FIX_TYPE_3D: u8 = 2;

/// One armed stretch of a session on its relative timeline (`timestamp_ms`, ms since the session
/// start). Group members record while disarmed too, so their stats count these only (§3.8).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ArmedSegment {
    pub start_ms: i64,
    pub end_ms: i64,
}

/// Pair the arm/disarm events of a session into armed segments. Other event kinds are ignored, as are
/// an arm while armed and a disarm while disarmed. A segment still open at the end closes at `end_ms`
/// (the last sample, or "now" for a live session).
pub fn armed_segments_from(events: &[FlightEvent], end_ms: i64) -> Vec<ArmedSegment> {
    let mut out = Vec::new();
    let mut open: Option<i64> = None;
    for e in events {
        match (e.kind.as_str(), open) {
            (EVENT_ARM, None) => open = Some(e.timestamp_ms),
            (EVENT_DISARM, Some(start)) => {
                out.push(ArmedSegment { start_ms: start, end_ms: e.timestamp_ms.max(start) });
                open = None;
            }
            _ => {}
        }
    }
    if let Some(start) = open {
        out.push(ArmedSegment { start_ms: start, end_ms: end_ms.max(start) });
    }
    out
}

/// Flight statistics over the armed segments of a recorded track (GROUP_FLIGHTS.md §3.8): distance and
/// battery use per segment (no jump across a disarmed gap; a battery swap resets `mah_drawn`). Distances
/// count 3D-fix positions only; max distance is from the home reference (§5e M1).
struct SegmentStats {
    duration_sec: i64,
    max_alt: f64,
    max_speed: f64,
    max_distance: f64,
    total_distance: f64,
    battery_used: Option<u32>,
}

fn stats_over_segments(
    rows: &[db::StatsSample],
    segments: &[ArmedSegment],
    start_lat: Option<f64>,
    start_lon: Option<f64>,
) -> SegmentStats {
    let mut s = SegmentStats {
        duration_sec: segments.iter().map(|g| g.end_ms - g.start_ms).sum::<i64>().max(0) / 1000,
        max_alt: 0.0,
        max_speed: 0.0,
        max_distance: 0.0,
        total_distance: 0.0,
        battery_used: None,
    };
    for seg in segments {
        let mut last: Option<(f64, f64)> = None;
        let mut first_mah: Option<u32> = None;
        let mut last_mah: Option<u32> = None;
        for r in rows.iter().filter(|r| r.timestamp_ms >= seg.start_ms && r.timestamp_ms <= seg.end_ms) {
            if let Some(a) = r.baro_alt_m.or(r.alt_m) {
                if a > s.max_alt {
                    s.max_alt = a;
                }
            }
            if let Some(v) = r.speed_ms {
                if v > s.max_speed {
                    s.max_speed = v;
                }
            }
            if let Some(m) = r.mah_drawn {
                first_mah.get_or_insert(m);
                last_mah = Some(m);
            }
            // Positions below a 3D fix (or invalid) count for no distance (§5e M1).
            let (Some(lat), Some(lon)) = (r.lat, r.lon) else { continue };
            if counts_for_distance(lat, lon, r.fix_type) {
                if let Some((plat, plon)) = last {
                    s.total_distance += haversine_m(plat, plon, lat, lon);
                }
                if let (Some(slat), Some(slon)) = (start_lat, start_lon) {
                    let d = haversine_m(slat, slon, lat, lon);
                    if d > s.max_distance {
                        s.max_distance = d;
                    }
                }
                last = Some((lat, lon));
            }
        }
        if let (Some(a), Some(b)) = (first_mah, last_mah) {
            if b >= a {
                s.battery_used = Some(s.battery_used.unwrap_or(0) + (b - a));
            }
        }
    }
    s
}

/// A recorder's place in a group flight (set by the group coordinator, GROUP_FLIGHTS.md §3.2).
#[derive(Debug, Clone, PartialEq)]
pub struct GroupMembership {
    pub group_id: String,
    /// The group's `.kgrp` (`group_store`).
    pub kgrp_path: PathBuf,
}

/// Where a recorder's lifecycle events go, and the vehicle key that names its slots and temp files:
/// the vehicle's `VehicleEmitter` in the app, a capturing sink in the tests (no Tauri runtime).
pub trait RecorderSink: Send {
    fn key(&self) -> &str;
    fn emit_json(&self, event: &str, payload: serde_json::Value) -> Result<(), String>;
}

impl RecorderSink for VehicleEmitter {
    fn key(&self) -> &str {
        VehicleEmitter::key(self)
    }
    fn emit_json(&self, event: &str, payload: serde_json::Value) -> Result<(), String> {
        self.emit(event, payload).map_err(|e| e.to_string())
    }
}

/// Payload for the `flight-recording-committed` event (a pending session was auto-committed on a
/// grace-lapsed re-arm). The frontend links the captured mission + closes the dialog.
#[derive(serde::Serialize, Clone)]
struct FlightRecordingEvent {
    flight_id: i64,
}

/// Payload for `flight-track-restored`: what a resumed session had flown before it was parked.
#[derive(serde::Serialize)]
struct TrackRestoredEvent {
    points: Vec<TrackPoint>,
}

/// Payload for `flight-recording-ended` — the disarm summary stats (no `flight_id` exists yet under
/// deferred commit, ADR-041; the dialog reads these directly).
#[derive(serde::Serialize, Clone)]
struct RecordingEndedEvent {
    duration_sec: i64,
    max_alt_m: f64,
    max_speed_ms: f64,
    max_distance_m: f64,
    total_distance_m: f64,
    battery_used_mah: Option<u32>,
    /// The identity the flight is stored with — the End-Flight screen resolves its library vehicle
    /// from these (`vehicle_db_resolve`), whichever vehicle is active in the UI meanwhile.
    craft_name: String,
    fc_uid: Option<String>,
}

/// Payload for `flight-recording-interrupted` — a disconnect while the UAV was still armed (ADR-042).
/// The frontend shows the recovery prompt (Discard / Save / Continue on Reconnect), not the
/// End-Flight dialog: the flight is not necessarily over (port change, switch to telemetry, …).
#[derive(serde::Serialize, Clone)]
struct RecordingInterruptedEvent {
    temp_path: String,
    craft_name: String,
    start_time: String,
    duration_sec: i64,
    sample_count: i64,
}

/// A finished live-recording session awaiting commit/discard (ADR-041), held in app-state so it survives a
/// disconnect; carries the resume fields so a re-arm within grace continues the same `.ktmp`.
pub struct PendingSession {
    pub temp_path: PathBuf,
    pub db_path: PathBuf,
    pub flight: Flight,
    pub disarm_instant: Instant,
    pub start_mah: Option<u32>,
    pub last_timestamp_ms: i64,
    /// The armed stretches of the session (from its arm/disarm events).
    pub armed_segments: Vec<ArmedSegment>,
    /// Set when the session belongs to a group flight (then `flight.group_id` is set too).
    pub membership: Option<GroupMembership>,
    /// Vehicle key of the recorder that finalized the session in this process (`"L1:S2"`): the
    /// session-local identity of a vehicle without a hardware id (`same_fc`). `None` for a session
    /// recovered from disk — its key belonged to an earlier run.
    pub vehicle_key: Option<String>,
    /// Last weather answer the session stored (`ActiveFlight::weather_seq`): a reopened session must
    /// not store the same answer again.
    pub weather_seq: u64,
    /// The link reports altitude relative to the arming point (`FlightRecorder::alt_relative`); `None`
    /// for a session recovered from disk.
    pub alt_relative: Option<bool>,
}

impl PendingSession {
    /// Whether the aircraft was armed at any point of the session. A group member without armed time
    /// (a passive vehicle, or one that never took off) is listed unticked in the store prompt (§5.5).
    pub fn has_armed_time(&self) -> bool {
        !self.armed_segments.is_empty()
    }
}

/// Time source of the recorder: the monotonic clock that times a session (sample offsets, re-arm
/// grace) and the wall clock that stamps it. Injected so the recorder logic can run against a
/// settable fake in tests; production uses [`SystemClock`].
pub trait Clock: Send + Sync {
    /// Monotonic "now" (session timing, re-arm grace).
    fn instant(&self) -> Instant;
    /// Wall-clock "now" (UTC).
    fn utc(&self) -> DateTime<Utc>;
}

/// The real clock: `Instant::now()` / `Utc::now()`.
pub struct SystemClock;

impl Clock for SystemClock {
    fn instant(&self) -> Instant {
        Instant::now()
    }
    fn utc(&self) -> DateTime<Utc> {
        Utc::now()
    }
}

/// Settable test clock: both readings start at a fixed base and move only when the test says so —
/// together (`advance` / `set`), or the monotonic one alone (`advance_instant`: time passes while the
/// wall clock is held back, as after a backward wall-clock step).
#[cfg(test)]
pub struct FakeClock {
    base_instant: Instant,
    base_utc: DateTime<Utc>,
    offset: Mutex<Duration>,
    instant_only: Mutex<Duration>,
}

#[cfg(test)]
impl FakeClock {
    pub fn new(base_utc: DateTime<Utc>) -> Self {
        Self { base_instant: Instant::now(), base_utc, offset: Mutex::new(Duration::ZERO), instant_only: Mutex::new(Duration::ZERO) }
    }

    /// Move both clocks forward by `d`.
    pub fn advance(&self, d: Duration) {
        *self.offset.lock().unwrap() += d;
    }

    /// Move only the monotonic clock forward by `d` (the wall clock stays).
    pub fn advance_instant(&self, d: Duration) {
        *self.instant_only.lock().unwrap() += d;
    }

    /// Set both clocks to `base + since_base`.
    pub fn set(&self, since_base: Duration) {
        *self.offset.lock().unwrap() = since_base;
    }
}

#[cfg(test)]
impl Clock for FakeClock {
    fn instant(&self) -> Instant {
        self.base_instant + *self.offset.lock().unwrap() + *self.instant_only.lock().unwrap()
    }
    fn utc(&self) -> DateTime<Utc> {
        let offset = chrono::Duration::from_std(*self.offset.lock().unwrap()).unwrap_or_default();
        self.base_utc + offset
    }
}

/// Recording slots shared by every recorder and the command layer, in app-state so a pending session
/// survives a disconnect (ADR-041); keyed per vehicle. Lock rule: each map / set is locked on its own,
/// never while another is held; recorder lock → slots, never the reverse.
#[derive(Default)]
pub struct SessionSlots {
    /// Finished sessions awaiting Save/Discard (or the re-arm grace), keyed by the vehicle key of the
    /// recorder that finalized them (`"L1:S1"`).
    pending: Mutex<HashMap<String, PendingSession>>,
    /// Sessions to continue on reconnect (ADR-042), keyed by vehicle key or temp path; a reconnect gets a new
    /// vehicle key, so the next primary recorder claims one by identity (`take_resume_for`).
    resume: Mutex<HashMap<String, PendingSession>>,
    /// Every temp `.ktmp` a recorder is writing right now, plus a session taken out of its slot while
    /// it is being committed or reopened (live-path registry).
    live: Mutex<HashSet<PathBuf>>,
    /// Vehicle keys whose recorder is connected (attached on creation, detached on teardown). A
    /// pending session whose vehicle is no longer attached came from a closed connection; the same
    /// aircraft's next recorder claims it on arm (see `take_detached_pending_for`).
    attached: Mutex<HashSet<String>>,
    /// Finalized group-member sessions awaiting the group's store prompt (`finalize_member`), keyed by
    /// temp path — one vehicle can have members in two groups (a new group flies while the previous
    /// prompt is still open). Never touched by the single-flight pending/grace logic.
    group_pending: Mutex<HashMap<PathBuf, PendingSession>>,
    /// Group-member sessions whose link went away while their group ran, keyed by temp path. The same
    /// aircraft's next recorder adopts one on its first status (`take_suspended_for`); the coordinator
    /// finalizes the rest when the group ends (`take_suspended_of_group`).
    suspended: Mutex<HashMap<PathBuf, PendingSession>>,
    /// Temp `.ktmp` files whose commit (or reopen to continue) failed in this run. Their recording must
    /// survive until the next start's orphan scan, so this run's discard sweeps leave them alone.
    kept: Mutex<HashSet<PathBuf>>,
}

/// Shared handle to the recording slots (see `state::AppState::sessions`).
pub type SessionSlotsHandle = Arc<SessionSlots>;

impl SessionSlots {
    /// Park a finalized session for `key`. A vehicle holds at most one pending session (the next arm
    /// resolves it first), so a replaced entry is a logic error worth a warning — its file is then no
    /// longer protected and is left to the orphan scan.
    pub fn park_pending(&self, key: &str, session: PendingSession) {
        if let Ok(mut map) = self.pending.lock() {
            if let Some(old) = map.insert(key.to_string(), session) {
                log::warn!(
                    "Pending session of {} replaced — {} is left to the orphan scan",
                    key,
                    old.temp_path.display()
                );
            }
        }
    }

    /// Take `key`'s pending session.
    pub fn take_pending_for(&self, key: &str) -> Option<PendingSession> {
        self.pending.lock().ok().and_then(|mut map| map.remove(key))
    }

    /// Whether `key` has a finished single flight awaiting Save/Discard (or its re-arm grace). The group
    /// coordinator does not take such a recorder into a group flight (GROUP_FLIGHTS.md §4 test f).
    pub fn has_pending_for(&self, key: &str) -> bool {
        self.pending.lock().map(|map| map.contains_key(key)).unwrap_or(false)
    }

    /// A pending session of a closed connection (the End-Flight dialog outlives a disconnect), claimed by
    /// the same FC. Only a recorder that is alone also claims a single one of another identity — with other
    /// vehicles connected that guess could hand one aircraft's flight to another.
    fn take_detached_pending_for(&self, own_key: &str, fc: &FcInfo) -> Option<PendingSession> {
        let attached: HashSet<String> = self.attached.lock().ok()?.clone();
        let alone = attached.iter().all(|k| k == own_key);
        let mut map = self.pending.lock().ok()?;
        let detached: Vec<String> = map.keys().filter(|k| !attached.contains(*k)).cloned().collect();
        let key = detached
            .iter()
            .find(|k| map.get(*k).is_some_and(|s| same_fc(s, own_key, fc)))
            .or_else(|| if alone && detached.len() == 1 { detached.first() } else { None })?
            .clone();
        map.remove(&key)
    }

    /// Mark `key`'s recorder as connected.
    fn attach(&self, key: &str) {
        if let Ok(mut set) = self.attached.lock() {
            set.insert(key.to_string());
        }
    }

    /// Mark `key`'s recorder as torn down (idempotent).
    fn detach(&self, key: &str) {
        if let Ok(mut set) = self.attached.lock() {
            set.remove(key);
        }
    }

    /// Take `key`'s pending session only when `pred` holds for it (checked under the lock).
    fn take_pending_if(&self, key: &str, pred: impl FnOnce(&PendingSession) -> bool) -> Option<PendingSession> {
        let mut map = self.pending.lock().ok()?;
        if map.get(key).is_some_and(pred) { map.remove(key) } else { None }
    }

    /// Take the pending session a command addresses: `Some(vehicle)` → exactly that vehicle's;
    /// `None` → the only one (the single-vehicle case). Several without a vehicle is an error rather
    /// than a guess — resolving the wrong aircraft's flight cannot be undone.
    pub fn take_pending(&self, vehicle_id: Option<&str>) -> Result<Option<PendingSession>, String> {
        Ok(self.take_pending_keyed(vehicle_id)?.map(|(_, session)| session))
    }

    /// `take_pending` with the vehicle key the session was parked under (where a failed Save puts it
    /// back, `restore_failed_pending`).
    pub fn take_pending_keyed(&self, vehicle_id: Option<&str>) -> Result<Option<(String, PendingSession)>, String> {
        let mut map = self.pending.lock().map_err(|_| "Pending-session lock poisoned".to_string())?;
        let key = match vehicle_id {
            Some(key) => key.to_string(),
            None => match map.len() {
                0 => return Ok(None),
                1 => map.keys().next().cloned().unwrap_or_default(),
                n => return Err(format!("{n} pending recording sessions — the vehicle must be named")),
            },
        };
        Ok(map.remove(&key).map(|session| (key, session)))
    }

    /// A Save whose commit failed must not lose the recording: its temp path is kept and the session goes
    /// back into `key`'s pending slot for a retry — unless a new flight refilled that slot meanwhile; then
    /// the file waits for the next start's orphan scan.
    pub fn restore_failed_pending(&self, key: &str, session: PendingSession) {
        self.keep_path(&session.temp_path);
        let path = session.temp_path.clone();
        if let Ok(mut map) = self.pending.lock() {
            if !map.contains_key(key) {
                map.insert(key.to_string(), session);
                return;
            }
        }
        log::warn!(
            "Pending slot of {} is taken — the unsaved recording {} stays on disk for the next start",
            key,
            path.display(),
        );
    }

    /// Remember a temp session whose commit failed, or which could not be reopened (see `kept`).
    pub fn keep_path(&self, path: &Path) {
        if let Ok(mut set) = self.kept.lock() {
            set.insert(path.to_path_buf());
        }
    }

    /// A kept temp session is recording again (re-arm within grace, continue on reconnect) or has been
    /// committed: it gets the normal auto-commit back / needs no protection any more.
    pub fn release_kept_path(&self, path: &Path) {
        if let Ok(mut set) = self.kept.lock() {
            set.remove(path);
        }
    }

    /// Whether `path` is a kept temp session (its commit failed earlier in this run).
    pub fn is_kept(&self, path: &Path) -> bool {
        self.kept.lock().map(|set| set.contains(path)).unwrap_or(false)
    }

    /// Queue a session for continue-on-reconnect.
    pub fn put_resume(&self, key: String, session: PendingSession) -> Result<(), String> {
        let mut map = self.resume.lock().map_err(|_| "Resume-session lock poisoned".to_string())?;
        if let Some(old) = map.insert(key.clone(), session) {
            log::warn!(
                "Continue-on-reconnect session {} replaced — {} is left to the orphan scan",
                key,
                old.temp_path.display()
            );
        }
        Ok(())
    }

    /// The continue-on-reconnect session this recorder claims on its first status: the same FC's, else — only
    /// while it is the only one connected — the oldest queued one (never a guess otherwise). A recorder whose
    /// identity is not final yet (INAV over MAVLink before the probe) may leave it queued.
    fn take_resume_for(&self, own_key: &str, fc: &FcInfo) -> Option<PendingSession> {
        let alone = self.attached.lock().ok()?.iter().all(|k| k == own_key);
        let mut map = self.resume.lock().ok()?;
        let key = map
            .iter()
            .find(|(_, s)| same_fc(s, own_key, fc))
            .or_else(|| if alone { map.iter().min_by_key(|(_, s)| s.flight.start_time) } else { None })
            .map(|(k, _)| k.clone())?;
        map.remove(&key)
    }

    /// Whether any recorder — primary or secondary, any link — is writing a temp session right now, or a
    /// session is being committed into the main DB (the live-path registry). "Compact Database" is
    /// refused then: its VACUUM holds the main DB for minutes, and the commit at disarm would run into it.
    pub fn has_live_session(&self) -> bool {
        self.live.lock().map(|set| !set.is_empty()).unwrap_or_else(|e| !e.into_inner().is_empty())
    }

    /// Swap a recorder's registered live file (`old` → `new`; either may be `None`).
    fn set_live(&self, old: Option<&PathBuf>, new: Option<&PathBuf>) {
        if let Ok(mut set) = self.live.lock() {
            if let Some(p) = old {
                set.remove(p);
            }
            if let Some(p) = new {
                set.insert(p.clone());
            }
        }
    }

    /// Commit a session taken out of its slot with its temp file registered as live for the whole
    /// commit — else a concurrent discard sweep could delete it mid-copy. A failed commit keeps the path
    /// (before it leaves the live set) and the caller still owns the session.
    pub fn commit_protected(&self, session: &PendingSession) -> Result<i64, String> {
        let path = &session.temp_path;
        self.set_live(None, Some(path));
        let result = commit_pending_session(session);
        match &result {
            Ok(_) => self.release_kept_path(path),
            Err(_) => self.keep_path(path),
        }
        self.set_live(Some(path), None);
        result
    }

    /// Every temp file that belongs to a live workflow in this process — being written, pending
    /// Save/Discard, queued for continue-on-reconnect, a finalized or suspended group member, kept after
    /// a failed commit. The orphan scan and the discard sweeps must never touch these.
    pub fn protected_paths(&self) -> Vec<PathBuf> {
        let mut keep: Vec<PathBuf> = Vec::new();
        for set in [&self.live, &self.kept] {
            if let Ok(set) = set.lock() {
                keep.extend(set.iter().cloned());
            }
        }
        for map in [&self.pending, &self.resume] {
            if let Ok(map) = map.lock() {
                keep.extend(map.values().map(|s| s.temp_path.clone()));
            }
        }
        for map in [&self.group_pending, &self.suspended] {
            if let Ok(map) = map.lock() {
                keep.extend(map.keys().cloned());
            }
        }
        keep
    }

    /// Park a finalized group-member session for its group's store prompt.
    fn park_group_member(&self, session: PendingSession) {
        if let Ok(mut map) = self.group_pending.lock() {
            map.insert(session.temp_path.clone(), session);
        }
    }

    /// Take every finalized member session of `group_id` (the group coordinator, when the group's
    /// store prompt is resolved).
    #[allow(dead_code)] // the store-prompt commit / discard: GROUP_FLIGHTS.md step 7
    pub fn take_group_members(&self, group_id: &str) -> Vec<PendingSession> {
        take_where(&self.group_pending, |s| s.flight.group_id.as_deref() == Some(group_id))
    }

    /// Keep a suspended group-member session (its link went away while the group ran).
    fn park_suspended(&self, session: PendingSession) {
        if let Ok(mut map) = self.suspended.lock() {
            map.insert(session.temp_path.clone(), session);
        }
    }

    /// The suspended member session recorded by the FC `fc` on the recorder `own_key` (same identity rule
    /// as `take_resume_for`, never a guess: the group has other aircraft by definition). The oldest one
    /// when several match.
    fn take_suspended_for(&self, own_key: &str, fc: &FcInfo) -> Option<PendingSession> {
        let mut map = self.suspended.lock().ok()?;
        let key = map
            .iter()
            .filter(|(_, s)| same_fc(s, own_key, fc))
            .min_by_key(|(_, s)| s.flight.start_time)
            .map(|(k, _)| k.clone())?;
        map.remove(&key)
    }

    /// Take every suspended member session of `group_id` (the coordinator finalizes them when the
    /// group ends — their aircraft did not come back).
    pub fn take_suspended_of_group(&self, group_id: &str) -> Vec<PendingSession> {
        take_where(&self.suspended, |s| s.flight.group_id.as_deref() == Some(group_id))
    }

    /// Move every suspended member session of the ended group `group_id` to its finalized members, so a later
    /// connection cannot adopt them into a finished group (files registered as live across the move).
    pub fn drain_suspended_of_group(&self, group_id: &str) -> usize {
        let paths: Vec<PathBuf> = self
            .suspended
            .lock()
            .map(|map| {
                map.iter()
                    .filter(|(_, s)| s.flight.group_id.as_deref() == Some(group_id))
                    .map(|(k, _)| k.clone())
                    .collect()
            })
            .unwrap_or_default();
        for p in &paths {
            self.set_live(None, Some(p));
        }
        let taken = self.take_suspended_of_group(group_id);
        let n = taken.len();
        for s in taken {
            self.park_group_member(s);
        }
        for p in &paths {
            self.set_live(Some(p), None);
        }
        n
    }

    /// `f` over every finalized member session of `group_id` (not taken), oldest first.
    pub fn map_group_members<R>(&self, group_id: &str, mut f: impl FnMut(&PendingSession) -> R) -> Vec<R> {
        let Ok(map) = self.group_pending.lock() else { return Vec::new() };
        let mut sessions: Vec<&PendingSession> =
            map.values().filter(|s| s.flight.group_id.as_deref() == Some(group_id)).collect();
        sessions.sort_by_key(|s| s.flight.start_time);
        sessions.into_iter().map(&mut f).collect()
    }
}

/// Remove and return every session of `map` matching `pred`, oldest first.
fn take_where(
    map: &Mutex<HashMap<PathBuf, PendingSession>>,
    pred: impl Fn(&PendingSession) -> bool,
) -> Vec<PendingSession> {
    let Ok(mut map) = map.lock() else { return Vec::new() };
    let keys: Vec<PathBuf> = map.iter().filter(|(_, s)| pred(s)).map(|(k, _)| k.clone()).collect();
    let mut out: Vec<PendingSession> = keys.iter().filter_map(|k| map.remove(k)).collect();
    out.sort_by_key(|s| s.flight.start_time);
    out
}

/// Whether a recorded session came from the FC `fc` of the recorder `own_key`: the hardware id when both
/// sides know it, else the same vehicle key and variant within this run, else craft name + variant —
/// never by an empty craft name (two identity-less vehicles are not the same aircraft).
/// Known limit: a MAVLink secondary's id arrives after adoption is decided, so two secondaries with the
/// same variant and sysid on different links can still match through their synthetic craft name.
fn same_fc(s: &PendingSession, own_key: &str, fc: &FcInfo) -> bool {
    let f = &s.flight;
    match (&f.fc_uid, &fc.fc_uid) {
        (Some(a), Some(b)) => a == b,
        _ if s.vehicle_key.as_deref() == Some(own_key) && f.fc_variant == fc.fc_variant => true,
        _ => !f.craft_name.is_empty() && f.craft_name == fc.craft_name && f.fc_variant == fc.fc_variant,
    }
}

/// A vehicle key (`"L1:S2"`) as a file-name fragment (`"L1-S2"`).
fn file_key(vehicle_key: &str) -> String {
    vehicle_key.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect()
}

/// Error of a commit refused because "Compact Database" is running on the main DB.
const COMPACT_COMMIT_ERROR: &str =
    "the flight database is being compacted — the recording is kept; save it again once the compact has finished";

/// Commit a pending session into the main DB (insert the flight, copy the temp telemetry, remove the
/// temp file, spawn enrichment) and return the new flight id. On failure the caller still owns the
/// session. While "Compact Database" runs it fails at once: commits run on telemetry threads and must
/// not wait out the busy timeout on the VACUUM's lock.
pub fn commit_pending_session(session: &PendingSession) -> Result<i64, String> {
    let conn = db::open_database(&session.db_path)
        .map_err(|e| format!("Failed to open flight DB for commit: {}", e))?;
    if conn.path().is_some_and(|p| db::compact_running(Path::new(p))) {
        return Err(COMPACT_COMMIT_ERROR.to_string());
    }
    let flight_id = db::commit_session_to_main(&conn, &session.temp_path, &session.flight)
        .map_err(|e| format!("Failed to commit session: {}", e))?;
    if let Err(e) = db::set_flight_alt_relative(&conn, flight_id, session.alt_relative) {
        log::warn!("Flight {flight_id}: altitude reference not stored: {e}");
    }
    db::remove_temp_session(&session.temp_path);
    super::video_link::attach_waiting(&conn, &session.db_path, flight_id, &session.flight);

    // Weather + geocode for a flight with a home (§5e M1). Unit tests never go online.
    #[cfg(not(test))]
    if let Some((lat, lon)) = valid_start(session.flight.start_lat, session.flight.start_lon) {
        let db_path = session.db_path.to_string_lossy().to_string();
        let start_time = session.flight.start_time.to_rfc3339();
        tauri::async_runtime::spawn(enrich_flight_async(flight_id, start_time, lat, lon, db_path));
    }
    log::info!("Pending session committed as flight {}", flight_id);
    Ok(flight_id)
}

/// Discard a pending session — delete the temp `.ktmp` (and its WAL/SHM); nothing reaches the main DB.
pub fn discard_pending_session(session: PendingSession) {
    db::remove_temp_session(&session.temp_path);
    log::info!("Pending session discarded: {}", session.temp_path.display());
}

/// Reconstruct a `PendingSession` from an orphan `.ktmp` (recovery, ADR-042) with recomputed stats and
/// `end_time` = last sample; the file stays in place. Returns it + its sample count. A group member counts
/// its armed segments only (§3.8); every other session counts as armed over its whole span.
pub fn summarize_temp_session(
    temp_path: PathBuf,
    db_path: PathBuf,
    clock: &dyn Clock,
) -> Result<(PendingSession, i64), String> {
    let conn =
        db::open_temp_session(&temp_path).map_err(|e| format!("Cannot open temp session: {}", e))?;
    let meta = db::read_session_meta(&conn)
        .map_err(|e| format!("Cannot read session_meta: {}", e))?
        .ok_or_else(|| "Temp session has no metadata".to_string())?;
    let rows = db::read_stats_samples(&conn).map_err(|e| format!("Cannot read temp telemetry: {}", e))?;
    if rows.is_empty() {
        return Err("Temp session has no telemetry".into());
    }
    let events = db::read_session_events(&conn).map_err(|e| format!("Cannot read session events: {}", e))?;

    let start_time = chrono::DateTime::parse_from_rfc3339(&meta.start_time)
        .map(|t| t.with_timezone(&Utc))
        .unwrap_or_else(|_| clock.utc());
    let start_mah = rows.iter().find_map(|r| r.mah_drawn);
    let last_timestamp_ms = rows.last().map(|r| r.timestamp_ms).unwrap_or(0);
    let armed_segments = if meta.role.as_deref() == Some(ROLE_MEMBER) {
        armed_segments_from(&events, last_timestamp_ms)
    } else {
        vec![ArmedSegment { start_ms: 0, end_ms: last_timestamp_ms.max(0) }]
    };
    // Home / stats reference (§5e M1): the stored one, else the first 3D-fix position while armed.
    let home = valid_start(meta.start_lat, meta.start_lon).or_else(|| home_from_rows(&rows, &armed_segments));
    let (start_lat, start_lon) = (home.map(|h| h.0), home.map(|h| h.1));
    let stats = stats_over_segments(&rows, &armed_segments, start_lat, start_lon);
    let membership = match (&meta.group_id, &meta.group_file) {
        (Some(group_id), Some(file)) => Some(GroupMembership {
            group_id: group_id.clone(),
            kgrp_path: group_store::sibling_path(&temp_path, file),
        }),
        _ => None,
    };

    let flight = Flight {
        id: 0,
        start_time,
        end_time: Some(start_time + chrono::Duration::milliseconds(last_timestamp_ms.max(0))),
        duration_sec: Some(stats.duration_sec),
        source: "live".into(),
        craft_name: meta.craft_name,
        fc_variant: meta.fc_variant,
        fc_version: meta.fc_version,
        board_id: meta.board_id,
        platform_type: meta.platform_type,
        // A `.ktmp` written before `msp::hardware_uid` may still carry a synthetic id.
        fc_uid: meta.fc_uid.as_deref().and_then(crate::msp::hardware_uid),
        protocol: meta.protocol,
        start_lat,
        start_lon,
        location_name: None,
        weather_temp_c: None,
        weather_wind_ms: None,
        weather_wind_deg: None,
        weather_desc: None,
        max_alt_m: Some(stats.max_alt),
        max_speed_ms: Some(stats.max_speed),
        max_distance_m: Some(stats.max_distance),
        total_distance_m: Some(stats.total_distance),
        battery_used_mah: stats.battery_used,
        notes: None,
        linked_flight_id: None,
        pilot_name: None,
        pilot_id: None,
        battery_serial: None,
        // Live recording: the GCS sits at the flight location, so its own offset is the flight-local
        // offset (ADR-048).
        utc_offset_min: Some(super::timezone::local_offset_min_now()),
        group_id: meta.group_id,
        vehicle_id: None,
    };
    let count = rows.len() as i64;
    Ok((
        PendingSession {
            temp_path,
            db_path,
            flight,
            disarm_instant: clock.instant(),
            start_mah,
            last_timestamp_ms,
            armed_segments,
            membership,
            vehicle_key: None,
            weather_seq: 0,
            alt_relative: meta.alt_relative,
        },
        count,
    ))
}

/// Longest link gap the wall-clock path of `wall_pair_offset_ms` accepts.
const MAX_WALL_GAP_MS: i64 = 24 * 60 * 60 * 1000;

/// Where an adopted member session's timeline continues after a suspend in ANOTHER process (future
/// cross-restart adoption): the file's last (timestamp, wall) pair advanced by the wall time since; a gap
/// outside 0..=24 h, no wall stamp or a read error falls back to `monotonic_ms`.
#[allow(dead_code)] // cross-restart adoption: not wired yet
fn wall_pair_offset_ms(conn: &Connection, now_wall_ms: i64, monotonic_ms: i64) -> i64 {
    match db::last_session_time_pair(conn) {
        Ok(Some((ts, wall))) if (0..=MAX_WALL_GAP_MS).contains(&(now_wall_ms - wall)) => ts + (now_wall_ms - wall),
        Ok(_) => monotonic_ms,
        Err(e) => {
            log::warn!("Cannot read the session's last wall-clock stamp: {} — using the monotonic gap", e);
            monotonic_ms
        }
    }
}

#[inline]
fn is_valid_gps_coord(lat: f64, lon: f64) -> bool {
    lat.is_finite()
        && lon.is_finite()
        && (-90.0..=90.0).contains(&lat)
        && (-180.0..=180.0).contains(&lon)
        && !(lat == 0.0 && lon == 0.0)
}

/// Whether a recorded position counts for the distance statistics and as a home reference (§5e M1): a
/// valid coordinate with a 3D fix. A row without a fix value (written by no live source — imports,
/// tests) counts on its coordinate alone.
#[inline]
fn counts_for_distance(lat: f64, lon: f64, fix_type: Option<u8>) -> bool {
    is_valid_gps_coord(lat, lon) && fix_type.is_none_or(|f| f >= MIN_FIX_TYPE_3D)
}

/// The home / stats reference of a recorded session (§5e M1): the first position with a 3D fix inside
/// an armed segment — `None` for a session that never armed or never had a fix while armed.
fn home_from_rows(rows: &[db::StatsSample], segments: &[ArmedSegment]) -> Option<(f64, f64)> {
    rows.iter()
        .filter(|r| segments.iter().any(|g| r.timestamp_ms >= g.start_ms && r.timestamp_ms <= g.end_ms))
        .find_map(|r| match (r.lat, r.lon) {
            (Some(lat), Some(lon)) if counts_for_distance(lat, lon, r.fix_type) => Some((lat, lon)),
            _ => None,
        })
}

/// A session's stored start position when it is a real one (an older session may carry (0,0)).
fn valid_start(lat: Option<f64>, lon: Option<f64>) -> Option<(f64, f64)> {
    match (lat, lon) {
        (Some(lat), Some(lon)) if is_valid_gps_coord(lat, lon) => Some((lat, lon)),
        _ => None,
    }
}

/// Weather + place name of a committed flight, in the background — never blocks the recorder thread.
#[cfg_attr(test, allow(dead_code))] // unit tests never go online (`commit_pending_session`)
async fn enrich_flight_async(flight_id: i64, start_time: String, lat: f64, lon: f64, db_path: String) {
    let weather = super::weather::fetch_weather(lat, lon).await;
    let location = super::geocode::flight_location(lat, lon, "en").await;

    // No CREATE: a database moved away meanwhile must not come back as an empty file. The start time
    // in the WHERE keeps the answer out of another database imported at this path meanwhile.
    let conn = match rusqlite::Connection::open_with_flags(
        std::path::Path::new(&db_path),
        rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE,
    ) {
        Ok(c) => c,
        Err(e) => {
            log::warn!("Enrichment: failed to open DB: {}", e);
            return;
        }
    };

    if let Some(w) = weather {
        if let Err(e) = conn.execute(
            "UPDATE flights SET weather_temp_c = ?1, weather_wind_ms = ?2, weather_wind_deg = ?3, weather_desc = ?4 WHERE id = ?5 AND start_time = ?6",
            rusqlite::params![w.temp_c, w.wind_ms, w.wind_deg, w.description, flight_id, start_time],
        ) {
            log::warn!("Enrichment: failed to write weather for flight {}: {}", flight_id, e);
        } else {
            log::info!("Enrichment: weather saved for flight {}", flight_id);
        }
    }

    if let Some(name) = location {
        if let Err(e) = conn.execute(
            "UPDATE flights SET location_name = ?1 WHERE id = ?2 AND start_time = ?3",
            rusqlite::params![name, flight_id, start_time],
        ) {
            log::warn!("Enrichment: failed to write location for flight {}: {}", flight_id, e);
        } else {
            log::info!("Enrichment: location '{}' saved for flight {}", name, flight_id);
        }
    }
}

/// Buffer size before flushing telemetry records to database
const FLUSH_THRESHOLD: usize = 50;

/// Snapshot of the latest telemetry values, accumulated across different poll groups
#[derive(Debug, Clone, Default)]
struct TelemetrySnapshot {
    // Attitude
    roll: Option<f64>,
    pitch: Option<f64>,
    yaw: Option<f64>,
    // GPS
    lat: Option<f64>,
    lon: Option<f64>,
    alt_gps: Option<f64>,
    speed: Option<f64>,
    heading: Option<f64>,
    fix_type: Option<u8>,
    num_sat: Option<u8>,
    // Altitude (baro)
    alt_baro: Option<f64>,
    vario: Option<f64>,
    // Analog
    voltage: Option<f64>,
    current: Option<f64>,
    mah_drawn: Option<u32>,
    rssi: Option<u16>,
    battery_percentage: Option<u8>,
    // RC link (unified link-stats pipeline) — LQ / SNR / raw uplink RSSI dBm, per protocol availability
    link_quality: Option<u8>,
    link_snr: Option<i8>,
    link_rssi_dbm: Option<i16>,
    // Airspeed
    airspeed: Option<f64>,
    // Throttle output (0–100%) from MSP2_INAV_MISC2 / VFR_HUD
    throttle: Option<f64>,
    // Latest per-instance batteries (ArduPilot/PX4 multi-monitor). Empty for single-battery setups.
    batteries: Vec<BatteryInstanceData>,
    // Wind (live ArduPilot WIND), stored as the NED velocity vector (direction the air moves TOWARD)
    // to match the imported VWN/VWE convention used on replay.
    wind_n_ms: Option<f64>,
    wind_e_ms: Option<f64>,
    // Status
    arming_flags: Option<u32>,
    cpu_load: Option<u16>,
    active_flight_mode_flags: Option<u32>,
    // Canonical flight mode (protocol-agnostic) — see docs/active/FLIGHT_MODE_UNIFIED.md
    mode_primary: Option<String>,
    mode_modifiers: Option<String>,
    // Navigation (MSP_NAV_STATUS) — mission context for replay
    active_wp_number: Option<i32>,
    nav_state: Option<i32>,
    // The FC's position target (POSITION_TARGET_GLOBAL_INT), in any mode
    target: Option<(f64, f64, f64)>,
    // GPS quality (MSP_GPSSTATISTICS)
    gps_hdop: Option<f64>,
    gps_eph: Option<f64>,
    gps_epv: Option<f64>,
    // Packed per-sensor hardware health (MSP_SENSOR_STATUS), 2 bits/sensor
    hw_health_status: Option<i64>,
}

/// Active flight session
struct ActiveFlight {
    /// Per-session temp SQLite store (the durable in-flight buffer). `None` in raw-only mode
    /// (`db_enabled == false`), where the only sink is the raw text/tlog logger.
    temp_db: Option<Connection>,
    /// Path of the temp `.ktmp` file (kept so it can be committed + removed on disarm).
    temp_path: Option<std::path::PathBuf>,
    /// Wall-clock flight start (the finalized `flights.start_time` written at commit).
    start_time: chrono::DateTime<Utc>,
    start_instant: Instant,
    start_lat: Option<f64>,
    start_lon: Option<f64>,
    /// Accumulated telemetry records pending flush to the temp store
    buffer: Vec<TelemetryRecord>,
    /// Accumulated per-instance battery records pending flush (multi-battery; ArduPilot/PX4).
    bat_buffer: Vec<BatteryRecord>,
    /// Raw GPS receiver samples `(session ms, sample)` pending flush; written with the telemetry batch so
    /// a crash loses the same tail of both.
    gps_buffer: Vec<(i64, GpsReceiverData)>,
    /// Sequence number of the last weather answer written to the temp store; 0 = none yet.
    weather_seq: u64,
    // Statistics tracking
    max_alt: f64,
    max_speed: f64,
    max_distance: f64,
    total_distance: f64,
    last_lat: Option<f64>,
    last_lon: Option<f64>,
    start_mah: Option<u32>,
    /// The session's timeline events so far (mirrors its `session_events`).
    events: Vec<FlightEvent>,
}

/// The flight recorder, shared between the scheduler and command layer.
pub struct FlightRecorder {
    settings: FlightLogSettings,
    fc_info: FcInfo,
    protocol: String,
    /// Set by the passive handler at protocol lock (true for LTM / CRSF); `None` on an active MSP or
    /// MAVLink link, which reports MSL.
    alt_relative: Option<bool>,
    db_file_path: std::path::PathBuf,
    sessions_dir: PathBuf,
    /// Base dir for raw logs (raw_logs/*.tlog | *.rawmsp) — separate from the DB folder.
    raw_log_dir: std::path::PathBuf,
    /// Shared MSP raw-log sink (ADR-049): the transport writes the raw serial bytes into it; the
    /// recorder owns its lifecycle (opens on arm / continuous, drops on disarm / disconnect). `None`
    /// inside the slot when not recording; on MAVLink it stays empty (that path uses `tlog_logger`).
    msp_raw_sink: MspRawSink,
    tlog_logger: Option<TlogLogger>,
    snapshot: TelemetrySnapshot,
    active_flight: Option<ActiveFlight>,
    was_armed: bool,
    /// Emits the flight-recording lifecycle events stamped with this recorder's vehicle
    /// (`vehicleId` / `linkId`); its key also names the vehicle's slots and temp files.
    emitter: Box<dyn RecorderSink>,
    /// Shared per-vehicle slots (app-state): this vehicle's pending session — also read on the next
    /// arm for the grace decision (ADR-041) —, the continue-on-reconnect queue consulted once on the
    /// first polled status of this connection (ADR-042), and the live-path registry.
    slots: SessionSlotsHandle,
    /// The temp path this recorder currently has registered as live in `slots`.
    published_path: Option<PathBuf>,
    /// Monotonic + wall clock (see `Clock`).
    clock: Arc<dyn Clock>,
    /// Whether the first polled status has been seen on this connection (the trustworthy point to
    /// evaluate the continue-on-reconnect decision — past any handshake residual flags).
    first_status_seen: bool,
    /// A SECONDARY vehicle's recorder runs unattended: its flights commit on their own after the re-arm
    /// grace (or on teardown) instead of opening the primary's End-Flight dialog; member mode switches it off.
    auto_commit: bool,
    /// The recorder was set unattended (`set_auto_commit`) — what `finalize_member` restores once a
    /// group no longer decides on its sessions (§5e m2).
    unattended: bool,
    /// Armed without a 3D fix and no session yet (§5e no-fix rule): the next fix while still armed
    /// starts the recording (`on_gps`). Cleared by any session start and by the disarm.
    awaiting_fix: bool,
    /// Group-flight membership (GROUP_FLIGHTS.md §3.2). While set, the session records continuously:
    /// a disarm only writes an event (no End-Flight, no re-arm grace), a teardown suspends the session
    /// for adoption, and `finalize_member` ends it with armed-segment stats.
    membership: Option<GroupMembership>,
    /// The group coordinator this recorder reports arm / disarm / first status / teardown to
    /// (`GroupCoordinator::register`); `None` = never part of a group flight (not registered, or torn
    /// down). Lock order: this recorder's lock, then the coordinator's — never the reverse.
    coordinator: Option<Arc<GroupCoordinator>>,
}

/// Thread-safe handle to the flight recorder
pub type FlightRecorderHandle = Arc<Mutex<FlightRecorder>>;

/// Write the pending GPS receiver samples to the temp store. The buffer is emptied either way: a
/// failing store must not grow it for the rest of the flight.
fn flush_gps(conn: &Connection, buffer: &mut Vec<(i64, GpsReceiverData)>) {
    if buffer.is_empty() {
        return;
    }
    let rows = std::mem::take(buffer);
    if let Err(e) = db::insert_gps_records_batch(conn, 0, &rows) {
        log::error!("Failed to flush GPS receiver batch to temp store: {}", e);
    }
}

impl FlightRecorder {
    /// Create a new recorder on the system clock. Returns None if logging is disabled.
    /// `protocol` should be "MSP" or "MAVLink".
    pub fn new(
        settings: FlightLogSettings,
        fc_info: FcInfo,
        protocol: &str,
        portable: bool,
        emitter: VehicleEmitter,
        slots: SessionSlotsHandle,
        msp_raw_sink: MspRawSink,
    ) -> Result<Self, String> {
        Self::with_clock(settings, fc_info, protocol, portable, emitter, slots, msp_raw_sink, Arc::new(SystemClock))
    }

    /// `new` with an explicit time source and event sink (tests: `FakeClock` and a capturing sink).
    #[allow(clippy::too_many_arguments)] // recorder construction context (settings + session metadata)
    pub fn with_clock(
        settings: FlightLogSettings,
        fc_info: FcInfo,
        protocol: &str,
        portable: bool,
        emitter: impl RecorderSink + 'static,
        slots: SessionSlotsHandle,
        msp_raw_sink: MspRawSink,
        clock: Arc<dyn Clock>,
    ) -> Result<Self, String> {
        let db_path = db::resolve_db_path(&settings.db_path, portable);
        let raw_log_dir = db::resolve_raw_log_dir(&settings.raw_log_path, portable);
        log::info!("Flight log database: {}", db_path.display());
        log::info!("Raw log directory: {}", raw_log_dir.display());

        // Validate the flight DB is openable now (fail fast). The actual writes use their own
        // connections — the temp store on arm, and the main DB at commit (ADR-041).
        db::open_database(&db_path).map_err(|e| {
            format!("Failed to open flight log database: {}", e)
        })?;
        slots.attach(emitter.key());
        #[cfg(not(test))]
        let sessions_dir = db::sessions_dir(portable);
        // Tests: next to the rig's database, so every rig keeps its sessions to itself.
        #[cfg(test)]
        let sessions_dir = db_path.parent().unwrap_or(Path::new(".")).join("sessions");

        Ok(Self {
            settings,
            fc_info,
            protocol: protocol.to_string(),
            alt_relative: None,
            sessions_dir,
            db_file_path: db_path,
            raw_log_dir,
            msp_raw_sink,
            tlog_logger: None,
            snapshot: TelemetrySnapshot::default(),
            active_flight: None,
            was_armed: false,
            emitter: Box::new(emitter),
            slots,
            published_path: None,
            clock,
            first_status_seen: false,
            auto_commit: false,
            unattended: false,
            awaiting_fix: false,
            membership: None,
            coordinator: None,
        })
    }

    /// This recorder's vehicle key (`"L1:S1"`) — names its pending slot and its temp files.
    fn key(&self) -> &str {
        self.emitter.key()
    }

    /// Time elapsed since `t` on the recorder's monotonic clock (saturating, like `Instant::elapsed`).
    fn since(&self, t: Instant) -> Duration {
        self.clock.instant().saturating_duration_since(t)
    }

    /// Emit a lifecycle event (stamped with this vehicle's ids by the emitter).
    fn emit<S: serde::Serialize>(&self, event: &str, payload: S) {
        let result = serde_json::to_value(payload)
            .map_err(|e| e.to_string())
            .and_then(|value| self.emitter.emit_json(event, value));
        if let Err(e) = result {
            log::warn!("Failed to emit {}: {}", event, e);
        }
    }

    /// Publish (or clear) the active session's temp path in the live-path registry.
    fn publish_active_path(&mut self) {
        let path = self.active_flight.as_ref().and_then(|f| f.temp_path.clone());
        if path == self.published_path {
            return;
        }
        self.slots.set_live(self.published_path.as_ref(), path.as_ref());
        self.published_path = path;
    }

    /// Unattended mode (secondary vehicles): flights auto-commit after the re-arm grace / on teardown
    /// and announce `flight-recording-autocommitted` instead of opening the End-Flight dialog.
    pub fn set_auto_commit(&mut self, on: bool) {
        self.auto_commit = on;
        self.unattended = on;
    }

    /// Commit a parked session now (auto-commit mode) and tell the frontend to refresh the logbook.
    /// A failed commit keeps the file for the next start's orphan scan, NOT the slot: `on_status` would
    /// retry it on the telemetry thread with every status.
    fn auto_commit_now(&self, p: PendingSession) {
        match self.slots.commit_protected(&p) {
            Ok(flight_id) => {
                log::info!("Flight auto-committed (secondary vehicle): id {}", flight_id);
                self.emit("flight-recording-autocommitted", FlightRecordingEvent { flight_id });
            }
            Err(e) => log::error!(
                "Auto-commit failed: {} — recording {} kept for the next start",
                e, p.temp_path.display(),
            ),
        }
    }

    /// Whether the latest snapshot holds a 3D fix (or better) with a valid position (`MIN_FIX_TYPE_3D`):
    /// what the group INITIATOR and a single flight's recording start need, and what sets a session's
    /// home reference. Members record without it.
    pub fn has_3d_fix(&self) -> bool {
        let position = matches!(
            (self.snapshot.lat, self.snapshot.lon),
            (Some(lat), Some(lon)) if is_valid_gps_coord(lat, lon)
        );
        position && self.snapshot.fix_type.is_some_and(|f| f >= MIN_FIX_TYPE_3D)
    }

    /// Set the running session's home / stats reference (§5e M1): the first position with a 3D fix
    /// while armed. Kept once set (a re-arm does not move it); written to the session's `session_meta`
    /// so a crash recovery keeps it. No-op without a session, while disarmed or without a fix.
    fn set_home_if_due(&mut self, armed: bool) {
        if !armed || !self.has_3d_fix() {
            return;
        }
        let (Some(lat), Some(lon)) = (self.snapshot.lat, self.snapshot.lon) else { return };
        let Some(flight) = self.active_flight.as_mut() else { return };
        // A (0,0) start from a session recorded before this rule counts as unset.
        if matches!((flight.start_lat, flight.start_lon), (Some(a), Some(b)) if is_valid_gps_coord(a, b)) {
            return;
        }
        flight.start_lat = Some(lat);
        flight.start_lon = Some(lon);
        if let Some(conn) = flight.temp_db.as_ref() {
            if let Err(e) = db::update_session_meta_start(conn, lat, lon) {
                log::warn!("Failed to write the session's home position: {}", e);
            }
        }
        log::info!("{}: home / stats reference set at the first 3D fix after the arm", self.key());
    }

    /// The single-flight recording start of an arm (§5e): only with a 3D fix — otherwise the arm waits for
    /// one (`awaiting_fix`, `on_gps` starts it while still armed). Continuous raw logging records regardless.
    /// Returns whether a session runs now.
    fn start_armed_session(&mut self) -> bool {
        if !self.has_3d_fix() && !self.settings.raw_always {
            if !self.awaiting_fix {
                log::info!("ARM ({}) without a 3D GPS fix — the recording starts when a fix arrives", self.key());
            }
            self.awaiting_fix = true;
            return false;
        }
        self.start_fresh_session(true, "armed start");
        self.record_event(EVENT_ARM);
        true
    }

    /// Report to `coordinator` from now on (`GroupCoordinator::register`).
    pub(crate) fn attach_coordinator(&mut self, coordinator: Arc<GroupCoordinator>) {
        self.coordinator = Some(coordinator);
    }

    /// This recorder's vehicle key (`"L1:S1"`).
    pub(crate) fn vehicle_key(&self) -> &str {
        self.key()
    }

    /// Whether this recorder writes temp sessions (DB recording on) — only those can be group members.
    pub(crate) fn records_to_db(&self) -> bool {
        self.settings.db_enabled
    }

    /// The folder of this recorder's temp sessions (a group's `.kgrp` goes there too).
    pub(crate) fn sessions_dir(&self) -> PathBuf {
        self.sessions_dir.clone()
    }

    /// The group flight this recorder is a member of.
    pub fn group_id(&self) -> Option<&str> {
        self.membership.as_ref().map(|m| m.group_id.as_str())
    }

    /// The temp `.ktmp` of the running session.
    pub fn active_temp_path(&self) -> Option<PathBuf> {
        self.active_flight.as_ref().and_then(|f| f.temp_path.clone())
    }

    /// The running session's file and this recorder's identity, as the group's `.kgrp` lists a member.
    fn member_file(&self) -> Option<MemberFile> {
        Some(MemberFile {
            temp_path: self.active_temp_path()?,
            craft_name: self.fc_info.craft_name.clone(),
            fc_variant: self.fc_info.fc_variant.clone(),
            fc_uid: self.fc_info.fc_uid.clone(),
        })
    }

    /// Follow the group coordinator (§3.2): join the running group or finalize the member session of an
    /// ended one. Run at the top of every status after the first, and by `tick` for silent recorders
    /// (`from_status` false — only a status counts as a sign of life for the member-stall rule).
    pub(crate) fn group_sync(&mut self, from_status: bool) {
        let Some(c) = self.coordinator.clone() else { return };
        let directive = c.sync(self.key(), self.group_id(), from_status);
        self.apply_group_directive(&c, directive);
    }

    /// Apply a coordinator directive to this recorder.
    fn apply_group_directive(&mut self, c: &GroupCoordinator, directive: GroupDirective) {
        match directive {
            GroupDirective::Stay => {}
            GroupDirective::Join(m) => {
                self.enter_member_mode(&m.group_id, &m.kgrp_path);
                // A running session goes on as the member session; without one, record from now on.
                self.start_recording_unarmed();
                if let Some(file) = self.member_file() {
                    c.member_recording(self.key(), &m.group_id, file);
                }
            }
            GroupDirective::Leave => {
                self.finalize_member();
                // Still armed although the group ended (the coordinator saw no arm — a missed one): the
                // next armed status starts a new flight instead of flying on unrecorded.
                self.was_armed = false;
            }
        }
    }

    /// Report a single-flight arm to the coordinator once its session runs: it may start a group with
    /// this arm, or take the session into the running one.
    fn report_arm(&mut self) {
        let Some(c) = self.coordinator.clone() else { return };
        let Some(session_start) = self.active_flight.as_ref().map(|f| f.start_time) else { return };
        let report = ArmReport {
            has_3d_fix: self.has_3d_fix(),
            lat: self.snapshot.lat,
            lon: self.snapshot.lon,
            alt_m: self.snapshot.alt_gps,
            session_start,
        };
        let directive = c.on_arm(self.key(), report);
        self.apply_group_directive(&c, directive);
    }

    /// Report the state after this connection's first status (adoption / continue-on-reconnect
    /// settled) — a recorder that connects while a group runs joins it here.
    fn report_first_status(&mut self) {
        let Some(c) = self.coordinator.clone() else { return };
        let report = FirstStatusReport {
            armed: self.was_armed,
            member_of: self.group_id().map(String::from),
            file: self.member_file(),
            session_start: self.active_flight.as_ref().map(|f| f.start_time),
        };
        let directive = c.on_first_status(self.key(), report);
        self.apply_group_directive(&c, directive);
    }

    /// Unregister from the coordinator on teardown (after a member session was suspended).
    fn report_teardown(&mut self) {
        if let Some(c) = self.coordinator.take() {
            let member_of = self.group_id().map(String::from);
            c.on_teardown(self.key(), self.was_armed, member_of.as_deref());
        }
    }

    /// Append a timeline event to the active session (its `session_events` and the in-memory copy),
    /// stamped on the session's relative timeline and the wall clock. No-op without a session.
    fn record_event(&mut self, kind: &str) {
        let now = self.clock.instant();
        let wall_ms = self.clock.utc().timestamp_millis();
        let Some(flight) = self.active_flight.as_mut() else { return };
        let event = FlightEvent {
            id: 0,
            flight_id: 0,
            timestamp_ms: now.saturating_duration_since(flight.start_instant).as_millis() as i64,
            wall_ms: Some(wall_ms),
            kind: kind.to_string(),
            code: None,
            text: None,
            source: Some("live".into()),
        };
        if let Some(conn) = flight.temp_db.as_ref() {
            if let Err(e) = db::insert_session_event(conn, &event) {
                log::warn!("Failed to write the {} event to the temp session: {}", kind, e);
            }
        }
        flight.events.push(event);
    }

    /// Whether the active session's last arm/disarm event is an arm (false without a session or
    /// without such an event).
    fn last_edge_is_arm(&self) -> bool {
        self.active_flight
            .as_ref()
            .and_then(|f| f.events.iter().rev().find(|e| e.kind == EVENT_ARM || e.kind == EVENT_DISARM))
            .is_some_and(|e| e.kind == EVENT_ARM)
    }

    /// Write this recorder's key and group membership into the active session's `session_meta`.
    fn write_membership_meta(&self) {
        let Some(conn) = self.active_flight.as_ref().and_then(|f| f.temp_db.as_ref()) else { return };
        let (role, group_id, group_file) = match &self.membership {
            Some(m) => (ROLE_MEMBER, Some(m.group_id.as_str()), Some(group_store::file_name_of(&m.kgrp_path))),
            None => (ROLE_SINGLE, None, None),
        };
        if let Err(e) = db::update_session_meta_membership(conn, self.key(), role, group_id, group_file.as_deref()) {
            log::warn!("Failed to write the session membership: {}", e);
        }
    }

    /// Group coordinator hook: member of `group_id` (its `.kgrp` at `kgrp_path`) from now on — the session
    /// records continuously and names the group in its `session_meta`. An unattended secondary stops
    /// auto-committing until `finalize_member` (§5e m2).
    pub fn enter_member_mode(&mut self, group_id: &str, kgrp_path: &Path) {
        log::info!("{} joins group flight {}", self.key(), group_id);
        self.auto_commit = false;
        self.membership = Some(GroupMembership { group_id: group_id.to_string(), kgrp_path: kgrp_path.to_path_buf() });
        self.write_membership_meta();
    }

    /// Group coordinator hook: back to single-flight rules (the running session, if any, continues as
    /// a single flight and is finalized by its next disarm).
    #[allow(dead_code)] // not used by the coordinator: a group always ends with `finalize_member`
    pub fn leave_member_mode(&mut self) {
        if let Some(m) = self.membership.take() {
            log::info!("{} leaves group flight {}", self.key(), m.group_id);
            self.write_membership_meta();
        }
    }

    /// Group coordinator hook (§5.5): the group started — record this connected vehicle although unarmed,
    /// without a fix (§5b). Member mode only (`enter_member_mode` first), else false; false as well when the
    /// temp store cannot open. True when a session runs afterwards. Emits nothing.
    pub fn start_recording_unarmed(&mut self) -> bool {
        if self.membership.is_none() { return false; }
        if self.active_flight.is_some() {
            return true;
        }
        self.start_fresh_session(false, "unarmed group-member start");
        if self.was_armed {
            self.record_event(EVENT_ARM);
        }
        self.active_flight.as_ref().is_some_and(|f| f.temp_db.is_some())
    }

    /// Group coordinator hook: the group ended — finalize this member's session with armed-segment stats and
    /// park it for the store prompt; leaves member mode (§5e m2). Returns whether a session was parked.
    pub fn finalize_member(&mut self) -> bool {
        if self.membership.is_none() {
            log::warn!("{}: finalize_member outside a group flight — ignored", self.key());
            return false;
        }
        let parked = match self.take_active_as_pending() {
            Some((session, count)) => {
                log::info!(
                    "Group member {} finalized: {}s armed, {} samples",
                    self.key(), session.flight.duration_sec.unwrap_or(0), count,
                );
                self.slots.park_group_member(session);
                true
            }
            None => false,
        };
        self.publish_active_path();
        self.membership = None;
        self.auto_commit = self.unattended;
        parked
    }

    /// The armed stretches of the running session; one still open ends now.
    #[allow(dead_code)] // tests; the coordinator reads the finalized session (`PendingSession::has_armed_time`)
    pub fn armed_segments(&self) -> Vec<ArmedSegment> {
        match &self.active_flight {
            Some(f) => armed_segments_from(&f.events, self.since(f.start_instant).as_millis() as i64),
            None => Vec::new(),
        }
    }

    /// Whether the running session has any armed time (§5.5: members without are listed unticked).
    #[allow(dead_code)] // tests; the coordinator reads the finalized session (`PendingSession::has_armed_time`)
    pub fn has_armed_time(&self) -> bool {
        !self.armed_segments().is_empty()
    }

    /// Update the protocol label (recorded in the flight metadata). Passive telemetry detects its
    /// sub-protocol from the stream after connect, so the handler refines the label (e.g.
    /// "Telemetry (SmartPort)") once locked — before a flight is created on arm.
    pub fn set_protocol(&mut self, protocol: &str) {
        self.protocol = protocol.to_string();
    }

    pub fn set_alt_relative(&mut self, relative: bool) {
        self.alt_relative = Some(relative);
        if let Some(conn) = self.active_flight.as_ref().and_then(|f| f.temp_db.as_ref()) {
            if let Err(e) = db::update_session_meta_alt_relative(conn, self.alt_relative) {
                log::warn!("Failed to update session_meta altitude reference: {}", e);
            }
        }
    }

    /// Start continuous raw logging on connect (`raw_always`): one session-level file incl. pre-arm data.
    pub fn start_continuous_log(&mut self) {
        if !self.settings.raw_always {
            return;
        }
        let now = self.clock.utc();
        let log_dir = self.raw_log_dir.as_path();

        // Use session timestamp + "session" label, flight_id=0 (no DB flight yet)
        if self.protocol == "MAVLink" {
            match TlogLogger::new(log_dir, 0, &now) {
                Ok(logger) => {
                    log::info!("Continuous tlog session started");
                    self.tlog_logger = Some(logger);
                }
                Err(e) => log::warn!("Failed to create continuous tlog: {}", e),
            }
        } else {
            // MSP: open the shared raw-serial sink; the transport writes into it (ADR-049).
            self.open_msp_raw_log(0, &now);
            log::info!("Continuous MSP raw session started");
        }
    }

    /// Open the shared MSP raw-serial logger (ADR-049) into the sink the transport writes to. No-op on
    /// MAVLink (that path records via `tlog_logger`).
    fn open_msp_raw_log(&self, flight_id: i64, now: &chrono::DateTime<Utc>) {
        if self.protocol == "MAVLink" {
            return;
        }
        // Don't reopen if a logger is already running — in continuous mode the connect path opens it
        // BEFORE the handshake (so the handshake's identity frames land in the log, ADR-049); the
        // recorder then adopts that one instead of starting a fresh (handshake-less) file.
        if self.msp_raw_sink.lock().map(|g| g.is_some()).unwrap_or(false) {
            return;
        }
        match MspRawLogger::new(self.raw_log_dir.as_path(), flight_id, now) {
            Ok(logger) => {
                if let Ok(mut g) = self.msp_raw_sink.lock() {
                    *g = Some(logger);
                }
            }
            Err(e) => log::warn!("Failed to create MSP raw log: {}", e),
        }
    }

    /// Flush + clear the shared MSP raw logger (so the transport stops writing).
    fn close_msp_raw_log(&self) {
        if let Ok(mut g) = self.msp_raw_sink.lock() {
            if let Some(mut logger) = g.take() {
                logger.close();
            }
        }
    }

    /// Feed attitude data from the scheduler
    pub fn on_attitude(&mut self, data: &AttitudeData) {
        self.snapshot.roll = Some(data.roll);
        self.snapshot.pitch = Some(data.pitch);
        self.snapshot.yaw = Some(data.yaw);
        self.maybe_record_sample();
    }

    /// Feed GPS data from the scheduler
    pub fn on_gps(&mut self, data: &GpsData) {
        self.snapshot.lat = Some(data.lat);
        self.snapshot.lon = Some(data.lon);
        self.snapshot.alt_gps = Some(data.alt_msl);
        self.snapshot.speed = Some(data.ground_speed);
        // DB column `heading` = course over ground (GpsData.course); the FC fused heading is stored
        // separately in `yaw` (from on_attitude). Kept distinct for the wind/crab analysis.
        self.snapshot.heading = Some(data.course);
        self.snapshot.fix_type = Some(data.fix_type);
        self.snapshot.num_sat = Some(data.num_sat);
        // Armed without a fix so far (§5e no-fix rule): the first 3D fix starts the recording — the
        // arm happened earlier, so the coordinator hears of it now (it may start a group with it).
        if self.awaiting_fix && self.active_flight.is_none() && self.has_3d_fix() {
            log::info!("{}: 3D GPS fix while armed — starting the recording", self.key());
            if self.start_armed_session() {
                self.set_home_if_due(true);
                self.report_arm();
            }
        }
        self.maybe_record_sample();
    }

    /// Whether an answer of the weather service would be stored now (a session with a temp store).
    pub fn records_weather(&self) -> bool {
        self.active_flight.as_ref().is_some_and(|f| f.temp_db.is_some())
    }

    /// An answer of the weather service; offered repeatedly, stored once per `seq` and session.
    pub fn on_weather(&mut self, seq: u64, lat: f64, lon: f64, source: &str, data_json: &str) {
        let now = self.clock.instant();
        let Some(flight) = self.active_flight.as_mut() else { return };
        if flight.weather_seq == seq {
            return;
        }
        let Some(conn) = flight.temp_db.as_ref() else { return };
        let elapsed_ms = now.saturating_duration_since(flight.start_instant).as_millis() as i64;
        // Also after a failed insert: the answer comes again every few seconds.
        flight.weather_seq = seq;
        if let Err(e) = db::insert_weather_record(conn, 0, elapsed_ms, lat, lon, source, data_json) {
            log::warn!("Failed to store the weather answer: {}", e);
        }
    }

    /// One raw message of one GPS receiver: a `gps_records` row while a flight is recorded.
    pub fn on_gps_receiver(&mut self, data: &GpsReceiverData) {
        let now = self.clock.instant();
        let Some(flight) = self.active_flight.as_mut() else { return };
        let Some(conn) = flight.temp_db.as_ref() else { return };
        let elapsed_ms = now.saturating_duration_since(flight.start_instant).as_millis() as i64;
        flight.gps_buffer.push((elapsed_ms, *data));
        // Normally flushed with the telemetry batch; this bounds it while no samples are recorded.
        if flight.gps_buffer.len() >= FLUSH_THRESHOLD {
            flush_gps(conn, &mut flight.gps_buffer);
        }
    }

    /// Feed altitude data from the scheduler
    pub fn on_altitude(&mut self, data: &AltitudeData) {
        self.snapshot.alt_baro = Some(data.altitude);
        self.snapshot.vario = Some(data.vario);
    }

    /// Feed analog data from the scheduler
    pub fn on_analog(&mut self, data: &AnalogData) {
        self.snapshot.voltage = Some(data.voltage);
        self.snapshot.current = Some(data.current);
        self.snapshot.mah_drawn = Some(data.mah_drawn);
        self.snapshot.rssi = Some(data.rssi);
        self.snapshot.battery_percentage = if data.battery_percentage > 0 { Some(data.battery_percentage) } else { None };
    }

    /// Feed unified RC-link stats — only updates the fields a given frame actually carries, so a
    /// RSSI-only protocol doesn't wipe LQ/SNR seen from another (and vice versa).
    pub fn on_linkstats(&mut self, data: &LinkStatsData) {
        if data.lq.is_some() { self.snapshot.link_quality = data.lq; }
        if data.snr_db.is_some() { self.snapshot.link_snr = data.snr_db; }
        if data.rssi_dbm.is_some() { self.snapshot.link_rssi_dbm = data.rssi_dbm; }
    }

    /// Mark the connected vehicle as a QuadPlane (ArduPilot `Q_ENABLE`). A QuadPlane reports
    /// MAV_TYPE_FIXED_WING → recorded as platform_type 1 (Airplane); override it to 7 (VTOL) so
    /// replay / the flight-detail vehicle-type field show the correct type. Idempotent.
    pub fn set_quadplane(&mut self) {
        self.fc_info.platform_type = 7; // PLATFORM_VTOL (matches the frontend platform table)
    }

    /// Live platform-type override (UAV Info panel): applies to the flight being recorded — its temp
    /// session meta too, so a crash-recovered session keeps it — and to every later flight on this
    /// link. Session-only; the value lives nowhere but in the recorded flights.
    pub fn set_platform_type(&mut self, platform_type: u8) {
        self.fc_info.platform_type = platform_type;
        if let Some(conn) = self.active_flight.as_ref().and_then(|f| f.temp_db.as_ref()) {
            if let Err(e) = db::update_session_meta_platform_type(conn, platform_type) {
                log::warn!("Failed to update session_meta platform type: {}", e);
            }
        }
    }

    /// The FC hardware id and firmware version of a vehicle that reported them only after its recorder
    /// was built. Applied like `set_fc_info`, to the running session and every later flight; the rest of
    /// the identity stays. `None` keeps the value.
    pub fn set_fc_identity(&mut self, fc_uid: Option<String>, fc_version: Option<String>) {
        let mut info = self.fc_info.clone();
        if fc_uid.is_some() {
            info.fc_uid = fc_uid;
        }
        if let Some(v) = fc_version {
            info.fc_version = v;
        }
        self.set_fc_info(info);
    }

    /// Replace the recorded FC identity for the running and every later flight on this link — when the
    /// MSP-over-MAVLink probe turns a MAVLink link into an INAV one. The protocol label stays (still a .tlog).
    pub fn set_fc_info(&mut self, fc_info: FcInfo) {
        self.fc_info = fc_info;
        if let Some(conn) = self.active_flight.as_ref().and_then(|f| f.temp_db.as_ref()) {
            let i = &self.fc_info;
            if let Err(e) = db::update_session_meta_identity(
                conn,
                &i.craft_name,
                &i.fc_variant,
                &i.fc_version,
                &i.board_id,
                i.platform_type,
                i.fc_uid.as_deref(),
            ) {
                log::warn!("Failed to update session_meta identity: {}", e);
            }
        }
        // A group member's `.kgrp` row carries the identity too (INAV over MAVLink: the probe's craft,
        // variant and FC id replace the heartbeat identity it joined with).
        if let (Some(c), Some(group_id), Some(file)) =
            (self.coordinator.clone(), self.group_id().map(String::from), self.member_file())
        {
            c.member_recording(self.key(), &group_id, file);
        }
    }

    /// Feed airspeed data from the scheduler
    pub fn on_airspeed(&mut self, data: &AirspeedData) {
        self.snapshot.airspeed = Some(data.airspeed);
    }

    /// Feed throttle (MSP2_INAV_MISC2 / VFR_HUD). Only the throttle percent is recorded; the message's
    /// uptime/flight-time are not (the flight timer is derived from the recording itself).
    pub fn on_misc2(&mut self, data: &Misc2Data) {
        self.snapshot.throttle = Some(data.throttle_pct as f64);
    }

    /// Feed the per-instance battery list (ArduPilot/PX4 multi-monitor). Each sample writes one
    /// `battery_records` row per instance (see maybe_record_sample). Empty for single-battery setups.
    pub fn on_batteries(&mut self, data: &[BatteryInstanceData]) {
        self.snapshot.batteries = data.to_vec();
    }

    /// Feed wind data (MAVLink WIND / INAV MSP2_INAV_WIND). Stored as the NED velocity vector
    /// (direction the air moves TOWARD) to match the imported VWN/VWE convention used on replay.
    pub fn on_wind(&mut self, data: &WindData) {
        let toward = (data.direction_from_deg + 180.0).to_radians();
        self.snapshot.wind_n_ms = Some(data.speed_ms * toward.cos());
        self.snapshot.wind_e_ms = Some(data.speed_ms * toward.sin());
    }

    /// Feed navigation status (MSP_NAV_STATUS) — the FC's current target waypoint + nav state.
    /// Recorded so a live-flown mission shows active-WP tracking on replay (matching the live map).
    pub fn on_nav_status(&mut self, data: &NavStatusData) {
        self.snapshot.active_wp_number = Some(data.active_wp_number as i32);
        self.snapshot.nav_state = Some(data.nav_state as i32);
    }

    /// The FC's current item from MAVLink `MISSION_CURRENT`, numbered as the live display gets it (0 = none).
    /// MAVLink carries no nav state, and its item numbers exceed `NavStatusData`'s `u8`.
    pub fn on_active_wp(&mut self, number: u16) {
        self.snapshot.active_wp_number = Some(number as i32);
    }

    /// Feed the FC's position target `(lat, lon, alt_m)` — see `TelemetryRecord::target_lat`. `None` = the
    /// FC reports no target.
    pub fn on_nav_target(&mut self, target: Option<(f64, f64, f64)>) {
        self.snapshot.target = target;
    }

    /// Feed GPS quality stats (MSP_GPSSTATISTICS) — HDOP/EPH/EPV carried in one message.
    pub fn on_gps_stats(&mut self, data: &GpsStatsData) {
        self.snapshot.gps_hdop = Some(data.hdop);
        self.snapshot.gps_eph = data.eph;
        self.snapshot.gps_epv = data.epv;
    }

    /// Feed per-sensor hardware health (MSP_SENSOR_STATUS), packed 2 bits/sensor into
    /// `hw_health_status` in the order documented in FLIGHTLOG_DATABASE.md (gyro, acc, mag, baro,
    /// gps, rangefinder, pitot). Values 0=NONE,1=OK,2=UNAVAILABLE,3=UNHEALTHY.
    pub fn on_sensor_status(&mut self, data: &SensorStatusData) {
        let packed = (data.gyro as i64 & 0x3)
            | ((data.acc as i64 & 0x3) << 2)
            | ((data.mag as i64 & 0x3) << 4)
            | ((data.baro as i64 & 0x3) << 6)
            | ((data.gps as i64 & 0x3) << 8)
            | ((data.rangefinder as i64 & 0x3) << 10)
            | ((data.pitot as i64 & 0x3) << 12);
        self.snapshot.hw_health_status = Some(packed);
    }

    /// Write a raw MAVLink frame to the tlog file (if active)
    pub fn write_raw_mavlink_frame(&mut self, raw_frame: &[u8]) {
        if let Some(ref mut logger) = self.tlog_logger {
            logger.write_frame(raw_frame);
        }
    }

    /// Feed the canonical flight mode (protocol-agnostic). Stored per telemetry row so replay reads
    /// it directly — no re-classification. See docs/active/FLIGHT_MODE_UNIFIED.md.
    pub fn on_flightmode(&mut self, fm: &crate::flightmode::FlightModeState) {
        // The target belongs to the mode it was reported in: until the FC reports the new mode's own, the
        // last mission item must not stand in as a guided target.
        if self.snapshot.mode_primary.as_deref() != Some(fm.primary.as_str()) {
            self.snapshot.target = None;
        }
        self.snapshot.mode_primary = Some(fm.primary.clone());
        self.snapshot.mode_modifiers = if fm.modifiers.is_empty() {
            None
        } else {
            Some(fm.modifiers.join(","))
        };
    }

    /// Feed status data — this is where arm/disarm transitions are detected
    pub fn on_status(&mut self, data: &StatusData) {
        self.snapshot.arming_flags = Some(data.arming_flags);
        self.snapshot.cpu_load = Some(data.cpu_load);
        self.snapshot.active_flight_mode_flags = Some(data.flight_mode_flags);

        let is_armed = (data.arming_flags & ARMED_FLAG) != 0;

        // Group flights (GROUP_FLIGHTS.md §3.2): after the first status, follow the coordinator (join a
        // running group, leave an ended one) before this status's arm/disarm edge is handled; the first
        // status reports its settled state (adoption / continue-on-reconnect) afterwards instead.
        let first = !self.first_status_seen;
        if !first {
            self.group_sync(true);
        }
        self.handle_status(is_armed);
        // An arm with a 3D fix takes its home here, at the arm (§5e M1); later fixes in `maybe_record_sample`.
        self.set_home_if_due(is_armed);
        if first {
            self.report_first_status();
        }
    }

    /// The first-status decisions and the arm/disarm edges of one status (`on_status`).
    fn handle_status(&mut self, is_armed: bool) {
        // First polled status (past any handshake residual flags): settle continue-on-reconnect (ADR-042); a
        // suspended group member of the same aircraft is adopted first, without a prompt. Unattended recorders
        // never claim one, and a session already running is never replaced.
        if !self.first_status_seen && self.active_flight.is_some() {
            log::warn!("{}: first status with a session already running — no adoption / continue-on-reconnect", self.key());
            self.first_status_seen = true;
        }
        if !self.first_status_seen {
            self.first_status_seen = true;
            // Without DB recording there is no group membership to continue (a member is a temp file).
            let suspended = if self.settings.db_enabled { self.slots.take_suspended_for(self.key(), &self.fc_info) } else { None };
            if let Some(p) = suspended {
                self.adopt_member(p, is_armed);
                self.was_armed = is_armed;
                return;
            }
            let resume = if self.auto_commit { None } else { self.slots.take_resume_for(self.key(), &self.fc_info) };
            if let Some(p) = resume {
                if is_armed {
                    log::info!("Continue-on-reconnect: armed on first poll — resuming the recovered session");
                    // MSL found by the frontend's check at arming: no arm edge on the ground comes again.
                    if p.alt_relative == Some(false) {
                        self.alt_relative = Some(false);
                    }
                    self.resume_session(p);
                } else {
                    log::info!("Continue-on-reconnect: disarmed on first poll — finalizing the recovered session");
                    self.stash_pending_and_emit_ended(p);
                }
                self.was_armed = is_armed;
                return;
            }
        }

        if is_armed && !self.was_armed {
            self.on_arm();
        } else if !is_armed && self.was_armed {
            self.on_disarm();
        } else if !is_armed && self.auto_commit {
            // Unattended: once the re-arm grace has lapsed, the parked flight is final — commit it.
            let now = self.clock.instant();
            let lapsed = self.slots.take_pending_if(self.key(), |p| {
                now.saturating_duration_since(p.disarm_instant) >= REARM_GRACE
            });
            if let Some(p) = lapsed { self.auto_commit_now(p); }
        }

        self.was_armed = is_armed;
    }

    /// The active session's track, thinned to the live trail's spacing and capped at the newest
    /// `MAX_TRACK_POINTS` (payload size). A row without a mode takes the one before it, the first rows the first known one.
    fn session_track(&self) -> Vec<TrackPoint> {
        let Some(flight) = self.active_flight.as_ref() else { return Vec::new() };
        let Some(conn) = flight.temp_db.as_ref() else { return Vec::new() };
        let rows = match db::read_session_track(conn) {
            Ok(rows) => rows,
            Err(e) => {
                log::warn!("Cannot read the track of the resumed session: {}", e);
                return Vec::new();
            }
        };
        let start_ms = flight.start_time.timestamp_millis();
        let mut points: Vec<TrackPoint> = Vec::new();
        for r in rows {
            let last = points.last();
            if last.is_some_and(|l| haversine_m(l.lat, l.lon, r.lat, r.lon) < MIN_TRACK_SPACING_M) {
                continue;
            }
            let mode = r.mode_primary.or_else(|| last.map(|l| l.mode.clone())).unwrap_or_default();
            let ts_ms = r.wall_ms.unwrap_or(start_ms + r.timestamp_ms);
            points.push(TrackPoint { lat: r.lat, lon: r.lon, alt_msl: r.alt_m, mode, ts_ms });
        }
        if let Some(first) = points.iter().find(|p| !p.mode.is_empty()).map(|p| p.mode.clone()) {
            points.iter_mut().take_while(|p| p.mode.is_empty()).for_each(|p| p.mode = first.clone());
        }
        let excess = points.len().saturating_sub(MAX_TRACK_POINTS);
        points.drain(..excess);
        points
    }

    /// Move a finalized session into this vehicle's pending entry and tell the frontend to show the
    /// End-Flight summary (Save/Discard). Used by `on_disarm` and the continue-on-reconnect
    /// disarmed-on-first-poll path.
    fn stash_pending_and_emit_ended(&self, mut session: PendingSession) {
        // A session queued before the database folder changed is saved where the database is now.
        session.db_path = self.db_file_path.clone();
        let ev = RecordingEndedEvent {
            duration_sec: session.flight.duration_sec.unwrap_or(0),
            max_alt_m: session.flight.max_alt_m.unwrap_or(0.0),
            max_speed_ms: session.flight.max_speed_ms.unwrap_or(0.0),
            max_distance_m: session.flight.max_distance_m.unwrap_or(0.0),
            total_distance_m: session.flight.total_distance_m.unwrap_or(0.0),
            battery_used_mah: session.flight.battery_used_mah,
            craft_name: session.flight.craft_name.clone(),
            fc_uid: session.flight.fc_uid.clone(),
        };
        self.slots.park_pending(self.key(), session);
        self.emit("flight-recording-ended", ev);
    }

    /// Called when an arm transition is detected. Resolves any pending session first (deferred
    /// commit + grace, ADR-041): a re-arm within the grace window continues the SAME log; beyond it
    /// the previous flight is auto-committed and a fresh session starts.
    fn on_arm(&mut self) {
        // Group member: an arm is only an event; a member without a session opens one now, fix or not (§5b).
        // The coordinator hears of the arm first — if the group ended meanwhile, the member session is
        // finalized and this arm starts a new flight.
        if let Some(group_id) = self.group_id().map(String::from) {
            let running = self.coordinator.as_ref().is_none_or(|c| c.on_member_arm(self.key(), &group_id));
            if running {
                if self.active_flight.is_none() {
                    self.start_fresh_session(false, "armed start, group member");
                }
                log::info!("ARM (group member {}) — recording continues", self.key());
                self.record_event(EVENT_ARM);
                return;
            }
            log::info!("ARM ({}) after group flight {} ended — a new flight", self.key(), group_id);
            self.finalize_member();
        }
        self.arm_single();
        // The coordinator may start a group with this arm, or take the session into a running one.
        self.report_arm();
    }

    /// A single-flight arm (`on_arm`): continue a running session, resume a pending one within the
    /// grace, or start a fresh one — only with a 3D fix (`start_armed_session`, §5e).
    fn arm_single(&mut self) {
        // A session still running (e.g. one that left member mode while disarmed) is never replaced:
        // the arm is only an event.
        if self.active_flight.is_some() {
            log::info!("ARM ({}) with a session still running — recording continues", self.key());
            self.record_event(EVENT_ARM);
            return;
        }
        // This vehicle's own pending session, else (attended recorders only) the one this aircraft
        // left on a connection that has closed since.
        let pending = self.slots.take_pending_for(self.key()).or_else(|| {
            if self.auto_commit { None } else { self.slots.take_detached_pending_for(self.key(), &self.fc_info) }
        });
        if let Some(p) = pending {
            if self.since(p.disarm_instant) < REARM_GRACE {
                self.resume_session(p);
                return;
            }
            // Grace lapsed → auto-commit the previous flight, then start a fresh session (with a fix). A
            // session whose commit already failed is not retried: blocking the telemetry thread at takeoff
            // would cost the new flight's first seconds. Its file stays kept for the next start.
            if self.slots.is_kept(&p.temp_path) {
                log::warn!(
                    "Re-arm: recording {} failed to save before — not retried now, offered at the next start",
                    p.temp_path.display(),
                );
                drop(p);
                self.start_armed_session();
                return;
            }
            if self.auto_commit {
                self.auto_commit_now(p);
                self.start_armed_session();
                return;
            }
            match self.slots.commit_protected(&p) {
                Ok(flight_id) => {
                    self.emit("flight-recording-committed", FlightRecordingEvent { flight_id });
                }
                Err(e) => {
                    // The new flight takes the pending slot at its disarm: the unsaved file stays on
                    // disk (kept by `commit_protected`) for the next start's orphan scan instead.
                    log::error!(
                        "Auto-commit on re-arm failed: {} — recording {} kept for the next start",
                        e, p.temp_path.display(),
                    );
                }
            }
        }
        self.start_armed_session();
    }

    /// Reopen a parked session's `.ktmp` as the active flight, its timeline continuing at `offset_ms(conn)`.
    /// False when it cannot be opened (the caller starts fresh). Callers guarantee no session is active: a
    /// running session is never replaced without being parked.
    fn reopen_session(&mut self, p: PendingSession, offset_ms: impl FnOnce(&Connection) -> i64) -> bool {
        debug_assert!(self.active_flight.is_none(), "reopen_session over a running session");
        // Taken out of its slot, the file is in no protected set until the flight is active again:
        // register it as live before reopening it.
        self.slots.set_live(self.published_path.as_ref(), Some(&p.temp_path));
        self.published_path = Some(p.temp_path.clone());
        let conn = match db::open_temp_session(&p.temp_path) {
            Ok(c) => c,
            Err(e) => {
                log::error!(
                    "Failed to reopen temp session {}: {} — kept for the next start, starting a fresh one",
                    p.temp_path.display(), e,
                );
                // Kept before it leaves the live set: a sweep in between must not find it unprotected.
                self.slots.keep_path(&p.temp_path);
                self.slots.set_live(Some(&p.temp_path), None);
                self.published_path = None;
                return false;
            }
        };
        // Recording again (live): a kept session gets the normal auto-commit back.
        self.slots.release_kept_path(&p.temp_path);
        let mut events = db::read_session_events(&conn).unwrap_or_else(|e| {
            log::warn!("Cannot read the events of {}: {}", p.temp_path.display(), e);
            Vec::new()
        });
        // A session written before events were recorded began at its arm (see `summarize_temp_session`).
        let legacy = db::read_session_meta(&conn).ok().flatten().is_some_and(|m| m.role.is_none());
        if legacy && !events.iter().any(|e| e.kind == EVENT_ARM) {
            events.insert(0, FlightEvent {
                id: 0,
                flight_id: 0,
                timestamp_ms: 0,
                wall_ms: None,
                kind: EVENT_ARM.into(),
                code: None,
                text: None,
                source: None,
            });
        }
        let offset = offset_ms(&conn).max(0);
        let now = self.clock.instant();
        let start_instant = now.checked_sub(Duration::from_millis(offset as u64)).unwrap_or(now);
        self.active_flight = Some(ActiveFlight {
            temp_db: Some(conn),
            temp_path: Some(p.temp_path),
            start_time: p.flight.start_time,
            start_instant,
            start_lat: p.flight.start_lat,
            start_lon: p.flight.start_lon,
            buffer: Vec::with_capacity(FLUSH_THRESHOLD),
            bat_buffer: Vec::new(),
            gps_buffer: Vec::new(),
            weather_seq: p.weather_seq,
            max_alt: p.flight.max_alt_m.unwrap_or(0.0),
            max_speed: p.flight.max_speed_ms.unwrap_or(0.0),
            max_distance: p.flight.max_distance_m.unwrap_or(0.0),
            total_distance: p.flight.total_distance_m.unwrap_or(0.0),
            last_lat: None,
            last_lon: None,
            start_mah: p.start_mah,
            events,
        });
        self.publish_active_path();
        true
    }

    /// Re-arm within grace — reopen the same `.ktmp`: the timeline resumes at the last sample (the gap stays
    /// visible in `wall_ms`), an `arm` event is written unless the last event already is one, and the
    /// session takes this recorder's `vehicle_key`. Called only while armed.
    fn resume_session(&mut self, p: PendingSession) {
        log::info!("Re-arm within grace — continuing the same recording");
        let last_timestamp_ms = p.last_timestamp_ms;
        if !self.reopen_session(p, |_| last_timestamp_ms) {
            self.start_fresh_session(true, "armed start, the session to resume could not be reopened");
            self.record_event(EVENT_ARM);
            return;
        }
        if !self.last_edge_is_arm() {
            self.record_event(EVENT_ARM);
        }
        self.write_membership_meta();
        self.emit("flight-recording-resumed", ());
        let points = self.session_track();
        if !points.is_empty() {
            log::info!("{}: resumed session, {} track points restored", self.key(), points.len());
            self.emit("flight-track-restored", TrackRestoredEvent { points });
        }
    }

    /// The same aircraft came back while its group ran: adopt its suspended member session (§3.2), keeping
    /// the REAL monotonic gap (a wall-clock step such as an NTP sync cannot shift it), so a group replay
    /// stays aligned. Writes `link_back` plus the arm/disarm missed meanwhile.
    fn adopt_member(&mut self, p: PendingSession, is_armed: bool) {
        log::info!("{}: adopting the suspended group-member session {}", self.key(), p.temp_path.display());
        self.auto_commit = false; // a member from now on, as after `enter_member_mode`
        self.membership = p.membership.clone();
        let offset_ms = p.last_timestamp_ms + self.since(p.disarm_instant).as_millis() as i64;
        let reopened = self.reopen_session(p, |_| offset_ms);
        if !reopened {
            // The file is gone or broken: record on into a new member file rather than lose the flight.
            self.start_fresh_session(false, "adopt fallback, the suspended session could not be reopened");
            if is_armed {
                self.record_event(EVENT_ARM);
            }
            return;
        }
        self.write_membership_meta();
        let was_armed = self.last_edge_is_arm();
        self.record_event(EVENT_LINK_BACK);
        if is_armed && !was_armed {
            self.record_event(EVENT_ARM);
        } else if !is_armed && was_armed {
            self.record_event(EVENT_DISARM);
        }
    }

    /// Open a brand-new session (temp store + raw logger); `announce` = emit `flight-recording-started`
    /// (members never do). Nothing reaches the main DB here — the `flight_id` is born at commit (ADR-041).
    fn start_fresh_session(&mut self, announce: bool, why: &str) {
        log::info!("{}: starting flight recording ({})", self.key(), why);
        self.awaiting_fix = false;

        let now = self.clock.utc();

        let (temp_db, temp_path) = if self.settings.db_enabled {
            let sessions_dir = self.sessions_dir.clone();
            // The vehicle key makes the name unique per recorder: two vehicles arming in the same
            // second ("arm all") must never share a file. Not the FC id — it is missing on secondary /
            // passive links and not unique (ArduPilot SITL instances share one).
            let path = sessions_dir.join(format!(
                "active_{}_{}.ktmp",
                now.format("%Y-%m-%d_%H%M%S"),
                file_key(self.key())
            ));
            // Registered before the file exists, so a concurrent discard sweep never sees it unprotected.
            self.slots.set_live(None, Some(&path));
            match db::open_temp_session(&path) {
                Ok(conn) => {
                    if let Err(e) = db::write_session_meta(
                        &conn,
                        &now,
                        &self.fc_info.craft_name,
                        &self.fc_info.fc_variant,
                        &self.fc_info.fc_version,
                        &self.fc_info.board_id,
                        self.fc_info.platform_type,
                        self.fc_info.fc_uid.as_deref(),
                        &self.protocol,
                        // The home is set at the first 3D fix while armed (`set_home_if_due`, §5e M1).
                        None,
                        None,
                    ) {
                        log::warn!("Failed to write session_meta: {}", e);
                    }
                    if let Err(e) = db::update_session_meta_alt_relative(&conn, self.alt_relative) {
                        log::warn!("Failed to write session_meta altitude reference: {}", e);
                    }
                    log::info!("Temp session store: {}", path.display());
                    (Some(conn), Some(path))
                }
                Err(e) => {
                    log::error!("Failed to open temp session store: {} — this flight won't be recorded to the DB", e);
                    self.slots.set_live(Some(&path), None);
                    (None, None)
                }
            }
        } else {
            (None, None)
        };

        // Start raw/tlog logger if enabled AND not already running (continuous mode). The raw log is
        // a parallel backup; it has no DB flight id, so it is named by a timestamp pseudo-id.
        let log_dir = self.raw_log_dir.as_path();
        let raw_pseudo_id = now.timestamp();

        if !self.settings.raw_always {
            // Non-continuous: create the per-flight raw logger for this protocol (named by a
            // timestamp pseudo-id, no DB flight id yet). MAVLink → tlog; MSP → shared raw-serial sink.
            if self.settings.raw_enabled {
                if self.protocol == "MAVLink" {
                    match TlogLogger::new(log_dir, raw_pseudo_id, &now) {
                        Ok(logger) => self.tlog_logger = Some(logger),
                        Err(e) => log::warn!("Failed to create tlog logger: {}", e),
                    }
                } else {
                    self.open_msp_raw_log(raw_pseudo_id, &now);
                }
            }
        }
        // else: continuous mode — loggers already running from start_continuous_log()

        // Enrichment (weather + geocode) is deferred to disarm — it needs the committed flight id.

        self.active_flight = Some(ActiveFlight {
            temp_db,
            temp_path,
            start_time: now,
            start_instant: self.clock.instant(),
            start_lat: None,
            start_lon: None,
            buffer: Vec::with_capacity(FLUSH_THRESHOLD),
            bat_buffer: Vec::new(),
            gps_buffer: Vec::new(),
            weather_seq: 0,
            max_alt: 0.0,
            max_speed: 0.0,
            max_distance: 0.0,
            total_distance: 0.0,
            last_lat: None,
            last_lon: None,
            start_mah: self.snapshot.mah_drawn,
            events: Vec::new(),
        });
        self.publish_active_path();
        self.write_membership_meta();

        log::info!("Flight recording started (db={})", self.settings.db_enabled);

        // Id-less signal that recording is active (the frontend resets its flown-mission baseline;
        // the actual mission link happens on `flight-recording-ended` once the id exists).
        if self.settings.db_enabled && announce {
            self.emit("flight-recording-started", ());
        }
    }

    /// Take the active flight, close its loggers and temp store, and build the finalized `PendingSession`
    /// (+ sample count); `None` in raw-only mode. The file stays registered as live until the caller parks
    /// or commits it and calls `publish_active_path`, so the hand-over leaves no unprotected gap.
    fn take_active_as_pending(&mut self) -> Option<(PendingSession, i64)> {
        let mut flight = self.active_flight.take()?;
        let end_time = self.clock.utc();
        let elapsed = self.since(flight.start_instant);
        let duration = elapsed.as_secs() as i64;
        let last_timestamp_ms = elapsed.as_millis() as i64;
        let battery_used = match (flight.start_mah, self.snapshot.mah_drawn) {
            (Some(start), Some(end)) if end >= start => Some(end - start),
            _ => None,
        };

        // Close raw/tlog logger (non-continuous mode) regardless of the DB path.
        if !self.settings.raw_always {
            self.close_msp_raw_log();
            if let Some(mut logger) = self.tlog_logger.take() {
                logger.close();
            }
        }

        let (Some(temp_db), Some(temp_path)) = (flight.temp_db.take(), flight.temp_path.clone())
        else {
            log::info!(
                "Flight ended (raw-only): {}s, max_alt={:.1}m, max_speed={:.1}m/s, distance={:.0}m",
                duration, flight.max_alt, flight.max_speed, flight.total_distance,
            );
            return None;
        };

        if !flight.buffer.is_empty() {
            if let Err(e) = db::insert_telemetry_batch(&temp_db, &flight.buffer) {
                log::error!("Failed to flush final telemetry batch to temp store: {}", e);
            }
        }
        if !flight.bat_buffer.is_empty() {
            if let Err(e) = db::insert_battery_records_batch(&temp_db, &flight.bat_buffer) {
                log::error!("Failed to flush final battery batch to temp store: {}", e);
            }
        }
        flush_gps(&temp_db, &mut flight.gps_buffer);
        let sample_count = db::temp_session_row_count(&temp_db).unwrap_or(0);
        let armed_segments = armed_segments_from(&flight.events, last_timestamp_ms);
        // A group member's stats count its armed segments only (§3.8), recomputed from the file; a read error
        // keeps the live whole-span stats rather than zeroing them.
        let member_stats = match &self.membership {
            Some(_) => match db::read_stats_samples(&temp_db) {
                Ok(rows) => {
                    let end_ms = rows.last().map(|r| r.timestamp_ms).unwrap_or(0);
                    let segments = armed_segments_from(&flight.events, end_ms);
                    // Home = the first 3D fix after the arm (§5e M1) — the live one, else from the track;
                    // none for a member that never armed (no start, no distance).
                    let home = valid_start(flight.start_lat, flight.start_lon).or_else(|| home_from_rows(&rows, &segments));
                    flight.start_lat = home.map(|h| h.0);
                    flight.start_lon = home.map(|h| h.1);
                    Some((stats_over_segments(&rows, &segments, flight.start_lat, flight.start_lon), segments))
                }
                Err(e) => {
                    log::warn!("Cannot read the member track for its stats: {} — keeping the live stats", e);
                    None
                }
            },
            None => None,
        };
        drop(temp_db); // checkpoint the WAL before any later ATTACH

        let (duration, battery_used, armed_segments) = match &member_stats {
            Some((s, segments)) => {
                flight.max_alt = s.max_alt;
                flight.max_speed = s.max_speed;
                flight.max_distance = s.max_distance;
                flight.total_distance = s.total_distance;
                (s.duration_sec, s.battery_used, segments.clone())
            }
            None => (duration, battery_used, armed_segments),
        };
        let flight_row = Flight {
            id: 0,
            start_time: flight.start_time,
            end_time: Some(end_time),
            duration_sec: Some(duration),
            source: "live".into(),
            craft_name: self.fc_info.craft_name.clone(),
            fc_variant: self.fc_info.fc_variant.clone(),
            fc_version: self.fc_info.fc_version.clone(),
            board_id: self.fc_info.board_id.clone(),
            platform_type: self.fc_info.platform_type,
            fc_uid: self.fc_info.fc_uid.clone(),
            protocol: self.protocol.clone(),
            start_lat: flight.start_lat,
            start_lon: flight.start_lon,
            location_name: None,
            weather_temp_c: None,
            weather_wind_ms: None,
            weather_wind_deg: None,
            weather_desc: None,
            max_alt_m: Some(flight.max_alt),
            max_speed_ms: Some(flight.max_speed),
            max_distance_m: Some(flight.max_distance),
            total_distance_m: Some(flight.total_distance),
            battery_used_mah: battery_used,
            notes: None,
            linked_flight_id: None,
            pilot_name: None,
            pilot_id: None,
            battery_serial: None,
            // Live recording: the GCS sits at the flight location, so its own offset is the
            // flight-local offset (ADR-048).
            utc_offset_min: Some(super::timezone::local_offset_min_now()),
            group_id: self.membership.as_ref().map(|m| m.group_id.clone()),
            vehicle_id: None,
        };
        Some((
            PendingSession {
                temp_path,
                db_path: self.db_file_path.clone(),
                flight: flight_row,
                disarm_instant: self.clock.instant(),
                start_mah: flight.start_mah,
                last_timestamp_ms,
                armed_segments,
                membership: self.membership.clone(),
                vehicle_key: Some(self.key().to_string()),
                weather_seq: flight.weather_seq,
                alt_relative: self.alt_relative.or(Some(false)),
            },
            sample_count,
        ))
    }

    /// Called when a disarm transition is detected. The flight is finalized as the pending session
    /// (deferred commit, ADR-041) and the frontend shows the End-Flight summary (Save / Discard); a
    /// re-arm resolves it instead. A group member only records the event and records on.
    fn on_disarm(&mut self) {
        if std::mem::take(&mut self.awaiting_fix) {
            log::info!("DISARM ({}) without a 3D GPS fix since the arm — nothing was recorded", self.key());
        }
        if let Some(group_id) = self.group_id().map(String::from) {
            log::info!("DISARM (group member {}) — recording continues", self.key());
            self.record_event(EVENT_DISARM);
            if let Some(c) = &self.coordinator {
                c.on_member_disarm(self.key(), &group_id);
            }
            return;
        }
        // A group that started meanwhile takes this session over instead of letting it end — every
        // connected vehicle records while a group flies (§5.5).
        if let Some(c) = self.coordinator.clone() {
            let directive = c.on_disarm(self.key());
            if matches!(directive, GroupDirective::Join(_)) {
                self.apply_group_directive(&c, directive);
                log::info!("DISARM ({}) — taken into the running group flight, recording continues", self.key());
                self.record_event(EVENT_DISARM);
                return;
            }
        }
        log::info!("DISARM detected — stopping flight recording");
        self.record_event(EVENT_DISARM);
        if let Some((session, _count)) = self.take_active_as_pending() {
            let dur = session.flight.duration_sec.unwrap_or(0);
            if self.auto_commit {
                // Unattended: park for the re-arm grace only; `on_status` commits it afterwards.
                self.slots.park_pending(self.key(), session);
                log::info!("Flight parked for auto-commit (disarm): {}s", dur);
            } else {
                self.stash_pending_and_emit_ended(session);
                log::info!("Flight pending commit (disarm): {}s", dur);
            }
        }
        self.publish_active_path();
    }

    /// Record a telemetry sample into the active flight (after attitude or GPS updates). Raw serial logging
    /// happens at the transport, not here.
    fn maybe_record_sample(&mut self) {
        // The first 3D fix after the arm becomes the home / stats reference (§5e M1).
        self.set_home_if_due(self.was_armed);
        let flight = match &mut self.active_flight {
            Some(f) => f,
            None => return,
        };

        let elapsed_ms = self.clock.instant().saturating_duration_since(flight.start_instant).as_millis() as i64;
        // Wall-clock stamp per row (schema v20): absolute time survives gaps and the resume offset.
        let wall_ms = self.clock.utc().timestamp_millis();

        // Relative altitude (baro, GPS fallback) drives the flight's max-altitude statistic and the
        // replay widget's relative reading. The stored `alt_m` is GPS MSL (see below).
        let alt_rel = self.snapshot.alt_baro.or(self.snapshot.alt_gps);

        let record = TelemetryRecord {
            id: 0,
            flight_id: 0, // temp store local id; rewritten to the main flight id on commit
            timestamp_ms: elapsed_ms,
            lat: self.snapshot.lat,
            lon: self.snapshot.lon,
            // GPS MSL — the replay map/3D height. NOT baro: it is relative to home, and replay AGL = baro − terrain
            // goes negative at any field above sea level.
            alt_m: self.snapshot.alt_gps,
            speed_ms: self.snapshot.speed,
            airspeed_ms: self.snapshot.airspeed,
            throttle_pct: self.snapshot.throttle,
            heading: self.snapshot.heading,
            vario_ms: self.snapshot.vario,
            voltage: self.snapshot.voltage,
            current_a: self.snapshot.current,
            mah_drawn: self.snapshot.mah_drawn,
            rssi: self.snapshot.rssi,
            battery_percentage: self.snapshot.battery_percentage,
            roll: self.snapshot.roll,
            pitch: self.snapshot.pitch,
            yaw: self.snapshot.yaw,
            fix_type: self.snapshot.fix_type,
            num_sat: self.snapshot.num_sat,
            cpu_load: self.snapshot.cpu_load,
            link_quality: self.snapshot.link_quality, // live LQ from the unified link-stats pipeline
            baro_alt_m: self.snapshot.alt_baro,
            gps_hdop: self.snapshot.gps_hdop,
            gps_eph: self.snapshot.gps_eph,
            gps_epv: self.snapshot.gps_epv,
            active_wp_number: self.snapshot.active_wp_number,
            active_flight_mode_flags: self.snapshot.active_flight_mode_flags.map(|f| f as i64),
            state_flags: None, // INAV stateFlags is Blackbox-only (no live MSP source)
            nav_state: self.snapshot.nav_state,
            nav_flags: None, // MSP_NAV_STATUS exposes the target WP + state, not the nav flag bitmask
            rx_signal_received: None,
            hw_health_status: self.snapshot.hw_health_status,
            baro_temperature: None,
            wind_n_ms: self.snapshot.wind_n_ms,
            wind_e_ms: self.snapshot.wind_e_ms,
            wind_d_ms: None,
            rc_data_json: None,
            rc_command_json: None,
            nav_lat: None,
            nav_lon: None,
            nav_alt_m: None,
            target_lat: self.snapshot.target.map(|t| t.0),
            target_lon: self.snapshot.target.map(|t| t.1),
            target_alt_m: self.snapshot.target.map(|t| t.2),
            mode_primary: self.snapshot.mode_primary.clone(),
            mode_modifiers: self.snapshot.mode_modifiers.clone(),
            link_snr: self.snapshot.link_snr,
            link_rssi_dbm: self.snapshot.link_rssi_dbm,
            wall_ms: Some(wall_ms),
        };

        // Update statistics (max altitude is the relative-to-home reading, like the Blackbox stats)
        if let Some(a) = alt_rel {
            if a > flight.max_alt {
                flight.max_alt = a;
            }
        }
        if let Some(s) = self.snapshot.speed {
            if s > flight.max_speed {
                flight.max_speed = s;
            }
        }

        // Distance tracking — positions below a 3D fix (or invalid) are recorded but count for nothing
        // (§5e M1); the next good one continues from the last good one.
        let position = match (self.snapshot.lat, self.snapshot.lon) {
            (Some(lat), Some(lon)) if counts_for_distance(lat, lon, self.snapshot.fix_type) => Some((lat, lon)),
            _ => None,
        };
        if let Some((lat, lon)) = position {
            if let (Some(prev_lat), Some(prev_lon)) = (flight.last_lat, flight.last_lon) {
                let dist = haversine_m(prev_lat, prev_lon, lat, lon);
                flight.total_distance += dist;
            }
            // Distance from start
            if let (Some(slat), Some(slon)) = (flight.start_lat, flight.start_lon) {
                let from_start = haversine_m(slat, slon, lat, lon);
                if from_start > flight.max_distance {
                    flight.max_distance = from_start;
                }
            }
            flight.last_lat = Some(lat);
            flight.last_lon = Some(lon);
        }

        // Per-instance battery rows for this same timestamp (multi-battery; ArduPilot/PX4). Only when
        // ≥2 monitors — single-battery flights replay from the denormalised primary on
        // telemetry_records (matches the import path), so we write nothing redundant here.
        if self.snapshot.batteries.len() >= 2 {
        for b in &self.snapshot.batteries {
            flight.bat_buffer.push(BatteryRecord {
                id: 0,
                flight_id: 0, // temp store local id; rewritten on commit
                timestamp_ms: elapsed_ms,
                instance: b.id,
                voltage: Some(b.voltage),
                current_a: Some(b.current),
                mah_drawn: Some(b.mah_drawn),
                battery_percentage: Some(b.percentage),
                cell_count: Some(b.cell_count),
                temperature: b.temperature,
            });
        }
        }

        // Buffer + flush into the temp session store (DB recording only). The temp store is the
        // durable buffer; the main DB is untouched until the commit on disarm.
        if let Some(ref temp_db) = flight.temp_db {
            flight.buffer.push(record);

            // Flush buffer when threshold reached
            if flight.buffer.len() >= FLUSH_THRESHOLD {
                let records = std::mem::replace(
                    &mut flight.buffer,
                    Vec::with_capacity(FLUSH_THRESHOLD),
                );
                if let Err(e) = db::insert_telemetry_batch(temp_db, &records) {
                    log::error!("Failed to flush telemetry batch to temp store: {}", e);
                }
                if !flight.bat_buffer.is_empty() {
                    let bat = std::mem::take(&mut flight.bat_buffer);
                    if let Err(e) = db::insert_battery_records_batch(temp_db, &bat) {
                        log::error!("Failed to flush battery batch to temp store: {}", e);
                    }
                }
                flush_gps(temp_db, &mut flight.gps_buffer);
            }
        }
    }

    /// Disconnect: an armed flight becomes a pending session and the frontend gets the RECOVERY prompt
    /// (`flight-recording-interrupted`) — the flight may not be over, so Continue-on-Reconnect is offered.
    pub fn shutdown(&mut self) {
        if self.membership.is_some() {
            self.suspend_member();
        } else if self.auto_commit {
            // Unattended: nothing to ask the operator — commit what there is.
            let parked = self.slots.take_pending_for(self.key());
            if let Some(p) = parked { self.auto_commit_now(p); }
            if let Some((session, _)) = self.take_active_as_pending() { self.auto_commit_now(session); }
            self.publish_active_path();
            self.close_continuous_loggers();
            self.report_teardown();
            self.slots.detach(self.key());
            return;
        } else if self.active_flight.is_some() {
            log::info!("Disconnect with active flight — stashed as pending (frontend confirmed, applies the action)");
            if let Some((session, _count)) = self.take_active_as_pending() {
                // Resolved by the frontend's Save/Discard/Continue.
                self.slots.park_pending(self.key(), session);
            }
            self.publish_active_path();
        }
        self.close_continuous_loggers();
        self.move_raw_logs_out();
        self.report_teardown();
        self.slots.detach(self.key());
    }

    /// Connection lost (device gone — e.g. USB unplugged), detected by the scheduler. Like `shutdown`,
    /// but emits `flight-recording-interrupted` so the frontend shows the recovery prompt — there was
    /// no chance to pre-confirm the disconnect (ADR-042).
    pub fn shutdown_lost(&mut self) {
        if self.auto_commit {
            self.shutdown(); // unattended: nothing to ask the operator — commit what there is
            return;
        }
        if self.membership.is_some() {
            // Mid-group: no recovery prompt — the group's store prompt covers the member later.
            self.suspend_member();
        } else if self.active_flight.is_some() {
            log::info!("Connection lost with active flight — offering recovery");
            if let Some((session, sample_count)) = self.take_active_as_pending() {
                let ev = RecordingInterruptedEvent {
                    temp_path: session.temp_path.to_string_lossy().to_string(),
                    craft_name: session.flight.craft_name.clone(),
                    start_time: session.flight.start_time.to_rfc3339(),
                    duration_sec: session.flight.duration_sec.unwrap_or(0),
                    sample_count,
                };
                // Save/Discard via commands; Continue moves it to the resume queue.
                self.slots.park_pending(self.key(), session);
                self.emit("flight-recording-interrupted", ev);
            }
            self.publish_active_path();
        }
        self.close_continuous_loggers();
        self.move_raw_logs_out();
        self.report_teardown();
        self.slots.detach(self.key());
    }

    /// A group member's link went away while its group runs (§3.2): write `link_lost`, close the
    /// session and keep it — protected — for the same aircraft's next recorder to adopt
    /// (`adopt_member`) or the coordinator to finalize when the group ends. No lifecycle event.
    fn suspend_member(&mut self) {
        if self.active_flight.is_none() {
            return;
        }
        self.record_event(EVENT_LINK_LOST);
        if let Some((session, _count)) = self.take_active_as_pending() {
            log::info!("Group member {} suspended (link gone) — {} kept for adoption", self.key(), session.temp_path.display());
            self.slots.park_suspended(session);
        }
        self.publish_active_path();
    }

    /// Android: the closed raw logs go to the shared folder the setting names. Called on both
    /// teardown paths, so a lost link moves them too.
    fn move_raw_logs_out(&self) {
        crate::user_file::move_raw_logs(&self.raw_log_dir, &self.settings.raw_log_path);
    }

    /// Close the continuous (pre-arm) raw/tlog loggers on disconnect.
    fn close_continuous_loggers(&mut self) {
        self.close_msp_raw_log();
        if let Some(mut logger) = self.tlog_logger.take() {
            log::info!("Closing continuous tlog session");
            logger.close();
        }
    }
}

/// Haversine distance in meters between two lat/lon points
fn haversine_m(lat1: f64, lon1: f64, lat2: f64, lon2: f64) -> f64 {
    const R: f64 = 6_371_000.0; // Earth radius in meters
    let d_lat = (lat2 - lat1).to_radians();
    let d_lon = (lon2 - lon1).to_radians();
    let lat1_r = lat1.to_radians();
    let lat2_r = lat2.to_radians();

    let a = (d_lat / 2.0).sin().powi(2)
        + lat1_r.cos() * lat2_r.cos() * (d_lon / 2.0).sin().powi(2);
    let c = 2.0 * a.sqrt().asin();

    R * c
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(timestamp_ms: i64) -> TelemetryRecord {
        TelemetryRecord {
            id: 0,
            flight_id: 0,
            timestamp_ms,
            lat: None,
            lon: None,
            alt_m: None,
            speed_ms: None,
            airspeed_ms: None,
            throttle_pct: None,
            heading: None,
            vario_ms: None,
            voltage: None,
            current_a: None,
            mah_drawn: None,
            rssi: None,
            battery_percentage: None,
            roll: None,
            pitch: None,
            yaw: None,
            fix_type: None,
            num_sat: None,
            cpu_load: None,
            link_quality: None,
            baro_alt_m: None,
            gps_hdop: None,
            gps_eph: None,
            gps_epv: None,
            active_wp_number: None,
            // Raw INAV flags without a canonical mode, so the read path derives the mode.
            active_flight_mode_flags: Some(1),
            state_flags: None,
            nav_state: None,
            nav_flags: None,
            rx_signal_received: None,
            hw_health_status: None,
            baro_temperature: None,
            wind_n_ms: None,
            wind_e_ms: None,
            wind_d_ms: None,
            rc_data_json: None,
            rc_command_json: None,
            nav_lat: None,
            nav_lon: None,
            nav_alt_m: None,
            target_lat: None,
            target_lon: None,
            target_alt_m: None,
            mode_primary: None,
            mode_modifiers: None,
            link_snr: None,
            link_rssi_dbm: None,
            wall_ms: None,
        }
    }

    fn pending(temp: &str, craft: &str, fc_uid: Option<&str>, start_offset_s: i64) -> PendingSession {
        PendingSession {
            temp_path: PathBuf::from(temp),
            db_path: PathBuf::from("unused.db"),
            flight: Flight {
                id: 0,
                start_time: DateTime::<Utc>::from_timestamp(1_700_000_000 + start_offset_s, 0).unwrap(),
                end_time: None,
                duration_sec: None,
                source: "live".into(),
                craft_name: craft.into(),
                fc_variant: "INAV".into(),
                fc_version: String::new(),
                board_id: String::new(),
                platform_type: 0,
                fc_uid: fc_uid.map(String::from),
                protocol: "MSP".into(),
                start_lat: None,
                start_lon: None,
                location_name: None,
                weather_temp_c: None,
                weather_wind_ms: None,
                weather_wind_deg: None,
                weather_desc: None,
                max_alt_m: None,
                max_speed_ms: None,
                max_distance_m: None,
                total_distance_m: None,
                battery_used_mah: None,
                notes: None,
                linked_flight_id: None,
                pilot_name: None,
                pilot_id: None,
                battery_serial: None,
                utc_offset_min: None,
                group_id: None,
                vehicle_id: None,
            },
            disarm_instant: Instant::now(),
            start_mah: None,
            last_timestamp_ms: 0,
            armed_segments: Vec::new(),
            membership: None,
            vehicle_key: None,
            weather_seq: 0,
            alt_relative: None,
        }
    }

    #[test]
    fn fake_clock_moves_both_readings_together() {
        let base = DateTime::<Utc>::from_timestamp(1_700_000_000, 0).unwrap();
        let clock = FakeClock::new(base);
        let i0 = clock.instant();
        assert_eq!(clock.utc(), base);
        clock.advance(Duration::from_millis(1500));
        assert_eq!(clock.instant().duration_since(i0), Duration::from_millis(1500));
        assert_eq!(clock.utc().timestamp_millis(), base.timestamp_millis() + 1500);
        clock.set(Duration::from_secs(10));
        assert_eq!(clock.instant().duration_since(i0), Duration::from_secs(10));
        assert_eq!(clock.utc().timestamp(), base.timestamp() + 10);
        clock.advance_instant(Duration::from_secs(5));
        assert_eq!(clock.instant().duration_since(i0), Duration::from_secs(15));
        assert_eq!(clock.utc().timestamp(), base.timestamp() + 10);
    }

    #[test]
    fn file_key_is_a_safe_file_name_fragment() {
        assert_eq!(file_key("L1:S2"), "L1-S2");
        assert_eq!(file_key("L12:S0"), "L12-S0");
    }

    /// Every file a recorder owns — live, pending (primary AND secondary), resume — is protected (M2),
    /// and one vehicle's slot never overwrites another's.
    #[test]
    fn session_slots_protect_every_live_pending_and_resume_file() {
        let slots = SessionSlots::default();
        slots.set_live(None, Some(&PathBuf::from("live_a.ktmp")));
        slots.set_live(None, Some(&PathBuf::from("live_b.ktmp")));
        slots.park_pending("L1:S1", pending("pend_primary.ktmp", "A", None, 0));
        slots.park_pending("L1:S2", pending("pend_secondary.ktmp", "B", None, 0));
        slots.put_resume("L3:S0".into(), pending("resume.ktmp", "C", None, 0)).unwrap();
        let mut keep: Vec<String> =
            slots.protected_paths().iter().map(|p| p.to_string_lossy().to_string()).collect();
        keep.sort();
        assert_eq!(
            keep,
            ["live_a.ktmp", "live_b.ktmp", "pend_primary.ktmp", "pend_secondary.ktmp", "resume.ktmp"]
        );
        // Swapping a live file drops the old one.
        slots.set_live(Some(&PathBuf::from("live_a.ktmp")), None);
        assert!(!slots.protected_paths().contains(&PathBuf::from("live_a.ktmp")));
    }

    /// `has_live_session` (the Compact refusal) is true exactly while some recorder — the primary or a
    /// secondary — writes a temp session; a finished flight awaiting Save is not a live recording.
    #[test]
    fn has_live_session_follows_every_recorder() {
        let rig = Rig::new("live-session");
        let (mut primary, _) = rig.recorder("L1:S1", fc("Primary", None));
        let (mut secondary, _) = rig.recorder("L1:S2", fc("Secondary", None));
        for rec in [&mut primary, &mut secondary] {
            rec.on_gps(&gps(2, 48.1, 11.5)); // a 3D fix: a single flight records only with one (§5e)
            rec.on_status(&status(false));
        }
        assert!(!rig.slots.has_live_session());
        secondary.on_status(&status(true));
        assert!(rig.slots.has_live_session(), "a secondary's recording counts");
        primary.on_status(&status(true));
        rig.advance_s(2);
        secondary.on_gps(&gps(2, 48.1, 11.5));
        secondary.on_status(&status(false));
        assert!(rig.slots.has_live_session(), "the primary still records");
        primary.on_gps(&gps(2, 48.1, 11.5));
        primary.on_status(&status(false));
        assert!(!rig.slots.has_live_session(), "pending sessions awaiting Save are not live");
    }

    #[test]
    fn take_pending_addresses_one_vehicle_and_refuses_to_guess() {
        let slots = SessionSlots::default();
        assert!(slots.take_pending(None).unwrap().is_none());
        // Single vehicle: no id needed (the pre-multi-vehicle command shape).
        slots.park_pending("L1:S1", pending("a.ktmp", "A", None, 0));
        assert_eq!(slots.take_pending(None).unwrap().unwrap().temp_path, PathBuf::from("a.ktmp"));
        // Two vehicles: an id is required, and it takes exactly that vehicle's session.
        slots.park_pending("L1:S1", pending("a.ktmp", "A", None, 0));
        slots.park_pending("L2:S0", pending("b.ktmp", "B", None, 0));
        assert!(slots.take_pending(None).is_err());
        assert!(slots.take_pending(Some("L9:S9")).unwrap().is_none());
        assert_eq!(slots.take_pending(Some("L2:S0")).unwrap().unwrap().temp_path, PathBuf::from("b.ktmp"));
        assert_eq!(slots.take_pending_for("L1:S1").unwrap().temp_path, PathBuf::from("a.ktmp"));
    }

    /// A pending session of a closed connection is claimed on arm by the same FC under its new key;
    /// another aircraft only takes it when it is the only one connected (single-slot behaviour).
    #[test]
    fn detached_pending_is_claimed_by_the_same_fc_or_a_lone_recorder() {
        let wing = FcInfo { craft_name: "Wing".into(), fc_variant: "INAV".into(), ..FcInfo::default() };
        let other = FcInfo { craft_name: "Quad".into(), fc_variant: "INAV".into(), ..FcInfo::default() };
        let slots = SessionSlots::default();
        slots.attach("L1:S0");
        slots.park_pending("L1:S0", pending("wing.ktmp", "Wing", None, 0));
        // Still connected → not up for grabs.
        slots.attach("L2:S0");
        assert!(slots.take_detached_pending_for("L2:S0", &wing).is_none());
        // L1 closes; L2 carries another aircraft and L3 is connected too → no guess.
        slots.detach("L1:S0");
        slots.attach("L3:S0");
        assert!(slots.take_detached_pending_for("L2:S0", &other).is_none());
        // The same FC reconnected as L3 claims it.
        assert_eq!(slots.take_detached_pending_for("L3:S0", &wing).unwrap().temp_path, PathBuf::from("wing.ktmp"));
        // Alone: the only detached session goes to whoever arms next, whatever its identity.
        slots.park_pending("L1:S0", pending("wing.ktmp", "Wing", None, 0));
        slots.detach("L3:S0");
        assert_eq!(slots.take_detached_pending_for("L2:S0", &other).unwrap().temp_path, PathBuf::from("wing.ktmp"));
    }

    #[test]
    fn resume_is_claimed_by_identity_then_oldest_when_alone() {
        let slots = SessionSlots::default();
        slots.attach("L1:S0");
        slots.attach("L2:S0");
        slots.put_resume("old".into(), pending("old.ktmp", "Other", None, 0)).unwrap();
        slots.put_resume("mine".into(), pending("mine.ktmp", "Wing", Some("UID1"), 60)).unwrap();
        let fc = FcInfo { craft_name: "Renamed".into(), fc_variant: "INAV".into(), fc_uid: Some("UID1".into()), ..FcInfo::default() };
        // Hardware id wins over the older entry and over a craft-name mismatch.
        assert_eq!(slots.take_resume_for("L2:S0", &fc).unwrap().temp_path, PathBuf::from("mine.ktmp"));
        // No match left and another vehicle connected → no guess.
        assert!(slots.take_resume_for("L2:S0", &fc).is_none());
        // Alone → the next connection takes the oldest (single-slot behaviour).
        slots.detach("L1:S0");
        assert_eq!(slots.take_resume_for("L2:S0", &fc).unwrap().temp_path, PathBuf::from("old.ktmp"));
        assert!(slots.take_resume_for("L2:S0", &fc).is_none());
    }

    /// Crash recovery reads an orphan `.ktmp`, which has no `flights` table: summarizing it must
    /// take the flight variant from `session_meta` instead of querying `flights`.
    #[test]
    fn summarize_temp_session_reads_a_ktmp_without_flights_table() {
        let temp_path = std::env::temp_dir()
            .join(format!("kite-recorder-test-recover-{}.ktmp", std::process::id()));
        db::remove_temp_session(&temp_path);
        {
            let conn = db::open_temp_session(&temp_path).unwrap();
            db::write_session_meta(
                &conn, &Utc::now(), "TestCraft", "INAV", "8.0.0", "TEST", 1, None, "MSP", None, None,
            )
            .unwrap();
            db::insert_telemetry_batch(&conn, &[record(0), record(100)]).unwrap();
        }

        let result = summarize_temp_session(temp_path.clone(), PathBuf::from("unused.db"), &SystemClock);
        let derived = db::open_temp_session(&temp_path)
            .and_then(|conn| db::read_flight_track(&conn, 0, Some("INAV")));
        db::remove_temp_session(&temp_path);

        let (session, count) = result.expect("recovery must read the .ktmp");
        assert_eq!(count, 2);
        assert_eq!(session.flight.fc_variant, "INAV");
        let expected = crate::flightmode::classify_inav(1).primary;
        let derived = derived.unwrap();
        assert_eq!(derived.len(), 2);
        for r in derived {
            assert_eq!(r.mode_primary.as_deref(), Some(expected.as_str()));
        }
    }

    // ── Group flights, steps 3–4 (Dev-Docs active/GROUP_FLIGHTS.md) ─────────────────────────────

    /// Captures the lifecycle events a recorder emits (no Tauri runtime).
    struct TestSink {
        key: String,
        emitted: Arc<Mutex<Vec<String>>>,
    }

    impl RecorderSink for TestSink {
        fn key(&self) -> &str {
            &self.key
        }
        fn emit_json(&self, event: &str, _payload: serde_json::Value) -> Result<(), String> {
            self.emitted.lock().unwrap().push(event.to_string());
            Ok(())
        }
    }

    /// A throw-away DB folder, the shared slots and one fake clock for every recorder of a test.
    struct Rig {
        dir: PathBuf,
        clock: Arc<FakeClock>,
        slots: SessionSlotsHandle,
    }

    impl Rig {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("kite-rec-{}-{}", name, std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            let base = DateTime::<Utc>::from_timestamp(1_700_000_000, 0).unwrap();
            Rig { dir, clock: Arc::new(FakeClock::new(base)), slots: Arc::new(SessionSlots::default()) }
        }

        fn base_ms(&self) -> i64 {
            1_700_000_000_000
        }

        fn recorder(&self, key: &str, fc: FcInfo) -> (FlightRecorder, Arc<Mutex<Vec<String>>>) {
            self.recorder_with(key, fc, false)
        }

        /// `raw_always`: continuous raw logging on (no raw file is written — `raw_enabled` stays off).
        fn recorder_with(&self, key: &str, fc: FcInfo, raw_always: bool) -> (FlightRecorder, Arc<Mutex<Vec<String>>>) {
            let emitted = Arc::new(Mutex::new(Vec::new()));
            let settings = FlightLogSettings {
                enabled: true,
                db_enabled: true,
                db_path: self.dir.to_string_lossy().to_string(),
                raw_log_path: self.dir.join("raw").to_string_lossy().to_string(),
                raw_enabled: false,
                raw_always,
            };
            let sink = TestSink { key: key.to_string(), emitted: emitted.clone() };
            let rec = FlightRecorder::with_clock(
                settings, fc, "MAVLink", false, sink, self.slots.clone(), Arc::new(Mutex::new(None)), self.clock.clone(),
            )
            .unwrap();
            (rec, emitted)
        }

        fn kgrp(&self, group_id: &str) -> PathBuf {
            group_store::group_file_path(&self.dir.join("sessions"), group_id)
        }

        fn advance_s(&self, s: u64) {
            self.clock.advance(Duration::from_secs(s));
        }
    }

    impl Drop for Rig {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    fn fc(craft: &str, uid: Option<&str>) -> FcInfo {
        FcInfo { craft_name: craft.into(), fc_variant: "ArduPilot".into(), fc_uid: uid.map(String::from), ..FcInfo::default() }
    }

    fn status(armed: bool) -> StatusData {
        StatusData {
            arming_flags: if armed { ARMED_FLAG } else { 0 },
            flight_mode_flags: 0,
            cpu_load: 0,
            sensor_status: 0,
            msp_rc_override: false,
        }
    }

    fn gps(fix_type: u8, lat: f64, lon: f64) -> GpsData {
        GpsData { fix_type, num_sat: 10, lat, lon, alt_msl: 100.0, ground_speed: 5.0, course: 0.0 }
    }

    fn active_path(rec: &FlightRecorder) -> PathBuf {
        rec.active_flight.as_ref().and_then(|f| f.temp_path.clone()).expect("an active session")
    }

    /// `(kind, timestamp_ms, wall_ms)` of a temp session's events (read through its own connection).
    fn file_events(path: &Path) -> Vec<(String, i64, Option<i64>)> {
        let conn = Connection::open(path).unwrap();
        db::read_session_events(&conn).unwrap().into_iter().map(|e| (e.kind, e.timestamp_ms, e.wall_ms)).collect()
    }

    fn file_rows(path: &Path) -> Vec<TelemetryRecord> {
        db::read_flight_track(&Connection::open(path).unwrap(), 0, None).unwrap()
    }

    fn kinds(events: &[(String, i64, Option<i64>)]) -> Vec<(&str, i64)> {
        events.iter().map(|(k, t, _)| (k.as_str(), *t)).collect()
    }

    fn seg(start_ms: i64, end_ms: i64) -> ArmedSegment {
        ArmedSegment { start_ms, end_ms }
    }

    fn event(kind: &str, timestamp_ms: i64) -> FlightEvent {
        FlightEvent {
            id: 0,
            flight_id: 0,
            timestamp_ms,
            wall_ms: Some(1_700_000_000_000 + timestamp_ms),
            kind: kind.into(),
            code: None,
            text: None,
            source: Some("live".into()),
        }
    }

    fn test_group(id: &str) -> crate::flightlog::types::FlightGroup {
        crate::flightlog::types::FlightGroup {
            id: id.into(),
            start_time: DateTime::<Utc>::from_timestamp(1_700_000_000, 0).unwrap(),
            end_time: None,
            utc_offset_min: Some(60),
            start_lat: None,
            start_lon: None,
            start_alt_m: None,
            location_name: None,
            weather_temp_c: None,
            weather_wind_ms: None,
            weather_wind_deg: None,
            weather_desc: None,
            notes: None,
            created_at: String::new(),
        }
    }

    #[test]
    fn armed_segments_pair_arm_and_disarm_events() {
        let events = [
            event(EVENT_DISARM, 0), // disarm while disarmed: ignored
            event(EVENT_ARM, 100),
            event(EVENT_ARM, 150), // arm while armed: ignored
            event(EVENT_LINK_LOST, 200),
            event(EVENT_DISARM, 300),
            event(EVENT_ARM, 900),
        ];
        assert_eq!(armed_segments_from(&events, 1000), [seg(100, 300), seg(900, 1000)]);
        assert!(armed_segments_from(&[], 1000).is_empty());
    }

    /// (a) Single-flight mode is unchanged — End-Flight on disarm, grace resume with the compressed
    /// timeline, grace-lapsed commit — and every arm/disarm is now an event, carried into the main DB.
    #[test]
    fn solo_arm_disarm_grace_unchanged_and_events_written() {
        let rig = Rig::new("solo");
        let (mut rec, emitted) = rig.recorder("L1:S1", fc("Solo", None));
        rec.on_gps(&gps(2, 48.1, 11.5)); // a 3D fix: a single flight records only with one (§5e)
        rec.on_status(&status(false));
        rec.on_status(&status(true));
        let path = active_path(&rec);
        assert!(path.file_name().unwrap().to_string_lossy().ends_with("_L1-S1.ktmp"));
        rig.advance_s(2);
        rec.on_gps(&gps(2, 48.1, 11.5));
        rec.on_status(&status(false));
        assert!(rec.active_flight.is_none());
        assert_eq!(*emitted.lock().unwrap(), ["flight-recording-started", "flight-recording-ended"]);
        assert!(rig.slots.protected_paths().contains(&path));

        // Re-arm within grace → same file, timeline continues at the last sample (gap compressed).
        rig.advance_s(3);
        rec.on_status(&status(true));
        assert_eq!(active_path(&rec), path);
        assert_eq!(emitted.lock().unwrap()[2..], ["flight-recording-resumed", "flight-track-restored"]);
        rig.advance_s(1);
        rec.on_gps(&gps(2, 48.1, 11.5));
        rec.on_status(&status(false));
        let events = file_events(&path);
        assert_eq!(kinds(&events), [("arm", 0), ("disarm", 2000), ("arm", 2000), ("disarm", 3000)]);
        // …while the wall clock keeps the 3 s the aircraft sat disarmed.
        assert_eq!(events[2].2, Some(rig.base_ms() + 5000));
        let meta = db::read_session_meta(&Connection::open(&path).unwrap()).unwrap().unwrap();
        assert_eq!((meta.role.as_deref(), meta.vehicle_key.as_deref(), meta.group_id), (Some("single"), Some("L1:S1"), None));

        // Grace lapsed → the previous flight is committed (with its events), a new one starts.
        rig.advance_s(6);
        rec.on_status(&status(true));
        let tail: Vec<String> = emitted.lock().unwrap().iter().skip(4).cloned().collect();
        assert_eq!(tail, ["flight-recording-ended", "flight-recording-committed", "flight-recording-started"]);
        assert!(!path.exists());
        assert_ne!(active_path(&rec), path);
        let main = db::open_database(&rig.dir.join("flights.db")).unwrap();
        let flight_id: i64 = main.query_row("SELECT MAX(id) FROM flights", [], |r| r.get(0)).unwrap();
        let committed = db::get_flight_events(&main, flight_id).unwrap();
        assert_eq!(committed.iter().map(|e| e.kind.as_str()).collect::<Vec<_>>(), ["arm", "disarm", "arm", "disarm"]);
        assert_eq!(db::get_flight(&main, flight_id).unwrap().unwrap().group_id, None);
    }

    /// (b) A group member records through a disarm: the disarm and the re-arm are events in ONE file —
    /// no pending session, no End-Flight, no grace (the re-arm comes 10 s later), no second start.
    #[test]
    fn member_disarm_rearm_is_one_file_without_pending_or_grace() {
        let rig = Rig::new("member");
        let kgrp = rig.kgrp("g1");
        let (mut rec, emitted) = rig.recorder("L1:S1", fc("A", None));
        rec.on_gps(&gps(2, 48.1, 11.5));
        rec.on_status(&status(false));
        rec.on_status(&status(true));
        let path = active_path(&rec);
        rec.enter_member_mode("g1", &kgrp);
        rig.advance_s(1);
        rec.on_gps(&gps(2, 48.1, 11.5));
        rec.on_status(&status(false));
        assert_eq!(active_path(&rec), path);
        rig.advance_s(10);
        rec.on_gps(&gps(2, 48.1, 11.5));
        rec.on_status(&status(true));
        assert_eq!(active_path(&rec), path);
        assert!(rig.slots.take_pending(None).unwrap().is_none());
        assert_eq!(*emitted.lock().unwrap(), ["flight-recording-started"]);
        assert_eq!(kinds(&file_events(&path)), [("arm", 0), ("disarm", 1000), ("arm", 11000)]);
        let meta = db::read_session_meta(&Connection::open(&path).unwrap()).unwrap().unwrap();
        assert_eq!(meta.role.as_deref(), Some("member"));
        assert_eq!(meta.group_id.as_deref(), Some("g1"));
        assert_eq!(meta.group_file.as_deref(), Some("group_g1.kgrp"));
        assert_eq!(rec.armed_segments(), [seg(0, 1000), seg(11000, 11000)]);
        assert!(rec.has_armed_time());
    }

    /// (c) `finalize_member` parks the session for the group prompt (never as a single-flight pending),
    /// with stats over the armed segments only — the climb while disarmed does not count.
    #[test]
    fn finalize_member_parks_for_the_group_with_armed_segment_stats() {
        let rig = Rig::new("finalize");
        let kgrp = rig.kgrp("g1");
        let (mut rec, emitted) = rig.recorder("L1:S2", fc("B", None));
        rec.on_gps(&gps(2, 48.1, 11.5));
        rec.on_status(&status(false));
        rec.on_status(&status(true));
        rec.enter_member_mode("g1", &kgrp);
        let path = active_path(&rec);
        let alt = |rec: &mut FlightRecorder, m: f64| rec.on_altitude(&AltitudeData { altitude: m, vario: 0.0 });
        alt(&mut rec, 10.0);
        rig.advance_s(2);
        rec.on_gps(&gps(2, 48.1, 11.5)); // t=2 s, armed, 10 m
        rec.on_status(&status(false)); // disarm at 2 s
        alt(&mut rec, 500.0);
        rig.advance_s(3);
        rec.on_gps(&gps(2, 48.1, 11.5)); // t=5 s, disarmed, 500 m — must not count
        rig.advance_s(1);
        rec.on_status(&status(true)); // arm at 6 s
        alt(&mut rec, 20.0);
        rig.advance_s(4);
        rec.on_gps(&gps(2, 48.1, 11.5)); // t=10 s, armed, 20 m
        rec.on_status(&status(false)); // last disarm at 10 s

        assert!(rec.finalize_member());
        assert!(rec.active_flight.is_none() && rec.membership.is_none());
        assert!(rig.slots.take_pending(None).unwrap().is_none());
        assert!(rig.slots.protected_paths().contains(&path));
        assert_eq!(*emitted.lock().unwrap(), ["flight-recording-started"]);
        let parked = rig.slots.take_group_members("g1");
        assert_eq!(parked.len(), 1);
        let p = &parked[0];
        assert_eq!(p.temp_path, path);
        assert_eq!(p.flight.group_id.as_deref(), Some("g1"));
        assert_eq!(p.membership, Some(GroupMembership { group_id: "g1".into(), kgrp_path: kgrp }));
        assert_eq!(p.armed_segments, [seg(0, 2000), seg(6000, 10000)]);
        assert!(p.has_armed_time());
        assert_eq!(p.flight.duration_sec, Some(6));
        assert_eq!(p.flight.max_alt_m, Some(20.0));
        assert!(rig.slots.take_group_members("g1").is_empty());
        assert!(!rig.slots.protected_paths().contains(&path));
    }

    /// (d) + §5.5: a connected vehicle recorded from the group's first arm but never armed itself has no
    /// armed time (listed unticked). Nothing is announced to the frontend.
    #[test]
    fn unarmed_member_has_no_armed_time() {
        let rig = Rig::new("unarmed");
        let (mut rec, emitted) = rig.recorder("L2:S1", fc("Passive", None));
        rec.on_gps(&gps(2, 48.1, 11.5));
        rec.on_status(&status(false));
        assert!(!rec.start_recording_unarmed()); // not a member: a single flight records only armed
        assert!(rec.active_flight.is_none());
        rec.enter_member_mode("g1", &rig.kgrp("g1"));
        assert!(rec.start_recording_unarmed());
        rig.advance_s(5);
        rec.on_gps(&gps(2, 48.2, 11.5));
        assert!(rec.armed_segments().is_empty());
        assert!(!rec.has_armed_time());
        assert!(rec.finalize_member());
        let p = rig.slots.take_group_members("g1").pop().unwrap();
        assert!(!p.has_armed_time());
        assert_eq!(p.flight.duration_sec, Some(0));
        assert_eq!(p.flight.total_distance_m, Some(0.0));
        assert!(emitted.lock().unwrap().is_empty());
        assert!(file_events(&p.temp_path).is_empty());
        assert_eq!(file_rows(&p.temp_path).len(), 1);
    }

    /// A MAVLink link feeds the active waypoint by itself: it is in the rows, the nav state stays empty.
    #[test]
    fn active_wp_of_a_mavlink_link_is_recorded() {
        let rig = Rig::new("active_wp");
        let (mut rec, _) = rig.recorder("L2:S1", fc("Plane", None));
        rec.on_gps(&gps(2, 48.1, 11.5));
        rec.on_status(&status(false));
        rec.enter_member_mode("g1", &rig.kgrp("g1"));
        assert!(rec.start_recording_unarmed());
        rec.on_active_wp(300);
        rig.advance_s(5);
        rec.on_gps(&gps(2, 48.2, 11.5));
        assert!(rec.finalize_member());
        let p = rig.slots.take_group_members("g1").pop().unwrap();
        let rows = file_rows(&p.temp_path);
        assert_eq!(rows.last().map(|r| (r.active_wp_number, r.nav_state)), Some((Some(300), None)));
    }

    /// (j) §5b: only the group initiator needs a fix — a member's unarmed start and a member's own arm
    /// both open a session without one.
    #[test]
    fn members_record_without_a_fix() {
        let rig = Rig::new("nofix");
        let kgrp = rig.kgrp("g1");
        let (mut a, emitted_a) = rig.recorder("L1:S3", fc("NoFix", None));
        a.enter_member_mode("g1", &kgrp);
        assert!(a.start_recording_unarmed()); // no GPS at all
        assert!(a.armed_segments().is_empty());
        assert!(emitted_a.lock().unwrap().is_empty()); // members never announce

        let (mut b, _) = rig.recorder("L1:S4", fc("NoFix2", None));
        b.enter_member_mode("g1", &kgrp);
        b.on_gps(&gps(0, 48.1, 11.5)); // position but no fix
        b.on_status(&status(false));
        b.on_status(&status(true));
        assert!(b.active_flight.is_some());
        assert_eq!(b.armed_segments(), [seg(0, 0)]);
    }

    /// (k) §5b: the initiator's requirement is a 3D fix on the unified scale plus a valid position —
    /// 2D (1) is not enough, 3D (2) and DGPS/RTK (3) are.
    #[test]
    fn has_3d_fix_needs_a_3d_fix_and_a_position() {
        let rig = Rig::new("fix3d");
        let (mut rec, _) = rig.recorder("L1:S5", fc("Fix", None));
        assert!(!rec.has_3d_fix()); // no GPS at all
        rec.on_gps(&gps(0, 48.1, 11.5)); // position but no fix
        assert!(!rec.has_3d_fix());
        rec.on_gps(&gps(1, 48.1, 11.5)); // 2D
        assert!(!rec.has_3d_fix());
        rec.on_gps(&gps(2, 0.0, 0.0)); // 3D flag but no position
        assert!(!rec.has_3d_fix());
        rec.on_gps(&gps(2, 48.1, 11.5)); // 3D
        assert!(rec.has_3d_fix());
        rec.on_gps(&gps(3, 48.1, 11.5)); // DGPS/RTK
        assert!(rec.has_3d_fix());
    }

    /// (h) A member suspended by its link and adopted by its new recorder keeps the real monotonic gap: the
    /// wall clock is held back over the outage, and the timeline still advances by the 30 s that passed.
    #[test]
    fn adopt_inside_a_group_keeps_the_monotonic_gap() {
        let rig = Rig::new("adopt");
        let kgrp = rig.kgrp("g1");
        let (mut a, emitted_a) = rig.recorder("L1:S2", fc("Wing", Some("UID1")));
        a.on_gps(&gps(2, 48.1, 11.5));
        a.on_status(&status(false));
        a.on_status(&status(true));
        a.enter_member_mode("g1", &kgrp);
        let path = active_path(&a);
        rig.advance_s(1);
        a.on_gps(&gps(2, 48.1, 11.5));
        a.shutdown_lost();
        drop(a);
        assert_eq!(*emitted_a.lock().unwrap(), ["flight-recording-started"]); // no recovery prompt
        assert!(rig.slots.take_pending(None).unwrap().is_none());
        assert!(rig.slots.protected_paths().contains(&path));

        rig.clock.advance_instant(Duration::from_secs(30)); // the wall clock does not move
        // Another aircraft reconnecting first does not take it.
        let (mut other, _) = rig.recorder("L3:S1", fc("Quad", Some("UID9")));
        other.on_status(&status(true));
        assert!(other.membership.is_none());
        // The same FC under a new link key adopts it on its first status.
        let (mut b, emitted_b) = rig.recorder("L2:S2", fc("Wing", Some("UID1")));
        b.on_gps(&gps(2, 48.1, 11.5));
        b.on_status(&status(true));
        assert_eq!(active_path(&b), path);
        assert_eq!(b.membership, Some(GroupMembership { group_id: "g1".into(), kgrp_path: kgrp }));
        rig.advance_s(1);
        b.on_gps(&gps(2, 48.1, 11.5));
        b.on_status(&status(false)); // member: an event, the session goes on
        assert!(emitted_b.lock().unwrap().is_empty());
        assert!(b.finalize_member());

        let events = file_events(&path);
        assert_eq!(kinds(&events), [("arm", 0), ("link_lost", 1000), ("link_back", 31000), ("disarm", 32000)]);
        let rows = file_rows(&path);
        assert_eq!(rows.iter().map(|r| r.timestamp_ms).collect::<Vec<_>>(), [1000, 32000]);
        // The wall stamps still tell the truth of the wall clock: it stood still over the outage.
        let walls: Vec<i64> = events.iter().map(|(_, _, w)| w.unwrap() - rig.base_ms()).collect();
        assert_eq!(walls, [0, 1000, 1000, 2000]);
        assert_eq!(rows.iter().map(|r| r.wall_ms.unwrap() - rig.base_ms()).collect::<Vec<_>>(), [1000, 2000]);
        // The new recorder's key is the session's now.
        let meta = db::read_session_meta(&Connection::open(&path).unwrap()).unwrap().unwrap();
        assert_eq!(meta.vehicle_key.as_deref(), Some("L2:S2"));
        let p = rig.slots.take_group_members("g1").pop().unwrap();
        // Armed through the outage (it never disarmed), so the 30 s gap counts as armed time.
        assert_eq!(p.armed_segments, [seg(0, 32000)]);
    }

    /// A member that comes back disarmed after disarming during the outage gets that disarm recorded.
    #[test]
    fn adopt_records_an_arm_change_during_the_outage() {
        let rig = Rig::new("adopt-disarmed");
        let (mut a, _) = rig.recorder("L1:S1", fc("Wing", Some("UID1")));
        a.on_gps(&gps(2, 48.1, 11.5));
        a.on_status(&status(true)); // first status armed, nothing to resume → an ordinary arm edge
        a.enter_member_mode("g1", &rig.kgrp("g1"));
        let path = active_path(&a);
        rig.advance_s(2);
        a.shutdown();
        drop(a);
        rig.clock.advance_instant(Duration::from_secs(8)); // the wall clock does not move
        let (mut b, _) = rig.recorder("L2:S1", fc("Wing", Some("UID1")));
        b.on_status(&status(false));
        assert_eq!(active_path(&b), path);
        assert_eq!(b.armed_segments(), [seg(0, 10000)]);
        assert_eq!(kinds(&file_events(&path)), [("arm", 0), ("link_lost", 2000), ("link_back", 10000), ("disarm", 10000)]);
    }

    /// m2: the wall-clock path kept for a future cross-restart adoption — the file's last
    /// (timestamp, wall) pair advanced by the wall gap, only while that gap is within 0..=24 h; a wall
    /// clock that stepped back or jumped far falls back to the monotonic offset.
    #[test]
    fn wall_pair_offset_is_bounded() {
        let rig = Rig::new("wall-pair");
        let path = rig.dir.join("sessions").join("pair.ktmp");
        let rows = [row(0, 48.0, 5.0, 10), row(1000, 48.0, 5.0, 10)];
        write_ktmp(&path, Some("member"), Some("g1"), &rows, &[event(EVENT_LINK_LOST, 1500)]);
        let conn = db::open_temp_session(&path).unwrap();
        let last_wall = rig.base_ms() + 1500;
        assert_eq!(wall_pair_offset_ms(&conn, last_wall + 30_000, 7), 31_500);
        assert_eq!(wall_pair_offset_ms(&conn, last_wall + MAX_WALL_GAP_MS, 7), 1500 + MAX_WALL_GAP_MS);
        assert_eq!(wall_pair_offset_ms(&conn, last_wall - 1, 7), 7);
        assert_eq!(wall_pair_offset_ms(&conn, last_wall + MAX_WALL_GAP_MS + 1, 7), 7);
        drop(conn);
        db::remove_temp_session(&path);
    }

    /// M1: an unattended (secondary) recorder auto-commits until member mode — its disarm parks the
    /// flight without the End-Flight dialog, a poll after the re-arm grace commits it, a lost link
    /// commits the running flight instead of raising the recovery prompt — and `enter_member_mode`
    /// switches auto-commit off.
    #[test]
    fn secondary_auto_commits_until_member_mode() {
        let rig = Rig::new("autocommit");
        let (mut rec, emitted) = rig.recorder("L1:S2", fc("ArduPilot #2", None));
        rec.set_auto_commit(true);
        rec.on_gps(&gps(2, 48.1, 11.5)); // a 3D fix: a single flight records only with one (§5e)
        rec.on_status(&status(false));
        rec.on_status(&status(true));
        let first = active_path(&rec);
        rig.advance_s(2);
        rec.on_gps(&gps(2, 48.1, 11.5));
        rec.on_status(&status(false));
        assert!(rec.active_flight.is_none());
        assert!(rig.slots.protected_paths().contains(&first));
        rig.advance_s(3);
        rec.on_status(&status(false)); // inside the grace: still parked
        assert!(first.exists());
        rig.advance_s(3);
        rec.on_status(&status(false)); // grace lapsed: committed
        assert!(!first.exists());
        assert!(rig.slots.take_pending(None).unwrap().is_none());
        assert_eq!(*emitted.lock().unwrap(), ["flight-recording-started", "flight-recording-autocommitted"]);

        rec.on_status(&status(true));
        rig.advance_s(1);
        rec.on_gps(&gps(2, 48.1, 11.5));
        rec.shutdown_lost();
        let tail: Vec<String> = emitted.lock().unwrap().iter().skip(2).cloned().collect();
        assert_eq!(tail, ["flight-recording-started", "flight-recording-autocommitted"]);
        assert!(rig.slots.take_pending(None).unwrap().is_none());
        let main = db::open_database(&rig.dir.join("flights.db")).unwrap();
        let n: i64 = main.query_row("SELECT COUNT(*) FROM flights", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 2);

        let (mut member, _) = rig.recorder("L1:S3", fc("ArduPilot #3", None));
        member.set_auto_commit(true);
        member.enter_member_mode("g1", &rig.kgrp("g1"));
        assert!(!member.auto_commit);
    }

    /// §5e m2: a secondary that was a group member auto-commits again after the group (`finalize_member`
    /// restores it); an attended recorder stays attended.
    #[test]
    fn finalize_member_restores_auto_commit() {
        let rig = Rig::new("autocommit-restore");
        let (mut secondary, _) = rig.recorder("L1:S2", fc("ArduPilot #2", None));
        secondary.set_auto_commit(true);
        secondary.enter_member_mode("g1", &rig.kgrp("g1"));
        assert!(secondary.start_recording_unarmed());
        assert!(!secondary.auto_commit);
        assert!(secondary.finalize_member());
        assert!(secondary.auto_commit, "unattended again after the group");

        let (mut primary, _) = rig.recorder("L1:S1", fc("Primary", None));
        primary.enter_member_mode("g1", &rig.kgrp("g1"));
        assert!(primary.start_recording_unarmed());
        assert!(primary.finalize_member());
        assert!(!primary.auto_commit);
    }

    /// §5e M1: a member recording since before its arm takes its home at the first 3D fix AFTER the arm —
    /// the (0,0) rows while GPS acquires and a 2D fix stay in the file but count for nothing; the max
    /// distance is measured from that home. The recovery path derives the same home from the track.
    #[test]
    fn member_home_is_the_first_3d_fix_after_its_arm() {
        let rig = Rig::new("member-home");
        let (mut rec, _) = rig.recorder("L1:S2", fc("B", None));
        rec.enter_member_mode("g1", &rig.kgrp("g1"));
        assert!(rec.start_recording_unarmed());
        let path = active_path(&rec);
        rig.advance_s(1);
        rec.on_gps(&gps(0, 0.0, 0.0)); // t=1 s, GPS acquiring: "null island"
        rec.on_status(&status(false));
        rig.advance_s(1);
        rec.on_status(&status(true)); // arm at 2 s, still no fix
        rig.advance_s(1);
        rec.on_gps(&gps(1, 48.0, 11.5)); // t=3 s, 2D only
        rig.advance_s(1);
        rec.on_gps(&gps(2, 48.1, 11.5)); // t=4 s, first 3D fix after the arm → home
        rig.advance_s(1);
        rec.on_gps(&gps(2, 48.11, 11.5)); // t=5 s
        rig.advance_s(1);
        rec.on_status(&status(false)); // disarm at 6 s
        let meta = db::read_session_meta(&Connection::open(&path).unwrap()).unwrap().unwrap();
        assert_eq!((meta.start_lat, meta.start_lon), (Some(48.1), Some(11.5)));
        assert!(rec.finalize_member());

        let p = rig.slots.take_group_members("g1").pop().unwrap();
        assert_eq!((p.flight.start_lat, p.flight.start_lon), (Some(48.1), Some(11.5)));
        let leg = haversine_m(48.1, 11.5, 48.11, 11.5);
        assert!((p.flight.max_distance_m.unwrap() - leg).abs() < 1e-6, "{:?}", p.flight.max_distance_m);
        assert!((p.flight.total_distance_m.unwrap() - leg).abs() < 1e-6, "{:?}", p.flight.total_distance_m);
        assert_eq!(file_rows(&path).len(), 4, "the rows before the fix stay in the recording");

        // Recovery: the stored home, and — without one — the same home from the track.
        let (r, _) = summarize_temp_session(path.clone(), rig.dir.join("flights.db"), rig.clock.as_ref()).unwrap();
        assert_eq!((r.flight.start_lat, r.flight.start_lon), (Some(48.1), Some(11.5)));
        Connection::open(&path).unwrap().execute("UPDATE session_meta SET start_lat = NULL, start_lon = NULL", []).unwrap();
        let (r, _) = summarize_temp_session(path.clone(), rig.dir.join("flights.db"), rig.clock.as_ref()).unwrap();
        assert_eq!((r.flight.start_lat, r.flight.start_lon), (Some(48.1), Some(11.5)));
        assert!((r.flight.max_distance_m.unwrap() - leg).abs() < 1e-6);
        db::remove_temp_session(&path);
    }

    /// §5e M1: a member that never arms has no home and no distance, however far it moved with a fix.
    #[test]
    fn never_armed_member_has_no_start_and_no_distance() {
        let rig = Rig::new("member-unarmed-home");
        let (mut rec, _) = rig.recorder("L1:S3", fc("Passive", None));
        rec.enter_member_mode("g1", &rig.kgrp("g1"));
        rec.on_gps(&gps(2, 48.1, 11.5));
        rec.on_status(&status(false));
        assert!(rec.start_recording_unarmed());
        rig.advance_s(5);
        rec.on_gps(&gps(2, 48.2, 11.5));
        assert!(rec.finalize_member());
        let p = rig.slots.take_group_members("g1").pop().unwrap();
        assert_eq!((p.flight.start_lat, p.flight.start_lon), (None, None));
        assert_eq!((p.flight.max_distance_m, p.flight.total_distance_m), (Some(0.0), Some(0.0)));
        let (r, _) = summarize_temp_session(p.temp_path.clone(), rig.dir.join("flights.db"), rig.clock.as_ref()).unwrap();
        assert_eq!((r.flight.start_lat, r.flight.max_distance_m), (None, Some(0.0)));
        db::remove_temp_session(&p.temp_path);
    }

    /// §5e no-fix rule: a single flight armed without a 3D fix records nothing — no session, no event,
    /// no End-Flight — and its disarm leaves nothing pending.
    #[test]
    fn solo_arm_without_fix_records_nothing() {
        let rig = Rig::new("solo-nofix");
        let (mut rec, emitted) = rig.recorder("L1:S1", fc("Solo", None));
        rec.on_gps(&gps(1, 48.1, 11.5)); // 2D only
        rec.on_status(&status(false));
        rec.on_status(&status(true));
        assert!(rec.active_flight.is_none());
        rig.advance_s(10);
        rec.on_gps(&gps(1, 48.2, 11.5));
        rec.on_status(&status(false));
        assert!(rec.active_flight.is_none());
        assert!(emitted.lock().unwrap().is_empty());
        assert!(rig.slots.take_pending(None).unwrap().is_none());
        // The awaited fix arriving after the disarm starts nothing either.
        rec.on_gps(&gps(2, 48.2, 11.5));
        assert!(rec.active_flight.is_none());
    }

    /// §5e no-fix rule: the fix arriving while still armed starts the recording then — its home is that
    /// position, its timeline starts there with the arm.
    #[test]
    fn solo_fix_while_armed_starts_the_recording_at_that_point() {
        let rig = Rig::new("solo-fix-later");
        let (mut rec, emitted) = rig.recorder("L1:S1", fc("Solo", None));
        rec.on_status(&status(false));
        rec.on_status(&status(true)); // armed, no GPS at all
        rig.advance_s(3);
        rec.on_gps(&gps(0, 0.0, 0.0));
        assert!(rec.active_flight.is_none());
        rig.advance_s(1);
        rec.on_gps(&gps(2, 48.1, 11.5)); // the fix → recording starts here
        let path = active_path(&rec);
        assert_eq!(*emitted.lock().unwrap(), ["flight-recording-started"]);
        rig.advance_s(2);
        rec.on_gps(&gps(2, 48.11, 11.5));
        rec.on_status(&status(false));
        assert_eq!(kinds(&file_events(&path)), [("arm", 0), ("disarm", 2000)]);
        let p = rig.slots.take_pending_for("L1:S1").expect("pending after the disarm");
        assert_eq!((p.flight.start_lat, p.flight.start_lon), (Some(48.1), Some(11.5)));
        assert!((p.flight.max_distance_m.unwrap() - haversine_m(48.1, 11.5, 48.11, 11.5)).abs() < 1e-6);
        assert_eq!(p.flight.start_time.timestamp_millis(), rig.base_ms() + 4000);
        db::remove_temp_session(&p.temp_path);
    }

    /// A vehicle that reports its FC id / firmware version after the recording started (a secondary on a
    /// shared link answers its AUTOPILOT_VERSION request then): the running session's meta and the
    /// finalized flight carry them; the synthetic craft name stays.
    #[test]
    fn identity_reported_after_the_start_reaches_the_flight() {
        let rig = Rig::new("late-identity");
        let (mut rec, _) = rig.recorder("L1:S2", FcInfo { craft_name: "PX4 #2".into(), fc_variant: "PX4".into(), ..FcInfo::default() });
        rec.on_status(&status(false));
        rec.on_gps(&gps(2, 48.1, 11.5));
        rec.on_status(&status(true));
        let path = active_path(&rec);
        rec.set_fc_identity(Some("UIDX".into()), Some("1.15.0".into()));
        let meta = db::read_session_meta(&Connection::open(&path).unwrap()).unwrap().unwrap();
        assert_eq!((meta.fc_uid.as_deref(), meta.fc_version.as_str()), (Some("UIDX"), "1.15.0"));
        // `None` keeps what is known.
        rec.set_fc_identity(None, None);
        rig.advance_s(10);
        rec.on_gps(&gps(2, 48.11, 11.5));
        rec.on_status(&status(false));
        let p = rig.slots.take_pending_for("L1:S2").expect("pending after the disarm");
        assert_eq!((p.flight.fc_uid.as_deref(), p.flight.fc_version.as_str()), (Some("UIDX"), "1.15.0"));
        assert_eq!(p.flight.craft_name, "PX4 #2");
        db::remove_temp_session(&p.temp_path);
    }

    /// §5e no-fix rule, exception: with continuous logging on, the arm records without a fix; the home
    /// is the first 3D fix while armed.
    #[test]
    fn continuous_logging_records_from_the_arm_without_a_fix() {
        let rig = Rig::new("solo-continuous");
        let (mut rec, emitted) = rig.recorder_with("L1:S1", fc("Solo", None), true);
        rec.on_status(&status(false));
        rec.on_status(&status(true)); // armed, no GPS
        let path = active_path(&rec);
        assert_eq!(*emitted.lock().unwrap(), ["flight-recording-started"]);
        rig.advance_s(2);
        rec.on_gps(&gps(2, 48.1, 11.5));
        rig.advance_s(1);
        rec.on_status(&status(false));
        assert_eq!(kinds(&file_events(&path)), [("arm", 0), ("disarm", 3000)]);
        let p = rig.slots.take_pending_for("L1:S1").unwrap();
        assert_eq!(p.flight.start_time.timestamp_millis(), rig.base_ms());
        assert_eq!((p.flight.start_lat, p.flight.start_lon), (Some(48.1), Some(11.5)));
        db::remove_temp_session(&p.temp_path);
    }

    /// §5e M2: without an FC id on one side and with an empty craft name, two sessions are never the same
    /// aircraft (no adoption, no claim of a detached pending session); the same FC id still matches, and
    /// a lone recorder still takes the only detached session.
    #[test]
    fn identity_less_sessions_are_never_the_same_aircraft() {
        let anon = FcInfo { fc_variant: "INAV".into(), ..FcInfo::default() };
        let anon_session = pending("anon.ktmp", "", None, 0);
        assert!(!same_fc(&anon_session, "L2:S0", &anon));
        assert!(same_fc(&pending("uid.ktmp", "", Some("UID1"), 0), "L2:S0", &FcInfo { fc_uid: Some("UID1".into()), ..anon.clone() }));
        assert!(same_fc(&pending("named.ktmp", "Wing", None, 0), "L2:S0", &FcInfo { craft_name: "Wing".into(), ..anon.clone() }));

        let slots = SessionSlots::default();
        slots.attach("L2:S0");
        slots.attach("L3:S0");
        slots.park_pending("L1:S0", pending("anon.ktmp", "", None, 0)); // its connection has closed
        assert!(slots.take_detached_pending_for("L2:S0", &anon).is_none(), "no guess with others connected");
        slots.detach("L3:S0");
        assert!(slots.take_detached_pending_for("L2:S0", &anon).is_some(), "the lone recorder still takes it");

        slots.park_suspended(pending("susp.ktmp", "", None, 0));
        assert!(slots.take_suspended_for("L2:S0", &anon).is_none());
        slots.park_suspended(pending("susp-uid.ktmp", "", Some("UID1"), 0));
        assert!(slots.take_suspended_for("L2:S0", &FcInfo { fc_uid: Some("UID1".into()), ..anon }).is_some());
    }

    /// Without a hardware id: same vehicle key and variant within this run = same aircraft; without a
    /// craft name, another link or a recovered session is not. A MAVLink secondary's synthetic craft name
    /// still matches across links (the residual GROUP_FLIGHTS.md step 6 removes).
    #[test]
    fn identity_less_sessions_match_by_vehicle_key_within_the_run() {
        let sim = FcInfo { fc_variant: "PX4".into(), ..FcInfo::default() };
        let recorded = |key: Option<&str>, craft: &str| {
            let mut p = pending("sim.ktmp", craft, None, 0);
            p.flight.fc_variant = "PX4".into();
            PendingSession { vehicle_key: key.map(String::from), ..p }
        };

        assert!(same_fc(&recorded(Some("L1:S3"), ""), "L1:S3", &sim), "same link, same sysid");
        assert!(!same_fc(&recorded(Some("L1:S3"), ""), "L1:S4", &sim), "another sysid on the link");
        assert!(!same_fc(&recorded(Some("L1:S3"), ""), "L2:S3", &sim), "the same sysid on another link");
        assert!(!same_fc(&recorded(Some("L1:S0"), ""), "L2:S0", &sim), "MSP: a reconnect is a new link");
        assert!(!same_fc(&recorded(None, ""), "L1:S3", &sim), "recovered from disk: no session identity");
        let ardu = FcInfo { fc_variant: "ArduPlane".into(), ..sim.clone() };
        assert!(!same_fc(&recorded(Some("L1:S3"), ""), "L1:S3", &ardu), "same key, another firmware variant");

        // Secondaries (handler.rs `secondary_recorder`): synthetic craft name "<variant> #<sysid>".
        let secondary = FcInfo { craft_name: "PX4 #3".into(), ..sim.clone() };
        assert!(same_fc(&recorded(Some("L1:S3"), "PX4 #3"), "L2:S3", &secondary), "residual without ids: matches across links by the synthetic name");
        assert!(!same_fc(&recorded(Some("L1:S3"), "PX4 #3"), "L2:S4", &FcInfo { craft_name: "PX4 #4".into(), ..sim.clone() }));
        // With real FC ids on BOTH sides they are told apart — at adoption time the claimant's id is
        // usually not known yet (it arrives after the first status), see the known limitation on `same_fc`.
        let with_uid = |key: &str, uid: &str| PendingSession {
            flight: Flight { fc_uid: Some(uid.into()), ..recorded(Some(key), "PX4 #3").flight },
            ..recorded(Some(key), "PX4 #3")
        };
        let secondary_b = FcInfo { fc_uid: Some("UIDB".into()), ..secondary.clone() };
        assert!(!same_fc(&with_uid("L1:S3", "UIDA"), "L2:S3", &secondary_b), "different real ids never match");
        assert!(same_fc(&with_uid("L1:S3", "UIDB"), "L2:S3", &secondary_b));
        // An id that arrived only after the session was suspended: the same vehicle key still matches,
        // even without a craft name.
        let late = FcInfo { fc_uid: Some("UIDA".into()), ..sim.clone() };
        assert!(same_fc(&recorded(Some("L1:S3"), ""), "L1:S3", &late));
        assert!(!same_fc(&recorded(Some("L1:S3"), ""), "L2:S3", &late));

        // The suspended member of a vehicle that comes back on the same link is adopted.
        let slots = SessionSlots::default();
        slots.park_suspended(recorded(Some("L1:S3"), ""));
        assert!(slots.take_suspended_for("L1:S4", &sim).is_none());
        assert!(slots.take_suspended_for("L1:S3", &sim).is_some());
    }

    /// m4: a single flight's session exists only while armed — an arm never replaces a running session
    /// (here one that left member mode while disarmed): the arm is an event in the same file, and
    /// nothing is announced.
    #[test]
    fn single_arm_with_a_running_session_only_records_the_event() {
        let rig = Rig::new("arm-running");
        let (mut rec, emitted) = rig.recorder("L1:S1", fc("A", None));
        rec.on_gps(&gps(2, 48.1, 11.5));
        rec.on_status(&status(false));
        rec.enter_member_mode("g1", &rig.kgrp("g1"));
        assert!(rec.start_recording_unarmed());
        let path = active_path(&rec);
        rec.leave_member_mode();
        rig.advance_s(2);
        rec.on_status(&status(true));
        assert_eq!(active_path(&rec), path);
        assert!(emitted.lock().unwrap().is_empty());
        assert_eq!(kinds(&file_events(&path)), [("arm", 2000)]);
    }

    /// m4: a session started before the first status (a coordinator's unarmed start) is not replaced by
    /// adopting a suspended session of the same aircraft; that one stays suspended and protected.
    #[test]
    fn first_status_never_replaces_a_running_session() {
        let rig = Rig::new("first-status-guard");
        let (mut a, _) = rig.recorder("L1:S1", fc("Wing", Some("UID1")));
        a.on_gps(&gps(2, 48.1, 11.5));
        a.on_status(&status(true));
        a.enter_member_mode("g1", &rig.kgrp("g1"));
        let suspended = active_path(&a);
        a.shutdown();
        drop(a);
        rig.advance_s(1);
        let (mut b, _) = rig.recorder("L2:S1", fc("Wing", Some("UID1")));
        b.enter_member_mode("g1", &rig.kgrp("g1"));
        b.on_gps(&gps(2, 48.1, 11.5));
        assert!(b.start_recording_unarmed());
        let running = active_path(&b);
        b.on_status(&status(false));
        assert_eq!(active_path(&b), running);
        assert!(rig.slots.protected_paths().contains(&suspended));
        assert_eq!(rig.slots.take_suspended_of_group("g1").len(), 1);
    }

    /// m1: a continue-on-reconnect resume of a file without an `arm` event records one (the first-poll
    /// path has no arm edge), and the file takes the new recorder's vehicle key.
    #[test]
    fn continue_on_reconnect_records_the_missing_arm() {
        let rig = Rig::new("continue-arm");
        let path = rig.dir.join("sessions").join("cont.ktmp");
        write_ktmp(&path, Some("single"), None, &[row(0, 48.0, 5.0, 10), row(1000, 48.001, 6.0, 20)], &[]);
        let (p, _) = summarize_temp_session(path.clone(), rig.dir.join("flights.db"), rig.clock.as_ref()).unwrap();
        rig.slots.put_resume(path.to_string_lossy().to_string(), p).unwrap();
        let (mut rec, emitted) = rig.recorder("L2:S1", fc("Craft", None));
        rec.on_status(&status(true));
        assert_eq!(active_path(&rec), path);
        assert_eq!(*emitted.lock().unwrap(), ["flight-recording-resumed"]);
        assert_eq!(kinds(&file_events(&path)), [("arm", 1000)]);
        let meta = db::read_session_meta(&Connection::open(&path).unwrap()).unwrap().unwrap();
        assert_eq!(meta.vehicle_key.as_deref(), Some("L2:S1"));
    }

    /// A session resumed on reconnect hands its flown track to the frontend: thinned to the trail
    /// spacing, a row without a mode coloured like the one before it, the first like the first known.
    #[test]
    fn continue_on_reconnect_restores_the_track() {
        let rig = Rig::new("continue-track");
        let path = rig.dir.join("sessions").join("track.ktmp");
        let at = |ts: i64, lat: f64, mode: Option<&str>| TelemetryRecord {
            alt_m: Some(500.0), mode_primary: mode.map(str::to_string), ..row(ts, lat, 5.0, 10)
        };
        let rows = [
            at(0, 48.0, None),
            at(100, 48.000_01, Some("rth")),
            at(1000, 48.001, Some("cruise")),
            TelemetryRecord { lat: None, ..at(1500, 48.0, Some("rth")) },
            at(2000, 48.002, None),
            at(3000, 48.003, Some("rth")),
        ];
        write_ktmp(&path, Some("single"), None, &rows, &[]);
        let (p, _) = summarize_temp_session(path.clone(), rig.dir.join("flights.db"), rig.clock.as_ref()).unwrap();
        rig.slots.put_resume(path.to_string_lossy().to_string(), p).unwrap();
        let (mut rec, emitted) = rig.recorder("L2:S1", fc("Craft", None));
        rec.on_status(&status(true));
        assert_eq!(*emitted.lock().unwrap(), ["flight-recording-resumed", "flight-track-restored"]);
        let track = rec.session_track();
        let seen: Vec<(f64, &str, i64)> = track.iter().map(|p| (p.lat, p.mode.as_str(), p.ts_ms)).collect();
        assert_eq!(seen, [
            (48.0, "cruise", 1_700_000_000_000),
            (48.001, "cruise", 1_700_000_001_000),
            (48.002, "cruise", 1_700_000_002_000),
            (48.003, "rth", 1_700_000_003_000),
        ]);
        assert_eq!(track[0].alt_msl, 500.0);
    }

    /// Builds a `.ktmp` with the current schema: `rows`, `events`, and the given role / group.
    fn write_ktmp(path: &Path, role: Option<&str>, group: Option<&str>, rows: &[TelemetryRecord], events: &[FlightEvent]) {
        db::remove_temp_session(path);
        let conn = db::open_temp_session(path).unwrap();
        let start = DateTime::<Utc>::from_timestamp(1_700_000_000, 0).unwrap();
        db::write_session_meta(&conn, &start, "Craft", "INAV", "8.0.0", "TEST", 1, None, "MSP", Some(48.0), Some(11.0))
            .unwrap();
        if let Some(role) = role {
            db::update_session_meta_membership(&conn, "L1:S1", role, group, group.map(|g| format!("group_{g}.kgrp")).as_deref())
                .unwrap();
        }
        db::insert_telemetry_batch(&conn, rows).unwrap();
        for e in events {
            db::insert_session_event(&conn, e).unwrap();
        }
    }

    fn row(ts: i64, lat: f64, alt: f64, mah: u32) -> TelemetryRecord {
        TelemetryRecord { lat: Some(lat), lon: Some(11.0), baro_alt_m: Some(alt), mah_drawn: Some(mah), wall_ms: Some(1_700_000_000_000 + ts), ..record(ts) }
    }

    /// (i) Recovery stats count the armed segments only: rows before the first arm and between a
    /// disarm and the next arm are out, distance restarts per segment, battery use is summed per
    /// segment (the swap reset `mah_drawn`), and the open last segment ends at the last sample.
    #[test]
    fn summarize_counts_two_armed_segments_only() {
        let rig = Rig::new("summarize-segments");
        let path = rig.dir.join("sessions").join("seg.ktmp");
        let rows = [
            row(0, 48.000, 999.0, 50),     // before the arm
            row(1000, 48.001, 10.0, 100),  // segment 1
            row(2000, 48.002, 15.0, 150),
            row(3000, 48.003, 12.0, 200),
            row(4000, 48.100, 800.0, 200), // disarmed (carried away for the battery swap)
            row(6000, 48.101, 20.0, 0),    // segment 2, fresh pack
            row(8000, 48.102, 30.0, 50),
            row(10000, 48.103, 25.0, 120),
        ];
        let events = [event(EVENT_ARM, 1000), event(EVENT_DISARM, 3000), event(EVENT_ARM, 6000)];
        write_ktmp(&path, Some("member"), Some("g1"), &rows, &events);

        let (p, count) = summarize_temp_session(path.clone(), rig.dir.join("flights.db"), rig.clock.as_ref()).unwrap();
        assert_eq!(count, 8);
        assert_eq!(p.armed_segments, [seg(1000, 3000), seg(6000, 10000)]);
        assert_eq!(p.flight.duration_sec, Some(6));
        assert_eq!(p.flight.max_alt_m, Some(30.0));
        assert_eq!(p.flight.battery_used_mah, Some(100 + 120));
        let d = |a: f64, b: f64| haversine_m(a, 11.0, b, 11.0);
        let expected = d(48.001, 48.002) + d(48.002, 48.003) + d(48.101, 48.102) + d(48.102, 48.103);
        assert!((p.flight.total_distance_m.unwrap() - expected).abs() < 1e-6);
        assert!((p.flight.max_distance_m.unwrap() - haversine_m(48.0, 11.0, 48.103, 11.0)).abs() < 1e-6);
        // The group rides along for the commit.
        assert_eq!(p.flight.group_id.as_deref(), Some("g1"));
        assert_eq!(p.membership.as_ref().map(|m| m.kgrp_path.clone()), Some(rig.dir.join("sessions").join("group_g1.kgrp")));
        assert_eq!(p.disarm_instant, rig.clock.instant());
        // The same file as a single flight — with or without events: the whole span counts, as before
        // group flights (the events only split a member's stats).
        for events in [&events[..], &[]] {
            write_ktmp(&path, Some("single"), None, &rows, events);
            let (p, _) = summarize_temp_session(path.clone(), rig.dir.join("flights.db"), rig.clock.as_ref()).unwrap();
            assert_eq!(p.armed_segments, [seg(0, 10000)]);
            assert_eq!(p.flight.duration_sec, Some(10));
            assert_eq!(p.flight.max_alt_m, Some(999.0));
            assert_eq!(p.flight.battery_used_mah, Some(120 - 50));
            assert_eq!(p.flight.group_id, None);
        }
        db::remove_temp_session(&path);
    }

    /// Turns a current-format `.ktmp` into one written before group flights: no `session_events`, no
    /// membership columns, and with `pre_v20` no `wall_ms` either (DROP COLUMN needs SQLite ≥ 3.35 —
    /// the bundled one is newer).
    fn make_legacy(path: &Path, pre_v20: bool) {
        let conn = Connection::open(path).unwrap();
        conn.execute_batch(
            "DROP TABLE session_events;
             ALTER TABLE session_meta DROP COLUMN vehicle_key;
             ALTER TABLE session_meta DROP COLUMN role;
             ALTER TABLE session_meta DROP COLUMN group_id;
             ALTER TABLE session_meta DROP COLUMN group_file;",
        )
        .unwrap();
        if pre_v20 {
            conn.execute_batch("ALTER TABLE telemetry_records DROP COLUMN wall_ms;").unwrap();
        }
    }

    /// (e) A `.ktmp` from before `session_events` opens, summarizes over its whole span (the pre-group
    /// rule) and commits — a pre-v20 one after the recovery open back-filled it, a v20 one without
    /// `session_events` (written before step 3) even straight from disk.
    #[test]
    fn legacy_ktmp_without_events_opens_summarizes_and_commits() {
        let rig = Rig::new("legacy");
        let sessions = rig.dir.join("sessions");
        let rows = [row(0, 48.0, 5.0, 10), row(1000, 48.001, 40.0, 30), row(4000, 48.002, 20.0, 90)];
        let main = db::open_database(&rig.dir.join("flights.db")).unwrap();

        let recovered = sessions.join("legacy_a.ktmp");
        write_ktmp(&recovered, None, None, &rows, &[]);
        make_legacy(&recovered, true);
        let (p, count) = summarize_temp_session(recovered.clone(), rig.dir.join("flights.db"), rig.clock.as_ref()).unwrap();
        assert_eq!(count, 3);
        assert_eq!(p.armed_segments, [seg(0, 4000)]);
        assert_eq!((p.flight.duration_sec, p.flight.max_alt_m, p.flight.battery_used_mah), (Some(4), Some(40.0), Some(80)));
        assert_eq!(p.flight.group_id, None);
        assert!(file_events(&recovered).is_empty()); // back-filled, empty
        let id = db::commit_session_to_main(&main, &recovered, &p.flight).unwrap();
        assert_eq!(db::read_flight_track(&main, id, None).unwrap().len(), 3);
        assert!(db::get_flight_events(&main, id).unwrap().is_empty());

        let untouched = sessions.join("legacy_b.ktmp");
        write_ktmp(&untouched, None, None, &rows, &[]);
        make_legacy(&untouched, false);
        let id = db::commit_session_to_main(&main, &untouched, &p.flight).unwrap();
        assert_eq!(db::read_flight_track(&main, id, None).unwrap().len(), 3);
        assert_eq!(db::get_flight(&main, id).unwrap().unwrap().group_id, None);
    }

    /// (f) The commit copies the session's events into `flight_events` under the new flight id and sets
    /// `flights.group_id` from `session_meta`; a group id whose row is missing fails the commit.
    #[test]
    fn commit_copies_events_and_sets_group_id_only_for_a_known_group() {
        let rig = Rig::new("commit-group");
        let path = rig.dir.join("sessions").join("member.ktmp");
        let rows = [row(0, 48.0, 5.0, 10), row(1000, 48.001, 6.0, 20)];
        let events = [event(EVENT_ARM, 0), event(EVENT_DISARM, 800), event(EVENT_LINK_LOST, 900)];
        write_ktmp(&path, Some("member"), Some("g1"), &rows, &events);
        let (p, _) = summarize_temp_session(path.clone(), rig.dir.join("flights.db"), rig.clock.as_ref()).unwrap();
        let main = db::open_database(&rig.dir.join("flights.db")).unwrap();

        let err = db::commit_session_to_main(&main, &path, &p.flight).unwrap_err();
        assert!(err.to_string().contains("group flight g1"), "{err}");
        let n: i64 = main.query_row("SELECT COUNT(*) FROM flights", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 0);

        db::insert_flight_group(&main, &test_group("g1")).unwrap();
        // session_meta wins over the Flight passed in.
        let mut flight = p.flight.clone();
        flight.group_id = None;
        let id = db::commit_session_to_main(&main, &path, &flight).unwrap();
        assert_eq!(db::get_flight(&main, id).unwrap().unwrap().group_id.as_deref(), Some("g1"));
        let copied = db::get_flight_events(&main, id).unwrap();
        assert_eq!(
            copied.iter().map(|e| (e.flight_id, e.kind.as_str(), e.timestamp_ms, e.wall_ms)).collect::<Vec<_>>(),
            [
                (id, "arm", 0, Some(1_700_000_000_000)),
                (id, "disarm", 800, Some(1_700_000_000_800)),
                (id, "link_lost", 900, Some(1_700_000_000_900)),
            ]
        );
        assert_eq!(copied[0].source.as_deref(), Some("live"));
        assert_eq!(db::list_flight_group_member_ids(&main, "g1").unwrap(), [id]);
    }

    // ── A failed commit keeps the recording ──────────────────────────────────────────────────────────

    /// A main-DB path that cannot be opened on any OS: its folder is a plain file.
    fn unreachable_db(rig: &Rig) -> PathBuf {
        let blocker = rig.dir.join("not-a-folder");
        std::fs::write(&blocker, b"x").unwrap();
        blocker.join("flights.db")
    }

    /// Point `key`'s pending session at another main DB (keeps it in its slot).
    fn redirect_pending(slots: &SessionSlots, key: &str, db_path: PathBuf) {
        let mut p = slots.take_pending_for(key).expect("a pending session");
        p.db_path = db_path;
        slots.park_pending(key, p);
    }

    /// A single flight with a 3D fix: arm, two seconds, disarm. Returns its temp file.
    fn fly_and_disarm(rig: &Rig, rec: &mut FlightRecorder) -> PathBuf {
        rec.on_gps(&gps(2, 48.1, 11.5));
        rec.on_status(&status(false));
        rec.on_status(&status(true));
        let path = active_path(rec);
        rig.advance_s(2);
        rec.on_gps(&gps(2, 48.1, 11.5));
        rec.on_status(&status(false));
        assert!(rec.active_flight.is_none());
        path
    }

    /// The weather service offers its answer on every tick: a session stores each answer once, at the
    /// session time it was first offered, and nothing outside a session.
    #[test]
    fn a_weather_answer_is_stored_once_per_session() {
        let rig = Rig::new("weather-once");
        let (mut rec, _) = rig.recorder("L1:S1", fc("Solo", None));
        rec.on_weather(1, 48.1, 11.5, "open-meteo", "{}");
        assert!(!rec.records_weather());

        rec.on_gps(&gps(2, 48.1, 11.5));
        rec.on_status(&status(false));
        rec.on_status(&status(true));
        assert!(rec.records_weather());
        let path = active_path(&rec);
        rig.advance_s(2);
        rec.on_weather(1, 48.1, 11.5, "open-meteo", "{\"a\":1}");
        rig.advance_s(3);
        rec.on_weather(1, 48.1, 11.5, "open-meteo", "{\"a\":1}");
        rig.advance_s(3);
        rec.on_weather(2, 48.2, 11.6, "open-meteo", "{\"a\":2}");

        let conn = Connection::open(&path).unwrap();
        let rows: Vec<(i64, f64, String)> = conn
            .prepare("SELECT timestamp_ms, lat, data_json FROM weather_records ORDER BY id")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        assert_eq!(rows, vec![(2000, 48.1, "{\"a\":1}".to_string()), (8000, 48.2, "{\"a\":2}".to_string())]);
    }

    /// A session read back from its file (crash recovery) knows what the link said, also when that came
    /// after the arm.
    #[test]
    fn the_altitude_reference_survives_in_the_session_file() {
        let rig = Rig::new("alt-ref-file");
        let (mut rec, _) = rig.recorder("L1:S1", fc("Solo", None));
        rec.set_alt_relative(true);
        rec.on_gps(&gps(2, 48.1, 11.5));
        rec.on_status(&status(false));
        rec.on_status(&status(true));
        let path = active_path(&rec);
        let read = || db::read_session_meta(&Connection::open(&path).unwrap()).unwrap().unwrap().alt_relative;
        assert_eq!(read(), Some(true));
        rec.set_alt_relative(false);
        assert_eq!(read(), Some(false));
    }

    /// What the link said about its altitude travels with the finished session into the flight row; a
    /// link that never said anything reports MSL.
    #[test]
    fn the_altitude_reference_travels_with_the_session() {
        for (name, told, expected) in [("alt-ref-crsf", Some(true), Some(true)), ("alt-ref-msp", None, Some(false))] {
            let rig = Rig::new(name);
            let (mut rec, _) = rig.recorder("L1:S1", fc("Solo", None));
            if let Some(relative) = told {
                rec.set_alt_relative(relative);
            }
            rec.on_gps(&gps(2, 48.1, 11.5));
            rec.on_status(&status(false));
            rec.on_status(&status(true));
            rig.advance_s(2);
            rec.on_gps(&gps(2, 48.101, 11.5));
            rec.on_status(&status(false));
            let p = rig.slots.take_pending_for("L1:S1").expect("a pending session");
            assert_eq!(p.alt_relative, expected, "{name}");
            let id = commit_pending_session(&p).unwrap();
            let main = db::open_database(&p.db_path).unwrap();
            assert_eq!(db::get_flight_alt_relative(&main, id).unwrap(), expected, "{name}: stored with the flight");
        }
    }

    /// Every raw receiver message becomes one `gps_records` row on the session timeline, written when
    /// the session is flushed; nothing is stored before a flight is recorded.
    #[test]
    fn gps_receiver_samples_are_stored_per_message() {
        let rig = Rig::new("gps-receivers");
        let (mut rec, _) = rig.recorder("L1:S1", fc("Solo", None));
        let rx = |id: u8, num_sat: u8, yaw_deg: Option<f64>| GpsReceiverData {
            id,
            fix_type: 3,
            fix_raw: 6,
            num_sat,
            hdop: Some(0.7),
            lat: 48.1,
            lon: 11.5,
            alt_msl: 520.0,
            vdop: None,
            h_acc_m: Some(0.02),
            v_acc_m: None,
            speed_ms: Some(12.5),
            course_deg: Some(90.0),
            yaw_deg,
        };
        rec.on_gps_receiver(&rx(0, 5, None));

        rec.on_gps(&gps(2, 48.1, 11.5));
        rec.on_status(&status(false));
        rec.on_status(&status(true));
        let path = active_path(&rec);
        rig.advance_s(1);
        rec.on_gps_receiver(&rx(0, 17, None));
        rec.on_gps_receiver(&rx(1, 19, Some(271.5)));
        rig.advance_s(1);
        rec.on_gps_receiver(&rx(0, 18, None));
        assert!(db::get_flight_gps_records(&Connection::open(&path).unwrap(), 0).unwrap().is_empty(), "buffered");
        rec.on_status(&status(false));

        let rows = db::get_flight_gps_records(&Connection::open(&path).unwrap(), 0).unwrap();
        let seen: Vec<(i64, i64, Option<i64>, Option<f64>)> =
            rows.iter().map(|r| (r.timestamp_ms, r.instance, r.num_sat, r.yaw_deg)).collect();
        assert_eq!(seen, vec![(1000, 0, Some(17), None), (1000, 1, Some(19), Some(271.5)), (2000, 0, Some(18), None)]);
        assert_eq!((rows[0].fix_raw, rows[0].h_acc_m, rows[0].vdop, rows[0].speed_ms), (Some(6), Some(0.02), None, Some(12.5)));
    }

    /// A commit while "Compact Database" runs on the main DB fails at once — no busy-timeout wait on the
    /// VACUUM's lock — and keeps the recording; once the compact is over the same session commits.
    #[test]
    fn commit_during_a_compact_fails_at_once_and_keeps_the_recording() {
        let rig = Rig::new("commit-during-compact");
        let main_db = rig.dir.join("main").join("flights.db");
        let main = db::open_database(&main_db).unwrap();
        let temp_path = rig.dir.join("sessions").join("active_test.ktmp");
        write_ktmp(&temp_path, None, None, &[row(0, 48.0, 5.0, 10), row(100, 48.001, 6.0, 20)], &[]);
        let (session, _) = summarize_temp_session(temp_path.clone(), main_db.clone(), rig.clock.as_ref()).unwrap();

        let compact = db::begin_compact(&main).unwrap();
        let started = Instant::now();
        let err = rig.slots.commit_protected(&session).unwrap_err();
        assert!(started.elapsed() < Duration::from_secs(1), "it must not wait for the lock");
        assert_eq!(err, COMPACT_COMMIT_ERROR);
        assert!(temp_path.exists() && rig.slots.is_kept(&temp_path), "the recording is kept");

        drop(compact);
        rig.slots.commit_protected(&session).expect("the retry after the compact commits");
        assert!(!temp_path.exists());
    }

    /// The telemetry-thread commits — the re-arm after the grace with the End-Flight dialog unanswered
    /// (attended, MSP scheduler / MAVLink handler) and a secondary's auto-commit (unattended) — return at
    /// once during a compact: the new flight starts without a stall, the previous one is kept on disk.
    #[test]
    fn rearm_commit_during_a_compact_does_not_stall_the_telemetry_thread() {
        for unattended in [false, true] {
            let rig = Rig::new(if unattended { "rearm-compact-auto" } else { "rearm-compact-attended" });
            let main = db::open_database(&rig.dir.join("flights.db")).unwrap();
            let (mut rec, _) = rig.recorder("L1:S2", fc("Wing", None));
            rec.set_auto_commit(unattended);
            let first = fly_and_disarm(&rig, &mut rec);

            let compact = db::begin_compact(&main).unwrap();
            rig.advance_s(REARM_GRACE.as_secs() + 1);
            rec.on_gps(&gps(2, 48.1, 11.5));
            let started = Instant::now();
            rec.on_status(&status(true));
            assert!(started.elapsed() < Duration::from_secs(1), "unattended={unattended}: the commit stalled");
            assert!(first.exists() && rig.slots.is_kept(&first), "unattended={unattended}: the first flight is kept");
            assert_ne!(active_path(&rec), first, "unattended={unattended}: the new flight records");
            drop(compact);
        }
    }

    /// A commit that fails (the main DB cannot be opened) leaves the recording alone and keeps its path
    /// protected; the same session commits once the database is reachable, which releases the path.
    #[test]
    fn failed_commit_keeps_the_session_and_its_temp_file() {
        let rig = Rig::new("failed-commit");
        let temp_path = rig.dir.join("sessions").join("active_test.ktmp");
        write_ktmp(&temp_path, None, None, &[row(0, 48.0, 5.0, 10), row(100, 48.001, 6.0, 20)], &[]);
        let (mut session, _) = summarize_temp_session(temp_path.clone(), unreachable_db(&rig), rig.clock.as_ref()).unwrap();

        assert!(rig.slots.commit_protected(&session).is_err());
        assert!(temp_path.exists(), "a failed commit must not touch the recording");
        assert!(rig.slots.is_kept(&temp_path));
        assert!(rig.slots.protected_paths().contains(&temp_path), "kept after it left the live set");

        let main_db = rig.dir.join("main").join("flights.db");
        session.db_path = main_db.clone();
        let flight_id = rig.slots.commit_protected(&session).expect("the retry commits");
        assert!(!temp_path.exists(), "a successful commit removes the temp file");
        assert!(!rig.slots.is_kept(&temp_path), "a successful commit releases the kept path");
        let conn = db::open_database(&main_db).unwrap();
        let rows: i64 = conn
            .query_row("SELECT COUNT(*) FROM telemetry_records WHERE flight_id = ?1", [flight_id], |r| r.get(0))
            .unwrap();
        assert_eq!(rows, 2);
    }

    /// A failed Save puts the session back into ITS vehicle's empty slot; a refilled slot is left as it
    /// is. Either way the temp path is kept.
    #[test]
    fn restore_failed_pending_puts_it_back_or_keeps_the_path() {
        let slots = SessionSlots::default();
        slots.restore_failed_pending("L1:S1", pending("a.ktmp", "A", None, 0));
        slots.restore_failed_pending("L1:S2", pending("c.ktmp", "C", None, 0));
        slots.restore_failed_pending("L1:S1", pending("b.ktmp", "A", None, 10));
        assert_eq!(
            slots.take_pending_for("L1:S1").map(|s| s.temp_path),
            Some(PathBuf::from("a.ktmp")),
            "a session already in the slot is not displaced",
        );
        assert_eq!(slots.take_pending_for("L1:S2").map(|s| s.temp_path), Some(PathBuf::from("c.ktmp")));
        let mut keep: Vec<String> = slots.protected_paths().iter().map(|p| p.to_string_lossy().to_string()).collect();
        keep.sort();
        assert_eq!(keep, ["a.ktmp", "b.ktmp", "c.ktmp"], "all three stay protected out of their slots");
    }

    /// The kept set itself — what the grace-lapsed re-arm in `arm_single` decides by (a kept session is
    /// not committed at takeoff; one that never failed is auto-committed as before).
    #[test]
    fn kept_set_tells_a_failed_session_from_a_fresh_one() {
        let slots = SessionSlots::default();
        let (failed, fresh) = (PathBuf::from("sessions/a.ktmp"), PathBuf::from("sessions/b.ktmp"));
        slots.keep_path(&failed);
        slots.keep_path(&failed);
        assert!(slots.is_kept(&failed), "failed before → keep without trying");
        assert!(!slots.is_kept(&fresh), "never failed → auto-commit");
        assert_eq!(slots.protected_paths(), std::slice::from_ref(&failed), "kept once");
        slots.release_kept_path(&failed);
        assert!(!slots.is_kept(&failed), "recording again → auto-commit is back");
    }

    /// A session whose Save failed is not committed again by a grace-lapsed re-arm — even when the
    /// database is reachable by then: the file stays on disk and protected, the new flight starts.
    #[test]
    fn rearm_after_grace_does_not_recommit_a_kept_session() {
        let rig = Rig::new("rearm-kept");
        let (mut rec, emitted) = rig.recorder("L1:S1", fc("Solo", None));
        let path = fly_and_disarm(&rig, &mut rec);
        // The End-Flight Save fails …
        redirect_pending(&rig.slots, "L1:S1", unreachable_db(&rig));
        let (key, p) = rig.slots.take_pending_keyed(Some("L1:S1")).unwrap().unwrap();
        assert!(rig.slots.commit_protected(&p).is_err());
        rig.slots.restore_failed_pending(&key, p);
        // … the database is free again, but the re-arm comes first.
        redirect_pending(&rig.slots, "L1:S1", rig.dir.join("flights.db"));

        rig.advance_s(6);
        rec.on_gps(&gps(2, 48.1, 11.5));
        rec.on_status(&status(true));
        assert!(!emitted.lock().unwrap().iter().any(|e| e == "flight-recording-committed"), "no commit at takeoff");
        assert!(path.exists());
        assert!(rig.slots.protected_paths().contains(&path));
        assert!(rig.slots.take_pending(None).unwrap().is_none(), "the slot is free for the new flight");
        assert_ne!(active_path(&rec), path);
    }

    /// A grace-lapsed re-arm whose auto-commit fails keeps the previous flight's file protected.
    #[test]
    fn rearm_after_grace_keeps_a_session_whose_auto_commit_fails() {
        let rig = Rig::new("rearm-fail");
        let (mut rec, emitted) = rig.recorder("L1:S1", fc("Solo", None));
        let path = fly_and_disarm(&rig, &mut rec);
        redirect_pending(&rig.slots, "L1:S1", unreachable_db(&rig));

        rig.advance_s(6);
        rec.on_gps(&gps(2, 48.1, 11.5));
        rec.on_status(&status(true));
        assert!(!emitted.lock().unwrap().iter().any(|e| e == "flight-recording-committed"));
        assert!(path.exists());
        assert!(rig.slots.is_kept(&path));
        assert!(rig.slots.protected_paths().contains(&path));
        assert_ne!(active_path(&rec), path);
    }

    /// A secondary vehicle's auto-commit that fails keeps the file protected and does not park it again
    /// (no retry on every status of the telemetry thread).
    #[test]
    fn secondary_auto_commit_failure_keeps_the_file() {
        let rig = Rig::new("secondary-fail");
        let (mut rec, emitted) = rig.recorder("L1:S2", fc("Wing", None));
        rec.set_auto_commit(true);
        let path = fly_and_disarm(&rig, &mut rec);
        redirect_pending(&rig.slots, "L1:S2", unreachable_db(&rig));

        rig.advance_s(6);
        rec.on_status(&status(false));
        assert!(!emitted.lock().unwrap().iter().any(|e| e == "flight-recording-autocommitted"));
        assert!(rig.slots.take_pending_for("L1:S2").is_none(), "not parked again");
        assert!(path.exists());
        assert!(rig.slots.is_kept(&path));
        assert!(rig.slots.protected_paths().contains(&path));
    }

    /// A re-arm within grace continues a kept session (its Save failed): it is live again and gets the
    /// normal auto-commit back.
    #[test]
    fn rearm_within_grace_releases_a_kept_session() {
        let rig = Rig::new("rearm-release");
        let (mut rec, _emitted) = rig.recorder("L1:S1", fc("Solo", None));
        let path = fly_and_disarm(&rig, &mut rec);
        redirect_pending(&rig.slots, "L1:S1", unreachable_db(&rig));
        let (key, p) = rig.slots.take_pending_keyed(None).unwrap().unwrap();
        assert!(rig.slots.commit_protected(&p).is_err());
        rig.slots.restore_failed_pending(&key, p);

        rig.advance_s(3);
        rec.on_status(&status(true));
        assert_eq!(active_path(&rec), path);
        assert!(!rig.slots.is_kept(&path));
        assert!(rig.slots.protected_paths().contains(&path), "live again");
    }
}
