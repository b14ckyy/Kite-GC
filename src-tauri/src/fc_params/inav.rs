// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// INAV over MSP: one MSP2_COMMON_SETTING_INFO per setting (metadata and value in one reply), blocks from
// MSP2_COMMON_PG_LIST. Values come from INFO, writes go by name: SETTING / SET_SETTING by index return wrong data
// for some settings on LTO builds up to 9.0.1.

use std::time::{Duration, Instant};

use super::{
    rejected, ParamBlock, ParamEntry, ParamKind, ParamValue, Progress, Run, ERR_CANCELLED, ERR_INVALID_VALUE,
    ERR_NOT_CONNECTED_CODE, ERR_REFUSED_ARMED, ERR_REJECTED, ERR_TIMEOUT, ERR_UNSUPPORTED,
};
use crate::msp::{MSP2_COMMON_SET_SETTING, MSPV2_INAV_STATUS, MSP_EEPROM_WRITE};
use crate::scheduler::MspRequester;

pub const MSP2_COMMON_SETTING_INFO: u16 = 0x1007;
pub const MSP2_COMMON_PG_LIST: u16 = 0x1008;

const MODE_LOOKUP: u8 = 0x40;
/// Start-to-start spacing of the reads on a direct link: the scheduler answers a one-shot within its next tick
/// (≈ 8 ms) and gives that tick no telemetry write, so back-to-back reads would starve the polling.
const DIRECT_LINK_GAP: Duration = Duration::from_millis(25);
/// A full read probes indices past the PG list until the FC refuses one; never beyond this.
const MAX_INDEX: u16 = 2048;
/// `armingFlags` bit of MSPV2_INAV_STATUS.
const ARMED: u32 = 1 << 2;

#[derive(Debug, Clone, PartialEq)]
pub struct SettingInfo {
    pub name: String,
    pub pg: u16,
    pub kind: ParamKind,
    /// Raw section byte (0 master, 0x08 profile, 0x10 control rate, 0x18 battery, 0x20 mixer, 0x28 EZ tune).
    pub section: u8,
    pub lookup: bool,
    pub min: i32,
    pub max: u32,
    pub index: u16,
    pub profile: u8,
    pub profile_count: u8,
    pub options: Option<Vec<String>>,
    pub value: ParamValue,
}

impl SettingInfo {
    pub fn into_entry(self) -> ParamEntry {
        let (min, max) = if self.kind == ParamKind::Text { (None, Some(self.max as f64)) } else { (Some(self.min as f64), Some(self.max as f64)) };
        ParamEntry {
            name: self.name,
            kind: self.kind,
            value: self.value,
            min,
            max,
            default: None,
            options: self.options,
            block: self.pg.to_string(),
            index: Some(self.index as u32),
        }
    }
}

struct Rd<'a> {
    b: &'a [u8],
    pos: usize,
}

impl<'a> Rd<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        let s = self.b.get(self.pos..self.pos + n).ok_or_else(|| format!("SETTING_INFO short at {}", self.pos))?;
        self.pos += n;
        Ok(s)
    }
    fn u8(&mut self) -> Result<u8, String> {
        Ok(self.take(1)?[0])
    }
    fn u16(&mut self) -> Result<u16, String> {
        let b = self.take(2)?;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }
    fn u32(&mut self) -> Result<u32, String> {
        let b = self.take(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }
    fn cstr(&mut self) -> Result<String, String> {
        let rest = self.b.get(self.pos..).unwrap_or(&[]);
        let end = rest.iter().position(|&c| c == 0).ok_or_else(|| format!("SETTING_INFO unterminated string at {}", self.pos))?;
        self.pos += end + 1;
        Ok(String::from_utf8_lossy(&rest[..end]).into_owned())
    }
}

