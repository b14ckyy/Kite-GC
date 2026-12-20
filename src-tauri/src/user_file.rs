// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

//! One place to deal with the file location a *user* picked in a save/open dialog.
//!
//! On desktop that is a filesystem path and everything is trivial. On Android the dialog goes through
//! the Storage Access Framework and hands back a `content://` document URI, which `std::fs` cannot
//! open at all — so every exporter and importer that took the dialog's answer and called
//! `Path::new(&s)` silently failed on mobile.
//!
//! Rather than teach a dozen exporters to speak `ContentResolver`, these two helpers give them what
//! they already understand: a real path. When the destination is a URI the work happens in a
//! temporary file and is copied across afterwards (or copied in first, for a read). Exporters keep
//! writing zip archives and CSV through ordinary `std::io` and need no Android knowledge.
//!
//! On every non-Android target both helpers are a direct pass-through — no temp file, no copy.

use std::path::{Path, PathBuf};

/// Raw logs a logger is writing right now: these must not be moved away under it.
static OPEN_RAW_LOGS: std::sync::Mutex<Vec<PathBuf>> = std::sync::Mutex::new(Vec::new());

pub fn raw_log_opened(path: &Path) {
    OPEN_RAW_LOGS.lock().unwrap_or_else(|e| e.into_inner()).push(path.to_path_buf());
}

pub fn raw_log_closed(path: &Path) {
    OPEN_RAW_LOGS.lock().unwrap_or_else(|e| e.into_inner()).retain(|p| p != path);
}

/// Android: move the closed raw logs from app-private staging into the SAF tree the raw-log setting
/// names (the loggers need a real path). Never fails its caller: problems are logged and the files
/// stay; a no-op elsewhere.
pub fn move_raw_logs(raw_log_dir: &Path, raw_setting: &str) {
    #[cfg(target_os = "android")]
    {
        // One move at a time: two listing the same files would write each of them twice.
        static MOVING: std::sync::Mutex<()> = std::sync::Mutex::new(());
        if !raw_setting.starts_with("content://") {
            return;
        }
        let _moving = MOVING.lock().unwrap_or_else(|e| e.into_inner());
        let listed: Vec<PathBuf> = std::fs::read_dir(raw_log_dir.join("raw_logs"))
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_file())
            .collect();
        // Read after the listing: a logger registers before it creates its file.
        let open = OPEN_RAW_LOGS.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let files: Vec<PathBuf> = listed.into_iter().filter(|p| !open.contains(p)).collect();
        if files.is_empty() {
            return;
        }
        match crate::android::storage::move_files_to_tree(raw_setting, &files) {
            Ok(()) => log::info!("{} raw log(s) moved to the shared folder", files.len()),
            Err(e) => log::warn!("Raw logs not moved to the shared folder: {e}"),
        }
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = (raw_log_dir, raw_setting);
    }
}

/// Android: the leftover `db-mirror` folder holds a full second copy of the database.
pub fn remove_db_mirror_snapshot() {
    #[cfg(target_os = "android")]
    {
        let _ = std::fs::remove_dir_all(crate::android::app_data_dir().join("db-mirror"));
    }
}

/// Run `f` with a real path to write to, then deliver the result to `dest`.
///
/// `dest` is whatever the save dialog returned. `f` must have finished writing (and dropped any
/// handle) by the time it returns, because the copy happens immediately afterwards.
pub fn with_write_path<T, F>(dest: &str, f: F) -> Result<T, String>
where
    F: FnOnce(&Path) -> Result<T, String>,
{
    #[cfg(target_os = "android")]
    {
        if crate::android::content::is_content_uri(dest) {
            let tmp = temp_path("export")?;
            let out = f(&tmp);
            let delivered = match &out {
                Ok(_) => crate::android::content::write_uri(dest, &tmp),
                // The exporter already failed; its error is the useful one, so don't overwrite it
                // with a copy failure for a file that was never finished.
                Err(_) => Ok(()),
            };
            let _ = std::fs::remove_file(&tmp);
            delivered?;
            return out;
        }
    }
    f(Path::new(dest))
}

