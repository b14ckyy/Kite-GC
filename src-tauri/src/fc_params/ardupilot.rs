// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// ArduPilot: the whole list as one MAVFTP file (`@PARAM/param.pck`, 4.3+) when the FC advertises FTP,
// else / on any failure the MAVLink list read.

use std::time::{Duration, Instant};

use super::{mav, ParamEntry, ParamKind, ParamValue, Progress, Run, BLOCK_ALL, ERR_CANCELLED};
use crate::mavlink_proto::ftp::{FtpClient, FtpError, Hooks};
use crate::state::MavTarget;

const PCK_PATH: &str = "@PARAM/param.pck?withdefaults=1";
const MAGIC: u16 = 0x671b;
const MAGIC_WITH_DEFAULTS: u16 = 0x671c;
const FTP_TIMEOUT: Duration = Duration::from_secs(2);
const FTP_RETRIES: u32 = 3;

#[derive(Debug, PartialEq)]
pub struct Pck {
    pub total: u16,
    pub entries: Vec<ParamEntry>,
}

/// `param.pck` (layout: Dev-Docs active/FC_CONFIG.md). Zero bytes before an entry are padding; with defaults on, an
/// entry without one is at its default. `partial`: stop at the end of the data instead of failing (progress).
pub fn parse_pck(buf: &[u8], partial: bool) -> Result<Pck, String> {
    let truncated = || "param.pck truncated".to_string();
    if buf.len() < 6 {
        return if partial { Ok(Pck { total: 0, entries: Vec::new() }) } else { Err(truncated()) };
    }
    let magic = u16::from_le_bytes([buf[0], buf[1]]);
    let with_defaults = match magic {
        MAGIC => false,
        MAGIC_WITH_DEFAULTS => true,
        m => return Err(format!("param.pck: bad magic 0x{m:04x}")),
    };
    let num = u16::from_le_bytes([buf[2], buf[3]]) as usize;
    let total = u16::from_le_bytes([buf[4], buf[5]]);
    let mut entries = Vec::with_capacity(num);
    let mut prev: Vec<u8> = Vec::new();
    let mut pos = 6;
    while entries.len() < num {
        while pos < buf.len() && buf[pos] == 0 {
            pos += 1;
        }
        if pos + 2 > buf.len() {
            break;
        }
        let (b0, b1) = (buf[pos], buf[pos + 1]);
        let (kind, size) = match b0 & 0x0F {
            1 => (ParamKind::I8, 1),
            2 => (ParamKind::I16, 2),
            3 => (ParamKind::I32, 4),
            4 => (ParamKind::Float, 4),
            t => return Err(format!("param.pck: bad type {t} at {pos}")),
        };
        let has_default = b0 & 0x10 != 0;
        let common = (b1 & 0x0F) as usize;
        let name_len = (b1 >> 4) as usize + 1;
        if common > prev.len() {
            return Err(format!("param.pck: prefix {common} longer than the previous name at {pos}"));
        }
        let need = 2 + name_len + size * if has_default { 2 } else { 1 };
        if pos + need > buf.len() {
            break;
        }
        let mut name = prev[..common].to_vec();
        name.extend_from_slice(&buf[pos + 2..pos + 2 + name_len]);
        let vpos = pos + 2 + name_len;
        let value = read_value(kind, &buf[vpos..vpos + size]);
        let default = if has_default {
            Some(read_value(kind, &buf[vpos + size..vpos + 2 * size]))
        } else if with_defaults {
            Some(value.clone())
        } else {
            None
        };
        entries.push(ParamEntry {
            name: String::from_utf8_lossy(&name).into_owned(),
            kind,
            value,
            min: None,
            max: None,
            default,
            options: None,
            block: BLOCK_ALL.into(),
            index: None,
        });
        prev = name;
        pos += need;
    }
    if entries.len() < num && !partial {
        return Err(format!("param.pck truncated after {} of {} parameters", entries.len(), num));
    }
    Ok(Pck { total, entries })
}

fn read_value(kind: ParamKind, b: &[u8]) -> ParamValue {
    match kind {
        ParamKind::I8 => ParamValue::Int(b[0] as i8 as i64),
        ParamKind::I16 => ParamValue::Int(i16::from_le_bytes([b[0], b[1]]) as i64),
        ParamKind::Float => ParamValue::Float(f32::from_le_bytes([b[0], b[1], b[2], b[3]])),
        _ => ParamValue::Int(i32::from_le_bytes([b[0], b[1], b[2], b[3]]) as i64),
    }
}

fn ftp_read(t: &MavTarget, run: &Run, progress: &mut Progress) -> Result<Vec<ParamEntry>, FtpError> {
    let cancelled = || run.cancelled();
    let hold = || {
        mav::hold_for_mission(t, run).map_err(|e| if e == ERR_CANCELLED { FtpError::Cancelled } else { FtpError::Disconnected })
    };
    let hooks = Hooks { cancelled: &cancelled, hold: &hold };
    let mut client = FtpClient::open(&t.cmd_tx, t.sysid, FTP_TIMEOUT, FTP_RETRIES, &cancelled)?;
    let data = client.read_file(PCK_PATH, &hooks, |bytes, _| {
        if let Ok(p) = parse_pck(bytes, true) {
            progress.update(p.entries.len() as u32, p.total as u32);
        }
    })?;
    drop(client);
    let pck = parse_pck(&data, false).map_err(FtpError::Protocol)?;
    log::debug!("FC params: param.pck {} bytes, {} of {} parameters", data.len(), pck.entries.len(), pck.total);
    Ok(pck.entries)
}