/// name\0 · u16 pg · u8 type · u8 section · u8 mode · i32 min · u32 max · u16 index · u8 profile · u8 profile count ·
/// lookup: the strings min..=max · the value (strings: `max` bytes).
pub fn parse_setting_info(p: &[u8]) -> Result<SettingInfo, String> {
    let mut r = Rd { b: p, pos: 0 };
    let name = r.cstr()?;
    let pg = r.u16()?;
    let ty = r.u8()?;
    let section = r.u8()?;
    let mode = r.u8()?;
    let min = r.u32()? as i32;
    let max = r.u32()?;
    let index = r.u16()?;
    let profile = r.u8()?;
    let profile_count = r.u8()?;
    let kind = match ty {
        0 => ParamKind::U8,
        1 => ParamKind::I8,
        2 => ParamKind::U16,
        3 => ParamKind::I16,
        4 => ParamKind::U32,
        5 => ParamKind::Float,
        6 => ParamKind::Text,
        t => return Err(format!("SETTING_INFO: unknown type {t} for {name}")),
    };
    let lookup = mode == MODE_LOOKUP;
    let options = if lookup {
        let count = (max as i64) - (min as i64) + 1;
        if !(1..=1024).contains(&count) {
            return Err(format!("SETTING_INFO: lookup range {min}..{max} for {name}"));
        }
        Some((0..count).map(|_| r.cstr()).collect::<Result<Vec<_>, _>>()?)
    } else {
        None
    };
    let value = match kind {
        ParamKind::U8 => ParamValue::Int(r.u8()? as i64),
        ParamKind::I8 => ParamValue::Int(r.u8()? as i8 as i64),
        ParamKind::U16 => ParamValue::Int(r.u16()? as i64),
        ParamKind::I16 => ParamValue::Int(r.u16()? as i16 as i64),
        ParamKind::U32 => ParamValue::Int(r.u32()? as i64),
        ParamKind::I32 => ParamValue::Int(r.u32()? as i32 as i64),
        ParamKind::Float => ParamValue::Float(f32::from_bits(r.u32()?)),
        ParamKind::Text => {
            let b = r.take(max.min(4096) as usize)?;
            let end = b.iter().position(|&c| c == 0).unwrap_or(b.len());
            ParamValue::Text(String::from_utf8_lossy(&b[..end]).into_owned())
        }
    };
    Ok(SettingInfo { name, pg, kind, section, lookup, min, max, index, profile, profile_count, options, value })
}

/// PG id, first and last setting index (inclusive).
pub type PgRange = (u16, u16, u16);

/// `{u16 pg, u16 first index, u16 last index}` repeated; a trailing partial record is dropped.
pub fn parse_pg_list(p: &[u8]) -> Vec<PgRange> {
    p.chunks_exact(6)
        .map(|c| (u16::from_le_bytes([c[0], c[1]]), u16::from_le_bytes([c[2], c[3]]), u16::from_le_bytes([c[4], c[5]])))
        .filter(|(_, a, b)| a <= b)
        .collect()
}

enum Reply {
    Ok(Vec<u8>),
    /// The FC answered with an MSP error frame.
    Refused,
}

fn map_err(e: String) -> String {
    if e.contains("gone") || e.contains("send failed") {
        ERR_NOT_CONNECTED_CODE.into()
    } else {
        ERR_TIMEOUT.into()
    }
}

fn request(msp: &MspRequester, code: u16, payload: &[u8]) -> Result<Reply, String> {
    let r = msp.msp_request_checked(code, payload).map_err(map_err)?;
    Ok(if r.error { Reply::Refused } else { Reply::Ok(r.payload) })
}

struct Pacer {
    gap: Duration,
    last: Option<Instant>,
}

impl Pacer {
    fn new(msp: &MspRequester) -> Self {
        // The tunnel polls no telemetry and keeps one request in flight anyway.
        Self { gap: if msp.is_tunnel() { Duration::ZERO } else { DIRECT_LINK_GAP }, last: None }
    }
    fn wait(&mut self) {
        if let Some(l) = self.last {
            let since = l.elapsed();
            if since < self.gap {
                std::thread::sleep(self.gap - since);
            }
        }
        self.last = Some(Instant::now());
    }
}

fn name_ref(name: &str) -> Vec<u8> {
    let mut p = name.as_bytes().to_vec();
    p.push(0);
    p
}

fn index_ref(index: u16) -> Vec<u8> {
    let [lo, hi] = index.to_le_bytes();
    vec![0, lo, hi]
}

/// `Ok(None)`: the FC refused (unknown name / index past the table). A malformed reply is an error.
fn info(msp: &MspRequester, reference: &[u8]) -> Result<Option<SettingInfo>, String> {
    match request(msp, MSP2_COMMON_SETTING_INFO, reference)? {
        Reply::Refused => Ok(None),
        Reply::Ok(p) => parse_setting_info(&p).map(Some).map_err(|e| {
            log::warn!("FC params: {e}");
            ERR_REJECTED.to_string()
        }),
    }
}

