// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// MAVLink parameter protocol for ArduPilot and PX4: list read with gap fill, reads by name, confirmed writes.
// Holds `params_rt::PARAM_SLOT` for each exchange (the handler has one PARAM_VALUE receiver) and sends nothing
// while a mission transfer holds the link's gate.

use std::collections::{BTreeMap, HashMap};
use std::sync::{mpsc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use ::mavlink::ardupilotmega::{
    MavMessage, MavParamType, PARAM_REQUEST_LIST_DATA, PARAM_REQUEST_READ_DATA, PARAM_SET_DATA, PARAM_VALUE_DATA,
};

use super::{
    ParamBlock, ParamEntry, ParamKind, ParamValue, Progress, Run, BLOCK_ALL, ERR_CANCELLED, ERR_INVALID_VALUE, ERR_NOT_CONNECTED_CODE,
    ERR_TIMEOUT,
};
use crate::mavlink_proto::handler::MavlinkCommand;
use crate::mavlink_proto::params_rt::PARAM_SLOT;
use crate::state::MavTarget;

const AUTOPILOT_COMPONENT: u8 = 1;
/// No first PARAM_VALUE this long after PARAM_REQUEST_LIST: asked once more, then given up.
const FIRST_REPLY_TIMEOUT: Duration = Duration::from_secs(5);
/// The list stream counts as finished after this long without a PARAM_VALUE.
const STREAM_IDLE: Duration = Duration::from_secs(2);
/// Single reads in flight at once, and how long a batch waits after its last answer.
const BATCH: usize = 10;
const BATCH_IDLE: Duration = Duration::from_secs(2);
const GAP_ROUNDS: usize = 5;
const NAME_ROUNDS: usize = 2;
const WRITE_TIMEOUT: Duration = Duration::from_secs(3);
const POLL: Duration = Duration::from_millis(100);

/// Declared type per vehicle key and name, from every read: a write needs it (PX4 refuses a wrong one silently).
static TYPES: Mutex<Option<HashMap<String, HashMap<String, MavParamType>>>> = Mutex::new(None);

fn remember_type(vehicle: &str, name: &str, ty: MavParamType) {
    if let Ok(mut m) = TYPES.lock() {
        m.get_or_insert_with(HashMap::new).entry(vehicle.to_string()).or_default().insert(name.to_string(), ty);
    }
}

fn known_type(vehicle: &str, name: &str) -> Option<MavParamType> {
    TYPES.lock().ok()?.as_ref()?.get(vehicle)?.get(name).copied()
}

fn forget_type(vehicle: &str, name: &str) {
    if let Ok(mut m) = TYPES.lock() {
        if let Some(v) = m.as_mut().and_then(|m| m.get_mut(vehicle)) {
            v.remove(name);
        }
    }
}

pub(super) fn remember_types(vehicle: &str, entries: &[ParamEntry]) {
    for e in entries {
        if let Some(ty) = mav_type_of(e.kind) {
            remember_type(vehicle, &e.name, ty);
        }
    }
}

pub fn kind_of(ty: MavParamType) -> ParamKind {
    match ty {
        MavParamType::MAV_PARAM_TYPE_UINT8 => ParamKind::U8,
        MavParamType::MAV_PARAM_TYPE_INT8 => ParamKind::I8,
        MavParamType::MAV_PARAM_TYPE_UINT16 => ParamKind::U16,
        MavParamType::MAV_PARAM_TYPE_INT16 => ParamKind::I16,
        MavParamType::MAV_PARAM_TYPE_UINT32 => ParamKind::U32,
        MavParamType::MAV_PARAM_TYPE_REAL32 | MavParamType::MAV_PARAM_TYPE_REAL64 => ParamKind::Float,
        // INT32, and the 64-bit types neither autopilot uses over this protocol.
        _ => ParamKind::I32,
    }
}

fn mav_type_of(kind: ParamKind) -> Option<MavParamType> {
    Some(match kind {
        ParamKind::U8 => MavParamType::MAV_PARAM_TYPE_UINT8,
        ParamKind::I8 => MavParamType::MAV_PARAM_TYPE_INT8,
        ParamKind::U16 => MavParamType::MAV_PARAM_TYPE_UINT16,
        ParamKind::I16 => MavParamType::MAV_PARAM_TYPE_INT16,
        ParamKind::U32 => MavParamType::MAV_PARAM_TYPE_UINT32,
        ParamKind::I32 => MavParamType::MAV_PARAM_TYPE_INT32,
        ParamKind::Float => MavParamType::MAV_PARAM_TYPE_REAL32,
        ParamKind::Text => return None,
    })
}

/// ArduPilot carries an integer as its number in the float field, PX4 byte-casts it into the field's bits.
pub fn decode(raw: f32, ty: MavParamType, px4: bool) -> ParamValue {
    let kind = kind_of(ty);
    if kind == ParamKind::Float {
        return ParamValue::Float(raw);
    }
    if !px4 {
        return ParamValue::Int(if raw.is_finite() { raw.round() as i64 } else { 0 });
    }
    let bits = raw.to_bits();
    ParamValue::Int(match kind {
        ParamKind::U8 => bits as u8 as i64,
        ParamKind::I8 => bits as u8 as i8 as i64,
        ParamKind::U16 => bits as u16 as i64,
        ParamKind::I16 => bits as u16 as i16 as i64,
        ParamKind::U32 => bits as i64,
        _ => bits as i32 as i64,
    })
}

pub fn encode(value: &ParamValue, ty: MavParamType, px4: bool) -> Result<f32, String> {
    let kind = kind_of(ty);
    if kind == ParamKind::Float {
        return value.as_float();
    }
    let v = value.as_int_for(kind)?;
    if !px4 {
        // The number travels in the float field: above 2^24 not every integer exists there.
        let f = v as f32;
        return if f as i64 == v { Ok(f) } else { Err(ERR_INVALID_VALUE.into()) };
    }
    let bits: u32 = match kind {
        ParamKind::U8 | ParamKind::I8 => v as u8 as u32,
        ParamKind::U16 | ParamKind::I16 => v as u16 as u32,
        _ => v as u32,
    };
    Ok(f32::from_bits(bits))
}

fn same_value(a: &ParamValue, b: &ParamValue) -> bool {
    match (a, b) {
        (ParamValue::Float(x), ParamValue::Float(y)) => x == y || (x - y).abs() <= 4.0 * f32::EPSILON * x.abs().max(1.0),
        _ => a == b,
    }
}

fn pv_name(pv: &PARAM_VALUE_DATA) -> String {
    let id: &[u8] = &pv.param_id[..];
    let end = id.iter().position(|&c| c == 0).unwrap_or(id.len());
    id[..end].iter().map(|&c| c as char).collect()
}

fn pack_id(name: &str) -> [u8; 16] {
    let mut id = [0u8; 16];
    let n = name.len().min(16);
    id[..n].copy_from_slice(&name.as_bytes()[..n]);
    id
}

fn entry_of(pv: &PARAM_VALUE_DATA, px4: bool) -> ParamEntry {
    ParamEntry {
        name: pv_name(pv),
        kind: kind_of(pv.param_type),
        value: decode(pv.param_value, pv.param_type, px4),
        min: None,
        max: None,
        default: None,
        options: None,
        block: BLOCK_ALL.into(),
        // A PARAM_VALUE answering a read by name may carry 65535.
        index: (pv.param_index < pv.param_count).then_some(pv.param_index as u32),
    }
}

fn send(cmd_tx: &mpsc::Sender<MavlinkCommand>, msg: MavMessage) -> Result<(), String> {
    let (reply_tx, reply_rx) = mpsc::channel();
    cmd_tx
        .send(MavlinkCommand::SendMessage { msg, reply: reply_tx })
        .map_err(|_| ERR_NOT_CONNECTED_CODE.to_string())?;
    match reply_rx.recv_timeout(Duration::from_secs(5)) {
        Ok(Ok(())) => Ok(()),
        _ => Err(ERR_NOT_CONNECTED_CODE.into()),
    }
}

/// Blocks while a mission / fence / rally transfer runs on the link.
pub(super) fn hold_for_mission(t: &MavTarget, run: &Run) -> Result<(), String> {
    let mut logged = false;
    while t.mission_gate.is_busy() {
        if run.cancelled() {
            return Err(ERR_CANCELLED.into());
        }
        if !logged {
            logged = true;
            log::info!("FC params: paused while a mission transfer runs (sysid={})", t.sysid);
        }
        std::thread::sleep(POLL);
    }
    Ok(())
}

/// The handler's PARAM_VALUE receiver for one exchange; unregistered before the slot is released.
struct Session<'a> {
    cmd_tx: &'a mpsc::Sender<MavlinkCommand>,
    rx: mpsc::Receiver<MavMessage>,
    _slot: MutexGuard<'static, ()>,
}

