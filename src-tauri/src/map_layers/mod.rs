// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// Custom map layers: KML / KMZ bytes -> Kite's shape model (model.rs). The parser is the filter: it
// keeps what it knows and counts the rest; only unreadable input or an exceeded limit is an error.

mod combine;
mod kml;
mod kmz;
mod layers;
pub mod model;
mod store;
mod text;

use std::collections::BTreeMap;
use std::fmt;

pub use layers::{LayerInfo, LayerShapes, MapLayers};
pub use model::*;

/// Unpacked KML document.
pub const MAX_KML_BYTES: usize = 64 << 20;
pub const MAX_SHAPES: usize = 100_000;
/// Every valid vertex read, kept or not.
pub const MAX_VERTICES: usize = 2_000_000;
pub const MAX_FOLDERS: usize = 50_000;
/// Shared `Style` + `StyleMap` definitions.
pub const MAX_STYLES: usize = 50_000;
/// Element nesting, including markup inside descriptions.
pub const MAX_DEPTH: usize = 256;
/// Icon limits skip and count the icon instead of failing.
pub const MAX_ICON_BYTES: usize = 1 << 20;
pub const MAX_ICONS_TOTAL_BYTES: usize = 16 << 20;
pub const MAX_ICONS: usize = 256;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Limits {
    pub kml_bytes: usize,
    pub shapes: usize,
    pub vertices: usize,
    pub folders: usize,
    pub styles: usize,
    pub depth: usize,
    pub icon_bytes: usize,
    pub icons_total_bytes: usize,
    pub icons: usize,
}

impl Limits {
    pub const DEFAULT: Limits = Limits {
        kml_bytes: MAX_KML_BYTES,
        shapes: MAX_SHAPES,
        vertices: MAX_VERTICES,
        folders: MAX_FOLDERS,
        styles: MAX_STYLES,
        depth: MAX_DEPTH,
        icon_bytes: MAX_ICON_BYTES,
        icons_total_bytes: MAX_ICONS_TOTAL_BYTES,
        icons: MAX_ICONS,
    };
}

#[derive(Debug, PartialEq)]
pub enum LayerError {
    /// Neither a KML document nor a zip archive.
    NotKml,
    Malformed(String),
    BadArchive(String),
    NoKmlInArchive,
    TooLarge { what: &'static str, limit: u64 },
}

impl fmt::Display for LayerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotKml => f.write_str("not a KML or KMZ file"),
            Self::Malformed(e) => write!(f, "malformed KML: {e}"),
            Self::BadArchive(e) => write!(f, "unreadable KMZ archive: {e}"),
            Self::NoKmlInArchive => f.write_str("the KMZ archive contains no KML document"),
            Self::TooLarge { what, limit } => write!(f, "too large: more than {limit} {what}"),
        }
    }
}

impl std::error::Error for LayerError {}

/// Parses a KML or KMZ file; the kind is detected from the content, `file_name` only names the layer.
pub fn parse(file_name: &str, bytes: &[u8]) -> Result<LayerDoc, LayerError> {
    parse_with(file_name, bytes, &Limits::DEFAULT)
}

pub(crate) fn parse_with(file_name: &str, bytes: &[u8], limits: &Limits) -> Result<LayerDoc, LayerError> {
    let stem = file_stem(file_name);
    let mut ignored = Ignored::default();
    if kmz::is_zip(bytes) {
        let mut archive = kmz::Kmz::open(bytes)?;
        let (doc, extra_kml) = archive.main_document(limits)?;
        ignored.add_n("extraKml", extra_kml);
        let mut icons = kmz::Icons::new(Some(archive), limits);
        kml::parse(&doc, &stem, limits, &mut icons, ignored)
    } else {
        if bytes.len() > limits.kml_bytes {
            return Err(LayerError::TooLarge { what: "bytes of KML", limit: limits.kml_bytes as u64 });
        }
        let mut icons = kmz::Icons::new(None, limits);
        kml::parse(bytes, &stem, limits, &mut icons, ignored)
    }
}

fn file_stem(file_name: &str) -> String {
    let base = file_name.rsplit(['/', '\\']).next().unwrap_or(file_name);
    match base.rfind('.') {
        Some(dot) if dot > 0 => base[..dot].to_string(),
        _ => base.to_string(),
    }
}

