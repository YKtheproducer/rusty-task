//! Recorder: global input polling with the original's 10 ms semantics,
//! plus a selectable higher-precision mode (PARITY.md Â§4, Â§11.5).
use std::ffi::c_int;

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread::{self, JoinHandle};

use rusty_core::event::{ty, Event, EventType, GROW_CHUNK, EVENT_LEN};
use rusty_core::recording::Recording;

use crate::ffi::*;
use crate::util::*;

/// Messages from the poll thread back to the UI thread.
pub enum RecMsg {
    Started,
    Stopped(Recording),
    Failed(String),
}

pub struct Recorder {
    pub running: Arc<AtomicBool>,
    pub sample_ms: Arc<AtomicU32>,
    stop: Arc<AtomicBool>,
    thread: Mutex<Option<JoinHandle<()>>>,
}

impl Recorder {
    pub fn new(sample_ms: u32) -> Self {
        Self {
            running: Arc::new(AtomicBool::new(false)),
            sample_ms: Arc::new(AtomicU32::new(sample_ms.max(1))),
            stop: Arc::new(AtomicBool::new(false)),
            thread: Mutex::new(None),
        }
    }

    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::SeqCst)
    }

    /// Snapshot the current input state exactly like the original's
    /// "start recording" prologue (PARITY.md Â§4.5).
    fn prepare_clean_state() {
        // release any held mouse button
        send_mouse_button(false, false);
        // physically release every key the OS thinks is down
        for vk in 0..0x100u32 {
            if vk == 0x14 || vk == 0x90 || vk == 0x91 {
                continue;
            }
            if async_key_down(vk) || static_key_down(vk) {
                let scan = unsafe { MapVirtualKeyW(vk, 0) };
                send_key(vk, scan, true);
            }
        }
        let zeros = [0u8; 256];
        unsafe {
            SetKeyboardState(zeros.as_ptr());
        }
        // clear the driver-side latched state
        for vk in 0..0xFFu32 {
            let _ = unsafe { GetAsyncKeyState(vk as c_int) };
        }
        // if ScrollLock is toggled on, tap it off (original behaviour)
        if unsafe { GetKeyState(VK_SCROLL) } & 0x0001 != 0 {
            let scan = unsafe { MapVirtualKeyW(VK_SCROLL as UINT, 0) };
            send_key(VK_SCROLL as u32, scan, false);
            send_key(VK_SCROLL as u32, scan, true);
        }
    }

    pub fn start(&self, tx: mpsc::Sender<RecMsg>) -> Result<(), String> {
        if self.is_running() {
            return Err("already recording".into());
        }
        self.stop.store(false, Ordering::SeqCst);
        let stop = self.stop.clone();
        let running = self.running.clone();
        let sample = self.sample_ms.clone();

        let handle = thread::spawn(move || {
            Self::prepare_clean_state();
            sleep_ms(1);

            let clock = Qpc::new();
            let own_hwnd = 0u32; // filled by the UI thread through the window handle
            let _ = own_hwnd;

            let mut rec = Recording::new();
            let mut capacity_events = GROW_CHUNK / EVENT_LEN;
            let mut key_state = [0u8; 256];
            let mut cursor = POINT { x: 0, y: 0 };
            unsafe {
                GetCursorPos(&mut cursor);
            }
            let mut move_sig: u8;
            // prime from the real state like the original does
            for vk in 1..0xFFusize {
                let down = async_key_down(vk as u32);
                key_state[vk] = down as u8;
            }
            move_sig = (cursor.y as u8).wrapping_add(cursor.x as u8);

            let start = clock.ms();
            running.store(true, Ordering::SeqCst);
            let _ = tx.send(RecMsg::Started);

            while !stop.load(Ordering::SeqCst) {
                let mut fired = false;
                let mut ty_new = 0u32;
                let mut d1 = 0u32;
                let mut d2 = 0u32;

                for vk in 1..=0xFFusize {
                    let down = unsafe { GetAsyncKeyState(vk as c_int) };
                    let bit = (down as i16 >> 15) as u8;
                    if key_state[vk] != bit {
                        key_state[vk] = bit;
                        // keep the left/right variants in sync so they do not
                        // fire a duplicate event on the next poll
                        for &sib in modifier_variants(vk as u32) {
                            let s = unsafe { GetAsyncKeyState(sib as c_int) };
                            key_state[sib as usize] = (s as i16 >> 15) as u8;
                        }
                        let now = clock.ms();
                        match vk {
                            1 => {
                                ty_new = if bit != 0 { ty::L_DOWN } else { ty::L_UP };
                                d1 = cursor.x as u32;
                                d2 = cursor.y as u32;
                            }
                            2 => {
                                ty_new = if bit != 0 { ty::R_DOWN } else { ty::R_UP };
                                d1 = cursor.x as u32;
                                d2 = cursor.y as u32;
                            }
                            _ => {
                                let scan = unsafe { MapVirtualKeyW(vk as UINT, 0) };
                                ty_new = if bit != 0 { ty::KEY_DOWN } else { ty::KEY_UP };
                                d1 = vk as u32 | (scan << 8);
                                d2 = scan;
                            }
                        }
                        let _ = now;
                        fired = true;
                        break;
                    }
                }

                let mut cur2 = POINT { x: 0, y: 0 };
                unsafe {
                    GetCursorPos(&mut cur2);
                }
                let sig = (cur2.y as u8).wrapping_add(cur2.x as u8);
                if !fired && sig != move_sig {
                    move_sig = sig;
                    ty_new = ty::MOUSE_MOVE;
                    d1 = cur2.x as u32;
                    d2 = cur2.y as u32;
                    fired = true;
                }

                if fired {
                    let now = clock.ms();
                    rec.events.push(Event::new(ty_new, d1, d2, now, foreground_hwnd_raw()));
                    if rec.events.len() >= capacity_events {
                        capacity_events += GROW_CHUNK / EVENT_LEN;
                        rec.ensure_capacity(capacity_events);
                    }
                }

                cursor = cur2;
                sleep_ms(sample.load(Ordering::SeqCst).max(1));
            }

            let end = clock.ms();
            rec.duration_ms = end.saturating_sub(start);
            running.store(false, Ordering::SeqCst);
            let _ = tx.send(RecMsg::Stopped(rec));
        });

        *self.thread.lock().unwrap() = Some(handle);
        Ok(())
    }

    pub fn stop(&self) {
        self.stop.store(true, Ordering::SeqCst);
    }
}

/// Which event kinds exist in a recording (used by diagnostics).
pub fn count_kinds(rec: &Recording) -> [usize; 7] {
    let mut counts = [0usize; 7];
    for e in &rec.events {
        let idx = match EventType::from_raw(e.ty) {
            Some(EventType::KeyDown) => 0,
            Some(EventType::KeyUp) => 1,
            Some(EventType::MouseMove) => 2,
            Some(EventType::LeftDown) => 3,
            Some(EventType::LeftUp) => 4,
            Some(EventType::RightDown) => 5,
            Some(EventType::RightUp) => 6,
            None => continue,
        };
        counts[idx] += 1;
    }
    counts
}

/// Generic VK and its left/right variants share async state.
pub fn modifier_variants(vk: u32) -> &'static [u32] {
    match vk {
        0x10 | 0xA0 | 0xA1 => &[0x10, 0xA0, 0xA1],
        0x11 | 0xA2 | 0xA3 => &[0x11, 0xA2, 0xA3],
        0x12 | 0xA4 | 0xA5 => &[0x12, 0xA4, 0xA5],
        _ => &[],
    }
}
