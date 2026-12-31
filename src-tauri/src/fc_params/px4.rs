// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// PX4: PARAM_REQUEST_LIST only (no packed file over FTP; the list holds the used parameters only). Integers are
// byte-cast into the float field, and a PARAM_SET with the wrong type is dropped silently (see `mav::write`).

use super::{mav, ParamEntry, Progress, Run};
use crate::state::MavTarget;

pub fn read_all(t: &MavTarget, run: &Run, progress: &mut Progress) -> Result<Vec<ParamEntry>, String> {
    mav::list_read(t, true, run, progress)
}
