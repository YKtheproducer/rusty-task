//! Application state machine — a faithful port of the original window proc's
//! command set (`0x8000`–`0x801b`, PARITY.md §7–§9) with the documented
//! robustness fixes.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

use rusty_core::compile::{append_native_payload, read_embedded, CompiledPayload};
use rusty_core::event::{events_from_bytes, events_to_bytes, LoadIssue};
use rusty_core::ini;
use rusty_core::recording::{format_clock, Recording};
use rusty_core::settings::{Hotkey, PlaybackMode, Settings, Speed};

use crate::dialogs;
use crate::ffi::*;
use crate::player::{PlayMsg, Player};
use crate::recorder::{RecMsg, Recorder};
use crate::toolbar::Toolbar;
use crate::util::*;

pub const CMD_OPEN: usize = 0x8000;
pub const CMD_SAVE: usize = 0x8001;
pub const CMD_RECORD: usize = 0x8002;
pub const CMD_PLAY: usize = 0x8003;
pub const CMD_COMPILE: usize = 0x8004;
pub const CMD_MENU: usize = 0x8005;
pub const CMD_SPEED_HALF: usize = 0x8006;
pub const CMD_SPEED_1X: usize = 0x8007;
pub const CMD_SPEED_2X: usize = 0x8008;
pub const CMD_SPEED_CUSTOM_USE: usize = 0x8009;
pub const CMD_SPEED_100X: usize = 0x800a;
pub const CMD_CONTINUOUS: usize = 0x800b;
pub const CMD_LOOPS: usize = 0x800c;
pub const CMD_WEBSITE: usize = 0x800d;
pub const CMD_ABOUT: usize = 0x800e;
pub const CMD_REC_HOTKEY_BASE: usize = 0x800f;
pub const CMD_PLAY_HOTKEY_BASE: usize = 0x8013;
pub const CMD_TOPMOST: usize = 0x8017;
pub const CMD_CAPTIONS: usize = 0x8018;
pub const CMD_TOOLBAR_PICK: usize = 0x801a;
pub const CMD_TOOLBAR_DEFAULT: usize = 0x801b;
pub const CMD_CUSTOM_SPEED_DLG: usize = 0x8019;
pub const CMD_MODE_CLASSIC: usize = 0x8020;
pub const CMD_MODE_ADVANCED: usize = 0x8021;
pub const CMD_ADD_VISUAL_WAIT: usize = 0x8022;
pub const CMD_VISION_TIMEOUT: usize = 0x8023;

pub const TIMER_UI: usize = 0x3ed;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RunState {
    Idle,
    Recording,
    Playing,
}

pub struct App {
    pub hwnd: HWND,
    pub exe: PathBuf,
    pub ini_path: PathBuf,
    pub settings: Settings,
    pub rec: Recording,
    pub rec_file: Option<PathBuf>,
    pub state: RunState,
    pub embedded: Option<CompiledPayload>,
    pub toolbar: Toolbar,
    pub hint: String,

    recorder: Recorder,
    player: Player,
    rec_tx: Sender<RecMsg>,
    rec_rx: Receiver<RecMsg>,
    play_tx: Sender<PlayMsg>,
    play_rx: Receiver<PlayMsg>,

    rec_clock: Option<Qpc>,
    play_clock: Option<Qpc>,
    play_loop: u32,
    record_stop_hotkey: Option<u32>,
    prev_rec: bool,
    prev_play: bool,
    /// Set when the user minimizes the window from its title bar; system
    /// minimization (fullscreen apps) restores automatically instead.
    user_minimized: bool,
    deactivated_at: Option<Instant>,
    last_watchdog_at: Instant,
    last_topmost_at: Instant,
    /// True while TrackPopupMenu runs: a menu command is deferred until the
    /// menu's modal loop has finished (opening a nested modal dialog from
    /// inside it corrupts the menu).
    menu_open: bool,
    pending_menu_cmd: Option<usize>,
    prev_show: bool,
}

impl App {
    pub fn new(hwnd: HWND, exe: PathBuf, embedded: Option<CompiledPayload>) -> Self {
        let ini_path = ini_path_for(&exe);
        let mut settings = if embedded.is_some() {
            Settings::default() // embedded exes skip the INI (parity)
        } else {
            ini::load(&ini_path)
        };
        let (rec_tx, rec_rx) = mpsc::channel();
        let (play_tx, play_rx) = mpsc::channel();
        let sample_ms = settings.sample_ms;
        if let Some(p) = &embedded {
            settings.speed = Speed::from_internal(p.speed);
            settings.playback_loops = p.loops.max(1);
        }
        Self {
            hwnd,
            exe,
            ini_path,
            settings,
            rec: Recording::new(),
            rec_file: None,
            state: RunState::Idle,
            embedded,
            toolbar: Toolbar::from_settings(None, 5),
            hint: String::new(),
            recorder: Recorder::new(sample_ms),
            player: Player::new(),
            rec_tx,
            rec_rx,
            play_tx,
            play_rx,
            rec_clock: None,
            play_clock: None,
            play_loop: 0,
            record_stop_hotkey: None,
            prev_rec: false,
            prev_play: false,
            user_minimized: false,
            deactivated_at: None,
            last_watchdog_at: Instant::now(),
            last_topmost_at: Instant::now(),
            menu_open: false,
            pending_menu_cmd: None,
            prev_show: false,
        }
    }

