// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// INAV MSP handshake — identity, version gate, feature set, craft info and home.
// Shared by the serial/network MSP connect path and the MSP-over-MAVLink tunnel (INAV 10.0+). Runs
// on a blocking `Transport` before any scheduler owns it.

use crate::transport::Transport;

use super::features::is_version_supported;
use super::{
    FcInfo, FeatureSet, InavVersion, MspMessage, MSP2_BLACKBOX_CONFIG, MSP_API_VERSION, MSP_BOARD_INFO,
    MSP_FC_VARIANT, MSP_FC_VERSION, MSP_FEATURE, MSP_NAME, MSP_UID, MSP_WP, MSPV2_INAV_MIXER,
};

/// INAV `features_e` FEATURE_BLACKBOX.
const FEATURE_BLACKBOX: u32 = 1 << 19;

/// INAV's RTH home from `MSP_WP #0` (deg / deg / m).
#[derive(Debug, Clone, Copy)]
pub struct HomeFix {
    pub lat: f64,
    pub lon: f64,
    pub alt: f64,
}

/// `MSP_WP #0` reply to INAV's home (deg·1e7, alt cm). INAV zeroes lat / lon without a home, so
/// lat == lon == 0 or a short reply = none.
pub fn parse_home(p: &[u8]) -> Option<HomeFix> {
    if p.len() < 14 {
        return None;
    }
    let lat_e7 = i32::from_le_bytes([p[2], p[3], p[4], p[5]]);
    let lon_e7 = i32::from_le_bytes([p[6], p[7], p[8], p[9]]);
    let alt_cm = i32::from_le_bytes([p[10], p[11], p[12], p[13]]);
    (lat_e7 != 0 || lon_e7 != 0).then(|| HomeFix {
        lat: lat_e7 as f64 / 1e7,
        lon: lon_e7 as f64 / 1e7,
        alt: alt_cm as f64 / 100.0,
    })
}

/// `MSP_FEATURE` mask + `MSP2_BLACKBOX_CONFIG` to "logs on board": compiled in and FEATURE_BLACKBOX set.
/// The device byte decides nothing: INAV has no NONE device, 0 is SERIAL. `None` = short reply.
fn blackbox_available(feature: &[u8], config: &[u8]) -> Option<bool> {
    let mask = u32::from_le_bytes(feature.get(..4)?.try_into().ok()?);
    Some(*config.first()? != 0 && mask & FEATURE_BLACKBOX != 0)
}

/// Result of a successful INAV handshake.
pub struct MspHandshake {
    pub fc_info: FcInfo,
    /// Home set on the FC, `None` when unset (lat == lon == 0) or not answered.
    pub home: Option<HomeFix>,
}

/// Requests `run` sends, the total of its progress. The `request_calls_match_steps` test counts the
/// `request` call sites against it.
const STEPS: u32 = 10;

/// Reports (done, STEPS) to the caller; `done` never passes STEPS.
struct Progress<'a> {
    done: u32,
    report: &'a mut dyn FnMut(u32, u32),
}

impl Progress<'_> {
    fn step(&mut self) {
        self.done = (self.done + 1).min(STEPS);
        (self.report)(self.done, STEPS);
    }

    fn finish(&mut self) {
        if self.done < STEPS {
            self.done = STEPS;
            (self.report)(STEPS, STEPS);
        }
    }
}

/// One request with up to `attempts` tries (whole-request retry), counted as one progress step once it
/// is answered or given up. `attempts == 1` is exactly one `msp_request`, error text unchanged. A lost
/// transport is never retried.
fn request(
    transport: &mut dyn Transport,
    code: u16,
    payload: &[u8],
    attempts: u32,
    progress: &mut Progress,
) -> Result<MspMessage, String> {
    let attempts = attempts.max(1);
    let mut attempt = 1;
    let result = loop {
        match transport.msp_request(code, payload) {
            Ok(msg) => break Ok(msg),
            Err(e) if attempt >= attempts || transport.is_connection_lost() => break Err(e),
            Err(e) => {
                log::debug!("MSP handshake: 0x{:04X} attempt {}/{} failed ({}) — retrying", code, attempt, attempts, e);
                attempt += 1;
            }
        }
    };
    progress.step();
    result
}

