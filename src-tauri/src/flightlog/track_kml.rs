// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

//! Layered KML of a flight track: the plain track line, a folder of clickable line pieces per colour layer, the
//! linked mission.
//! Layer structure after flightlog2kml by Jonathan Hudson, https://codeberg.org/stronnag/flightlog2kml

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write as _;

use serde::Deserialize;

use super::track_export::{flight_description, flight_name, haversine_m, xml_escape, Fix};
use super::track_height::HeightRef;
use super::types::{Flight, TelemetryRecord};


#[derive(Deserialize, Debug, Clone)]
pub struct ModeStyle {
    pub label: String,
    /// `#rrggbb`
    pub color: String,
}

/// A value in the interface unit is `factor` times the metric one.
#[derive(Deserialize, Debug, Clone)]
pub struct UnitScale {
    pub factor: f64,
    pub label: String,
}

impl UnitScale {
    fn metric(label: &str) -> Self {
        UnitScale { factor: 1.0, label: label.to_string() }
    }
}

#[derive(Deserialize, Debug, Clone)]
#[serde(rename_all = "camelCase", default)]
pub struct Units {
    pub altitude: UnitScale,
    pub speed: UnitScale,
    pub distance: UnitScale,
    /// Taken once a distance reaches one of it (km, mi).
    pub distance_long: UnitScale,
}

impl Default for Units {
    fn default() -> Self {
        Units {
            altitude: UnitScale::metric("m"),
            speed: UnitScale::metric("m/s"),
            distance: UnitScale::metric("m"),
            distance_long: UnitScale { factor: 0.001, label: "km".into() },
        }
    }
}

#[derive(Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum MissionHeights {
    Msl,
    /// No sea-level heights for the mission: drawn on the ground.
    Ground,
}

#[derive(Deserialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct MissionPoint {
    pub lat: f64,
    pub lon: f64,
    #[serde(default)]
    pub height: f64,
    pub label: String,
    /// Label / value rows of the description.
    #[serde(default)]
    pub rows: Vec<(String, String)>,
}

#[derive(Deserialize, Debug, Clone)]
pub struct MissionVertex {
    pub lat: f64,
    pub lon: f64,
    #[serde(default)]
    pub height: f64,
}

#[derive(Deserialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct KmlMission {
    pub name: String,
    pub heights: MissionHeights,
    /// `#rrggbb`
    pub color: String,
    pub points: Vec<MissionPoint>,
    /// One line per mission of a set.
    pub paths: Vec<Vec<MissionVertex>>,
}

/// Everything here is optional: an older caller gets the layers with neutral mode colours and metric units.
#[derive(Deserialize, Debug, Clone, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct KmlExtras {
    /// Canonical mode id → label and colour; `""` is the entry of a record without a mode.
    pub modes: HashMap<String, ModeStyle>,
    /// 0 = off: altitude and AGL then scale to the track's maximum.
    pub warn_altitude_m: f64,
    pub units: Units,
    pub mission: Option<KmlMission>,
}


pub(super) const MIN_INTERVAL_MS: i64 = 250;
pub(super) const MIN_STEP_M: f64 = 2.0;
pub(super) const MAX_PIECES: usize = 5_000;

/// A kept fix with its written height and its height above the terrain.
#[derive(Clone, Copy)]
pub(super) struct KmlPoint<'a> {
    pub r: &'a TelemetryRecord,
    pub h: f64,
    pub agl: Option<f64>,
}

fn distance_3d(a: &Fix, b: &Fix) -> f64 {
    let flat = haversine_m(a.r.lat.unwrap_or(0.0), a.r.lon.unwrap_or(0.0), b.r.lat.unwrap_or(0.0), b.r.lon.unwrap_or(0.0));
    flat.hypot(b.h - a.h)
}

fn thin<'a>(fixes: &[Fix<'a>], step_m: f64) -> Vec<Fix<'a>> {
    let (Some(&first), Some(&last)) = (fixes.first(), fixes.last()) else { return Vec::new() };
    let mut kept = vec![first];
    for f in &fixes[1..] {
        let prev = kept[kept.len() - 1];
        if f.r.timestamp_ms - prev.r.timestamp_ms >= MIN_INTERVAL_MS && distance_3d(&prev, f) >= step_m {
            kept.push(*f);
        }
    }
    if fixes.len() > 1 && !std::ptr::eq(kept[kept.len() - 1].r, last.r) {
        kept.push(last);
    }
    kept
}

