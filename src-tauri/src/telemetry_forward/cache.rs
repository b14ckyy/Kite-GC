// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

//! Latest-values cache the relay tap (`mod.rs`) fills from the unified `telemetry-*` events; encoders build
//! each frame set from a snapshot of it.

use super::mode::SourceIdentity;
use crate::flightmode::FlightModeState;
use crate::scheduler::telemetry::{
    AirspeedData, AltitudeData, AnalogData, AttitudeData, GpsData, StatusData,
};

/// Which unified telemetry type just updated — drives encoders that emit per source frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TelemKind {
    Attitude,
    Gps,
    Altitude,
    Analog,
    Status,
    Airspeed,
    FlightMode,
}

/// Most recent value of each unified telemetry type. `None` until first seen.
#[derive(Debug, Clone, Default)]
pub struct TelemetryCache {
    pub attitude: Option<AttitudeData>,
    pub gps: Option<GpsData>,
    pub altitude: Option<AltitudeData>,
    pub analog: Option<AnalogData>,
    pub status: Option<StatusData>,
    pub airspeed: Option<AirspeedData>,
    pub flight_mode: Option<FlightModeState>,
    /// Set on each dispatch snapshot from the active link; the shared cache keeps the default.
    pub source: SourceIdentity,
}
