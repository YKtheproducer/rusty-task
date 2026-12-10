//! Global input capture in TinyTask's 20-byte event format.
use std::cell::RefCell;
use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use rusty_core::event::{ty, Event};
use rusty_core::recording::Recording;

use crate::ffi::{
    GetCursorPos, GetMessageW, GetModuleHandleW, MapVirtualKeyW, BOOL, DWORD, HINSTANCE, HWND,
    LPARAM, LRESULT, MSG, POINT, UINT, WPARAM,
};
use crate::util::{async_key_down, foreground_hwnd_raw, Qpc};

const WH_KEYBOARD_LL: i32 = 13;
const WH_MOUSE_LL: i32 = 14;
const HC_ACTION: i32 = 0;
const STOP_MESSAGE: UINT = 0x8000;
const LLKHF_UP: DWORD = 0x80;

type HookHandle = *mut c_void;
type HookProc = unsafe extern "system" fn(i32, WPARAM, LPARAM) -> LRESULT;

#[repr(C)]
struct KeyboardInput {
    vk_code: DWORD,
    scan_code: DWORD,
    flags: DWORD,
    time: DWORD,
    extra_info: usize,
}

#[repr(C)]
struct MouseInput {
    point: POINT,
    mouse_data: DWORD,
    flags: DWORD,
    time: DWORD,
    extra_info: usize,
}

#[link(name = "user32")]
extern "system" {
    fn SetWindowsHookExW(id: i32, callback: HookProc, module: HINSTANCE, thread: DWORD) -> HookHandle;
    fn CallNextHookEx(hook: HookHandle, code: i32, message: WPARAM, data: LPARAM) -> LRESULT;
    fn UnhookWindowsHookEx(hook: HookHandle) -> BOOL;
    fn PeekMessageW(message: *mut MSG, window: HWND, min: UINT, max: UINT, remove: UINT) -> BOOL;
    fn WindowFromPoint(point: POINT) -> HWND;
    fn GetAncestor(window: HWND, flags: UINT) -> HWND;
    fn PostThreadMessageW(thread: DWORD, message: UINT, wparam: WPARAM, lparam: LPARAM) -> BOOL;
}

#[link(name = "kernel32")]
extern "system" {
    fn GetCurrentThreadId() -> DWORD;
}

struct Hook(HookHandle);

impl Hook {
    fn install(id: i32, callback: HookProc) -> Result<Self, std::io::Error> {
        let handle = unsafe { SetWindowsHookExW(id, callback, GetModuleHandleW(null()), 0) };
        if handle.is_null() {
            Err(std::io::Error::last_os_error())
        } else {
            Ok(Self(handle))
        }
    }
}

impl Drop for Hook {
    fn drop(&mut self) {
        unsafe { UnhookWindowsHookEx(self.0) };
    }
}

pub enum RecMsg {
    Started,
    Stopped(Recording),
    Failed(String),
}

pub struct Recorder {
    running: Arc<AtomicBool>,
    sample_interval: Option<Duration>,
    hook_thread: Arc<AtomicU32>,
    stop: Arc<AtomicBool>,
    thread: Mutex<Option<JoinHandle<()>>>,
}

impl Recorder {
    pub fn new(sample_ms: Option<u32>) -> Self {
        Self {
            running: Arc::new(AtomicBool::new(false)),
            sample_interval: sample_ms.map(|ms| Duration::from_millis(u64::from(ms.max(1)))),
            hook_thread: Arc::new(AtomicU32::new(0)),
            stop: Arc::new(AtomicBool::new(false)),
            thread: Mutex::new(None),
        }
    }

    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::Acquire)
    }

    pub fn start(&self, tx: mpsc::Sender<RecMsg>) -> Result<(), String> {
        let mut worker = self.thread.lock().unwrap();
        if self.is_running() {
            return Err("already recording".into());
        }
        if let Some(previous) = worker.take() {
            let _ = previous.join();
        }
        self.stop.store(false, Ordering::Release);
        self.running.store(true, Ordering::Release);
        let stop = self.stop.clone();
        let running = self.running.clone();
        let interval = self.sample_interval;
        let hook_thread = self.hook_thread.clone();
        let handle = thread::Builder::new().name("recorder".into()).spawn(move || {
            let result = match interval {
                Some(interval) => capture_polled(&stop, interval, &tx),
                None => capture_hooked(&stop, &hook_thread, &tx),
            };
            running.store(false, Ordering::Release);
            let _ = tx.send(result);
        });
        match handle {
            Ok(handle) => *worker = Some(handle),
            Err(error) => {
                self.running.store(false, Ordering::Release);
                return Err(format!("cannot start recorder: {error}"));
            }
        }
        Ok(())
    }

    pub fn stop(&self) {
        let worker = self.thread.lock().unwrap();
        self.stop.store(true, Ordering::Release);
        if let Some(worker) = worker.as_ref() {
            worker.thread().unpark();
            let id = self.hook_thread.load(Ordering::Acquire);
            if id != 0 {
                unsafe { PostThreadMessageW(id, STOP_MESSAGE, 0, 0) };
            }
        }
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        self.stop();
        if let Some(worker) = self.thread.get_mut().unwrap().take() {
            let _ = worker.join();
        }
    }
}

