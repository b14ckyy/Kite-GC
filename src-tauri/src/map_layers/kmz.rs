// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// KMZ archive access and icon loading. Read in memory only, never extracted; icons only from inside
// the archive, never from the network or the file system.

use std::collections::HashMap;
use std::io::{Cursor, Read};

use super::model::IconImage;
use super::{Ignored, LayerError, Limits};

pub fn is_zip(bytes: &[u8]) -> bool {
    bytes.starts_with(b"PK\x03\x04") || bytes.starts_with(b"PK\x05\x06")
}

pub struct Kmz<'a> {
    zip: zip::ZipArchive<Cursor<&'a [u8]>>,
    /// Normalised entry path -> index; first entry wins.
    names: HashMap<String, usize>,
    lower: HashMap<String, usize>,
    /// Directory of the main document, relative hrefs resolve against it first.
    doc_dir: String,
}

impl<'a> Kmz<'a> {
    pub fn open(bytes: &'a [u8]) -> Result<Self, LayerError> {
        let zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|e| LayerError::BadArchive(e.to_string()))?;
        let mut names = HashMap::new();
        let mut lower = HashMap::new();
        for i in 0..zip.len() {
            let Some(raw) = zip.name_for_index(i) else { continue };
            if raw.ends_with('/') || raw.ends_with('\\') {
                continue;
            }
            let norm = normalize(raw);
            lower.entry(norm.to_lowercase()).or_insert(i);
            names.entry(norm).or_insert(i);
        }
        Ok(Self { zip, names, lower, doc_dir: String::new() })
    }

    /// The main KML (`doc.kml` in the root, else the first root `.kml`, else the first anywhere) and
    /// the number of other `.kml` entries.
    pub fn main_document(&mut self, limits: &Limits) -> Result<(Vec<u8>, u32), LayerError> {
        let mut kml: Vec<(usize, &String)> =
            self.names.iter().filter(|(n, _)| n.to_lowercase().ends_with(".kml")).map(|(n, &i)| (i, n)).collect();
        kml.sort_unstable_by_key(|&(i, _)| i);
        let pick = kml
            .iter()
            .find(|(_, n)| n.eq_ignore_ascii_case("doc.kml"))
            .or_else(|| kml.iter().find(|(_, n)| !n.contains('/')))
            .or_else(|| kml.first())
            .map(|&(i, n)| (i, n.clone()));
        let Some((index, name)) = pick else { return Err(LayerError::NoKmlInArchive) };
        let extra = u32::try_from(kml.len().saturating_sub(1)).unwrap_or(u32::MAX);
        self.doc_dir = name.rsplit_once('/').map(|(d, _)| d.to_string()).unwrap_or_default();
        match self.read(index, limits.kml_bytes) {
            Ok(Some(data)) => Ok((data, extra)),
            Ok(None) => Err(LayerError::TooLarge { what: "bytes of KML", limit: limits.kml_bytes as u64 }),
            Err(e) => Err(LayerError::BadArchive(e)),
        }
    }

    /// `Ok(None)` when the entry is larger than `limit`; the declared size is not trusted.
    fn read(&mut self, index: usize, limit: usize) -> Result<Option<Vec<u8>>, String> {
        let entry = self.zip.by_index(index).map_err(|e| e.to_string())?;
        if entry.size() > limit as u64 {
            return Ok(None);
        }
        let mut buf = Vec::with_capacity(entry.size() as usize);
        entry.take(limit as u64 + 1).read_to_end(&mut buf).map_err(|e| e.to_string())?;
        Ok((buf.len() <= limit).then_some(buf))
    }

    fn find(&self, href: &str) -> Option<usize> {
        let decoded = percent_decode(href);
        let mut candidates = Vec::with_capacity(4);
        for h in std::iter::once(href).chain(decoded.as_deref()) {
            if !self.doc_dir.is_empty() {
                candidates.push(normalize(&format!("{}/{h}", self.doc_dir)));
            }
            candidates.push(normalize(h));
        }
        candidates
            .iter()
            .find_map(|c| self.names.get(c))
            .or_else(|| candidates.iter().find_map(|c| self.lower.get(&c.to_lowercase())))
            .copied()
    }

    fn entry_name(&self, index: usize) -> String {
        self.zip.name_for_index(index).map(normalize).unwrap_or_default()
    }
}

