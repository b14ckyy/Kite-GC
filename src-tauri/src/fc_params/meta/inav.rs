// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// INAV: `src/main/fc/settings.yaml` of the firmware's release tag (the source `docs/Settings.md` is generated from).
// The file carries no type for most members (it comes from the C field), so a default follows its YAML literal.

use std::collections::HashMap;

use yaml_rust2::parser::{EventReceiver, Parser};
use yaml_rust2::scanner::TScalarStyle;
use yaml_rust2::yaml::Hash;
use yaml_rust2::{Event, Yaml};

use super::{Candidate, FwVersion, MetaSystem, ParamMeta, ValueLabel, WebSpec};
use crate::fc_params::ParamValue;

const RAW_BASE: &str = "https://raw.githubusercontent.com/iNavFlight/inav";
/// Lower patch tags tried after the release branches, newest first.
const LOWER_PATCHES: u32 = 5;

pub fn url(git_ref: &str) -> String {
    format!("{RAW_BASE}/{git_ref}/src/main/fc/settings.yaml")
}

/// The release tag, then the release branches of the line (`release/9.1`, `maintenance-10.x`, `maintenance-8.x.x`),
/// then lower patch tags. Release tags carry no suffix; RC tags are never tried.
pub fn refs(v: FwVersion) -> Vec<(String, bool)> {
    let (ma, mi, p) = (v.major, v.minor, v.patch);
    let mut out = vec![
        (format!("{ma}.{mi}.{p}"), true),
        (format!("release/{ma}.{mi}"), false),
        (format!("maintenance-{ma}.x"), false),
        (format!("maintenance-{ma}.x.x"), false),
    ];
    out.extend((p.saturating_sub(LOWER_PATCHES)..p).rev().map(|lp| (format!("{ma}.{mi}.{lp}"), false)));
    out
}

pub fn spec(v: FwVersion) -> WebSpec {
    let version = format!("{}.{}.{}", v.major, v.minor, v.patch);
    WebSpec {
        system: MetaSystem::Inav,
        key: format!("inav-{version}"),
        version,
        candidates: refs(v).into_iter().map(|(r, exact)| Candidate { url: url(&r), exact }).collect(),
        prerelease: v.prerelease,
        parse,
    }
}

fn scalar(y: &Yaml) -> Option<String> {
    match y {
        Yaml::String(s) | Yaml::Real(s) => Some(s.clone()),
        Yaml::Integer(i) => Some(i.to_string()),
        Yaml::Boolean(b) => Some(b.to_string()),
        _ => None,
    }
}

/// A number, or a name from the file's `constants`; C symbols (`PWM_RANGE_MIN`, `INT16_MAX`) stay unknown.
fn limit(y: &Yaml, constants: &HashMap<String, f64>) -> Option<f64> {
    match y {
        Yaml::Integer(i) => Some(*i as f64),
        Yaml::Real(_) => y.as_f64(),
        Yaml::String(s) => constants.get(s).copied(),
        _ => None,
    }
}

/// Table member → the label's index. `:expr` is a C expression (`:target`, `:zero`) and stays unknown.
fn default_of(m: &Yaml, tables: &HashMap<String, Vec<String>>) -> Option<ParamValue> {
    let d = &m["default_value"];
    let ty = m["type"].as_str();
    if let Some(table) = m["table"].as_str() {
        let label = scalar(d)?;
        let i = tables.get(table)?.iter().position(|v| v.eq_ignore_ascii_case(&label))?;
        return Some(ParamValue::Int(i as i64));
    }
    match d {
        Yaml::Integer(i) if ty == Some("float") => Some(ParamValue::Float(*i as f32)),
        Yaml::Integer(i) => Some(ParamValue::Int(*i)),
        Yaml::Real(_) => d.as_f64().map(|f| ParamValue::Float(f as f32)),
        Yaml::Boolean(b) => Some(ParamValue::Int(*b as i64)),
        Yaml::String(s) if s.starts_with(':') => None,
        Yaml::String(s) if ty == Some("bool") => match s.to_ascii_uppercase().as_str() {
            "ON" | "TRUE" => Some(ParamValue::Int(1)),
            "OFF" | "FALSE" => Some(ParamValue::Int(0)),
            _ => None,
        },
        Yaml::String(s) => Some(ParamValue::Text(s.clone())),
        _ => None,
    }
}