/// Run `f` with a real path to read from, materialising `src` locally first when it is a URI.
pub fn with_read_path<T, F>(src: &str, f: F) -> Result<T, String>
where
    F: FnOnce(&Path) -> Result<T, String>,
{
    #[cfg(target_os = "android")]
    {
        if crate::android::content::is_content_uri(src) {
            let tmp = temp_path("import")?;
            let fetched = crate::android::content::read_uri(src, &tmp);
            let out = match fetched {
                Ok(()) => f(&tmp),
                Err(e) => Err(e),
            };
            let _ = std::fs::remove_file(&tmp);
            return out;
        }
    }
    f(Path::new(src))
}

/// The file name of a picked source as the user sees it: the provider's display name for an Android
/// document URI (the URI need not contain it), else the last part of the URI or path.
pub fn picked_name(src: &str) -> String {
    #[cfg(target_os = "android")]
    if crate::android::content::is_content_uri(src) {
        match crate::android::content::display_name(src) {
            Ok(Some(name)) if !name.trim().is_empty() => return name,
            Ok(_) => {}
            Err(e) => log::warn!("[user_file] no display name for a picked document: {e}"),
        }
    }
    name_from_source(src)
}

/// Run `f` with a real path to a picked source whose file name is `picked_name(src)`: importers take
/// the format, the craft name and dates from it. Paths pass through; an Android document is copied
/// into a scratch folder of its own first, with the document's last-modified time.
pub fn with_picked_file<T, F>(src: &str, f: F) -> Result<T, String>
where
    F: FnOnce(&Path) -> Result<T, String>,
{
    if let Some(path) = file_url_path(src) {
        return f(&path);
    }
    #[cfg(target_os = "android")]
    if crate::android::content::is_content_uri(src) {
        return with_document_copy(src, f);
    }
    f(Path::new(src))
}

/// iOS: the picker hands over a copy in the app's temp folder that nothing else removes; delete it once
/// its import is done. A file outside that folder, and every other platform, is left alone.
pub fn release_picked(src: &str) {
    #[cfg(target_os = "ios")]
    {
        let path = file_url_path(src).unwrap_or_else(|| PathBuf::from(src));
        if file_inside(&path, &std::env::temp_dir()) {
            match std::fs::remove_file(&path) {
                Ok(()) => log::info!("[user_file] picked copy removed: {}", path.display()),
                Err(e) => log::warn!("[user_file] picked copy {} not removed: {e}", path.display()),
            }
        }
    }
    #[cfg(not(target_os = "ios"))]
    let _ = src;
}

/// True when `path` is a file strictly below `dir`, both resolved (`/var` is a link on iOS).
#[cfg_attr(not(target_os = "ios"), allow(dead_code))]
fn file_inside(path: &Path, dir: &Path) -> bool {
    match (path.canonicalize(), dir.canonicalize()) {
        (Ok(p), Ok(d)) => p != d && p.starts_with(&d) && p.is_file(),
        _ => false,
    }
}

#[cfg(target_os = "android")]
fn with_document_copy<T, F>(uri: &str, f: F) -> Result<T, String>
where
    F: FnOnce(&Path) -> Result<T, String>,
{
    use crate::android::content;
    let name = safe_file_name(&picked_name(uri));
    let dir = temp_path("import")?;
    std::fs::create_dir_all(&dir).map_err(|e| format!("creating the import folder: {e}"))?;
    let path = dir.join(&name);
    let out = (|| {
        if let (Ok(Some(need)), Some(free)) = (content::size(uri), free_bytes(&dir)) {
            if free < need {
                return Err(format!(
                    "Not enough free space to read {name}: {} MB needed, {} MB free",
                    need.div_ceil(1_048_576),
                    free / 1_048_576
                ));
            }
        }
        content::read_uri(uri, &path)?;
        log::info!("[user_file] picked document {name} copied for reading");
        // A Blackbox log without a header time is dated by its file time.
        match content::last_modified_ms(uri) {
            Ok(Some(ms)) if ms > 0 => {
                let when = std::time::UNIX_EPOCH + std::time::Duration::from_millis(ms as u64);
                let set = std::fs::File::options().write(true).open(&path).and_then(|file| file.set_modified(when));
                if let Err(e) = set {
                    log::warn!("[user_file] file time of {name} not kept: {e}");
                }
            }
            Ok(_) => log::debug!("[user_file] no last-modified time for {name}"),
            Err(e) => log::info!("[user_file] last-modified time of {name} not readable: {e}"),
        }
        f(&path)
    })();
    let _ = std::fs::remove_dir_all(&dir);
    out
}

