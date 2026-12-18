// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// OpenAIP provider: pages one country of one layer (the API has no geo query) and maps the
// raw v2 items into the aero models. Defensive parsing: every field optional.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde_json::Value;

use super::{
    airport_type_name, alt_label, datum_name, icao_class_name, obstacle_type_name, airspace_type_name,
    to_meters, AeroIssue, AltLimit, Airspace, Layer, LayerData, PointFeature,
};

const BASE: &str = "https://api.core.openaip.net/api";
const PAGE_LIMIT: u32 = 1000;
const MAX_PAGES: u32 = 100;

/// Exactly the top-level fields the parse functions below read; keep both in step and bump
/// `cache::FORMAT_VERSION` when a list changes.
pub fn fields(layer: Layer) -> &'static str {
    match layer {
        Layer::Airspaces => "_id,name,type,icaoClass,geometry,lowerLimit,upperLimit",
        Layer::Obstacles => "_id,name,type,geometry,elevation,height,osmTags",
        Layer::Airports => "_id,name,type,geometry,elevation",
        Layer::Rc => "_id,name,geometry,elevation,permittedAltitude,operator,electric,combustion,turbine",
    }
}

#[derive(Debug)]
pub enum FetchError {
    Http(AeroIssue, String),
    Cancelled,
}

pub fn client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .user_agent(crate::user_agent::user_agent("aero"))
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(30))
        .build()
        .map_err(|e| e.to_string())
}

pub fn classify_status(status: u16) -> AeroIssue {
    match status {
        401 | 403 => AeroIssue::KeyRejected,
        429 => AeroIssue::RateLimited,
        _ => AeroIssue::Failed,
    }
}

/// All raw items of one layer for one country. `progress(page, pages)` runs before each request
/// (`pages` is 0 until the first answer); `cancel` is checked between pages.
pub async fn fetch_country(
    client: &reqwest::Client,
    api_key: &str,
    country: &str,
    layer: Layer,
    cancel: &AtomicBool,
    progress: impl Fn(u32, u32),
) -> Result<Vec<Value>, FetchError> {
    let endpoint = layer.endpoint();
    let mut out = Vec::new();
    let mut page = 1u32;
    let mut pages = 0u32;
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(FetchError::Cancelled);
        }
        progress(page, pages);
        let resp = client
            .get(format!("{BASE}/{endpoint}"))
            .header("x-openaip-api-key", api_key)
            .query(&[
                ("country", country),
                ("fields", fields(layer)),
                ("page", &page.to_string()),
                ("limit", &PAGE_LIMIT.to_string()),
            ])
            .send()
            .await
            .map_err(|e| FetchError::Http(AeroIssue::Offline, format!("{endpoint} {country}: {e}")))?;
        let status = resp.status();
        if !status.is_success() {
            return Err(FetchError::Http(classify_status(status.as_u16()), format!("{endpoint} {country}: HTTP {status}")));
        }
        let mut root: Value = resp.json().await.map_err(|e| {
            let issue = if e.is_timeout() { AeroIssue::Offline } else { AeroIssue::Failed };
            FetchError::Http(issue, format!("{endpoint} {country}: {e}"))
        })?;
        // An answer without the list must not end up cached as an empty layer.
        let Some(items) = root.get_mut("items").and_then(Value::as_array_mut) else {
            return Err(FetchError::Http(AeroIssue::Failed, format!("{endpoint} {country}: answer without items")));
        };
        out.append(items);
        pages = root.get("totalPages").and_then(Value::as_u64).unwrap_or(1) as u32;
        if page >= pages {
            break;
        }
        if page >= MAX_PAGES {
            log::warn!("[aero] {endpoint} {country}: stopped at the {MAX_PAGES}-page cap of {pages} pages");
            break;
        }
        page += 1;
    }
    Ok(out)
}

pub fn parse_layer(layer: Layer, items: &[Value]) -> LayerData {
    match layer {
        Layer::Airspaces => LayerData::Airspaces(items.iter().filter_map(parse_airspace).collect()),
        Layer::Obstacles => LayerData::Points(items.iter().filter_map(|v| parse_point(v, "obstacle")).collect()),
        Layer::Airports => LayerData::Points(items.iter().filter_map(|v| parse_point(v, "airport")).collect()),
        Layer::Rc => LayerData::Points(items.iter().filter_map(|v| parse_point(v, "rc")).collect()),
    }
}

fn limit_from(v: &Value, key: &str) -> AltLimit {
    let o = v.get(key);
    let value = o.and_then(|x| x.get("value")).and_then(Value::as_f64).unwrap_or(0.0);
    let unit = o.and_then(|x| x.get("unit")).and_then(Value::as_i64).unwrap_or(1);
    let datum = o.and_then(|x| x.get("referenceDatum")).and_then(Value::as_i64).unwrap_or(1);
    AltLimit { value_m: to_meters(value, unit), datum: datum_name(datum), label: alt_label(value, unit, datum) }
}

