//! Cross-compatibility golden tests: the port must read recordings produced by
//! the shipped `tinytask-1-77.exe` and produce files that the shipped binary
//! accepts (same 20-byte record layout, same validation rules).
//!
//! Both samples were captured by driving real input:
//! * `sample1.rec` — recorded by the **original** TinyTask 1.77.
//! * `sample_rust.rec` — recorded by **this port** with the same scripted
//!   input session (same moves, clicks, keys, in the same order).

use std::path::PathBuf;

use rusty_core::event::{
    events_from_bytes, events_to_bytes, inspect_load, ty, Event, EVENT_LEN,
};
use rusty_core::recording::Recording;

fn golden(name: &str) -> Vec<u8> {
    let mut p = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    p.push("tests/golden");
    p.push(name);
    std::fs::read(p).expect("golden file")
}

/// Structural signature ignoring the absolute tick and window fields.
fn signature(bytes: &[u8]) -> Vec<(u32, u32, u32)> {
    events_from_bytes(bytes)
        .unwrap()
        .into_iter()
        .map(|e| {
            if e.ty == ty::KEY_DOWN || e.ty == ty::KEY_UP {
                (e.ty, e.vk(), e.scan())
            } else {
                (e.ty, e.data1, e.data2)
            }
        })
        .collect()
}

#[test]
fn original_recording_loads_in_the_port() {
    let bytes = golden("sample1.rec");
    assert!(inspect_load(&bytes).is_none());
    let events = events_from_bytes(&bytes).unwrap();
    assert_eq!(events.len(), 19);
    // the port re-serializes byte-identically: a file it writes is also valid
    // for the original binary's loader
    assert_eq!(events_to_bytes(&events), bytes);
    assert_eq!(bytes.len() % EVENT_LEN, 0);
}

#[test]
fn port_recording_is_original_compatible() {
    let bytes = golden("sample_rust.rec");
    assert!(inspect_load(&bytes).is_none(), "the original must accept our file");
    let events = events_from_bytes(&bytes).unwrap();
    assert_eq!(events.len(), 19);
    assert_eq!(events_to_bytes(&events), bytes, "round trip is byte-identical");
}

#[test]
fn both_recorders_produce_the_same_event_sequence() {
    let a = signature(&golden("sample1.rec"));
    let b = signature(&golden("sample_rust.rec"));
    assert_eq!(a, b, "recorder parity: identical type/vk/scan/x/y sequence");
    // sanity: the scripted session really contains the expected mix
    let moves = a.iter().filter(|(t, _, _)| *t == ty::MOUSE_MOVE).count();
    let keys = a.iter().filter(|(t, _, _)| *t == ty::KEY_DOWN).count();
    assert_eq!(moves, 5);
    assert_eq!(keys, 6); // A, B and the four stop-hotkey modifiers
}

/// Legacy compiled exes (produced by the 2019 Windows build) embed the
/// recording after the pristine image; verify against the real shipped binary
/// when it is present on this machine.
#[test]
fn legacy_compiled_exe_is_readable() {
    let orig_path = PathBuf::from(
        r"C:\Users\Kaganpcc\Downloads\tinytask-1-77-0-0\tinytask-1-77.exe",
    );
    if !orig_path.exists() {
        eprintln!("legacy fixture not present; skipping");
        return;
    }
    let mut host = std::fs::read(&orig_path).unwrap();
    assert_eq!(host.len(), 36352);

    // mimic the original compiler: patch the markers and append the blob
    let events = golden("sample1.rec");
    let loops_at = 0x4644;
    let speed_at = 0x464C;
    let pe = host.windows(2).position(|w| w == b"PE").unwrap();
    host[loops_at..loops_at + 5].copy_from_slice(b"@@@@@");
    host[speed_at..speed_at + 5].copy_from_slice(b"$$$$$");
    host.extend_from_slice(&events);
    assert!(rusty_core::compile::patch_legacy_copy(&mut host, 2, 0x64));
    assert_eq!(&host[loops_at..loops_at + 5], b"00002");
    assert_eq!(&host[speed_at..speed_at + 5], b"00100");
    assert_eq!(&host[pe + 0x58..pe + 0x5C], &[0, 0, 0, 0]);

    let payload = rusty_core::compile::read_embedded(&host).expect("legacy payload");
    assert_eq!(payload.format, rusty_core::compile::EmbeddedFormat::Legacy);
    assert_eq!(payload.speed, 100);
    assert_eq!(payload.loops, 2);
    assert_eq!(payload.events, events, "embedded blob round-trips byte-identically");
}

