// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// Test-only: a minimal stand-in for the MAVLink handler over plain TCP (SITL), so the parameter helpers run
// against a real autopilot without the app. Routes PARAM_VALUE and FILE_TRANSFER_PROTOCOL like the handler.

use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use ::mavlink::ardupilotmega::MavMessage;

use super::{ardupilot, mav, ParamValue, Progress, Run};
use crate::mavlink_proto::codec::{self, MavSequence};
use crate::mavlink_proto::ftp::FtpFrame;
use crate::mavlink_proto::handler::MavlinkCommand;
use crate::mavlink_proto::mission::MissionGate;
use crate::mavlink_proto::parser::MavParser;
use crate::state::MavTarget;

fn handler(mut sock: TcpStream, cmd_rx: mpsc::Receiver<MavlinkCommand>, sysid_tx: mpsc::Sender<u8>) {
    sock.set_read_timeout(Some(Duration::from_millis(5))).unwrap();
    let header = codec::gcs_header();
    let mut seq = MavSequence::new();
    let mut parser = MavParser::new();
    let mut param_fwd: Option<(u8, mpsc::Sender<MavMessage>)> = None;
    let mut ftp_fwd: Option<(u8, mpsc::Sender<FtpFrame>)> = None;
    let mut meta_fwd: Option<(u8, mpsc::Sender<MavMessage>)> = None;
    let mut fc: Option<u8> = None;
    let mut last_hb = Instant::now() - Duration::from_secs(2);
    let mut buf = [0u8; 4096];
    loop {
        loop {
            match cmd_rx.try_recv() {
                Ok(MavlinkCommand::SendMessage { msg, reply }) => {
                    let frame = codec::serialize_v2(&header, &msg, &mut seq);
                    let _ = reply.send(sock.write_all(&frame).map_err(|e| e.to_string()));
                }
                Ok(MavlinkCommand::RegisterParamReceiver { sysid, tx }) => param_fwd = Some((sysid, tx)),
                Ok(MavlinkCommand::UnregisterParamReceiver) => param_fwd = None,
                Ok(MavlinkCommand::RegisterFtpReceiver { sysid, tx, .. }) => ftp_fwd = Some((sysid, tx)),
                Ok(MavlinkCommand::UnregisterFtpReceiver { .. }) => ftp_fwd = None,
                Ok(MavlinkCommand::RegisterMetadataReceiver { sysid, tx }) => meta_fwd = Some((sysid, tx)),
                Ok(MavlinkCommand::UnregisterMetadataReceiver) => meta_fwd = None,
                Ok(MavlinkCommand::Stop) | Err(mpsc::TryRecvError::Disconnected) => return,
                Ok(_) => {}
                Err(mpsc::TryRecvError::Empty) => break,
            }
        }
        if last_hb.elapsed() >= Duration::from_secs(1) {
            let _ = sock.write_all(&codec::serialize_v2(&header, &codec::gcs_heartbeat(), &mut seq));
            last_hb = Instant::now();
        }
        let n = match sock.read(&mut buf) {
            Ok(0) => return,
            Ok(n) => n,
            Err(_) => 0,
        };
        for f in parser.parse_bytes(&buf[..n]) {
            let sysid = f.header.system_id;
            match f.message {
                MavMessage::HEARTBEAT(_) if fc.is_none() && f.header.component_id == 1 => {
                    fc = Some(sysid);
                    let _ = sysid_tx.send(sysid);
                }
                MavMessage::PARAM_VALUE(_) => {
                    if let Some((s, tx)) = &param_fwd {
                        if *s == sysid {
                            let _ = tx.send(f.message);
                        }
                    }
                }
                MavMessage::FILE_TRANSFER_PROTOCOL(ref d) if d.target_system == codec::GCS_SYSTEM_ID => {
                    if let Some((s, tx)) = &ftp_fwd {
                        if *s == sysid {
                            let _ = tx.send(FtpFrame::decode(&d.payload));
                        }
                    }
                }
                #[allow(deprecated)]
                MavMessage::COMPONENT_METADATA(_) | MavMessage::COMPONENT_INFORMATION(_) => {
                    if let Some((s, tx)) = &meta_fwd {
                        if *s == sysid {
                            let _ = tx.send(f.message);
                        }
                    }
                }
                _ => {}
            }
        }
    }
}