/// The file name a source string itself yields: the last segment of a URI, percent-decoded (of an
/// Android document id like `primary:Download/x.tlog` the part after the last `/` or `:`), else the
/// last path component.
fn name_from_source(src: &str) -> String {
    let content = src.starts_with("content://");
    if content || src.starts_with("file://") {
        let no_query = src.split(['?', '#']).next().unwrap_or(src);
        let last = no_query.trim_end_matches('/').rsplit('/').next().unwrap_or("");
        let decoded = percent_decode(last);
        let name = if content { decoded.rsplit(['/', ':']).next().unwrap_or("") } else { decoded.as_str() };
        return name.to_string();
    }
    Path::new(src)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| src.to_string())
}

/// The path a `file://` URL names (what an iOS picker may hand back); `None` for anything else.
fn file_url_path(src: &str) -> Option<PathBuf> {
    let rest = src.strip_prefix("file://")?;
    let rest = rest.strip_prefix("localhost").unwrap_or(rest);
    let path = percent_decode(rest.split(['?', '#']).next().unwrap_or(rest));
    // `file:///C:/x` on Windows.
    let bytes = path.as_bytes();
    if cfg!(windows) && bytes.len() >= 3 && bytes[0] == b'/' && bytes[2] == b':' {
        return Some(PathBuf::from(&path[1..]));
    }
    Some(PathBuf::from(path))
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    let hex = |b: u8| (b as char).to_digit(16);
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(h), Some(l)) = (hex(bytes[i + 1]), hex(bytes[i + 2])) {
                out.push((h * 16 + l) as u8);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// A display name made safe to use as one file name in the scratch folder.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
fn safe_file_name(name: &str) -> String {
    let cleaned: String = name.chars().map(|c| if matches!(c, '/' | '\\' | '\0') { '_' } else { c }).collect();
    match cleaned.trim() {
        "" | "." | ".." => "import".to_string(),
        _ => cleaned,
    }
}

/// Where an export to `dest` takes its space from: the scratch folder for a document URI (the file is
/// built there first), otherwise the folder of `dest` itself.
pub fn write_volume(dest: &str) -> PathBuf {
    #[cfg(target_os = "android")]
    if crate::android::content::is_content_uri(dest) {
        return crate::android::app_data_dir();
    }
    Path::new(dest).parent().map(Path::to_path_buf).unwrap_or_default()
}

/// Bytes the user can still write on the volume of the existing folder `dir`; `None` where the
/// system does not say.
pub fn free_bytes(dir: &Path) -> Option<u64> {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        let path = std::ffi::CString::new(dir.as_os_str().as_bytes()).ok()?;
        let mut stat = std::mem::MaybeUninit::<libc::statvfs>::uninit();
        // SAFETY: `path` is a NUL-terminated string and `stat` is written only on success (0).
        let stat = unsafe {
            if libc::statvfs(path.as_ptr(), stat.as_mut_ptr()) != 0 {
                return None;
            }
            stat.assume_init()
        };
        Some(stat.f_bavail as u64 * stat.f_frsize as u64)
    }
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows::core::PCWSTR;
        use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
        let wide: Vec<u16> = dir.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
        let mut free = 0u64;
        // SAFETY: `wide` is NUL-terminated and outlives the call; `free` is a valid out pointer.
        unsafe { GetDiskFreeSpaceExW(PCWSTR(wide.as_ptr()), Some(&mut free), None, None) }.ok()?;
        Some(free)
    }
}

/// A scratch path under app-private storage (Android) or the OS temp dir (desktop), unique per call.
///
/// Named from the process id and a monotonic counter rather than a random source: two exports in the
/// same session must not collide, and pulling in a RNG for a filename would be silly. On Android the
/// directory is app-private, so nothing else can see these while they exist.
/// App start on Android / iOS: remove what a crash or kill left in the scratch folder (a picked log's
/// copy can be hundreds of MB). Not on desktop, where a second running copy may be using the folder.
pub fn clear_stale_temp() {
    if !cfg!(any(target_os = "android", target_os = "ios")) {
        return;
    }
    let Ok(probe) = temp_path("probe") else { return };
    let Some(dir) = probe.parent() else { return };
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    let mut removed = 0u32;
    for entry in entries.flatten() {
        let path = entry.path();
        let gone = if path.is_dir() { std::fs::remove_dir_all(&path) } else { std::fs::remove_file(&path) };
        match gone {
            Ok(()) => removed += 1,
            Err(e) => log::warn!("[user_file] stale scratch entry not removed: {e}"),
        }
    }
    if removed > 0 {
        log::info!("[user_file] {removed} stale scratch entries removed at start");
    }
}