impl<'a> Session<'a> {
    fn open(t: &'a MavTarget, run: &Run) -> Result<Self, String> {
        let slot = loop {
            match PARAM_SLOT.try_lock() {
                Ok(g) => break g,
                Err(std::sync::TryLockError::Poisoned(p)) => break p.into_inner(),
                Err(std::sync::TryLockError::WouldBlock) => {
                    if run.cancelled() {
                        return Err(ERR_CANCELLED.into());
                    }
                    std::thread::sleep(Duration::from_millis(20));
                }
            }
        };
        let (tx, rx) = mpsc::channel();
        t.cmd_tx
            .send(MavlinkCommand::RegisterParamReceiver { sysid: t.sysid, tx })
            .map_err(|_| ERR_NOT_CONNECTED_CODE.to_string())?;
        std::thread::sleep(Duration::from_millis(10)); // let the handler pick up the registration
        Ok(Self { cmd_tx: &t.cmd_tx, rx, _slot: slot })
    }

    /// The next PARAM_VALUE within `POLL`; `Err` only when the handler is gone.
    fn next(&self) -> Result<Option<PARAM_VALUE_DATA>, String> {
        match self.rx.recv_timeout(POLL) {
            Ok(MavMessage::PARAM_VALUE(pv)) => Ok(Some(pv)),
            Ok(_) | Err(mpsc::RecvTimeoutError::Timeout) => Ok(None),
            Err(mpsc::RecvTimeoutError::Disconnected) => Err(ERR_NOT_CONNECTED_CODE.into()),
        }
    }
}