/// The fixes the pieces end at, shared by every layer; first and last always. A piece takes the data of the
/// fix it ends at, so after a standstill it carries the newest record. The one place a smarter simplification
/// replaces.
pub(super) fn kept_fixes<'a>(fixes: &[Fix<'a>]) -> Vec<Fix<'a>> {
    let mut step = MIN_STEP_M;
    loop {
        let kept = thin(fixes, step);
        let pieces = kept.len().saturating_sub(1);
        if pieces <= MAX_PIECES {
            return kept;
        }
        // On a moving track the piece count falls about in proportion to the step.
        step *= (pieces as f64 / MAX_PIECES as f64 * 1.02).max(1.05);
    }
}

/// Terrain under every kept fix: one missing sample is bridged (between two by distance, at an end by its
/// neighbour), a longer run leaves the AGL layer out (None).
pub(super) fn fill_ground(kept: &[Fix], ground: &[Option<f64>]) -> Option<Vec<f64>> {
    if ground.len() != kept.len() || kept.is_empty() {
        return None;
    }
    let ok = |i: usize| ground.get(i).copied().flatten().filter(|g| g.is_finite());
    (0..kept.len())
        .map(|i| {
            if let Some(g) = ok(i) {
                return Some(g);
            }
            let before = i.checked_sub(1).and_then(ok);
            let after = ok(i + 1);
            match (before, after) {
                (Some(a), Some(c)) => {
                    let (da, dc) = (distance_3d(&kept[i - 1], &kept[i]), distance_3d(&kept[i], &kept[i + 1]));
                    Some(if da + dc > 0.0 { a + (c - a) * da / (da + dc) } else { a })
                }
                (a, c) if i == 0 || i == kept.len() - 1 => a.or(c),
                _ => None,
            }
        })
        .collect()
}

// Formulas of src/lib/helpers/trackColors.ts: keep both in step.

const STEPS: usize = 20;
const OVER_LIMIT_RGB: [u8; 3] = [0xff, 0x00, 0xff];
/// Only for a record whose mode the frontend's table does not know, or without a table.
const UNKNOWN_MODE_RGB: [u8; 3] = [0x80, 0x80, 0x80];

fn quantize(v: f64, lo: f64, hi: f64) -> usize {
    if hi <= lo {
        return 0;
    }
    let t = ((v - lo) / (hi - lo)).clamp(0.0, 1.0);
    ((t * STEPS as f64).floor() as usize).min(STEPS - 1)
}

fn hsl_rgb(hue: f64, s: f64, l: f64) -> [u8; 3] {
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let hp = hue.rem_euclid(360.0) / 60.0;
    let x = c * (1.0 - (hp % 2.0 - 1.0).abs());
    let (r, g, b) = match hp as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = l - c / 2.0;
    [r, g, b].map(|v| ((v + m) * 255.0).round().clamp(0.0, 255.0) as u8)
}

/// Blue (low) to red (high), from the middle of the step.
fn heat_rgb(step: usize) -> [u8; 3] {
    hsl_rgb((240.0 * (1.0 - (step as f64 + 0.5) / STEPS as f64)).round(), 0.8, 0.5)
}

/// Red (low) to green (high).
fn signal_rgb(step: usize) -> [u8; 3] {
    hsl_rgb((120.0 * (step as f64 + 0.5) / STEPS as f64).round(), 0.8, 0.45)
}

fn parse_hex(s: &str) -> Option<[u8; 3]> {
    let h = s.trim().strip_prefix('#')?;
    if h.len() != 6 {
        return None;
    }
    let v = u32::from_str_radix(h, 16).ok()?;
    Some([(v >> 16) as u8, (v >> 8) as u8, v as u8])
}

fn hex(rgb: [u8; 3]) -> String {
    format!("{:02x}{:02x}{:02x}", rgb[0], rgb[1], rgb[2])
}

/// KML colours are `aabbggrr`.
fn kml_color(rgb: [u8; 3]) -> String {
    format!("ff{:02x}{:02x}{:02x}", rgb[2], rgb[1], rgb[0])
}


/// One colour layer = one folder. A new layer is a constructor in `colour_layers`; the writer stays as it is.
trait TrackLayer {
    fn name(&self) -> &'static str;
    /// Colour layers start hidden: a viewer opens on the plain Track line.
    fn visible(&self) -> bool {
        false
    }
    /// Legend key and colour of a piece ending at `p`; the keys order the legend.
    fn colour(&self, p: &KmlPoint) -> (usize, [u8; 3]);
    fn legend(&self, key: usize) -> String;
}

