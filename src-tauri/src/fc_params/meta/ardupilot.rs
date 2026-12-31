// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// ArduPilot: `apm.pdef.json` of ArduPilot/ParameterRepository, one folder per vehicle and minor version
// (`Plane-4.6`). The FC carries no metadata; defaults come from `param.pck` instead.

use std::collections::HashSet;

use ::mavlink::ardupilotmega::MavType;
use serde_json::{Map, Value};

use super::{BitLabel, Candidate, FwVersion, MetaSystem, ParamMeta, ValueLabel, WebSpec};

const RAW_BASE: &str = "https://raw.githubusercontent.com/ArduPilot/ParameterRepository/main";

/// The repository folder prefix. Tracker and Blimp run as "ArduCopter" in Kite (no own mode table), so their
/// MAV_TYPE decides.
pub fn vehicle(fc_variant: &str, mav_type: u8) -> Option<&'static str> {
    if mav_type == MavType::MAV_TYPE_ANTENNA_TRACKER as u8 {
        return Some("Tracker");
    }
    if mav_type == MavType::MAV_TYPE_AIRSHIP as u8 {
        return Some("Blimp");
    }
    match fc_variant {
        "ArduPlane" => Some("Plane"),
        "ArduCopter" => Some("Copter"),
        "ArduRover" => Some("Rover"),
        "ArduSub" => Some("Sub"),
        _ => None,
    }
}

pub fn url(folder: &str) -> String {
    format!("{RAW_BASE}/{folder}/apm.pdef.json")
}

/// The FC's minor, then every lower minor of the same major (the repository has gaps, e.g. no Sub-4.6).
pub fn folders(vehicle: &str, v: FwVersion) -> Vec<(String, bool)> {
    (0..=v.minor).rev().map(|m| (format!("{vehicle}-{}.{m}", v.major), m == v.minor)).collect()
}

pub fn spec(vehicle: &str, v: FwVersion) -> WebSpec {
    let version = format!("{vehicle}-{}.{}", v.major, v.minor);
    WebSpec {
        system: MetaSystem::Ardupilot,
        key: format!("ardupilot-{version}"),
        version,
        candidates: folders(vehicle, v).into_iter().map(|(f, exact)| Candidate { url: url(&f), exact }).collect(),
        prerelease: v.prerelease,
        parse,
    }
}

/// Numbers in this file are strings ("0.01", ".01", "-1").
fn num(v: &Value) -> Option<f64> {
    match v {
        Value::String(s) => s.trim().parse().ok(),
        Value::Number(n) => n.as_f64(),
        _ => None,
    }
}

fn flag(p: &Map<String, Value>, key: &str) -> bool {
    p.get(key).and_then(Value::as_str).is_some_and(|s| s.eq_ignore_ascii_case("true"))
}

fn text(p: &Map<String, Value>, key: &str) -> Option<String> {
    p.get(key).and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string)
}

