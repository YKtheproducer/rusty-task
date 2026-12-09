//! Diagnostics: append-only lifecycle log + panic capture.
//!
//! The log lives next to the executable (`<exe>.log`) and is also the first
//! thing shown in a hardening pass: if the process ever exits unexpectedly,
//! the reason is in this file. Unlike eprintln it works with the Windows
//! subsystem (no console attached).

use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

static LOG_PATH: Mutex<Option<PathBuf>> = Mutex::new(None);

pub fn init() {
    let path = crate::util::exe_path().with_extension("log");
    *LOG_PATH.lock().unwrap() = Some(path);
}

pub fn log(msg: &str) {
    let guard = LOG_PATH.lock().unwrap();
    let Some(path) = guard.as_ref() else {
        return;
    };
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(path) {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
        let _ = writeln!(f, "[{}] {}", now.as_millis(), msg);
    }
}

/// Install a panic hook that records the panic before the process dies.
pub fn install_panic_hook() {
    std::panic::set_hook(Box::new(|info| {
        let where_ = info.location().map(|l| format!("{}:{}", l.file(), l.line())).unwrap_or_default();
        let payload = info
            .payload()
            .downcast_ref::<&str>()
            .map(|s| s.to_string())
            .or_else(|| info.payload().downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "unknown panic".to_string());
        log(&format!("PANIC at {}: {}", where_, payload));
    }));
}