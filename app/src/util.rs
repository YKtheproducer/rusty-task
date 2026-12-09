//! Small Win32 helpers: wide strings, QPC clocks, key state polling.
use std::ffi::c_int;

use std::ffi::{OsString, OsStr};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};

use crate::ffi::*;

pub fn wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
}

pub fn to_string(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    OsString::from_wide(&buf[..end]).to_string_lossy().into_owned()
}

pub fn exe_path() -> PathBuf {
    let mut buf = vec![0u16; 1024];
    let len = unsafe { GetModuleFileNameW(std::ptr::null_mut(), buf.as_mut_ptr(), buf.len() as DWORD) };
    let path = to_string(&buf[..len as usize]);
    PathBuf::from(path)
}

pub fn ini_path_for(exe: &Path) -> PathBuf {
    // parity: "<exe-without-extension>.ini" next to the executable
    exe.with_extension("ini")
}

// ---------------------------------------------------------------- high-res clocks

pub struct Qpc {
    freq: i64,
    start: i64,
}

impl Qpc {
    pub fn new() -> Self {
        let mut f = 0i64;
        unsafe {
            QueryPerformanceFrequency(&mut f);
        }
        let mut s = 0i64;
        unsafe {
            QueryPerformanceCounter(&mut s);
        }
        Self { freq: f, start: s }
    }

    /// Milliseconds since this Qpc was created (wraps only after ~49 days).
    pub fn ms(&self) -> u32 {
        let mut now = 0i64;
        unsafe {
            QueryPerformanceCounter(&mut now);
        }
        let delta_ms = (now - self.start).saturating_mul(1000) / self.freq.max(1);
        (delta_ms & 0xFFFF_FFFF) as u32
    }

    /// Wait at least `ms` milliseconds.
    ///
    /// Long waits use a kernel waitable timer (precise, zero CPU burn);
    /// short waits spin, which is cheaper than any kernel transition.
    pub fn wait_ms(&self, ms: u32) {
        if ms == 0 {
            return;
        }
        if ms >= 8 {
            unsafe {
                let h = CreateWaitableTimerW(std::ptr::null(), FALSE, std::ptr::null());
                if !h.is_null() {
                    let due = -((ms as i64) * 10_000); // 100ns units, relative
                    if SetWaitableTimer(h, &due, 0, std::ptr::null(), std::ptr::null(), FALSE) != 0 {
                        WaitForSingleObject(h, 0xFFFF_FFFF);
                    }
                    CancelWaitableTimer(h);
                    CloseHandle(h);
                    return;
                }
            }
        }
        let start = self.now_raw();
        let target = start + (ms as i64) * self.freq.max(1) / 1000;
        if ms >= 4 {
            unsafe { Sleep(ms.saturating_sub(2)) };
        }
        while self.now_raw() < target {
            std::hint::spin_loop();
        }
    }

    fn now_raw(&self) -> i64 {
        let mut now = 0i64;
        unsafe {
            QueryPerformanceCounter(&mut now);
        }
        now
    }
}

pub fn sleep_ms(ms: u32) {
    unsafe { Sleep(ms) };
}

// ---------------------------------------------------------------- input helpers

/// Is a key currently down (high bit), as the original's poll loop reads it.
pub fn async_key_down(vk: u32) -> bool {
    (unsafe { GetAsyncKeyState(vk as c_int) } as i16 & 0x8000u16 as i16) != 0
}

pub fn static_key_down(vk: u32) -> bool {
    (unsafe { GetKeyState(vk as c_int) } as i16 & 0x8000u16 as i16) != 0
}

pub fn virtual_key_name(vk: u32) -> String {
    match vk {
        0x41..=0x5A => ((vk as u8) as char).to_string(),
        0x30..=0x39 => format!("{}", vk - 0x30),
        0x70..=0x7B => format!("F{}", vk - 0x6F),
        0x10 => "Shift".into(),
        0x11 => "Ctrl".into(),
        0x12 => "Alt".into(),
        0x13 => "Pause".into(),
        0x2C => "PrtSc".into(),
        0x91 => "ScrLk".into(),
        _ => format!("0x{:02X}", vk),
    }
}

/// SendInput-based key event (same flags as the original keybd_event, but
/// without the legacy API's quirks).
pub fn send_key(vk: u32, scan: u32, up: bool) {
    let mut flags = 0u32;
    if up {
        flags |= KEYEVENTF_KEYUP;
    }
    let is_ext = (0x21..=0x2E).contains(&vk) || matches!(vk, 0x11 | 0x5B | 0x5C | 0x5D);
    if is_ext {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    let input = INPUT {
        kind: INPUT_KEYBOARD,
        data: InputData {
            ki: KEYBDINPUT {
                wVk: vk as WORD,
                wScan: scan as WORD,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    unsafe {
        SendInput(1, &input, std::mem::size_of::<INPUT>() as c_int);
    }
}

pub fn send_mouse_move(x: i32, y: i32) {
    let cx = unsafe { GetSystemMetrics(SM_CXSCREEN) }.max(1) as i64;
    let cy = unsafe { GetSystemMetrics(SM_CYSCREEN) }.max(1) as i64;
    let input = INPUT {
        kind: INPUT_MOUSE,
        data: InputData {
            mi: MOUSEINPUT {
                dx: ((x as i64 * 0xFFFF) / cx) as LONG,
                dy: ((y as i64 * 0xFFFF) / cy) as LONG,
                mouseData: 0,
                dwFlags: MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    unsafe {
        SendInput(1, &input, std::mem::size_of::<INPUT>() as c_int);
    }
    unsafe {
        SetCursorPos(x, y);
    }
}

pub fn send_mouse_button(down: bool, right: bool) {
    let flags = match (down, right) {
        (true, false) => MOUSEEVENTF_LEFTDOWN,
        (false, false) => MOUSEEVENTF_LEFTUP,
        (true, true) => MOUSEEVENTF_RIGHTDOWN,
        (false, true) => MOUSEEVENTF_RIGHTUP,
    };
    let input = INPUT {
        kind: INPUT_MOUSE,
        data: InputData {
            mi: MOUSEINPUT {
                dx: 0,
                dy: 0,
                mouseData: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    unsafe {
        SendInput(1, &input, std::mem::size_of::<INPUT>() as c_int);
    }
}

pub fn format_duration(ms: u32) -> String {
    let total = ms / 1000;
    format!("{:02}:{:02}", total / 60, total % 60)
}

pub fn double_click_time() -> u32 {
    unsafe { GetDoubleClickTime() }
}

pub fn foreground_hwnd_raw() -> u32 {
    unsafe { GetForegroundWindow() as usize as u32 }
}
