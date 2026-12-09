//! Context menu — mirrors the original's menu tree (PARITY.md §9).

use crate::app::{App, RunState, *};
use crate::ffi::*;
use crate::util::wide;
use rusty_core::settings::Speed;

pub fn build_context_menu(app: &mut App) -> HMENU {
    unsafe {
        let menu = CreatePopupMenu();
        let s = &app.settings;

        let checked = |cond: bool| -> UINT { if cond { MF_CHECKED } else { 0 } };

        let speed_label = s.speed.label();
        let half = wide("Play Speed:   ½x");
        let one = wide("Play Speed:   1x");
        let two = wide("Play Speed:   2x");
        let max = wide("Play Speed:   100x");
        let custom = wide(&format!("&Play Custom Speed: {}x", s.speed_custom_effective()));
        AppendMenuW(menu, checked(s.speed == Speed::Half), CMD_SPEED_HALF, half.as_ptr());
        AppendMenuW(menu, checked(s.speed == Speed::Normal), CMD_SPEED_1X, one.as_ptr());
        AppendMenuW(menu, checked(s.speed == Speed::Fast(2)), CMD_SPEED_2X, two.as_ptr());
        AppendMenuW(
            menu,
            checked(s.speed == Speed::Max),
            CMD_SPEED_100X,
            max.as_ptr(),
        );
        AppendMenuW(
            menu,
            checked(!matches!(
                s.speed,
                Speed::Normal | Speed::Half | Speed::Fast(2) | Speed::Max
            )),
            CMD_SPEED_CUSTOM_USE,
            custom.as_ptr(),
        );
        let set_custom = wide("&Set Custom Speed...");
        AppendMenuW(menu, 0, CMD_CUSTOM_SPEED_DLG, set_custom.as_ptr());
        let _ = speed_label;

        AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
        let cont = wide("&Continuous Playback");
        AppendMenuW(menu, checked(s.continuous_playback), CMD_CONTINUOUS, cont.as_ptr());
        let loops = wide(&format!("&Set Playback Loops...  ({})", s.loops_display()));
        AppendMenuW(menu, 0, CMD_LOOPS, loops.as_ptr());
        AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());

        // recording hotkey submenu
        let rec_menu = CreatePopupMenu();
        rec_item(rec_menu, 0, s.record_key, true);
        rec_item(rec_menu, 1, s.record_key, true);
        rec_item(rec_menu, 8, s.record_key, true);
        rec_item(rec_menu, 12, s.record_key, true);
        let rec_popup = wide("Recording &Hotkey");
        AppendMenuW(menu, MF_POPUP, rec_menu as usize, rec_popup.as_ptr());

        // playback hotkey submenu
        let play_menu = CreatePopupMenu();
        rec_item(play_menu, 0, s.play_key, false);
        rec_item(play_menu, 1, s.play_key, false);
        rec_item(play_menu, 8, s.play_key, false);
        rec_item(play_menu, 12, s.play_key, false);
        let play_popup = wide("Playback Hot&key");
        AppendMenuW(menu, MF_POPUP, play_menu as usize, play_popup.as_ptr());

        AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
        let top = wide("Always on &Top");
        AppendMenuW(menu, checked(s.topmost), CMD_TOPMOST, top.as_ptr());
        let caps = wide("Show Captions");
        AppendMenuW(menu, checked(!s.hide_captions), CMD_CAPTIONS, caps.as_ptr());
        if s.toolbar_image.is_empty() {
            let pick = wide("Use Custom Tool&bar...");
            AppendMenuW(menu, 0, CMD_TOOLBAR_PICK, pick.as_ptr());
        } else {
            let def = wide("Use &Default Toolbar");
            AppendMenuW(menu, checked(false), CMD_TOOLBAR_DEFAULT, def.as_ptr());
            let custom_item = wide("Use Custom Tool&bar...");
            AppendMenuW(menu, checked(true), CMD_TOOLBAR_PICK, custom_item.as_ptr());
        }
        AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
        let web = wide("TinyTask &Website");
        AppendMenuW(menu, 0, CMD_WEBSITE, web.as_ptr());
        let about = wide("&About Rusty Task");
        AppendMenuW(menu, 0, CMD_ABOUT, about.as_ptr());

        // playback mode submenu
    let mode_menu = CreatePopupMenu();
    let classic = wide("Classic (recorded timing)");
    let advanced = wide("Advanced (waits for visuals)");
    let mode_checked = |m: rusty_core::settings::PlaybackMode| -> UINT {
        if app.settings.mode == m { MF_CHECKED } else { 0 }
    };
    AppendMenuW(mode_menu, mode_checked(rusty_core::settings::PlaybackMode::Classic), CMD_MODE_CLASSIC, classic.as_ptr());
    AppendMenuW(mode_menu, mode_checked(rusty_core::settings::PlaybackMode::Advanced), CMD_MODE_ADVANCED, advanced.as_ptr());
    let mode_popup = wide("Playback Mode");
    AppendMenuW(menu, MF_POPUP, mode_menu as usize, mode_popup.as_ptr());

    let add_wait = wide("Add Visual Wait (cursor area)...");
    AppendMenuW(menu, 0, CMD_ADD_VISUAL_WAIT, add_wait.as_ptr());
    let vto = wide(&format!("Vision Timeout: {} ms", app.settings.vision_timeout_ms));
    AppendMenuW(menu, 0, CMD_VISION_TIMEOUT, vto.as_ptr());

    let hint = wide(match app.state {
            RunState::Recording => "Recording…",
            RunState::Playing => "Playing…",
            RunState::Idle if app.rec.is_empty() => "Nothing Recorded — press the blue button",
            RunState::Idle => "Ready",
        });
        AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
        AppendMenuW(menu, 0, 0, hint.as_ptr());

        menu
    }
}

fn rec_item(menu: HMENU, value: u32, current: u32, for_record: bool) {
    // stored values: 0 = Ctrl+Shift+Alt+R/P, 1 = PrintScreen, 8 = F8, 12 = F12
    let labels = ["Control + Shift + Alt + R", "Print Screen", "F8", "F12"];
    let idx = match value {
        1 => 1,
        8 => 2,
        12 => 3,
        _ => 0,
    };
    let chosen = if value == 0 {
        if for_record {
            "Control + Shift + Alt + R"
        } else {
            "Control + Shift + Alt + P"
        }
    } else {
        labels[idx]
    };
    let id = if for_record {
        CMD_REC_HOTKEY_BASE + idx
    } else {
        CMD_PLAY_HOTKEY_BASE + idx
    };
    let label = wide(chosen);
    unsafe {
        AppendMenuW(menu, if value == current { MF_CHECKED } else { 0 }, id, label.as_ptr());
    }
}