pub(super) struct LayerInput<'a> {
    /// Every record with a valid fix: the scales span them, as on Kite's map.
    pub track: &'a [&'a TelemetryRecord],
    pub points: &'a [KmlPoint<'a>],
    pub extras: &'a KmlExtras,
}

type Layer<'a> = Option<Box<dyn TrackLayer + 'a>>;

/// The folders in file order; a constructor returning None leaves its folder out.
fn colour_layers<'a>(cx: &'a LayerInput<'a>) -> Vec<Box<dyn TrackLayer + 'a>> {
    [flight_mode_layer(cx), altitude_layer(cx), agl_layer(cx), speed_layer(cx), signal_layer(cx)]
        .into_iter()
        .flatten()
        .collect()
}

struct FlightModes<'a> {
    modes: &'a HashMap<String, ModeStyle>,
    ids: Vec<&'a str>,
    index: HashMap<&'a str, usize>,
}

fn mode_id(r: &TelemetryRecord) -> &str {
    r.mode_primary.as_deref().unwrap_or("")
}

fn mode_label<'m>(modes: &'m HashMap<String, ModeStyle>, id: &'m str) -> &'m str {
    match modes.get(id) {
        Some(m) => &m.label,
        None if id.is_empty() => "N/A",
        None => id,
    }
}

impl TrackLayer for FlightModes<'_> {
    fn name(&self) -> &'static str {
        "Flight mode"
    }
    fn colour(&self, p: &KmlPoint) -> (usize, [u8; 3]) {
        let id = mode_id(p.r);
        let rgb = self.modes.get(id).and_then(|m| parse_hex(&m.color));
        let fallback = self.modes.get("").and_then(|m| parse_hex(&m.color)).unwrap_or(UNKNOWN_MODE_RGB);
        (self.index.get(id).copied().unwrap_or(0), rgb.unwrap_or(fallback))
    }
    fn legend(&self, key: usize) -> String {
        self.ids.get(key).map_or_else(String::new, |id| mode_label(self.modes, id).to_string())
    }
}

fn flight_mode_layer<'a>(cx: &'a LayerInput<'a>) -> Layer<'a> {
    let mut ids = Vec::new();
    let mut index = HashMap::new();
    for p in cx.points.iter().skip(1) {
        let id = mode_id(p.r);
        if !index.contains_key(id) {
            index.insert(id, ids.len());
            ids.push(id);
        }
    }
    Some(Box::new(FlightModes { modes: &cx.extras.modes, ids, index }))
}

/// Heat = blue (low) to red (high); reversed for speed, where slow is the end to watch.
#[derive(Clone, Copy)]
enum Palette {
    Heat,
    HeatReversed,
    Signal,
}

/// A value on a 20-step scale from `lo` to `hi`.
struct Gradient {
    name: &'static str,
    value: fn(&KmlPoint) -> Option<f64>,
    /// What a point without a value is coloured as.
    or_else: f64,
    lo: f64,
    hi: f64,
    palette: Palette,
    /// Above `hi` is its own colour instead of the top step.
    over_limit: bool,
    /// The value 0 is a lost link: its own colour, off the scale.
    lost_zero: bool,
    unit: UnitScale,
}

impl TrackLayer for Gradient {
    fn name(&self) -> &'static str {
        self.name
    }
    fn colour(&self, p: &KmlPoint) -> (usize, [u8; 3]) {
        let raw = (self.value)(p);
        if self.lost_zero && raw == Some(0.0) {
            return (STEPS, OVER_LIMIT_RGB);
        }
        let v = raw.unwrap_or(self.or_else);
        if self.over_limit && v > self.hi {
            return (STEPS, OVER_LIMIT_RGB);
        }
        let step = quantize(v, self.lo, self.hi);
        let rgb = match self.palette {
            Palette::Heat => heat_rgb(step),
            Palette::HeatReversed => heat_rgb(STEPS - 1 - step),
            Palette::Signal => signal_rgb(step),
        };
        (step, rgb)
    }
    fn legend(&self, key: usize) -> String {
        if key >= STEPS {
            return if self.lost_zero { "link lost (0)".into() } else { format!("above {}", show(self.hi, &self.unit, 0)) };
        }
        if self.hi <= self.lo {
            return show(self.lo, &self.unit, 0);
        }
        let w = (self.hi - self.lo) / STEPS as f64;
        let a = self.lo + key as f64 * w;
        // A narrow scale would read "53 – 53" in whole units.
        let digits = usize::from(w * self.unit.factor < 1.0);
        format!("{} – {}", show(a, &self.unit, digits), show(a + w, &self.unit, digits))
    }
}

