//! Layout and drawing for the six toolbar actions and optional status row.
use std::path::Path;
use std::ptr::{null, null_mut};

use crate::ffi::*;
use crate::util::wide;

const LABELS: [&str; 6] = ["Aç", "Kaydet", "Kayıt", "Oynat", "Exe", "Menü"];
pub const BUTTON_IDS: [usize; 6] = [0x8000, 0x8001, 0x8002, 0x8003, 0x8004, 0x8005];

pub struct Toolbar {
    btn_w: i32,
    pad: u32,
    img_h: i32,
    pub captions: bool,
    custom: Option<HBITMAP>,
}

impl Toolbar {
    pub fn from_settings(image: Option<&Path>, pad: u32) -> Self {
        let mut toolbar = Self {
            btn_w: 52,
            pad: pad.clamp(1, 64),
            img_h: 51,
            captions: true,
            custom: None,
        };
        if let Some(path) = image {
            toolbar.load_custom(path);
        }
        toolbar
    }

    fn load_custom(&mut self, path: &Path) {
        unsafe {
            let path = wide(&path.display().to_string());
            let bitmap = LoadImageW(
                null_mut(), path.as_ptr(), IMAGE_BITMAP, 0, 0,
                LR_LOADFROMFILE | LR_CREATEDIBSECTION,
            ) as HBITMAP;
            if bitmap.is_null() {
                return;
            }
            let mut bm = BITMAP::default();
            GetObjectW(bitmap, std::mem::size_of::<BITMAP>() as i32, &mut bm);
            let width = bm.bmWidth / 7;
            if width < 10 || bm.bmHeight < 10 || bm.bmWidth > GetSystemMetrics(SM_CXSCREEN) {
                DeleteObject(bitmap);
                return;
            }
            self.btn_w = width;
            self.img_h = bm.bmHeight;
            self.custom = Some(bitmap);
        }
    }

    /// Minimum client size in 96-DPI logical pixels.
    pub fn window_size(&self) -> (i32, i32) {
        let width = 24 + 6 * self.btn_w + 5 * self.pad as i32;
        let height = 20 + self.img_h + if self.captions { 29 } else { 0 };
        (width, height)
    }

    pub fn layout(&self, client: RECT, dpi: u32) -> Layout {
        let s = |pixels| scale(pixels, dpi);
        let left = s(12);
        let gap = s(self.pad as i32);
        let available = (client.right - 2 * left - 5 * gap).max(0);
        let buttons = std::array::from_fn(|i| {
            let i = i as i32;
            RECT {
                left: left + i * gap + i * available / 6,
                top: s(10),
                right: left + i * gap + (i + 1) * available / 6,
                bottom: s(10 + self.img_h),
            }
        });
        let status = self.captions.then(|| RECT {
            left,
            top: s(18 + self.img_h),
            right: client.right - left,
            bottom: s(40 + self.img_h),
        });
        Layout { buttons, status }
    }

