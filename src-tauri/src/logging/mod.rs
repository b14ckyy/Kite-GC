// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// Application file logger.
//
// The codebase already logs liberally through the `log` facade (`log::info!`/`warn!`/`error!`/
// `debug!`), but until now no logger was installed — so every one of those calls was a silent no-op.
// This module installs a simple file logger so connection / handshake problems (e.g. a user who
// can't connect to a PX4 board) leave a diagnostic trail the user can hand back.
//
// Design:
// - One TXT file in the app data folder (`<AppData>/kite-gc/kite-gc.log`, or `data/` in portable
//   mode). The previous session's file is rotated to `kite-gc.log.prev` on each start, so there are
//   always exactly two: the current run + the one before. Bounded, easy to find, easy to send.
// - The level is user-configurable at runtime via Settings (OFF / Error / Warning / Debug). We rely
//   on `log::set_max_level` as the gate, so `set_level` is a single atomic store with no relocking.
// - Every record is flushed immediately: this is a low-volume diagnostic log, and flushing means a
//   crash mid-connect still leaves the last lines on disk.

use std::fs::{File, OpenOptions};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use log::{Level, LevelFilter, Log, Metadata, Record};

/// Open log file + its path. `None` until `init` succeeds.
struct LoggerState {
    writer: Option<BufWriter<File>>,
    path: Option<PathBuf>,
}

struct FileLogger {
    state: Mutex<LoggerState>,
}

/// Third-party crates whose Debug/Info output would bury ours. `reqwest`/`hyper` emit a line per HTTP
/// connection, and Kite polls ADS-B, tiles and the video API continuously — a Debug-level log was
/// ~90 % "starting new connection" noise, which is precisely the level a tester is asked to switch to.
/// They stay fully visible from **Warn** upwards, so a real failure is never hidden.
const NOISY_TARGETS: &[&str] = &[
    "reqwest", "hyper", "hyper_util", "h2", "rustls", "tokio_util", "want", "mio",
    "tao", "wry", "zbus", "tracing", "globset", "cranelift", "sqlx",
];

/// Is `target` one of `NOISY_TARGETS` (exact match or a `crate::module` child)?
fn is_noisy(target: &str) -> bool {
    NOISY_TARGETS.iter().any(|n| {
        target.starts_with(n) && (target.len() == n.len() || target[n.len()..].starts_with("::"))
    })
}

impl Log for FileLogger {
    fn enabled(&self, metadata: &Metadata) -> bool {
        // The `log` macros already gate on `log::max_level()` before calling us, so the level filter is
        // handled there. On top of that we drop sub-warning chatter from third-party crates (see
        // `NOISY_TARGETS`) — the level the user picks is meant to control OUR verbosity.
        if metadata.level() > Level::Warn && is_noisy(metadata.target()) {
            return false;
        }
        true
    }

    fn log(&self, record: &Record) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let line = format!(
            "{} [{}] {}: {}\n",
            chrono::Local::now().format("%Y-%m-%d %H:%M:%S%.3f"),
            level_tag(record.level()),
            record.target(),
            mask_url_credentials(&record.args().to_string()),
        );
        if let Ok(mut guard) = self.state.lock() {
            if let Some(w) = guard.writer.as_mut() {
                let _ = w.write_all(line.as_bytes());
                let _ = w.flush();
            }
        }
    }

    fn flush(&self) {
        if let Ok(mut guard) = self.state.lock() {
            if let Some(w) = guard.writer.as_mut() {
                let _ = w.flush();
            }
        }
    }
}

/// `scheme://user:pass@host` becomes `scheme://***@host`: stream URLs are logged, and users send the file in.
/// The authority ends at `/` or whitespace only, so a password with other characters is still covered.
fn mask_url_credentials(text: &str) -> std::borrow::Cow<'_, str> {
    if !text.contains("://") {
        return std::borrow::Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find("://") {
        let (head, tail) = rest.split_at(i + 3);
        out.push_str(head);
        let end = tail.find(|c: char| c == '/' || c.is_whitespace()).unwrap_or(tail.len());
        rest = match tail[..end].rfind('@') {
            Some(at) => {
                out.push_str("***");
                &tail[at..]
            }
            None => tail,
        };
    }
    out.push_str(rest);
    std::borrow::Cow::Owned(out)
}