pub fn run(addr: &str) {
    let sock = TcpStream::connect(addr).expect("SITL reachable");
    let (cmd_tx, cmd_rx) = mpsc::channel();
    let (sysid_tx, sysid_rx) = mpsc::channel();
    let th = std::thread::spawn(move || handler(sock, cmd_rx, sysid_tx));
    let sysid = sysid_rx.recv_timeout(Duration::from_secs(10)).expect("autopilot heartbeat");
    let t = MavTarget { cmd_tx: cmd_tx.clone(), sysid, fc_variant: "ArduCopter".into(), mission_gate: MissionGate::default(), link: 1 };

    let started = Instant::now();
    let ftp = ardupilot::read_all(&t, true, &Run::full(), &mut Progress::none()).expect("FTP read");
    println!("LIVE ftp: {} parameters in {:.2} s", ftp.len(), started.elapsed().as_secs_f64());

    let started = Instant::now();
    let list = mav::list_read(&t, false, &Run::full(), &mut Progress::none()).expect("list read");
    println!("LIVE list: {} parameters in {:.2} s", list.len(), started.elapsed().as_secs_f64());
    assert_eq!(ftp.len(), list.len(), "FTP and list read see the same parameter count");
    // Live values (ground pressure, learned offsets) may move between the two reads.
    let mut differ = Vec::new();
    for e in &list {
        let f = ftp.iter().find(|x| x.name == e.name).unwrap_or_else(|| panic!("{} missing in FTP read", e.name));
        assert_eq!(e.kind == super::ParamKind::Float, f.kind == super::ParamKind::Float, "{}: kind", e.name);
        let same = match (&e.value, &f.value) {
            (ParamValue::Float(a), ParamValue::Float(b)) => a == b || (a - b).abs() <= 1e-6 * a.abs().max(1.0),
            (a, b) => a == b,
        };
        if !same {
            differ.push(format!("{}: list {} vs ftp {}", e.name, e.value, f.value));
        }
    }
    println!("LIVE values differing between the reads: {:?}", differ);
    assert!(differ.len() <= 10, "too many differences");
    for name in ["SYSID_THISMAV", "LOG_BITMASK", "BATT_CAPACITY", "WPNAV_SPEED", "ARMING_CHECK"] {
        if let Some(e) = ftp.iter().find(|x| x.name == name) {
            println!("LIVE {} = {} ({:?}, default {:?})", e.name, e.value, e.kind, e.default);
        }
    }

    let names: Vec<String> = ["BATT_CAPACITY", "NOT_A_PARAM_X", "WPNAV_SPEED"].iter().map(|s| s.to_string()).collect();
    let started = Instant::now();
    let got = mav::read_names(&t, false, &names, &Run::names()).expect("read names");
    println!("LIVE names: {:?} in {:.2} s", got.iter().map(|e| (&e.name, e.value.to_string())).collect::<Vec<_>>(), started.elapsed().as_secs_f64());

    let cap = got.iter().find(|e| e.name == "BATT_CAPACITY").expect("BATT_CAPACITY").value.clone();
    let ParamValue::Int(c) = cap else { panic!("BATT_CAPACITY is an integer") };
    let w = mav::write(&t, false, "BATT_CAPACITY", &ParamValue::Int(c + 1)).expect("write");
    println!("LIVE write BATT_CAPACITY {} -> {}", c, w);
    assert_eq!(w, ParamValue::Int(c + 1));
    let back = mav::write(&t, false, "BATT_CAPACITY", &ParamValue::Int(c)).expect("restore");
    assert_eq!(back, ParamValue::Int(c));

    let _ = cmd_tx.send(MavlinkCommand::Stop);
    let _ = th.join();
}

/// Read-only: COMPONENT_METADATA, the general file and the parameter metadata of a PX4 SITL.
pub fn run_px4_meta(addr: &str) {
    let sock = TcpStream::connect(addr).expect("SITL reachable");
    let (cmd_tx, cmd_rx) = mpsc::channel();
    let (sysid_tx, sysid_rx) = mpsc::channel();
    let th = std::thread::spawn(move || handler(sock, cmd_rx, sysid_tx));
    let sysid = sysid_rx.recv_timeout(Duration::from_secs(10)).expect("autopilot heartbeat");
    let t = MavTarget { cmd_tx: cmd_tx.clone(), sysid, fc_variant: "PX4".into(), mission_gate: MissionGate::default(), link: 1 };
    let started = Instant::now();
    let (uri, crc, source, entries) = super::meta::px4::fetch_uncached(t).expect("PX4 metadata");
    let n = |f: fn(&super::meta::ParamMeta) -> bool| entries.iter().filter(|m| f(m)).count();
    println!(
        "LIVE px4 sysid={}: general {} (crc {:08x}), parameters from {}: {} entries ({} described, {} values, {} bitmask, {} reboot) in {:.1} s",
        sysid, uri, crc, source, entries.len(), n(|m| m.description.is_some()), n(|m| m.values.is_some()),
        n(|m| m.bitmask.is_some()), n(|m| m.reboot_required), started.elapsed().as_secs_f64(),
    );
    assert!(entries.len() > 500);
    let _ = cmd_tx.send(MavlinkCommand::Stop);
    let _ = th.join();
}