    pub unsafe fn draw(
        &self, dc: HDC, client: RECT, dpi: u32, input: Interaction, active: Option<usize>, hint: &str,
    ) {
        let layout = self.layout(client, dpi);
        let s = |pixels| scale(pixels, dpi);
        let background = CreateSolidBrush(rgb(246, 248, 252));
        FillRect(dc, &client, background);
        DeleteObject(background);

        if let Some(gfx) = Graphics::new(dc) {
            for (index, &rect) in layout.buttons.iter().enumerate() {
                let is_active = active == Some(index);
                let outline = if input.focus == Some(index) {
                    0xFF6B819D
                } else if is_active && index == 2 {
                    0xFFF1C9CC
                } else if is_active && index == 3 {
                    0xFFBBE1D0
                } else {
                    0xFFE0E5ED
                };
                let fill = if input.pressed == Some(index) && input.hover == Some(index) {
                    0xFFE0E8F2
                } else if is_active && index == 2 {
                    0xFFFFEEEE
                } else if is_active && index == 3 {
                    0xFFEAF7F0
                } else if input.hover == Some(index) {
                    0xFFEDF2F8
                } else {
                    0xFFFFFFFF
                };
                gfx.round_rect(rect, s(8), outline);
                let inner = inset(rect, s(1));
                gfx.round_rect(inner, s(7), fill);
                if self.custom.is_none() {
                    let x = (rect.left + rect.right) / 2;
                    let y = rect.top + s(18);
                    gfx.icon(index, x, y, dpi, is_active);
                }
            }
            if let Some(rect) = layout.status {
                gfx.round_rect(rect, s(6), 0xFFEAF0F6);
                let dot = match active {
                    Some(2) => 0xFFC54452,
                    Some(3) => 0xFF268362,
                    _ => 0xFF778CA6,
                };
                gfx.ellipse(rect.left + s(9), rect.top + s(8), s(6), dot);
            }
        }

        if let Some(bitmap) = self.custom {
            let src = CreateCompatibleDC(dc);
            if !src.is_null() {
                let old = SelectObject(src, bitmap);
                for (index, rect) in layout.buttons.iter().enumerate() {
                    let cell = if index == 2 && active == Some(2) { 6 } else { index as i32 };
                    let w = s(self.btn_w).min(rect.right - rect.left).max(1);
                    let x = rect.left + (rect.right - rect.left - w) / 2;
                    StretchBlt(dc, x, rect.top, w, rect.bottom - rect.top,
                        src, cell * self.btn_w, 0, self.btn_w, self.img_h, 0x00CC0020);
                }
                SelectObject(src, old);
                DeleteDC(src);
            }
        }

        SetBkMode(dc, TRANSPARENT);
        let face = wide("Segoe UI");
        let font = CreateFontW(-s(12), 0, 0, 0, 500, 0, 0, 0, 1, 0, 0, 5, 0, face.as_ptr());
        let old_font = if font.is_null() { null_mut() } else { SelectObject(dc, font) };
        if self.custom.is_none() {
            SetTextColor(dc, rgb(43, 56, 75));
            for (index, mut rect) in layout.buttons.into_iter().enumerate() {
                rect.top += s(28);
                rect.bottom -= s(3);
                let label = if active == Some(index) { "Durdur" } else { LABELS[index] };
                draw_text(dc, rect, label, DT_CENTER);
            }
        }
        if let Some(mut rect) = layout.status {
            rect.left += s(22);
            rect.right -= s(8);
            SetTextColor(dc, rgb(66, 84, 108));
            draw_text(dc, rect, if hint.is_empty() { "Hazır" } else { hint }, 0);
        }
        if !old_font.is_null() {
            SelectObject(dc, old_font);
        }
        if !font.is_null() {
            DeleteObject(font);
        }
    }
}

impl Drop for Toolbar {
    fn drop(&mut self) {
        if let Some(bitmap) = self.custom {
            unsafe { DeleteObject(bitmap) };
        }
    }
}

pub fn scale(pixels: i32, dpi: u32) -> i32 {
    ((i64::from(pixels) * i64::from(dpi) + 48) / 96) as i32
}

pub struct Layout {
    pub buttons: [RECT; 6],
    status: Option<RECT>,
}

impl Layout {
    pub fn hit(&self, point: POINT) -> Option<usize> {
        self.buttons.iter().position(|rect| {
            point.x >= rect.left && point.x < rect.right
                && point.y >= rect.top && point.y < rect.bottom
        })
    }
}

#[derive(Clone, Copy, Default)]
pub struct Interaction {
    pub hover: Option<usize>,
    pub pressed: Option<usize>,
    pub focus: Option<usize>,
    pub tracking: bool,
}

unsafe fn draw_text(dc: HDC, mut rect: RECT, label: &str, flags: UINT) {
    let label = wide(label);
    DrawTextW(dc, label.as_ptr(), -1, &mut rect,
        flags | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX);
}

fn inset(rect: RECT, amount: i32) -> RECT {
    RECT {
        left: rect.left + amount,
        top: rect.top + amount,
        right: rect.right - amount,
        bottom: rect.bottom - amount,
    }
}

struct GraphicsLibrary(usize);

impl GraphicsLibrary {
    fn new() -> Self {
        let input = GdiplusStartupInput {
            version: 1,
            debug_callback: null(),
            suppress_background_thread: FALSE,
            suppress_external_codecs: TRUE,
        };
        let mut token = 0;
        unsafe { GdiplusStartup(&mut token, &input, null_mut()) };
        Self(token)
    }
}

impl Drop for GraphicsLibrary {
    fn drop(&mut self) {
        if self.0 != 0 {
            unsafe { GdiplusShutdown(self.0) };
        }
    }
}

thread_local! {
    static GRAPHICS: GraphicsLibrary = GraphicsLibrary::new();
}

struct Graphics(HANDLE);

impl Graphics {
    unsafe fn new(dc: HDC) -> Option<Self> {
        if GRAPHICS.with(|library| library.0) == 0 {
            return None;
        }
        let mut graphics = null_mut();
        if GdipCreateFromHDC(dc, &mut graphics) != 0 {
            return None;
        }
        GdipSetSmoothingMode(graphics, 4); // SmoothingModeAntiAlias
        Some(Self(graphics))
    }

    unsafe fn fill(&self, color: u32, draw: impl FnOnce(HANDLE)) {
        let mut brush = null_mut();
        if GdipCreateSolidFill(color, &mut brush) == 0 {
            draw(brush);
            GdipDeleteBrush(brush);
        }
    }

