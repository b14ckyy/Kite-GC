// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// INAV reads of the FC Config Status tab. `fc_status_inav` is the live set for the MSP-over-MAVLink tunnel (a direct
// link has it from the telemetry poll); `fc_status_inav_config` is read once when the tab opens, on either link.

use serde::Serialize;
use tauri::AppHandle;

use crate::commands::rc::{parse_mode_ranges, ModeRange};
use crate::msp::{
    MSP2_BLACKBOX_CONFIG, MSPV2_INAV_ANALOG, MSPV2_INAV_STATUS, MSP_BOXIDS, MSP_DATAFLASH_SUMMARY, MSP_FEATURE,
    MSP_MODE_RANGES, MSP_RAW_GPS, MSP_SDCARD_SUMMARY, MSP_SENSOR_STATUS,
};
use crate::scheduler::MspRequester;
use crate::state::with_msp_blocking;

/// INAV `features_e` FEATURE_BLACKBOX.
const FEATURE_BLACKBOX: u32 = 1 << 19;
const MSP2_COMMON_SERIAL_CONFIG: u16 = 0x1009;

/// `ok` with the decoded reply, `unsupported` for an MSP error reply or a short payload, `failed` when no
/// reply came (the tab keeps the last value then).
#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Part<T> {
    Ok(T),
    Unsupported,
    Failed,
}

#[derive(Debug, Serialize, PartialEq)]
pub struct InavCoreStatus {
    pub cycle_time_us: u16,
    pub i2c_errors: u16,
    /// Percent.
    pub cpu_load: u16,
    pub arming_flags: u32,
    /// activeModes bitset as sent, indexed in MSP_BOXIDS order.
    pub active_modes: Vec<u8>,
}

/// `hardwareSensorStatus_e` per sensor: 0 none, 1 ok, 2 unavailable, 3 unhealthy.
#[derive(Debug, Serialize, PartialEq)]
pub struct InavSensors {
    pub gyro: u8,
    pub acc: u8,
    pub mag: u8,
    pub baro: u8,
    pub gps: u8,
    pub rangefinder: u8,
    pub pitot: u8,
    pub opflow: u8,
}

#[derive(Debug, Serialize, PartialEq)]
pub struct InavBattery {
    pub voltage: f64,
    pub current: f64,
}

#[derive(Debug, Serialize, PartialEq)]
pub struct InavGps {
    /// 0 none, 1 2D, 2 3D (the unified fix scale).
    pub fix_type: u8,
    pub num_sat: u8,
    pub hdop: Option<f64>,
}

#[derive(Debug, Serialize, PartialEq)]
pub struct InavBlackbox {
    /// Compiled into the firmware.
    pub supported: bool,
    /// FEATURE_BLACKBOX set.
    pub enabled: bool,
    /// `BlackboxDevice`: 0 serial, 1 flash, 2 SD card, 3 file (SITL).
    pub device: u8,
}

#[derive(Debug, Serialize, PartialEq)]
pub struct InavFlash {
    pub ready: bool,
    /// Bytes; 0 = no flash chip in this build.
    pub total: u32,
    pub used: u32,
}

#[derive(Debug, Serialize, PartialEq)]
pub struct InavSd {
    pub supported: bool,
    /// 0 not present, 1 fatal, 2 card init, 3 filesystem init, 4 ready.
    pub state: u8,
    pub free_kb: u32,
    pub total_kb: u32,
}

/// One available port of MSP2_COMMON_SERIAL_CONFIG. Baud fields are `baudRates[]` indices (0 = auto).
#[derive(Debug, Serialize, PartialEq)]
pub struct InavSerialPort {
    /// `serialPortIdentifier_e`: 0..7 UART1..8, 20 USB VCP, 30 / 31 soft serial 1 / 2.
    pub id: u8,
    /// `serialPortFunction_e` bits.
    pub functions: u32,
    pub msp_baud: u8,
    pub gps_baud: u8,
    pub telemetry_baud: u8,
    pub peripheral_baud: u8,
}

#[derive(Debug, Serialize)]
pub struct InavLiveReply {
    pub status: InavCoreStatus,
    pub sensors: Part<InavSensors>,
    pub battery: Part<InavBattery>,
    pub gps: Part<InavGps>,
}

