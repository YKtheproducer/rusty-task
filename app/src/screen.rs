//! Win32 screen capture feeding the vision engine.
//!
//! Grabs the virtual screen through GDI (BitBlt into a DIB section) and
//! converts it to the grayscale frame the matcher wants. No COM, no extra
//! crates.

use rusty_core::vision::GrayFrame;

use crate::ffi::*;

pub struct ScreenGrabber {
    width: i32,
    height: i32,
    origin_x: i32,
    origin_y: i32,
}

impl ScreenGrabber {
    pub fn new() -> Self {
        unsafe {
            let vx = GetSystemMetrics(SM_XVIRTUALSCREEN);
            let vy = GetSystemMetrics(SM_YVIRTUALSCREEN);
            Self {
                width: GetSystemMetrics(SM_CXVIRTUALSCREEN),
                height: GetSystemMetrics(SM_CYVIRTUALSCREEN),
                origin_x: vx,
                origin_y: vy,
            }
        }
    }

    /// Capture the whole virtual screen as a grayscale frame.
    pub fn grab(&self) -> Option<GrayFrame> {
        if self.width <= 0 || self.height <= 0 {
            return None;
        }
        unsafe {
            let screen_dc = GetDC(std::ptr::null_mut());
            if screen_dc.is_null() {
                return None;
            }
            let mem_dc = CreateCompatibleDC(screen_dc);
            if mem_dc.is_null() {
                ReleaseDC(std::ptr::null_mut(), screen_dc);
                return None;
            }
            let bmp = CreateCompatibleBitmap(screen_dc, self.width, self.height);
            if bmp.is_null() {
                DeleteDC(mem_dc);
                ReleaseDC(std::ptr::null_mut(), screen_dc);
                return None;
            }
            let old = SelectObject(mem_dc, bmp);
            let copied = BitBlt(
                mem_dc,
                0,
                0,
                self.width,
                self.height,
                screen_dc,
                self.origin_x,
                self.origin_y,
                0x00CC0020, // SRCCOPY
            );
            // GetDIBits requires the bitmap to be deselected from the DC.
            SelectObject(mem_dc, old);
            if copied == FALSE {
                DeleteObject(bmp);
                DeleteDC(mem_dc);
                ReleaseDC(std::ptr::null_mut(), screen_dc);
                return None;
            }

            let mut info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER_FFI {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER_FFI>() as DWORD,
                    biWidth: self.width,
                    biHeight: -self.height, // top-down
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: 0,
                    biSizeImage: 0,
                    biXPelsPerMeter: 0,
                    biYPelsPerMeter: 0,
                    biClrUsed: 0,
                    biClrImportant: 0,
                },
                bmiColors: [RGBQUAD { rgbBlue: 0, rgbGreen: 0, rgbRed: 0, rgbReserved: 0 }],
            };
            let stride = (self.width * 4) as usize;
            let mut buf = vec![0u8; stride * self.height as usize];
            let lines = GetDIBits(
                mem_dc,
                bmp,
                0,
                self.height as UINT,
                buf.as_mut_ptr() as *mut std::os::raw::c_void,
                &mut info.bmiHeader,
                0,
            );
            DeleteObject(bmp);
            DeleteDC(mem_dc);
            ReleaseDC(std::ptr::null_mut(), screen_dc);
            if lines != self.height {
                return None;
            }
            Some(GrayFrame::from_bgra(&buf, self.width as u32, self.height as u32))
        }
    }

    /// Capture a region around a screen point (used to make wait templates).
    pub fn grab_around(&self, cx: i32, cy: i32, w: i32, h: i32) -> Option<GrayFrame> {
        let full = self.grab()?;
        let fx = cx - self.origin_x;
        let fy = cy - self.origin_y;
        let x = (fx - w / 2).max(0).min(full.width as i32 - w);
        let y = (fy - h / 2).max(0).min(full.height as i32 - h);
        Some(full.crop(x as u32, y as u32, w as u32, h as u32))
    }

    pub fn size(&self) -> (i32, i32) {
        (self.width, self.height)
    }
}

/// [`ScreenSource`] implementation for the real desktop.
pub struct DesktopSource {
    grabber: ScreenGrabber,
}

impl DesktopSource {
    pub fn new() -> Self {
        Self { grabber: ScreenGrabber::new() }
    }
}

impl rusty_core::vision::ScreenSource for DesktopSource {
    fn grab(&mut self) -> GrayFrame {
        self.grabber
            .grab()
            .unwrap_or_else(|| GrayFrame::new(0, 0, Vec::new()))
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
struct RGBQUAD {
    rgbBlue: u8,
    rgbGreen: u8,
    rgbRed: u8,
    rgbReserved: u8,
}

#[repr(C)]
struct BITMAPINFO {
    bmiHeader: BITMAPINFOHEADER_FFI,
    bmiColors: [RGBQUAD; 1],
}