/// One retry for a lost reply; a dead link ends at once.
fn info_retry(msp: &MspRequester, reference: &[u8]) -> Result<Option<SettingInfo>, String> {
    match info(msp, reference) {
        Err(e) if e == ERR_TIMEOUT => info(msp, reference),
        r => r,
    }
}

fn pg_list(msp: &MspRequester, pg: Option<u16>) -> Result<Option<Vec<PgRange>>, String> {
    let payload = pg.map(|p| p.to_le_bytes().to_vec()).unwrap_or_default();
    Ok(match request(msp, MSP2_COMMON_PG_LIST, &payload)? {
        Reply::Ok(p) => Some(parse_pg_list(&p)),
        Reply::Refused => None,
    })
}

pub fn blocks(msp: &MspRequester) -> Result<Vec<ParamBlock>, String> {
    let groups = pg_list(msp, None)?.ok_or_else(|| ERR_UNSUPPORTED.to_string())?;
    Ok(groups
        .into_iter()
        .map(|(pg, a, b)| ParamBlock { id: pg.to_string(), label: pg.to_string(), count: b as u32 - a as u32 + 1 })
        .collect())
}

pub fn read(msp: &MspRequester, block: Option<&str>, run: &Run, progress: &mut Progress) -> Result<Vec<ParamEntry>, String> {
    let started = Instant::now();
    let (indices, probe) = match block {
        Some(id) => {
            let pg: u16 = id.parse().map_err(|_| ERR_UNSUPPORTED.to_string())?;
            let groups = pg_list(msp, Some(pg))?.unwrap_or_default();
            let Some(&(_, a, b)) = groups.iter().find(|g| g.0 == pg) else { return Err(ERR_UNSUPPORTED.into()) };
            ((a..=b).collect::<Vec<u16>>(), false)
        }
        None => {
            let groups = pg_list(msp, None)?.unwrap_or_default();
            let mut idx: Vec<u16> = groups.iter().flat_map(|&(_, a, b)| a..=b).collect();
            idx.sort_unstable();
            idx.dedup();
            // A PG list cut short by a small reply buffer is covered by probing past its end.
            (idx, true)
        }
    };
    let total = indices.len() as u32;
    let mut pacer = Pacer::new(msp);
    let mut out = Vec::with_capacity(indices.len());
    let mut seen = std::collections::HashSet::new();
    let mut failed = 0u32;
    let mut failed_in_row = 0u32;
    let mut lost: Vec<u16> = Vec::new();
    for &i in &indices {
        if run.cancelled() {
            return Err(ERR_CANCELLED.into());
        }
        pacer.wait();
        match info_retry(msp, &index_ref(i)) {
            Ok(Some(s)) => {
                failed_in_row = 0;
                if s.index != i {
                    log::debug!("FC params: index {} answered as {} ({})", i, s.index, s.name);
                }
                log::debug!("FC params: #{} {} = {}", i, s.name, s.value);
                push_unique(&mut out, &mut seen, s);
            }
            Ok(None) => log::warn!("FC params: setting index {} refused by the FC", i),
            Err(e) if e == ERR_NOT_CONNECTED_CODE => return Err(e),
            Err(e) => {
                failed += 1;
                failed_in_row += 1;
                lost.push(i);
                if failed_in_row >= 3 {
                    log::warn!("FC params: INAV read stopped after three lost settings in a row ({} of {})", out.len(), total);
                    return Err(e);
                }
            }
        }
        progress.update(out.len() as u32 + failed, total);
    }
    if probe {
        let mut i = indices.last().map_or(Some(0), |l| l.checked_add(1)).unwrap_or(MAX_INDEX);
        let mut beyond = 0u32;
        while i < MAX_INDEX {
            if run.cancelled() {
                return Err(ERR_CANCELLED.into());
            }
            pacer.wait();
            match info_retry(msp, &index_ref(i)) {
                Ok(Some(s)) => push_unique(&mut out, &mut seen, s),
                Ok(None) => break,
                Err(e) if e == ERR_NOT_CONNECTED_CODE => return Err(e),
                Err(_) => {
                    log::warn!("FC params: setting index {} past the PG list not answered — probing stopped", i);
                    failed += 1;
                    break;
                }
            }
            beyond += 1;
            i += 1;
        }
        if beyond > 0 {
            log::info!("FC params: {} settings beyond the PG list", beyond);
        }
    }
    // One more try for the lost ones: a noisy radio drops single replies.
    if !lost.is_empty() {
        log::info!("FC params: reading {} lost setting(s) again", lost.len());
        for &i in &lost {
            if run.cancelled() {
                return Err(ERR_CANCELLED.into());
            }
            pacer.wait();
            match info_retry(msp, &index_ref(i)) {
                Ok(Some(s)) => {
                    failed -= 1;
                    push_unique(&mut out, &mut seen, s);
                }
                Ok(None) => failed -= 1,
                Err(e) if e == ERR_NOT_CONNECTED_CODE => return Err(e),
                Err(_) => {}
            }
        }
    }
    if failed > 0 {
        log::warn!("FC params: INAV read finished with {} settings lost", failed);
        return Err(format!("incomplete:{failed}"));
    }
    let n = out.len() as u32;
    progress.update(n, n);
    log::info!(
        "FC params: INAV read of {} done: {} settings in {:.1} s{}",
        block.unwrap_or("all"), n, started.elapsed().as_secs_f64(), if msp.is_tunnel() { " (MSP tunnel)" } else { "" },
    );
    Ok(out)
}

