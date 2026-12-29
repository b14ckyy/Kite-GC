// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// The imported layer files in `<app data>/layers/` and their `index.json`. The folder is the truth:
// the index is rebuilt or completed from it, and only names that pass `layer_file` are ever touched.

use std::collections::HashSet;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};
use sha1::{Digest, Sha1};

use super::kmz;
use super::layers::{AGENT_ID, TEMP_ID};

const INDEX: &str = "index.json";
const INDEX_VERSION: u32 = 1;

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Switch {
    #[serde(default = "on")]
    pub d2: bool,
    #[serde(default = "on")]
    pub d3: bool,
}

impl Switch {
    pub const ON: Switch = Switch { d2: true, d3: true };
}

fn on() -> bool {
    true
}

/// A missing group switch reads as on: the index is filled only up to the groups that were set.
pub fn switch_at(switches: &[Switch], group: usize) -> Switch {
    switches.get(group).copied().unwrap_or(Switch::ON)
}

pub fn set_switch_at(switches: &mut Vec<Switch>, group: usize, sw: Switch) {
    if switches.len() <= group {
        switches.resize(group + 1, Switch::ON);
    }
    switches[group] = sw;
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub id: String,
    /// File name inside the layer folder.
    pub file: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub source_name: String,
    #[serde(flatten)]
    pub on: Switch,
    /// By group order; the stored file never changes, so the order is stable.
    #[serde(default)]
    pub groups: Vec<Switch>,
}

#[derive(Serialize)]
struct IndexOut<'a> {
    version: u32,
    layers: &'a [Entry],
}

pub struct Store {
    dir: PathBuf,
    entries: Vec<Entry>,
}

impl Store {
    /// Creates the folder if needed and reconciles the index with its files.
    pub fn open(dir: PathBuf) -> Result<Store, String> {
        fs::create_dir_all(&dir).map_err(|e| format!("cannot create the layer folder: {e}"))?;
        let (mut entries, mut dirty) = match read_index(&dir) {
            Some(entries) => (entries, false),
            None => (Vec::new(), dir.join(INDEX).exists()),
        };
        let before = entries.len();
        let mut ids = HashSet::new();
        let mut files = HashSet::new();
        entries.retain(|e| {
            valid_id(&e.id)
                && layer_file(&e.file)
                && ids.insert(e.id.clone())
                && files.insert(e.file.clone())
                && dir.join(&e.file).is_file()
        });
        dirty |= entries.len() != before;

        let mut stray: Vec<String> = fs::read_dir(&dir)
            .map_err(|e| format!("cannot read the layer folder: {e}"))?
            .flatten()
            .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
            .filter_map(|e| e.file_name().into_string().ok())
            .filter(|name| layer_file(name) && !files.contains(name))
            .collect();
        stray.sort();
        for file in stray {
            let id = new_id(&dir, &entries, file.as_bytes());
            let name = Path::new(&file).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            entries.push(Entry { id, name, source_name: file.clone(), file, on: Switch::ON, groups: Vec::new() });
            dirty = true;
        }

        let store = Store { dir, entries };
        if dirty {
            // A failed write is retried with the next change; the reconciled list is valid either way.
            let _ = store.save();
        }
        Ok(store)
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    pub fn entry(&self, id: &str) -> Option<&Entry> {
        self.entries.iter().find(|e| e.id == id)
    }

    pub fn path_of(&self, entry: &Entry) -> PathBuf {
        self.dir.join(&entry.file)
    }

    /// Stores `bytes` unchanged as `<id>.kml|.kmz` (by content) and lists it switched on, its groups as given.
    pub fn add(&mut self, bytes: &[u8], source_name: &str, name: &str, groups: &[Switch]) -> Result<Entry, String> {
        fs::create_dir_all(&self.dir).map_err(|e| format!("cannot create the layer folder: {e}"))?;
        let mut seed = source_name.as_bytes().to_vec();
        seed.extend_from_slice(&(bytes.len() as u64).to_le_bytes());
        let id = new_id(&self.dir, &self.entries, &seed);
        let ext = if kmz::is_zip(bytes) { "kmz" } else { "kml" };
        let file = format!("{id}.{ext}");
        let path = self.dir.join(&file);
        write_atomic(&path, bytes).map_err(|e| format!("cannot store the layer file: {e}"))?;
        let entry = Entry {
            id,
            file,
            name: name.to_string(),
            source_name: source_name.to_string(),
            on: Switch::ON,
            groups: groups.to_vec(),
        };
        self.entries.push(entry.clone());
        if let Err(e) = self.save() {
            self.entries.pop();
            let _ = fs::remove_file(&path);
            return Err(e);
        }
        Ok(entry)
    }

    pub fn remove(&mut self, id: &str) -> Result<(), String> {
        let i = self.entries.iter().position(|e| e.id == id).ok_or_else(|| format!("unknown layer: {id}"))?;
        match fs::remove_file(self.dir.join(&self.entries[i].file)) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(format!("cannot delete the layer file: {e}")),
        }
        self.entries.remove(i);
        self.save()
    }

