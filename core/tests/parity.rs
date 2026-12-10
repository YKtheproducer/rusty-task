//! Golden + unit tests for everything ported from `tinytask-1-77.exe`.
//!
//! `golden/sample1.rec` was recorded by the shipped binary itself (see
//! PARITY.md §11): known scripted input, captured with GetAsyncKeyState
//! polling at 10 ms, saved through TinyTask's own save dialog.

use std::path::PathBuf;

use rusty_core::event::{
    events_from_bytes, events_to_bytes, inspect_load, ty, Event, EVENT_LEN,
};
use rusty_core::ini::{load_from_text, render};
use rusty_core::plan::{build_plan, StepAction};
use rusty_core::recording::{format_clock, Recording};
use rusty_core::settings::{Settings, Speed};

fn golden(name: &str) -> Vec<u8> {
    let mut p = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    p.push("tests/golden");
    p.push(name);
    std::fs::read(p).expect("golden file")
}

#[test]
fn golden_sample_loads_and_round_trips_byte_identical() {
    let bytes = golden("sample1.rec");
    assert_eq!(bytes.len(), 380);
    assert_eq!(bytes.len() % EVENT_LEN, 0);
    assert_eq!(bytes[0], 0, "original loader requires a zero first byte");
    assert!(inspect_load(&bytes).is_none());

    let events = events_from_bytes(&bytes).expect("parse");
    assert_eq!(events.len(), 19);
    // re-serialization must reproduce the original file byte for byte
    assert_eq!(events_to_bytes(&events), bytes);
}

#[test]
fn golden_sample_event_sequence_is_exact() {
    let bytes = golden("sample1.rec");
    let e = events_from_bytes(&bytes).unwrap();
    // The scripted input (types and data fields are fully deterministic;
    // ticks are absolute GetTickCount values and only checked as deltas).
    let expect: &[(u32, u32, u32)] = &[
        (ty::MOUSE_MOVE, 150, 150),
        (ty::MOUSE_MOVE, 180, 160),
        (ty::L_DOWN, 180, 160),
        (ty::L_UP, 180, 160),
        (ty::MOUSE_MOVE, 230, 190),
        (ty::R_DOWN, 230, 190),
        (ty::R_UP, 230, 190),
        (ty::KEY_DOWN, 0x41, 30), // A, scan 30
        (ty::KEY_UP, 0x41, 30),
        (ty::KEY_DOWN, 0x42, 48), // B, scan 48
        (ty::KEY_UP, 0x42, 48),
        (ty::MOUSE_MOVE, 120, 210),
        (ty::L_DOWN, 120, 210),
        (ty::L_UP, 120, 210),
        (ty::MOUSE_MOVE, 260, 230),
    ];
    for (i, (ty_, d1, d2)) in expect.iter().enumerate() {
        assert_eq!(e[i].ty, *ty_, "event {} type", i);
        if e[i].ty == ty::KEY_DOWN || e[i].ty == ty::KEY_UP {
            assert_eq!(e[i].vk(), *d1, "event {} vk", i);
            assert_eq!(e[i].scan(), *d2, "event {} scan", i);
        } else {
            assert_eq!(e[i].data1, *d1, "event {} d1", i);
            assert_eq!(e[i].data2, *d2, "event {} d2", i);
        }
    }
    // tail: the Ctrl+Shift+Alt+R stop hotkey (downs only; the cleanup releases
    // them after the poll timer stops, so no ups are recorded)
    assert_eq!(e[15].ty, ty::KEY_DOWN);
    assert_eq!(e[15].vk(), 0x11);
    assert_eq!(e[16].vk(), 0x10);
    assert_eq!(e[17].vk(), 0x12);
    assert_eq!(e[18].vk(), 0x52);
    // monotonic ticks
    for w in e.windows(2) {
        assert!(w[1].tick >= w[0].tick);
    }
}

#[test]
fn loader_validation_matches_original_warnings() {
    // exactly one empty event record loads silently
    assert!(inspect_load(&[0u8; 20]).is_none());
    let issue = inspect_load(&[1, 0, 0, 0]).unwrap();
    assert!(issue.first_byte_nonzero);
    assert!(!issue.size_is_small);
    let issue = inspect_load(&[0; 39]).unwrap();
    assert!(issue.misaligned);
    let issue = inspect_load(&[0]).unwrap();
    assert!(issue.size_is_small);
    // any misaligned size warns, including tiny ones
    assert!(inspect_load(&[0, 0]).unwrap().misaligned);
    // a recording that starts with a mouse-down trips the first-byte rule
    let e = Event::new(ty::L_DOWN, 0, 0, 0, 0);
    assert!(inspect_load(&events_to_bytes(&[e])).unwrap().first_byte_nonzero);
    // moves and key-downs are fine
    let ok = Event::new(ty::MOUSE_MOVE, 0, 0, 0, 0);
    assert!(inspect_load(&events_to_bytes(&[ok])).is_none());
}