    pub fn topmost(&self) -> bool {
        self.settings.topmost
    }

    pub fn save_settings(&self) {
        let _ = ini::save(&self.ini_path, &self.settings);
    }

    /// Stop any running worker threads before the window goes away.
    pub fn shutdown_workers(&mut self) {
        if self.recorder.is_running() {
            self.recorder.stop();
        }
        self.player.shutdown();
    }

    pub fn recorder_running(&self) -> bool {
        self.recorder.is_running()
    }

    pub fn player_running(&self) -> bool {
        self.player.is_playing()
    }

    // ------------------------------------------------------------- file ops

    pub fn load_recording_file(&mut self, path: &Path) -> Result<(), String> {
        let bytes = fs::read(path).map_err(|e| format!("Unable to read file \"{}\": {}", path.display(), e))?;
        let events = events_from_bytes(&bytes);
        match events {
            Ok(ev) => {
                let mut rec = Recording::from_events(ev);
                rec.visual_waits = Recording::load_visual_waits(path);
                rec.title = path.display().to_string();
                if rec.is_empty() {
                    return Err("Nothing Recorded".into());
                }
                self.rec = rec;
                self.rec_file = Some(path.to_path_buf());
                self.set_hint(&format!("Loaded {} events", self.rec.len()));
                Ok(())
            }
            Err(issue) => {
                // parity: the original asks whether to try anyway
                let warn = load_issue_warning(issue);
                let proceed = dialogs::confirm(
                    self.hwnd,
                    &warn,
                    &path.display().to_string(),
                    self.topmost(),
                );
                if !proceed {
                    return Err("cancelled".into());
                }
                let mut rec = Recording::from_events(pad_and_parse_permissive(&bytes));
                rec.title = path.display().to_string();
                self.rec = rec;
                self.rec_file = Some(path.to_path_buf());
                Ok(())
            }
        }
    }

    pub fn save_recording_file(&mut self, path: &Path) -> Result<(), String> {
        if self.rec.is_empty() {
            return Err("nothing recorded".into());
        }
        let bytes = events_to_bytes(&self.rec.events);
        atomic_write(path, &bytes).map_err(|e| format!("Unable to write file: {}", e))?;
        // visual-wait templates live next to the .rec
        if let Err(e) = self.rec.save_visual_waits(path) {
            crate::diag::log(&format!("visual wait save failed: {}", e));
        }
        self.rec.title = path.display().to_string();
        self.rec_file = Some(path.to_path_buf());
        Ok(())
    }

    pub fn compile_to_exe(&mut self, path: &Path) -> Result<(), String> {
        if self.rec.is_empty() {
            return Err("nothing recorded".into());
        }
        let mut host =
            fs::read(&self.exe).map_err(|e| format!("Unable to read own binary: {}", e))?;
        let events = events_to_bytes(&self.rec.events);
        // drop any old payload trailer, then append a fresh one
        host.truncate(self.exe_size_bytes());
        append_native_payload(
            &mut host,
            &events,
            self.settings.speed.to_internal(),
            self.settings.playback_loops.max(1),
        );
        atomic_write(path, &host).map_err(|e| format!("Unable to write file: {}", e))?;
        Ok(())
    }

    fn exe_size_bytes(&self) -> usize {
        // without our native trailer if one exists
        match read_embedded(&fs::read(&self.exe).unwrap_or_default()) {
            Some(p) => {
                let total = fs::metadata(&self.exe).map(|m| m.len() as usize).unwrap_or(0);
                total - p.events.len() - 17
            }
            None => fs::metadata(&self.exe).map(|m| m.len() as usize).unwrap_or(0),
        }
    }

    // ------------------------------------------------------------- commands