#[derive(Debug, Serialize)]
pub struct InavConfigReply {
    pub blackbox: Part<InavBlackbox>,
    pub flash: Part<InavFlash>,
    pub sd: Part<InavSd>,
    pub serial: Part<Vec<InavSerialPort>>,
    pub modes: Part<Vec<ModeRange>>,
    /// `None` = not asked for (a direct link resolves the active modes in the scheduler).
    pub box_ids: Option<Part<Vec<u8>>>,
}

fn u16_at(b: &[u8], i: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(i..i + 2)?.try_into().ok()?))
}

fn i16_at(b: &[u8], i: usize) -> Option<i16> {
    Some(i16::from_le_bytes(b.get(i..i + 2)?.try_into().ok()?))
}

fn u32_at(b: &[u8], i: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?))
}

/// MSP2_INAV_STATUS: cycleTime u16, i2cErrors u16, sensorStatus u16, cpuLoad u16, profiles u8, armingFlags u32,
/// activeModes bitset, mixerProfile u8.
fn decode_core(b: &[u8]) -> Option<InavCoreStatus> {
    Some(InavCoreStatus {
        cycle_time_us: u16_at(b, 0)?,
        i2c_errors: u16_at(b, 2)?,
        cpu_load: u16_at(b, 6)?,
        arming_flags: u32_at(b, 9)?,
        active_modes: if b.len() >= 15 { b[13..b.len() - 1].to_vec() } else { Vec::new() },
    })
}

/// MSP_SENSOR_STATUS: overall health, then gyro, acc, mag, baro, gps, rangefinder, pitot, opflow.
fn decode_sensors(b: &[u8]) -> Option<InavSensors> {
    let s = b.get(..9)?;
    Some(InavSensors {
        gyro: s[1],
        acc: s[2],
        mag: s[3],
        baro: s[4],
        gps: s[5],
        rangefinder: s[6],
        pitot: s[7],
        opflow: s[8],
    })
}

/// MSP2_INAV_ANALOG: flags u8, vbat u16 (0.01 V), amperage i16 (0.01 A), ….
fn decode_battery(b: &[u8]) -> Option<InavBattery> {
    Some(InavBattery {
        voltage: u16_at(b, 1)? as f64 / 100.0,
        current: i16_at(b, 3)? as f64 / 100.0,
    })
}

/// MSP_RAW_GPS: fix u8, sats u8, lat, lon, alt, speed, course, hdop u16 (× 100) at byte 16.
fn decode_gps(b: &[u8]) -> Option<InavGps> {
    Some(InavGps {
        fix_type: *b.first()?,
        num_sat: *b.get(1)?,
        hdop: u16_at(b, 16).map(|h| h as f64 / 100.0),
    })
}

/// MSP_DATAFLASH_SUMMARY: ready u8, sectors u32, totalSize u32, used u32.
fn decode_flash(b: &[u8]) -> Option<InavFlash> {
    Some(InavFlash { ready: *b.first()? & 1 != 0, total: u32_at(b, 5)?, used: u32_at(b, 9)? })
}

/// MSP_SDCARD_SUMMARY: flags u8 (bit 0 supported), state u8, lastError u8, free kB u32, total kB u32.
fn decode_sd(b: &[u8]) -> Option<InavSd> {
    Some(InavSd {
        supported: *b.first()? & 1 != 0,
        state: *b.get(1)?,
        free_kb: u32_at(b, 3)?,
        total_kb: u32_at(b, 7)?,
    })
}

fn decode_blackbox(feature: &[u8], config: &[u8]) -> Option<InavBlackbox> {
    Some(InavBlackbox {
        supported: *config.first()? != 0,
        enabled: u32_at(feature, 0)? & FEATURE_BLACKBOX != 0,
        device: *config.get(1)?,
    })
}

/// MSP2_COMMON_SERIAL_CONFIG: per available port identifier u8, functionMask u32, then the msp / gps /
/// telemetry / peripheral baud indices (9 bytes).
fn decode_serial(b: &[u8]) -> Option<Vec<InavSerialPort>> {
    if !b.len().is_multiple_of(9) {
        return None;
    }
    Some(
        b.chunks_exact(9)
            .map(|c| InavSerialPort {
                id: c[0],
                functions: u32::from_le_bytes([c[1], c[2], c[3], c[4]]),
                msp_baud: c[5],
                gps_baud: c[6],
                telemetry_baud: c[7],
                peripheral_baud: c[8],
            })
            .collect(),
    )
}

