// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// Listen-only connection mode for forwarded telemetry (SmartPort, CRSF, LTM, MAVLink): the format is
// auto-detected and decoded into the unified telemetry events. Never transmits on the transport.
// Design: Dev-Docs `active/RADIO_TELEMETRY.md`.

pub mod capture;
pub mod decoders;
pub mod detector;
pub mod handler;
pub mod msp_probe;

pub use handler::{start, PassiveHandle};