    pub fn on_command(&mut self, id: usize) {
        match id {
            CMD_OPEN => {
                if self.state != RunState::Idle {
                    return;
                }
                if let Some(p) = dialogs::pick_open(self.hwnd, dialogs::FILTER_REC, "") {
                    if let Err(e) = self.load_recording_file(&p) {
                        if !e.contains("cancelled") && e != "Nothing Recorded" {
                            dialogs::error(self.hwnd, &e, self.topmost());
                        }
                    }
                    self.update_title();
                    self.invalidate();
                }
                self.repaint_after_modal();
            }
            CMD_SAVE => {
                if self.state != RunState::Idle || self.rec.is_empty() {
                    self.nothing_recorded();
                    return;
                }
                let initial = self
                    .rec_file
                    .as_ref()
                    .map(|p| p.display().to_string())
                    .unwrap_or_else(|| "recording1.rec".to_string());
                if let Some(p) = dialogs::pick_save(self.hwnd, dialogs::FILTER_REC, &initial) {
                    let path = ensure_ext(p, "rec");
                    if let Err(e) = self.save_recording_file(&path) {
                        dialogs::error(self.hwnd, &e, self.topmost());
                    }
                    self.update_title();
                    self.invalidate();
                }
                self.repaint_after_modal();
            }
            CMD_COMPILE => {
                if self.state != RunState::Idle || self.rec.is_empty() {
                    self.nothing_recorded();
                    return;
                }
                let initial = self
                    .rec_file
                    .as_ref()
                    .map(|p| p.with_extension("exe").display().to_string())
                    .unwrap_or_else(|| "recording1.exe".to_string());
                if let Some(p) = dialogs::pick_save(self.hwnd, dialogs::FILTER_EXE, &initial) {
                    let path = ensure_ext(p, "exe");
                    match self.compile_to_exe(&path) {
                        Ok(()) => {
                            let size = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
                            dialogs::info(
                                self.hwnd,
                                &format!(
                                    "Compile successful\n\n{}\n\nSize: {} bytes\nSpeed: {}\nLoops: {}",
                                    path.display(),
                                    size,
                                    self.settings.speed.label(),
                                    self.settings.loops_display()
                                ),
                                self.topmost(),
                            );
                        }
                        Err(e) => dialogs::error(self.hwnd, &format!("Compile Error\n\n{}", e), self.topmost()),
                    }
                }
            }
            CMD_RECORD => self.toggle_record(),
            CMD_PLAY => self.toggle_play(),
            CMD_MENU => self.show_menu(),
            CMD_SPEED_HALF => self.settings.speed = Speed::Half,
            CMD_SPEED_1X => self.settings.speed = Speed::Normal,
            CMD_SPEED_2X => self.settings.speed = Speed::Fast(2),
            CMD_SPEED_100X => self.settings.speed = Speed::Max,
            CMD_SPEED_CUSTOM_USE => self.settings.speed = Speed::from_internal(self.settings.speed_custom_effective()),
            CMD_CONTINUOUS => self.settings.continuous_playback = !self.settings.continuous_playback,
            CMD_LOOPS => self.ask_loops(),
            CMD_CUSTOM_SPEED_DLG => self.ask_custom_speed(),
            CMD_WEBSITE => {
                let url = wide("https://www.tinytask.net");
                let op = std::ptr::null();
                unsafe {
                    ShellExecuteW(self.hwnd, op, url.as_ptr(), std::ptr::null(), std::ptr::null(), 1);
                }
            }
            CMD_ABOUT => { dialogs::about(self.hwnd, &about_text(), self.topmost()); self.repaint_after_modal(); }
            CMD_TOPMOST => {
                self.settings.topmost = !self.settings.topmost;
                apply_topmost(self.hwnd, self.settings.topmost);
            }
            CMD_CAPTIONS => {
                self.settings.hide_captions = !self.settings.hide_captions;
                self.toolbar.captions = !self.settings.hide_captions;
                self.resize_to_toolbar();
            }
            CMD_TOOLBAR_PICK => {
                if let Some(p) = dialogs::pick_open(self.hwnd, ("Bitmaps (*.bmp)", "*.bmp", "bmp"), "") {
                    self.settings.toolbar_image = p.display().to_string();
                    self.reload_toolbar();
                }
            }
            CMD_TOOLBAR_DEFAULT => {
                self.settings.toolbar_image = String::new();
                self.reload_toolbar();
            }
            id if (CMD_REC_HOTKEY_BASE..CMD_REC_HOTKEY_BASE + 4).contains(&id) => {
                let choice = (id - CMD_REC_HOTKEY_BASE) as u32;
                let mapped = [0u32, 1, 8, 12][choice as usize];
                if mapped != 0 && mapped == self.settings.play_key {
                    dialogs::info(self.hwnd, "Hotkey Conflict: record and playback share that key", self.topmost());
                } else {
                    self.settings.record_key = mapped;
                    self.set_hint(&format!("Recording hotkey: {}", Hotkey::from_ini(mapped).label()));
                }
            }
            id if (CMD_PLAY_HOTKEY_BASE..CMD_PLAY_HOTKEY_BASE + 4).contains(&id) => {
                let choice = (id - CMD_PLAY_HOTKEY_BASE) as u32;
                let mapped = [0u32, 1, 8, 12][choice as usize];
                if mapped != 0 && mapped == self.settings.record_key {
                    dialogs::info(self.hwnd, "Hotkey Conflict: record and playback share that key", self.topmost());
                } else {
                    self.settings.play_key = mapped;
                    self.set_hint(&format!("Playback hotkey: {}", Hotkey::from_ini(mapped).label()));
                }
            }
            CMD_MODE_CLASSIC => {
                self.settings.mode = PlaybackMode::Classic;
                self.set_hint("Mode: Classic (recorded timing)");
            }
            CMD_MODE_ADVANCED => {
                self.settings.mode = PlaybackMode::Advanced;
                self.set_hint("Mode: Advanced (waits for screen visuals)");
            }
            CMD_VISION_TIMEOUT => self.ask_vision_timeout(),
            CMD_ADD_VISUAL_WAIT => {
                self.add_visual_wait()
            }
            _ => {}
        }
        self.invalidate();
    }