/// Run the INAV MSP handshake (identity, version gate + features, mixer, name, UID, blackbox, home).
/// `attempts` per request: 2 over the MAVLink tunnel (a lost chunk = no reply). Only identity fails it.
/// `progress` gets (done, total) at the start and after every request; on success it ends at the total.
pub fn run(
    transport: &mut dyn Transport,
    attempts: u32,
    progress: &mut dyn FnMut(u32, u32),
) -> Result<MspHandshake, String> {
    let mut fc_info = FcInfo::default();
    progress(0, STEPS);
    let progress = &mut Progress { done: 0, report: progress };

    // 1) MSP_API_VERSION → [mspProtocol, apiVersionMajor, apiVersionMinor]
    let resp = request(transport, MSP_API_VERSION, &[], attempts, progress)?;
    if resp.payload.len() >= 3 {
        fc_info.msp_protocol = resp.payload[0];
        fc_info.api_version = format!("{}.{}", resp.payload[1], resp.payload[2]);
    }

    // 2) MSP_FC_VARIANT → 4-byte identifier string (e.g. "INAV")
    let resp = request(transport, MSP_FC_VARIANT, &[], attempts, progress)?;
    fc_info.fc_variant = String::from_utf8_lossy(&resp.payload).trim().to_string();

    // 3) MSP_FC_VERSION → [major, minor, patch]
    let resp = request(transport, MSP_FC_VERSION, &[], attempts, progress)?;
    if resp.payload.len() >= 3 {
        fc_info.fc_version = format!(
            "{}.{}.{}",
            resp.payload[0], resp.payload[1], resp.payload[2]
        );
    }

    // 4) MSP_BOARD_INFO → board identifier (4 bytes) + hw revision (u16 LE)
    let resp = request(transport, MSP_BOARD_INFO, &[], attempts, progress)?;
    if resp.payload.len() >= 4 {
        fc_info.board_id = String::from_utf8_lossy(&resp.payload[..4])
            .trim()
            .to_string();
    }
    if resp.payload.len() >= 6 {
        fc_info.hardware_revision =
            (resp.payload[4] as u16) | ((resp.payload[5] as u16) << 8);
    }

    if fc_info.fc_variant != "INAV" {
        return Err(format!(
            "Unsupported firmware variant: '{}'. Only INAV is currently supported.",
            fc_info.fc_variant
        ));
    }

    let version = InavVersion::parse(&fc_info.fc_version).ok_or_else(|| {
        format!("Cannot parse firmware version: '{}'", fc_info.fc_version)
    })?;

    if !is_version_supported(version) {
        return Err(format!(
            "INAV {} is not supported. Minimum required version is 7.0.0.",
            version
        ));
    }

    let feature_set = FeatureSet::for_version(version);
    log::info!(
        "Feature gates for INAV {}: autoland={}, geozones={}, msp_rc={}, aux_rc={}",
        version,
        feature_set.autoland_config,
        feature_set.geozones,
        feature_set.msp_rc,
        feature_set.aux_rc
    );
    fc_info.features = Some(feature_set);

    // 5) MSP2_INAV_MIXER → platform type and mixer preset
    match request(transport, MSPV2_INAV_MIXER, &[], attempts, progress) {
        Ok(resp) => {
            if resp.payload.len() >= 7 {
                fc_info.platform_type = resp.payload[3];
                fc_info.mixer_preset =
                    (resp.payload[5] as i16) | ((resp.payload[6] as i16) << 8);
            }
        }
        Err(e) => {
            log::warn!("Failed to query mixer config: {}", e);
        }
    }

    // 6) MSP_NAME → craft name configured in the FC
    match request(transport, MSP_NAME, &[], attempts, progress) {
        Ok(resp) => {
            fc_info.craft_name = String::from_utf8_lossy(&resp.payload).trim().to_string();
        }
        Err(e) => {
            log::warn!("Failed to query craft name: {}", e);
        }
    }

    // 6b) MSP_UID → the MCU's 96-bit unique id (three little-endian u32 words), rendered as 24 hex
    // chars. Reconnect identity for the platform-type override, stored per flight, first key of the
    // flight → library vehicle link. INAV SITL's constant id is no hardware id (`hardware_uid`).
    match request(transport, MSP_UID, &[], attempts, progress) {
        Ok(resp) if resp.payload.len() >= 12 => {
            let raw: String = resp.payload[..12].iter().map(|b| format!("{:02X}", b)).collect();
            fc_info.fc_uid = super::types::hardware_uid(&raw);
            if fc_info.fc_uid.is_none() {
                log::info!("MSP_UID {} is a synthetic id (all-zero or the INAV SITL constant) — no hardware id", raw);
            }
        }
        Ok(_) => log::warn!("MSP_UID: short reply"),
        Err(e) => log::warn!("Failed to query MSP_UID: {}", e),
    }

    // 6c) Blackbox state. Seeds the vehicle library's "blackbox available" flag when the craft is saved
    // from the UAV Info panel.
    match request(transport, MSP_FEATURE, &[], attempts, progress)
        .and_then(|f| request(transport, MSP2_BLACKBOX_CONFIG, &[], attempts, progress).map(|c| (f, c)))
    {
        Ok((f, c)) => match blackbox_available(&f.payload, &c.payload) {
            Some(on) => fc_info.blackbox = Some(on),
            None => log::debug!("MSP_FEATURE / MSP2_BLACKBOX_CONFIG: short reply"),
        },
        Err(e) => log::debug!("Blackbox state not answered: {}", e),
    }

    // 7) Home, read once so a mid-flight connect recovers it.
    let mut home = None;
    match request(transport, MSP_WP, &[0], attempts, progress) {
        Ok(resp) if resp.payload.len() >= 14 => {
            home = parse_home(&resp.payload);
            match home {
                Some(fix) => log::info!("Home from FC (MSP_WP 0): {:.7}, {:.7}", fix.lat, fix.lon),
                None => log::info!("MSP_WP(0): no home set on FC yet"),
            }
        }
        Ok(_) => log::warn!("MSP_WP(0) home response too short"),
        Err(e) => log::warn!("Failed to query home (MSP_WP 0): {}", e),
    }

    let transport_desc = transport.description();
    log::info!(
        "Connected to {} {} v{} via {} (board: {}, API: {}, platform: {})",
        fc_info.fc_variant,
        fc_info.fc_version,
        fc_info.api_version,
        transport_desc,
        fc_info.board_id,
        fc_info.api_version,
        fc_info.platform_type,
    );

    progress.finish();
    Ok(MspHandshake { fc_info, home })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_calls_match_steps() {
        let src = include_str!("handshake.rs");
        let body = src.split_once("#[cfg(test)]").map_or(src, |(code, _)| code);
        assert_eq!(body.matches("request(transport, ").count() as u32, STEPS);
    }

    #[test]
    fn progress_stays_within_the_total_and_ends_on_it() {
        let mut seen = Vec::new();
        let mut report = |done: u32, total: u32| seen.push((done, total));
        let mut p = Progress { done: 0, report: &mut report };
        for _ in 0..STEPS + 2 {
            p.step();
        }
        p.finish();
        assert!(seen.iter().all(|&(done, total)| total == STEPS && done <= total));
        assert_eq!(seen.last(), Some(&(STEPS, STEPS)));

        seen.clear();
        let mut report = |done: u32, total: u32| seen.push((done, total));
        let mut p = Progress { done: 0, report: &mut report };
        p.step();
        p.finish();
        assert_eq!(seen, vec![(1, STEPS), (STEPS, STEPS)]);
    }

    const ON: [u8; 4] = FEATURE_BLACKBOX.to_le_bytes();
    const OFF: [u8; 4] = [0xFF, 0xFF, 0xF7, 0xFF]; // every bit but 19

    fn config(supported: u8, device: u8) -> Vec<u8> {
        vec![supported, device, 1, 0, 1, 0, 0, 0, 0, 0]
    }

    #[test]
    fn blackbox_needs_support_and_the_feature() {
        assert_eq!(blackbox_available(&ON, &config(1, 1)), Some(true));
        assert_eq!(blackbox_available(&OFF, &config(1, 1)), Some(false));
        assert_eq!(blackbox_available(&ON, &config(0, 0)), Some(false));
        assert_eq!(blackbox_available(&[0; 4], &config(0, 0)), Some(false));
    }

    #[test]
    fn every_device_counts_serial_included() {
        for device in 0..=3 {
            assert_eq!(blackbox_available(&ON, &config(1, device)), Some(true), "device {device}");
        }
    }

    #[test]
    fn short_replies_are_unknown() {
        assert_eq!(blackbox_available(&ON[..3], &config(1, 1)), None);
        assert_eq!(blackbox_available(&[], &config(1, 1)), None);
        assert_eq!(blackbox_available(&ON, &[]), None);
    }
}