    /// The layer switch for `group == None`, else that group's. The caller checks the group range.
    /// Unchanged when the index cannot be written.
    pub fn set_switch(&mut self, id: &str, group: Option<u32>, sw: Switch) -> Result<(), String> {
        let i = self.entries.iter().position(|e| e.id == id).ok_or_else(|| format!("unknown layer: {id}"))?;
        let before = self.entries[i].clone();
        let entry = &mut self.entries[i];
        match group {
            None => entry.on = sw,
            Some(g) => set_switch_at(&mut entry.groups, g as usize, sw),
        }
        let saved = self.save();
        if saved.is_err() {
            self.entries[i] = before;
        }
        saved
    }

    fn save(&self) -> Result<(), String> {
        let json = serde_json::to_vec_pretty(&IndexOut { version: INDEX_VERSION, layers: &self.entries })
            .map_err(|e| format!("cannot encode the layer index: {e}"))?;
        write_atomic(&self.dir.join(INDEX), &json).map_err(|e| format!("cannot write the layer index: {e}"))
    }
}

/// `None` when the index is missing or not readable as a whole; a single bad entry is skipped (its
/// file is adopted again).
fn read_index(dir: &Path) -> Option<Vec<Entry>> {
    let bytes = fs::read(dir.join(INDEX)).ok()?;
    let value: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
    let layers = value.get("layers")?.as_array()?;
    Some(layers.iter().filter_map(|v| serde_json::from_value::<Entry>(v.clone()).ok()).collect())
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        && id != TEMP_ID
        && id != AGENT_ID
}

/// A plain `.kml` / `.kmz` file name: never a path, so an edited index cannot reach outside the folder.
fn layer_file(name: &str) -> bool {
    let plain = !name.contains(['/', '\\', ':']) && Path::new(name).file_name().and_then(|n| n.to_str()) == Some(name);
    let ext = Path::new(name).extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase);
    plain && matches!(ext.as_deref(), Some("kml" | "kmz"))
}

/// 16 hex digits of a SHA-1 over time, process, sequence and `seed`, unused in the index and folder.
fn new_id(dir: &Path, taken: &[Entry], seed: &[u8]) -> String {
    static SEQ: AtomicU64 = AtomicU64::new(0);
    loop {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        let mut h = Sha1::new();
        h.update(now.to_le_bytes());
        h.update(std::process::id().to_le_bytes());
        h.update(SEQ.fetch_add(1, Ordering::Relaxed).to_le_bytes());
        h.update(seed);
        let id: String = h.finalize().iter().take(8).map(|b| format!("{b:02x}")).collect();
        let used = taken.iter().any(|e| e.id == id)
            || dir.join(format!("{id}.kml")).exists()
            || dir.join(format!("{id}.kmz")).exists();
        if !used {
            return id;
        }
    }
}

