// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// Several sources in one document: each sits under a top-level folder of its own, so the group rule
// (`Parsed::new`) gives one group per source.

use std::collections::BTreeMap;

use super::model::{Folder, Geometry, ImportReport, LayerDoc};
use super::{LayerError, Limits};

/// Line colours of flight tracks by their position in the layer (RGBA); index 0 is the file export's.
pub const TRACK_PALETTE: [[u8; 4]; 6] = [
    [255, 128, 0, 255],
    [0, 200, 255, 255],
    [255, 40, 160, 255],
    [120, 220, 40, 255],
    [255, 230, 0, 255],
    [170, 90, 255, 255],
];

/// Gives every line of `doc` the palette colour of position `index`.
pub fn paint_lines(doc: &mut LayerDoc, index: u32) {
    let color = TRACK_PALETTE[index as usize % TRACK_PALETTE.len()];
    for s in &doc.shapes {
        if matches!(s.geom, Geometry::Line { .. }) {
            if let Some(st) = doc.styles.get_mut(s.style as usize) {
                st.line = Some(color);
            }
        }
    }
}

/// `base_wrapped`: `base` is already a combination (one top-level folder per source). Fails over the
/// parser's limits; nothing is built then.
pub fn combine(
    base: &LayerDoc,
    base_wrapped: bool,
    added: &LayerDoc,
    name: String,
    limits: &Limits,
) -> Result<LayerDoc, LayerError> {
    let base_folders = base.folders.len() + usize::from(!base_wrapped);
    check(base_folders + added.folders.len(), limits.folders, "folders")?;
    check(base.shapes.len() + added.shapes.len(), limits.shapes, "shapes")?;
    check(vertices(base) + vertices(added), limits.vertices, "vertices")?;
    check(base.styles.len() + added.styles.len(), limits.styles, "style definitions")?;
    check(base.icons.len() + added.icons.len(), limits.icons, "icons")?;
    let icon_bytes = base.icons.iter().chain(&added.icons).map(|i| i.data.len()).sum();
    check(icon_bytes, limits.icons_total_bytes, "bytes of icons")?;

    let mut out = LayerDoc {
        name: name.clone(),
        folders: Vec::with_capacity(base_folders + added.folders.len()),
        styles: Vec::with_capacity(base.styles.len() + added.styles.len()),
        icons: Vec::with_capacity(base.icons.len() + added.icons.len()),
        shapes: Vec::with_capacity(base.shapes.len() + added.shapes.len()),
        bounds: None,
        report: ImportReport::default(),
    };
    if base_wrapped {
        out.folders.extend(base.folders.iter().cloned());
        out.shapes.extend(base.shapes.iter().cloned());
        out.styles.extend(base.styles.iter().cloned());
        out.icons.extend(base.icons.iter().cloned());
        out.bounds = base.bounds;
        out.report = base.report.clone();
    } else {
        out.folders.push(Folder { name: String::new(), parent: None, depth: 0 });
        append(&mut out, base);
    }
    append(&mut out, added);
    out.folders[0].name = name;
    let mut ignored: BTreeMap<String, u32> = BTreeMap::new();
    for (k, n) in base.report.ignored.iter().chain(&added.report.ignored) {
        let c = ignored.entry(k.clone()).or_insert(0);
        *c = c.saturating_add(*n);
    }
    out.report.ignored = ignored.into_iter().collect();
    out.report.folders = out.folders.len() as u32;
    out.report.icons = out.icons.len() as u32;
    Ok(out)
}

/// Adds `doc` under a new top-level folder named after it.
fn append(out: &mut LayerDoc, doc: &LayerDoc) {
    let folder_off = out.folders.len() as u32;
    let style_off = out.styles.len() as u32;
    let icon_off = out.icons.len() as u32;
    for (i, f) in doc.folders.iter().enumerate() {
        out.folders.push(if i == 0 {
            Folder { name: doc.name.clone(), parent: Some(0), depth: 1 }
        } else {
            Folder { name: f.name.clone(), parent: f.parent.map(|p| p + folder_off), depth: f.depth + 1 }
        });
    }
    out.styles.extend(doc.styles.iter().map(|s| {
        let mut s = s.clone();
        s.icon = s.icon.map(|i| i + icon_off);
        s
    }));
    out.icons.extend(doc.icons.iter().cloned());
    out.shapes.extend(doc.shapes.iter().map(|s| {
        let mut s = s.clone();
        s.folder += folder_off;
        s.style += style_off;
        s
    }));
    out.bounds = match (out.bounds, doc.bounds) {
        (Some(a), Some(b)) => Some([a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]),
        (a, b) => a.or(b),
    };
    let (r, d) = (&mut out.report, &doc.report);
    r.points = r.points.saturating_add(d.points);
    r.lines = r.lines.saturating_add(d.lines);
    r.areas = r.areas.saturating_add(d.areas);
    r.no_area = r.no_area.saturating_add(d.no_area);
    r.duplicates = r.duplicates.saturating_add(d.duplicates);
    r.dropped_vertices = r.dropped_vertices.saturating_add(d.dropped_vertices);
    r.dropped_geometries = r.dropped_geometries.saturating_add(d.dropped_geometries);
}