    fn ask_vision_timeout(&mut self) {
        let v = dialogs::prompt_number(
            self.hwnd,
            "Vision Wait Timeout",
            "Maximum wait for the visual to appear (ms):",
            self.settings.vision_timeout_ms as u32,
        );
        if let Some(v) = v {
            self.settings.vision_timeout_ms = (v as u64).clamp(200, 600_000);
        }
        self.repaint_after_modal();
    }

    /// Capture the screen around the cursor as a wait template and append a
    /// visual-wait event to the current recording.
    fn add_visual_wait(&mut self) {
        let grabber = crate::screen::ScreenGrabber::new();
        let mut pt = POINT { x: 0, y: 0 };
        get_cursor(&mut pt);
        let (cw, chh) = grabber.size();
        let size = 96.min(cw.min(chh));
        let Some(frame) = grabber.grab_around(pt.x, pt.y, size, size) else {
            dialogs::error(self.hwnd, "Could not capture the screen.", self.topmost());
            return;
        };
        let name = format!("wait at ({},{})", pt.x, pt.y);
        let template = rusty_core::vision::Template { name, frame };
        let timeout = self.settings.vision_timeout_ms as u32;

        if self.rec_file.is_none() && self.rec.is_empty() {
            // nothing to attach to: warn
            dialogs::info(
                self.hwnd,
                "Load or record something first: a visual wait is stored together\n\
                 with the recording (next to the .rec file).",
                self.topmost(),
            );
            return;
        }
        let id = self.rec.push_visual_wait(template.clone(), timeout);
        // persist the template next to the recording (if it has a file)
        if let Some(path) = self.rec_file.clone() {
            if let Err(e) = self.rec.save_visual_waits(&path) {
                crate::diag::log(&format!("visual wait save failed: {}", e));
            }
        }
        self.set_hint(&format!(
            "Visual wait #{} added ({} ms timeout) — plays in Advanced mode",
            id, timeout
        ));
        self.update_title();
    }

    fn repaint_after_modal(&mut self) {
        // the UI thread was frozen while a modal dialog ran: make sure the
        // toolbar is fully repainted once we are back
        self.invalidate();
        unsafe {
            UpdateWindow(self.hwnd);
        }
    }

    fn ask_loops(&mut self) {
        let v = dialogs::prompt_number(
            self.hwnd,
            "Set Playback Loops",
            &format!("Set the number of playback loops:  (current {})", self.settings.loops_display()),
            self.settings.loops_display(),
        );
        if let Some(v) = v {
            let clamped = if v < 1 { 1 } else { v };
            self.settings.playback_loops = clamped;
            self.settings.continuous_playback = false;
        }
        self.repaint_after_modal();
    }

    fn ask_custom_speed(&mut self) {
        let v = dialogs::prompt_number(
            self.hwnd,
            "Set Custom Speed",
            "   Playback speed multiplier (1-100):",
            self.settings.speed_custom_effective(),
        );
        if let Some(v) = v {
            let clamped = v.clamp(1, 1000);
            self.settings.speed_custom = clamped;
            self.settings.speed = Speed::from_internal(clamped);
        }
        self.repaint_after_modal();
    }

    pub fn toggle_record(&mut self) {
        self.toggle_record_with_hotkey(None);
    }

    fn toggle_record_with_hotkey(&mut self, hotkey: Option<u32>) {
        match self.state {
            RunState::Recording => {
                self.record_stop_hotkey = hotkey;
                self.recorder.stop();
                self.set_hint("Stopping…");
            }
            RunState::Playing => {}
            RunState::Idle => {
                if self.recorder.is_running() {
                    return;
                }
                if let Err(error) = self.recorder.start(self.rec_tx.clone()) {
                    dialogs::error(self.hwnd, &error, self.topmost());
                    return;
                }
                self.record_stop_hotkey = None;
                self.rec_clock = Some(Qpc::new());
                self.state = RunState::Recording;
                self.set_hint("Recording — hotkey again or toolbar to stop");
            }
        }
    }