fn synthetic() -> Recording {
    // 11 events: 7 moves (100 ms apart), a left click pair, two keys
    let mut v = Vec::new();
    for i in 0..7u32 {
        v.push(Event::new(ty::MOUSE_MOVE, 100 + i, 100 + i, i * 100, 1));
    }
    v.push(Event::new(ty::L_DOWN, 106, 106, 700, 1));
    v.push(Event::new(ty::L_UP, 106, 106, 760, 1));
    v.push(Event::new(ty::KEY_DOWN, 0x41, 30, 900, 1));
    v.push(Event::new(ty::KEY_UP, 0x41, 30, 950, 1));
    Recording::from_events(v)
}

#[test]
fn speed_semantics_match_binary() {
    assert_eq!(Speed::from_internal(0), Speed::Normal);
    assert_eq!(Speed::from_internal(1), Speed::Half);
    assert_eq!(Speed::from_internal(2).delay_ms(100), 50);
    assert_eq!(Speed::from_internal(7).delay_ms(100), 14);
    assert_eq!(Speed::from_internal(100).delay_ms(100), 1);
    assert_eq!(Speed::Half.delay_ms(100), 200);
    assert_eq!(Speed::Normal.label(), "Play Speed: 1x");
    assert_eq!(Speed::Half.label(), "Play Speed: ½x");
    assert_eq!(Speed::Fast(3).label(), "Play Speed: 3x");
}

#[test]
fn plan_normal_keeps_recorded_gaps() {
    let rec = synthetic();
    let plan = build_plan(&rec, Speed::Normal);
    let play: Vec<usize> = plan
        .steps
        .iter()
        .filter_map(|s| match s.action {
            StepAction::Play(i) => Some(i),
            _ => None,
        })
        .collect();
    assert_eq!(play, (0..11).collect::<Vec<_>>());
    // first step has no delay; the rest carry the recorded gaps
    // (100 ms between moves, 60 ms for L-down→L-up, 140 ms to the key-down)
    let expected: &[(usize, u32)] = &[
        (1, 100), (2, 100), (3, 100), (4, 100), (5, 100), (6, 100), (7, 100),
        (8, 60), (9, 140), (10, 50),
    ];
    for (idx, want) in expected {
        let got = plan
            .steps
            .iter()
            .find(|s| matches!(s.action, StepAction::Play(i) if i == *idx))
            .unwrap()
            .delay_ms;
        assert_eq!(got, *want, "gap before event {}", idx);
    }
    assert!(plan.mouse_was_used);
}

#[test]
fn plan_half_speed_doubles_and_fast_divides() {
    let rec = synthetic();
    let half = build_plan(&rec, Speed::Half);
    assert_eq!(half.steps[1].delay_ms, 200);
    let fast = build_plan(&rec, Speed::from_internal(2));
    assert_eq!(fast.steps[1].delay_ms, 50);
    let f3 = build_plan(&rec, Speed::from_internal(3));
    assert_eq!(f3.steps[1].delay_ms, 33);
}

#[test]
fn plan_100x_bursts_moves_and_keeps_1ms_for_keys() {
    let rec = synthetic();
    let plan = build_plan(&rec, Speed::Max);
    let plays: Vec<usize> = plan
        .steps
        .iter()
        .filter_map(|s| match s.action {
            StepAction::Play(i) => Some(i),
            _ => None,
        })
        .collect();
    // move runs are collapsed: events 1..6 are fast-forwarded (one boundary
    // reposition at index 6), everything else plays once
    assert_eq!(plays, vec![0, 7, 8, 9, 10]);
    let fast: Vec<usize> = plan
        .steps
        .iter()
        .filter_map(|s| match s.action {
            StepAction::FastMove(i) => Some(i),
            _ => None,
        })
        .collect();
    // the burst starts after the first played move; only the run's last
    // move (index 6, followed by the click) is a burst boundary
    assert_eq!(fast, vec![6]);
    assert!(plan.had_burst);
    // after a burst the delay is 75 ms; everything after a click is 1 ms
    let d7 = plan
        .steps
        .iter()
        .find(|s| matches!(s.action, StepAction::Play(7)))
        .unwrap()
        .delay_ms;
    assert_eq!(d7, 75);
    for idx in 8..=10 {
        let d = plan
            .steps
            .iter()
            .find(|s| matches!(s.action, StepAction::Play(i) if i == idx))
            .unwrap()
            .delay_ms;
        assert_eq!(d, 1, "100x uses 1 ms between non-move steps");
    }
}

