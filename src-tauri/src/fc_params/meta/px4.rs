// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// PX4: the FC names its own metadata. COMPONENT_METADATA (397, else COMPONENT_INFORMATION 395) → the general file
// (`mftp://etc/extras/component_general.json.xz`) → the parameter file URI and a fallback (often an S3 URL).
// The general file's CRC is part of the cache key, so a firmware change fetches again.

use std::sync::{mpsc, Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use ::mavlink::ardupilotmega::{MavCmd, MavMessage, COMMAND_LONG_DATA};
use serde::Deserialize;
use serde_json::Value;

use super::{BitLabel, CacheFile, MetaSystem, ParamMeta, ParamMetaSet, ValueLabel, ERR_NOT_FOUND, ERR_OFFLINE, ERR_PARSE};
use crate::fc_params::{mav, ParamValue, Run, ERR_CANCELLED, ERR_NOT_CONNECTED_CODE};
use crate::mavlink_proto::ftp::{FtpClient, FtpError, Hooks};
use crate::mavlink_proto::handler::MavlinkCommand;
use crate::state::MavTarget;

const AUTOPILOT_COMPONENT: u8 = 1;
const MSG_COMPONENT_METADATA: f32 = 397.0;
const MSG_COMPONENT_INFORMATION: f32 = 395.0;
const REPLY_TIMEOUT: Duration = Duration::from_secs(3);
const REQUEST_TRIES: usize = 2;
const FTP_TIMEOUT: Duration = Duration::from_secs(2);
const FTP_RETRIES: u32 = 3;
/// COMP_METADATA_TYPE_PARAMETER.
const TYPE_PARAMETER: u64 = 1;
const XZ_MAGIC: [u8; 6] = [0xFD, b'7', b'z', b'X', b'Z', 0x00];

/// The handler has one metadata receiver per link.
static META_SLOT: Mutex<()> = Mutex::new(());

pub async fn get(t: MavTarget, version: String, refresh: bool) -> Result<ParamMetaSet, String> {
    let t = Arc::new(t);
    let run = Arc::new(Run::meta());
    let (uri, crc) = on_link(&t, &run, general_uri).await?;
    let key = format!("px4-{version}-{crc:08x}");
    let build = |entries, fetched_at| ParamMetaSet { system: MetaSystem::Px4, version: version.clone(), exact: true, fetched_at, entries };
    if !refresh {
        if let Some((c, entries)) = super::blocking(super::cached(key.clone(), parse)).await? {
            return Ok(build(entries, c.fetched_at));
        }
    }
    let (source, text, entries) = download(&t, &run, &uri).await?;
    log::info!("FC params meta: fetched {} for PX4 {} ({} entries, exact=true)", source, version, entries.len());
    let now = super::now_secs();
    let file = CacheFile { fetched_at: now, exact: true, source, body: text };
    super::blocking(move || {
        super::store(&key, &file);
        Ok(())
    })
    .await?;
    Ok(build(entries, now))
}

/// General file → parameter file (URI, then fallback) → parsed: the URI it came from, its text, the entries.
async fn download(t: &Arc<MavTarget>, run: &Arc<Run>, general_uri: &str) -> Result<(String, String, Vec<ParamMeta>), String> {
    let general = fetch(t, run, general_uri).await?.ok_or_else(|| {
        log::warn!("FC params meta: PX4 general metadata {} not found", general_uri);
        ERR_NOT_FOUND.to_string()
    })?;
    let general = String::from_utf8(unxz(&general)?).map_err(|_| ERR_PARSE.to_string())?;
    let uris = param_uris(&general).map_err(|e| {
        log::warn!("FC params meta: PX4 general metadata: {}", e);
        ERR_PARSE.to_string()
    })?;
    // A timeout on one source still tries the other (the FC's file over a bad link, the net offline).
    let mut failed = None;
    for u in &uris {
        let raw = match fetch(t, run, u).await {
            Ok(Some(raw)) => raw,
            Ok(None) => continue,
            Err(e) if e == ERR_OFFLINE => {
                failed.get_or_insert(e);
                continue;
            }
            Err(e) => return Err(e),
        };
        let text = String::from_utf8(unxz(&raw)?).map_err(|_| ERR_PARSE.to_string())?;
        let (text, parsed) = super::blocking(move || {
            let p = parse(&text);
            Ok((text, p))
        })
        .await?;
        let entries = parsed.map_err(|e| {
            log::warn!("FC params meta: {} does not parse: {}", u, e);
            ERR_PARSE.to_string()
        })?;
        return Ok((u.clone(), text, entries));
    }
    log::warn!("FC params meta: sysid={} parameter metadata at none of {:?}", t.sysid, uris);
    Err(failed.unwrap_or_else(|| ERR_NOT_FOUND.into()))
}

/// The chain without the cache, for the live test.
#[cfg(test)]
pub(crate) fn fetch_uncached(t: MavTarget) -> Result<(String, u32, String, Vec<ParamMeta>), String> {
    tauri::async_runtime::block_on(async move {
        let t = Arc::new(t);
        let run = Arc::new(Run::meta());
        let (uri, crc) = on_link(&t, &run, general_uri).await?;
        let (source, _, entries) = download(&t, &run, &uri).await?;
        Ok((uri, crc, source, entries))
    })
}

async fn on_link<T: Send + 'static>(
    t: &Arc<MavTarget>,
    run: &Arc<Run>,
    f: impl FnOnce(&MavTarget, &Run) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    let (t, run) = (t.clone(), run.clone());
    super::blocking(move || f(&t, &run)).await
}