/// Temp file + rename, so a crash leaves the old file or the new one, never half of one.
fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    let written = (|| {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        fs::rename(&tmp, path)
    })();
    if written.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    written
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A fresh folder under the system temp dir, removed on drop.
    pub struct TempDir(pub PathBuf);

    impl TempDir {
        pub fn new(tag: &str) -> Self {
            static N: AtomicU64 = AtomicU64::new(0);
            let n = N.fetch_add(1, Ordering::Relaxed);
            let dir = std::env::temp_dir().join(format!("kite-map-layers-{tag}-{}-{n}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).expect("temp dir");
            TempDir(dir)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    const KML: &[u8] = b"<kml><Document><name>D</name></Document></kml>";

    fn index_json(dir: &Path) -> serde_json::Value {
        serde_json::from_slice(&fs::read(dir.join(INDEX)).expect("index")).expect("index json")
    }

    #[test]
    fn add_switch_reopen_remove() {
        let tmp = TempDir::new("store");
        let dir = tmp.0.join("layers");
        let mut store = Store::open(dir.clone()).expect("open");
        assert!(store.entries().is_empty());
        let a = store.add(KML, "a.kml", "A", &[Switch::ON; 2]).expect("add kml");
        let b = store.add(b"PK\x03\x04rest", "b.kmz", "B", &[]).expect("add kmz");
        assert_eq!(a.id.len(), 16);
        assert!(a.id.bytes().all(|c| c.is_ascii_hexdigit()));
        assert_ne!(a.id, b.id);
        assert_eq!((a.file.clone(), b.file.clone()), (format!("{}.kml", a.id), format!("{}.kmz", b.id)));
        assert_eq!(fs::read(dir.join(&a.file)).unwrap(), KML);
        assert!(!dir.join(format!("{}.tmp", a.file)).exists());

        store.set_switch(&a.id, None, Switch { d2: false, d3: true }).unwrap();
        store.set_switch(&a.id, Some(1), Switch { d2: true, d3: false }).unwrap();
        store.set_switch(&b.id, Some(3), Switch { d2: false, d3: false }).unwrap();
        assert!(store.set_switch("nope", None, Switch::ON).is_err());

        let store = Store::open(dir.clone()).expect("reopen");
        let ids: Vec<&str> = store.entries().iter().map(|e| e.id.as_str()).collect();
        assert_eq!(ids, [a.id.as_str(), b.id.as_str()]);
        let ea = store.entry(&a.id).unwrap();
        assert_eq!((ea.name.as_str(), ea.source_name.as_str()), ("A", "a.kml"));
        assert_eq!(ea.on, Switch { d2: false, d3: true });
        assert_eq!(ea.groups, [Switch::ON, Switch { d2: true, d3: false }]);
        let eb = store.entry(&b.id).unwrap();
        assert_eq!(eb.groups.len(), 4);
        assert_eq!(switch_at(&eb.groups, 3), Switch { d2: false, d3: false });
        assert_eq!(switch_at(&eb.groups, 9), Switch::ON);

        let mut store = store;
        store.remove(&a.id).unwrap();
        assert!(!dir.join(&a.file).exists());
        assert!(store.remove(&a.id).is_err());
        let store = Store::open(dir.clone()).unwrap();
        assert_eq!(store.entries().len(), 1);
        assert_eq!(index_json(&dir)["layers"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn corrupt_index_is_rebuilt_from_the_files() {
        let tmp = TempDir::new("corrupt");
        fs::write(tmp.0.join("x.kml"), KML).unwrap();
        fs::write(tmp.0.join("y.KMZ"), b"PK\x03\x04").unwrap();
        fs::write(tmp.0.join("notes.txt"), b"x").unwrap();
        fs::write(tmp.0.join(INDEX), b"{ not json").unwrap();
        let store = Store::open(tmp.0.clone()).unwrap();
        let files: Vec<&str> = store.entries().iter().map(|e| e.file.as_str()).collect();
        assert_eq!(files, ["x.kml", "y.KMZ"]);
        assert!(store.entries().iter().all(|e| e.on == Switch::ON && e.groups.is_empty()));
        assert_eq!((store.entries()[0].name.as_str(), store.entries()[0].source_name.as_str()), ("x", "x.kml"));
        assert_eq!(index_json(&tmp.0)["layers"].as_array().unwrap().len(), 2);
        assert_eq!(index_json(&tmp.0)["version"], INDEX_VERSION);
    }

    #[test]
    fn stray_files_adopted_and_dangling_or_foreign_entries_dropped() {
        let tmp = TempDir::new("reconcile");
        let mut store = Store::open(tmp.0.clone()).unwrap();
        let kept = store.add(KML, "kept.kml", "K", &[]).unwrap();
        let gone = store.add(KML, "gone.kml", "G", &[]).unwrap();
        store.set_switch(&kept.id, None, Switch { d2: false, d3: false }).unwrap();
        fs::remove_file(tmp.0.join(&gone.file)).unwrap();
        fs::write(tmp.0.join("stray.kml"), KML).unwrap();
        fs::write(tmp.0.join("half.kml.tmp"), KML).unwrap();

        // Entries an edited index could carry: a path outside the folder, a reserved id, a duplicate id.
        let outside = tmp.0.with_file_name(format!("{}-outside.kml", tmp.0.file_name().unwrap().to_string_lossy()));
        fs::write(&outside, KML).unwrap();
        let mut index = index_json(&tmp.0);
        let layers = index["layers"].as_array_mut().unwrap();
        let mut evil = layers[0].clone();
        evil["id"] = "evil".into();
        evil["file"] = format!("../{}", outside.file_name().unwrap().to_string_lossy()).into();
        layers.push(evil);
        let mut temp = layers[0].clone();
        temp["id"] = TEMP_ID.into();
        layers.push(temp);
        layers.push(layers[0].clone());
        layers.push(serde_json::json!({ "id": 5 }));
        fs::write(tmp.0.join(INDEX), serde_json::to_vec(&index).unwrap()).unwrap();

        let mut store = Store::open(tmp.0.clone()).unwrap();
        let files: Vec<&str> = store.entries().iter().map(|e| e.file.as_str()).collect();
        assert_eq!(files, [kept.file.as_str(), "stray.kml"]);
        assert_eq!(store.entry(&kept.id).unwrap().on, Switch { d2: false, d3: false });
        assert_eq!(store.entries()[1].on, Switch::ON);
        let adopted = store.entries()[1].id.clone();
        store.remove(&adopted).unwrap();
        assert!(!tmp.0.join("stray.kml").exists());
        assert!(outside.exists());
        let _ = fs::remove_file(&outside);
    }

    #[test]
    fn layer_file_names() {
        for ok in ["a.kml", "A B.KMZ", "0123456789abcdef.kmz"] {
            assert!(layer_file(ok), "{ok}");
        }
        for bad in ["a.txt", "../a.kml", "sub/a.kml", "sub\\a.kml", "C:a.kml", "..", "", "a.kml.tmp", "index.json"] {
            assert!(!layer_file(bad), "{bad}");
        }
    }
}