fn vertices(doc: &LayerDoc) -> usize {
    doc.shapes
        .iter()
        .map(|s| match &s.geom {
            Geometry::Point { .. } => 1,
            Geometry::Line { pts } => pts.len(),
            Geometry::Area { outer, holes } => outer.len() + holes.iter().map(Vec::len).sum::<usize>(),
        })
        .sum()
}

fn check(n: usize, limit: usize, what: &'static str) -> Result<(), LayerError> {
    if n > limit {
        return Err(LayerError::TooLarge { what, limit: limit as u64 });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map_layers::{parse, PlanFlag};
    use std::io::Write;

    fn kml(name: &str, body: &str) -> String {
        format!(r#"<?xml version="1.0" encoding="UTF-8"?><kml xmlns="http://www.opengis.net/kml/2.2"><Document><name>{name}</name>{body}</Document></kml>"#)
    }

    fn styled_pt(style: &str, lon: f64) -> String {
        format!("<Placemark><styleUrl>#{style}</styleUrl><Point><coordinates>{lon},50</coordinates></Point></Placemark>")
    }

    fn kmz_with_icon(name: &str, png: &[u8]) -> LayerDoc {
        let body = format!(
            "<Style id=\"i\"><IconStyle><Icon><href>i.png</href></Icon></IconStyle></Style>\
             <Style id=\"l\"><LineStyle><width>2</width></LineStyle></Style>\
             <Folder><name>F</name><Folder><name>G</name>{}</Folder>{}</Folder>",
            styled_pt("i", 9.0),
            styled_pt("l", 10.0)
        );
        let doc = kml(name, &body);
        let mut w = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        let opts = zip::write::SimpleFileOptions::default();
        for (n, data) in [("doc.kml", doc.as_bytes()), ("i.png", png)] {
            w.start_file(n, opts).unwrap();
            w.write_all(data).unwrap();
        }
        parse("x.kmz", &w.finish().unwrap().into_inner()).unwrap()
    }

    #[test]
    fn folders_styles_and_icons_are_reindexed() {
        let a = kmz_with_icon("A", b"\x89PNG\r\n\x1a\naaaa");
        let b = kmz_with_icon("B", b"\x89PNG\r\n\x1a\nbbbb");
        let c = combine(&a, false, &b, "A + 1".into(), &Limits::DEFAULT).unwrap();

        let folders: Vec<(&str, Option<u32>, u32)> = c.folders.iter().map(|f| (f.name.as_str(), f.parent, f.depth)).collect();
        assert_eq!(
            folders,
            [("A + 1", None, 0), ("A", Some(0), 1), ("F", Some(1), 2), ("G", Some(2), 3), ("B", Some(0), 1), ("F", Some(4), 2), ("G", Some(5), 3)]
        );
        assert_eq!(c.shapes.iter().map(|s| s.folder).collect::<Vec<_>>(), [3, 2, 6, 5]);
        assert_eq!(c.styles.len(), a.styles.len() * 2);
        for (i, s) in c.shapes.iter().enumerate() {
            let src = if i < 2 { &a } else { &b };
            let orig = &src.styles[src.shapes[i % 2].style as usize];
            let got = &c.styles[s.style as usize];
            assert_eq!((got.width, got.icon.is_some()), (orig.width, orig.icon.is_some()));
        }
        let icon_of = |shape: usize| c.styles[c.shapes[shape].style as usize].icon.unwrap();
        assert_eq!((icon_of(0), icon_of(2)), (0, 1));
        assert_eq!(c.icons[1].data, b"\x89PNG\r\n\x1a\nbbbb");
        assert_eq!(c.bounds, Some([9.0, 50.0, 10.0, 50.0]));
        assert_eq!((c.report.points, c.report.folders, c.report.icons), (4, 7, 2));
    }

    #[test]
    fn reports_add_up_and_ignored_kinds_merge() {
        let a = parse("a.kml", kml("A", "<Region/><LookAt/><Placemark><Point><coordinates>8,50</coordinates></Point></Placemark>").as_bytes()).unwrap();
        let b = parse("b.kml", kml("B", "<Region/><Placemark><LineString><coordinates>8,50 999,50 9,51</coordinates></LineString></Placemark>").as_bytes()).unwrap();
        let c = combine(&a, false, &b, "A + 1".into(), &Limits::DEFAULT).unwrap();
        assert_eq!((c.report.points, c.report.lines, c.report.dropped_vertices), (1, 1, 1));
        assert_eq!(c.report.ignored, [("region".to_string(), 2), ("view".to_string(), 1)]);
        assert_eq!(c.bounds, Some([8.0, 50.0, 9.0, 51.0]));

        // A third source onto a combination adds one top-level folder only.
        let d = combine(&c, true, &a, "A + 2".into(), &Limits::DEFAULT).unwrap();
        let top: Vec<&str> = d.folders.iter().filter(|f| f.parent == Some(0)).map(|f| f.name.as_str()).collect();
        assert_eq!(top, ["A", "B", "A"]);
        assert_eq!((d.name.as_str(), d.folders[0].name.as_str(), d.report.points), ("A + 2", "A + 2", 2));
    }

    #[test]
    fn plan_flags_stay_as_parsed() {
        let sq = "8,50,0 8.01,50,0 8.01,50.01,0 8,50.01,0 8,50,0";
        let poly = format!("<Placemark><Polygon><outerBoundaryIs><LinearRing><coordinates>{sq}</coordinates></LinearRing></outerBoundaryIs></Polygon></Placemark>");
        let a = parse("a.kml", kml("A", &format!("{poly}{poly}")).as_bytes()).unwrap();
        let c = combine(&a, false, &a, "A + 1".into(), &Limits::DEFAULT).unwrap();
        let plans: Vec<PlanFlag> = c.shapes.iter().map(|s| s.plan).collect();
        assert_eq!(plans, [PlanFlag::Normal, PlanFlag::Duplicate, PlanFlag::Normal, PlanFlag::Duplicate]);
    }

    #[test]
    fn limits_hold_for_the_combination() {
        let a = parse("a.kml", kml("A", &styled_pt("x", 8.0).repeat(2)).as_bytes()).unwrap();
        let lim = |l: Limits| combine(&a, false, &a, "n".into(), &l).unwrap_err();
        assert_eq!(lim(Limits { shapes: 3, ..Limits::DEFAULT }), LayerError::TooLarge { what: "shapes", limit: 3 });
        assert_eq!(lim(Limits { vertices: 3, ..Limits::DEFAULT }), LayerError::TooLarge { what: "vertices", limit: 3 });
        // Root + one wrapper per source.
        assert_eq!(lim(Limits { folders: 2, ..Limits::DEFAULT }), LayerError::TooLarge { what: "folders", limit: 2 });
        assert!(combine(&a, false, &a, "n".into(), &Limits { shapes: 4, vertices: 4, folders: 3, ..Limits::DEFAULT }).is_ok());
        let i = kmz_with_icon("I", b"\x89PNG\r\n\x1a\n1234");
        let err = combine(&i, false, &i, "n".into(), &Limits { icons: 1, ..Limits::DEFAULT }).unwrap_err();
        assert_eq!(err, LayerError::TooLarge { what: "icons", limit: 1 });
        let err = combine(&i, false, &i, "n".into(), &Limits { icons_total_bytes: 20, ..Limits::DEFAULT }).unwrap_err();
        assert_eq!(err, LayerError::TooLarge { what: "bytes of icons", limit: 20 });
    }

    #[test]
    fn lines_get_the_palette_colour_of_their_position() {
        let src = kml("T", "<Style id=\"s\"><LineStyle><color>ff0080ff</color></LineStyle></Style><Placemark><styleUrl>#s</styleUrl><LineString><coordinates>8,50 9,51</coordinates></LineString></Placemark>");
        let mut d = parse("t.kml", src.as_bytes()).unwrap();
        assert_eq!(d.styles[0].line, Some(TRACK_PALETTE[0]));
        paint_lines(&mut d, 7);
        assert_eq!(d.styles[0].line, Some(TRACK_PALETTE[1]));
    }
}