/// Distinct unknown element names kept before the rest pile up under `element:*`.
const MAX_UNKNOWN_KINDS: usize = 64;

#[derive(Default)]
pub(crate) struct Ignored {
    counts: BTreeMap<String, u32>,
    unknown_kinds: usize,
}

impl Ignored {
    pub fn add(&mut self, kind: &str) {
        self.add_n(kind, 1);
    }

    pub fn add_n(&mut self, kind: &str, n: u32) {
        if n == 0 {
            return;
        }
        match self.counts.get_mut(kind) {
            Some(c) => *c = c.saturating_add(n),
            None => {
                self.counts.insert(kind.to_string(), n);
            }
        }
    }

    pub fn element(&mut self, local_name: &[u8]) {
        let name: String = String::from_utf8_lossy(local_name).chars().take(64).collect();
        let key = format!("element:{name}");
        if !self.counts.contains_key(&key) {
            if self.unknown_kinds >= MAX_UNKNOWN_KINDS {
                self.add("element:*");
                return;
            }
            self.unknown_kinds += 1;
        }
        self.add(&key);
    }

    pub fn into_vec(self) -> Vec<(String, u32)> {
        self.counts.into_iter().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn kml22(body: &str) -> String {
        format!(
            r#"<?xml version="1.0" encoding="UTF-8"?><kml xmlns="http://www.opengis.net/kml/2.2" xmlns:gx="http://www.google.com/kml/ext/2.2"><Document><name>Test</name>{body}</Document></kml>"#
        )
    }

    fn parse_ok(s: &str) -> LayerDoc {
        parse("dir/test.kml", s.as_bytes()).expect("parses")
    }

    fn ignored(doc: &LayerDoc, kind: &str) -> u32 {
        doc.report.ignored.iter().find(|(k, _)| k == kind).map_or(0, |(_, n)| *n)
    }

    fn style(doc: &LayerDoc, shape: usize) -> &ShapeStyle {
        &doc.styles[doc.shapes[shape].style as usize]
    }

    fn square(lon: f64, lat: f64, alt: f64, reverse: bool) -> String {
        let mut pts = [(lon, lat), (lon + 0.01, lat), (lon + 0.01, lat + 0.01), (lon, lat + 0.01), (lon, lat)];
        if reverse {
            pts.reverse();
        }
        pts.iter().map(|(x, y)| format!("{x},{y},{alt}")).collect::<Vec<_>>().join(" ")
    }

    fn polygon(coords: &str, mode: &str) -> String {
        format!(
            "<Placemark><Polygon><altitudeMode>{mode}</altitudeMode><outerBoundaryIs><LinearRing><coordinates>{coords}</coordinates></LinearRing></outerBoundaryIs></Polygon></Placemark>"
        )
    }

    fn kmz(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut w = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        for (name, data) in entries {
            w.start_file(*name, opts).expect("zip entry");
            w.write_all(data).expect("zip write");
        }
        w.finish().expect("zip finish").into_inner()
    }

    #[test]
    fn namespaces_and_prefixes_read_alike() {
        let body = "<Folder><name>F</name><Placemark><name>P</name><Point><coordinates>8.5,50.1,100</coordinates></Point></Placemark></Folder>";
        let prefixed = r#"<k:kml xmlns:k="http://www.opengis.net/kml/2.2"><k:Document><k:name>D</k:name><k:Folder><k:name>F</k:name><k:Placemark><k:name>P</k:name><k:Point><k:coordinates>8.5,50.1,100</k:coordinates></k:Point></k:Placemark></k:Folder></k:Document></k:kml>"#;
        let docs = [
            format!(r#"<kml xmlns="http://earth.google.com/kml/2.0"><Document><name>D</name>{body}</Document></kml>"#),
            format!(r#"<kml xmlns="http://earth.google.com/kml/2.1"><Document><name>D</name>{body}</Document></kml>"#),
            prefixed.to_string(),
        ];
        for src in &docs {
            let doc = parse_ok(src);
            assert_eq!(doc.name, "D");
            assert_eq!(doc.folders.len(), 2);
            assert_eq!((doc.folders[1].name.as_str(), doc.folders[1].parent, doc.folders[1].depth), ("F", Some(0), 1));
            assert_eq!(doc.shapes.len(), 1);
            assert_eq!(doc.shapes[0].folder, 1);
            assert_eq!(doc.shapes[0].name, "P");
            assert_eq!(doc.shapes[0].geom, Geometry::Point { pos: [8.5, 50.1, 100.0] });
            assert!(doc.report.ignored.is_empty(), "{:?}", doc.report.ignored);
        }
    }

    #[test]
    fn altitude_modes_and_gx_extensions() {
        let doc = parse_ok(&kml22(
            "<Placemark><LineString><gx:altitudeMode>relativeToSeaFloor</gx:altitudeMode><coordinates>8,50 9,51</coordinates></LineString></Placemark>\
             <Placemark><LineString><extrude>1</extrude><altitudeMode>absolute</altitudeMode><coordinates>8,50 9,51</coordinates></LineString></Placemark>\
             <Placemark><LineString><altitudeMode>relativeToGround</altitudeMode><coordinates>8,50 9,51</coordinates></LineString></Placemark>\
             <Placemark><LineString><coordinates>8,50 9,51</coordinates></LineString></Placemark>",
        ));
        let modes: Vec<(AltRef, bool)> = doc.shapes.iter().map(|s| (s.alt, s.extrude)).collect();
        assert_eq!(
            modes,
            [(AltRef::Ground, false), (AltRef::Msl, true), (AltRef::Agl, false), (AltRef::Ground, false)]
        );
    }

    #[test]
    fn gx_track_and_multitrack_become_lines() {
        let doc = parse_ok(&kml22(
            "<Placemark><gx:Track><altitudeMode>absolute</altitudeMode><when>2020-01-01T00:00:00Z</when>\
             <when>2020-01-01T00:00:01Z</when><gx:coord>8.0 50.0 120</gx:coord><gx:coord>8.1 50.1 130</gx:coord>\
             <gx:coord>bad 50 1</gx:coord><gx:angles>0 0 0</gx:angles></gx:Track></Placemark>\
             <Placemark><gx:MultiTrack><altitudeMode>relativeToGround</altitudeMode>\
             <gx:Track><gx:coord>8 50 1</gx:coord><gx:coord>8.1 50 2</gx:coord></gx:Track>\
             <gx:Track><gx:coord>9 50 1</gx:coord><gx:coord>9.1 50 2</gx:coord></gx:Track></gx:MultiTrack></Placemark>",
        ));
        assert_eq!(doc.report.lines, 3);
        assert_eq!(doc.shapes[0].geom, Geometry::Line { pts: vec![[8.0, 50.0, 120.0], [8.1, 50.1, 130.0]] });
        assert_eq!(doc.shapes[0].alt, AltRef::Msl);
        assert_eq!((doc.shapes[1].alt, doc.shapes[2].alt), (AltRef::Agl, AltRef::Agl));
        assert_eq!(doc.report.dropped_vertices, 1);
        assert!(doc.report.ignored.is_empty(), "{:?}", doc.report.ignored);
    }

    #[test]
    fn styles_late_inline_stylemap_and_colours() {
        let pt = "<Point><coordinates>8,50</coordinates></Point>";
        let doc = parse_ok(&kml22(&format!(
            "<Placemark><styleUrl>#late</styleUrl>{pt}</Placemark>\
             <Placemark><styleUrl>#map</styleUrl>{pt}</Placemark>\
             <Placemark><styleUrl>#late</styleUrl><Style><PolyStyle><fill>0</fill></PolyStyle></Style>{pt}</Placemark>\
             <Placemark><styleUrl>other.kml#x</styleUrl>{pt}</Placemark>\
             <Placemark><styleUrl>#nowhere</styleUrl>{pt}</Placemark>\
             <Placemark><Style><LineStyle><color>#FF00ff00</color><width>NaN</width></LineStyle><PolyStyle><color>zz</color><outline>false</outline></PolyStyle></Style>{pt}</Placemark>\
             <StyleMap id=\"map\"><Pair><key>highlight</key><styleUrl>#hl</styleUrl></Pair><Pair><key>normal</key><styleUrl>#late</styleUrl></Pair></StyleMap>\
             <Style id=\"late\"><LineStyle><color>7f0000ff</color><width>3</width></LineStyle><PolyStyle><color>7fff0000</color></PolyStyle><LabelStyle><scale>2</scale></LabelStyle></Style>\
             <Style id=\"hl\"><LineStyle><color>ffffffff</color></LineStyle></Style>"
        )));
        let late = style(&doc, 0);
        assert_eq!(late.line, Some([255, 0, 0, 127]));
        assert_eq!(late.width, Some(3.0));
        assert_eq!(late.fill, Some([0, 0, 255, 127]));
        assert!(late.fill_on && late.outline_on);
        assert_eq!(doc.shapes[1].style, doc.shapes[0].style);
        let merged = style(&doc, 2);
        assert_eq!((merged.line, merged.fill_on), (Some([255, 0, 0, 127]), false));
        assert_eq!(*style(&doc, 3), ShapeStyle::default());
        assert_eq!(*style(&doc, 4), ShapeStyle::default());
        let inline = style(&doc, 5);
        assert_eq!((inline.line, inline.width, inline.fill, inline.outline_on), (Some([0, 255, 0, 255]), None, None, false));
        assert_eq!(doc.styles.len(), 4);
        assert_eq!((ignored(&doc, "externalStyle"), ignored(&doc, "missingStyle"), ignored(&doc, "labelStyle")), (1, 1, 1));
    }

    #[test]
    fn polygon_with_hole_and_spaced_coordinates() {
        let doc = parse_ok(&kml22(
            "<Placemark><Polygon><outerBoundaryIs><LinearRing><coordinates>\n  8.0, 50.0, 0  8.1, 50.0, 0\n\t8.1 ,50.1,0 8.0,50.1 8.0,50.0,0\n</coordinates></LinearRing></outerBoundaryIs>\
             <innerBoundaryIs><LinearRing><coordinates>8.02,50.02 8.05,50.02 8.05,50.05 8.02,50.02</coordinates></LinearRing></innerBoundaryIs>\
             <innerBoundaryIs><LinearRing><coordinates>8.06,50.06 8.07,50.07</coordinates></LinearRing></innerBoundaryIs></Polygon></Placemark>\
             <Placemark><LineString><coordinates>8,50 999,50 8.1,50.1 abc,1 8.2 1,2,3,4</coordinates></LineString></Placemark>\
             <Placemark><LineString><coordinates>8,50 8,91</coordinates></LineString></Placemark>",
        ));
        let Geometry::Area { outer, holes } = &doc.shapes[0].geom else { panic!("area expected") };
        assert_eq!(outer.len(), 5);
        assert_eq!(outer[1], [8.1, 50.0, 0.0]);
        assert_eq!(outer[3], [8.0, 50.1, 0.0]);
        assert_eq!(holes.len(), 1);
        assert_eq!(holes[0].len(), 4);
        assert_eq!(doc.shapes[0].plan, PlanFlag::Normal);
        assert_eq!(doc.shapes[1].geom, Geometry::Line { pts: vec![[8.0, 50.0, 0.0], [8.1, 50.1, 0.0]] });
        assert_eq!(doc.shapes.len(), 2);
        // 999 lon, abc, lone 8.2, the 4-tuple, lat 91.
        assert_eq!(doc.report.dropped_vertices, 5);
        // The 2-vertex hole and the 1-vertex line.
        assert_eq!(doc.report.dropped_geometries, 2);
        assert_eq!(doc.bounds, Some([8.0, 50.0, 8.1, 50.1]));
    }

    #[test]
    fn multigeometry_gives_one_shape_per_member() {
        let doc = parse_ok(&kml22(
            "<Placemark><name>multi</name><description>d</description><styleUrl>#s</styleUrl><MultiGeometry>\
             <Point><coordinates>8,50</coordinates></Point><LineString><coordinates>8,50 9,51</coordinates></LineString>\
             <MultiGeometry><Point><coordinates>9,51</coordinates></Point></MultiGeometry></MultiGeometry></Placemark>\
             <Style id=\"s\"><LineStyle><width>2</width></LineStyle></Style>",
        ));
        assert_eq!(doc.shapes.len(), 3);
        assert!(doc.shapes.iter().all(|s| s.name == "multi" && s.text == "d" && s.style == doc.shapes[0].style));
        assert_eq!((doc.report.points, doc.report.lines), (2, 1));
    }

    #[test]
    fn walls_and_floor_ceiling_pairs_are_flagged() {
        let wall = "8,50,0 8.01,50,0 8.01,50,500 8,50,500 8,50,0";
        let doc = parse_ok(&kml22(&format!(
            "<Folder><name>A</name>{}{}{}</Folder><Folder><name>B</name>{}</Folder>",
            polygon(wall, "absolute"),
            polygon(&square(8.0, 50.0, 0.0, false), "clampToGround"),
            polygon(&square(8.0, 50.0, 500.0, true), "absolute"),
            polygon(&square(8.0, 50.0, 500.0, false), "absolute"),
        )));
        let plans: Vec<PlanFlag> = doc.shapes.iter().map(|s| s.plan).collect();
        assert_eq!(plans, [PlanFlag::NoArea, PlanFlag::Normal, PlanFlag::Duplicate, PlanFlag::Normal]);
        assert_eq!((doc.report.no_area, doc.report.duplicates, doc.report.areas), (1, 1, 4));
    }

    #[test]
    fn html_description_and_extended_data_become_text() {
        let doc = parse_ok(&kml22(
            "<Placemark><name>CTR</name><description><![CDATA[<table><tr><td>Class</td><td>D</td></tr>\
             <tr><td>Lower</td><td>GND</td></tr></table><a href=\"http://example.org\">chart</a>]]></description>\
             <ExtendedData><Data name=\"ICAO\"><value>EDDF</value></Data><Data name=\"x\"><displayName>Upper</displayName>\
             <value>FL 100</value></Data><SchemaData schemaUrl=\"#s\"><SimpleData name=\"type\">CTR</SimpleData></SchemaData>\
             </ExtendedData><Point><coordinates>8,50</coordinates></Point></Placemark>\
             <Placemark><description>&lt;b&gt;Bold&lt;/b&gt;&lt;br&gt;Second</description><Point><coordinates>8,50</coordinates></Point></Placemark>\
             <Placemark><description><b>raw</b><br/>html</description><Point><coordinates>8,50</coordinates></Point></Placemark>",
        ));
        assert_eq!(doc.shapes[0].text, "Class: D\nLower: GND\nchart\nICAO: EDDF\nUpper: FL 100\ntype: CTR");
        assert!(!doc.shapes[0].text.contains("example.org"));
        assert_eq!(doc.shapes[1].text, "Bold\nSecond");
        assert_eq!(doc.shapes[2].text, "raw\nhtml");
    }

    #[test]
    fn folder_visibility_is_read_and_document_or_placemark_visibility_is_not() {
        let doc = parse_ok(&format!(
            r#"<kml xmlns="http://www.opengis.net/kml/2.2"><Document><visibility>0</visibility><name>D</name>
               <Folder><name>Off</name><visibility>0</visibility><Folder><name>Inner</name></Folder></Folder>
               <Folder><visibility>false</visibility><name>Off too</name></Folder><Folder><name>On</name><visibility>1</visibility></Folder>
               <Folder><name>Unreadable</name><visibility>maybe</visibility><Placemark><visibility>0</visibility>{}</Placemark></Folder></Document></kml>"#,
            "<Point><coordinates>8,50</coordinates></Point>"
        ));
        let vis: Vec<(&str, bool)> = doc.folders.iter().map(|f| (f.name.as_str(), f.visible)).collect();
        assert_eq!(vis, [("D", true), ("Off", false), ("Inner", true), ("Off too", false), ("On", true), ("Unreadable", true)]);
        assert_eq!(doc.shapes.len(), 1);
        assert!(doc.report.ignored.is_empty(), "{:?}", doc.report.ignored);
    }

    #[test]
    fn double_escaped_and_undeclared_entities_in_names() {
        let doc = parse_ok(&kml22(
            "<Folder><name>Luftr&amp;auml;ume</name></Folder><Folder><name>Luftr&auml;ume &amp; mehr</name></Folder>",
        ));
        assert_eq!(doc.folders[1].name, "Luftr\u{e4}ume");
        assert_eq!(doc.folders[2].name, "Luftr\u{e4}ume & mehr");
    }

    #[test]
    fn icon_scales_including_the_denormal() {
        let pt = "<Point><coordinates>8,50</coordinates></Point>";
        let scales = ["4.2e-38", "NaN", "1e30", "-3", "0.1", "1.5", "bogus"];
        let body: String = scales
            .iter()
            .map(|s| format!("<Placemark><Style><IconStyle><color>80ffffff</color><scale>{s}</scale><Icon><href>http://maps.example/i.png</href></Icon></IconStyle></Style>{pt}</Placemark>"))
            .collect();
        let doc = parse_ok(&kml22(&body));
        let got: Vec<(f32, bool)> = (0..scales.len()).map(|i| (style(&doc, i).icon_scale, style(&doc, i).icon_hidden)).collect();
        assert_eq!(got, [(1.0, true), (1.0, false), (4.0, false), (1.0, true), (0.25, false), (1.5, false), (1.0, false)]);
        assert!(doc.styles.iter().all(|s| s.icon.is_none() && s.icon_color == Some([255, 255, 255, 128])));
        assert_eq!(ignored(&doc, "remoteIcon"), 1);
    }

    #[test]
    fn unsupported_content_is_counted_and_harmless() {
        let doc = parse_ok(&kml22(
            "<open>1</open><Snippet>s</Snippet><NetworkLink><name>n</name><Link><href>http://example.org/x.kml</href></Link></NetworkLink>\
             <GroundOverlay><Icon><href>x.png</href></Icon><LatLonBox><north>1</north></LatLonBox></GroundOverlay>\
             <ScreenOverlay/><Region/><LookAt/><Foo><Bar/></Foo><gx:Tour/>\
             <Placemark><TimeStamp><when>2020</when></TimeStamp><Model/><Point><coordinates>8,50</coordinates></Point></Placemark>",
        ));
        assert_eq!(doc.shapes.len(), 1);
        for (kind, n) in [
            ("networkLink", 1),
            ("groundOverlay", 1),
            ("screenOverlay", 1),
            ("region", 1),
            ("view", 1),
            ("tour", 1),
            ("time", 1),
            ("model", 1),
            ("element:Foo", 1),
            ("missingIcon", 0),
        ] {
            assert_eq!(ignored(&doc, kind), n, "{kind}");
        }
    }

    #[test]
    fn kmz_reads_embedded_icons_only() {
        let png: &[u8] = b"\x89PNG\r\n\x1a\nfake-png-body";
        let icon = |id: &str, href: &str| format!("<Style id=\"{id}\"><IconStyle><Icon><href>{href}</href></Icon></IconStyle></Style>");
        let body = format!(
            "{}{}{}{}{}<Placemark><styleUrl>#a</styleUrl><Point><coordinates>8,50</coordinates></Point></Placemark>\
             <Placemark><styleUrl>#b</styleUrl><Point><coordinates>8,50</coordinates></Point></Placemark>\
             <Placemark><styleUrl>#c</styleUrl><Point><coordinates>8,50</coordinates></Point></Placemark>\
             <Placemark><styleUrl>#d</styleUrl><Point><coordinates>8,50</coordinates></Point></Placemark>\
             <Placemark><styleUrl>#e</styleUrl><Point><coordinates>8,50</coordinates></Point></Placemark>",
            icon("a", "files/icon.png"),
            icon("b", "http://maps.example/remote.png"),
            icon("c", "files/missing.png"),
            icon("d", "files/note.txt"),
            icon("e", "./files/../files/icon%2Epng"),
        );
        let doc_kml = kml22(&body);
        let bytes = kmz(&[
            ("files/icon.png", png),
            ("files/note.txt", b"hello"),
            ("doc.kml", doc_kml.as_bytes()),
            ("extra.kml", b"<kml/>"),
            ("sub/other.kml", b"<kml/>"),
        ]);
        // Detected by content: the extension says KML.
        let doc = parse("layer.kml", &bytes).expect("kmz parses");
        assert_eq!(doc.icons.len(), 1);
        assert_eq!((doc.icons[0].path.as_str(), doc.icons[0].mime, doc.icons[0].data.as_slice()), ("files/icon.png", "image/png", png));
        let icons: Vec<Option<u32>> = (0..5).map(|i| style(&doc, i).icon).collect();
        assert_eq!(icons, [Some(0), None, None, None, Some(0)]);
        assert_eq!(doc.report.icons, 1);
        for (kind, n) in [("remoteIcon", 1), ("missingIcon", 1), ("unsupportedIcon", 1), ("extraKml", 2)] {
            assert_eq!(ignored(&doc, kind), n, "{kind}");
        }

        let plain = parse_ok(&doc_kml);
        assert!(plain.icons.is_empty());
        assert_eq!((ignored(&plain, "missingIcon"), ignored(&plain, "remoteIcon")), (4, 1));
    }

    #[test]
    fn kmz_main_document_choice_and_errors() {
        let sub = kml22("<Style id=\"a\"><IconStyle><Icon><href>i.gif</href></Icon></IconStyle></Style><Placemark><styleUrl>#a</styleUrl><Point><coordinates>8,50</coordinates></Point></Placemark>");
        let bytes = kmz(&[("sub/i.gif", b"GIF89a...."), ("sub/main.kml", sub.as_bytes())]);
        let doc = parse("x.kmz", &bytes).expect("kml in a subfolder");
        assert_eq!((doc.icons.len(), doc.icons[0].path.as_str()), (1, "sub/i.gif"));

        let few = Limits { icons: 0, ..Limits::DEFAULT };
        let doc = parse_with("x.kmz", &bytes, &few).expect("icon limit is no error");
        assert_eq!((doc.icons.len(), ignored(&doc, "iconLimit")), (0, 1));

        assert_eq!(parse("x.kmz", &kmz(&[("a.txt", b"x")])).unwrap_err(), LayerError::NoKmlInArchive);
        assert!(matches!(parse("x.kmz", b"PK\x03\x04garbage"), Err(LayerError::BadArchive(_))));
    }

    #[test]
    fn absurd_heights_and_half_globe_edges_are_dropped() {
        let d = parse_ok(&kml22(concat!(
            "<Placemark><name>nodata</name><LineString><altitudeMode>absolute</altitudeMode>",
            "<coordinates>8,50,0 8.01,50,-3.4028235e38 8.02,50,100</coordinates></LineString></Placemark>",
            "<Placemark><name>antipodal</name><LineString><coordinates>0,0 180,0</coordinates></LineString></Placemark>",
            "<Placemark><name>ring</name><Polygon><outerBoundaryIs><LinearRing>",
            "<coordinates>0,0 1,0 1,1 179.5,0.2</coordinates></LinearRing></outerBoundaryIs></Polygon></Placemark>",
            "<Placemark><name>long run</name><Point><coordinates>1,2,3,4,5,6,7,8,9</coordinates></Point></Placemark>",
        )));
        assert_eq!(d.shapes.len(), 1);
        assert_eq!(d.shapes[0].name, "nodata");
        assert_eq!(d.shapes[0].geom, Geometry::Line { pts: vec![[8.0, 50.0, 0.0], [8.02, 50.0, 100.0]] });
        assert_eq!(d.report.dropped_vertices, 2);
        assert_eq!(d.report.dropped_geometries, 3);
    }

    #[test]
    fn limits_are_enforced() {
        let pts = "<Placemark><Point><coordinates>8,50</coordinates></Point></Placemark>".repeat(3);
        let src = kml22(&pts);
        let lim = |l: Limits| parse_with("t.kml", src.as_bytes(), &l).unwrap_err();
        assert_eq!(lim(Limits { shapes: 2, ..Limits::DEFAULT }), LayerError::TooLarge { what: "shapes", limit: 2 });
        assert_eq!(lim(Limits { vertices: 2, ..Limits::DEFAULT }), LayerError::TooLarge { what: "vertices", limit: 2 });
        assert!(matches!(lim(Limits { kml_bytes: 10, ..Limits::DEFAULT }), LayerError::TooLarge { .. }));
        assert!(matches!(lim(Limits { depth: 3, ..Limits::DEFAULT }), LayerError::TooLarge { .. }));
        let nested = kml22("<Folder><Folder></Folder></Folder>");
        let err = parse_with("t.kml", nested.as_bytes(), &Limits { folders: 2, ..Limits::DEFAULT }).unwrap_err();
        assert_eq!(err, LayerError::TooLarge { what: "folders", limit: 2 });
        let kmz_bytes = kmz(&[("doc.kml", src.as_bytes())]);
        assert!(matches!(parse_with("t.kmz", &kmz_bytes, &Limits { kml_bytes: 10, ..Limits::DEFAULT }), Err(LayerError::TooLarge { .. })));
    }

    #[test]
    fn malformed_and_truncated_input_fails_without_panic() {
        for bad in [
            "",
            "not xml at all",
            "<gpx></gpx>",
            "\u{1}\u{2}\u{3}",
            "<kml><Document><Placemark></Document></kml>",
            "<kml><Document><name>a</b></Document></kml>",
            "<kml><Docu",
            "<kml><Document><Placemark><name>x",
        ] {
            assert!(parse("t.kml", bad.as_bytes()).is_err(), "{bad:?}");
        }
        let full = kml22(
            "<Folder><name>Gr\u{fc}n &amp; mehr</name><Placemark><description><![CDATA[<b>x</b>]]></description>\
             <Polygon><outerBoundaryIs><LinearRing><coordinates>8,50 8.1,50 8.1,50.1 8,50</coordinates></LinearRing></outerBoundaryIs></Polygon></Placemark></Folder>",
        );
        let bytes = full.as_bytes();
        let end = full.rfind("</kml>").expect("closing tag") + "</kml>".len();
        for cut in 0..end {
            assert!(parse("t.kml", &bytes[..cut]).is_err(), "cut at {cut}");
        }
        assert!(parse("t.kml", bytes).is_ok());
    }

    #[test]
    fn encodings_bom_latin1_and_empty_document() {
        let mut latin1 = b"<?xml version=\"1.0\" encoding=\"ISO-8859-1\"?><kml><Document><name>Gr".to_vec();
        latin1.push(0xFC);
        latin1.extend_from_slice(b"n</name></Document></kml>");
        assert_eq!(parse("t.kml", &latin1).expect("latin-1").name, "Gr\u{fc}n");

        let bom = format!("\u{feff}{}", kml22(""));
        assert_eq!(parse("t.kml", bom.as_bytes()).expect("bom").name, "Test");

        let empty = parse("C:\\maps\\my.layer.kml", b"<kml/>").expect("empty kml");
        assert_eq!((empty.name.as_str(), empty.folders.len(), empty.shapes.len(), empty.bounds), ("my.layer", 1, 0, None));
    }

    /// Reads a real KML/KMZ named by KITE_KML_TEST_FILE and prints what came out.
    #[test]
    #[ignore]
    fn real_file_from_env() {
        let Ok(path) = std::env::var("KITE_KML_TEST_FILE") else {
            eprintln!("KITE_KML_TEST_FILE not set, skipping");
            return;
        };
        let bytes = std::fs::read(&path).expect("read KITE_KML_TEST_FILE");
        let t0 = std::time::Instant::now();
        let doc = parse(&path, &bytes).expect("real file parses");
        let elapsed = t0.elapsed();
        let r = &doc.report;
        let mut area_vertices = 0usize;
        let mut five_vertex_areas = 0usize;
        for s in &doc.shapes {
            if let Geometry::Area { outer, holes } = &s.geom {
                area_vertices += outer.len() + holes.iter().map(Vec::len).sum::<usize>();
                five_vertex_areas += usize::from(outer.len() == 5);
            }
        }
        println!("file: {} bytes, parsed in {elapsed:?}", bytes.len());
        println!("name: {:?}, shapes: {}, bounds: {:?}", doc.name, doc.shapes.len(), doc.bounds);
        println!("points {} lines {} areas {} | noArea {} duplicates {}", r.points, r.lines, r.areas, r.no_area, r.duplicates);
        println!("area vertices {area_vertices}, 5-vertex outer rings {five_vertex_areas}, extruded {}", doc.shapes.iter().filter(|s| s.extrude).count());
        println!(
            "folders {} (max depth {}), styles {}, icons {}",
            doc.folders.len(),
            doc.folders.iter().map(|f| f.depth).max().unwrap_or(0),
            doc.styles.len(),
            doc.icons.len()
        );
        println!("dropped vertices {} geometries {}, ignored {:?}", r.dropped_vertices, r.dropped_geometries, r.ignored);
        let modes = [AltRef::Ground, AltRef::Agl, AltRef::Msl].map(|m| doc.shapes.iter().filter(|s| s.alt == m).count());
        println!("alt ground/agl/msl {modes:?}");
        for (i, s) in doc.styles.iter().enumerate() {
            println!("style {i}: {s:?}");
        }
        if let Some(s) = doc.shapes.iter().find(|s| !s.text.is_empty()) {
            println!("sample {:?}:\n{}", s.name, s.text);
        }
    }
}