fn decode_modes(b: &[u8]) -> Option<Vec<ModeRange>> {
    b.len().is_multiple_of(4).then(|| parse_mode_ranges(b))
}

fn decode_box_ids(b: &[u8]) -> Option<Vec<u8>> {
    Some(b.to_vec())
}

/// One request after the other; after the first one without a reply the rest are not sent (a stalled link
/// would otherwise hold the MSP transaction for one timeout per request).
struct Reader<'a> {
    msp: &'a MspRequester,
    dead: bool,
}

impl Reader<'_> {
    fn raw(&mut self, code: u16) -> Part<Vec<u8>> {
        if self.dead {
            return Part::Failed;
        }
        match self.msp.msp_request_checked(code, &[]) {
            Ok(r) if r.error => Part::Unsupported,
            Ok(r) => Part::Ok(r.payload),
            Err(e) => {
                log::debug!("FC status: MSP 0x{code:04X} not answered: {e}");
                self.dead = true;
                Part::Failed
            }
        }
    }

    fn part<T>(&mut self, code: u16, decode: fn(&[u8]) -> Option<T>) -> Part<T> {
        match self.raw(code) {
            Part::Ok(b) => decode(&b).map_or(Part::Unsupported, Part::Ok),
            Part::Unsupported => Part::Unsupported,
            Part::Failed => Part::Failed,
        }
    }
}

fn read_live(msp: &MspRequester) -> Result<InavLiveReply, String> {
    // Debug level: a stalled link fails this once per poll.
    let core = msp
        .msp_request_checked(MSPV2_INAV_STATUS, &[])
        .inspect_err(|e| log::debug!("FC status: no INAV status: {e}"))?;
    let status = (!core.error).then(|| decode_core(&core.payload)).flatten().ok_or("unsupported")?;
    let mut r = Reader { msp, dead: false };
    let sensors = r.part(MSP_SENSOR_STATUS, decode_sensors);
    let battery = r.part(MSPV2_INAV_ANALOG, decode_battery);
    let gps = r.part(MSP_RAW_GPS, decode_gps);
    Ok(InavLiveReply { status, sensors, battery, gps })
}

fn read_config(msp: &MspRequester, box_ids: bool) -> InavConfigReply {
    let mut r = Reader { msp, dead: false };
    let blackbox = match (r.raw(MSP_FEATURE), r.raw(MSP2_BLACKBOX_CONFIG)) {
        (Part::Ok(f), Part::Ok(c)) => decode_blackbox(&f, &c).map_or(Part::Unsupported, Part::Ok),
        (Part::Failed, _) | (_, Part::Failed) => Part::Failed,
        _ => Part::Unsupported,
    };
    let flash = r.part(MSP_DATAFLASH_SUMMARY, decode_flash);
    let sd = r.part(MSP_SDCARD_SUMMARY, decode_sd);
    let serial = r.part(MSP2_COMMON_SERIAL_CONFIG, decode_serial);
    let modes = r.part(MSP_MODE_RANGES, decode_modes);
    let box_ids = box_ids.then(|| r.part(MSP_BOXIDS, decode_box_ids));
    InavConfigReply { blackbox, flash, sd, serial, modes, box_ids }
}

/// Live status over the tunnel. Errors when the core status gets no reply (`Scheduler request timeout`, …) or the
/// FC does not know it (`unsupported`).
#[tauri::command]
pub async fn fc_status_inav(app: AppHandle) -> Result<InavLiveReply, String> {
    with_msp_blocking(&app, |_, msp| read_live(msp)).await
}