/// An index answered with another setting's data (the LTO index trap) must not list that setting twice.
fn push_unique(out: &mut Vec<ParamEntry>, seen: &mut std::collections::HashSet<String>, s: SettingInfo) {
    if seen.insert(s.name.clone()) {
        out.push(s.into_entry());
    } else {
        log::warn!("FC params: setting {} answered twice (index {})", s.name, s.index);
    }
}

/// The indices of a range read: never past `MAX_INDEX`.
fn range_indices(first: u32, count: u32) -> std::ops::Range<u16> {
    let end = first.saturating_add(count).min(MAX_INDEX as u32);
    (first.min(end) as u16)..(end as u16)
}

/// O(1) per setting on the FC, unlike a read by name (a linear search over the table). A refused index is past
/// the table and ends the range; an index answered with another index's data loses its `index` (the LTO trap).
pub fn read_range(msp: &MspRequester, first: u32, count: u32, run: &Run) -> Result<Vec<ParamEntry>, String> {
    let mut pacer = Pacer::new(msp);
    let mut out = Vec::new();
    for i in range_indices(first, count) {
        if run.cancelled() {
            return Err(ERR_CANCELLED.into());
        }
        pacer.wait();
        match info_retry(msp, &index_ref(i)) {
            Ok(Some(s)) => {
                let answered = s.index;
                let mut e = s.into_entry();
                if answered != i {
                    log::debug!("FC params: index {} answered as {} ({})", i, answered, e.name);
                    e.index = None;
                }
                out.push(e);
            }
            Ok(None) => break,
            Err(e) if e == ERR_NOT_CONNECTED_CODE => return Err(e),
            Err(_) => log::debug!("FC params: setting index {} not answered", i),
        }
    }
    Ok(out)
}

/// Settings the FC refuses (unknown names) are left out. A request that stays unanswered (or a malformed reply) fails
/// the whole call: a caller treats a left-out name as not on the FC.
pub fn read_names(msp: &MspRequester, names: &[String], run: &Run) -> Result<Vec<ParamEntry>, String> {
    let mut pacer = Pacer::new(msp);
    let mut out = Vec::with_capacity(names.len());
    for name in names {
        if run.cancelled() {
            return Err(ERR_CANCELLED.into());
        }
        pacer.wait();
        match info_retry(msp, &name_ref(name)) {
            Ok(Some(s)) => out.push(s.into_entry()),
            Ok(None) => log::debug!("FC params: {} unknown to the FC", name),
            Err(e) if e == ERR_NOT_CONNECTED_CODE => return Err(e),
            Err(e) => {
                log::warn!("FC params: {} not read: {}", name, e);
                return Err(e);
            }
        }
    }
    Ok(out)
}