/// Min and max over the records that have a value; None when none has.
fn range(track: &[&TelemetryRecord], value: impl Fn(&TelemetryRecord) -> Option<f64>) -> Option<(f64, f64)> {
    track.iter().filter_map(|r| value(r)).filter(|v| v.is_finite()).fold(None, |acc, v| match acc {
        None => Some((v, v)),
        Some((lo, hi)) => Some((lo.min(v), hi.max(v))),
    })
}

/// The inner 95 % of the values, as the replay scales speed and signal: outliers take the end colours.
fn inner_range(
    track: &[&TelemetryRecord],
    value: impl Fn(&TelemetryRecord) -> Option<f64>,
    skip_zero: bool,
) -> Option<(f64, f64)> {
    let mut vals: Vec<f64> =
        track.iter().filter_map(|r| value(r)).filter(|v| v.is_finite() && !(skip_zero && *v == 0.0)).collect();
    if vals.is_empty() {
        return None;
    }
    vals.sort_by(f64::total_cmp);
    let at = |q: f64| vals[((q * (vals.len() - 1) as f64).round() as usize).min(vals.len() - 1)];
    let (lo, hi) = (at(0.025), at(0.975));
    // Nearly constant values: the full range, so a short drop is not painted as the common value.
    Some(if lo < hi { (lo, hi) } else { (vals[0], vals[vals.len() - 1]) })
}

fn altitude_layer<'a>(cx: &'a LayerInput<'a>) -> Layer<'a> {
    fn alt(r: &TelemetryRecord) -> Option<f64> {
        r.baro_alt_m.or(r.alt_m)
    }
    let (_, track_max) = range(cx.track, alt)?;
    let warn = cx.extras.warn_altitude_m;
    Some(Box::new(Gradient {
        name: "Altitude",
        value: |p| alt(p.r),
        or_else: 0.0,
        lo: 0.0,
        hi: if warn > 0.0 { warn } else { track_max },
        palette: Palette::Heat,
        over_limit: false,
        lost_zero: false,
        unit: cx.extras.units.altitude.clone(),
    }))
}

fn agl_layer<'a>(cx: &'a LayerInput<'a>) -> Layer<'a> {
    if cx.points.is_empty() || cx.points.iter().any(|p| p.agl.is_none()) {
        return None;
    }
    let warn = cx.extras.warn_altitude_m;
    let hi = if warn > 0.0 { warn } else { cx.points.iter().filter_map(|p| p.agl).fold(0.0, f64::max) };
    Some(Box::new(Gradient {
        name: "AGL",
        value: |p| p.agl,
        or_else: 0.0,
        lo: 0.0,
        hi,
        palette: Palette::Heat,
        over_limit: warn > 0.0,
        lost_zero: false,
        unit: cx.extras.units.altitude.clone(),
    }))
}

fn speed_layer<'a>(cx: &'a LayerInput<'a>) -> Layer<'a> {
    let (lo, hi) = inner_range(cx.track, |r| r.speed_ms, false)?;
    Some(Box::new(Gradient {
        name: "Speed",
        value: |p| p.r.speed_ms,
        or_else: lo,
        lo,
        hi,
        // One speed throughout takes the replay's fallback colour, the blue end.
        palette: if hi > lo { Palette::HeatReversed } else { Palette::Heat },
        over_limit: false,
        lost_zero: false,
        unit: cx.extras.units.speed.clone(),
    }))
}

/// Label, unit and value.
type SignalSource = (&'static str, &'static str, fn(&TelemetryRecord) -> Option<f64>);

/// LQ when the track has any above 0, else RSSI.
fn signal_source(track: &[&TelemetryRecord]) -> SignalSource {
    if track.iter().any(|r| r.link_quality.is_some_and(|q| q > 0)) {
        ("LQ", "%", |r| r.link_quality.map(f64::from))
    } else {
        ("RSSI", "", |r| r.rssi.map(f64::from))
    }
}