/// Logging setup, storage, serial ports and mode ranges (+ the box ids where asked); up to 8 requests.
#[tauri::command]
pub async fn fc_status_inav_config(app: AppHandle, box_ids: bool) -> Result<InavConfigReply, String> {
    with_msp_blocking(&app, move |_, msp| Ok(read_config(msp, box_ids))).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn core_status_reads_cycle_i2c_load_flags_and_modes() {
        let mut p = Vec::new();
        p.extend_from_slice(&1000u16.to_le_bytes()); // cycle time
        p.extend_from_slice(&7u16.to_le_bytes()); // i2c errors
        p.extend_from_slice(&0x000Fu16.to_le_bytes()); // sensor bits
        p.extend_from_slice(&23u16.to_le_bytes()); // cpu load
        p.push(0x10); // profiles
        p.extend_from_slice(&((1u32 << 14) | (1 << 19)).to_le_bytes());
        p.extend_from_slice(&[0x05, 0, 0, 0, 0]); // box bitmask + mixer profile
        assert_eq!(
            decode_core(&p),
            Some(InavCoreStatus {
                cycle_time_us: 1000,
                i2c_errors: 7,
                cpu_load: 23,
                arming_flags: (1 << 14) | (1 << 19),
                active_modes: vec![0x05, 0, 0, 0],
            })
        );
        assert_eq!(decode_core(&p[..12]), None);
    }

    #[test]
    fn gps_hdop_is_optional() {
        let mut p = vec![2u8, 11];
        p.extend_from_slice(&[0; 14]);
        assert_eq!(decode_gps(&p), Some(InavGps { fix_type: 2, num_sat: 11, hdop: None }));
        p.extend_from_slice(&135u16.to_le_bytes());
        assert_eq!(decode_gps(&p).and_then(|g| g.hdop), Some(1.35));
    }

    #[test]
    fn battery_current_is_signed() {
        let p = [0x40, 0x8C, 0x04, 0xF6, 0xFF];
        assert_eq!(decode_battery(&p), Some(InavBattery { voltage: 11.64, current: -0.1 }));
    }

    #[test]
    fn storage_summaries() {
        let mut f = vec![1u8];
        f.extend_from_slice(&512u32.to_le_bytes());
        f.extend_from_slice(&16_777_216u32.to_le_bytes());
        f.extend_from_slice(&1_048_576u32.to_le_bytes());
        assert_eq!(decode_flash(&f), Some(InavFlash { ready: true, total: 16_777_216, used: 1_048_576 }));

        let mut s = vec![1u8, 4, 0];
        s.extend_from_slice(&1000u32.to_le_bytes());
        s.extend_from_slice(&4000u32.to_le_bytes());
        assert_eq!(decode_sd(&s), Some(InavSd { supported: true, state: 4, free_kb: 1000, total_kb: 4000 }));
        assert_eq!(decode_sd(&s[..10]), None);
    }

    #[test]
    fn blackbox_enabled_comes_from_the_feature_mask() {
        let config = [1u8, 2, 1, 0, 2, 0];
        assert_eq!(
            decode_blackbox(&FEATURE_BLACKBOX.to_le_bytes(), &config),
            Some(InavBlackbox { supported: true, enabled: true, device: 2 })
        );
        assert_eq!(decode_blackbox(&0u32.to_le_bytes(), &config).map(|b| b.enabled), Some(false));
    }

    #[test]
    fn serial_config_is_nine_bytes_per_port() {
        let mut b = vec![20u8];
        b.extend_from_slice(&1u32.to_le_bytes()); // MSP on USB
        b.extend_from_slice(&[8, 0, 0, 0]);
        b.push(1);
        b.extend_from_slice(&(2u32 | 1 << 7).to_le_bytes()); // GPS + blackbox on UART2
        b.extend_from_slice(&[8, 7, 0, 8]);
        let ports = decode_serial(&b).unwrap();
        assert_eq!(ports.len(), 2);
        assert_eq!(ports[1], InavSerialPort { id: 1, functions: 0x82, msp_baud: 8, gps_baud: 7, telemetry_baud: 0, peripheral_baud: 8 });
        assert_eq!(decode_serial(&b[..10]), None);
    }

    #[test]
    fn mode_ranges_keep_only_used_slots() {
        let b = [0u8, 0, 0, 0, 10, 2, 32, 48];
        let modes = decode_modes(&b).unwrap();
        assert_eq!(modes.len(), 1);
        assert_eq!((modes[0].permanent_id, modes[0].channel, modes[0].range_min, modes[0].range_max), (10, 7, 1700, 2100));
        assert!(decode_modes(&b[..3]).is_none());
    }

    #[test]
    fn parts_serialise_as_tagged_values() {
        let ok: Part<InavGps> = Part::Ok(InavGps { fix_type: 2, num_sat: 9, hdop: Some(0.9) });
        assert_eq!(serde_json::to_value(&ok).unwrap()["ok"]["num_sat"], 9);
        assert_eq!(serde_json::to_value(Part::<InavGps>::Failed).unwrap(), "failed");
        assert_eq!(serde_json::to_value(Part::<InavGps>::Unsupported).unwrap(), "unsupported");
    }
}