pub fn read_all(t: &MavTarget, ftp: bool, run: &Run, progress: &mut Progress) -> Result<Vec<ParamEntry>, String> {
    if ftp {
        let started = Instant::now();
        match ftp_read(t, run, progress) {
            Ok(entries) => {
                mav::remember_types(&t.vehicle_id().to_key(), &entries);
                log::info!(
                    "FC params: MAVFTP read of sysid={} done: {} parameters in {:.1} s",
                    t.sysid, entries.len(), started.elapsed().as_secs_f64(),
                );
                let n = entries.len() as u32;
                progress.update(n, n);
                return Ok(entries);
            }
            Err(FtpError::Cancelled) => return Err(ERR_CANCELLED.into()),
            Err(e) => log::warn!("FC params: MAVFTP read of {} failed ({}) — falling back to PARAM_REQUEST_LIST", PCK_PATH, e),
        }
    } else {
        log::warn!("FC params: sysid={} does not advertise MAVFTP (or its capabilities are unknown) — reading with PARAM_REQUEST_LIST", t.sysid);
    }
    mav::list_read(t, false, run, progress)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One entry: type nibble, flags nibble, shared prefix, new name bytes, value, optional default.
    fn entry(out: &mut Vec<u8>, ty: u8, default: Option<&[u8]>, common: u8, name: &[u8], value: &[u8]) {
        out.push(ty | if default.is_some() { 0x10 } else { 0 });
        out.push(common | (((name.len() - 1) as u8) << 4));
        out.extend_from_slice(name);
        out.extend_from_slice(value);
        if let Some(d) = default {
            out.extend_from_slice(d);
        }
    }

    fn header(magic: u16, num: u16, total: u16) -> Vec<u8> {
        [magic.to_le_bytes(), num.to_le_bytes(), total.to_le_bytes()].concat()
    }

    fn sample(magic: u16) -> Vec<u8> {
        let mut b = header(magic, 4, 900);
        entry(&mut b, 1, None, 0, b"ARMING_CHECK", &[0xFF]); // i8 -1
        entry(&mut b, 2, Some(&300i16.to_le_bytes()), 7, b"OPTIONS", &(-2i16).to_le_bytes()); // ARMING_OPTIONS
        b.extend_from_slice(&[0, 0]); // padding before an entry
        entry(&mut b, 3, None, 0, b"LOG_BITMASK", &176_126i32.to_le_bytes());
        entry(&mut b, 4, Some(&0.5f32.to_le_bytes()), 4, b"DISARMED", &1.25f32.to_le_bytes()); // LOG_DISARMED
        b
    }

    #[test]
    fn parses_prefix_compression_types_defaults_and_padding() {
        let p = parse_pck(&sample(MAGIC_WITH_DEFAULTS), false).unwrap();
        assert_eq!(p.total, 900);
        let names: Vec<&str> = p.entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["ARMING_CHECK", "ARMING_OPTIONS", "LOG_BITMASK", "LOG_DISARMED"]);
        let e = &p.entries;
        assert_eq!((e[0].kind, &e[0].value), (ParamKind::I8, &ParamValue::Int(-1)));
        assert_eq!(e[0].default, Some(ParamValue::Int(-1)), "no default flag with defaults on = at its default");
        assert_eq!((e[1].kind, &e[1].value, &e[1].default), (ParamKind::I16, &ParamValue::Int(-2), &Some(ParamValue::Int(300))));
        assert_eq!((e[2].kind, &e[2].value), (ParamKind::I32, &ParamValue::Int(176_126)));
        assert_eq!((e[3].kind, &e[3].value, &e[3].default), (ParamKind::Float, &ParamValue::Float(1.25), &Some(ParamValue::Float(0.5))));
    }

    #[test]
    fn without_defaults_magic_no_default_is_claimed() {
        let mut b = header(MAGIC, 1, 1);
        entry(&mut b, 3, None, 0, b"SYSID_THISMAV", &1i32.to_le_bytes());
        let p = parse_pck(&b, false).unwrap();
        assert_eq!(p.entries[0].default, None);
    }

    #[test]
    fn rejects_bad_magic_type_and_prefix() {
        let mut b = sample(MAGIC);
        b[0] = 0x00;
        assert!(parse_pck(&b, false).is_err());
        let mut b = header(MAGIC, 1, 1);
        entry(&mut b, 5, None, 0, b"X", &[0; 4]);
        assert!(parse_pck(&b, false).is_err());
        let mut b = header(MAGIC, 1, 1);
        entry(&mut b, 1, None, 3, b"X", &[1]);
        assert!(parse_pck(&b, false).is_err(), "prefix longer than the previous name");
    }

    #[test]
    fn truncated_input_is_an_error_unless_partial() {
        let b = sample(MAGIC_WITH_DEFAULTS);
        for cut in [0, 3, 6, 9, b.len() - 1] {
            assert!(parse_pck(&b[..cut], false).is_err(), "cut at {cut}");
            assert!(parse_pck(&b[..cut], true).is_ok(), "partial cut at {cut}");
        }
        assert_eq!(parse_pck(&b[..b.len() - 1], true).unwrap().entries.len(), 3);
    }

    /// Live test against ArduPilot SITL (`KITE_ARDUPILOT_SITL_TCP=127.0.0.1:5760`): FTP read, list read, one write.
    #[test]
    #[ignore]
    fn live_sitl_params() {
        let Ok(addr) = std::env::var("KITE_ARDUPILOT_SITL_TCP") else {
            eprintln!("KITE_ARDUPILOT_SITL_TCP not set — skipped");
            return;
        };
        super::super::live::run(&addr);
    }
}
