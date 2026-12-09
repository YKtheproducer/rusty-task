//! Entry point — mirrors the original's startup order (PARITY.md §7):
//! * own binary larger than the pristine player → embedded recording mode
//!   (hidden window, autoplay, self-close when done),
//! * otherwise a command-line argument loads a `.rec`,
//! * otherwise normal UI.
//!
//! Windows subsystem: no console window appears (like the original .exe).
#![windows_subsystem = "windows"]

mod app;
mod dialogs;
mod diag;
mod ffi;
mod mainwin;
mod menu;
mod player;
mod screen;
mod recorder;
mod toolbar;
mod util;

use std::path::PathBuf;

use crate::ffi::*;
use crate::mainwin::{create_window, register_class};
use crate::util::*;

use crate::app::App;

fn main() {
    diag::init();
    diag::install_panic_hook();
    diag::log(&format!("startup: pid={} args={:?}", std::process::id(), std::env::args().collect::<Vec<_>>()));

    let exe = exe_path();

    // diagnostic escape hatch: opens a save dialog and reports the result
    if std::env::args().any(|a| a == "--dialogtest") {
        let p = dialogs::pick_save(std::ptr::null_mut(), dialogs::FILTER_REC, "test.rec");
        eprintln!("dialogtest result: {:?}", p);
        return;
    }

    // diagnostic capture: --selftest-record <ms> <path>
    // records without any UI for <ms> milliseconds and writes the .rec
    let args: Vec<String> = std::env::args().collect();
    if args.len() == 4 && args[1] == "--selftest-record" {
        let ms: u64 = args[2].parse().unwrap_or(1000);
        let path = std::path::PathBuf::from(&args[3]);
        run_headless_capture(ms, &path);
        return;
    }

    // batch compile: --compile <input.rec> <output.exe>
    if args.len() == 4 && args[1] == "--compile" {
        let input = std::path::PathBuf::from(&args[2]);
        let output = std::path::PathBuf::from(&args[3]);
        match run_batch_compile(&exe, &input, &output) {
            Ok(n) => println!("compiled {} events -> {}", n, output.display()),
            Err(e) => eprintln!("compile error: {}", e),
        }
        return;
    }

    let payload = detached_payload(&exe);

    match payload {
        Some(p) => {
            let events = rusty_core::event::events_from_bytes(&p.events);
            let aspects = match events {
                Ok(ev) if !ev.is_empty() => Some((ev, p.speed, p.loops)),
                _ => None,
            };
            match aspects {
                Some((_ev, _speed, _loops)) => run_embedded(exe, p),
                None => {
                    // corrupted payload: fall through to the normal window and
                    // show the warning instead of silently doing nothing
                    unsafe {
                        MessageBoxW(
                            std::ptr::null_mut(),
                            wide("This recording appears to be damaged.").as_ptr(),
                            wide("TinyTask").as_ptr(),
                            MB_ICONERROR | MB_SETFOREGROUND,
                        );
                    }
                    run_window(exe, None);
                }
            }
        }
        None => {
            let arg = std::env::args_os().nth(1);
            run_window(exe, arg.map(PathBuf::from));
        }
    }
}

/// Read the appended payload from a *copy* of ourselves (never the running
/// image), so edited files behave like the original's compiled exes.
fn detached_payload(_exe: &std::path::Path) -> Option<rusty_core::compile::CompiledPayload> {
    let bytes = std::fs::read(_exe).ok()?;
    rusty_core::compile::read_embedded(&bytes)
}

/// Compile a `.rec` into a standalone exe without any UI.
fn run_batch_compile(
    exe: &std::path::Path,
    input: &std::path::Path,
    output: &std::path::Path,
) -> Result<usize, String> {
    use rusty_core::compile::{append_native_payload, read_embedded};
    use rusty_core::event::{events_from_bytes, events_to_bytes};

    let bytes = std::fs::read(input).map_err(|e| format!("cannot read {}: {}", input.display(), e))?;
    let events = events_from_bytes(&bytes).map_err(|_| "not a valid recording".to_string())?;
    let mut host = std::fs::read(exe).map_err(|e| format!("cannot read own binary: {}", e))?;
    // strip an old payload trailer if this exe was itself compiled
    let total = std::fs::metadata(exe).map(|m| m.len() as usize).unwrap_or(host.len());
    if let Some(p) = read_embedded(&host) {
        host.truncate(total - p.events.len() - 17);
    }
    let events_bytes = events_to_bytes(&events);
    append_native_payload(&mut host, &events_bytes, 0, 1);
    let tmp = output.with_extension("tmp");
    std::fs::write(&tmp, &host).map_err(|e| format!("cannot write: {}", e))?;
    std::fs::rename(&tmp, output).map_err(|e| format!("cannot rename: {}", e))?;
    Ok(events.len())
}

/// Headless capture used by the parity harness (no window, no dialogs).
fn run_headless_capture(ms: u64, path: &std::path::Path) {
    use crate::player::PlayMsg;
    use crate::recorder::{RecMsg, Recorder};
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    let (tx, rx) = mpsc::channel::<RecMsg>();
    let _ = PlayMsg::Started; // keep the enum referenced
    let rec = Recorder::new(10);
    rec.start(tx).expect("recorder start");
    let deadline = Instant::now() + Duration::from_millis(ms);
    while Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
    }
    rec.stop();

    let mut recording = None;
    for _ in 0..500 {
        if let Ok(RecMsg::Stopped(rec)) = rx.try_recv() {
            recording = Some(rec);
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    match recording {
        Some(mut rec) => {
            rec.trim_stop_click(0);
            if rec.is_empty() {
                eprintln!("selftest-record: no events captured");
                return;
            }
            let bytes = rusty_core::event::events_to_bytes(&rec.events);
            match std::fs::write(path, &bytes) {
                Ok(()) => println!(
                    "selftest-record: {} events, {} bytes -> {}",
                    rec.len(),
                    bytes.len(),
                    path.display()
                ),
                Err(e) => eprintln!("selftest-record: write failed: {}", e),
            }
        }
        None => eprintln!("selftest-record: recorder did not stop"),
    }
}

fn run_embedded(exe: std::path::PathBuf, payload: rusty_core::compile::CompiledPayload) {
    register_class();
    let hwnd = create_window(|h| App::new(h, exe.clone(), Some(payload.clone())), true);
    let Some(hwnd) = hwnd else {
        unsafe {
            MessageBoxW(
                std::ptr::null_mut(),
                wide("Startup Failure: CreateWindow").as_ptr(),
                wide("Rusty Task").as_ptr(),
                MB_ICONERROR,
            );
        }
        return;
    };
    // load the embedded recording, then autoplay
    mainwin::load_embedded(hwnd, &payload);
    unsafe {
        PostMessageA(hwnd, 0x0111, 0x8003, 0);
        let mut msg = std::mem::zeroed::<MSG>();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

fn run_window(exe: std::path::PathBuf, arg: Option<PathBuf>) {
    register_class();
    let hwnd = create_window(|h| App::new(h, exe.clone(), None), false);
    let Some(hwnd) = hwnd else {
        unsafe {
            MessageBoxW(
                std::ptr::null_mut(),
                wide("Startup Failure: CreateWindow").as_ptr(),
                wide("Rusty Task").as_ptr(),
                MB_ICONERROR,
            );
        }
        return;
    };
    if let Some(path) = arg {
        mainwin::load_request(hwnd, &path);
    }
    unsafe {
        let mut msg = std::mem::zeroed::<MSG>();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}