fn parse_airspace(v: &Value) -> Option<Airspace> {
    let id = v.get("_id").and_then(Value::as_str)?.to_string();
    let type_id = v.get("type").and_then(Value::as_u64).unwrap_or(0) as u16;
    let icao_class = v.get("icaoClass").and_then(Value::as_i64).unwrap_or(8) as i32;
    let outlines = polygon_rings(v.get("geometry")?);
    if outlines.is_empty() {
        return None;
    }
    Some(Airspace {
        id,
        name: v.get("name").and_then(Value::as_str).unwrap_or("").to_string(),
        type_id,
        type_name: airspace_type_name(type_id),
        icao_class,
        icao_class_name: icao_class_name(icao_class),
        lower: limit_from(v, "lowerLimit"),
        upper: limit_from(v, "upperLimit"),
        outlines,
    })
}

/// Outer ring(s) of a GeoJSON Polygon / MultiPolygon as `[lon, lat]` lists (holes ignored).
fn polygon_rings(geom: &Value) -> Vec<Vec<[f64; 2]>> {
    let coords = geom.get("coordinates");
    let mut rings = Vec::new();
    match geom.get("type").and_then(Value::as_str).unwrap_or("") {
        "Polygon" => {
            if let Some(outer) = coords.and_then(Value::as_array).and_then(|a| a.first()) {
                if let Some(r) = ring(outer) {
                    rings.push(r);
                }
            }
        }
        "MultiPolygon" => {
            if let Some(polys) = coords.and_then(Value::as_array) {
                for poly in polys {
                    if let Some(outer) = poly.as_array().and_then(|a| a.first()) {
                        if let Some(r) = ring(outer) {
                            rings.push(r);
                        }
                    }
                }
            }
        }
        _ => {}
    }
    rings
}

fn ring(v: &Value) -> Option<Vec<[f64; 2]>> {
    let arr = v.as_array()?;
    let mut out = Vec::with_capacity(arr.len());
    for p in arr {
        let pa = p.as_array()?;
        out.push([pa.first()?.as_f64()?, pa.get(1)?.as_f64()?]);
    }
    if out.len() >= 3 {
        Some(out)
    } else {
        None
    }
}

fn elev_meters(v: &Value, key: &str) -> Option<f64> {
    let o = v.get(key)?;
    let value = o.get("value")?.as_f64()?;
    Some(to_meters(value, o.get("unit").and_then(Value::as_i64).unwrap_or(0)))
}