fn signal_layer<'a>(cx: &'a LayerInput<'a>) -> Layer<'a> {
    let (_, unit, get) = signal_source(cx.track);
    let (lo, hi) = inner_range(cx.track, get, true)?;
    // Never narrower than 20 LQ points / 200 raw RSSI, as the replay: jitter at the top is not a drop.
    let lo = lo.min(hi - if unit == "%" { 20.0 } else { 200.0 }).max(0.0);
    let value: fn(&KmlPoint) -> Option<f64> =
        if unit == "%" { |p| p.r.link_quality.map(f64::from) } else { |p| p.r.rssi.map(f64::from) };
    Some(Box::new(Gradient {
        name: "Signal",
        value,
        or_else: lo,
        lo,
        hi,
        palette: Palette::Signal,
        over_limit: false,
        lost_zero: true,
        unit: UnitScale::metric(unit),
    }))
}


const CREDIT: &str =
    "<!-- Layer structure after flightlog2kml by Jonathan Hudson, https://codeberg.org/stronnag/flightlog2kml -->";
const LINE_WIDTH: u32 = 3;

fn show(v: f64, u: &UnitScale, digits: usize) -> String {
    let n = format!("{:.*}", digits, v * u.factor);
    if u.label.is_empty() {
        n
    } else {
        format!("{n} {}", u.label)
    }
}

fn flight_time(ms: i64) -> String {
    let ms = ms.max(0);
    let (h, m, s) = (ms / 3_600_000, ms / 60_000 % 60, (ms % 60_000) as f64 / 1000.0);
    if h > 0 {
        format!("{h}:{m:02}:{s:04.1}")
    } else {
        format!("{m:02}:{s:04.1}")
    }
}

/// Values are escaped here; the table goes into CDATA.
fn html_table<'s>(rows: impl IntoIterator<Item = (&'s str, String)>) -> String {
    let mut out = String::from("<table>");
    for (k, v) in rows {
        let _ = write!(out, "<tr><td>{}</td><td>{}</td></tr>", xml_escape(k), xml_escape(&v));
    }
    out.push_str("</table>");
    out
}

fn piece_description(p: &KmlPoint, href: HeightRef, signal: (&str, &str), extras: &KmlExtras) -> String {
    let u = &extras.units;
    let alt_label = if href == HeightRef::Launch { "Altitude above launch" } else { "Altitude MSL" };
    let mut rows: Vec<(&str, String)> = vec![
        ("Time", flight_time(p.r.timestamp_ms)),
        ("Flight mode", mode_label(&extras.modes, mode_id(p.r)).to_string()),
        (alt_label, show(p.h, &u.altitude, 1)),
    ];
    // The value the Altitude layer is coloured by.
    if let (Some(rel), true) = (p.r.baro_alt_m, href != HeightRef::Launch) {
        rows.push(("Altitude above launch", show(rel, &u.altitude, 1)));
    }
    if let Some(a) = p.agl {
        rows.push(("AGL", show(a, &u.altitude, 1)));
    }
    if let Some(v) = p.r.speed_ms {
        rows.push(("Ground speed", show(v, &u.speed, 1)));
    }
    let (signal_label, signal_unit) = signal;
    let signal_value = if signal_unit == "%" { p.r.link_quality.map(u32::from) } else { p.r.rssi.map(u32::from) };
    if let Some(v) = signal_value {
        rows.push((signal_label, show(f64::from(v), &UnitScale::metric(signal_unit), 0)));
    }
    if let Some(v) = p.r.voltage {
        rows.push(("Voltage", format!("{v:.2} V")));
    }
    if let Some(a) = p.r.current_a {
        rows.push(("Current", format!("{a:.1} A")));
    }
    rows.push(("Position", format!("{:.7}, {:.7}", p.r.lat.unwrap_or(0.0), p.r.lon.unwrap_or(0.0))));
    html_table(rows)
}

fn coord(p: &KmlPoint) -> String {
    format!("{:.7},{:.7},{:.1}", p.r.lon.unwrap_or(0.0), p.r.lat.unwrap_or(0.0), p.h)
}

struct Folder {
    name: &'static str,
    visible: bool,
    legend: String,
    /// Colour of each piece, in point order from the second point on.
    colours: Vec<[u8; 3]>,
}

fn legend_html(layer: &dyn TrackLayer, used: &BTreeMap<usize, [u8; 3]>) -> String {
    let mut out = String::from("<table>");
    for (&key, &rgb) in used {
        let _ = write!(
            out,
            "<tr><td bgcolor=\"#{}\">&nbsp;&nbsp;&nbsp;&nbsp;</td><td>{}</td></tr>",
            hex(rgb),
            xml_escape(&layer.legend(key))
        );
    }
    out.push_str("</table>");
    out
}

