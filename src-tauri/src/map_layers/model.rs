// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// Kite's normalised shape model of an imported map layer; serialised to the frontend as camelCase.

use serde::Serialize;

/// `[lon, lat, alt_m]`, the order the `aero` layers use.
pub type Coord = [f64; 3];

#[derive(Serialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct LayerDoc {
    pub name: String,
    /// Index 0 is the document root.
    pub folders: Vec<Folder>,
    pub styles: Vec<ShapeStyle>,
    pub icons: Vec<IconImage>,
    pub shapes: Vec<Shape>,
    /// `[min_lon, min_lat, max_lon, max_lat]` over every kept vertex.
    pub bounds: Option<[f64; 4]>,
    pub report: ImportReport,
}

#[derive(Serialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Folder {
    pub name: String,
    pub parent: Option<u32>,
    pub depth: u32,
    /// The Folder's own `<visibility>`; a Document is always visible.
    pub visible: bool,
}

#[derive(Serialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Shape {
    pub folder: u32,
    pub name: String,
    pub text: String,
    pub style: u32,
    pub geom: Geometry,
    pub alt: AltRef,
    pub extrude: bool,
    pub plan: PlanFlag,
}

#[derive(Serialize, Debug, Clone, PartialEq)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Geometry {
    Point { pos: Coord },
    Line { pts: Vec<Coord> },
    /// Rings as written in the file: closure is not guaranteed.
    Area { outer: Vec<Coord>, holes: Vec<Vec<Coord>> },
}

#[derive(Serialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub enum AltRef {
    #[default]
    Ground,
    Agl,
    Msl,
}

#[derive(Serialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub enum PlanFlag {
    #[default]
    Normal,
    /// Covers (almost) nothing in plan view, e.g. a vertical wall of a volume.
    NoArea,
    /// Same outline as an earlier area of the folder (floor and ceiling of one volume).
    Duplicate,
}

/// `None` = the file did not say; the frontend applies Kite's default.
#[derive(Serialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ShapeStyle {
    /// RGBA.
    pub line: Option<[u8; 4]>,
    pub width: Option<f32>,
    pub fill: Option<[u8; 4]>,
    pub fill_on: bool,
    pub outline_on: bool,
    pub icon: Option<u32>,
    /// RGBA tint of the icon.
    pub icon_color: Option<[u8; 4]>,
    pub icon_scale: f32,
    pub icon_hidden: bool,
}

impl Default for ShapeStyle {
    fn default() -> Self {
        Self {
            line: None,
            width: None,
            fill: None,
            fill_on: true,
            outline_on: true,
            icon: None,
            icon_color: None,
            icon_scale: 1.0,
            icon_hidden: false,
        }
    }
}

#[derive(Serialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct IconImage {
    /// Path inside the KMZ.
    pub path: String,
    pub mime: &'static str,
    #[serde(skip)]
    pub data: Vec<u8>,
}

#[derive(Serialize, Debug, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct ImportReport {
    pub points: u32,
    pub lines: u32,
    pub areas: u32,
    pub folders: u32,
    pub icons: u32,
    pub no_area: u32,
    pub duplicates: u32,
    pub dropped_vertices: u32,
    pub dropped_geometries: u32,
    /// What was left out, by kind, sorted by key. Unknown elements appear as `element:<localName>`.
    pub ignored: Vec<(String, u32)>,
}