/// `YamlLoader` refuses a repeated key; INAV's own generator keeps the last one, and 9.1.0 repeats a `default_value`.
/// Tags and anchors are not used by the file and are ignored.
#[derive(Default)]
struct LastKeyWins {
    stack: Vec<Yaml>,
    keys: Vec<Option<Yaml>>,
    doc: Option<Yaml>,
}

impl EventReceiver for LastKeyWins {
    fn on_event(&mut self, ev: Event) {
        let node = match ev {
            Event::SequenceStart(..) => {
                self.stack.push(Yaml::Array(Vec::new()));
                return;
            }
            Event::MappingStart(..) => {
                self.keys.push(None);
                self.stack.push(Yaml::Hash(Hash::new()));
                return;
            }
            Event::SequenceEnd => self.stack.pop().unwrap_or(Yaml::BadValue),
            Event::MappingEnd => {
                self.keys.pop();
                self.stack.pop().unwrap_or(Yaml::BadValue)
            }
            Event::Scalar(v, TScalarStyle::Plain, ..) => Yaml::from_str(&v),
            Event::Scalar(v, ..) => Yaml::String(v),
            Event::Alias(_) => Yaml::BadValue,
            _ => return,
        };
        match self.stack.last_mut() {
            None => {
                self.doc.get_or_insert(node);
            }
            Some(Yaml::Array(a)) => a.push(node),
            Some(Yaml::Hash(h)) => match self.keys.last_mut() {
                Some(slot @ None) => *slot = Some(node),
                Some(slot) => {
                    if let Some(k) = slot.take() {
                        h.insert(k, node);
                    }
                }
                None => {}
            },
            Some(_) => {}
        }
    }
}

fn load(text: &str) -> Result<Yaml, String> {
    let mut recv = LastKeyWins::default();
    Parser::new_from_str(text).load(&mut recv, false).map_err(|e| format!("settings.yaml: {e}"))?;
    recv.doc.ok_or_else(|| "settings.yaml: empty".to_string())
}

