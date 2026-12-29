// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// The layers the maps show: the stored custom layers, one temporary layer and one agent layer, both
// RAM only. Parsing happens outside the lock; a parsed document is shared until its layer goes away.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use serde::ser::{SerializeStruct, Serializer};
use serde::Serialize;

use super::combine::{combine, hidden_folders, paint_lines};
use super::model::{AltRef, Geometry, ImportReport, LayerDoc, PlanFlag, Shape, ShapeStyle};
use super::store::{set_switch_at, switch_at, Store, Switch};
use super::Limits;

pub const TEMP_ID: &str = "temp";
pub const AGENT_ID: &str = "agent";

/// Largest source or stored file read; the parser's own limits apply to what is inside.
pub const MAX_FILE_BYTES: u64 = 256 << 20;

pub type Notify = Box<dyn Fn(&str) + Send + Sync>;

/// A document with its switchable groups (see `Parsed::new` for the rule).
pub struct Parsed {
    pub doc: LayerDoc,
    /// Folder index of each group, in file order.
    groups: Vec<u32>,
    group_shapes: Vec<u32>,
    /// Per folder; `None` for the folder the groups hang from and everything above it.
    group_of: Vec<Option<u32>>,
}

impl Parsed {
    /// From the root, descend while a folder has exactly one child folder and no shapes; the child
    /// folders where that stops are the groups.
    pub fn new(doc: LayerDoc) -> Self {
        let n = doc.folders.len();
        let mut children: Vec<Vec<u32>> = vec![Vec::new(); n];
        for (i, f) in doc.folders.iter().enumerate() {
            if let Some(c) = f.parent.and_then(|p| children.get_mut(p as usize)) {
                c.push(i as u32);
            }
        }
        let mut has_shapes = vec![false; n];
        for s in &doc.shapes {
            if let Some(h) = has_shapes.get_mut(s.folder as usize) {
                *h = true;
            }
        }
        let mut stop = 0usize;
        // Children always come after their parent, so this ends.
        while stop < n && children[stop].len() == 1 && !has_shapes[stop] {
            stop = children[stop][0] as usize;
        }
        let groups = children.get(stop).cloned().unwrap_or_default();
        let mut group_of: Vec<Option<u32>> = vec![None; n];
        let mut next = 0u32;
        for i in 0..n {
            group_of[i] = match doc.folders[i].parent.map(|p| p as usize) {
                Some(p) if p == stop => {
                    next += 1;
                    Some(next - 1)
                }
                Some(p) if p < i => group_of[p],
                _ => None,
            };
        }
        let mut group_shapes = vec![0u32; groups.len()];
        for s in &doc.shapes {
            if let Some(g) = group_of.get(s.folder as usize).copied().flatten() {
                group_shapes[g as usize] += 1;
            }
        }
        Parsed { doc, groups, group_shapes, group_of }
    }

    pub fn group_count(&self) -> usize {
        self.groups.len()
    }

    /// The switches a group starts with: off where the file hides its folder or one above it.
    fn group_defaults(&self) -> Vec<Switch> {
        let hidden = hidden_folders(&self.doc);
        self.groups
            .iter()
            .map(|&f| {
                let on = !hidden.get(f as usize).copied().unwrap_or(false);
                Switch { d2: on, d3: on }
            })
            .collect()
    }

    fn group_of_shape(&self, s: &Shape) -> Option<u32> {
        self.group_of.get(s.folder as usize).copied().flatten()
    }

    fn has_shapes(&self) -> bool {
        !self.doc.shapes.is_empty()
    }
}

type Cached = Result<Arc<Parsed>, String>;

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum LayerKind {
    Custom,
    Temp,
    Agent,
}

#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct GroupInfo {
    pub name: String,
    pub d2: bool,
    pub d3: bool,
    pub shapes: u32,
}

#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct LayerInfo {
    pub id: String,
    pub kind: LayerKind,
    pub name: String,
    pub source_name: String,
    pub d2: bool,
    pub d3: bool,
    pub groups: Vec<GroupInfo>,
    pub points: u32,
    pub lines: u32,
    pub areas: u32,
    pub bounds: Option<[f64; 4]>,
    /// `None` when the stored file could not be read.
    pub report: Option<ImportReport>,
    pub error: Option<String>,
    /// Goes up whenever the slot's content is replaced; always 0 for a stored layer (its file never changes).
    pub rev: u32,
}

struct LayerRef<'a> {
    id: &'a str,
    kind: LayerKind,
    fallback_name: &'a str,
    source_name: &'a str,
    on: Switch,
    groups: &'a [Switch],
    rev: u32,
}

fn layer_info(r: LayerRef<'_>, doc: &Cached) -> LayerInfo {
    let mut info = LayerInfo {
        id: r.id.to_string(),
        kind: r.kind,
        name: r.fallback_name.to_string(),
        source_name: r.source_name.to_string(),
        d2: r.on.d2,
        d3: r.on.d3,
        groups: Vec::new(),
        points: 0,
        lines: 0,
        areas: 0,
        bounds: None,
        report: None,
        error: None,
        rev: r.rev,
    };
    match doc {
        Ok(p) => {
            let d = &p.doc;
            info.name = d.name.clone();
            info.groups = p
                .groups
                .iter()
                .enumerate()
                .map(|(i, &f)| {
                    let sw = switch_at(r.groups, i);
                    GroupInfo {
                        name: d.folders.get(f as usize).map(|f| f.name.clone()).unwrap_or_default(),
                        d2: sw.d2,
                        d3: sw.d3,
                        shapes: p.group_shapes[i],
                    }
                })
                .collect();
            (info.points, info.lines, info.areas) = (d.report.points, d.report.lines, d.report.areas);
            info.bounds = d.bounds;
            info.report = Some(d.report.clone());
        }
        Err(e) => info.error = Some(e.clone()),
    }
    info
}

/// What a map draws; serialised straight from the shared document.
pub struct LayerShapes {
    id: String,
    parsed: Arc<Parsed>,
    plan_view: bool,
}