fn colour_folders(cx: &LayerInput) -> Vec<Folder> {
    colour_layers(cx)
        .iter()
        .map(|layer| {
            let mut used = BTreeMap::new();
            let colours = cx
                .points
                .iter()
                .skip(1)
                .map(|p| {
                    let (key, rgb) = layer.colour(p);
                    used.entry(key).or_insert(rgb);
                    rgb
                })
                .collect();
            Folder { name: layer.name(), visible: layer.visible(), legend: legend_html(layer.as_ref(), &used), colours }
        })
        .collect()
}

/// The whole document. `track`: the records with a valid fix, `points` the kept ones; `mode` the altitude mode
/// of their heights.
pub(super) fn build_kml(
    flight: &Flight,
    track: &[&TelemetryRecord],
    points: &[KmlPoint],
    line: &[KmlPoint],
    mode: &str,
    href: HeightRef,
    extras: &KmlExtras,
) -> String {
    let cx = LayerInput { track, points, extras };
    let folders = colour_folders(&cx);
    let (signal_label, signal_unit, _) = signal_source(track);
    let descs: Vec<String> =
        points.iter().skip(1).map(|p| piece_description(p, href, (signal_label, signal_unit), extras)).collect();
    let styles: BTreeSet<[u8; 3]> = folders.iter().flat_map(|f| f.colours.iter().copied()).collect();

    let mut out = String::with_capacity(points.len() * folders.len() * 640 + 4096);
    out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    out.push_str(CREDIT);
    out.push_str("\n<kml xmlns=\"http://www.opengis.net/kml/2.2\">\n<Document>\n");
    let _ = writeln!(out, "<name>{}</name>", xml_escape(&flight_name(flight)));
    let _ = writeln!(out, "<description>{}</description>", xml_escape(&flight_description(flight, &extras.units)));
    for rgb in &styles {
        let _ = writeln!(
            out,
            "<Style id=\"c{}\"><LineStyle><color>{}</color><width>{LINE_WIDTH}</width></LineStyle></Style>",
            hex(*rgb),
            kml_color(*rgb)
        );
    }
    let mission = extras.mission.as_ref().filter(|m| !m.points.is_empty() || m.paths.iter().any(|p| p.len() >= 2));
    if let Some(m) = mission {
        let c = kml_color(parse_hex(&m.color).unwrap_or([0x37, 0xa8, 0xdb]));
        let _ = writeln!(
            out,
            "<Style id=\"missionWp\"><IconStyle><color>{c}</color><scale>0.8</scale></IconStyle></Style>\n<Style id=\"missionPath\"><LineStyle><color>{c}</color><width>{LINE_WIDTH}</width></LineStyle></Style>"
        );
    }

    // KML 2.2 element order: name, visibility, description, styleUrl, geometry.
    if line.len() >= 2 {
        // No style at all: what a file does not colour, the viewer (and Kite's track palette) does.
        let coords: Vec<String> = line.iter().map(coord).collect();
        let _ = writeln!(
            out,
            "<Folder><name>Track</name><visibility>1</visibility><Placemark><name>Flight Track</name><LineString><altitudeMode>{mode}</altitudeMode><coordinates>{}</coordinates></LineString></Placemark></Folder>",
            coords.join(" ")
        );
    }
    for f in &folders {
        let vis = u8::from(f.visible);
        let _ = writeln!(
            out,
            "<Folder><name>{}</name><visibility>{vis}</visibility><description><![CDATA[{}]]></description>",
            f.name, f.legend
        );
        // The pieces carry the hidden state too: a viewer may take a folder's check box from its children.
        let child_vis = if f.visible { "" } else { "<visibility>0</visibility>" };
        for (i, rgb) in f.colours.iter().enumerate() {
            let (a, b) = (&points[i], &points[i + 1]);
            let _ = writeln!(
                out,
                "<Placemark><name>{}</name>{child_vis}<description><![CDATA[{}]]></description><styleUrl>#c{}</styleUrl><LineString><altitudeMode>{mode}</altitudeMode><coordinates>{} {}</coordinates></LineString></Placemark>",
                flight_time(b.r.timestamp_ms),
                descs[i],
                hex(*rgb),
                coord(a),
                coord(b)
            );
        }
        out.push_str("</Folder>\n");
    }

    if let Some(m) = mission {
        mission_folder(&mut out, m);
    }
    out.push_str("</Document>\n</kml>\n");
    out
}