/// Top level: group (`ADSB_`, `Lua Script`) → parameter → fields; `"json": {"version": 0}` is no group.
/// A name in two groups keeps its first entry.
pub fn parse(text_in: &str) -> Result<Vec<ParamMeta>, String> {
    let root: Map<String, Value> = serde_json::from_str(text_in).map_err(|e| format!("apm.pdef.json: {e}"))?;
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for (group, params) in &root {
        let Some(params) = params.as_object() else { continue };
        let label = group.trim_end_matches('_');
        for (name, p) in params {
            let Some(p) = p.as_object() else { continue };
            if !seen.insert(name.as_str()) {
                continue;
            }
            let range = p.get("Range").and_then(Value::as_object);
            let values = p.get("Values").and_then(Value::as_object).map(|vals| {
                let mut v: Vec<ValueLabel> = vals
                    .iter()
                    .filter_map(|(k, l)| Some(ValueLabel { value: k.trim().parse().ok()?, label: l.as_str()?.to_string() }))
                    .collect();
                v.sort_by(|a, b| a.value.total_cmp(&b.value));
                v
            });
            let bitmask = p.get("Bitmask").and_then(Value::as_object).map(|bits| {
                let mut v: Vec<BitLabel> = bits
                    .iter()
                    .filter_map(|(k, l)| Some(BitLabel { bit: k.trim().parse().ok()?, label: l.as_str()?.to_string() }))
                    .collect();
                v.sort_by_key(|b| b.bit);
                v
            });
            out.push(ParamMeta {
                name: name.clone(),
                display_name: text(p, "DisplayName"),
                description: text(p, "Description"),
                units: text(p, "Units"),
                min: range.and_then(|r| r.get("low")).and_then(num),
                max: range.and_then(|r| r.get("high")).and_then(num),
                increment: p.get("Increment").and_then(num),
                values,
                bitmask,
                reboot_required: flag(p, "RebootRequired"),
                read_only: flag(p, "ReadOnly"),
                group: (!label.is_empty()).then(|| label.to_string()),
                ..Default::default()
            });
        }
    }
    if out.is_empty() {
        return Err("apm.pdef.json: no parameters".into());
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &str = r#"{
  "ARMING_": {
    "ARMING_CHECK": {
      "Bitmask": { "0": "All", "1": "Barometer", "10": "Logging Available", "2": "Compass" },
      "Description": "Checks prior to arming motor.",
      "DisplayName": "Arm Checks to Perform (bitmask)",
      "User": "Standard"
    },
    "ARMING_RUDDER": {
      "Description": "Allow arm/disarm by rudder input.",
      "DisplayName": "Arming with Rudder enable/disable",
      "User": "Advanced",
      "Values": { "0": "ArmingOff", "1": "ArmOnly", "2": "ArmOrDisarm" }
    }
  },
  "INS": {
    "INS_ACC1_CALTEMP": {
      "Calibration": "1",
      "Description": "Temperature that the 1st accelerometer was calibrated at",
      "DisplayName": "Calibration temperature for 1st accelerometer",
      "ReadOnly": "True",
      "Units": "degC",
      "User": "Advanced"
    },
    "INS_GYRO_FILTER": {
      "Description": "Filter cutoff frequency for gyroscopes.",
      "DisplayName": "Gyro filter cutoff frequency",
      "Increment": ".5",
      "Range": { "high": "256", "low": "0" },
      "RebootRequired": "True",
      "Units": "Hz",
      "User": "Advanced"
    }
  },
  "Q_A_": {
    "Q_A_INPUT_TC": {
      "Description": "Attitude control input time constant.",
      "DisplayName": "Attitude control input time constant",
      "Range": { "high": "1", "low": "0" },
      "Values": { "0.5": "Very Soft", "0.05": "Very Crisp", "0.1": "Crisp" }
    },
    "ARMING_RUDDER": { "Description": "duplicate", "DisplayName": "dup" }
  },
  "json": { "version": 0 }
}"#;

    fn find<'a>(v: &'a [ParamMeta], name: &str) -> &'a ParamMeta {
        v.iter().find(|m| m.name == name).unwrap_or_else(|| panic!("{name} missing"))
    }

    #[test]
    fn fields_map_to_the_meta() {
        let v = parse(FIXTURE).unwrap();
        assert_eq!(v.len(), 5, "the json version block is no group, the duplicate is dropped");
        let m = find(&v, "ARMING_CHECK");
        let bits: Vec<(u32, &str)> = m.bitmask.as_ref().unwrap().iter().map(|b| (b.bit, b.label.as_str())).collect();
        assert_eq!(bits, [(0, "All"), (1, "Barometer"), (2, "Compass"), (10, "Logging Available")]);
        assert_eq!(m.display_name.as_deref(), Some("Arm Checks to Perform (bitmask)"));
        assert_eq!(m.group.as_deref(), Some("ARMING"));
        let m = find(&v, "ARMING_RUDDER");
        assert_eq!(m.description.as_deref(), Some("Allow arm/disarm by rudder input."), "first entry kept");
        let vals: Vec<(f64, &str)> = m.values.as_ref().unwrap().iter().map(|l| (l.value, l.label.as_str())).collect();
        assert_eq!(vals, [(0.0, "ArmingOff"), (1.0, "ArmOnly"), (2.0, "ArmOrDisarm")]);
        let m = find(&v, "INS_GYRO_FILTER");
        assert_eq!((m.min, m.max, m.increment), (Some(0.0), Some(256.0), Some(0.5)));
        assert!(m.reboot_required && !m.read_only);
        assert_eq!((m.units.as_deref(), m.group.as_deref()), (Some("Hz"), Some("INS")));
        assert!(find(&v, "INS_ACC1_CALTEMP").read_only);
        let tc: Vec<f64> = find(&v, "Q_A_INPUT_TC").values.as_ref().unwrap().iter().map(|l| l.value).collect();
        assert_eq!(tc, [0.05, 0.1, 0.5], "fractional values sorted by number");
        assert!(v.iter().all(|m| m.default.is_none() && m.decimals.is_none()));
    }

    #[test]
    fn broken_files_are_errors() {
        assert!(parse("{").is_err());
        assert!(parse(r#"{"json": {"version": 0}}"#).is_err());
    }

    #[test]
    fn vehicle_from_variant_and_mav_type() {
        assert_eq!(vehicle("ArduPlane", MavType::MAV_TYPE_VTOL_TILTROTOR as u8), Some("Plane"));
        assert_eq!(vehicle("ArduCopter", MavType::MAV_TYPE_QUADROTOR as u8), Some("Copter"));
        assert_eq!(vehicle("ArduCopter", MavType::MAV_TYPE_ANTENNA_TRACKER as u8), Some("Tracker"));
        assert_eq!(vehicle("ArduCopter", MavType::MAV_TYPE_AIRSHIP as u8), Some("Blimp"));
        assert_eq!(vehicle("ArduRover", MavType::MAV_TYPE_SURFACE_BOAT as u8), Some("Rover"));
        assert_eq!(vehicle("ArduSub", MavType::MAV_TYPE_SUBMARINE as u8), Some("Sub"));
        assert_eq!(vehicle("Generic", 0), None);
    }

    #[test]
    fn exact_folder_first_then_lower_minors() {
        let v = FwVersion { major: 4, minor: 6, patch: 2, prerelease: false };
        let f = folders("Sub", v);
        assert_eq!(f[0], ("Sub-4.6".to_string(), true));
        assert_eq!(f[1], ("Sub-4.5".to_string(), false));
        assert_eq!(f.last().unwrap().0, "Sub-4.0");
        assert_eq!(f.len(), 7);
        let s = spec("Plane", v);
        assert_eq!((s.version.as_str(), s.key.as_str()), ("Plane-4.6", "ardupilot-Plane-4.6"));
        assert_eq!(s.candidates[0].url, "https://raw.githubusercontent.com/ArduPilot/ParameterRepository/main/Plane-4.6/apm.pdef.json");
    }

    /// Fetches the real files (network): `cargo test ... meta::ardupilot -- --ignored --nocapture`.
    #[tokio::test]
    #[ignore]
    async fn live_pdef_json() {
        for (vehicle, minor) in [("Plane", 6), ("Copter", 7)] {
            let s = spec(vehicle, FwVersion { major: 4, minor, patch: 0, prerelease: false });
            let body = super::super::http_get(&s.candidates[0].url).await.expect("network").expect("folder exists");
            let entries = parse(std::str::from_utf8(&body).unwrap()).expect("parses");
            let n = |f: fn(&ParamMeta) -> bool| entries.iter().filter(|m| f(m)).count();
            println!(
                "LIVE ardupilot {}: {} entries ({} values, {} bitmask, {} range, {} reboot, {} read-only), {} bytes",
                s.version,
                entries.len(),
                n(|m| m.values.is_some()),
                n(|m| m.bitmask.is_some()),
                n(|m| m.min.is_some() && m.max.is_some()),
                n(|m| m.reboot_required),
                n(|m| m.read_only),
                body.len()
            );
            assert!(entries.len() > 3000);
        }
    }
}