fn cursor_position() -> Option<(i32, i32)> {
    let mut point = POINT { x: 0, y: 0 };
    (unsafe { GetCursorPos(&mut point) } != 0).then_some((point.x, point.y))
}

fn mouse_target((x, y): (i32, i32)) -> u32 {
    let target = unsafe { WindowFromPoint(POINT { x, y }) };
    if target.is_null() {
        foreground_hwnd_raw()
    } else {
        (unsafe { GetAncestor(target, 2) }) as usize as u32 // GA_ROOT
    }
}

fn sampled_keys() -> [bool; 256] {
    let mut down = [false; 256];
    for (vk, state) in down.iter_mut().enumerate().skip(1) {
        // Poll modifier sides individually. The generic VKs would duplicate them.
        // Legacy recordings represent left/right clicks only.
        if !matches!(vk, 0x03..=0x06 | 0x10..=0x12) {
            *state = async_key_down(vk as u32);
        }
    }
    down
}

struct InputState {
    down: [bool; 256],
    initially_held: [bool; 256],
    cursor: (i32, i32),
    positioned: bool,
}

impl InputState {
    fn new(down: [bool; 256], cursor: (i32, i32)) -> Self {
        Self { down, initially_held: down, cursor, positioned: false }
    }

    fn record_changes(
        &mut self,
        down: [bool; 256],
        cursor: (i32, i32),
        tick: u32,
        hwnd: u32,
        button_target: impl FnOnce() -> u32,
        scan_for: impl Fn(u32) -> u32,
        events: &mut Vec<Event>,
    ) {
        let (x, y) = (cursor.0 as u32, cursor.1 as u32);
        // The .rec player clicks at the current pointer, so store a move before
        // a click whenever the pointer changed in the same poll.
        let new_click = (1..=2).any(|vk| down[vk] && !self.down[vk]);
        if cursor != self.cursor || (!self.positioned && new_click) {
            events.push(Event::new(ty::MOUSE_MOVE, x, y, tick, hwnd));
            self.cursor = cursor;
            self.positioned = true;
        }
        let mut button_target = Some(button_target);
        let mut clicked_hwnd = hwnd;
        for (vk, &pressed) in down.iter().enumerate().skip(1) {
            if self.down[vk] == pressed {
                continue;
            }
            if self.initially_held[vk] {
                // The capture did not see this key go down. Ignore its first release.
                self.initially_held[vk] = false;
                continue;
            }
            let (kind, data1, data2) = match (vk, pressed) {
                (1, true) => (ty::L_DOWN, x, y),
                (1, false) => (ty::L_UP, x, y),
                (2, true) => (ty::R_DOWN, x, y),
                (2, false) => (ty::R_UP, x, y),
                _ => {
                    let vk = vk as u32;
                    let scan = scan_for(vk);
                    let kind = if pressed { ty::KEY_DOWN } else { ty::KEY_UP };
                    (kind, vk | (scan << 8), scan)
                }
            };
            let event_hwnd = if vk <= 2 {
                if let Some(target) = button_target.take() {
                    clicked_hwnd = target();
                }
                clicked_hwnd
            } else {
                hwnd
            };
            events.push(Event::new(kind, data1, data2, tick, event_hwnd));
        }
        self.down = down;
    }
}

fn capture_polled(stop: &AtomicBool, interval: Duration, tx: &mpsc::Sender<RecMsg>) -> RecMsg {
    let Some(cursor) = cursor_position() else {
        return RecMsg::Failed("cannot read the cursor position on the input desktop".into());
    };
    let mut state = InputState::new(sampled_keys(), cursor);
    let clock = Qpc::new();
    let mut recording = Recording::new();
    if tx.send(RecMsg::Started).is_err() {
        return RecMsg::Stopped(recording);
    }

    let mut next_poll = Instant::now();
    while !stop.load(Ordering::Acquire) {
        if let Some(remaining) = next_poll.checked_duration_since(Instant::now()) {
            thread::park_timeout(remaining);
            continue;
        }
        let down = sampled_keys();
        if let Some(cursor) = cursor_position() {
            state.record_changes(
                down,
                cursor,
                clock.ms(),
                foreground_hwnd_raw(),
                || mouse_target(cursor),
                |vk| unsafe { MapVirtualKeyW(vk, 0) },
                &mut recording.events,
            );
        }
        next_poll += interval;
        if next_poll <= Instant::now() {
            next_poll = Instant::now() + interval;
        }
    }
    recording.duration_ms = clock.ms();
    RecMsg::Stopped(recording)
}