#[derive(Serialize)]
struct IconRef {
    mime: &'static str,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ShapeOut<'a> {
    group: Option<u32>,
    folder: &'a str,
    name: &'a str,
    text: &'a str,
    style: u32,
    geom: &'a Geometry,
    alt: AltRef,
    extrude: bool,
    plan: PlanFlag,
}

struct ShapesOut<'a>(&'a LayerShapes);

impl LayerShapes {
    fn keeps(&self, s: &Shape) -> bool {
        !self.plan_view || s.plan == PlanFlag::Normal
    }
}

impl Serialize for ShapesOut<'_> {
    fn serialize<S: Serializer>(&self, ser: S) -> Result<S::Ok, S::Error> {
        let p = &self.0.parsed;
        let d = &p.doc;
        ser.collect_seq(d.shapes.iter().filter(|s| self.0.keeps(s)).map(|s| ShapeOut {
            group: p.group_of_shape(s),
            folder: if s.folder == 0 { "" } else { d.folders.get(s.folder as usize).map_or("", |f| f.name.as_str()) },
            name: &s.name,
            text: &s.text,
            style: s.style,
            geom: &s.geom,
            alt: s.alt,
            extrude: s.extrude,
            plan: s.plan,
        }))
    }
}

impl Serialize for LayerShapes {
    fn serialize<S: Serializer>(&self, ser: S) -> Result<S::Ok, S::Error> {
        let d = &self.parsed.doc;
        let styles: &[ShapeStyle] = &d.styles;
        let icons: Vec<IconRef> = d.icons.iter().map(|i| IconRef { mime: i.mime }).collect();
        let mut st = ser.serialize_struct("LayerShapes", 5)?;
        st.serialize_field("id", &self.id)?;
        st.serialize_field("styles", styles)?;
        st.serialize_field("icons", &icons)?;
        st.serialize_field("groups", &(self.parsed.group_count() as u32))?;
        st.serialize_field("shapes", &ShapesOut(self))?;
        st.end()
    }
}

struct RamLayer {
    doc: Arc<Parsed>,
    source_name: String,
    on: Switch,
    groups: Vec<Switch>,
    rev: u32,
    /// More than one: `doc` is a combination with one top-level folder per source.
    sources: u32,
    first_name: String,
}

/// The layer switch outlives a replaced document; the group switches do not.
struct AgentLayer {
    doc: Option<Arc<Parsed>>,
    on: Switch,
    groups: Vec<Switch>,
    rev: u32,
}

struct Inner {
    /// Opened on first use.
    store: Option<Store>,
    docs: HashMap<String, Cached>,
    temp: Option<RamLayer>,
    /// Outlives a cleared temporary layer, so the next one never repeats a revision.
    temp_rev: u32,
    agent: AgentLayer,
}

pub struct MapLayers {
    dir: PathBuf,
    notify: OnceLock<Notify>,
    inner: Mutex<Inner>,
    /// For combined temporary layers; a single file is parsed with the defaults.
    limits: Limits,
}

impl MapLayers {
    pub fn new(dir: PathBuf) -> Self {
        MapLayers {
            dir,
            notify: OnceLock::new(),
            limits: Limits::DEFAULT,
            inner: Mutex::new(Inner {
                store: None,
                docs: HashMap::new(),
                temp: None,
                temp_rev: 0,
                agent: AgentLayer { doc: None, on: Switch::ON, groups: Vec::new(), rev: 0 },
            }),
        }
    }

    /// Called with the layer id after every change. Set once.
    pub fn set_notify(&self, notify: Notify) {
        let _ = self.notify.set(notify);
    }