    pub fn toggle_play(&mut self) {
        match self.state {
            RunState::Playing => {
                self.player.stop();
                self.set_hint("Stopping playback…");
            }
            RunState::Recording => {}
            RunState::Idle => {
                if self.player.is_playing() {
                    return;
                }
                if self.rec.is_empty() {
                    self.nothing_recorded();
                    return;
                }
                self.play_loop = 0;
                self.play_clock = Some(Qpc::new());
                self.state = RunState::Playing;
                if let Err(e) = self.player.start(self.rec.clone(), self.settings.clone(), self.play_tx.clone()) {
                    self.state = RunState::Idle;
                    self.play_clock = None;
                    dialogs::error(self.hwnd, &e, self.topmost());
                }
            }
        }
    }

    fn nothing_recorded(&mut self) {
        dialogs::info(
            self.hwnd,
            "Nothing Recorded\n\nPress the blue button to start a new recording",
            self.topmost(),
        );
    }

    // ------------------------------------------------------------- messages

    /// Called from the UI timer: hotkey edge detection + channel drain + title.
    pub fn on_tick(&mut self) {
        self.watchdog();
        // hotkeys (edge-triggered — the original re-posts while held; we don't)
        let rec_combo = hotkey_combo_down(self.settings.record_key, false);
        if rec_combo && !self.prev_rec {
            self.toggle_record_with_hotkey(Some(self.settings.record_key));
        }
        self.prev_rec = rec_combo;

        let play_combo = hotkey_combo_down(self.settings.play_key, true);
        if play_combo && !self.prev_play {
            self.toggle_play();
        }
        self.prev_play = play_combo;

        // Ctrl+Shift+Alt+S — bring the toolbar back (a fullscreen game covers
        // every window; this forces it visible again)
        let show_combo =
            async_key_down(0x11) && async_key_down(0x10) && async_key_down(0x12) && async_key_down(0x53);
        if show_combo && !self.prev_show {
            crate::diag::log("show hotkey: raising the toolbar");
            self.show_toolbar();
        }
        self.prev_show = show_combo;

        while let Ok(msg) = self.rec_rx.try_recv() {
            match msg {
                RecMsg::Started => {}
                RecMsg::Stopped(mut rec) => {
                    let own = self.hwnd as usize as u32;
                    if let Some(hotkey) = self.record_stop_hotkey.take() {
                        rec.trim_stop_hotkey(hotkey);
                    } else {
                        rec.trim_stop_click(own);
                    }
                    self.rec = rec;
                    self.rec_file = None;
                    self.state = RunState::Idle;
                    self.rec_clock = None;
                    self.set_hint(&format!("Recorded {} events", self.rec.len()));
                }
                RecMsg::Failed(e) => {
                    self.state = RunState::Idle;
                    self.rec_clock = None;
                    dialogs::error(self.hwnd, &e, self.topmost());
                }
            }
            self.update_title();
        }

        while let Ok(msg) = self.play_rx.try_recv() {
            match msg {
                PlayMsg::Started => self.set_hint("Playing"),
                PlayMsg::LoopFinished(n) => {
                    self.play_loop = n;
                }
                terminal @ (PlayMsg::Stopped | PlayMsg::Finished | PlayMsg::Failed(_)) => {
                    self.state = RunState::Idle;
                    self.play_clock = None;
                    self.play_loop = 0;
                    match terminal {
                        PlayMsg::Stopped => self.set_hint("Playback stopped"),
                        PlayMsg::Finished => self.set_hint("Playback finished"),
                        PlayMsg::Failed(error) => {
                            self.set_hint(&error);
                            dialogs::error(self.hwnd, &error, self.topmost());
                        }
                        _ => unreachable!(),
                    }
                    if self.embedded.is_some() {
                        // compiled-exe mode closes itself when done (parity)
                        unsafe {
                            PostMessageA(self.hwnd, WM_CLOSE, 0, 0);
                        }
                    }
                }
            }
            self.update_title();
        }
        self.update_title();
    }

    pub fn update_title(&mut self) {
        let text = match self.state {
            RunState::Idle => self
                .rec_file
                .as_ref()
                .map(|p| file_name(p))
                .unwrap_or_else(|| "Rusty Task".to_string()),
            RunState::Recording => format_clock(self.rec_clock.as_ref().map(|c| c.ms()).unwrap_or(0)),
            RunState::Playing => {
                let t = self.play_clock.as_ref().map(|c| c.ms()).unwrap_or(0);
                let total = self.settings.loops_display().max(1);
                let suffix = if self.settings.continuous_playback { "*" } else { "" };
                format!("{} ({}/{}{})", format_duration(t), self.play_loop + 1, total, suffix)
            }
        };
        let current = get_window_text(self.hwnd);
        if current != text {
            set_window_text(self.hwnd, &text);
        }
    }