/// `mftp://` through MAVFTP, `http(s)://` through the net. `Ok(None)` = the file is not there.
async fn fetch(t: &Arc<MavTarget>, run: &Arc<Run>, uri: &str) -> Result<Option<Vec<u8>>, String> {
    if let Some(path) = mftp_path(uri) {
        let u = uri.to_string();
        return on_link(t, run, move |t, run| ftp_read(t, run, &path, &u)).await;
    }
    if uri.starts_with("https://") || uri.starts_with("http://") {
        return super::http_get(uri).await;
    }
    log::warn!("FC params meta: PX4 names an unknown URI scheme: {}", uri);
    Ok(None)
}

/// `mftp://[;comp=N]path` → `/path`. The component part is dropped: Kite's MAVFTP client talks to the autopilot.
/// Always rooted: PX4 1.15 joins the path to its root directory without a separator, and QGroundControl asks the same way.
pub fn mftp_path(uri: &str) -> Option<String> {
    let rest = uri.strip_prefix("mftp://")?;
    let rest = match rest.strip_prefix('[') {
        Some(r) => r.split_once(']').map_or(r, |(_, p)| p),
        None => rest,
    };
    Some(format!("/{}", rest.trim_start_matches('/')))
}

fn ftp_read(t: &MavTarget, run: &Run, path: &str, uri: &str) -> Result<Option<Vec<u8>>, String> {
    let cancelled = || run.cancelled();
    let hold = || {
        mav::hold_for_mission(t, run).map_err(|e| if e == ERR_CANCELLED { FtpError::Cancelled } else { FtpError::Disconnected })
    };
    let hooks = Hooks { cancelled: &cancelled, hold: &hold };
    let started = Instant::now();
    let r = FtpClient::open(&t.cmd_tx, t.sysid, FTP_TIMEOUT, FTP_RETRIES, &cancelled)
        .and_then(|mut c| c.read_file(path, &hooks, |_, _| {}));
    match r {
        Ok(data) => {
            log::debug!("FC params meta: MAVFTP {} {} bytes in {:.1} s", uri, data.len(), started.elapsed().as_secs_f64());
            Ok(Some(data))
        }
        Err(FtpError::Nak(code, errno)) => {
            log::warn!("FC params meta: MAVFTP {} refused (NAK {} errno {})", uri, code, errno);
            Ok(None)
        }
        Err(FtpError::Cancelled) => Err(ERR_CANCELLED.into()),
        Err(FtpError::Disconnected) => Err(ERR_NOT_CONNECTED_CODE.into()),
        Err(e) => {
            log::warn!("FC params meta: MAVFTP {} failed: {}", uri, e);
            Err(ERR_OFFLINE.into())
        }
    }
}