    fn changed(&self, id: &str) {
        if let Some(n) = self.notify.get() {
            n(id);
        }
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn store<'a>(&self, inner: &'a mut Inner) -> Result<&'a mut Store, String> {
        if inner.store.is_none() {
            inner.store = Some(Store::open(self.dir.clone())?);
        }
        Ok(inner.store.as_mut().expect("opened above"))
    }

    /// Outer error: no such layer. Inner error: the stored file did not read or parse.
    fn custom_doc(&self, id: &str) -> Result<Cached, String> {
        let (path, source_name) = {
            let mut inner = self.lock();
            if let Some(c) = inner.docs.get(id) {
                return Ok(c.clone());
            }
            let store = self.store(&mut inner)?;
            let e = store.entry(id).ok_or_else(|| format!("unknown layer: {id}"))?;
            (store.path_of(e), e.source_name.clone())
        };
        let loaded = load_file(&path, &source_name);
        let mut inner = self.lock();
        if inner.store.as_ref().is_some_and(|s| s.entry(id).is_some()) {
            Ok(inner.docs.entry(id.to_string()).or_insert(loaded).clone())
        } else {
            Err(format!("unknown layer: {id}"))
        }
    }

    fn parsed(&self, id: &str) -> Result<Arc<Parsed>, String> {
        match id {
            TEMP_ID => self.lock().temp.as_ref().map(|t| t.doc.clone()).ok_or_else(|| "no temporary layer is open".to_string()),
            AGENT_ID => self.lock().agent.doc.clone().ok_or_else(|| "the agent layer is empty".to_string()),
            _ => self.custom_doc(id)?,
        }
    }

    /// Custom layers in index order, then the temporary layer, then the agent layer if it has shapes.
    pub fn list(&self) -> Result<Vec<LayerInfo>, String> {
        let ids: Vec<String> = {
            let mut inner = self.lock();
            self.store(&mut inner)?.entries().iter().map(|e| e.id.clone()).collect()
        };
        let mut out = Vec::with_capacity(ids.len() + 2);
        for id in ids {
            // Deleted meanwhile.
            let Ok(doc) = self.custom_doc(&id) else { continue };
            let mut inner = self.lock();
            let Some(e) = self.store(&mut inner)?.entry(&id) else { continue };
            let r = LayerRef {
                id: &e.id,
                kind: LayerKind::Custom,
                fallback_name: &e.name,
                source_name: &e.source_name,
                on: e.on,
                groups: &e.groups,
                rev: 0,
            };
            out.push(layer_info(r, &doc));
        }
        let inner = self.lock();
        if let Some(t) = &inner.temp {
            out.push(ram_info(TEMP_ID, LayerKind::Temp, t));
        }
        let a = &inner.agent;
        if let Some(doc) = a.doc.as_ref().filter(|d| d.has_shapes()) {
            let r = LayerRef {
                id: AGENT_ID,
                kind: LayerKind::Agent,
                fallback_name: "",
                source_name: "",
                on: a.on,
                groups: &a.groups,
                rev: a.rev,
            };
            out.push(layer_info(r, &Ok(doc.clone())));
        }
        Ok(out)
    }

    /// Parses the picked file and stores an unchanged copy; on a parse error nothing is written.
    pub fn import(&self, src: &str) -> Result<LayerInfo, String> {
        let (source_name, bytes) = read_source(src)?;
        let doc = super::parse(&source_name, &bytes).map_err(|e| e.to_string())?;
        let parsed = Arc::new(Parsed::new(doc));
        let info = {
            let mut inner = self.lock();
            let store = self.store(&mut inner)?;
            let e = store.add(&bytes, &source_name, &parsed.doc.name, &parsed.group_defaults())?;
            let doc: Cached = Ok(parsed);
            let r = LayerRef {
                id: &e.id,
                kind: LayerKind::Custom,
                fallback_name: &e.name,
                source_name: &e.source_name,
                on: e.on,
                groups: &e.groups,
                rev: 0,
            };
            let info = layer_info(r, &doc);
            inner.docs.insert(e.id, doc);
            info
        };
        self.changed(&info.id);
        Ok(info)
    }

    pub fn delete(&self, id: &str) -> Result<(), String> {
        if id == TEMP_ID || id == AGENT_ID {
            return Err(format!("not a stored layer: {id}"));
        }
        let (removed, gone) = {
            let mut inner = self.lock();
            let store = self.store(&mut inner)?;
            if store.entry(id).is_none() {
                return Err(format!("unknown layer: {id}"));
            }
            let removed = store.remove(id);
            // Also gone when only the index write failed: the file is deleted by then.
            let gone = store.entry(id).is_none();
            if gone {
                inner.docs.remove(id);
            }
            (removed, gone)
        };
        if gone {
            self.changed(id);
        }
        removed
    }

    /// The layer switch when `group` is `None`, else that group's.
    pub fn set_visible(&self, id: &str, group: Option<u32>, d2: bool, d3: bool) -> Result<(), String> {
        let sw = Switch { d2, d3 };
        let check = |count: usize| match group {
            Some(g) if g as usize >= count => Err(format!("layer {id} has no group {g}")),
            _ => Ok(()),
        };
        match id {
            TEMP_ID => {
                let mut inner = self.lock();
                let t = inner.temp.as_mut().ok_or("no temporary layer is open")?;
                check(t.doc.group_count())?;
                set_ram_switch(&mut t.on, &mut t.groups, group, sw);
            }
            AGENT_ID => {
                let mut inner = self.lock();
                let a = &mut inner.agent;
                check(a.doc.as_ref().map_or(0, |d| d.group_count()))?;
                set_ram_switch(&mut a.on, &mut a.groups, group, sw);
            }
            _ => {
                if group.is_some() {
                    let count = self.custom_doc(id)?.map_or(0, |p| p.group_count());
                    check(count)?;
                }
                let mut inner = self.lock();
                self.store(&mut inner)?.set_switch(id, group, sw)?;
            }
        }
        self.changed(id);
        Ok(())
    }

    /// Replaces the temporary layer, or with `add` adds the file to it; it never touches the disk.
    pub fn open_temp(&self, src: &str, add: bool) -> Result<LayerInfo, String> {
        let (source_name, bytes) = read_source(src)?;
        let doc = super::parse(&source_name, &bytes).map_err(|e| e.to_string())?;
        self.put_temp(doc, source_name, add, false)
    }

    /// As `open_temp` for a flight track; its uncoloured lines get the palette colour of its position in the layer.
    pub fn open_temp_track(&self, doc: LayerDoc, add: bool) -> Result<LayerInfo, String> {
        let source_name = doc.name.clone();
        self.put_temp(doc, source_name, add, true)
    }

    /// `add` into an empty slot replaces. The combination is built outside the lock and committed only if
    /// the slot did not change meanwhile; over a limit the slot stays as it was.
    fn put_temp(&self, mut doc: LayerDoc, source_name: String, add: bool, paint: bool) -> Result<LayerInfo, String> {
        // Painted per attempt on a copy: a retry may find the source at another position.
        let unpainted = if paint && add { Some(doc.clone()) } else { None };
        loop {
            let base = if add {
                self.lock().temp.as_ref().map(|t| (t.doc.clone(), t.rev, t.sources, t.first_name.clone()))
            } else {
                None
            };
            let Some((base, base_rev, sources, first_name)) = base else {
                if let Some(orig) = &unpainted {
                    doc = orig.clone();
                }
                if paint {
                    paint_lines(&mut doc, 0);
                }
                let first_name = doc.name.clone();
                let parsed = Arc::new(Parsed::new(doc));
                let groups = parsed.group_defaults();
                let info = {
                    let mut inner = self.lock();
                    inner.temp_rev = inner.temp_rev.wrapping_add(1);
                    let layer = RamLayer {
                        doc: parsed,
                        source_name,
                        on: Switch::ON,
                        groups,
                        rev: inner.temp_rev,
                        sources: 1,
                        first_name,
                    };
                    let info = ram_info(TEMP_ID, LayerKind::Temp, &layer);
                    inner.temp = Some(layer);
                    info
                };
                self.changed(TEMP_ID);
                return Ok(info);
            };
            if let Some(orig) = &unpainted {
                doc = orig.clone();
                paint_lines(&mut doc, sources);
            }
            let name = format!("{first_name} + {sources}");
            let combined = combine(&base.doc, sources > 1, &doc, name, &self.limits).map_err(|e| e.to_string())?;
            let parsed = Arc::new(Parsed::new(combined));
            let info = {
                let mut inner = self.lock();
                if inner.temp.as_ref().map(|t| t.rev) != Some(base_rev) {
                    continue;
                }
                inner.temp_rev = inner.temp_rev.wrapping_add(1);
                let rev = inner.temp_rev;
                let t = inner.temp.as_mut().expect("checked above");
                // The first combination turns the document's own groups into one group per source.
                if sources == 1 {
                    t.groups.clear();
                }
                t.doc = parsed;
                t.rev = rev;
                t.sources = sources + 1;
                ram_info(TEMP_ID, LayerKind::Temp, t)
            };
            self.changed(TEMP_ID);
            return Ok(info);
        }
    }

    pub fn clear_temp(&self) {
        let had = self.lock().temp.take().is_some();
        if had {
            self.changed(TEMP_ID);
        }
    }

    /// Replaces what the agent layer shows; `None` empties it.
    #[allow(dead_code)] // No caller yet; filled from Rust only, never by a command.
    pub fn set_agent(&self, doc: Option<LayerDoc>) {
        {
            let mut inner = self.lock();
            let parsed = doc.map(|d| Arc::new(Parsed::new(d)));
            inner.agent.groups = parsed.as_ref().map_or_else(Vec::new, |p| p.group_defaults());
            inner.agent.doc = parsed;
            inner.agent.rev = inner.agent.rev.wrapping_add(1);
        }
        self.changed(AGENT_ID);
    }

    /// `view` is `"2d"` (areas without a plan view left out) or `"3d"`. Switches are not applied.
    pub fn shapes(&self, id: &str, view: &str) -> Result<LayerShapes, String> {
        let plan_view = match view {
            "2d" => true,
            "3d" => false,
            _ => return Err(format!("unknown view: {view}")),
        };
        Ok(LayerShapes { id: id.to_string(), parsed: self.parsed(id)?, plan_view })
    }

    pub fn icon(&self, id: &str, index: u32) -> Result<Vec<u8>, String> {
        let parsed = self.parsed(id)?;
        let icon = parsed.doc.icons.get(index as usize).ok_or_else(|| format!("layer {id} has no icon {index}"))?;
        Ok(icon.data.clone())
    }
}

