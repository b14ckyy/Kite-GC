// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// Shared INAV setting read/write by name (MSP2_COMMON_SETTING / MSP2_COMMON_SET_SETTING), each in the FC's
// native byte width. Runtime only: callers persist with MSP_EEPROM_WRITE when needed.

use crate::msp::{MSP2_COMMON_SETTING, MSP2_COMMON_SET_SETTING};
use crate::scheduler::MspRequester;

/// Read a setting's raw value bytes by name (null-terminated name → value bytes).
pub(crate) fn read_setting(handle: &MspRequester, name: &str) -> Result<Vec<u8>, String> {
    let mut payload = name.as_bytes().to_vec();
    payload.push(0);
    handle.msp_request(MSP2_COMMON_SETTING, &payload)
}

/// Write a setting's raw value bytes by name (runtime only).
pub(crate) fn set_setting(handle: &MspRequester, name: &str, value: &[u8]) -> Result<(), String> {
    let mut payload = name.as_bytes().to_vec();
    payload.push(0);
    payload.extend_from_slice(value);
    handle.msp_request(MSP2_COMMON_SET_SETTING, &payload).map(|_| ())
}

/// Read a setting as an unsigned integer, interpreting the FC's native width (1/2/4 bytes, LE).
/// `Ok(None)` if the setting is absent (older/limited firmware: empty reply); a failed request (timeout,
/// link gone) stays `Err` — a lossy link (MSP over MAVLink) must never turn into a silent default.
pub(crate) fn try_read_uint_setting(handle: &MspRequester, name: &str) -> Result<Option<u64>, String> {
    let b = read_setting(handle, name)?;
    Ok(match b.len() {
        1 => Some(b[0] as u64),
        2 => Some(u16::from_le_bytes([b[0], b[1]]) as u64),
        l if l >= 4 => Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as u64),
        _ => None,
    })
}

/// Read a float setting (IEEE 754, 4 bytes LE). `Ok(None)` when the setting is absent or not 4 bytes wide;
/// a failed request stays `Err`, as in `try_read_uint_setting`.
pub(crate) fn try_read_f32_setting(handle: &MspRequester, name: &str) -> Result<Option<f32>, String> {
    Ok(decode_f32(&read_setting(handle, name)?))
}

fn decode_f32(b: &[u8]) -> Option<f32> {
    <[u8; 4]>::try_from(b).ok().map(f32::from_le_bytes)
}

/// Write an unsigned integer to a setting at the FC's native width: read it once to learn the width,
/// then write the value truncated to that width. Errors if the setting can't be read (unknown name).
pub(crate) fn set_uint_setting(handle: &MspRequester, name: &str, value: u64) -> Result<(), String> {
    let width = read_setting(handle, name)?.len().clamp(1, 8);
    let bytes = value.to_le_bytes();
    set_setting(handle, name, &bytes[..width])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn float_setting_decodes_le_ieee754() {
        assert_eq!(decode_f32(&1500.0f32.to_le_bytes()), Some(1500.0));
        assert_eq!(decode_f32(&[0x00, 0x80, 0xbb, 0x44]), Some(1500.0));
    }

    #[test]
    fn float_setting_needs_exactly_four_bytes() {
        assert_eq!(decode_f32(&[]), None);
        assert_eq!(decode_f32(&[0xdc, 0x05]), None);
        assert_eq!(decode_f32(&[0, 0, 0, 0, 0]), None);
    }
}