fn encode(info: &SettingInfo, value: &ParamValue) -> Result<Vec<u8>, String> {
    Ok(match info.kind {
        ParamKind::Float => value.as_float()?.to_le_bytes().to_vec(),
        ParamKind::Text => match value {
            ParamValue::Text(s) if s.len() <= info.max as usize => s.as_bytes().to_vec(),
            _ => return Err(ERR_INVALID_VALUE.into()),
        },
        k => {
            let v = value.as_int_for(k)?;
            let width = match k {
                ParamKind::U8 | ParamKind::I8 => 1,
                ParamKind::U16 | ParamKind::I16 => 2,
                _ => 4,
            };
            v.to_le_bytes()[..width].to_vec()
        }
    })
}

/// SET_SETTING by name (live RAM only), confirmed by an INFO read back.
pub fn write(msp: &MspRequester, name: &str, value: &ParamValue) -> Result<ParamValue, String> {
    let _txn = msp.begin_transaction();
    let info = info_retry(msp, &name_ref(name))?.ok_or_else(|| {
        log::warn!("FC params: {} unknown to the FC — not written", name);
        ERR_UNSUPPORTED.to_string()
    })?;
    let bytes = encode(&info, value)?;
    let mut payload = name_ref(name);
    payload.extend_from_slice(&bytes);
    let refused = matches!(request(msp, MSP2_COMMON_SET_SETTING, &payload)?, Reply::Refused);
    let held = info_retry(msp, &name_ref(name)).ok().flatten().map(|s| s.value);
    if refused {
        log::warn!("FC params: {} = {} refused by the FC", name, value);
        return Err(held.map_or_else(|| ERR_REJECTED.to_string(), |v| rejected(&v)));
    }
    let held = held.ok_or_else(|| ERR_TIMEOUT.to_string())?;
    let sent = match (&info.kind, value) {
        (ParamKind::Float, v) => ParamValue::Float(v.as_float()?),
        (ParamKind::Text, v) => v.clone(),
        (k, v) => ParamValue::Int(v.as_int_for(*k)?),
    };
    if held != sent {
        log::warn!("FC params: {} holds {} after writing {}", name, held, sent);
        return Err(rejected(&held));
    }
    Ok(held)
}