fn ram_info(id: &str, kind: LayerKind, l: &RamLayer) -> LayerInfo {
    let r = LayerRef { id, kind, fallback_name: "", source_name: &l.source_name, on: l.on, groups: &l.groups, rev: l.rev };
    layer_info(r, &Ok(l.doc.clone()))
}

fn set_ram_switch(on: &mut Switch, groups: &mut Vec<Switch>, group: Option<u32>, sw: Switch) {
    match group {
        None => *on = sw,
        Some(g) => set_switch_at(groups, g as usize, sw),
    }
}

fn read_capped(path: &Path) -> Result<Vec<u8>, String> {
    let len = std::fs::metadata(path).map_err(|e| format!("cannot read the file: {e}"))?.len();
    if len > MAX_FILE_BYTES {
        return Err(format!("too large: more than {} MB", MAX_FILE_BYTES >> 20));
    }
    std::fs::read(path).map_err(|e| format!("cannot read the file: {e}"))
}

/// The picked file's name as the user sees it, and its bytes.
fn read_source(src: &str) -> Result<(String, Vec<u8>), String> {
    let bytes = crate::user_file::with_picked_file(src, read_capped);
    crate::user_file::release_picked(src);
    Ok((crate::user_file::picked_name(src), bytes?))
}

/// Parsed with the source name, so a document without a name keeps the one it was imported under.
fn load_file(path: &Path, source_name: &str) -> Cached {
    let bytes = read_capped(path)?;
    let doc = super::parse(source_name, &bytes).map_err(|e| e.to_string())?;
    Ok(Arc::new(Parsed::new(doc)))
}

#[cfg(test)]
mod tests {
    use super::super::store::tests::TempDir;
    use super::*;
    use std::io::Write;