/// The handler's metadata receiver for one exchange.
struct Receiver<'a> {
    cmd_tx: &'a mpsc::Sender<MavlinkCommand>,
    rx: mpsc::Receiver<MavMessage>,
    _slot: MutexGuard<'static, ()>,
}

impl<'a> Receiver<'a> {
    fn open(t: &'a MavTarget, run: &Run) -> Result<Self, String> {
        let slot = loop {
            match META_SLOT.try_lock() {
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
            .send(MavlinkCommand::RegisterMetadataReceiver { sysid: t.sysid, tx })
            .map_err(|_| ERR_NOT_CONNECTED_CODE.to_string())?;
        Ok(Self { cmd_tx: &t.cmd_tx, rx, _slot: slot })
    }
}

impl Drop for Receiver<'_> {
    fn drop(&mut self) {
        let _ = self.cmd_tx.send(MavlinkCommand::UnregisterMetadataReceiver);
    }
}

fn request_message(t: &MavTarget, msg_id: f32) -> Result<(), String> {
    let msg = MavMessage::COMMAND_LONG(COMMAND_LONG_DATA {
        target_system: t.sysid,
        target_component: AUTOPILOT_COMPONENT,
        command: MavCmd::MAV_CMD_REQUEST_MESSAGE,
        confirmation: 0,
        param1: msg_id,
        param2: 0.0,
        param3: 0.0,
        param4: 0.0,
        param5: 0.0,
        param6: 0.0,
        param7: 0.0,
    });
    let (reply_tx, reply_rx) = mpsc::channel();
    t.cmd_tx
        .send(MavlinkCommand::SendMessage { msg, reply: reply_tx })
        .map_err(|_| ERR_NOT_CONNECTED_CODE.to_string())?;
    match reply_rx.recv_timeout(Duration::from_secs(5)) {
        Ok(Ok(())) => Ok(()),
        _ => Err(ERR_NOT_CONNECTED_CODE.into()),
    }
}

/// URI and CRC of the general metadata file. No answer to either request is a timeout (`offline`), not proof that
/// the firmware lacks both: the COMMAND_ACK that would say so is not routed here.
#[allow(deprecated)] // COMPONENT_INFORMATION: the fallback for firmware without COMPONENT_METADATA
fn general_uri(t: &MavTarget, run: &Run) -> Result<(String, u32), String> {
    let r = Receiver::open(t, run)?;
    for msg_id in [MSG_COMPONENT_METADATA, MSG_COMPONENT_INFORMATION] {
        for _ in 0..REQUEST_TRIES {
            mav::hold_for_mission(t, run)?;
            request_message(t, msg_id)?;
            let deadline = Instant::now() + REPLY_TIMEOUT;
            while Instant::now() < deadline {
                if run.cancelled() {
                    return Err(ERR_CANCELLED.into());
                }
                let found = match r.rx.recv_timeout(Duration::from_millis(100)) {
                    Ok(MavMessage::COMPONENT_METADATA(m)) => Some((m.uri.to_str().unwrap_or_default().to_string(), m.file_crc)),
                    Ok(MavMessage::COMPONENT_INFORMATION(m)) => {
                        Some((m.general_metadata_uri.to_str().unwrap_or_default().to_string(), m.general_metadata_file_crc))
                    }
                    Ok(_) | Err(mpsc::RecvTimeoutError::Timeout) => None,
                    Err(mpsc::RecvTimeoutError::Disconnected) => return Err(ERR_NOT_CONNECTED_CODE.into()),
                };
                if let Some((uri, crc)) = found.filter(|(u, _)| !u.is_empty()) {
                    log::debug!("FC params meta: sysid={} general metadata {} (crc {:08x})", t.sysid, uri, crc);
                    return Ok((uri, crc));
                }
            }
        }
        log::debug!("FC params meta: sysid={} did not answer the request for message {}", t.sysid, msg_id);
    }
    log::warn!("FC params meta: sysid={} answered neither COMPONENT_METADATA nor COMPONENT_INFORMATION", t.sysid);
    Err(ERR_OFFLINE.into())
}

/// Plain bytes pass through; xz is recognised by its magic, not by the file name.
pub fn unxz(data: &[u8]) -> Result<Vec<u8>, String> {
    if !data.starts_with(&XZ_MAGIC) {
        return Ok(data.to_vec());
    }
    let mut out = Capped(Vec::new());
    lzma_rs::xz_decompress(&mut std::io::BufReader::new(data), &mut out).map_err(|e| {
        log::warn!("FC params meta: xz data does not decompress: {:?}", e);
        ERR_PARSE.to_string()
    })?;
    Ok(out.0)
}

/// The decompressed size bound of `unxz`, as for a file over MAVFTP.
struct Capped(Vec<u8>);

impl std::io::Write for Capped {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        if self.0.len() + buf.len() > crate::mavlink_proto::ftp::FILE_MAX {
            return Err(std::io::Error::other("decompressed data larger than the file bound"));
        }
        self.0.extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// The parameter file's URI, then its fallback.
pub fn param_uris(general: &str) -> Result<Vec<String>, String> {
    let v: Value = serde_json::from_str(general).map_err(|e| format!("component_general.json: {e}"))?;
    let types = v["metadataTypes"].as_array().ok_or("component_general.json: no metadataTypes")?;
    let t = types
        .iter()
        .find(|t| t["type"].as_u64() == Some(TYPE_PARAMETER))
        .ok_or("component_general.json: no parameter metadata")?;
    Ok(["uri", "uriFallback"].iter().filter_map(|k| t[*k].as_str()).filter(|s| !s.is_empty()).map(str::to_string).collect())
}

#[derive(Deserialize)]
struct File {
    parameters: Vec<Param>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Param {
    name: String,
    #[serde(rename = "type", default)]
    ty: String,
    default: Option<Value>,
    group: Option<String>,
    short_desc: Option<String>,
    long_desc: Option<String>,
    units: Option<String>,
    min: Option<Value>,
    max: Option<Value>,
    increment: Option<Value>,
    decimal_places: Option<u32>,
    #[serde(default)]
    reboot_required: bool,
    #[serde(default)]
    read_only: bool,
    values: Option<Vec<Labelled>>,
    bitmask: Option<Vec<Bit>>,
}

#[derive(Deserialize)]
struct Labelled {
    value: Value,
    #[serde(default)]
    description: String,
}

#[derive(Deserialize)]
struct Bit {
    index: u32,
    #[serde(default)]
    description: String,
}

/// Typed numbers for Float / Int32, strings for the other declared types.
fn num(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
}

fn some_text(s: Option<String>) -> Option<String> {
    s.filter(|s| !s.trim().is_empty())
}

/// `parameters.json` (PX4 `Tools/.../jsonout.py`); a name listed twice (board overrides) keeps its first entry.
pub fn parse(text: &str) -> Result<Vec<ParamMeta>, String> {
    let file: File = serde_json::from_str(text).map_err(|e| format!("parameters.json: {e}"))?;
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::with_capacity(file.parameters.len());
    for p in file.parameters {
        if !seen.insert(p.name.clone()) {
            continue;
        }
        let float = p.ty.eq_ignore_ascii_case("float");
        let default = p.default.as_ref().and_then(num).map(|d| {
            if float || d.fract() != 0.0 { ParamValue::Float(d as f32) } else { ParamValue::Int(d as i64) }
        });
        let values = p.values.map(|v| {
            v.into_iter().filter_map(|l| Some(ValueLabel { value: num(&l.value)?, label: l.description })).collect()
        });
        let bitmask = p.bitmask.map(|b| b.into_iter().map(|b| BitLabel { bit: b.index, label: b.description }).collect());
        out.push(ParamMeta {
            name: p.name,
            display_name: some_text(p.short_desc),
            description: some_text(p.long_desc),
            units: some_text(p.units),
            min: p.min.as_ref().and_then(num),
            max: p.max.as_ref().and_then(num),
            default,
            increment: p.increment.as_ref().and_then(num),
            decimals: p.decimal_places,
            values,
            bitmask,
            reboot_required: p.reboot_required,
            read_only: p.read_only,
            group: some_text(p.group),
        });
    }
    if out.is_empty() {
        return Err("parameters.json: no parameters".into());
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PARAMS: &str = r#"{
  "parameters": [
    { "category": "Standard", "default": 1, "group": "Commander", "longDesc": "The default allows to arm with sticks.",
      "name": "COM_ARM_SWISBTN", "rebootRequired": true, "shortDesc": "Arm switch is a momentary button", "type": "Int32",
      "values": [ { "description": "Arm switch", "value": 0 }, { "description": "Momentary button", "value": 1 } ] },
    { "category": "Standard", "default": 3, "group": "Commander", "name": "COM_RC_IN_MODE", "type": "Int32",
      "shortDesc": "RC control input mode", "longDesc": "",
      "bitmask": [ { "description": "RC", "index": 0 }, { "description": "MAVLink", "index": 1 } ] },
    { "category": "Standard", "decimalPlaces": 2, "default": 0.5, "group": "Multicopter Position Control",
      "increment": 0.05, "max": 20.0, "min": 0.1, "name": "MPC_XY_VEL_MAX", "shortDesc": "Maximum horizontal velocity",
      "type": "Float", "units": "m/s" },
    { "category": "System", "default": 0.0, "group": "Sensors", "name": "CAL_ACC0_ID", "readOnly": true,
      "shortDesc": "ID of the Accelerometer", "type": "Float" },
    { "category": "Standard", "default": "2", "group": "Commander", "name": "COM_ARM_SWISBTN", "type": "Int32" }
  ],
  "version": 1
}"#;

    fn find<'a>(v: &'a [ParamMeta], name: &str) -> &'a ParamMeta {
        v.iter().find(|m| m.name == name).unwrap_or_else(|| panic!("{name} missing"))
    }

