// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// INAV settings of the mission turn preview, read by name on demand: as few as the firmware's turn model needs
// (slow links). Dev-Docs active/MISSION_TURN_PREVIEW.md.

use serde::Serialize;
use tauri::{AppHandle, Manager};

use crate::commands::fc_settings::{try_read_f32_setting, try_read_uint_setting};
use crate::scheduler::MspRequester;
use crate::state::{with_msp_blocking, AppState};

const TURN_MODE_COORD_FLYOVER: u8 = 2;
const TURN_SMOOTHING_OFF: u8 = 0;

/// `None`: the FC does not know the setting, or the model does not need it.
#[derive(Serialize, Clone, Default)]
pub struct InavTurnSettings {
    /// `nav_fw_bank_angle`, degrees.
    pub bank_angle_deg: Option<u8>,
    /// `fw_reference_airspeed`, cm/s (a float setting).
    pub reference_airspeed_cms: Option<f32>,
    /// `nav_fw_wp_turn_mode` (INAV 10+): 0 DIRECT, 1 COORD_FLYBY, 2 COORD_FLYOVER, 3 COORD_FLYINTO.
    pub wp_turn_mode: Option<u8>,
    /// `nav_fw_wp_tracking_accuracy`: INAV 10 metres, read for COORD_FLYOVER only; before 10 only > 0 = on is used.
    pub wp_tracking_accuracy: Option<u8>,
    /// `nav_fw_wp_turn_smoothing` (before INAV 10): 0 OFF, 1 ON, 2 ON-CUT.
    pub wp_turn_smoothing: Option<u8>,
    /// `nav_fw_loiter_radius`, cm; read with turn smoothing on only.
    pub loiter_radius_cm: Option<u16>,
}

/// Direct MSP or the MSP-over-MAVLink tunnel. A failed request is an error, an absent setting `None`.
#[tauri::command]
pub async fn inav_turn_settings(app: AppHandle) -> Result<InavTurnSettings, String> {
    with_msp_blocking(&app, |app, handle| read(&app.state::<AppState>(), handle)).await
}

fn read(state: &AppState, handle: &MspRequester) -> Result<InavTurnSettings, String> {
    let inav10 = state
        .active_fc_info()
        .and_then(|fc| fc.features)
        .map(|f| f.version.major >= 10)
        .unwrap_or(false);
    let u8_setting = |name: &str| try_read_uint_setting(handle, name).map(|v| v.map(|v| v as u8));

    let mut s = InavTurnSettings {
        bank_angle_deg: u8_setting("nav_fw_bank_angle")?,
        reference_airspeed_cms: try_read_f32_setting(handle, "fw_reference_airspeed")?,
        ..Default::default()
    };
    if inav10 {
        s.wp_turn_mode = u8_setting("nav_fw_wp_turn_mode")?;
        if s.wp_turn_mode == Some(TURN_MODE_COORD_FLYOVER) {
            s.wp_tracking_accuracy = u8_setting("nav_fw_wp_tracking_accuracy")?;
        }
    }
    // No turn mode: the model is the turn smoothing of INAV 7-9.
    if s.wp_turn_mode.is_none() {
        s.wp_turn_smoothing = u8_setting("nav_fw_wp_turn_smoothing")?;
        s.wp_tracking_accuracy = u8_setting("nav_fw_wp_tracking_accuracy")?;
        if s.wp_turn_smoothing.is_some_and(|v| v != TURN_SMOOTHING_OFF) {
            s.loiter_radius_cm = try_read_uint_setting(handle, "nav_fw_loiter_radius")?.map(|v| v as u16);
        }
    }
    Ok(s)
}