    pub fn reload_toolbar(&mut self) {
        let img = if self.settings.toolbar_image.is_empty() {
            None
        } else {
            Some(PathBuf::from(&self.settings.toolbar_image))
        };
        self.toolbar = Toolbar::from_settings(img.as_deref(), self.settings.toolbar_padding);
        self.resize_to_toolbar();
    }

    pub fn resize_to_toolbar(&mut self) {
        let (cw, ch) = self.toolbar.window_size();
        let (style, ex_style) = unsafe {
            (
                GetWindowLongW(self.hwnd, GWL_STYLE) as DWORD,
                GetWindowLongW(self.hwnd, GWL_EXSTYLE) as DWORD,
            )
        };
        let mut want = RECT {
            left: 0,
            top: 0,
            right: cw,
            bottom: ch,
        };
        unsafe {
            AdjustWindowRectEx(&mut want, style, FALSE, ex_style);
            SetWindowPos(
                self.hwnd,
                std::ptr::null_mut(),
                0,
                0,
                want.right - want.left,
                want.bottom - want.top,
                SWP_NOMOVE | SWP_NOZORDER,
            );
        }
        self.invalidate();
    }

    pub fn show_menu(&mut self) {
        use crate::menu::build_context_menu;
        let mut pt = POINT { x: 0, y: 0 };
        get_cursor(&mut pt);
        let menu = build_context_menu(self);
        self.menu_open = true;
        self.pending_menu_cmd = None;
        unsafe {
            TrackPopupMenu(menu, TPM_LEFTALIGN, pt.x, pt.y, 0, self.hwnd, std::ptr::null());
            DestroyMenu(menu);
        }
        // TrackPopupMenu's modal loop is over: safe to run modal commands now
        self.menu_open = false;
        if let Some(id) = self.pending_menu_cmd.take() {
            crate::diag::log(&format!("menu: running deferred command {:#x}", id));
            self.on_command(id);
        }
        // the menu may leave the toolbar unpainted: force a repaint
        self.invalidate();
    }

    /// Route a command: while the context menu is tracking, remember it and run
    /// it after the menu closes (opening dialogs inside the menu's modal loop
    /// breaks the menu).
    pub fn dispatch_command(&mut self, id: usize) {
        if self.menu_open {
            self.pending_menu_cmd = Some(id);
            return;
        }
        self.on_command(id);
    }

    /// Force the toolbar visible again (hidden, minimized or buried).
    pub fn show_toolbar(&mut self) {
        self.user_minimized = false;
        unsafe {
            let iconic = IsIconic(self.hwnd) != 0;
            if iconic || unsafe { IsWindowVisible(self.hwnd) } == 0 {
                ShowWindow(self.hwnd, SW_RESTORE);
            }
            // re-assert topmost and keep it on the virtual screen
            let (cw, ch) = self.toolbar.window_size();
            let (style, ex_style) = (
                GetWindowLongW(self.hwnd, GWL_STYLE) as DWORD,
                GetWindowLongW(self.hwnd, GWL_EXSTYLE) as DWORD,
            );
            let mut want = RECT { left: 0, top: 0, right: cw, bottom: ch };
            AdjustWindowRectEx(&mut want, style, FALSE, ex_style);
            let w = want.right - want.left;
            let h = want.bottom - want.top;
            let mut wr = RECT::default();
            GetWindowRect(self.hwnd, &mut wr);
            let vx = GetSystemMetrics(SM_XVIRTUALSCREEN);
            let vy = GetSystemMetrics(SM_YVIRTUALSCREEN);
            let vw = GetSystemMetrics(SM_CXVIRTUALSCREEN);
            let vh = GetSystemMetrics(SM_CYVIRTUALSCREEN);
            let on_screen = wr.left >= vx + 8
                && wr.top >= vy + 8
                && wr.right <= vx + vw - 8
                && wr.bottom <= vy + vh - 8;
            if !on_screen {
                let sw = GetSystemMetrics(SM_CXSCREEN);
                let sh = GetSystemMetrics(SM_CYSCREEN);
                MoveWindow(self.hwnd, sw / 2 - w / 2, sh / 2 - h / 2, w, h, TRUE);
            }
            apply_topmost(self.hwnd, true);
            ShowWindow(self.hwnd, SW_SHOWNA);
        }
        self.settings.topmost = true;
        self.invalidate();
        self.set_hint("Toolbar restored");
    }

