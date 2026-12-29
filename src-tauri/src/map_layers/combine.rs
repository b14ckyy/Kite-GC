// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// Several sources in one document: each sits under a top-level folder of its own, so the group rule
// (`Parsed::new`) gives one group per source.

use std::collections::{BTreeMap, HashMap};

use super::model::{Folder, Geometry, ImportReport, LayerDoc, PlanFlag, Shape};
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

/// Lines the file gives no colour of their own get the palette colour; a coloured line keeps its own. The
/// painted style is a copy: a point sharing the uncoloured style stays as it was.
pub fn paint_lines(doc: &mut LayerDoc, index: u32) {
    let color = TRACK_PALETTE[index as usize % TRACK_PALETTE.len()];
    let mut painted: HashMap<u32, u32> = HashMap::new();
    for i in 0..doc.shapes.len() {
        let old = doc.shapes[i].style;
        let uncoloured = doc.styles.get(old as usize).is_some_and(|st| st.line.is_none());
        if !matches!(doc.shapes[i].geom, Geometry::Line { .. }) || !uncoloured {
            continue;
        }
        let new = match painted.get(&old) {
            Some(&n) => n,
            None => {
                let mut st = doc.styles[old as usize].clone();
                st.line = Some(color);
                doc.styles.push(st);
                let n = (doc.styles.len() - 1) as u32;
                painted.insert(old, n);
                n
            }
        };
        doc.shapes[i].style = new;
    }
}

/// Per folder: it or a folder above it is hidden by the file. Parents come before their children.
pub fn hidden_folders(doc: &LayerDoc) -> Vec<bool> {
    let mut hidden: Vec<bool> = Vec::with_capacity(doc.folders.len());
    for f in &doc.folders {
        let above = f.parent.and_then(|p| hidden.get(p as usize).copied()).unwrap_or(false);
        hidden.push(above || !f.visible);
    }
    hidden
}

/// The shapes a combination keeps: a source's own groups get no switch there, so what its file hides stays out.
fn kept_shapes(doc: &LayerDoc) -> Vec<&Shape> {
    let hidden = hidden_folders(doc);
    doc.shapes.iter().filter(|s| !hidden.get(s.folder as usize).copied().unwrap_or(false)).collect()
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
    let base_shapes: Vec<&Shape> = if base_wrapped { base.shapes.iter().collect() } else { kept_shapes(base) };
    let added_shapes = kept_shapes(added);
    check(base_folders + added.folders.len(), limits.folders, "folders")?;
    check(base_shapes.len() + added_shapes.len(), limits.shapes, "shapes")?;
    check(vertices(&base_shapes) + vertices(&added_shapes), limits.vertices, "vertices")?;
    check(base.styles.len() + added.styles.len(), limits.styles, "style definitions")?;
    check(base.icons.len() + added.icons.len(), limits.icons, "icons")?;
    let icon_bytes = base.icons.iter().chain(&added.icons).map(|i| i.data.len()).sum();
    check(icon_bytes, limits.icons_total_bytes, "bytes of icons")?;

    let mut out = LayerDoc {
        name: name.clone(),
        folders: Vec::with_capacity(base_folders + added.folders.len()),
        styles: Vec::with_capacity(base.styles.len() + added.styles.len()),
        icons: Vec::with_capacity(base.icons.len() + added.icons.len()),
        shapes: Vec::with_capacity(base_shapes.len() + added_shapes.len()),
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
        out.folders.push(Folder { name: String::new(), parent: None, depth: 0, visible: true });
        append(&mut out, base, &base_shapes);
    }
    append(&mut out, added, &added_shapes);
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

/// Adds `doc` under a new top-level folder named after it, with `shapes` of it.
fn append(out: &mut LayerDoc, doc: &LayerDoc, shapes: &[&Shape]) {
    let folder_off = out.folders.len() as u32;
    let style_off = out.styles.len() as u32;
    let icon_off = out.icons.len() as u32;
    for (i, f) in doc.folders.iter().enumerate() {
        out.folders.push(if i == 0 {
            Folder { name: doc.name.clone(), parent: Some(0), depth: 1, visible: true }
        } else {
            Folder { name: f.name.clone(), parent: f.parent.map(|p| p + folder_off), depth: f.depth + 1, visible: f.visible }
        });
    }
    out.styles.extend(doc.styles.iter().map(|s| {
        let mut s = s.clone();
        s.icon = s.icon.map(|i| i + icon_off);
        s
    }));
    out.icons.extend(doc.icons.iter().cloned());
    out.shapes.extend(shapes.iter().map(|&s| {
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
    let count = |f: fn(&Shape) -> bool| shapes.iter().filter(|s| f(s)).count() as u32;
    r.points = r.points.saturating_add(count(|s| matches!(s.geom, Geometry::Point { .. })));
    r.lines = r.lines.saturating_add(count(|s| matches!(s.geom, Geometry::Line { .. })));
    r.areas = r.areas.saturating_add(count(|s| matches!(s.geom, Geometry::Area { .. })));
    r.no_area = r.no_area.saturating_add(count(|s| s.plan == PlanFlag::NoArea));
    r.duplicates = r.duplicates.saturating_add(count(|s| s.plan == PlanFlag::Duplicate));
    r.dropped_vertices = r.dropped_vertices.saturating_add(d.dropped_vertices);
    r.dropped_geometries = r.dropped_geometries.saturating_add(d.dropped_geometries);
}

fn vertices(shapes: &[&Shape]) -> usize {
    shapes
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
    fn only_lines_without_a_colour_get_the_palette_colour_of_their_position() {
        let src = kml(
            "T",
            "<Style id=\"s\"><LineStyle><color>ff00ff00</color></LineStyle></Style>\
             <Placemark><styleUrl>#s</styleUrl><LineString><coordinates>8,50 9,51</coordinates></LineString></Placemark>\
             <Placemark><LineString><coordinates>8,50 9,51</coordinates></LineString></Placemark>\
             <Placemark><Point><coordinates>8,50</coordinates></Point></Placemark>",
        );
        let mut d = parse("t.kml", src.as_bytes()).unwrap();
        paint_lines(&mut d, 7);
        let line = |i: usize| d.styles[d.shapes[i].style as usize].line;
        assert_eq!((line(0), line(1), line(2)), (Some([0, 255, 0, 255]), Some(TRACK_PALETTE[1]), None));
    }

    #[test]
    fn what_a_source_hides_stays_out_of_the_combination() {
        let pt = |n: &str| format!("<Placemark><name>{n}</name><Point><coordinates>8,50</coordinates></Point></Placemark>");
        let body = format!(
            "<Folder><name>On</name>{}</Folder><Folder><name>Off</name><visibility>0</visibility>{}<Folder><name>Inner</name>{}</Folder></Folder>",
            pt("a"),
            pt("b"),
            pt("c")
        );
        let a = parse("a.kml", kml("A", &body).as_bytes()).unwrap();
        assert_eq!(hidden_folders(&a), [false, false, true, true]);
        let c = combine(&a, false, &a, "A + 1".into(), &Limits::DEFAULT).unwrap();
        assert_eq!(c.shapes.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["a", "a"]);
        assert_eq!((c.report.points, c.folders.len()), (2, 1 + 2 * 4));
        // The kept shapes count for the limits.
        assert!(combine(&a, false, &a, "n".into(), &Limits { shapes: 2, ..Limits::DEFAULT }).is_ok());
    }
}
