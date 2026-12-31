// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// FC parameter service: one model for INAV (MSP), ArduPilot and PX4 (MAVLink), one helper per system.
// Dev-Docs active/FC_CONFIG.md holds the wire facts.

pub mod ardupilot;
pub mod inav;
#[cfg(test)]
mod live;
pub mod mav;
pub mod meta;
pub mod px4;

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::scheduler::MspRequester;
use crate::state::{ActiveProtocol, AppState, MavTarget};
use crate::vehicle_registry::{VehicleId, ERR_NOT_CONNECTED};

pub const PROGRESS_EVENT: &str = "fc-params-progress";

pub const ERR_TIMEOUT: &str = "timeout";
pub const ERR_REJECTED: &str = "rejected";
pub const ERR_REFUSED_ARMED: &str = "refused_armed";
pub const ERR_NOT_CONNECTED_CODE: &str = "not_connected";
pub const ERR_CANCELLED: &str = "cancelled";
pub const ERR_UNSUPPORTED: &str = "unsupported";
/// The value does not fit the parameter's type (text for a number, a fraction for an integer, out of the type's range).
pub const ERR_INVALID_VALUE: &str = "invalid_value";

/// `rejected:<value the FC holds>`.
pub fn rejected(fc_value: &ParamValue) -> String {
    format!("{ERR_REJECTED}:{fc_value}")
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum ParamKind {
    U8,
    I8,
    U16,
    I16,
    U32,
    I32,
    Float,
    Text,
}

impl ParamKind {
    /// Value range of an integer kind.
    pub fn int_range(self) -> Option<(i64, i64)> {
        match self {
            ParamKind::U8 => Some((0, u8::MAX as i64)),
            ParamKind::I8 => Some((i8::MIN as i64, i8::MAX as i64)),
            ParamKind::U16 => Some((0, u16::MAX as i64)),
            ParamKind::I16 => Some((i16::MIN as i64, i16::MAX as i64)),
            ParamKind::U32 => Some((0, u32::MAX as i64)),
            ParamKind::I32 => Some((i32::MIN as i64, i32::MAX as i64)),
            ParamKind::Float | ParamKind::Text => None,
        }
    }
}

/// Integers stay integers end to end (never through f32).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(tag = "type", content = "value", rename_all = "camelCase")]
pub enum ParamValue {
    Int(i64),
    Float(f32),
    Text(String),
}

impl std::fmt::Display for ParamValue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ParamValue::Int(v) => write!(f, "{v}"),
            ParamValue::Float(v) => write!(f, "{v}"),
            ParamValue::Text(s) => write!(f, "{s}"),
        }
    }
}

impl ParamValue {
    /// The integer a value means for an integer `kind`: an integral float is accepted, nothing outside the type.
    pub fn as_int_for(&self, kind: ParamKind) -> Result<i64, String> {
        let (lo, hi) = kind.int_range().ok_or_else(|| ERR_INVALID_VALUE.to_string())?;
        let v = match self {
            ParamValue::Int(v) => *v,
            ParamValue::Float(f) if f.is_finite() && f.fract() == 0.0 => *f as i64,
            _ => return Err(ERR_INVALID_VALUE.into()),
        };
        if v < lo || v > hi {
            return Err(ERR_INVALID_VALUE.into());
        }
        Ok(v)
    }