    /// Keep the toolbar alive through fullscreen apps and display switches:
    /// if the window was hidden or minimized by the system (not by the user),
    /// bring it back, and re-assert "always on top" so it can never end up
    /// buried under a maximized browser or game window. Runs on the 50 ms
    /// UI timer (rate-limited to 5 Hz).
    pub fn watchdog(&mut self) {
        // compiled-exe mode runs deliberately hidden; never fight that
        if self.embedded.is_some() {
            return;
        }
        let now = Instant::now();
        if now.duration_since(self.last_watchdog_at) < Duration::from_millis(200) {
            return;
        }
        self.last_watchdog_at = now;

        let visible = unsafe { IsWindowVisible(self.hwnd) } != 0;
        let iconic = unsafe { IsIconic(self.hwnd) } != 0;
        if !visible {
            // hidden (fullscreen app, display switch): show again
            crate::diag::log("watchdog: window hidden -> restoring");
            unsafe {
                ShowWindow(self.hwnd, SW_SHOWNA);
            }
        } else if iconic && !self.user_minimized {
            // minimized by the system (fullscreen app): restore
            crate::diag::log("watchdog: window minimized by system -> restoring");
            unsafe {
                ShowWindow(self.hwnd, SW_RESTORE);
            }
        }

        // Re-assert topmost: a tool window can lose its z-order position
        // whenever another window is activated/minimized.
        if self.settings.topmost && self.settings.keep_visible && !iconic {
            if now.duration_since(self.last_topmost_at) >= Duration::from_secs(2) {
                self.last_topmost_at = now;
                unsafe {
                    let ex = GetWindowLongW(self.hwnd, GWL_EXSTYLE) as u32;
                    if ex & WS_EX_TOPMOST == 0 {
                        crate::diag::log("watchdog: re-asserting topmost");
                        apply_topmost(self.hwnd, true);
                    }
                }
            }
        }

        // Off-screen after a resolution change (a game switching modes):
        // bring the toolbar back to the primary screen.
        if iconic || !visible {
            return;
        }
        // Safety net: repaint on every tick while idle. If the UI thread was
        // ever stuck inside a modal dialog, the toolbar comes back the moment
        // the thread is free again instead of staying blank.
        if self.state == RunState::Idle {
            self.invalidate();
        }
        let mut wr = RECT::default();
        unsafe {
            GetWindowRect(self.hwnd, &mut wr);
        }
        let vx = unsafe { GetSystemMetrics(SM_XVIRTUALSCREEN) };
        let vy = unsafe { GetSystemMetrics(SM_YVIRTUALSCREEN) };
        let vw = unsafe { GetSystemMetrics(SM_CXVIRTUALSCREEN) };
        let vh = unsafe { GetSystemMetrics(SM_CYVIRTUALSCREEN) };
        let on_screen = wr.left >= vx + 8
            && wr.top >= vy + 8
            && wr.right <= vx + vw - 8
            && wr.bottom <= vy + vh - 8;
        if !on_screen {
            crate::diag::log(&format!(
                "watchdog: window off-screen ({},{},{},{}) vs desktop ({},{},{},{}) -> recentering",
                wr.left, wr.top, wr.right, wr.bottom, vx, vy, vw, vh
            ));
            let (cw, ch) = self.toolbar.window_size();
            let (style, ex_style) = unsafe {
                (
                    GetWindowLongW(self.hwnd, GWL_STYLE) as DWORD,
                    GetWindowLongW(self.hwnd, GWL_EXSTYLE) as DWORD,
                )
            };
            let mut want = RECT { left: 0, top: 0, right: cw, bottom: ch };
            unsafe {
                AdjustWindowRectEx(&mut want, style, FALSE, ex_style);
                let w = want.right - want.left;
                let h = want.bottom - want.top;
                let screen_w = GetSystemMetrics(SM_CXSCREEN);
                let screen_h = GetSystemMetrics(SM_CYSCREEN);
                MoveWindow(self.hwnd, screen_w / 2 - w / 2, screen_h / 2 - h / 2, w, h, TRUE);
            }
        }
    }

    pub fn on_sys_command(&mut self, cmd: usize) {
        // the user minimizing via the title bar sets the flag: leave it minimized
        if cmd == 0xF020 {
            // SC_MINIMIZE
            self.user_minimized = true;
            crate::diag::log("user minimized the window");
        }
    }

    pub fn note_deactivated(&mut self) {
        self.deactivated_at = Some(Instant::now());
    }

    pub fn note_activated(&mut self) {
        // any focus back clears "the user minimized it a while ago"
        if let Some(t) = self.deactivated_at {
            if t.elapsed() > Duration::from_secs(3) {
                self.user_minimized = false;
            }
        }
        self.deactivated_at = None;
        // focus regained: if the toolbar ended up buried, re-assert topmost now
        if self.settings.topmost && self.settings.keep_visible {
            apply_topmost(self.hwnd, true);
        }
    }

    pub fn invalidate(&mut self) {
        unsafe {
            InvalidateRect(self.hwnd, std::ptr::null(), TRUE);
        }
    }