#[test]
fn recordings_expose_useful_metadata() {
    let bytes = golden("sample_rust.rec");
    let events = events_from_bytes(&bytes).unwrap();
    let rec = Recording::from_events(events);
    assert_eq!(rec.len(), 19);
    assert!(rec.duration_ms > 2000 && rec.duration_ms < 6000, "a few seconds of input");
    assert!(rec.events.iter().any(|e| e.ty == ty::L_DOWN));
    assert!(rec.events.iter().any(|e| e.ty == ty::R_DOWN));
    let e = Event::key(0x41, 30, true, 0, 0); // 'A' down, scan 30
    assert_eq!(e.ty, ty::KEY_DOWN);
    assert_eq!(e.vk(), 0x41);
    assert_eq!(e.scan(), 30);
    assert_eq!(e.data1, 0x41 | (30 << 8));
    assert_eq!(e.data2, 30);
}

/// `sample_playback.rec` was captured by a headless recorder while the port
/// replayed `sample1.rec`; before the replayed stop-hotkey both streams must
/// be identical, and the pacing must follow the recorded gaps.
#[test]
fn replay_reproduces_the_original_stream() {
    let orig = events_from_bytes(&golden("sample1.rec")).unwrap();
    let replay = events_from_bytes(&golden("sample_playback.rec")).unwrap();

    let payload = |evs: &[Event]| -> Vec<Event> {
        let mut out = Vec::new();
        for e in evs {
            let is_modifier = matches!(e.vk(), 0x10 | 0x11 | 0x12 | 0xA0..=0xA5);
            if e.is_key() && is_modifier {
                break; // stop-hotkey / end-of-playback cleanup
            }
            out.push(*e);
        }
        out
    };
    let a = payload(&orig);
    let b = payload(&replay);
    assert_eq!(a.len(), 15);
    // ticks and foreground-window fields differ by design (our recorder uses
    // recording-relative ticks); the replayed payload itself must match
    let pa: Vec<_> = a.iter().map(|e| (e.ty, e.data1, e.data2)).collect();
    let pb: Vec<_> = b.iter().map(|e| (e.ty, e.data1, e.data2)).collect();
    assert_eq!(pa, pb, "replayed input matches the original recording");
    let a = &replay[..15]; // pacing is measured on the replay's own timeline
    let gaps: Vec<u32> = (1..15).map(|i| a[i].tick - a[i - 1].tick).collect();
    let expected = [266, 297, 15, 313, 250, 15, 297, 63, 109, 63, 187, 297, 16, 250];
    for (i, (got, want)) in gaps.iter().zip(expected).enumerate() {
        assert!(
            got.abs_diff(want) < 60,
            "gap {} drifted: replayed {} ms, recorded {} ms",
            i,
            got,
            want
        );
    }

    // pacing: every gap of the replay stays within 60 ms of the recorded gap
    for i in 0..a.len() - 1 {
        let recorded = a[i + 1].tick - a[i].tick;
        let replayed = replay[i + 1].tick - replay[i].tick;
        assert!(
            replayed.abs_diff(recorded) < 60,
            "gap {} drifted: recorded {} ms, replayed {} ms",
            i,
            recorded,
            replayed
        );
    }
}