/// Fixed-width level tag so columns line up in the file.
fn level_tag(level: Level) -> &'static str {
    match level {
        Level::Error => "ERROR",
        Level::Warn => "WARN ",
        Level::Info => "INFO ",
        Level::Debug => "DEBUG",
        Level::Trace => "TRACE",
    }
}

static LOGGER: FileLogger = FileLogger {
    state: Mutex::new(LoggerState {
        writer: None,
        path: None,
    }),
};

/// Map a settings string ("off"/"error"/"warning"/"debug") to a `LevelFilter`.
/// "debug" intentionally also captures Info-level records (the connection/handshake milestones).
pub fn level_from_str(s: &str) -> LevelFilter {
    match s.to_ascii_lowercase().as_str() {
        "off" => LevelFilter::Off,
        "error" => LevelFilter::Error,
        "warning" | "warn" => LevelFilter::Warn,
        "debug" => LevelFilter::Debug,
        _ => LevelFilter::Warn,
    }
}

/// Resolve the log directory, mirroring the DB-path logic (portable → `<exe>/data`, else AppData).
fn resolve_log_dir(portable: bool) -> PathBuf {
    if portable {
        if let Some(exe_dir) = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|p| p.to_path_buf()))
        {
            return exe_dir.join("data");
        }
    }

    #[cfg(target_os = "windows")]
    {
        if let Ok(appdata) = std::env::var("APPDATA") {
            return PathBuf::from(appdata).join("kite-gc");
        }
    }
    #[cfg(target_os = "linux")]
    {
        if let Ok(home) = std::env::var("HOME") {
            return PathBuf::from(home).join(".local").join("share").join("kite-gc");
        }
    }
    #[cfg(target_os = "macos")]
    {
        if let Ok(home) = std::env::var("HOME") {
            return PathBuf::from(home)
                .join("Library")
                .join("Application Support")
                .join("kite-gc");
        }
    }

    PathBuf::from(".")
}

/// Keep at most this many days of log files (older `kite-gc-*.log` are pruned on startup).
const LOG_RETENTION_DAYS: u64 = 30;

/// Install the file logger. Call once, as early as possible in `run()` so startup is captured.
///
/// `level` is the initial filter (the frontend re-applies the persisted user choice on startup).
/// MWPTools-style scheme: **one file per day** (`kite-gc-YYYY-MM-DD.log`), **appended** across
/// sessions on the same day, each session prefaced with a header block (time / version+build /
/// platform / level). Files older than `LOG_RETENTION_DAYS` are pruned. Logger-init failures are
/// printed to stderr and otherwise ignored — the app must still run without a log file.
pub fn init(level: LevelFilter, portable: bool) {
    let dir = resolve_log_dir(portable);
    if let Err(e) = std::fs::create_dir_all(&dir) {
        eprintln!("logging: cannot create log dir {}: {}", dir.display(), e);
        return;
    }
    prune_old_logs(&dir);

    let date = chrono::Local::now().format("%Y-%m-%d");
    let path = dir.join(format!("kite-gc-{date}.log"));

    let file = match OpenOptions::new().create(true).append(true).open(&path) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("logging: cannot open log file {}: {}", path.display(), e);
            return;
        }
    };

    {
        let mut guard = match LOGGER.state.lock() {
            Ok(g) => g,
            Err(_) => return,
        };
        guard.writer = Some(BufWriter::new(file));
        guard.path = Some(path.clone());
    }

    // `set_logger` only succeeds once for the process lifetime; ignore a double-init.
    let _ = log::set_logger(&LOGGER);
    log::set_max_level(level);

    write_session_header(level, portable);
}