    fn kml(name: &str, body: &str) -> String {
        format!(r#"<?xml version="1.0" encoding="UTF-8"?><kml xmlns="http://www.opengis.net/kml/2.2"><Document><name>{name}</name>{body}</Document></kml>"#)
    }

    fn pt(name: &str) -> String {
        format!("<Placemark><name>{name}</name><Point><coordinates>8,50</coordinates></Point></Placemark>")
    }

    fn folder(name: &str, body: &str) -> String {
        format!("<Folder><name>{name}</name>{body}</Folder>")
    }

    /// Writes `content` as a source file outside the layer folder and returns its path.
    fn source(tmp: &TempDir, name: &str, content: &[u8]) -> String {
        let dir = tmp.0.join("src");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(name);
        std::fs::write(&path, content).unwrap();
        path.to_string_lossy().into_owned()
    }

    fn recorder(layers: &MapLayers) -> Arc<Mutex<Vec<String>>> {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let s = seen.clone();
        layers.set_notify(Box::new(move |id| s.lock().unwrap().push(id.to_string())));
        seen
    }

    fn shapes_json(layers: &MapLayers, id: &str, view: &str) -> serde_json::Value {
        serde_json::to_value(layers.shapes(id, view).expect("shapes")).expect("json")
    }

    fn files_in(dir: &Path) -> Vec<String> {
        let mut v: Vec<String> =
            std::fs::read_dir(dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        v.sort();
        v
    }

    #[test]
    fn import_list_switch_reopen_delete() {
        let tmp = TempDir::new("layers");
        let dir = tmp.0.join("layers");
        let layers = MapLayers::new(dir.clone());
        let events = recorder(&layers);
        let body = folder("All", &format!("{}{}", folder("A", &pt("a")), folder("B", &format!("{}{}", pt("b1"), pt("b2")))));
        let src = source(&tmp, "Airspace.kml", kml("Air", &body).as_bytes());

        let info = layers.import(&src).expect("import");
        assert_eq!((info.kind, info.name.as_str(), info.source_name.as_str()), (LayerKind::Custom, "Air", "Airspace.kml"));
        assert_eq!((info.d2, info.d3, info.points, info.error.is_none()), (true, true, 3, true));
        let groups: Vec<(&str, u32)> = info.groups.iter().map(|g| (g.name.as_str(), g.shapes)).collect();
        assert_eq!(groups, [("A", 1), ("B", 2)]);
        assert_eq!(files_in(&dir), [format!("{}.kml", info.id), "index.json".to_string()]);
        assert_eq!(std::fs::read(dir.join(format!("{}.kml", info.id))).unwrap(), std::fs::read(&src).unwrap());

        let id = info.id.clone();
        layers.set_visible(&id, None, false, true).unwrap();
        layers.set_visible(&id, Some(1), true, false).unwrap();
        assert!(layers.set_visible(&id, Some(2), true, true).is_err());
        assert!(layers.set_visible("0000000000000000", None, true, true).is_err());

        let fresh = MapLayers::new(dir.clone());
        let list = fresh.list().unwrap();
        assert_eq!(list.len(), 1);
        let l = &list[0];
        assert_eq!((l.id.as_str(), l.name.as_str(), l.source_name.as_str(), l.d2, l.d3), (id.as_str(), "Air", "Airspace.kml", false, true));
        assert_eq!((l.groups[0].d2, l.groups[0].d3, l.groups[1].d2, l.groups[1].d3), (true, true, true, false));

        fresh.delete(&id).unwrap();
        assert_eq!(files_in(&dir), ["index.json"]);
        assert!(fresh.list().unwrap().is_empty());
        assert!(MapLayers::new(dir.clone()).list().unwrap().is_empty());
        assert!(fresh.delete(&id).is_err());
        assert!(fresh.delete(TEMP_ID).is_err());

        assert_eq!(*events.lock().unwrap(), [id.clone(), id.clone(), id.clone()]);
    }

    #[test]
    fn a_failed_import_writes_nothing_and_kmz_is_stored_as_kmz() {
        let tmp = TempDir::new("import-fail");
        let dir = tmp.0.join("layers");
        let layers = MapLayers::new(dir.clone());
        assert!(layers.import(&source(&tmp, "bad.kml", b"<gpx></gpx>")).is_err());
        assert!(layers.import(&tmp.0.join("missing.kml").to_string_lossy()).is_err());
        assert!(!dir.exists() || files_in(&dir).iter().all(|f| f == "index.json"));

        let png: &[u8] = b"\x89PNG\r\n\x1a\nbody";
        let doc = kml("Zipped", "<Style id=\"s\"><IconStyle><Icon><href>i.png</href></Icon></IconStyle></Style><Placemark><styleUrl>#s</styleUrl><Point><coordinates>8,50</coordinates></Point></Placemark>");
        let mut w = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        let opts = zip::write::SimpleFileOptions::default();
        for (name, data) in [("doc.kml", doc.as_bytes()), ("i.png", png)] {
            w.start_file(name, opts).unwrap();
            w.write_all(data).unwrap();
        }
        let bytes = w.finish().unwrap().into_inner();
        // Named .kml, stored by content.
        let info = layers.import(&source(&tmp, "zipped.kml", &bytes)).expect("kmz import");
        assert!(dir.join(format!("{}.kmz", info.id)).is_file());
        assert_eq!(layers.icon(&info.id, 0).unwrap(), png);
        assert!(layers.icon(&info.id, 1).is_err());
        let shapes = shapes_json(&layers, &info.id, "3d");
        assert_eq!(shapes["icons"], serde_json::json!([{ "mime": "image/png" }]));
    }

    #[test]
    fn a_stored_file_that_does_not_parse_is_listed_with_its_error() {
        let tmp = TempDir::new("broken");
        std::fs::write(tmp.0.join("broken.kml"), b"<kml><Document>").unwrap();
        let layers = MapLayers::new(tmp.0.clone());
        let list = layers.list().unwrap();
        assert_eq!(list.len(), 1);
        let l = &list[0];
        assert_eq!((l.name.as_str(), l.source_name.as_str()), ("broken", "broken.kml"));
        assert!(l.error.is_some() && l.report.is_none() && l.groups.is_empty());
        assert!(layers.shapes(&l.id, "2d").is_err());
        assert!(layers.set_visible(&l.id, Some(0), true, true).is_err());
        layers.set_visible(&l.id, None, false, false).unwrap();
        layers.delete(&l.id).unwrap();
        assert!(!tmp.0.join("broken.kml").exists());
    }

    #[test]
    fn groups_descend_a_single_child_chain() {
        let body = folder(
            "Root",
            &folder("Classes", &format!("{}{}{}", pt("loose"), folder("C1", &folder("C1a", &pt("deep"))), folder("C2", &pt("c2")))),
        );
        let doc = super::super::parse("t.kml", kml("D", &body).as_bytes()).unwrap();
        let p = Parsed::new(doc);
        let names: Vec<&str> = p.groups.iter().map(|&f| p.doc.folders[f as usize].name.as_str()).collect();
        assert_eq!(names, ["C1", "C2"]);
        assert_eq!(p.group_shapes, [1, 1]);
        let of: Vec<(&str, Option<u32>)> = p.doc.shapes.iter().map(|s| (s.name.as_str(), p.group_of_shape(s))).collect();
        assert_eq!(of, [("loose", None), ("deep", Some(0)), ("c2", Some(1))]);

        // A shape at the root stops the descent there.
        let doc = super::super::parse("t.kml", kml("D", &format!("{}{}", pt("top"), folder("Only", &folder("X", &pt("x"))))).as_bytes()).unwrap();
        let p = Parsed::new(doc);
        assert_eq!(p.group_count(), 1);
        assert_eq!(p.doc.folders[p.groups[0] as usize].name, "Only");
        assert_eq!(p.doc.shapes.iter().map(|s| p.group_of_shape(s)).collect::<Vec<_>>(), [None, Some(0)]);

        // Nothing but a chain: the last folder has no children, so there are no groups.
        let p = Parsed::new(super::super::parse("t.kml", kml("D", &folder("A", &folder("B", &pt("b")))).as_bytes()).unwrap());
        assert_eq!(p.group_count(), 0);

        let tmp = TempDir::new("groups-json");
        let layers = MapLayers::new(tmp.0.join("layers"));
        layers.open_temp(&source(&tmp, "g.kml", kml("D", &format!("{}{}", pt("rootpt"), body)).as_bytes()), false).unwrap();
        let shapes = shapes_json(&layers, TEMP_ID, "3d");
        // `rootpt` at the root makes the root the stop folder: its only child is the one group.
        assert_eq!(shapes["groups"], 1);
        let got: Vec<(String, serde_json::Value)> =
            shapes["shapes"].as_array().unwrap().iter().map(|s| (s["folder"].as_str().unwrap().to_string(), s["group"].clone())).collect();
        assert_eq!(got.iter().map(|(f, _)| f.as_str()).collect::<Vec<_>>(), ["", "Classes", "C1a", "C2"]);
        assert_eq!(got.iter().map(|(_, g)| g.clone()).collect::<Vec<_>>(), [serde_json::Value::Null, 0.into(), 0.into(), 0.into()]);
    }

    #[test]
    fn plan_view_leaves_out_walls_and_duplicates() {
        let square = |alt: f64, rev: bool| {
            let mut p = [(8.0, 50.0), (8.01, 50.0), (8.01, 50.01), (8.0, 50.01), (8.0, 50.0)];
            if rev {
                p.reverse();
            }
            p.iter().map(|(x, y)| format!("{x},{y},{alt}")).collect::<Vec<_>>().join(" ")
        };
        let poly = |c: &str| {
            format!("<Placemark><Polygon><altitudeMode>absolute</altitudeMode><outerBoundaryIs><LinearRing><coordinates>{c}</coordinates></LinearRing></outerBoundaryIs></Polygon></Placemark>")
        };
        let wall = "8,50,0 8.01,50,0 8.01,50,500 8,50,500 8,50,0";
        let body = format!("{}{}{}", poly(wall), poly(&square(0.0, false)), poly(&square(500.0, true)));
        let tmp = TempDir::new("plan");
        let layers = MapLayers::new(tmp.0.join("layers"));
        layers.open_temp(&source(&tmp, "v.kml", kml("V", &body).as_bytes()), false).unwrap();
        let count = |view: &str| shapes_json(&layers, TEMP_ID, view)["shapes"].as_array().unwrap().len();
        assert_eq!((count("2d"), count("3d")), (1, 3));
        assert!(layers.shapes(TEMP_ID, "4d").is_err());
        let s = &shapes_json(&layers, TEMP_ID, "2d")["shapes"][0];
        let keys: Vec<&str> = s.as_object().unwrap().keys().map(String::as_str).collect();
        for k in ["group", "folder", "name", "text", "style", "geom", "alt", "extrude", "plan"] {
            assert!(keys.contains(&k), "{k} in {keys:?}");
        }
        let plans: Vec<serde_json::Value> =
            shapes_json(&layers, TEMP_ID, "3d")["shapes"].as_array().unwrap().iter().map(|s| s["plan"].clone()).collect();
        assert_eq!(plans, ["noArea", "normal", "duplicate"]);
    }

    #[test]
    fn temp_slot_is_replaced_and_cleared_without_touching_the_disk() {
        let tmp = TempDir::new("temp");
        let dir = tmp.0.join("layers");
        let layers = MapLayers::new(dir.clone());
        let events = recorder(&layers);
        let one = source(&tmp, "one.kml", kml("One", &folder("F", &pt("p"))).as_bytes());
        let first = layers.open_temp(&one, false).unwrap();
        layers.set_visible(TEMP_ID, None, false, true).unwrap();
        let info = layers.open_temp(&source(&tmp, "two.kml", kml("Two", &format!("{}{}", folder("F", &pt("p")), folder("G", &pt("q")))).as_bytes()), false).unwrap();
        assert_eq!((info.id.as_str(), info.kind, info.d2, info.groups.len()), (TEMP_ID, LayerKind::Temp, true, 2));
        assert!(info.rev > first.rev);
        assert!(layers.open_temp(&source(&tmp, "bad.kml", b"nope"), false).is_err());
        layers.set_visible(TEMP_ID, Some(1), false, false).unwrap();
        assert!(layers.set_visible(TEMP_ID, Some(2), false, false).is_err());

        let list = layers.list().unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!((list[0].name.as_str(), list[0].source_name.as_str()), ("Two", "two.kml"));
        assert_eq!((list[0].groups[1].d2, list[0].groups[0].d2), (false, true));
        // A switch is no content change.
        assert_eq!(list[0].rev, info.rev);

        layers.clear_temp();
        layers.clear_temp();
        assert!(layers.list().unwrap().is_empty());
        assert!(layers.set_visible(TEMP_ID, None, true, true).is_err());
        assert!(layers.shapes(TEMP_ID, "3d").is_err());
        assert_eq!(files_in(&dir), Vec::<String>::new());
        assert_eq!(*events.lock().unwrap(), [TEMP_ID; 5]);

        // The same file opened again after a clear is still new content.
        let again = layers.open_temp(&one, false).unwrap();
        assert!(again.rev > info.rev);
        assert_eq!(layers.list().unwrap()[0].rev, again.rev);
    }

    #[test]
    fn agent_slot_is_listed_only_with_shapes() {
        let tmp = TempDir::new("agent");
        let layers = MapLayers::new(tmp.0.join("layers"));
        let events = recorder(&layers);
        assert!(layers.list().unwrap().is_empty());
        layers.set_visible(AGENT_ID, None, false, true).unwrap();
        layers.set_agent(Some(super::super::parse("agent", b"<kml/>").unwrap()));
        assert!(layers.list().unwrap().is_empty());
        layers.set_agent(Some(super::super::parse("agent", kml("Plan", &pt("wp")).as_bytes()).unwrap()));
        let list = layers.list().unwrap();
        assert_eq!((list.len(), list[0].kind, list[0].name.as_str(), list[0].d2, list[0].rev), (1, LayerKind::Agent, "Plan", false, 2));
        assert_eq!(shapes_json(&layers, AGENT_ID, "2d")["shapes"].as_array().unwrap().len(), 1);
        layers.set_agent(None);
        assert!(layers.shapes(AGENT_ID, "2d").is_err());
        assert_eq!(*events.lock().unwrap(), [AGENT_ID; 4]);
    }

    fn group_names(info: &LayerInfo) -> Vec<(&str, u32)> {
        info.groups.iter().map(|g| (g.name.as_str(), g.shapes)).collect()
    }

    fn shape_groups(layers: &MapLayers) -> Vec<(String, serde_json::Value)> {
        shapes_json(layers, TEMP_ID, "3d")["shapes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| (s["name"].as_str().unwrap().to_string(), s["group"].clone()))
            .collect()
    }

    #[test]
    fn every_added_source_is_one_group() {
        let tmp = TempDir::new("combine-groups");
        let layers = MapLayers::new(tmp.0.join("layers"));
        let events = recorder(&layers);
        let loose = source(&tmp, "loose.kml", kml("Loose", &format!("{}{}", pt("a1"), pt("a2"))).as_bytes());
        let nested_body = format!("{}{}", pt("b0"), folder("All", &format!("{}{}", folder("X", &folder("X1", &pt("b1"))), folder("Y", &pt("b2")))));
        let nested = source(&tmp, "nested.kml", kml("Nested", &nested_body).as_bytes());
        let chain = source(&tmp, "chain.kml", kml("Chain", &folder("A", &folder("B", &pt("c")))).as_bytes());

        let first = layers.open_temp(&loose, false).unwrap();
        assert!(first.groups.is_empty());
        let two = layers.open_temp(&nested, true).unwrap();
        assert_eq!((two.name.as_str(), two.source_name.as_str()), ("Loose + 1", "loose.kml"));
        assert_eq!(group_names(&two), [("Loose", 2), ("Nested", 3)]);
        let three = layers.open_temp(&chain, true).unwrap();
        assert_eq!(three.name, "Loose + 2");
        assert_eq!(group_names(&three), [("Loose", 2), ("Nested", 3), ("Chain", 1)]);
        assert!(first.rev < two.rev && two.rev < three.rev);
        assert_eq!((three.points, three.report.as_ref().unwrap().folders), (6, 1 + 1 + 5 + 3));
        let g = |n: u32| serde_json::Value::from(n);
        assert_eq!(
            shape_groups(&layers),
            [("a1", g(0)), ("a2", g(0)), ("b0", g(1)), ("b1", g(1)), ("b2", g(1)), ("c", g(2))].map(|(n, v)| (n.to_string(), v))
        );
        assert_eq!(*events.lock().unwrap(), [TEMP_ID; 3]);

        // Nested folders first, a source without folders after it.
        let info = layers.open_temp(&nested, false).unwrap();
        assert_eq!(group_names(&info), [("All", 2)]);
        let info = layers.open_temp(&loose, true).unwrap();
        assert_eq!((info.name.as_str(), group_names(&info)), ("Nested + 1", vec![("Nested", 3), ("Loose", 2)]));
    }

    #[test]
    fn switches_are_kept_from_the_second_combination_on() {
        let tmp = TempDir::new("combine-switches");
        let layers = MapLayers::new(tmp.0.join("layers"));
        let two_groups = source(&tmp, "fg.kml", kml("FG", &format!("{}{}", folder("F", &pt("f")), folder("G", &pt("g")))).as_bytes());
        let single = source(&tmp, "s.kml", kml("S", &pt("s")).as_bytes());
        layers.open_temp(&two_groups, false).unwrap();
        layers.set_visible(TEMP_ID, Some(1), false, false).unwrap();
        layers.set_visible(TEMP_ID, None, false, true).unwrap();

        // The structure changes from the file's groups to one per source: all start on.
        let info = layers.open_temp(&single, true).unwrap();
        assert_eq!((info.d2, info.d3), (false, true));
        assert!(info.groups.iter().all(|g| g.d2 && g.d3));
        layers.set_visible(TEMP_ID, Some(0), false, true).unwrap();

        let info = layers.open_temp(&single, true).unwrap();
        let sw: Vec<(bool, bool)> = info.groups.iter().map(|g| (g.d2, g.d3)).collect();
        assert_eq!(sw, [(false, true), (true, true), (true, true)]);
        assert_eq!((info.d2, info.d3), (false, true));

        // A replace starts over.
        let info = layers.open_temp(&single, false).unwrap();
        assert_eq!((info.name.as_str(), info.d2, info.groups.len()), ("S", true, 0));
    }

    #[test]
    fn a_combination_over_a_limit_leaves_the_slot_as_it_was() {
        let tmp = TempDir::new("combine-limit");
        let mut layers = MapLayers::new(tmp.0.join("layers"));
        layers.limits = Limits { shapes: 2, ..Limits::DEFAULT };
        let events = recorder(&layers);
        let one = layers.open_temp(&source(&tmp, "a.kml", kml("A", &pt("a")).as_bytes()), false).unwrap();
        let err = layers.open_temp(&source(&tmp, "b.kml", kml("B", &format!("{}{}", pt("b1"), pt("b2"))).as_bytes()), true).unwrap_err();
        assert_eq!(err, "too large: more than 2 shapes");
        let list = layers.list().unwrap();
        assert_eq!((list[0].name.as_str(), list[0].rev, list[0].points), ("A", one.rev, 1));
        assert_eq!(*events.lock().unwrap(), [TEMP_ID]);
    }

    #[test]
    fn add_into_an_empty_slot_is_a_replace() {
        let tmp = TempDir::new("combine-empty");
        let layers = MapLayers::new(tmp.0.join("layers"));
        let src = source(&tmp, "fg.kml", kml("FG", &format!("{}{}", folder("F", &pt("f")), folder("G", &pt("g")))).as_bytes());
        let info = layers.open_temp(&src, true).unwrap();
        assert_eq!((info.name.as_str(), info.source_name.as_str()), ("FG", "fg.kml"));
        assert_eq!(group_names(&info), [("F", 1), ("G", 1)]);
        layers.clear_temp();
        let again = layers.open_temp(&src, true).unwrap();
        assert_eq!((again.name.as_str(), again.groups.len()), ("FG", 2));
    }

    #[test]
    fn flight_tracks_get_palette_colours_by_position() {
        use super::super::combine::TRACK_PALETTE;
        let track = |name: &str| {
            let body = "<Placemark><name>Flight Track</name><LineString><altitudeMode>relativeToGround</altitudeMode>\
                        <coordinates>8,50,0 8.01,50.01,30</coordinates></LineString></Placemark>";
            super::super::parse("track.kml", kml(name, body).as_bytes()).unwrap()
        };
        let line_colours = |layers: &MapLayers| -> Vec<serde_json::Value> {
            let s = shapes_json(layers, TEMP_ID, "3d");
            s["shapes"].as_array().unwrap().iter().map(|sh| s["styles"][sh["style"].as_u64().unwrap() as usize]["line"].clone()).collect()
        };
        let c = |i: usize| serde_json::json!(TRACK_PALETTE[i]);
        let tmp = TempDir::new("combine-track");
        let layers = MapLayers::new(tmp.0.join("layers"));
        layers.open_temp_track(track("One"), false).unwrap();
        let info = layers.open_temp_track(track("Two"), true).unwrap();
        assert_eq!((info.name.as_str(), group_names(&info)), ("One + 1", vec![("One", 1), ("Two", 1)]));
        assert_eq!(line_colours(&layers), [c(0), c(1)]);

        // An opened file keeps its own style; a flight replacing the layer starts at the first colour.
        let own = "<Style id=\"s\"><LineStyle><color>ff00ff00</color></LineStyle></Style><Placemark><styleUrl>#s</styleUrl><LineString><coordinates>8,50 9,51</coordinates></LineString></Placemark>";
        layers.open_temp(&source(&tmp, "own.kml", kml("Own", own).as_bytes()), true).unwrap();
        assert_eq!(line_colours(&layers), [c(0), c(1), serde_json::json!([0, 255, 0, 255])]);
        layers.open_temp_track(track("Three"), true).unwrap();
        assert_eq!(line_colours(&layers)[3], c(3));
        layers.open_temp_track(track("Four"), false).unwrap();
        assert_eq!(line_colours(&layers), [c(0)]);
    }

    #[test]
    fn two_exported_flights_combine_to_two_track_lines() {
        use super::super::combine::TRACK_PALETTE;
        use crate::flightlog::types::{Flight, TelemetryRecord};
        let flight: Flight = serde_json::from_value(serde_json::json!({
            "id": 0, "start_time": "2026-01-01T00:00:00Z", "source": "live", "craft_name": "Wing",
            "fc_variant": "INAV", "fc_version": "8.0.0", "board_id": "", "platform_type": 1, "protocol": "MSP",
        }))
        .unwrap();
        let track: Vec<TelemetryRecord> = (0..60)
            .map(|i| {
                serde_json::from_value(serde_json::json!({
                    "id": i, "flight_id": 0, "timestamp_ms": i * 1000, "lat": 50.0 + i as f64 * 1e-4, "lon": 8.0,
                    "alt_m": 300.0, "baro_alt_m": i as f64, "speed_ms": 10.0, "link_quality": 90, "mode_primary": "angle",
                }))
                .unwrap()
            })
            .collect();
        let exported = || {
            let extras = crate::flightlog::track_kml::KmlExtras::default();
            let kml = crate::flightlog::track_export::track_kml(&flight, &track, false, None, &extras, &[]).unwrap();
            super::super::parse("track.kml", kml.as_bytes()).unwrap()
        };
        let tmp = TempDir::new("combine-exported");
        let layers = MapLayers::new(tmp.0.join("layers"));
        let info = layers.open_temp_track(exported(), false).unwrap();
        let on: Vec<(&str, bool)> = info.groups.iter().map(|g| (g.name.as_str(), g.d2 && g.d3)).collect();
        assert_eq!(on, [("Track", true), ("Flight mode", false), ("Altitude", false), ("Speed", false), ("Signal", false)]);

        let info = layers.open_temp_track(exported(), true).unwrap();
        assert_eq!((info.lines, info.points), (2, 0));
        let s = shapes_json(&layers, TEMP_ID, "3d");
        let got: Vec<(String, serde_json::Value)> = s["shapes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|sh| (sh["name"].as_str().unwrap().to_string(), s["styles"][sh["style"].as_u64().unwrap() as usize]["line"].clone()))
            .collect();
        let want = [0, 1].map(|i| ("Flight Track".to_string(), serde_json::json!(TRACK_PALETTE[i])));
        assert_eq!(got, want);
    }

    #[test]
    fn hidden_folders_start_switched_off_and_stay_out_of_a_combination() {
        let line = |c: &str| {
            format!("<Style id=\"s{c}\"><LineStyle><color>{c}</color></LineStyle></Style><Placemark><styleUrl>#s{c}</styleUrl><LineString><coordinates>8,50 8.01,50.01</coordinates></LineString></Placemark>")
        };
        let body = format!(
            "{}{}{}",
            folder("Flight mode", &line("ff29aa59")),
            folder("Altitude", &format!("<visibility>0</visibility>{}", line("ff0000ff"))),
            folder("Mission", &pt("wp"))
        );
        let track = |name: &str| super::super::parse("track.kml", kml(name, &body).as_bytes()).unwrap();
        let switches = |info: &LayerInfo| -> Vec<(String, bool, bool)> { info.groups.iter().map(|g| (g.name.clone(), g.d2, g.d3)).collect() };
        let s = |n: &str, on: bool| (n.to_string(), on, on);

        let tmp = TempDir::new("hidden-groups");
        let layers = MapLayers::new(tmp.0.join("layers"));
        let info = layers.open_temp_track(track("One"), false).unwrap();
        assert_eq!(switches(&info), [s("Flight mode", true), s("Altitude", false), s("Mission", true)]);
        let shapes = shapes_json(&layers, TEMP_ID, "3d");
        let colours: Vec<serde_json::Value> =
            shapes["shapes"].as_array().unwrap().iter().take(2).map(|sh| shapes["styles"][sh["style"].as_u64().unwrap() as usize]["line"].clone()).collect();
        assert_eq!(colours, [serde_json::json!([0x59, 0xaa, 0x29, 0xff]), serde_json::json!([0xff, 0, 0, 0xff])]);

        // A combination has one switch per source: the hidden folder of each is left out.
        let info = layers.open_temp_track(track("Two"), true).unwrap();
        assert_eq!(switches(&info), [s("One", true), s("Two", true)]);
        assert_eq!((info.lines, info.points), (2, 2));

        // A stored layer starts the same way.
        let info = layers.import(&source(&tmp, "t.kml", kml("T", &body).as_bytes())).unwrap();
        assert_eq!(switches(&info), [s("Flight mode", true), s("Altitude", false), s("Mission", true)]);
        let fresh = MapLayers::new(tmp.0.join("layers"));
        assert_eq!(switches(&fresh.list().unwrap()[0]), [s("Flight mode", true), s("Altitude", false), s("Mission", true)]);
    }
}