fn mission_folder(out: &mut String, m: &KmlMission) {
    let paths: Vec<&Vec<MissionVertex>> = m.paths.iter().filter(|p| p.len() >= 2).collect();
    let (mode, extrude, tessellate) = match m.heights {
        MissionHeights::Msl => ("absolute", "<extrude>1</extrude>", ""),
        MissionHeights::Ground => ("clampToGround", "", "<tessellate>1</tessellate>"),
    };
    let height = |h: f64| if m.heights == MissionHeights::Msl { h } else { 0.0 };
    let _ = writeln!(
        out,
        "<Folder><name>Mission</name><visibility>1</visibility><description>{}</description>",
        xml_escape(&m.name)
    );
    for (k, path) in paths.iter().enumerate() {
        let coords: Vec<String> =
            path.iter().map(|v| format!("{:.7},{:.7},{:.1}", v.lon, v.lat, height(v.height))).collect();
        let name = if paths.len() > 1 { format!("Path {}", k + 1) } else { "Path".to_string() };
        let _ = writeln!(
            out,
            "<Placemark><name>{name}</name><styleUrl>#missionPath</styleUrl><LineString>{tessellate}<altitudeMode>{mode}</altitudeMode><coordinates>{}</coordinates></LineString></Placemark>",
            coords.join(" ")
        );
    }
    for p in &m.points {
        let desc = html_table(p.rows.iter().map(|(k, v)| (k.as_str(), v.clone())));
        let _ = writeln!(
            out,
            "<Placemark><name>{}</name><description><![CDATA[{desc}]]></description><styleUrl>#missionWp</styleUrl><Point>{extrude}<altitudeMode>{mode}</altitudeMode><coordinates>{:.7},{:.7},{:.1}</coordinates></Point></Placemark>",
            xml_escape(&p.label),
            p.lon,
            p.lat,
            height(p.height)
        );
    }
    out.push_str("</Folder>\n");
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn rec(t_ms: i64, lat: f64, lon: f64) -> TelemetryRecord {
        serde_json::from_value(json!({
            "id": 0, "flight_id": 0, "timestamp_ms": t_ms, "lat": lat, "lon": lon, "alt_m": 300.0,
        }))
        .expect("a telemetry record")
    }

    fn fixes(track: &[TelemetryRecord]) -> Vec<Fix<'_>> {
        track.iter().map(|r| Fix { r, h: 300.0 }).collect()
    }

    const M_PER_DEG: f64 = 111_195.0;

    #[test]
    fn thinning_keeps_four_hertz_at_most() {
        // 10 Hz at 10 m/s: one metre per record, so only the time gate decides.
        let track: Vec<TelemetryRecord> = (0..100).map(|i| rec(i * 100, 50.0 + i as f64 / M_PER_DEG, 8.0)).collect();
        let kept = kept_fixes(&fixes(&track));
        let gaps: Vec<i64> = kept.windows(2).map(|w| w[1].r.timestamp_ms - w[0].r.timestamp_ms).collect();
        assert!(gaps[..gaps.len() - 1].iter().all(|&g| g == 300), "{gaps:?}");
        assert_eq!(kept.first().unwrap().r.timestamp_ms, 0);
        assert_eq!(kept.last().unwrap().r.timestamp_ms, 9_900);
    }

    #[test]
    fn a_standstill_gives_no_pile_of_pieces_and_the_move_carries_the_newest_record() {
        // 60 s on the spot with 0.3 m of GPS wander, then 3 m per record northwards.
        let mut track: Vec<TelemetryRecord> =
            (0..600).map(|i| rec(i * 100, 50.0 + (i % 4) as f64 * 0.1 / M_PER_DEG, 8.0)).collect();
        track.extend((0..20).map(|k| rec(60_000 + k * 500, 50.0 + (k + 1) as f64 * 3.0 / M_PER_DEG, 8.0)));
        let kept = kept_fixes(&fixes(&track));
        let times: Vec<i64> = kept.iter().map(|f| f.r.timestamp_ms).collect();
        assert_eq!(times[0], 0);
        // The first record of the move, not one of the standstill.
        assert_eq!(times[1], 60_000);
        assert_eq!(kept.len(), 21);
    }

    #[test]
    fn a_long_track_raises_the_step_until_the_cap_fits() {
        let track: Vec<TelemetryRecord> = (0..36_000).map(|i| rec(i * 100, 50.0 + i as f64 * 2.0 / M_PER_DEG, 8.0)).collect();
        let fx = fixes(&track);
        let kept = kept_fixes(&fx);
        assert!(kept.len() - 1 <= MAX_PIECES, "{} pieces", kept.len() - 1);
        assert!(kept.len() - 1 > MAX_PIECES * 8 / 10, "the step overshot: {} pieces", kept.len() - 1);
        assert!(std::ptr::eq(kept.last().unwrap().r, fx.last().unwrap().r));
    }

    /// Within one count per channel: a browser may round a .5 the other way.
    fn near(a: [u8; 3], b: [u8; 3]) -> bool {
        a.iter().zip(b).all(|(x, y)| x.abs_diff(y) <= 1)
    }

    #[test]
    fn colours_match_the_frontend_formulas() {
        // hsl(234, 80%, 50%), hsl(114, 80%, 50%), hsl(6, 80%, 50%), hsl(63, 80%, 45%).
        assert!(near(heat_rgb(0), [26, 46, 230]), "{:?}", heat_rgb(0));
        assert!(near(heat_rgb(10), [46, 230, 26]), "{:?}", heat_rgb(10));
        assert!(near(heat_rgb(19), [230, 46, 26]), "{:?}", heat_rgb(19));
        assert!(near(signal_rgb(10), [197, 207, 23]), "{:?}", signal_rgb(10));
        assert_eq!(kml_color([0x11, 0x22, 0x33]), "ff332211");
        assert_eq!(quantize(60.0, 0.0, 120.0), 10);
        assert_eq!(quantize(130.0, 0.0, 120.0), 19);
        assert_eq!(quantize(5.0, 0.0, 0.0), 0);

        let track: Vec<TelemetryRecord> = [(0.0, Some(20.0), Some(50u8)), (60.0, None, Some(100)), (130.0, Some(10.0), None)]
            .iter()
            .enumerate()
            .map(|(i, &(alt, spd, lq))| {
                let mut r = rec(i as i64 * 1000, 50.0, 8.0);
                r.baro_alt_m = Some(alt);
                r.speed_ms = spd;
                r.link_quality = lq;
                r
            })
            .collect();
        let points: Vec<KmlPoint> = track.iter().map(|r| KmlPoint { r, h: 300.0, agl: Some(r.baro_alt_m.unwrap()) }).collect();
        let extras = KmlExtras { warn_altitude_m: 120.0, ..Default::default() };
        let records: Vec<&TelemetryRecord> = track.iter().collect();
        let cx = LayerInput { track: &records, points: &points, extras: &extras };
        let layers = colour_layers(&cx);
        let names: Vec<&str> = layers.iter().map(|l| l.name()).collect();
        assert_eq!(names, ["Flight mode", "Altitude", "AGL", "Speed", "Signal"]);
        let at = |layer: usize, i: usize| layers[layer].colour(&points[i]);
        // Altitude 60 of 120.
        assert_eq!(at(1, 1), (10, heat_rgb(10)));
        // Altitude above the limit: the top step; AGL: its own colour.
        assert_eq!(at(1, 2), (19, heat_rgb(19)));
        assert_eq!(at(2, 2), (STEPS, OVER_LIMIT_RGB));
        // Speed without a value sits at the slow end of 10 to 20, which is the red one.
        assert_eq!(at(3, 1), (0, heat_rgb(STEPS - 1)));
        assert_eq!(at(3, 0), (STEPS - 1, heat_rgb(0)));
        // LQ 50 to 100; a record without one sits at the bottom.
        assert_eq!(at(4, 1), (19, signal_rgb(19)));
        assert_eq!(at(4, 2), (0, signal_rgb(0)));
        assert!(layers.iter().all(|l| !l.visible()));
    }

    #[test]
    fn a_single_terrain_gap_is_bridged_and_a_longer_one_leaves_agl_out() {
        let track: Vec<TelemetryRecord> = (0..5).map(|i| rec(i * 1000, 50.0 + i as f64 * 10.0 / M_PER_DEG, 8.0)).collect();
        let fx = fixes(&track);
        let filled = fill_ground(&fx, &[Some(100.0), None, Some(110.0), Some(110.0), None]).expect("bridged");
        assert!((filled[1] - 105.0).abs() < 0.01, "{}", filled[1]);
        assert_eq!(filled[4], 110.0);
        assert!(fill_ground(&fx, &[Some(100.0), None, None, Some(110.0), Some(110.0)]).is_none());
        assert!(fill_ground(&fx, &[Some(100.0); 4]).is_none());
    }
}