    #[test]
    fn fields_map_to_the_meta() {
        let v = parse(PARAMS).unwrap();
        assert_eq!(v.len(), 4, "the repeated name is dropped");
        let m = find(&v, "COM_ARM_SWISBTN");
        assert_eq!(m.display_name.as_deref(), Some("Arm switch is a momentary button"));
        assert_eq!(m.description.as_deref(), Some("The default allows to arm with sticks."));
        assert_eq!(m.default, Some(ParamValue::Int(1)), "first entry kept");
        assert!(m.reboot_required);
        let vals: Vec<(f64, &str)> = m.values.as_ref().unwrap().iter().map(|l| (l.value, l.label.as_str())).collect();
        assert_eq!(vals, [(0.0, "Arm switch"), (1.0, "Momentary button")]);
        let m = find(&v, "COM_RC_IN_MODE");
        let bits: Vec<(u32, &str)> = m.bitmask.as_ref().unwrap().iter().map(|b| (b.bit, b.label.as_str())).collect();
        assert_eq!(bits, [(0, "RC"), (1, "MAVLink")]);
        assert_eq!(m.description, None, "an empty longDesc is none");
        let m = find(&v, "MPC_XY_VEL_MAX");
        assert_eq!((m.min, m.max, m.increment, m.decimals), (Some(0.1), Some(20.0), Some(0.05), Some(2)));
        assert_eq!((m.units.as_deref(), m.group.as_deref()), (Some("m/s"), Some("Multicopter Position Control")));
        assert_eq!(m.default, Some(ParamValue::Float(0.5)));
        let m = find(&v, "CAL_ACC0_ID");
        assert!(m.read_only);
        assert_eq!(m.default, Some(ParamValue::Float(0.0)), "a float parameter keeps a float default");
    }