/// Write the per-session header block straight to the file (raw — bypasses the level filter + the
/// per-line timestamp/level prefix), so each day-file clearly delimits sessions.
fn write_session_header(level: LevelFilter, portable: bool) {
    let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S");
    let sep = "=".repeat(64);
    write_raw(&format!("\n{sep}"));
    write_raw(&format!("Session start: {now}"));
    write_raw(&format!(
        "Kite Ground Control v{} (build {}, {}) \u{b7} {}/{} \u{b7} portable={}",
        env!("KITE_APP_VERSION"),
        env!("KITE_GIT_HASH"),
        if cfg!(debug_assertions) { "debug" } else { "release" },
        std::env::consts::OS,
        std::env::consts::ARCH,
        portable,
    ));
    // Running format + resolved paths — one glance tells a bug report's install story: where the
    // binary actually runs from (.dmg-installed app vs a stray .app, portable dir, translocation)
    // and where on-demand helpers (blackbox_decode) land. A relative helper dir here is an
    // immediate red flag (the macOS Beta 3 "cannot write bin/blackbox_decode" case, issue #20).
    if let Ok(exe) = std::env::current_exe() {
        write_raw(&format!("Exe: {}", exe.display()));
    }
    write_raw(&format!(
        "Helper dir: {}",
        crate::flightlog::decoder::install_dir().display()
    ));
    write_raw(&format!("Log level: {level}"));
    write_raw(&sep);
}

/// Append a one-line settings snapshot to the current day-file. Called once by the frontend after it
/// loads the persisted settings (the backend can't see them at startup), so the session block records
/// the active config. Raw line (no level gate / prefix).
pub fn log_session_settings(summary: &str) {
    write_raw(&format!("Settings: {summary}"));
}

/// Write a raw line (+ newline) directly to the log file, ignoring the level filter. Used for the
/// session header / settings snapshot. Best-effort.
fn write_raw(line: &str) {
    if let Ok(mut guard) = LOGGER.state.lock() {
        if let Some(w) = guard.writer.as_mut() {
            let _ = w.write_all(line.as_bytes());
            let _ = w.write_all(b"\n");
            let _ = w.flush();
        }
    }
}

/// Delete `kite-gc*.log*` files older than `LOG_RETENTION_DAYS` (by mtime). Best-effort; covers the
/// legacy `kite-gc.log`/`.prev` files too.
fn prune_old_logs(dir: &Path) {
    let max_age = std::time::Duration::from_secs(LOG_RETENTION_DAYS * 24 * 60 * 60);
    let now = std::time::SystemTime::now();
    let entries = match std::fs::read_dir(dir) {
        Ok(e) => e,
        Err(_) => return,
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = match name.to_str() {
            Some(n) => n,
            None => continue,
        };
        if !(name.starts_with("kite-gc") && name.contains(".log")) {
            continue;
        }
        if let Ok(modified) = entry.metadata().and_then(|m| m.modified()) {
            if now.duration_since(modified).map(|age| age > max_age).unwrap_or(false) {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }
}

/// Change the active log level at runtime (driven by Settings). Cheap atomic store.
pub fn set_level(level: LevelFilter) {
    log::set_max_level(level);
    log::info!("Log level changed to {}", level);
}

/// The active log file path (for "open log folder" in Settings), if logging is installed.
pub fn log_path() -> Option<PathBuf> {
    LOGGER.state.lock().ok().and_then(|g| g.path.clone())
}

/// True when `p` is the current log file or its `.prev` sibling — used by callers that want to avoid
/// touching live log files. (Currently unused outside this module; kept for completeness.)
#[allow(dead_code)]
pub fn is_log_file(p: &Path) -> bool {
    if let Some(active) = log_path() {
        return p == active
            || active
                .with_extension("log.prev")
                .file_name()
                .map(|n| Some(n) == p.file_name())
                .unwrap_or(false);
    }
    false
}

#[cfg(test)]
mod tests {
    use super::mask_url_credentials;

    #[test]
    fn url_credentials_are_masked() {
        let m = |s: &str| mask_url_credentials(s).into_owned();
        assert_eq!(
            m("RTSP start rtsp://user:pw@192.168.1.10:8554/live (transport=auto)"),
            "RTSP start rtsp://***@192.168.1.10:8554/live (transport=auto)"
        );
        assert_eq!(m("rtsp://admin:p@ss:w0rd@cam/stream"), "rtsp://***@cam/stream");
        assert_eq!(m("a http://u:p@h/x and https://k@h2 end"), "a http://***@h/x and https://***@h2 end");
        assert_eq!(m("MJPEG image failed to load (http://usér:pä@h:81/v)"), "MJPEG image failed to load (http://***@h:81/v)");
    }

    #[test]
    fn text_without_credentials_is_untouched() {
        for s in ["rtsp://192.168.1.10:8554/live", "no url, mail a@b.c", "http://host/path?mail=a@b.c", "ends with ://"] {
            assert_eq!(mask_url_credentials(s), s);
        }
    }
}