impl Drop for Session<'_> {
    fn drop(&mut self) {
        let _ = self.cmd_tx.send(MavlinkCommand::UnregisterParamReceiver);
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Req {
    Index(u16),
    Name(String),
}

impl Req {
    fn answered_by(&self, pv: &PARAM_VALUE_DATA) -> bool {
        match self {
            Req::Index(i) => pv.param_index == *i && pv.param_index < pv.param_count,
            Req::Name(n) => n.get(..16).unwrap_or(n) == pv_name(pv),
        }
    }
}

fn read_msg(t: &MavTarget, req: &Req) -> MavMessage {
    let (param_index, name) = match req {
        Req::Index(i) => (*i as i16, ""),
        Req::Name(n) => (-1, n.as_str()),
    };
    MavMessage::PARAM_REQUEST_READ(PARAM_REQUEST_READ_DATA {
        param_index,
        target_system: t.sysid,
        target_component: AUTOPILOT_COMPONENT,
        param_id: pack_id(name).into(),
    })
}

/// Single reads in batches; every PARAM_VALUE that arrives goes to `on_value`. Returns the unanswered requests.
fn fetch(
    s: &Session,
    t: &MavTarget,
    reqs: &[Req],
    run: &Run,
    on_value: &mut dyn FnMut(&PARAM_VALUE_DATA),
) -> Result<Vec<Req>, String> {
    let mut missing = Vec::new();
    for batch in reqs.chunks(BATCH) {
        hold_for_mission(t, run)?;
        for r in batch {
            send(&t.cmd_tx, read_msg(t, r))?;
        }
        let mut open: Vec<&Req> = batch.iter().collect();
        let mut idle_until = Instant::now() + BATCH_IDLE;
        while !open.is_empty() && Instant::now() < idle_until {
            if run.cancelled() {
                return Err(ERR_CANCELLED.into());
            }
            if let Some(pv) = s.next()? {
                on_value(&pv);
                let before = open.len();
                open.retain(|r| !r.answered_by(&pv));
                if open.len() < before {
                    idle_until = Instant::now() + BATCH_IDLE;
                }
            }
        }
        missing.extend(open.into_iter().cloned());
    }
    Ok(missing)
}

pub fn missing_indices(total: u16, have: &BTreeMap<u16, ParamEntry>) -> Vec<u16> {
    (0..total).filter(|i| !have.contains_key(i)).collect()
}

/// PARAM_VALUEs of one list read, by index. A changed `param_count` (an enable parameter) resizes the list.
#[derive(Default)]
pub struct ListState {
    pub total: Option<u16>,
    pub by_index: BTreeMap<u16, ParamEntry>,
}

impl ListState {
    pub fn on_value(&mut self, pv: &PARAM_VALUE_DATA, px4: bool) {
        if self.total.is_some_and(|t| t != pv.param_count) {
            log::warn!("FC params: parameter count changed from {:?} to {} during the read", self.total, pv.param_count);
            self.by_index.retain(|i, _| *i < pv.param_count);
        }
        self.total = Some(pv.param_count);
        // Index 65535: an answer by name or a change notice outside the list.
        if pv.param_index < pv.param_count {
            let e = entry_of(pv, px4);
            log::debug!("FC params: #{} {} = {}", pv.param_index, e.name, e.value);
            self.by_index.insert(pv.param_index, e);
        }
    }

    pub fn missing(&self) -> Vec<u16> {
        self.total.map_or_else(Vec::new, |t| missing_indices(t, &self.by_index))
    }
}

pub fn list_read(t: &MavTarget, px4: bool, run: &Run, progress: &mut Progress) -> Result<Vec<ParamEntry>, String> {
    let started = Instant::now();
    let s = Session::open(t, run)?;
    let mut st = ListState::default();
    let list_msg = MavMessage::PARAM_REQUEST_LIST(PARAM_REQUEST_LIST_DATA {
        target_system: t.sysid,
        target_component: AUTOPILOT_COMPONENT,
    });
    hold_for_mission(t, run)?;
    send(&t.cmd_tx, list_msg.clone())?;
    let mut list_sends = 1;
    let mut last_rx = Instant::now();
    loop {
        if run.cancelled() {
            return Err(ERR_CANCELLED.into());
        }
        if st.total.is_some() && st.missing().is_empty() {
            break;
        }
        if let Some(pv) = s.next()? {
            st.on_value(&pv, px4);
            last_rx = Instant::now();
            progress.update(st.by_index.len() as u32, st.total.unwrap_or(0) as u32);
        }
        if st.total.is_none() && last_rx.elapsed() >= FIRST_REPLY_TIMEOUT {
            if list_sends >= 2 {
                log::warn!("FC params: no PARAM_VALUE after two PARAM_REQUEST_LIST (sysid={})", t.sysid);
                return Err(ERR_TIMEOUT.into());
            }
            hold_for_mission(t, run)?;
            send(&t.cmd_tx, list_msg.clone())?;
            list_sends += 1;
            last_rx = Instant::now();
        }
        if st.total.is_some() && last_rx.elapsed() >= STREAM_IDLE {
            break;
        }
    }
    let streamed = st.by_index.len();
    for round in 0..GAP_ROUNDS {
        let missing = st.missing();
        if missing.is_empty() {
            break;
        }
        log::debug!("FC params: gap fill round {} for {} parameters", round + 1, missing.len());
        let reqs: Vec<Req> = missing.into_iter().map(Req::Index).collect();
        fetch(&s, t, &reqs, run, &mut |pv| {
            st.on_value(pv, px4);
            progress.update(st.by_index.len() as u32, st.total.unwrap_or(0) as u32);
        })?;
    }
    drop(s);
    let missing = st.missing().len();
    if missing > 0 {
        log::warn!("FC params: list read of sysid={} gave up with {} of {:?} parameters missing", t.sysid, missing, st.total);
        return Err(format!("incomplete:{missing}"));
    }
    let entries: Vec<ParamEntry> = st.by_index.into_values().collect();
    remember_types(&t.vehicle_id().to_key(), &entries);
    log::info!(
        "FC params: list read of sysid={} done: {} parameters ({} streamed, {} by gap fill) in {:.1} s",
        t.sysid, entries.len(), streamed, entries.len() - streamed, started.elapsed().as_secs_f64(),
    );
    Ok(entries)
}

/// One block; its count is `param_count` of index 0 (0 when the FC does not answer).
pub fn blocks(t: &MavTarget, run: &Run) -> Result<Vec<ParamBlock>, String> {
    let s = Session::open(t, run)?;
    let mut count = 0u16;
    fetch(&s, t, &[Req::Index(0)], run, &mut |pv| {
        count = pv.param_count;
        remember_type(&t.vehicle_id().to_key(), &pv_name(pv), pv.param_type);
    })?;
    Ok(vec![ParamBlock { id: BLOCK_ALL.into(), label: BLOCK_ALL.into(), count: count as u32 }])
}

/// Names the FC does not answer are left out.
pub fn read_names(t: &MavTarget, px4: bool, names: &[String], run: &Run) -> Result<Vec<ParamEntry>, String> {
    let s = Session::open(t, run)?;
    let mut got: HashMap<String, ParamEntry> = HashMap::new();
    let mut reqs: Vec<Req> = names.iter().cloned().map(Req::Name).collect();
    for _ in 0..NAME_ROUNDS {
        if reqs.is_empty() {
            break;
        }
        reqs = fetch(&s, t, &reqs, run, &mut |pv| {
            let e = entry_of(pv, px4);
            got.insert(e.name.clone(), e);
        })?;
    }
    drop(s);
    if !reqs.is_empty() {
        log::debug!("FC params: {} name(s) not answered by sysid={}", reqs.len(), t.sysid);
    }
    let out: Vec<ParamEntry> = names.iter().filter_map(|n| got.remove(n)).collect();
    remember_types(&t.vehicle_id().to_key(), &out);
    Ok(out)
}

/// PARAM_SET with the declared type, confirmed by the PARAM_VALUE echo (one resend). The value the FC holds is returned;
/// an echo other than the sent value is `rejected:<value>`.
pub fn write(t: &MavTarget, px4: bool, name: &str, value: &ParamValue) -> Result<ParamValue, String> {
    let run = Run::uncancellable();
    let vehicle = t.vehicle_id().to_key();
    let ty = match known_type(&vehicle, name) {
        Some(ty) => ty,
        None => {
            read_names(t, px4, &[name.to_string()], &run)?;
            known_type(&vehicle, name).ok_or_else(|| {
                log::warn!("FC params: {} not reported by sysid={} — not written", name, t.sysid);
                ERR_TIMEOUT.to_string()
            })?
        }
    };
    let raw = encode(value, ty, px4)?;
    let sent = decode(raw, ty, px4);
    let s = Session::open(t, &run)?;
    let msg = MavMessage::PARAM_SET(PARAM_SET_DATA {
        param_value: raw,
        target_system: t.sysid,
        target_component: AUTOPILOT_COMPONENT,
        param_id: pack_id(name).into(),
        param_type: ty,
    });
    for attempt in 0..2 {
        hold_for_mission(t, &run)?;
        send(&t.cmd_tx, msg.clone())?;
        let deadline = Instant::now() + WRITE_TIMEOUT;
        while Instant::now() < deadline {
            let Some(pv) = s.next()? else { continue };
            if pv_name(&pv) != name {
                continue;
            }
            let held = decode(pv.param_value, pv.param_type, px4);
            remember_type(&vehicle, name, pv.param_type);
            if same_value(&sent, &held) {
                log::debug!("FC params: {} = {} confirmed by sysid={}", name, held, t.sysid);
                return Ok(held);
            }
            log::warn!("FC params: sysid={} kept {} = {} (sent {})", t.sysid, name, held, sent);
            return Err(super::rejected(&held));
        }
        if attempt == 0 {
            log::debug!("FC params: no echo for {} from sysid={} — sent again", name, t.sysid);
        }
    }
    forget_type(&vehicle, name);
    log::warn!("FC params: no PARAM_VALUE echo for {} from sysid={} after two PARAM_SET", name, t.sysid);
    Err(ERR_TIMEOUT.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pv(name: &str, index: u16, count: u16) -> PARAM_VALUE_DATA {
        PARAM_VALUE_DATA {
            param_value: index as f32,
            param_count: count,
            param_index: index,
            param_id: pack_id(name).into(),
            param_type: MavParamType::MAV_PARAM_TYPE_REAL32,
        }
    }

    #[test]
    fn int32_above_2_pow_24_round_trips() {
        let ty = MavParamType::MAV_PARAM_TYPE_INT32;
        for v in [16_777_217i64, 123_456_789, i32::MAX as i64, -16_777_219, i32::MIN as i64] {
            // PX4 byte-casts: exact.
            let raw = encode(&ParamValue::Int(v), ty, true).unwrap();
            assert_eq!(decode(raw, ty, true), ParamValue::Int(v), "px4 {v}");
            // ArduPilot sends the number: a value f32 cannot hold exactly is refused, never rounded.
            match encode(&ParamValue::Int(v), ty, false) {
                Ok(raw) => assert_eq!(decode(raw, ty, false), ParamValue::Int(v), "ardupilot {v}"),
                Err(e) => {
                    assert_eq!(e, ERR_INVALID_VALUE, "ardupilot {v}");
                    assert_ne!((v as f32) as i64, v, "ardupilot {v} is exact in f32");
                }
            }
        }
        assert!(encode(&ParamValue::Int(16_777_217), ty, false).is_err());
        assert_eq!(decode(encode(&ParamValue::Int(16_777_216), ty, false).unwrap(), ty, false), ParamValue::Int(16_777_216));
        assert_eq!(decode(encode(&ParamValue::Int(i32::MIN as i64), ty, false).unwrap(), ty, false), ParamValue::Int(i32::MIN as i64));
        let u = MavParamType::MAV_PARAM_TYPE_UINT32;
        let raw = encode(&ParamValue::Int(4_000_000_001), u, true).unwrap();
        assert_eq!(decode(raw, u, true), ParamValue::Int(4_000_000_001));
    }

    #[test]
    fn small_types_and_floats() {
        let i8t = MavParamType::MAV_PARAM_TYPE_INT8;
        assert_eq!(decode(encode(&ParamValue::Int(-3), i8t, true).unwrap(), i8t, true), ParamValue::Int(-3));
        assert_eq!(decode(-3.0, i8t, false), ParamValue::Int(-3));
        // A PX4 int whose bits read as a plain float (1.0) still decodes as the integer.
        assert_eq!(decode(1.0, MavParamType::MAV_PARAM_TYPE_INT32, true), ParamValue::Int(0x3F80_0000));
        let f = MavParamType::MAV_PARAM_TYPE_REAL32;
        assert_eq!(decode(encode(&ParamValue::Float(0.25), f, true).unwrap(), f, true), ParamValue::Float(0.25));
        assert!(encode(&ParamValue::Int(300), MavParamType::MAV_PARAM_TYPE_UINT8, false).is_err());
        assert!(encode(&ParamValue::Text("x".into()), f, false).is_err());
    }

    #[test]
    fn gaps_are_the_indices_not_received() {
        let mut have = BTreeMap::new();
        for i in [0u16, 1, 3, 6] {
            have.insert(i, entry_of(&pv("A", i, 8), false));
        }
        assert_eq!(missing_indices(8, &have), vec![2, 4, 5, 7]);
        assert!(missing_indices(0, &have).is_empty());
    }

    #[test]
    fn list_state_follows_the_count_and_ignores_unindexed_values() {
        let mut st = ListState::default();
        assert!(st.missing().is_empty(), "nothing known before the first value");
        st.on_value(&pv("A", 0, 4), false);
        st.on_value(&pv("B", 2, 4), false);
        st.on_value(&pv("X", u16::MAX, 4), false);
        assert_eq!(st.missing(), vec![1, 3]);
        // An enable parameter shrank the list: indices beyond it are dropped.
        st.on_value(&pv("A", 0, 2), false);
        assert_eq!(st.by_index.len(), 1);
        assert_eq!(st.missing(), vec![1]);
    }

    #[test]
    fn requests_match_their_answers() {
        assert!(Req::Index(3).answered_by(&pv("A", 3, 9)));
        assert!(!Req::Index(3).answered_by(&pv("A", 4, 9)));
        assert!(Req::Name("BATT_MONITOR".into()).answered_by(&pv("BATT_MONITOR", 65535, 9)));
        assert!(!Req::Name("BATT".into()).answered_by(&pv("BATT_MONITOR", 1, 9)));
    }
}
