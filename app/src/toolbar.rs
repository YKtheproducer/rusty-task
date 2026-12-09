//! Toolbar model: built-in six-button strip or a custom bitmap (parity:
//! 7 cells â€” 6 buttons plus the recording-highlight frame).
use std::ffi::c_int;

use std::path::Path;

use crate::ffi::*;

pub const BUTTONS: [&str; 6] = ["Open", "Save", "Record", "Play", "Compile", "Menu"];
pub const BUTTON_IDS: [usize; 6] = [
    0x8000, 0x8001, 0x8002, 0x8003, 0x8004, 0x8005,
];

pub struct Toolbar {
    pub btn_w: i32,
    pub pad: u32,
    pub img_h: i32,
    pub captions: bool,
    pub custom: Option<HBITMAP>,
    pub custom_w: i32,
    pub custom_h: i32,
    pub valid: bool,
}

impl Toolbar {
    pub fn from_settings(image: Option<&Path>, pad: u32) -> Self {
        let mut t = Self {
            btn_w: 38,
            pad: pad.max(1).min(64),
            img_h: 44,
            captions: true,
            custom: None,
            custom_w: 0,
            custom_h: 0,
            valid: true,
        };
        if let Some(path) = image {
            t.load_custom(path);
        }
        t
    }

    fn load_custom(&mut self, path: &Path) {
        unsafe {
            let p = crate::util::wide(&path.display().to_string());
            let h = LoadImageW(
                std::ptr::null_mut(),
                p.as_ptr(),
                IMAGE_BITMAP,
                0,
                0,
                LR_LOADFROMFILE | LR_CREATEDIBSECTION,
            ) as HBITMAP;
            if h.is_null() {
                self.valid = false;
                return;
            }
            let mut bm = BITMAP::default();
            GetObjectW(h, std::mem::size_of::<BITMAP>() as c_int, &mut bm);
            let w = bm.bmWidth;
            let hgt = bm.bmHeight;
            // parity validation: w/7 >= 10, h >= 10, w <= screen width
            let screen = GetSystemMetrics(SM_CXSCREEN);
            if w / 7 < 10 || hgt < 10 || w > screen {
                self.valid = false;
                DeleteObject(h);
                return;
            }
            self.btn_w = w / 7;
            self.img_h = hgt;
            self.custom_w = w;
            self.custom_h = hgt;
            self.custom = Some(h);
        }
    }

    /// Client size of the toolbar strip (without the caption strip).
    pub fn strip_size(&self) -> (i32, i32) {
        let w = (self.pad as i32) * 7 + self.btn_w * 6;
        let h = self.img_h;
        (w, h)
    }

    /// Whole window client size including the hint strip (buttons, a 2px gap and
    /// a 14px hint bar).
    pub fn window_size(&self) -> (i32, i32) {
        let (w, h) = self.strip_size();
        let extra = if self.captions { 18 } else { 2 };
        (w, h + extra)
    }

    /// Button rectangle in client coordinates for index `i`.
    pub fn button_rect(&self, i: usize) -> RECT {
        let x = self.pad as i32 + (i as i32) * (self.btn_w + self.pad as i32);
        RECT {
            left: x,
            top: self.pad as i32,
            right: x + self.btn_w,
            bottom: self.pad as i32 + self.img_h,
        }
    }

    /// x of the source cell inside the bitmap (7th cell = record highlight).
    pub fn cell_x(&self, i: usize, recording: bool) -> i32 {
        if i == 2 && recording {
            6 * self.btn_w
        } else {
            i as i32 * self.btn_w
        }
    }
}

impl Drop for Toolbar {
    fn drop(&mut self) {
        if let Some(b) = self.custom {
            unsafe {
                DeleteObject(b);
            }
        }
    }
}
