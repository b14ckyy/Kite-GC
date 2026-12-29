// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// KML document -> LayerDoc. Elements are matched by local name (KML 2.0 / 2.1 / 2.2 and gx: alike);
// iterative over an explicit element stack, so no input can recurse or panic.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

use quick_xml::events::{BytesRef, BytesStart, Event};
use quick_xml::Reader;

use super::kmz::Icons;
use super::model::*;
use super::text::{self, NAME_CAP, TEXT_CAP};
use super::{Ignored, LayerError, Limits};

/// Below this plan-view area (m²) an area is a wall, not a footprint.
const NO_AREA_M2: f64 = 1.0;
/// Below this an icon scale means "hidden" (exports write denormals like 4.2e-38 for it).
const ICON_HIDDEN_SCALE: f32 = 0.05;
const ICON_SCALE_MIN: f32 = 0.25;
const ICON_SCALE_MAX: f32 = 4.0;
const LINE_WIDTH_MAX: f32 = 64.0;
/// StyleMap -> StyleMap chains followed before giving up (cycles).
const STYLE_CHAIN_MAX: u32 = 4;
const METRES_PER_DEG: f64 = 111_319.490_793;
/// Heights beyond this are export garbage (a float "no data"); a 3D arc through one cannot be built.
const MAX_ALT_M: f64 = 1.0e6;
/// An edge spanning (almost) half the globe has no defined route; the 3D arc maths never ends on it.
const MAX_EDGE_DEG: f64 = 175.0;
/// Description text kept over the whole document; a MultiGeometry repeats its text per member.
const TEXT_BUDGET: usize = 64 << 20;

pub fn parse(
    bytes: &[u8],
    default_name: &str,
    limits: &Limits,
    icons: &mut Icons<'_>,
    ignored: Ignored,
) -> Result<LayerDoc, LayerError> {
    let src = decode_bytes(bytes);
    let mut p = Parser::new(limits, icons, ignored);
    p.run(&src)?;
    p.finish(default_name)
}