/// Every member in file order, `condition:` ones included (the FC decides at runtime whether they exist).
pub fn parse(text: &str) -> Result<Vec<ParamMeta>, String> {
    let doc = &load(text)?;
    let groups = doc["groups"].as_vec().ok_or("settings.yaml: no groups")?;

    let mut tables: HashMap<String, Vec<String>> = HashMap::new();
    for t in doc["tables"].as_vec().map_or(&[][..], |v| v.as_slice()) {
        if let (Some(name), Some(values)) = (t["name"].as_str(), t["values"].as_vec()) {
            tables.insert(name.to_string(), values.iter().filter_map(scalar).collect());
        }
    }
    let mut constants: HashMap<String, f64> = HashMap::new();
    if let Some(h) = doc["constants"].as_hash() {
        for (k, v) in h {
            if let (Some(k), Some(v)) = (k.as_str(), limit(v, &HashMap::new())) {
                constants.insert(k.to_string(), v);
            }
        }
    }

    let mut out = Vec::new();
    for g in groups {
        let group = g["name"].as_str().map(str::to_string);
        for m in g["members"].as_vec().map_or(&[][..], |v| v.as_slice()) {
            let Some(name) = m["name"].as_str() else { continue };
            let values = m["table"].as_str().and_then(|t| tables.get(t)).map(|labels| {
                labels.iter().enumerate().map(|(i, l)| ValueLabel { value: i as f64, label: l.clone() }).collect()
            });
            out.push(ParamMeta {
                name: name.to_string(),
                description: m["description"].as_str().map(str::to_string),
                min: limit(&m["min"], &constants),
                max: limit(&m["max"], &constants),
                default: default_of(m, &tables),
                values,
                group: group.clone(),
                ..Default::default()
            });
        }
    }
    if out.is_empty() {
        return Err("settings.yaml: no members".into());
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &str = r#"
tables:
  - name: gyro_filter_mode
    values: ["STATIC", "DYNAMIC", "ADAPTIVE"]
  - name: off_on
    values: ["OFF", "ON"]
  - name: nav_rth_climb_first
    values: ["OFF", "ON", "ON_FW_SPIRAL"]
    enum: navRTHClimbFirst_e

constants:
  RPYL_PID_MAX: 255

groups:
  - name: PG_GYRO_CONFIG
    type: gyroConfig_t
    headers: ["sensors/gyro.h"]
    members:
      - name: looptime
        description: "This is the main loop time (in us)."
        default_value: 500
        max: 9000
      - name: gyro_filter_mode
        description: "Specifies the type of the software LPF of the gyro signals."
        default_value: "DYNAMIC"
        field: gyroFilterMode
        table: gyro_filter_mode
      - name: dynamic_gyro_notch_enabled
        description: "Enable/disable dynamic gyro notch"
        default_value: ON
        condition: USE_DYNAMIC_FILTERS
        type: bool
  - name: PG_RX_CONFIG
    type: rxConfig_t
    condition: USE_RX
    members:
      - name: min_check
        description: "These are min/max values (in us)."
        default_value: 1100
        min: PWM_RANGE_MIN
        max: PWM_RANGE_MAX
      - name: mc_p_pitch
        default_value: 44
        min: 0
        max: RPYL_PID_MAX
      - name: receiver_type
        description: "Receiver type"
        default_value: :target
        table: gyro_filter_mode
      - name: nav_rth_climb_first
        default_value: "ON"
        table: nav_rth_climb_first
      - name: throttle_scale
        default_value: 1.0
        min: 0
        max: 1
      - name: name
        default_value: ""
        type: string
        max: MAX_NAME_LENGTH
      - name: fw_level_pitch_trim
        default_value: 0
        type: float
        min: -10
        max: 10
      - name: nav_max_terrain_follow_alt
        default_value: "100"
        max: 1000
        default_value: 100
"#;

    fn find<'a>(v: &'a [ParamMeta], name: &str) -> &'a ParamMeta {
        v.iter().find(|m| m.name == name).unwrap_or_else(|| panic!("{name} missing"))
    }

    #[test]
    fn members_keep_file_order_and_conditions() {
        let v = parse(FIXTURE).unwrap();
        let names: Vec<&str> = v.iter().map(|m| m.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "looptime", "gyro_filter_mode", "dynamic_gyro_notch_enabled", "min_check", "mc_p_pitch",
                "receiver_type", "nav_rth_climb_first", "throttle_scale", "name", "fw_level_pitch_trim",
                "nav_max_terrain_follow_alt",
            ]
        );
        assert_eq!(find(&v, "looptime").group.as_deref(), Some("PG_GYRO_CONFIG"));
        assert_eq!(find(&v, "min_check").group.as_deref(), Some("PG_RX_CONFIG"));
    }

    #[test]
    fn tables_give_values_and_the_default_index() {
        let v = parse(FIXTURE).unwrap();
        let m = find(&v, "gyro_filter_mode");
        let labels: Vec<(f64, &str)> = m.values.as_ref().unwrap().iter().map(|l| (l.value, l.label.as_str())).collect();
        assert_eq!(labels, [(0.0, "STATIC"), (1.0, "DYNAMIC"), (2.0, "ADAPTIVE")]);
        assert_eq!(m.default, Some(ParamValue::Int(1)));
        assert_eq!(find(&v, "nav_rth_climb_first").default, Some(ParamValue::Int(1)), "quoted ON is a table label");
        assert_eq!(find(&v, "receiver_type").default, None, ":target is a C expression");
    }

    #[test]
    fn limits_and_defaults_by_literal() {
        let v = parse(FIXTURE).unwrap();
        let m = find(&v, "looptime");
        assert_eq!((m.min, m.max, &m.default), (None, Some(9000.0), &Some(ParamValue::Int(500))));
        assert_eq!(m.description.as_deref(), Some("This is the main loop time (in us)."));
        let m = find(&v, "min_check");
        assert_eq!((m.min, m.max), (None, None), "C symbols stay unknown");
        assert_eq!(find(&v, "mc_p_pitch").max, Some(255.0), "file constant resolved");
        assert_eq!(find(&v, "mc_p_pitch").description, None);
        assert_eq!(find(&v, "dynamic_gyro_notch_enabled").default, Some(ParamValue::Int(1)));
        assert_eq!(find(&v, "throttle_scale").default, Some(ParamValue::Float(1.0)));
        assert_eq!(find(&v, "fw_level_pitch_trim").default, Some(ParamValue::Float(0.0)), "float type wins over the literal");
        assert_eq!(find(&v, "name").default, Some(ParamValue::Text(String::new())));
        assert_eq!(find(&v, "nav_max_terrain_follow_alt").default, Some(ParamValue::Int(100)), "a repeated key keeps its last value");
        assert!(v.iter().all(|m| !m.reboot_required && !m.read_only && m.units.is_none()));
    }

    #[test]
    fn broken_files_are_errors() {
        assert!(parse("groups: [").is_err());
        assert!(parse("tables: []\n").is_err());
        assert!(parse("groups: []\n").is_err());
    }

    #[test]
    fn tag_first_then_release_branches_then_lower_patches() {
        let v = FwVersion { major: 9, minor: 0, patch: 2, prerelease: false };
        let r = refs(v);
        let names: Vec<&str> = r.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, ["9.0.2", "release/9.0", "maintenance-9.x", "maintenance-9.x.x", "9.0.1", "9.0.0"]);
        assert_eq!(r.iter().filter(|(_, exact)| *exact).count(), 1);
        assert!(r[0].1);
        let r = refs(FwVersion { major: 10, minor: 0, patch: 0, prerelease: false });
        assert_eq!(r.len(), 4, "no lower patch below .0");
        assert_eq!(url("release/9.1"), "https://raw.githubusercontent.com/iNavFlight/inav/release/9.1/src/main/fc/settings.yaml");
        let s = spec(FwVersion { major: 9, minor: 1, patch: 0, prerelease: false });
        assert_eq!((s.version.as_str(), s.key.as_str()), ("9.1.0", "inav-9.1.0"));
        assert!(s.candidates[0].url.contains("/9.1.0/"));
    }

    /// Fetches the real files (network): `cargo test ... meta::inav -- --ignored --nocapture`.
    #[tokio::test]
    #[ignore]
    async fn live_settings_yaml() {
        for (v, want_exact) in [
            (FwVersion { major: 9, minor: 1, patch: 0, prerelease: false }, true),
            (FwVersion { major: 10, minor: 0, patch: 0, prerelease: false }, false),
        ] {
            let s = spec(v);
            let mut found = None;
            for c in &s.candidates {
                if let Some(body) = super::super::http_get(&c.url).await.expect("network") {
                    found = Some((c, String::from_utf8(body).unwrap()));
                    break;
                }
            }
            let (c, text) = found.expect("a candidate exists");
            let entries = parse(&text).expect("parses");
            let with_desc = entries.iter().filter(|m| m.description.is_some()).count();
            let with_values = entries.iter().filter(|m| m.values.is_some()).count();
            let with_default = entries.iter().filter(|m| m.default.is_some()).count();
            println!(
                "LIVE inav {}: {} -> {} entries ({} described, {} tables, {} defaults), exact={}",
                s.version, c.url, entries.len(), with_desc, with_values, with_default, c.exact
            );
            assert_eq!(c.exact, want_exact);
            assert!(entries.len() > 500, "{} entries", entries.len());
            let mut names: Vec<&str> = entries.iter().map(|m| m.name.as_str()).collect();
            names.sort_unstable();
            names.dedup();
            println!("LIVE inav {}: {} distinct names", s.version, names.len());
        }
    }
}
