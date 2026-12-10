//! Small Win32 helpers: wide strings, QPC clocks, key state polling.
use std::ffi::c_int;

use std::ffi::{OsString, OsStr};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::time::Duration;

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
}

/// A reusable high-resolution timer for the playback worker.
pub struct PlaybackTimer(HANDLE);

impl PlaybackTimer {
    pub fn new() -> Self {
        let handle = unsafe {
            CreateWaitableTimerExW(
                std::ptr::null(),
                std::ptr::null(),
                CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
                TIMER_MODIFY_STATE | SYNCHRONIZE,
            )
        };
        Self(handle)
    }

    pub fn wait(&self, duration: Duration) {
        if duration.is_zero() {
            return;
        }
        let due = -(duration.as_nanos().div_ceil(100).min(i64::MAX as u128) as i64);
        if !self.0.is_null() {
            let elapsed = unsafe {
                SetWaitableTimer(self.0, &due, 0, std::ptr::null(), std::ptr::null(), FALSE) != 0
                    && WaitForSingleObject(self.0, INFINITE) == WAIT_OBJECT_0
            };
            if elapsed {
                return;
            }
        }
        std::thread::sleep(duration);
    }
}

impl Drop for PlaybackTimer {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { CloseHandle(self.0) };
        }
    }
}

// ---------------------------------------------------------------- input helpers

/// Is a key currently down (high bit), as the original's poll loop reads it.
pub fn async_key_down(vk: u32) -> bool {
    (unsafe { GetAsyncKeyState(vk as c_int) } as i16 & 0x8000u16 as i16) != 0
}

pub fn static_key_down(vk: u32) -> bool {
    (unsafe { GetKeyState(vk as c_int) } as i16 & 0x8000u16 as i16) != 0
}

/// Inject a Win32 virtual key while preserving the recording's scan code.
pub fn send_key(vk: u32, scan: u32, up: bool) {
    let mut flags = 0u32;
    if up {
        flags |= KEYEVENTF_KEYUP;
    }
    let is_ext = (0x21..=0x2E).contains(&vk) || matches!(vk, 0x11 | 0x5B..=0x5D | 0xA3 | 0xA5);
    if is_ext {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    // keybd_event (not SendInput): preserves the injected VK exactly like the
    // original's playback, so a re-recorded replay matches byte for byte.
    unsafe {
        keybd_event(vk as BYTE, scan as BYTE, flags, 0);
    }
}

pub fn send_mouse_move(x: i32, y: i32) -> std::io::Result<()> {
    let (left, top, width, height) = unsafe {
        (
            GetSystemMetrics(SM_XVIRTUALSCREEN),
            GetSystemMetrics(SM_YVIRTUALSCREEN),
            GetSystemMetrics(SM_CXVIRTUALSCREEN),
            GetSystemMetrics(SM_CYVIRTUALSCREEN),
        )
    };
    let input = INPUT {
        kind: INPUT_MOUSE,
        data: InputData {
            mi: MOUSEINPUT {
                dx: absolute_position(x, left, width),
                dy: absolute_position(y, top, height),
                mouseData: 0,
                dwFlags: MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    if unsafe { SendInput(1, &input, std::mem::size_of::<INPUT>() as c_int) } == 1 {
        Ok(())
    } else {
        // SendInput can reject delivery without setting a meaningful last error.
        Err(std::io::Error::other("Windows rejected the injected input"))
    }
}

fn absolute_position(coordinate: i32, origin: i32, size: i32) -> i32 {
    let size = i64::from(size.max(1));
    let offset = (i64::from(coordinate) - i64::from(origin)).clamp(0, size - 1);
    // Round up to the first 16-bit value Win32 maps back to this pixel.
    ((offset * 65_536 + size - 1) / size).min(65_535) as i32
}

#[cfg(test)]
mod tests {
    use super::absolute_position;

    #[test]
    fn absolute_position_round_trips_pixels_across_a_negative_origin() {
        let origin = -1920;
        let size = 4480;
        for offset in 0..size {
            let normalized = absolute_position(origin + offset, origin, size);
            assert_eq!(normalized * size / 65_536, offset);
        }
        assert_eq!(absolute_position(i32::MIN, origin, size), 0);
        assert_eq!(
            absolute_position(i32::MAX, origin, size),
            absolute_position(origin + size - 1, origin, size)
        );
    }
}

pub fn send_mouse_button(down: bool, right: bool) {
    let flags = match (down, right) {
        (true, false) => MOUSEEVENTF_LEFTDOWN,
        (false, false) => MOUSEEVENTF_LEFTUP,
        (true, true) => MOUSEEVENTF_RIGHTDOWN,
        (false, true) => MOUSEEVENTF_RIGHTUP,
    };
    unsafe {
        mouse_event(flags, 0, 0, 0, 0);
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