#[test]
fn plan_stops_bursting_after_left_down_like_the_original() {
    // moves, left-down, moves, left-up: the second move run must NOT burst
    let v = vec![
        Event::new(ty::MOUSE_MOVE, 0, 0, 0, 1),
        Event::new(ty::MOUSE_MOVE, 1, 1, 100, 1),
        Event::new(ty::MOUSE_MOVE, 2, 2, 200, 1),
        Event::new(ty::L_DOWN, 2, 2, 300, 1),
        Event::new(ty::MOUSE_MOVE, 3, 3, 400, 1),
        Event::new(ty::MOUSE_MOVE, 4, 4, 500, 1),
        Event::new(ty::L_UP, 4, 4, 600, 1),
    ];
    let plan = build_plan(&Recording::from_events(v), Speed::Max);
    let fast: Vec<usize> = plan
        .steps
        .iter()
        .filter_map(|s| match s.action {
            StepAction::FastMove(i) => Some(i),
            _ => None,
        })
        .collect();
    // only the first run bursts, at the boundary before the click (index 2)
    assert_eq!(fast, vec![2]);
    // after the left-down the burst logic is disabled; the rest is 1 ms apart
    for i in 4..=6usize {
        let d = plan
            .steps
            .iter()
            .find(|s| matches!(s.action, StepAction::Play(j) if j == i))
            .unwrap()
            .delay_ms;
        assert_eq!(d, 1, "100x still uses 1 ms between non-burst steps");
    }
}

#[test]
fn trim_stop_click_drops_the_stop_sequence() {
    let own = 0x777;
    let v = vec![
        Event::new(ty::MOUSE_MOVE, 1, 1, 0, 9),
        Event::new(ty::KEY_DOWN, 0x41, 30, 10, 9),
        // user clicks the toolbar's Stop button: L-down on our window
        Event::new(ty::L_DOWN, 50, 50, 20, own),
        Event::new(ty::L_UP, 50, 50, 25, own),
        Event::new(ty::MOUSE_MOVE, 99, 99, 30, own),
    ];
    let mut rec = Recording::from_events(v);
    rec.trim_stop_click(own);
    assert_eq!(rec.len(), 2);
    assert_eq!(rec.events[1].vk(), 0x41);
}

#[test]
fn clock_format_matches_original_titles() {
    assert_eq!(format_clock(0), "REC 00:00");
    assert_eq!(format_clock(65_000), "REC 01:05");
}

#[test]
fn ini_round_trip_and_original_compat() {
    // the real tinytask-1-77.ini shipped by the program
    let text = "[TinyTask]\nwindow_x=1138\nwindow_y=846\nspeed=0\nspeed_custom=8\nrecord_key=0\nplay_key=0\ntopmost=0\nhide_captions=0\ntoolbar_padding=5\n";
    let s = load_from_text(text);
    assert_eq!(s.window_x, 1138);
    assert_eq!(s.speed, Speed::Normal);
    assert_eq!(s.speed_custom, 8);
    assert_eq!(s.toolbar_padding, 5);
    // empty file → documented defaults
    let d = load_from_text("");
    assert_eq!(d.speed, Speed::Normal);
    assert_eq!(d.speed_custom, 8);
    assert_eq!(d.toolbar_padding, 5);
    assert_eq!(d.sample_ms, None);
    // render/load stability for our extensions
    let mut s2 = Settings::default();
    s2.playback_loops = 3;
    s2.continuous_playback = true;
    s2.sample_ms = Some(10);
    assert_eq!(load_from_text(&render(&s2)), s2);
}

#[test]
fn recording_stop_shortcut_removes_its_releases_and_keeps_unrelated_input() {
    let mut rec = Recording::new();
    rec.duration_ms = 300;
    rec.events = vec![
        Event::key(0xA2, 0x1D, true, 20, 0), // independently held Ctrl
        Event::new(ty::MOUSE_MOVE, 20, 30, 60, 0),
        Event::key(0xA1, 0x36, true, 200, 0),
        Event::key(0xA4, 0x38, true, 220, 0),
        Event::key(0x52, 0x13, true, 240, 0),
        Event::new(ty::MOUSE_MOVE, 21, 31, 260, 0),
        Event::key(0x52, 0x13, false, 270, 0),
        Event::key(0xA4, 0x38, false, 280, 0),
        Event::key(0xA2, 0x1D, false, 290, 0),
    ];
    let expected = [rec.events[0], rec.events[1], rec.events[5], rec.events[8]];
    rec.trim_stop_hotkey(0);
    assert_eq!(rec.events, expected);
}