/// UTF-8 with or without BOM; anything else is read as Latin-1 instead of failing.
fn decode_bytes(bytes: &[u8]) -> Cow<'_, str> {
    let b = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    match std::str::from_utf8(b) {
        Ok(s) => Cow::Borrowed(s),
        Err(_) => Cow::Owned(b.iter().map(|&c| char::from(c)).collect()),
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Tag {
    Kml,
    Document,
    Folder,
    Placemark,
    Point,
    LineString,
    LinearRing,
    Polygon,
    Outer,
    Inner,
    MultiGeometry,
    Track,
    MultiTrack,
    Coordinates,
    Coord,
    AltitudeMode,
    Extrude,
    Visibility,
    Name,
    Description,
    StyleUrl,
    ExtendedData,
    Data,
    DisplayName,
    Value,
    SchemaData,
    SimpleData,
    Style,
    StyleMap,
    Pair,
    Key,
    LineStyle,
    PolyStyle,
    IconStyle,
    Icon,
    Href,
    Color,
    Width,
    Fill,
    Outline,
    Scale,
}

impl Tag {
    fn is_leaf(self) -> bool {
        matches!(
            self,
            Tag::Coordinates
                | Tag::Coord
                | Tag::AltitudeMode
                | Tag::Extrude
                | Tag::Visibility
                | Tag::Name
                | Tag::Description
                | Tag::StyleUrl
                | Tag::DisplayName
                | Tag::Value
                | Tag::SimpleData
                | Tag::Key
                | Tag::Href
                | Tag::Color
                | Tag::Width
                | Tag::Fill
                | Tag::Outline
                | Tag::Scale
        )
    }

    /// Leaves whose text may carry unescaped HTML: child elements are kept as markup.
    fn is_html_leaf(self) -> bool {
        matches!(self, Tag::Name | Tag::Description | Tag::DisplayName | Tag::Value | Tag::SimpleData)
    }
}

enum Action {
    Push(Tag),
    /// Known, nothing to report.
    Skip,
    /// Left out, counted under this kind.
    Count(&'static str),
    /// Unknown feature-level element, counted by local name.
    Unknown,
    NotKml,
}

fn ignored_kind(local: &[u8]) -> Option<&'static str> {
    Some(match local {
        b"NetworkLink" => "networkLink",
        b"GroundOverlay" => "groundOverlay",
        b"ScreenOverlay" => "screenOverlay",
        b"PhotoOverlay" => "photoOverlay",
        b"Model" => "model",
        b"Tour" => "tour",
        b"TimeStamp" | b"TimeSpan" => "time",
        b"Region" => "region",
        b"LookAt" | b"Camera" => "view",
        b"BalloonStyle" => "balloonStyle",
        b"LabelStyle" => "labelStyle",
        b"ListStyle" => "listStyle",
        _ => return None,
    })
}

/// Feature-level elements without content for the map.
fn is_silent(local: &[u8]) -> bool {
    matches!(
        local,
        b"open"
            | b"visibility"
            | b"Snippet"
            | b"snippet"
            | b"address"
            | b"phoneNumber"
            | b"AddressDetails"
            | b"author"
            | b"link"
            | b"Schema"
            | b"Metadata"
            | b"balloonVisibility"
            | b"description"
            | b"ExtendedData"
            | b"styleUrl"
    )
}

fn geometry_tag(local: &[u8]) -> Option<Tag> {
    Some(match local {
        b"Point" => Tag::Point,
        b"LineString" => Tag::LineString,
        b"LinearRing" => Tag::LinearRing,
        b"Polygon" => Tag::Polygon,
        // KML 2.0 collection names, read like MultiGeometry.
        b"MultiGeometry" | b"GeometryCollection" | b"MultiPoint" | b"MultiLineString" | b"MultiPolygon" => {
            Tag::MultiGeometry
        }
        b"Track" => Tag::Track,
        b"MultiTrack" => Tag::MultiTrack,
        _ => return None,
    })
}

fn classify(parent: Option<Tag>, local: &[u8]) -> Action {
    use Action::{Push, Skip};
    let Some(parent) = parent else {
        return match local {
            b"kml" => Push(Tag::Kml),
            b"Document" => Push(Tag::Document),
            _ => Action::NotKml,
        };
    };
    let not_mine = || ignored_kind(local).map_or(Skip, Action::Count);
    match parent {
        Tag::Kml | Tag::Document | Tag::Folder => match local {
            b"Document" => Push(Tag::Document),
            b"Folder" => Push(Tag::Folder),
            b"Placemark" => Push(Tag::Placemark),
            b"name" => Push(Tag::Name),
            // Document and Placemark visibility stay unread.
            b"visibility" if parent == Tag::Folder => Push(Tag::Visibility),
            b"Style" => Push(Tag::Style),
            b"StyleMap" => Push(Tag::StyleMap),
            l if is_silent(l) => Skip,
            l => ignored_kind(l).map_or(Action::Unknown, Action::Count),
        },
        Tag::Placemark => match local {
            b"name" => Push(Tag::Name),
            b"description" => Push(Tag::Description),
            b"styleUrl" => Push(Tag::StyleUrl),
            b"Style" => Push(Tag::Style),
            b"ExtendedData" => Push(Tag::ExtendedData),
            l if is_silent(l) => Skip,
            l => geometry_tag(l)
                .map(Push)
                .unwrap_or_else(|| ignored_kind(l).map_or(Action::Unknown, Action::Count)),
        },
        Tag::MultiGeometry => geometry_tag(local).map_or_else(not_mine, Push),
        Tag::Point | Tag::LineString | Tag::LinearRing => match local {
            b"coordinates" => Push(Tag::Coordinates),
            b"altitudeMode" => Push(Tag::AltitudeMode),
            b"extrude" => Push(Tag::Extrude),
            _ => Skip,
        },
        Tag::Polygon => match local {
            b"outerBoundaryIs" => Push(Tag::Outer),
            b"innerBoundaryIs" => Push(Tag::Inner),
            b"altitudeMode" => Push(Tag::AltitudeMode),
            b"extrude" => Push(Tag::Extrude),
            _ => Skip,
        },
        Tag::Outer | Tag::Inner => match local {
            b"LinearRing" => Push(Tag::LinearRing),
            _ => Skip,
        },
        Tag::Track => match local {
            b"coord" => Push(Tag::Coord),
            b"altitudeMode" => Push(Tag::AltitudeMode),
            b"extrude" => Push(Tag::Extrude),
            _ => not_mine(),
        },
        Tag::MultiTrack => match local {
            b"Track" => Push(Tag::Track),
            b"altitudeMode" => Push(Tag::AltitudeMode),
            _ => Skip,
        },
        Tag::ExtendedData => match local {
            b"Data" => Push(Tag::Data),
            b"SchemaData" => Push(Tag::SchemaData),
            _ => Skip,
        },
        Tag::Data => match local {
            b"displayName" => Push(Tag::DisplayName),
            b"value" => Push(Tag::Value),
            _ => Skip,
        },
        Tag::SchemaData => match local {
            b"SimpleData" => Push(Tag::SimpleData),
            _ => Skip,
        },
        Tag::Style => match local {
            b"LineStyle" => Push(Tag::LineStyle),
            b"PolyStyle" => Push(Tag::PolyStyle),
            b"IconStyle" => Push(Tag::IconStyle),
            _ => not_mine(),
        },
        Tag::StyleMap => match local {
            b"Pair" => Push(Tag::Pair),
            _ => Skip,
        },
        Tag::Pair => match local {
            b"key" => Push(Tag::Key),
            b"styleUrl" => Push(Tag::StyleUrl),
            b"Style" => Push(Tag::Style),
            _ => Skip,
        },
        Tag::LineStyle => match local {
            b"color" => Push(Tag::Color),
            b"width" => Push(Tag::Width),
            _ => Skip,
        },
        Tag::PolyStyle => match local {
            b"color" => Push(Tag::Color),
            b"fill" => Push(Tag::Fill),
            b"outline" => Push(Tag::Outline),
            _ => Skip,
        },
        Tag::IconStyle => match local {
            b"color" => Push(Tag::Color),
            b"scale" => Push(Tag::Scale),
            b"Icon" => Push(Tag::Icon),
            _ => Skip,
        },
        Tag::Icon => match local {
            b"href" => Push(Tag::Href),
            _ => Skip,
        },
        _ => Skip,
    }
}

#[derive(Clone, Default, Debug)]
struct RawStyle {
    line: Option<[u8; 4]>,
    width: Option<f32>,
    fill: Option<[u8; 4]>,
    fill_on: Option<bool>,
    outline_on: Option<bool>,
    icon_color: Option<[u8; 4]>,
    icon_scale: Option<f32>,
    icon_href: Option<String>,
}

impl RawStyle {
    /// `top` wins field by field.
    fn overlay(self, top: &RawStyle) -> RawStyle {
        RawStyle {
            line: top.line.or(self.line),
            width: top.width.or(self.width),
            fill: top.fill.or(self.fill),
            fill_on: top.fill_on.or(self.fill_on),
            outline_on: top.outline_on.or(self.outline_on),
            icon_color: top.icon_color.or(self.icon_color),
            icon_scale: top.icon_scale.or(self.icon_scale),
            icon_href: top.icon_href.clone().or(self.icon_href),
        }
    }
}

#[derive(Clone)]
enum PairTarget {
    Url(String),
    Inline(RawStyle),
}

#[derive(Default)]
struct MapBuilder {
    id: Option<String>,
    normal: Option<PairTarget>,
    first: Option<PairTarget>,
}

#[derive(Default)]
struct PairBuilder {
    key: String,
    url: Option<String>,
    style: Option<RawStyle>,
}

#[derive(Default)]
struct DataBuilder {
    key: Option<String>,
    display: Option<String>,
    value: String,
}

#[derive(Default)]
struct PlacemarkBuilder {
    name: String,
    desc: String,
    ext: Vec<(String, String)>,
    style_url: Option<String>,
    inline: Option<RawStyle>,
    geoms: Vec<(Geometry, AltRef, bool)>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum GeomKind {
    Point,
    Line,
    /// A LinearRing on its own, drawn as a closed line.
    Ring,
    Polygon,
    Track,
}

struct GeomBuilder {
    kind: GeomKind,
    pts: Vec<Coord>,
    outer: Option<Vec<Coord>>,
    holes: Vec<Vec<Coord>>,
    alt: Option<AltRef>,
    extrude: Option<bool>,
}

type RingKey = Vec<(i64, i64)>;

struct Parser<'p, 'a> {
    limits: &'p Limits,
    icons: &'p mut Icons<'a>,
    ignored: Ignored,
    report: ImportReport,

    stack: Vec<Tag>,
    raw_depth: usize,
    text: String,
    seen_root: bool,

    folders: Vec<Folder>,
    folder_stack: Vec<u32>,
    root_claimed: bool,

    placemark: Option<PlacemarkBuilder>,
    geom: Option<GeomBuilder>,
    multi_alt: Option<AltRef>,
    style: Option<(Option<String>, RawStyle)>,
    map: Option<MapBuilder>,
    pair: Option<PairBuilder>,
    data: Option<DataBuilder>,
    simple_key: Option<String>,

    styles: HashMap<String, RawStyle>,
    maps: HashMap<String, PairTarget>,
    /// Style requests of the shapes (url, inline); resolved after the whole document is read,
    /// because a styleUrl may point at a style defined further down.
    specs: Vec<(Option<String>, Option<RawStyle>)>,
    spec_by_url: HashMap<Option<String>, u32>,

    shapes: Vec<Shape>,
    vertices: usize,
    text_bytes: usize,
    bounds: Option<[f64; 4]>,
    seen_rings: HashSet<(u32, RingKey)>,
}

impl<'p, 'a> Parser<'p, 'a> {
    fn new(limits: &'p Limits, icons: &'p mut Icons<'a>, ignored: Ignored) -> Self {
        Self {
            limits,
            icons,
            ignored,
            report: ImportReport::default(),
            stack: Vec::new(),
            raw_depth: 0,
            text: String::new(),
            seen_root: false,
            folders: vec![Folder { name: String::new(), parent: None, depth: 0, visible: true }],
            folder_stack: Vec::new(),
            root_claimed: false,
            placemark: None,
            geom: None,
            multi_alt: None,
            style: None,
            map: None,
            pair: None,
            data: None,
            simple_key: None,
            styles: HashMap::new(),
            maps: HashMap::new(),
            specs: Vec::new(),
            spec_by_url: HashMap::new(),
            shapes: Vec::new(),
            vertices: 0,
            text_bytes: 0,
            bounds: None,
            seen_rings: HashSet::new(),
        }
    }

    fn run(&mut self, src: &str) -> Result<(), LayerError> {
        let mut reader = Reader::from_str(src);
        let cfg = reader.config_mut();
        cfg.expand_empty_elements = true;
        cfg.allow_dangling_amp = true;
        cfg.check_end_names = true;
        loop {
            let event = match reader.read_event() {
                Ok(ev) => ev,
                Err(e) => return Err(malformed(&reader, e)),
            };
            match event {
                Event::Start(e) => self.start(&mut reader, &e)?,
                Event::End(e) => self.end(e.local_name().as_ref())?,
                Event::Text(t) if self.collecting() => {
                    if let Ok(s) = t.xml10_content() {
                        self.text.push_str(&s);
                    }
                }
                Event::CData(c) if self.collecting() => {
                    if let Ok(s) = c.decode() {
                        self.text.push_str(&s);
                    }
                }
                Event::GeneralRef(r) if self.collecting() => self.push_ref(&r),
                Event::Eof => break,
                _ => {}
            }
        }
        if !self.stack.is_empty() || self.raw_depth > 0 {
            return Err(LayerError::Malformed("document ends inside an open element".into()));
        }
        if !self.seen_root {
            return Err(LayerError::NotKml);
        }
        Ok(())
    }

    fn collecting(&self) -> bool {
        self.stack.last().is_some_and(|t| t.is_leaf())
    }

    /// Predefined XML entities and character references resolve here; anything else (`&auml;` in
    /// files that never declared it) stays as written for the HTML decoder.
    fn push_ref(&mut self, r: &BytesRef<'_>) {
        let Ok(name) = r.decode() else { return };
        if r.is_char_ref() {
            if let Ok(Some(c)) = r.resolve_char_ref() {
                self.text.push(c);
            }
            return;
        }
        match quick_xml::escape::resolve_xml_entity(&name) {
            Some(s) => self.text.push_str(s),
            None => {
                self.text.push('&');
                self.text.push_str(&name);
                self.text.push(';');
            }
        }
    }

    fn check_depth(&self) -> Result<(), LayerError> {
        if self.stack.len() + self.raw_depth >= self.limits.depth {
            return Err(LayerError::TooLarge { what: "levels of element nesting", limit: self.limits.depth as u64 });
        }
        Ok(())
    }

    fn start(&mut self, reader: &mut Reader<&[u8]>, e: &BytesStart<'_>) -> Result<(), LayerError> {
        let local = e.local_name();
        let local = local.as_ref();
        let top = self.stack.last().copied();
        if self.raw_depth > 0 || top.is_some_and(Tag::is_html_leaf) {
            self.check_depth()?;
            self.raw_depth += 1;
            self.text.push('<');
            self.text.push_str(&String::from_utf8_lossy(local));
            self.text.push('>');
            return Ok(());
        }
        let skip = |reader: &mut Reader<&[u8]>| reader.read_to_end(e.name()).map(|_| ()).map_err(|err| malformed(reader, err));
        match classify(top, local) {
            Action::Push(tag) => {
                self.check_depth()?;
                self.open(tag, e)?;
                self.stack.push(tag);
                if tag.is_leaf() {
                    self.text.clear();
                }
            }
            Action::Skip => skip(reader)?,
            Action::Count(kind) => {
                self.ignored.add(kind);
                skip(reader)?;
            }
            Action::Unknown => {
                self.ignored.element(local);
                skip(reader)?;
            }
            Action::NotKml => return Err(LayerError::NotKml),
        }
        Ok(())
    }

    fn open(&mut self, tag: Tag, e: &BytesStart<'_>) -> Result<(), LayerError> {
        let parent = self.stack.last().copied();
        match tag {
            Tag::Kml => self.seen_root = true,
            Tag::Document | Tag::Folder => {
                self.seen_root = true;
                let top_doc = tag == Tag::Document && matches!(parent, None | Some(Tag::Kml));
                let idx = if top_doc && !self.root_claimed {
                    self.root_claimed = true;
                    0
                } else {
                    self.new_folder()?
                };
                self.folder_stack.push(idx);
            }
            Tag::Placemark => self.placemark = Some(PlacemarkBuilder::default()),
            Tag::Point => self.geom = Some(GeomBuilder::new(GeomKind::Point)),
            Tag::LineString => self.geom = Some(GeomBuilder::new(GeomKind::Line)),
            Tag::LinearRing if !matches!(parent, Some(Tag::Outer | Tag::Inner)) => {
                self.geom = Some(GeomBuilder::new(GeomKind::Ring));
            }
            Tag::Polygon => self.geom = Some(GeomBuilder::new(GeomKind::Polygon)),
            Tag::Track => self.geom = Some(GeomBuilder::new(GeomKind::Track)),
            Tag::MultiTrack => self.multi_alt = None,
            Tag::Style => self.style = Some((attr(e, b"id"), RawStyle::default())),
            Tag::StyleMap => self.map = Some(MapBuilder { id: attr(e, b"id"), ..Default::default() }),
            Tag::Pair => self.pair = Some(PairBuilder::default()),
            Tag::Data => self.data = Some(DataBuilder { key: attr(e, b"name"), ..Default::default() }),
            Tag::SimpleData => self.simple_key = attr(e, b"name"),
            _ => {}
        }
        Ok(())
    }

    fn new_folder(&mut self) -> Result<u32, LayerError> {
        if self.folders.len() >= self.limits.folders {
            return Err(LayerError::TooLarge { what: "folders", limit: self.limits.folders as u64 });
        }
        let parent = self.folder_stack.last().copied().unwrap_or(0);
        let depth = self.folders.get(parent as usize).map_or(0, |f| f.depth.saturating_add(1));
        self.folders.push(Folder { name: String::new(), parent: Some(parent), depth, visible: true });
        Ok((self.folders.len() - 1) as u32)
    }

    fn end(&mut self, local: &[u8]) -> Result<(), LayerError> {
        if self.raw_depth > 0 {
            self.raw_depth -= 1;
            self.text.push_str("</");
            self.text.push_str(&String::from_utf8_lossy(local));
            self.text.push('>');
            return Ok(());
        }
        let Some(tag) = self.stack.pop() else {
            return Err(LayerError::Malformed("unexpected end tag".into()));
        };
        self.close(tag)
    }

    fn close(&mut self, tag: Tag) -> Result<(), LayerError> {
        let parent = self.stack.last().copied();
        match tag {
            Tag::Document | Tag::Folder => {
                self.folder_stack.pop();
            }
            Tag::Placemark => self.finish_placemark()?,
            Tag::Point | Tag::LineString | Tag::Polygon | Tag::Track => self.finish_geom(),
            Tag::LinearRing if !matches!(parent, Some(Tag::Outer | Tag::Inner)) => self.finish_geom(),
            Tag::MultiTrack => self.multi_alt = None,
            Tag::Coordinates => self.close_coordinates(parent)?,
            Tag::Coord => {
                let fields: Vec<&str> = self.text.split(|c: char| c.is_ascii_whitespace() || c == ',').filter(|f| !f.is_empty()).take(4).collect();
                let v = parse_tuple(&fields);
                if v.is_none() && !fields.is_empty() {
                    self.report.dropped_vertices = self.report.dropped_vertices.saturating_add(1);
                }
                self.add_vertices(v.into_iter().collect(), None)?;
            }
            Tag::AltitudeMode => {
                let mode = parse_alt(&self.text);
                if parent == Some(Tag::MultiTrack) {
                    self.multi_alt = mode.or(self.multi_alt);
                } else if let Some(g) = self.geom.as_mut() {
                    g.alt = mode.or(g.alt);
                }
            }
            Tag::Extrude => {
                if let Some(g) = self.geom.as_mut() {
                    g.extrude = parse_bool(&self.text).or(g.extrude);
                }
            }
            Tag::Visibility => {
                let idx = self.folder_stack.last().copied().unwrap_or(0) as usize;
                if let (Some(f), Some(v)) = (self.folders.get_mut(idx), parse_bool(&self.text)) {
                    f.visible = v;
                }
            }
            Tag::Name => match parent {
                Some(Tag::Placemark) => {
                    if let Some(pm) = self.placemark.as_mut() {
                        pm.name = std::mem::take(&mut self.text);
                    }
                }
                Some(Tag::Document | Tag::Folder) => {
                    let idx = self.folder_stack.last().copied().unwrap_or(0) as usize;
                    if let Some(f) = self.folders.get_mut(idx) {
                        f.name = text::to_line(&self.text, NAME_CAP);
                    }
                }
                _ => {}
            },
            Tag::Description => {
                if let Some(pm) = self.placemark.as_mut() {
                    pm.desc = std::mem::take(&mut self.text);
                }
            }
            Tag::StyleUrl => {
                let url = self.text.trim().to_string();
                match parent {
                    Some(Tag::Placemark) => {
                        if let Some(pm) = self.placemark.as_mut() {
                            pm.style_url = Some(url).filter(|u| !u.is_empty());
                        }
                    }
                    Some(Tag::Pair) => {
                        if let Some(pair) = self.pair.as_mut() {
                            pair.url = Some(url).filter(|u| !u.is_empty());
                        }
                    }
                    _ => {}
                }
            }
            Tag::DisplayName => {
                if let Some(d) = self.data.as_mut() {
                    d.display = Some(std::mem::take(&mut self.text));
                }
            }
            Tag::Value => {
                if let Some(d) = self.data.as_mut() {
                    d.value = std::mem::take(&mut self.text);
                }
            }
            Tag::Data => {
                if let (Some(pm), Some(d)) = (self.placemark.as_mut(), self.data.take()) {
                    let key = d.display.filter(|k| !k.trim().is_empty()).or(d.key).unwrap_or_default();
                    pm.ext.push((key, d.value));
                }
            }
            Tag::SimpleData => {
                let key = self.simple_key.take().unwrap_or_default();
                if let Some(pm) = self.placemark.as_mut() {
                    pm.ext.push((key, std::mem::take(&mut self.text)));
                }
            }
            Tag::Style => {
                if let Some((id, st)) = self.style.take() {
                    match parent {
                        Some(Tag::Placemark) => {
                            if let Some(pm) = self.placemark.as_mut() {
                                pm.inline = Some(st);
                            }
                        }
                        Some(Tag::Pair) => {
                            if let Some(pair) = self.pair.as_mut() {
                                pair.style = Some(st);
                            }
                        }
                        _ => {
                            if let Some(id) = id {
                                self.check_styles()?;
                                self.styles.insert(id, st);
                            }
                        }
                    }
                }
            }
            Tag::StyleMap => {
                if let Some(m) = self.map.take() {
                    if let (Some(id), Some(target)) = (m.id, m.normal.or(m.first)) {
                        self.check_styles()?;
                        self.maps.insert(id, target);
                    }
                }
            }
            Tag::Pair => {
                if let (Some(p), Some(m)) = (self.pair.take(), self.map.as_mut()) {
                    let target = p.style.map(PairTarget::Inline).or(p.url.map(PairTarget::Url));
                    if p.key.trim() == "normal" && m.normal.is_none() {
                        m.normal = target.clone();
                    }
                    if m.first.is_none() {
                        m.first = target;
                    }
                }
            }
            Tag::Key => {
                if let Some(pair) = self.pair.as_mut() {
                    pair.key = std::mem::take(&mut self.text);
                }
            }
            Tag::Color => {
                let c = parse_color(&self.text);
                if let (Some((_, st)), Some(c)) = (self.style.as_mut(), c) {
                    match parent {
                        Some(Tag::LineStyle) => st.line = Some(c),
                        Some(Tag::PolyStyle) => st.fill = Some(c),
                        Some(Tag::IconStyle) => st.icon_color = Some(c),
                        _ => {}
                    }
                }
            }
            Tag::Width => {
                if let (Some((_, st)), Ok(w)) = (self.style.as_mut(), self.text.trim().parse::<f32>()) {
                    if w.is_finite() && w >= 0.0 {
                        st.width = Some(w.min(LINE_WIDTH_MAX));
                    }
                }
            }
            Tag::Fill | Tag::Outline => {
                if let (Some((_, st)), Some(b)) = (self.style.as_mut(), parse_bool(&self.text)) {
                    if tag == Tag::Fill {
                        st.fill_on = Some(b);
                    } else {
                        st.outline_on = Some(b);
                    }
                }
            }
            Tag::Scale => {
                if let (Some((_, st)), Ok(s)) = (self.style.as_mut(), self.text.trim().parse::<f32>()) {
                    st.icon_scale = Some(s);
                }
            }
            Tag::Href => {
                let href = self.text.trim();
                if let (Some((_, st)), false) = (self.style.as_mut(), href.is_empty()) {
                    st.icon_href = Some(href.to_string());
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn check_styles(&self) -> Result<(), LayerError> {
        if self.styles.len() + self.maps.len() >= self.limits.styles {
            return Err(LayerError::TooLarge { what: "style definitions", limit: self.limits.styles as u64 });
        }
        Ok(())
    }

    fn close_coordinates(&mut self, parent: Option<Tag>) -> Result<(), LayerError> {
        let grandparent = self.stack.len().checked_sub(2).and_then(|i| self.stack.get(i)).copied();
        let mut pts = Vec::new();
        // One more than the limit leaves: enough for add_vertices to refuse the file.
        let budget = self.limits.vertices.saturating_sub(self.vertices).saturating_add(1);
        parse_coords(&self.text, budget, &mut pts, &mut self.report.dropped_vertices);
        let ring = match (parent, grandparent) {
            (Some(Tag::LinearRing), Some(Tag::Outer)) => Some(true),
            (Some(Tag::LinearRing), Some(Tag::Inner)) => Some(false),
            _ => None,
        };
        self.add_vertices(pts, ring)
    }

    /// `ring`: Some(true) = outer boundary, Some(false) = hole, None = the geometry's own vertices.
    fn add_vertices(&mut self, pts: Vec<Coord>, ring: Option<bool>) -> Result<(), LayerError> {
        self.vertices = self.vertices.saturating_add(pts.len());
        if self.vertices > self.limits.vertices {
            return Err(LayerError::TooLarge { what: "vertices", limit: self.limits.vertices as u64 });
        }
        let Some(g) = self.geom.as_mut() else { return Ok(()) };
        match ring {
            Some(true) if g.outer.is_none() => g.outer = Some(pts),
            Some(true) => self.report.dropped_geometries = self.report.dropped_geometries.saturating_add(1),
            Some(false) => g.holes.push(pts),
            None => g.pts.extend(pts),
        }
        Ok(())
    }

    fn finish_geom(&mut self) {
        let Some(g) = self.geom.take() else { return };
        let track_alt = if g.kind == GeomKind::Track { self.multi_alt } else { None };
        let alt = g.alt.or(track_alt).unwrap_or_default();
        let extrude = g.extrude.unwrap_or(false);
        let mut dropped = 0u32;
        let geom = match g.kind {
            GeomKind::Point => {
                let extra = g.pts.len().saturating_sub(1);
                self.report.dropped_vertices = self.report.dropped_vertices.saturating_add(extra as u32);
                g.pts.first().map(|&pos| Geometry::Point { pos })
            }
            GeomKind::Line | GeomKind::Track => (g.pts.len() >= 2).then_some(Geometry::Line { pts: g.pts }),
            GeomKind::Ring => (g.pts.len() >= 3).then(|| {
                let mut pts = g.pts;
                if pts.first() != pts.last() {
                    if let Some(&first) = pts.first() {
                        pts.push(first);
                    }
                }
                Geometry::Line { pts }
            }),
            GeomKind::Polygon => g.outer.filter(|o| o.len() >= 3).map(|outer| {
                let total = g.holes.len();
                let holes: Vec<Vec<Coord>> = g.holes.into_iter().filter(|h| h.len() >= 3).collect();
                dropped = (total - holes.len()) as u32;
                Geometry::Area { outer, holes }
            }),
        };
        self.report.dropped_geometries = self.report.dropped_geometries.saturating_add(dropped);
        let geom = geom.filter(|g| match g {
            Geometry::Point { .. } => true,
            Geometry::Line { pts } => !spans_half_globe(pts, false),
            Geometry::Area { outer, holes } => !spans_half_globe(outer, true) && !holes.iter().any(|h| spans_half_globe(h, true)),
        });
        match (geom, self.placemark.as_mut()) {
            (Some(geom), Some(pm)) => pm.geoms.push((geom, alt, extrude)),
            _ => self.report.dropped_geometries = self.report.dropped_geometries.saturating_add(1),
        }
    }

    fn finish_placemark(&mut self) -> Result<(), LayerError> {
        let Some(pm) = self.placemark.take() else { return Ok(()) };
        if pm.geoms.is_empty() {
            return Ok(());
        }
        let name = text::to_line(&pm.name, NAME_CAP);
        let mut body = text::to_plain(&pm.desc, TEXT_CAP);
        for (k, v) in &pm.ext {
            let (k, v) = (text::to_line(k, NAME_CAP), text::to_line(v, TEXT_CAP));
            let line = match (k.is_empty(), v.is_empty()) {
                (true, true) => continue,
                (true, false) => v,
                (false, true) => k,
                (false, false) => format!("{k}: {v}"),
            };
            if !body.is_empty() {
                body.push('\n');
            }
            body.push_str(&line);
            if body.len() > TEXT_CAP * 4 {
                break;
            }
        }
        let body = text::cap_chars(body, TEXT_CAP);
        let style = self.style_spec(pm.style_url, pm.inline);
        let folder = self.folder_stack.last().copied().unwrap_or(0);
        for (geom, alt, extrude) in pm.geoms {
            let text = if self.text_bytes + body.len() <= TEXT_BUDGET {
                self.text_bytes += body.len();
                body.clone()
            } else {
                String::new()
            };
            self.push_shape(Shape { folder, name: name.clone(), text, style, geom, alt, extrude, plan: PlanFlag::Normal })?;
        }
        Ok(())
    }

    fn style_spec(&mut self, url: Option<String>, inline: Option<RawStyle>) -> u32 {
        if inline.is_none() {
            if let Some(&i) = self.spec_by_url.get(&url) {
                return i;
            }
        }
        let i = self.specs.len() as u32;
        if inline.is_none() {
            self.spec_by_url.insert(url.clone(), i);
        }
        self.specs.push((url, inline));
        i
    }

    fn push_shape(&mut self, mut shape: Shape) -> Result<(), LayerError> {
        if self.shapes.len() >= self.limits.shapes {
            return Err(LayerError::TooLarge { what: "shapes", limit: self.limits.shapes as u64 });
        }
        let r = &mut self.report;
        match &shape.geom {
            Geometry::Point { pos } => {
                r.points += 1;
                grow(&mut self.bounds, pos);
            }
            Geometry::Line { pts } => {
                r.lines += 1;
                pts.iter().for_each(|p| grow(&mut self.bounds, p));
            }
            Geometry::Area { outer, holes } => {
                r.areas += 1;
                outer.iter().chain(holes.iter().flatten()).for_each(|p| grow(&mut self.bounds, p));
                if plan_area_m2(outer) < NO_AREA_M2 {
                    shape.plan = PlanFlag::NoArea;
                    r.no_area += 1;
                } else if holes.is_empty() && !self.seen_rings.insert((shape.folder, ring_key(outer))) {
                    shape.plan = PlanFlag::Duplicate;
                    r.duplicates += 1;
                }
            }
        }
        self.shapes.push(shape);
        Ok(())
    }

    fn resolve_styles(&mut self) -> (Vec<u32>, Vec<ShapeStyle>) {
        let specs = std::mem::take(&mut self.specs);
        let mut styles: Vec<ShapeStyle> = Vec::new();
        let mut index: HashMap<StyleKey, u32> = HashMap::new();
        let mut reported: HashSet<String> = HashSet::new();
        let mut spec_to_style = Vec::with_capacity(specs.len());
        for (url, inline) in specs {
            let base = url
                .as_deref()
                .and_then(|u| lookup_style(&self.styles, &self.maps, u, &mut self.ignored, &mut reported, 0))
                .unwrap_or_default();
            let raw = match &inline {
                Some(top) => base.overlay(top),
                None => base,
            };
            let style = self.finish_style(raw);
            let i = *index.entry(style_key(&style)).or_insert_with(|| {
                styles.push(style);
                (styles.len() - 1) as u32
            });
            spec_to_style.push(i);
        }
        (spec_to_style, styles)
    }

    fn finish_style(&mut self, raw: RawStyle) -> ShapeStyle {
        let (icon_scale, icon_hidden) = icon_scale(raw.icon_scale);
        let icon = match (&raw.icon_href, icon_hidden) {
            (Some(href), false) => self.icons.resolve(href, &mut self.ignored),
            _ => None,
        };
        ShapeStyle {
            line: raw.line,
            width: raw.width,
            fill: raw.fill,
            fill_on: raw.fill_on.unwrap_or(true),
            outline_on: raw.outline_on.unwrap_or(true),
            icon,
            icon_color: raw.icon_color,
            icon_scale,
            icon_hidden,
        }
    }

    fn finish(mut self, default_name: &str) -> Result<LayerDoc, LayerError> {
        let (spec_to_style, styles) = self.resolve_styles();
        for s in &mut self.shapes {
            s.style = spec_to_style.get(s.style as usize).copied().unwrap_or(0);
        }
        let name = match self.folders.first() {
            Some(f) if self.root_claimed && !f.name.is_empty() => f.name.clone(),
            _ => default_name.to_string(),
        };
        if let Some(root) = self.folders.first_mut() {
            root.name = name.clone();
        }
        let icons = std::mem::replace(self.icons, Icons::new(None, self.limits)).into_images();
        let mut report = self.report;
        report.folders = self.folders.len() as u32;
        report.icons = icons.len() as u32;
        report.ignored = self.ignored.into_vec();
        Ok(LayerDoc {
            name,
            folders: self.folders,
            styles,
            icons,
            shapes: self.shapes,
            bounds: self.bounds,
            report,
        })
    }
}

type StyleKey = (Option<[u8; 4]>, Option<u32>, Option<[u8; 4]>, bool, bool, Option<u32>, Option<[u8; 4]>, u32, bool);

fn style_key(s: &ShapeStyle) -> StyleKey {
    (
        s.line,
        s.width.map(f32::to_bits),
        s.fill,
        s.fill_on,
        s.outline_on,
        s.icon,
        s.icon_color,
        s.icon_scale.to_bits(),
        s.icon_hidden,
    )
}

/// Non-finite = not given; below the hidden threshold = hidden; otherwise clamped.
fn icon_scale(raw: Option<f32>) -> (f32, bool) {
    match raw {
        Some(s) if s.is_finite() && s < ICON_HIDDEN_SCALE => (1.0, true),
        Some(s) if s.is_finite() => (s.clamp(ICON_SCALE_MIN, ICON_SCALE_MAX), false),
        _ => (1.0, false),
    }
}

/// Resolves a local `#id` (a bare id is tolerated); references into other files are counted once.
fn lookup_style(
    styles: &HashMap<String, RawStyle>,
    maps: &HashMap<String, PairTarget>,
    url: &str,
    ignored: &mut Ignored,
    reported: &mut HashSet<String>,
    depth: u32,
) -> Option<RawStyle> {
    let url = url.trim();
    let id = match url.split_once('#') {
        Some(("", id)) => id,
        Some(_) => {
            if reported.insert(url.to_string()) {
                ignored.add("externalStyle");
            }
            return None;
        }
        None => url,
    };
    if let Some(s) = styles.get(id) {
        return Some(s.clone());
    }
    match maps.get(id) {
        Some(PairTarget::Inline(s)) => Some(s.clone()),
        Some(PairTarget::Url(u)) if depth < STYLE_CHAIN_MAX => lookup_style(styles, maps, u, ignored, reported, depth + 1),
        Some(PairTarget::Url(_)) => None,
        None => {
            if reported.insert(url.to_string()) {
                ignored.add("missingStyle");
            }
            None
        }
    }
}

fn malformed(reader: &Reader<&[u8]>, e: quick_xml::Error) -> LayerError {
    LayerError::Malformed(format!("{e} at byte {}", reader.error_position()))
}

fn attr(e: &BytesStart<'_>, local: &[u8]) -> Option<String> {
    e.attributes().with_checks(false).flatten().find(|a| a.key.local_name().as_ref() == local).map(|a| {
        a.unescape_value().map(|v| v.into_owned()).unwrap_or_else(|_| String::from_utf8_lossy(&a.value).into_owned())
    })
}

impl GeomBuilder {
    fn new(kind: GeomKind) -> Self {
        Self { kind, pts: Vec::new(), outer: None, holes: Vec::new(), alt: None, extrude: None }
    }
}

fn grow(bounds: &mut Option<[f64; 4]>, p: &Coord) {
    let b = bounds.get_or_insert([p[0], p[1], p[0], p[1]]);
    b[0] = b[0].min(p[0]);
    b[1] = b[1].min(p[1]);
    b[2] = b[2].max(p[0]);
    b[3] = b[3].max(p[1]);
}

/// KML `aabbggrr` -> RGBA.
fn parse_color(s: &str) -> Option<[u8; 4]> {
    let h = s.trim().trim_start_matches('#');
    if h.len() != 8 || !h.bytes().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let v = u32::from_str_radix(h, 16).ok()?;
    let [a, b, g, r] = v.to_be_bytes();
    Some([r, g, b, a])
}

fn parse_bool(s: &str) -> Option<bool> {
    match s.trim() {
        "1" => Some(true),
        "0" => Some(false),
        t if t.eq_ignore_ascii_case("true") => Some(true),
        t if t.eq_ignore_ascii_case("false") => Some(false),
        _ => None,
    }
}

fn parse_alt(s: &str) -> Option<AltRef> {
    match s.trim() {
        "clampToGround" | "clampToSeaFloor" | "relativeToSeaFloor" => Some(AltRef::Ground),
        "relativeToGround" => Some(AltRef::Agl),
        "absolute" => Some(AltRef::Msl),
        _ => None,
    }
}

/// `lon,lat[,alt]` tuples separated by whitespace; whitespace next to a comma stays inside the tuple.
fn parse_coords(s: &str, max: usize, out: &mut Vec<Coord>, dropped: &mut u32) {
    let b = s.as_bytes();
    let mut fields: Vec<&str> = Vec::with_capacity(4);
    let mut comma = false;
    let mut i = 0;
    let mut flush = |fields: &mut Vec<&str>, out: &mut Vec<Coord>| {
        if fields.is_empty() {
            return;
        }
        match parse_tuple(fields) {
            Some(c) if out.len() < max => out.push(c),
            Some(_) => {}
            None => *dropped = dropped.saturating_add(1),
        }
        fields.clear();
    };
    while i < b.len() {
        let c = b[i];
        if c == b',' {
            comma = true;
            i += 1;
            continue;
        }
        if c.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        let start = i;
        while i < b.len() && b[i] != b',' && !b[i].is_ascii_whitespace() {
            i += 1;
        }
        if !comma {
            flush(&mut fields, out);
        }
        comma = false;
        // Token bounds sit on ASCII bytes, so the slice is valid UTF-8. A tuple of four fields is
        // invalid already; more are not kept.
        if fields.len() < 4 {
            fields.push(&s[start..i]);
        }
    }
    flush(&mut fields, out);
}

fn parse_tuple(fields: &[&str]) -> Option<Coord> {
    if !(2..=3).contains(&fields.len()) {
        return None;
    }
    let num = |i: usize| fields.get(i).map_or(Some(0.0), |f| f.parse::<f64>().ok());
    let (lon, lat, alt) = (num(0)?, num(1)?, num(2)?);
    let valid = lon.is_finite() && lat.is_finite() && alt.is_finite() && lon.abs() <= 180.0 && lat.abs() <= 90.0 && alt.abs() <= MAX_ALT_M;
    valid.then_some([lon, lat, alt])
}

/// Whether an edge (for a ring also the closing one) spans more than MAX_EDGE_DEG of arc.
fn spans_half_globe(pts: &[Coord], closed: bool) -> bool {
    let arc_deg = |a: &Coord, b: &Coord| {
        let (la, lb) = (a[1].to_radians(), b[1].to_radians());
        let h = ((lb - la) / 2.0).sin().powi(2) + la.cos() * lb.cos() * ((b[0] - a[0]).to_radians() / 2.0).sin().powi(2);
        (2.0 * h.sqrt().min(1.0).asin()).to_degrees()
    };
    let wrap = match (pts.first(), pts.last()) {
        (Some(a), Some(b)) if closed => arc_deg(b, a) > MAX_EDGE_DEG,
        _ => false,
    };
    wrap || pts.windows(2).any(|w| arc_deg(&w[0], &w[1]) > MAX_EDGE_DEG)
}

/// Plan-view area of a ring (implicitly closed), local equirectangular projection.
fn plan_area_m2(ring: &[Coord]) -> f64 {
    let Some(o) = ring.first() else { return 0.0 };
    let kx = o[1].to_radians().cos() * METRES_PER_DEG;
    let xy = |p: &Coord| {
        let mut dlon = p[0] - o[0];
        if dlon > 180.0 {
            dlon -= 360.0;
        } else if dlon < -180.0 {
            dlon += 360.0;
        }
        (dlon * kx, (p[1] - o[1]) * METRES_PER_DEG)
    };
    let n = ring.len();
    let mut twice = 0.0;
    for i in 0..n {
        let (x1, y1) = xy(&ring[i]);
        let (x2, y2) = xy(&ring[(i + 1) % n]);
        twice += x1 * y2 - x2 * y1;
    }
    (twice / 2.0).abs()
}

/// The ring's lat/lon cycle at 1e-7°, independent of start vertex, direction and closure.
fn ring_key(ring: &[Coord]) -> RingKey {
    let mut pts: RingKey = ring.iter().map(|c| ((c[0] * 1e7).round() as i64, (c[1] * 1e7).round() as i64)).collect();
    if pts.len() > 1 && pts.first() == pts.last() {
        pts.pop();
    }
    let rotated = |seq: &[(i64, i64)]| -> RingKey {
        let start = seq.iter().enumerate().min_by_key(|&(_, p)| *p).map_or(0, |(i, _)| i);
        seq[start..].iter().chain(&seq[..start]).copied().collect()
    };
    let fwd = rotated(&pts);
    pts.reverse();
    let bwd = rotated(&pts);
    fwd.min(bwd)
}