struct HookCapture {
    recording: Recording,
    clock: Qpc,
    down: [bool; 256],
    initially_held: [bool; 256],
    cursor: (i32, i32),
    positioned: bool,
}

impl HookCapture {
    fn new(cursor: (i32, i32), held: [bool; 256]) -> Self {
        Self {
            recording: Recording::new(),
            clock: Qpc::new(),
            down: held,
            initially_held: held,
            cursor,
            positioned: false,
        }
    }

    fn emit(&mut self, kind: u32, data1: u32, data2: u32, tick: u32, hwnd: u32) {
        self.recording.events.push(Event::new(kind, data1, data2, tick, hwnd));
    }

    fn keyboard(&mut self, vk: u32, scan: u32, up: bool, tick: u32, hwnd: u32) {
        let Some(down) = self.down.get_mut(vk as usize) else { return };
        if self.initially_held[vk as usize] {
            if up {
                self.initially_held[vk as usize] = false;
                *down = false;
            }
            return;
        }
        if up && !*down {
            return;
        }
        *down = !up;
        let kind = if up { ty::KEY_UP } else { ty::KEY_DOWN };
        self.emit(kind, vk | (scan << 8), scan, tick, hwnd);
    }

    fn mouse(&mut self, kind: u32, cursor: (i32, i32), tick: u32, hwnd: u32) {
        let button = match kind {
            ty::MOUSE_MOVE => None,
            ty::L_DOWN => Some((1, false)),
            ty::L_UP => Some((1, true)),
            ty::R_DOWN => Some((2, false)),
            ty::R_UP => Some((2, true)),
            _ => return,
        };
        if let Some((index, up)) = button {
            if self.down[index] == !up {
                return;
            }
            self.down[index] = !up;
            if std::mem::take(&mut self.initially_held[index]) {
                return;
            }
        }
        let (x, y) = (cursor.0 as u32, cursor.1 as u32);
        if cursor != self.cursor || (!self.positioned && button.is_some()) {
            self.emit(ty::MOUSE_MOVE, x, y, tick, hwnd);
            self.cursor = cursor;
            self.positioned = true;
        }
        if button.is_some() {
            self.emit(kind, x, y, tick, hwnd);
        }
    }
}

thread_local! {
    static HOOK_CAPTURE: RefCell<Option<HookCapture>> = const { RefCell::new(None) };
}

unsafe extern "system" fn keyboard_hook(code: i32, message: WPARAM, data: LPARAM) -> LRESULT {
    if code == HC_ACTION {
        let input = unsafe { &*(data as *const KeyboardInput) };
        HOOK_CAPTURE.with(|slot| {
            if let Ok(mut capture) = slot.try_borrow_mut() {
                let Some(state) = capture.as_mut() else { return };
                let tick = state.clock.ms();
                let hwnd = foreground_hwnd_raw();
                state.keyboard(input.vk_code, input.scan_code & 0xff, input.flags & LLKHF_UP != 0, tick, hwnd);
            }
        });
    }
    unsafe { CallNextHookEx(null_mut(), code, message, data) }
}

unsafe extern "system" fn mouse_hook(code: i32, message: WPARAM, data: LPARAM) -> LRESULT {
    let kind = message as u32;
    if code == HC_ACTION && matches!(kind, ty::MOUSE_MOVE | ty::L_DOWN | ty::L_UP | ty::R_DOWN | ty::R_UP) {
        let input = unsafe { &*(data as *const MouseInput) };
        HOOK_CAPTURE.with(|slot| {
            if let Ok(mut capture) = slot.try_borrow_mut() {
                let Some(state) = capture.as_mut() else { return };
                let tick = state.clock.ms();
                let point = (input.point.x, input.point.y);
                let hwnd = if kind == ty::MOUSE_MOVE {
                    foreground_hwnd_raw()
                } else {
                    mouse_target(point)
                };
                state.mouse(kind, point, tick, hwnd);
            }
        });
    }
    unsafe { CallNextHookEx(null_mut(), code, message, data) }
}