/// Embedded icons, loaded once per href and once per archive entry.
pub struct Icons<'a> {
    archive: Option<Kmz<'a>>,
    limits: Limits,
    by_href: HashMap<String, Option<u32>>,
    by_entry: HashMap<usize, u32>,
    images: Vec<IconImage>,
    total_bytes: usize,
    /// Entries read, kept or not: a file must not make Kite inflate the same failing entry without end.
    reads: usize,
}

impl<'a> Icons<'a> {
    pub fn new(archive: Option<Kmz<'a>>, limits: &Limits) -> Self {
        Self {
            archive,
            limits: *limits,
            by_href: HashMap::new(),
            by_entry: HashMap::new(),
            images: Vec::new(),
            total_bytes: 0,
            reads: 0,
        }
    }

    /// Icon index for an `Icon/href`; each distinct href that cannot be used is counted once.
    pub fn resolve(&mut self, href: &str, ignored: &mut Ignored) -> Option<u32> {
        let href = href.trim();
        if href.is_empty() {
            return None;
        }
        if let Some(&r) = self.by_href.get(href) {
            return r;
        }
        let r = self.load(href, ignored);
        self.by_href.insert(href.to_string(), r);
        r
    }

    fn load(&mut self, href: &str, ignored: &mut Ignored) -> Option<u32> {
        let lower = href.to_ascii_lowercase();
        if lower.starts_with("http://") || lower.starts_with("https://") {
            ignored.add("remoteIcon");
            return None;
        }
        let Some(index) = self.archive.as_ref().and_then(|a| a.find(href)) else {
            ignored.add("missingIcon");
            return None;
        };
        if let Some(&i) = self.by_entry.get(&index) {
            return Some(i);
        }
        if self.reads >= self.limits.icons {
            ignored.add("iconLimit");
            return None;
        }
        self.reads += 1;
        let archive = self.archive.as_mut()?;
        let data = match archive.read(index, self.limits.icon_bytes) {
            Ok(Some(d)) => d,
            Ok(None) => {
                ignored.add("iconLimit");
                return None;
            }
            Err(_) => {
                ignored.add("missingIcon");
                return None;
            }
        };
        if self.total_bytes + data.len() > self.limits.icons_total_bytes {
            ignored.add("iconLimit");
            return None;
        }
        let Some(mime) = sniff_image(&data) else {
            ignored.add("unsupportedIcon");
            return None;
        };
        let idx = u32::try_from(self.images.len()).ok()?;
        self.total_bytes += data.len();
        self.images.push(IconImage { path: archive.entry_name(index), mime, data });
        self.by_entry.insert(index, idx);
        Some(idx)
    }

    pub fn into_images(self) -> Vec<IconImage> {
        self.images
    }
}

fn sniff_image(d: &[u8]) -> Option<&'static str> {
    if d.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Some("image/png");
    }
    if d.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Some("image/jpeg");
    }
    if d.starts_with(b"GIF87a") || d.starts_with(b"GIF89a") {
        return Some("image/gif");
    }
    if d.get(0..4) == Some(b"RIFF") && d.get(8..12) == Some(b"WEBP") {
        return Some("image/webp");
    }
    let head = String::from_utf8_lossy(&d[..d.len().min(4096)]);
    let head = head.trim_start_matches('\u{feff}').trim_start();
    (head.starts_with('<') && head.contains("<svg")).then_some("image/svg+xml")
}

/// Forward slashes, no empty / `.` segments, `..` applied.
fn normalize(path: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for seg in path.split(['/', '\\']) {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            s => parts.push(s),
        }
    }
    parts.join("/")
}

fn percent_decode(s: &str) -> Option<String> {
    if !s.contains('%') {
        return None;
    }
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = b.get(i + 1..i + 3).and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u8::from_str_radix(h, 16).ok());
        match (b[i], hex) {
            (b'%', Some(v)) => {
                out.push(v);
                i += 3;
            }
            (c, _) => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8(out).ok()
}