    unsafe fn round_rect(&self, rect: RECT, radius: i32, color: u32) {
        let d = (radius * 2).min(rect.right - rect.left).min(rect.bottom - rect.top);
        if d <= 0 {
            return;
        }
        let [x, y, r, b] = [rect.left, rect.top, rect.right, rect.bottom];
        let mut path = null_mut();
        if GdipCreatePath(0, &mut path) != 0 {
            return;
        }
        for (x, y, angle) in [(x, y, 180.), (r - d, y, 270.), (r - d, b - d, 0.), (x, b - d, 90.)] {
            GdipAddPathArcI(path, x, y, d, d, angle, 90.);
        }
        GdipClosePathFigure(path);
        self.fill(color, |brush| { GdipFillPath(self.0, brush, path); });
        GdipDeletePath(path);
    }

    unsafe fn ellipse(&self, x: i32, y: i32, size: i32, color: u32) {
        self.fill(color, |brush| { GdipFillEllipseI(self.0, brush, x, y, size, size); });
    }

    unsafe fn icon(&self, index: usize, x: i32, y: i32, dpi: u32, active: bool) {
        let s = |pixels| scale(pixels, dpi);
        let point = |(dx, dy): (i32, i32)| POINT {
            x: x + if dx < 0 { -s(-dx) } else { s(dx) },
            y: y + if dy < 0 { -s(-dy) } else { s(dy) },
        };
        let red = 0xFFC54452;
        let green = 0xFF268362;
        if active {
            self.round_rect(RECT {
                left: x - s(6), top: y - s(6), right: x + s(6), bottom: y + s(6),
            }, s(2), if index == 2 { red } else { green });
            return;
        }
        match index {
            2 => self.ellipse(x - s(6), y - s(6), s(12), red),
            3 => {
                let points = [point((-5, -8)), point((8, 0)), point((-5, 8))];
                self.fill(green, |brush| {
                    GdipFillPolygonI(self.0, brush, points.as_ptr(), points.len() as i32, 0);
                });
            }
            _ => {
                let mut pen = null_mut();
                if GdipCreatePen1(0xFF42546C, 1.6 * dpi as f32 / 96., 2, &mut pen) != 0 {
                    return;
                }
                GdipSetPenStartCap(pen, 2);
                GdipSetPenEndCap(pen, 2);
                GdipSetPenLineJoin(pen, 2);
                let line = |points: &[(i32, i32)]| {
                    let points: Vec<_> = points.iter().copied().map(point).collect();
                    GdipDrawLinesI(self.0, pen, points.as_ptr(), points.len() as i32);
                };
                match index {
                    0 => line(&[(-9, 7), (-9, -6), (-3, -6), (0, -3), (9, -3), (9, 7), (-9, 7)]),
                    1 => {
                        line(&[(-8, -8), (5, -8), (8, -5), (8, 8), (-8, 8), (-8, -8)]);
                        line(&[(-4, -8), (-4, -2), (4, -2), (4, -8)]);
                        line(&[(-4, 8), (-4, 3), (4, 3), (4, 8)]);
                    }
                    4 => {
                        line(&[(-8, 2), (-8, 8), (8, 8), (8, 2)]);
                        line(&[(0, 3), (0, -8)]);
                        line(&[(-4, -4), (0, -8), (4, -4)]);
                    }
                    _ => {
                        for y in [-5, 0, 5] {
                            line(&[(-8, y), (8, y)]);
                        }
                    }
                }
                GdipDeletePen(pen);
            }
        }
    }
}

impl Drop for Graphics {
    fn drop(&mut self) {
        unsafe { GdipDeleteGraphics(self.0) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_distributes_buttons_and_ignores_gaps_at_scaled_sizes() {
        let toolbar = Toolbar::from_settings(None, 5);
        for dpi in [96, 120, 144, 192] {
            let (width, height) = toolbar.window_size();
            let width = scale(width + 40, dpi);
            let layout = toolbar.layout(RECT { right: width, bottom: scale(height, dpi), ..RECT::default() }, dpi);
            assert_eq!(layout.buttons[5].right, width - scale(12, dpi));
            for (index, button) in layout.buttons.iter().enumerate() {
                assert_eq!(layout.hit(POINT { x: button.left, y: button.top }), Some(index));
                assert_eq!(layout.hit(POINT { x: button.right, y: button.top }), None);
                assert_eq!(layout.hit(POINT { x: button.left, y: button.bottom }), None);
            }
            let status = layout.status.unwrap();
            assert_eq!(layout.hit(POINT { x: status.left, y: status.top }), None);
        }
    }
}