fn capture_hooked(stop: &AtomicBool, thread_id: &AtomicU32, tx: &mpsc::Sender<RecMsg>) -> RecMsg {
    let Some(cursor) = cursor_position() else {
        return RecMsg::Failed("cannot read the cursor position on the input desktop".into());
    };
    let keyboard = match Hook::install(WH_KEYBOARD_LL, keyboard_hook) {
        Ok(hook) => hook,
        Err(error) => return RecMsg::Failed(format!("cannot install keyboard hook: {error}")),
    };
    let mouse = match Hook::install(WH_MOUSE_LL, mouse_hook) {
        Ok(hook) => hook,
        Err(error) => return RecMsg::Failed(format!("cannot install mouse hook: {error}")),
    };
    let mut message: MSG = unsafe { std::mem::zeroed() };
    // Create the native queue before exposing its ID to stop().
    unsafe { PeekMessageW(&mut message, null_mut(), 0, 0, 0) };
    thread_id.store(unsafe { GetCurrentThreadId() }, Ordering::Release);
    HOOK_CAPTURE.with(|slot| *slot.borrow_mut() = Some(HookCapture::new(cursor, sampled_keys())));
    let mut error = None;
    if tx.send(RecMsg::Started).is_ok() {
        while !stop.load(Ordering::Acquire) {
            match unsafe { GetMessageW(&mut message, null_mut(), 0, 0) } {
                -1 => {
                    error = Some(std::io::Error::last_os_error());
                    break;
                }
                0 => break,
                _ => {}
            }
        }
    }
    thread_id.store(0, Ordering::Release);
    drop(mouse);
    drop(keyboard);
    let mut state = HOOK_CAPTURE.with(|slot| slot.borrow_mut().take().unwrap());
    state.recording.duration_ms = state.clock.ms();
    match error {
        Some(error) => RecMsg::Failed(format!("recorder message loop failed: {error}")),
        None => RecMsg::Stopped(state.recording),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hook_keeps_short_taps_and_interleaved_input_in_callback_order() {
        let mut state = HookCapture::new((40, 60), [false; 256]);
        state.keyboard(0x41, 0x1e, false, 10, 7);
        state.mouse(ty::L_DOWN, (40, 60), 10, 7);
        state.keyboard(0x41, 0x1e, false, 10, 7); // OS key repeat
        state.keyboard(0x41, 0x1e, true, 10, 7);
        state.mouse(ty::L_UP, (40, 60), 10, 7);
        assert_eq!(state.recording.events, [
            Event::new(ty::KEY_DOWN, 0x1e41, 0x1e, 10, 7),
            Event::new(ty::MOUSE_MOVE, 40, 60, 10, 7),
            Event::new(ty::L_DOWN, 40, 60, 10, 7),
            Event::new(ty::KEY_DOWN, 0x1e41, 0x1e, 10, 7),
            Event::new(ty::KEY_UP, 0x1e41, 0x1e, 10, 7),
            Event::new(ty::L_UP, 40, 60, 10, 7),
        ]);
    }

    #[test]
    fn records_coordinate_changes_and_all_transitions_in_one_sample() {
        let mut state = InputState::new([false; 256], (1, 2));
        let mut down = [false; 256];
        down[1] = true;
        down[0x41] = true;
        down[0x42] = true;
        let mut events = Vec::new();
        state.record_changes(down, (2, 1), 10, 7, || 8, |_| 0x12, &mut events);
        assert_eq!(events, [
            Event::new(ty::MOUSE_MOVE, 2, 1, 10, 7),
            Event::new(ty::L_DOWN, 2, 1, 10, 8),
            Event::new(ty::KEY_DOWN, 0x1241, 0x12, 10, 7),
            Event::new(ty::KEY_DOWN, 0x1242, 0x12, 10, 7),
        ]);
        state.record_changes(down, (258, 1), 20, 7, || 7, |_| 0, &mut events);
        assert_eq!(events[4], Event::new(ty::MOUSE_MOVE, 258, 1, 20, 7));
    }

    #[test]
    fn ignores_initially_held_keys_until_they_are_pressed_again() {
        let mut down = [false; 256];
        down[0xa2] = true;
        let mut state = InputState::new(down, (0, 0));
        let mut events = Vec::new();
        state.record_changes(down, (0, 0), 10, 0, || 0, |_| 0x1d, &mut events);
        down[0xa2] = false;
        state.record_changes(down, (0, 0), 20, 0, || 0, |_| 0x1d, &mut events);
        assert!(events.is_empty());
        down[0xa2] = true;
        state.record_changes(down, (0, 0), 30, 0, || 0, |_| 0x1d, &mut events);
        assert_eq!(events, [Event::new(ty::KEY_DOWN, 0x1da2, 0x1d, 30, 0)]);
    }
}