fn parse_point(v: &Value, kind: &'static str) -> Option<PointFeature> {
    let id = v.get("_id").and_then(Value::as_str)?.to_string();
    let geom = v.get("geometry")?;
    if geom.get("type").and_then(Value::as_str) != Some("Point") {
        return None;
    }
    let c = geom.get("coordinates").and_then(Value::as_array)?;
    let lon = c.first()?.as_f64()?;
    let lat = c.get(1)?.as_f64()?;
    let type_raw = v.get("type").and_then(Value::as_u64).map(|t| t as u16);
    let type_id = type_raw.unwrap_or(0);
    let mut subtype = match kind {
        "obstacle" => obstacle_type_name(type_id),
        "airport" => airport_type_name(type_id),
        _ => "",
    };
    let mut extra: HashMap<String, String> = HashMap::new();
    // Obstacles: OpenAIP's `type` is almost always 0 ("Obstacle") even for turbines — the OSM tags are
    // the authoritative source. Detect wind turbines from them and carry the operator for the popup.
    if kind == "obstacle" {
        if let Some(tags) = v.get("osmTags") {
            let is_wind = tags.get("generator:source").and_then(Value::as_str) == Some("wind")
                || tags.get("generator:method").and_then(Value::as_str) == Some("wind_turbine")
                || tags.get("value").and_then(Value::as_str) == Some("wind_turbine");
            if is_wind {
                subtype = "Wind Turbine";
            }
            if let Some(op) = tags.get("operator").and_then(Value::as_str).filter(|s| !s.is_empty()) {
                extra.insert("operator".into(), op.to_string());
            }
        }
    }
    if kind == "rc" {
        // `{value, unit, referenceDatum}` above ground; the popup shows metres.
        if let Some(a) = elev_meters(v, "permittedAltitude") {
            extra.insert("permittedAltitude".into(), format!("{}", a.round() as i64));
        }
        if let Some(o) = v.get("operator").and_then(Value::as_str).filter(|s| !s.is_empty()) {
            extra.insert("operator".into(), o.to_string());
        }
        for k in ["electric", "combustion", "turbine"] {
            if v.get(k).and_then(Value::as_bool) == Some(true) {
                extra.insert(k.into(), "1".into());
            }
        }
    }
    Some(PointFeature {
        id,
        kind,
        type_id: if kind == "rc" { None } else { type_raw },
        subtype,
        name: v.get("name").and_then(Value::as_str).unwrap_or("").to_string(),
        lat,
        lon,
        elevation_m: elev_meters(v, "elevation"),
        height_m: elev_meters(v, "height"),
        extra,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// Drop every top-level key that `fields(layer)` does not request, as the API does.
    fn reduce(layer: Layer, full: Value) -> Value {
        let keep: Vec<&str> = fields(layer).split(',').collect();
        let obj = full.as_object().unwrap().iter().filter(|(k, _)| keep.contains(&k.as_str()));
        Value::Object(obj.map(|(k, v)| (k.clone(), v.clone())).collect())
    }

    fn points(d: LayerData) -> Vec<PointFeature> {
        match d {
            LayerData::Points(p) => p,
            LayerData::Airspaces(_) => panic!("expected points"),
        }
    }

    #[test]
    fn airspace_from_reduced_item() {
        let item = reduce(Layer::Airspaces, json!({
            "_id": "as1", "name": "CTR STUTTGART", "type": 4, "icaoClass": 3, "country": "DE",
            "frequencies": [], "remarks": "dropped",
            "geometry": {"type": "Polygon", "coordinates": [[[9.0, 48.5], [9.4, 48.5], [9.4, 48.8], [9.0, 48.5]]]},
            "lowerLimit": {"value": 0, "unit": 1, "referenceDatum": 0},
            "upperLimit": {"value": 60, "unit": 6, "referenceDatum": 2},
        }));
        assert!(item.get("remarks").is_none());
        let LayerData::Airspaces(a) = parse_layer(Layer::Airspaces, &[item]) else { panic!() };
        assert_eq!(a.len(), 1);
        assert_eq!(a[0].id, "as1");
        assert_eq!(a[0].type_name, "CTR");
        assert_eq!(a[0].icao_class_name, "D");
        assert_eq!(a[0].lower.label, "0 ft GND");
        assert_eq!(a[0].upper.label, "FL60");
        assert!((a[0].upper.value_m - 1828.8).abs() < 0.01);
        assert_eq!(a[0].outlines[0].len(), 4);
    }

    #[test]
    fn obstacle_from_reduced_item() {
        let item = reduce(Layer::Obstacles, json!({
            "_id": "ob1", "name": "WEA 3", "type": 0, "country": "DE", "osmId": 1,
            "geometry": {"type": "Point", "coordinates": [8.5, 50.1]},
            "elevation": {"value": 310, "unit": 0, "referenceDatum": 1},
            "height": {"value": 199.5, "unit": 0, "referenceDatum": 0},
            "osmTags": {"generator:source": "wind", "operator": "Stadtwerke"},
        }));
        let p = points(parse_layer(Layer::Obstacles, &[item]));
        assert_eq!(p[0].subtype, "Wind Turbine");
        assert_eq!(p[0].type_id, Some(0));
        assert_eq!((p[0].lat, p[0].lon), (50.1, 8.5));
        assert_eq!(p[0].elevation_m, Some(310.0));
        assert_eq!(p[0].height_m, Some(199.5));
        assert_eq!(p[0].extra.get("operator").map(String::as_str), Some("Stadtwerke"));
    }

    #[test]
    fn airport_from_reduced_item() {
        let item = reduce(Layer::Airports, json!({
            "_id": "ap1", "name": "Egelsbach", "type": 2, "icaoCode": "EDFE", "runways": [],
            "geometry": {"type": "Point", "coordinates": [8.64, 49.96]},
            "elevation": {"value": 118, "unit": 0, "referenceDatum": 1},
        }));
        assert!(item.get("runways").is_none());
        let p = points(parse_layer(Layer::Airports, &[item]));
        assert_eq!(p[0].kind, "airport");
        assert_eq!(p[0].subtype, "Airfield");
        assert_eq!(p[0].elevation_m, Some(118.0));
        assert_eq!(p[0].height_m, None);
    }

    #[test]
    fn rc_airfield_from_reduced_item() {
        let item = reduce(Layer::Rc, json!({
            "_id": "rc1", "name": "MFC Wiese", "operator": "MFC", "electric": true, "combustion": false,
            "turbine": true, "remarks": "dropped",
            "permittedAltitude": {"value": 400, "unit": 1, "referenceDatum": 0},
            "geometry": {"type": "Point", "coordinates": [8.7, 50.2]},
        }));
        let p = points(parse_layer(Layer::Rc, &[item]));
        assert_eq!(p[0].kind, "rc");
        assert_eq!(p[0].type_id, None);
        assert_eq!(p[0].extra.get("operator").map(String::as_str), Some("MFC"));
        assert!(p[0].extra.contains_key("electric") && p[0].extra.contains_key("turbine"));
        assert!(!p[0].extra.contains_key("combustion"));
        assert_eq!(p[0].extra.get("permittedAltitude").map(String::as_str), Some("122"));
    }

    #[test]
    fn items_without_id_or_geometry_are_skipped() {
        let items = [json!({"name": "no id", "geometry": {"type": "Point", "coordinates": [1.0, 2.0]}}),
            json!({"_id": "x", "name": "no geometry"})];
        assert!(points(parse_layer(Layer::Airports, &items)).is_empty());
    }

    #[test]
    fn status_classification() {
        assert_eq!(classify_status(401), AeroIssue::KeyRejected);
        assert_eq!(classify_status(403), AeroIssue::KeyRejected);
        assert_eq!(classify_status(429), AeroIssue::RateLimited);
        assert_eq!(classify_status(500), AeroIssue::Failed);
    }
}