    pub fn set_hint(&mut self, text: &str) {
        self.hint = text.to_string();
        self.invalidate();
    }

    /// Which toolbar button the given client x hits (parity formula).
    pub fn button_at(&self, client_x: i32) -> usize {
        let pad = self.settings.toolbar_padding as i32;
        let bw = self.toolbar.btn_w as i32;
        let idx = (client_x - (pad >> 1)) / (pad + bw);
        idx.clamp(0, 5) as usize
    }

    pub fn recording_progress(&self) -> String {
        self.rec.summary()
    }
}

fn ensure_ext(path: PathBuf, ext: &str) -> PathBuf {
    let has = path
        .extension()
        .map(|e| e.eq_ignore_ascii_case(ext))
        .unwrap_or(false);
    if has {
        path
    } else {
        path.with_extension(ext)
    }
}

fn load_issue_warning(issue: LoadIssue) -> String {
    let mut why = Vec::new();
    if issue.size_is_small {
        why.push("too small");
    }
    if issue.first_byte_nonzero {
        why.push("unexpected header");
    }
    if issue.misaligned {
        why.push("size is not a multiple of 20 bytes");
    }
    format!(
        "This file does not appear to be a valid recording.\n\nReason: {}.\n\nTry to load it anyway?",
        why.join(", ")
    )
}

/// Best-effort parse when the user overrides the warning (parity: the original
/// reads whatever is there; trailing partial records are ignored).
fn pad_and_parse_permissive(bytes: &[u8]) -> Vec<rusty_core::event::Event> {
    let n = bytes.len() / EVENT_LEN_APP;
    (0..n)
        .map(|i| rusty_core::event::Event::from_bytes(&bytes[i * EVENT_LEN_APP..]))
        .collect()
}

const EVENT_LEN_APP: usize = 20;

pub fn hotkey_combo_down(choice: u32, for_play: bool) -> bool {
    // Physical (async) state, not the per-thread queue state: the original's
    // GetKeyState polling missed keys whenever its window was not foreground.
    let letter = if for_play { 0x50 } else { 0x52 };
    match choice {
        0 => async_key_down(0x11) && async_key_down(0x10) && async_key_down(0x12) && async_key_down(letter),
        1 => async_key_down(0x2C),
        8 => async_key_down(0x77),
        12 => async_key_down(0x7B),
        _ => false,
    }
}

pub fn about_text() -> String {
    "Rusty Task (Rust port)\n\nA TinyTask 1.77-compatible reimplementation: records keyboard and mouse\ninput and replays it with the original .rec format.\n\nOriginal: TinyTask 1.77 — Copyright © 2019, All Rights Reserved.\nThis port is an independent clean-room implementation based on\nbehavioral analysis of the shipped binary.\n\nStop a playback with PAUSE or ScrollLock.\nKeyboard shortcuts:\n  Ctrl+Shift+Alt+R — start/stop recording\n  Ctrl+Shift+Alt+P — start/stop playback\n\n(c) Rust port; license: user's choice (MIT suggested)".to_string()
}

// ------------------------------------------------------------- window helpers

pub fn apply_topmost(hwnd: HWND, topmost: bool) {
    let after = if topmost { HWND_TOPMOST } else { HWND_NOTOPMOST };
    // the original also flips the WS_EX_TOPMOST style bit, not just z-order
    let ex = unsafe { GetWindowLongW(hwnd, GWL_EXSTYLE) } as u32;
    let new_ex = if topmost { ex | WS_EX_TOPMOST } else { ex & !WS_EX_TOPMOST };
    unsafe {
        if new_ex != ex {
            SetWindowLongW(hwnd, GWL_EXSTYLE, new_ex as LONG);
        }
        SetWindowPos(hwnd, after, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW);
    }
}

fn atomic_write(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, bytes)?;
    match fs::rename(&tmp, path) {
        Ok(()) => Ok(()),
        Err(_) => fs::write(path, bytes),
    }
}

fn file_name(p: &Path) -> String {
    p.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_else(|| p.display().to_string())
}

pub fn get_window_text(hwnd: HWND) -> String {
    let mut buf = vec![0u16; 256];
    unsafe {
        GetWindowTextW(hwnd, buf.as_mut_ptr(), 256);
    }
    to_string(&buf)
}

pub fn set_window_text(hwnd: HWND, text: &str) {
    let w = wide(text);
    unsafe {
        SetWindowTextW(hwnd, w.as_ptr());
    }
}

pub fn get_cursor(pt: &mut POINT) {
    unsafe {
        GetCursorPos(pt);
    }
}

pub fn get_window_rect(hwnd: HWND, r: &mut RECT) {
    unsafe {
        GetWindowRect(hwnd, r);
    }
}