    #[test]
    fn broken_files_are_errors() {
        assert!(parse("{").is_err());
        assert!(parse(r#"{"parameters": [], "version": 1}"#).is_err());
        assert!(parse(r#"{"version": 1}"#).is_err());
    }

    #[test]
    fn general_file_names_the_parameter_uris() {
        let general = r#"{"metadataTypes": [
            {"fileCrc": 1, "type": 4, "uri": "mftp://etc/extras/all_events.json.xz"},
            {"fileCrc": 2, "type": 1, "uri": "mftp://etc/extras/parameters.json.xz",
             "uriFallback": "https://px4-travis.s3.amazonaws.com/Firmware/v1.16.0/px4_fmu-v6x_default/parameters.json.xz"}
        ], "version": 1}"#;
        assert_eq!(
            param_uris(general).unwrap(),
            [
                "mftp://etc/extras/parameters.json.xz",
                "https://px4-travis.s3.amazonaws.com/Firmware/v1.16.0/px4_fmu-v6x_default/parameters.json.xz"
            ]
        );
        assert!(param_uris(r#"{"metadataTypes": [{"type": 4, "uri": "x"}]}"#).is_err());
        assert!(param_uris("[]").is_err());
    }

    #[test]
    fn mftp_uris_become_ftp_paths() {
        assert_eq!(mftp_path("mftp://etc/extras/component_general.json.xz").as_deref(), Some("/etc/extras/component_general.json.xz"));
        assert_eq!(mftp_path("mftp://[;comp=1]/etc/extras/parameters.json.xz").as_deref(), Some("/etc/extras/parameters.json.xz"));
        assert_eq!(mftp_path("https://example.org/p.json"), None);
    }

    #[test]
    fn xz_is_unpacked_by_magic() {
        let mut packed = Vec::new();
        lzma_rs::xz_compress(&mut PARAMS.as_bytes(), &mut packed).unwrap();
        assert!(packed.starts_with(&XZ_MAGIC));
        assert_eq!(unxz(&packed).unwrap(), PARAMS.as_bytes());
        assert_eq!(unxz(b"{}").unwrap(), b"{}");
        let mut broken = packed.clone();
        broken.truncate(packed.len() / 2);
        assert!(unxz(&broken).is_err());
    }

    /// Python `lzma.compress(check=CRC64, preset=9)`, the way PX4's build packs its metadata files.
    #[test]
    fn python_xz_with_crc64_decodes() {
        const PY_XZ: [u8; 124] = [
            0xfd, 0x37, 0x7a, 0x58, 0x5a, 0x00, 0x00, 0x04, 0xe6, 0xd6, 0xb4, 0x46, 0x02, 0x00, 0x21, 0x01, 0x1c, 0x00, 0x00,
            0x00, 0x10, 0xcf, 0x58, 0xcc, 0xe0, 0x00, 0x43, 0x00, 0x3f, 0x5d, 0x00, 0x3d, 0x88, 0x8a, 0x06, 0x54, 0x63, 0x2f,
            0x0f, 0x0f, 0x68, 0x71, 0x26, 0xd9, 0x7b, 0x6b, 0x2f, 0x8b, 0x90, 0xbe, 0xc4, 0x70, 0x0d, 0xf1, 0x4e, 0x6d, 0x56,
            0x8a, 0x21, 0xbb, 0x48, 0x41, 0xa7, 0x99, 0xf1, 0xd6, 0x82, 0xa8, 0x39, 0xea, 0xbd, 0x74, 0x03, 0x77, 0x11, 0xf1,
            0xbe, 0x8f, 0xfe, 0x89, 0xae, 0x8f, 0x2e, 0x95, 0x6a, 0xf2, 0x2e, 0x9d, 0x55, 0xf1, 0xa0, 0x3e, 0xf3, 0x60, 0x00,
            0x00, 0x4b, 0xdc, 0xa0, 0xe9, 0x32, 0x77, 0xd7, 0xcd, 0x00, 0x01, 0x5b, 0x44, 0x3d, 0xb4, 0x78, 0x08, 0x1f, 0xb6,
            0xf3, 0x7d, 0x01, 0x00, 0x00, 0x00, 0x00, 0x04, 0x59, 0x5a,
        ];
        let text = String::from_utf8(unxz(&PY_XZ).unwrap()).unwrap();
        let v = parse(&text).unwrap();
        assert_eq!((v[0].name.as_str(), &v[0].default), ("A", &Some(ParamValue::Int(1))));
    }

    /// Live test against PX4 SITL (`KITE_PX4_SITL_TCP=host:port`, read-only): metadata request, MAVFTP, parse.
    #[test]
    #[ignore]
    fn live_px4_metadata() {
        let Ok(addr) = std::env::var("KITE_PX4_SITL_TCP") else {
            eprintln!("KITE_PX4_SITL_TCP not set — skipped");
            return;
        };
        crate::fc_params::live::run_px4_meta(&addr);
    }
}