/// MSP_EEPROM_WRITE; the FC refuses it while armed.
pub fn save(msp: &MspRequester) -> Result<(), String> {
    let _txn = msp.begin_transaction();
    match request(msp, MSP_EEPROM_WRITE, &[])? {
        Reply::Ok(_) => {
            log::info!("FC params: settings saved to EEPROM");
            Ok(())
        }
        Reply::Refused => {
            let armed = match request(msp, MSPV2_INAV_STATUS, &[]) {
                Ok(Reply::Ok(p)) if p.len() >= 13 => u32::from_le_bytes([p[9], p[10], p[11], p[12]]) & ARMED != 0,
                _ => false,
            };
            log::warn!("FC params: EEPROM write refused (armed: {})", armed);
            Err(if armed { ERR_REFUSED_ARMED } else { ERR_REJECTED }.into())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[allow(clippy::too_many_arguments)] // one argument per SETTING_INFO header field
    fn head(name: &str, pg: u16, ty: u8, section: u8, mode: u8, min: i32, max: u32, index: u16, profile: (u8, u8)) -> Vec<u8> {
        let mut b = name.as_bytes().to_vec();
        b.push(0);
        b.extend_from_slice(&pg.to_le_bytes());
        b.extend_from_slice(&[ty, section, mode]);
        b.extend_from_slice(&min.to_le_bytes());
        b.extend_from_slice(&max.to_le_bytes());
        b.extend_from_slice(&index.to_le_bytes());
        b.extend_from_slice(&[profile.0, profile.1]);
        b
    }

    #[test]
    fn direct_numeric() {
        let mut b = head("nav_rth_altitude", 33, 4, 0, 0, 0, 65000, 412, (0, 0));
        b.extend_from_slice(&5000u32.to_le_bytes());
        let s = parse_setting_info(&b).unwrap();
        assert_eq!((s.name.as_str(), s.pg, s.kind, s.index), ("nav_rth_altitude", 33, ParamKind::U32, 412));
        assert_eq!(s.value, ParamValue::Int(5000));
        assert!(s.options.is_none());
        let e = s.into_entry();
        assert_eq!((e.min, e.max, e.block.as_str()), (Some(0.0), Some(65000.0), "33"));
    }

    #[test]
    fn signed_with_negative_min() {
        let mut b = head("fw_level_pitch_trim", 7, 3, 0, 0, -1000, 1000, 2, (0, 0));
        b.extend_from_slice(&(-25i16).to_le_bytes());
        let e = parse_setting_info(&b).unwrap().into_entry();
        assert_eq!((e.kind, e.value, e.min), (ParamKind::I16, ParamValue::Int(-25), Some(-1000.0)));
    }

    #[test]
    fn lookup_with_table_strings() {
        let mut b = head("gps_provider", 30, 0, 0, MODE_LOOKUP, 0, 2, 100, (0, 0));
        for s in ["UBLOX", "MSP", "FAKE"] {
            b.extend_from_slice(s.as_bytes());
            b.push(0);
        }
        b.push(1);
        let s = parse_setting_info(&b).unwrap();
        assert!(s.lookup);
        assert_eq!(s.options.as_deref(), Some(&["UBLOX".to_string(), "MSP".into(), "FAKE".into()][..]));
        assert_eq!(s.value, ParamValue::Int(1));
    }

    #[test]
    fn float_value() {
        let mut b = head("throttle_tilt_comp_str", 8, 5, 0, 0, 0, 100, 5, (0, 0));
        b.extend_from_slice(&0.75f32.to_le_bytes());
        assert_eq!(parse_setting_info(&b).unwrap().value, ParamValue::Float(0.75));
    }

    #[test]
    fn string_value_is_cut_at_nul() {
        let mut b = head("name", 1, 6, 0, 0, 0, 16, 0, (0, 0));
        let mut v = b"WING".to_vec();
        v.resize(16, 0);
        b.extend_from_slice(&v);
        let e = parse_setting_info(&b).unwrap().into_entry();
        assert_eq!((e.kind, e.value, e.min, e.max), (ParamKind::Text, ParamValue::Text("WING".into()), None, Some(16.0)));
    }

    #[test]
    fn profile_section() {
        let mut b = head("mc_p_pitch", 41, 0, 0x08, 0, 0, 255, 300, (1, 3));
        b.push(44);
        let s = parse_setting_info(&b).unwrap();
        assert_eq!((s.section, s.profile, s.profile_count, s.value), (0x08, 1, 3, ParamValue::Int(44)));
    }

    #[test]
    fn short_or_malformed_payloads_are_errors() {
        let mut full = head("gps_provider", 30, 0, 0, MODE_LOOKUP, 0, 2, 100, (0, 0));
        for s in ["UBLOX", "MSP", "FAKE"] {
            full.extend_from_slice(s.as_bytes());
            full.push(0);
        }
        full.push(1);
        for cut in 0..full.len() {
            assert!(parse_setting_info(&full[..cut]).is_err(), "cut at {cut}");
        }
        let mut bad_type = head("x", 1, 9, 0, 0, 0, 1, 0, (0, 0));
        bad_type.push(0);
        assert!(parse_setting_info(&bad_type).is_err());
        let mut bad_range = head("x", 1, 0, 0, MODE_LOOKUP, 5, 2, 0, (0, 0));
        bad_range.push(0);
        assert!(parse_setting_info(&bad_range).is_err());
        assert!(parse_setting_info(&[0xFF; 40]).is_err(), "no NUL-terminated name");
    }

    #[test]
    fn range_indices_stay_below_the_cap() {
        assert_eq!(range_indices(10, 5), 10..15);
        assert_eq!(range_indices(2040, 20), 2040..MAX_INDEX);
        assert_eq!(range_indices(5000, 3).len(), 0);
        assert_eq!(range_indices(u32::MAX, u32::MAX).len(), 0);
        assert_eq!(range_indices(0, 0).len(), 0);
    }

    #[test]
    fn entry_carries_the_fc_index() {
        let mut b = head("nav_rth_altitude", 33, 4, 0, 0, 0, 65000, 412, (0, 0));
        b.extend_from_slice(&5000u32.to_le_bytes());
        assert_eq!(parse_setting_info(&b).unwrap().into_entry().index, Some(412));
    }

    #[test]
    fn pg_list_records() {
        let mut b = Vec::new();
        for (pg, a, z) in [(1u16, 0u16, 3u16), (7, 4, 4), (9, 8, 5)] {
            for v in [pg, a, z] {
                b.extend_from_slice(&v.to_le_bytes());
            }
        }
        b.push(0xAA);
        assert_eq!(parse_pg_list(&b), vec![(1, 0, 3), (7, 4, 4)]);
    }
}