    pub fn as_float(&self) -> Result<f32, String> {
        match self {
            ParamValue::Float(f) if f.is_finite() => Ok(*f),
            ParamValue::Int(v) => Ok(*v as f32),
            _ => Err(ERR_INVALID_VALUE.into()),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ParamEntry {
    pub name: String,
    pub kind: ParamKind,
    pub value: ParamValue,
    /// Text: `max` is the maximum length.
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub default: Option<ParamValue>,
    /// INAV lookup table: option i has the value `min + i`.
    pub options: Option<Vec<String>>,
    pub block: String,
    /// The FC's own index (INAV: SETTING_INFO's absolute index; MAVLink: param_index); None when unknown.
    pub index: Option<u32>,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ParamBlock {
    pub id: String,
    pub label: String,
    pub count: u32,
}

/// The one block of a MAVLink vehicle (its read is one list or one file).
pub const BLOCK_ALL: &str = "all";

// ── Runs: a new read of the same kind, or `cancel_all`, ends the running one at its next check ──

static FULL_GEN: AtomicU64 = AtomicU64::new(0);
static NAMES_GEN: AtomicU64 = AtomicU64::new(0);
static META_GEN: AtomicU64 = AtomicU64::new(0);

pub struct Run {
    gen: &'static AtomicU64,
    mine: u64,
}

impl Run {
    /// A block / full read; supersedes the running one.
    pub fn full() -> Self {
        Self { gen: &FULL_GEN, mine: FULL_GEN.fetch_add(1, Ordering::SeqCst) + 1 }
    }

    /// A read by names or by index range; supersedes the running one of these, never a full read.
    pub fn names() -> Self {
        Self { gen: &NAMES_GEN, mine: NAMES_GEN.fetch_add(1, Ordering::SeqCst) + 1 }
    }

    /// A metadata download from the FC (PX4); supersedes the running one, never a parameter read.
    pub fn meta() -> Self {
        Self { gen: &META_GEN, mine: META_GEN.fetch_add(1, Ordering::SeqCst) + 1 }
    }

    pub fn cancelled(&self) -> bool {
        self.gen.load(Ordering::SeqCst) != self.mine
    }

    /// Ends with `cancel_all` or the next full read, without superseding the running one.
    pub fn alongside_full() -> Self {
        Self { gen: &FULL_GEN, mine: FULL_GEN.load(Ordering::SeqCst) }
    }

    /// A run nothing can cancel (writes reuse the read helpers).
    pub fn uncancellable() -> Self {
        static NEVER: AtomicU64 = AtomicU64::new(0);
        Self { gen: &NEVER, mine: 0 }
    }
}

pub fn cancel_all() {
    FULL_GEN.fetch_add(1, Ordering::SeqCst);
    NAMES_GEN.fetch_add(1, Ordering::SeqCst);
    META_GEN.fetch_add(1, Ordering::SeqCst);
}

/// `fc-params-progress` callback, emitted at most every 100 ms plus the final count.
pub struct Progress<'a> {
    emit: Box<dyn FnMut(u32, u32) + Send + 'a>,
    last: Option<Instant>,
}

impl<'a> Progress<'a> {
    pub fn new(emit: impl FnMut(u32, u32) + Send + 'a) -> Self {
        Self { emit: Box::new(emit), last: None }
    }

    #[cfg(test)]
    pub fn none() -> Self {
        Self::new(|_, _| {})
    }

    pub fn update(&mut self, done: u32, total: u32) {
        let due = self.last.is_none_or(|t| t.elapsed() >= Duration::from_millis(100));
        if due || done >= total {
            self.last = Some(Instant::now());
            (self.emit)(done, total);
        }
    }
}

// ── Target resolution ──

pub enum MavSystem {
    ArduPilot,
    Px4,
}

pub enum Target {
    Inav { msp: MspRequester, vehicle: VehicleId },
    Mav { t: MavTarget, system: MavSystem, ftp: bool },
}

impl Target {
    pub fn vehicle(&self) -> VehicleId {
        match self {
            Target::Inav { vehicle, .. } => vehicle.clone(),
            Target::Mav { t, .. } => t.vehicle_id(),
        }
    }
}

/// MAV_PROTOCOL_CAPABILITY_FTP.
const CAPABILITY_FTP: u64 = 32;

/// MSP (direct or over the MAVLink tunnel) for a link's primary → INAV; else the MAVLink system by its heartbeat variant.
pub fn resolve(state: &AppState, vehicle_id: Option<&str>) -> Result<Target, String> {
    let reg = state.links.lock().map_err(|e| e.to_string())?;
    let (entry, sysid) = reg.resolve(vehicle_id).map_err(|e| {
        if e == ERR_NOT_CONNECTED || e.ends_with("is not connected") { ERR_NOT_CONNECTED_CODE.to_string() } else { e }
    })?;
    let vehicle = VehicleId::new(entry.id, sysid);
    let primary = vehicle == entry.primary;
    if primary {
        if let Some(msp) = entry.protocol.msp_requester() {
            return Ok(Target::Inav { msp, vehicle });
        }
    }
    match &entry.protocol {
        ActiveProtocol::Mavlink(h) => {
            let system = if h.fc_variant.eq_ignore_ascii_case("px4") {
                MavSystem::Px4
            } else if h.fc_variant.starts_with("Ardu") {
                MavSystem::ArduPilot
            } else {
                return Err(ERR_UNSUPPORTED.into());
            };
            Ok(Target::Mav {
                t: MavTarget {
                    cmd_tx: h.cmd_tx_clone(),
                    sysid,
                    fc_variant: h.fc_variant.clone(),
                    mission_gate: h.mission_gate(),
                    link: entry.id,
                },
                system,
                // A secondary's capabilities are not known: it gets the list read.
                ftp: primary && h.capabilities & CAPABILITY_FTP != 0,
            })
        }
        _ => Err(ERR_UNSUPPORTED.into()),
    }
}

// ── Dispatch ──

pub fn blocks(target: &Target, run: &Run) -> Result<Vec<ParamBlock>, String> {
    match target {
        Target::Inav { msp, .. } => inav::blocks(msp),
        Target::Mav { t, .. } => mav::blocks(t, run),
    }
}

pub fn read(target: &Target, block: Option<&str>, run: &Run, progress: &mut Progress) -> Result<Vec<ParamEntry>, String> {
    match target {
        Target::Inav { msp, .. } => inav::read(msp, block, run, progress),
        Target::Mav { t, system, ftp } => {
            if block.is_some_and(|b| b != BLOCK_ALL) {
                return Err(ERR_UNSUPPORTED.into());
            }
            match system {
                MavSystem::ArduPilot => ardupilot::read_all(t, *ftp, run, progress),
                MavSystem::Px4 => px4::read_all(t, run, progress),
            }
        }
    }
}

/// INAV only: `count` settings from index `first`.
pub fn read_range(target: &Target, first: u32, count: u32, run: &Run) -> Result<Vec<ParamEntry>, String> {
    match target {
        Target::Inav { msp, .. } => inav::read_range(msp, first, count, run),
        Target::Mav { .. } => Err(ERR_UNSUPPORTED.into()),
    }
}

pub fn read_names(target: &Target, names: &[String], run: &Run) -> Result<Vec<ParamEntry>, String> {
    match target {
        Target::Inav { msp, .. } => inav::read_names(msp, names, run),
        Target::Mav { t, system, .. } => mav::read_names(t, matches!(system, MavSystem::Px4), names, run),
    }
}

pub fn write(target: &Target, name: &str, value: &ParamValue) -> Result<ParamValue, String> {
    match target {
        Target::Inav { msp, .. } => inav::write(msp, name, value),
        Target::Mav { t, system, .. } => mav::write(t, matches!(system, MavSystem::Px4), name, value),
    }
}

pub fn save(target: &Target) -> Result<(), String> {
    match target {
        Target::Inav { msp, .. } => inav::save(msp),
        // ArduPilot and PX4 store every PARAM_SET by themselves.
        Target::Mav { .. } => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn value_serialises_tagged() {
        assert_eq!(serde_json::to_string(&ParamValue::Int(5)).unwrap(), r#"{"type":"int","value":5}"#);
        assert_eq!(serde_json::to_string(&ParamValue::Float(0.1)).unwrap(), r#"{"type":"float","value":0.1}"#);
        let v: ParamValue = serde_json::from_str(r#"{"type":"text","value":"abc"}"#).unwrap();
        assert_eq!(v, ParamValue::Text("abc".into()));
        assert_eq!(serde_json::to_string(&ParamKind::U32).unwrap(), r#""u32""#);
    }

    #[test]
    fn int_values_are_checked_against_the_kind() {
        assert_eq!(ParamValue::Int(255).as_int_for(ParamKind::U8), Ok(255));
        assert!(ParamValue::Int(256).as_int_for(ParamKind::U8).is_err());
        assert!(ParamValue::Int(-129).as_int_for(ParamKind::I8).is_err());
        assert_eq!(ParamValue::Float(3.0).as_int_for(ParamKind::I16), Ok(3));
        assert!(ParamValue::Float(3.5).as_int_for(ParamKind::I16).is_err());
        assert!(ParamValue::Text("1".into()).as_int_for(ParamKind::U32).is_err());
        assert_eq!(ParamValue::Int(4_294_967_295).as_int_for(ParamKind::U32), Ok(4_294_967_295));
    }

    #[test]
    fn a_new_run_supersedes_the_old_one_of_its_kind_only() {
        let a = Run::full();
        let n = Run::names();
        assert!(!a.cancelled());
        let b = Run::full();
        assert!(a.cancelled());
        assert!(!b.cancelled());
        assert!(!n.cancelled(), "a full read leaves the name read alone");
        cancel_all();
        assert!(b.cancelled() && n.cancelled());
    }
}