pub(crate) fn temp_path(kind: &str) -> Result<PathBuf, String> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static SEQ: AtomicU64 = AtomicU64::new(0);

    #[cfg(target_os = "android")]
    let dir = crate::android::app_data_dir().join("tmp");
    #[cfg(not(target_os = "android"))]
    let dir = std::env::temp_dir().join("kite-gc");
    std::fs::create_dir_all(&dir).map_err(|e| format!("creating the temp dir: {e}"))?;
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    Ok(dir.join(format!("{kind}-{}-{n}", std::process::id())))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn name_from_an_external_storage_document_uri() {
        let uri = "content://com.android.externalstorage.documents/document/primary%3ADownload%2F2026-09-10_152340_flight_0.tlog";
        assert_eq!(name_from_source(uri), "2026-09-10_152340_flight_0.tlog");
        let usb = "content://com.android.externalstorage.documents/document/1A2B-3C4D%3ALOG00001.TXT";
        assert_eq!(name_from_source(usb), "LOG00001.TXT");
    }

    #[test]
    fn a_document_uri_without_a_name_yields_no_extension() {
        let uri = "content://com.android.providers.downloads.documents/document/msf%3A1234";
        let name = name_from_source(uri);
        assert_eq!(name, "1234");
        assert_eq!(Path::new(&name).extension(), None);
    }

    #[test]
    fn name_from_a_file_url_is_decoded_and_keeps_its_colons() {
        let url = "file:///private/var/mobile/Inbox/Flight%2012%3A30.bbl?x=1";
        assert_eq!(name_from_source(url), "Flight 12:30.bbl");
    }

    #[test]
    fn a_plain_path_passes_through() {
        assert_eq!(name_from_source("LOG00001.TXT"), "LOG00001.TXT");
        assert_eq!(name_from_source("logs/00000042.BIN"), "00000042.BIN");
        assert_eq!(name_from_source("weird%20name.ulg"), "weird%20name.ulg");
        assert_eq!(file_url_path("logs/00000042.BIN"), None);
    }

    #[test]
    fn a_file_url_becomes_a_path() {
        let path = file_url_path("file:///var/mobile/Documents/My%20Log.ulg").unwrap();
        assert_eq!(path, Path::new("/var/mobile/Documents/My Log.ulg"));
        assert_eq!(path.extension().and_then(|e| e.to_str()), Some("ulg"));
    }

    #[test]
    fn percent_decoding_leaves_broken_escapes_alone() {
        assert_eq!(percent_decode("a%2Fb%zz%4"), "a/b%zz%4");
        assert_eq!(percent_decode("%C3%BCber.txt"), "über.txt");
    }

    #[test]
    fn display_names_become_single_safe_file_names() {
        assert_eq!(safe_file_name("LOG00001.TXT"), "LOG00001.TXT");
        assert_eq!(safe_file_name("a/b\\c.bin"), "a_b_c.bin");
        assert_eq!(safe_file_name(".."), "import");
        assert_eq!(safe_file_name("  "), "import");
    }

    #[test]
    fn only_files_below_the_folder_count_as_inside() {
        let dir = std::env::temp_dir().join(format!("kite-picked-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("Inbox")).unwrap();
        let inner = dir.join("Inbox").join("LOG00001.TXT");
        std::fs::write(&inner, b"x").unwrap();
        let sibling = dir.with_file_name(format!("kite-picked-test-{}x.TXT", std::process::id()));
        std::fs::write(&sibling, b"x").unwrap();

        assert!(file_inside(&inner, &dir));
        assert!(!file_inside(&dir.join("Inbox"), &dir)); // a folder, not a file
        assert!(!file_inside(&dir, &dir));
        assert!(!file_inside(&sibling, &dir)); // same name prefix, not below it
        assert!(!file_inside(&dir.join("Inbox").join("..").join("..").join(sibling.file_name().unwrap()), &dir));
        assert!(!file_inside(&dir.join("missing.TXT"), &dir));

        let _ = std::fs::remove_file(&sibling);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_picked_path_is_read_in_place() {
        let seen = with_picked_file("some/dir/LOG00001.TXT", |p| Ok(p.to_path_buf())).unwrap();
        assert_eq!(seen, Path::new("some/dir/LOG00001.TXT"));
    }
}
