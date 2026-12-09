//! Main window: registration, creation, message loop plumbing, painting.

use std::cell::RefCell;
use std::collections::HashMap;

use crate::app::*;
use crate::dialogs;
use crate::ffi::*;
use crate::menu::build_context_menu;
use crate::toolbar::BUTTON_IDS;
use crate::util::*;

thread_local! {
    static WINDOWS: RefCell<HashMap<usize, App>> = RefCell::new(HashMap::new());
}

/// Take the app out for the duration of a handler and put it back afterwards.
/// This matters for modal calls (file dialogs): their re-entrant message pump
/// delivers WM_TIMER/WM_PAINT to this window while the borrow would otherwise
/// still be held, which would panic the handler.
fn with_app<T>(hwnd: HWND, f: impl FnOnce(&mut App) -> T) -> Option<T> {
    let mut app = WINDOWS.with(|w| w.borrow_mut().remove(&(hwnd as usize)))?;
    let out = f(&mut app);
    WINDOWS.with(|w| {
        w.borrow_mut().insert(hwnd as usize, app);
    });
    Some(out)
}

pub const CLASS_NAME: &str = "RustyTaskClass";

pub fn register_class() {
    unsafe {
        let name = wide(CLASS_NAME);
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: 0,
            lpfnWndProc: wndproc,
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: GetModuleHandleW(std::ptr::null()),
            hIcon: std::ptr::null_mut(),
            hCursor: std::ptr::null_mut(),
            hbrBackground: GetStockObject(1) as HBRUSH,
            lpszMenuName: std::ptr::null(),
            lpszClassName: name.as_ptr(),
            hIconSm: std::ptr::null_mut(),
        };
        RegisterClassExW(&wc);
    }
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        if std::env::var_os("RT_TRACE").is_some() {
            let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
            crate::diag::log(&format!("msg {:#06x} wp={:#x} lp={:#x} ex={:#x}", msg, wp, lp, ex));
        }
        match msg {
            0x0001 => {
                SetTimer(hwnd, TIMER_UI, 50, std::ptr::null());
                0
            }
            WM_PAINT => {
                with_app(hwnd, |app| paint(hwnd, app));
                0
            }
            WM_TIMER => {
                with_app(hwnd, |app| app.on_tick());
                0
            }
            WM_LBUTTONDOWN => {
                let x = (lp & 0xFFFF) as i32;
                with_app(hwnd, |app| {
                    let idx = app.button_at(x);
                    app.on_command(BUTTON_IDS[idx]);
                });
                0
            }
            WM_RBUTTONUP => {
                with_app(hwnd, |app| {
                    let menu = build_context_menu(app);
                    let mut pt = POINT { x: 0, y: 0 };
                    GetCursorPos(&mut pt);
                    TrackPopupMenu(menu, TPM_LEFTALIGN, pt.x, pt.y, 0, hwnd, std::ptr::null());
                    DestroyMenu(menu);
                });
                0
            }
            0x0112 => {
                // WM_SYSCOMMAND: remember a user-initiated minimize
                let cmd = (wp & 0xFFF0) as usize;
                if cmd == 0xF020 {
                    with_app(hwnd, |app| app.on_sys_command(cmd));
                }
                DefWindowProcW(hwnd, msg, wp, lp)
            }
            0x0006 => {
                // WM_ACTIVATE: focus in/out bookkeeping
                let active = (wp & 0xFFFF) as u16 != 0;
                with_app(hwnd, |app| {
                    if active {
                        app.note_activated();
                    } else {
                        app.note_deactivated();
                    }
                });
                DefWindowProcW(hwnd, msg, wp, lp)
            }
            0x0005 => {
                // WM_SIZE: restoring clears "user minimized"
                let kind = (wp & 0xFFFF) as usize;
                with_app(hwnd, |app| {
                    if kind == 0 || kind == 2 {
                        app.note_activated();
                    }
                });
                DefWindowProcW(hwnd, msg, wp, lp)
            }
            0x0004 => {
                // WM_SIZING: don't let the window collapse below the toolbar
                with_app(hwnd, |app| {
                    let (cw, ch) = app.toolbar.window_size();
                    let (style, ex) = unsafe {
                        (
                            GetWindowLongW(hwnd, GWL_STYLE) as DWORD,
                            GetWindowLongW(hwnd, GWL_EXSTYLE) as DWORD,
                        )
                    };
                    let mut want = RECT { left: 0, top: 0, right: cw, bottom: ch };
                    unsafe {
                        AdjustWindowRectEx(&mut want, style, FALSE, ex);
                    }
                    let min_w = want.right - want.left;
                    let min_h = want.bottom - want.top;
                    let rp = lp as *mut RECT;
                    if !rp.is_null() {
                        unsafe {
                            let r = &mut *rp;
                            if r.right - r.left < min_w {
                                r.right = r.left + min_w;
                            }
                            if r.bottom - r.top < min_h {
                                r.bottom = r.top + min_h;
                            }
                        }
                    }
                });
                1
            }
            WM_COMMAND => {
                let id = wp & 0xFFFF;
                with_app(hwnd, |app| app.dispatch_command(id));
                0
            }
            WM_CLOSE => {
                crate::diag::log("WM_CLOSE received");
                if let Some(mut app) = WINDOWS.with(|w| w.borrow_mut().remove(&(hwnd as usize))) {
                    app.save_settings();
                    app.shutdown_workers();
                }
                let r = DestroyWindow(hwnd);
                if r == 0 {
                    DefWindowProcW(hwnd, msg, wp, lp)
                } else {
                    0
                }
            }
            WM_DESTROY => {
                crate::diag::log("WM_DESTROY: exiting message loop");
                KillTimer(hwnd, TIMER_UI);
                WINDOWS.with(|w| {
                    w.borrow_mut().remove(&(hwnd as usize));
                });
                PostQuitMessage(0);
                0
            }
            _ => DefWindowProcW(hwnd, msg, wp, lp),
        }
    }
}

/// Create the main window and register its `App` state.
pub fn create_window(app_settings_loader: impl FnOnce(HWND) -> App, embedded: bool) -> Option<HWND> {
    unsafe {
        let name = wide(CLASS_NAME);
        let title = wide("Rusty Task");
        // no WS_EX_TOOLWINDOW here: tool windows are excluded from Alt+Tab and
        // the taskbar, which is exactly why the toolbar used to vanish when
        // the user pressed Alt+Tab.
        let ex_style = 0;
        // resizable: WS_THICKFRAME lets the user size the toolbar by hand
        let style = WS_POPUP
            | WS_BORDER
            | WS_DLGFRAME
            | WS_SYSMENU
            | WS_THICKFRAME
            | WS_CLIPSIBLINGS
            | WS_CLIPCHILDREN;

        let hwnd = CreateWindowExW(
            ex_style,
            name.as_ptr(),
            title.as_ptr(),
            style,
            100,
            100,
            300,
            90,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            GetModuleHandleW(std::ptr::null()),
            std::ptr::null(),
        );
        if hwnd.is_null() {
            return None;
        }
        let mut app = app_settings_loader(hwnd);
        let (cw, ch) = app.toolbar.window_size();
        // the window frame eats most of the height: expand the client rect
        let mut want = RECT {
            left: 0,
            top: 0,
            right: cw,
            bottom: ch,
        };
        AdjustWindowRectEx(&mut want, style, FALSE, ex_style);
        let w = want.right - want.left;
        let h = want.bottom - want.top;
        // default position: centered on the primary screen (the original's rule)
        let screen_w = GetSystemMetrics(SM_CXSCREEN);
        let screen_h = GetSystemMetrics(SM_CYSCREEN);
        let mut x = app.settings.window_x;
        let mut y = app.settings.window_y;
        if x == i32::MIN || y == i32::MIN || x > screen_w || y > screen_h {
            x = screen_w / 2 - w / 2;
            y = screen_h / 2 - h / 2;
        }
        app.settings.window_x = x;
        app.settings.window_y = y;
        if app.settings.topmost {
            crate::diag::log("create_window: applying topmost from settings");
            crate::app::apply_topmost(hwnd, true);
            let ex = unsafe { GetWindowLongW(hwnd, GWL_EXSTYLE) } as u32;
            crate::diag::log(&format!("create_window: exstyle after topmost = {:#x}", ex));
        } else {
            crate::diag::log("create_window: settings.topmost is false");
        }
        WINDOWS.with(|ws| {
            ws.borrow_mut().insert(hwnd as usize, app);
        });
        MoveWindow(hwnd, x, y, w, h, TRUE);
        if embedded {
            ShowWindow(hwnd, SW_HIDE);
        } else {
            ShowWindow(hwnd, SW_SHOW);
        }
        UpdateWindow(hwnd);
        Some(hwnd)
    }
}

/// Load a recording requested on the command line.
pub fn load_request(hwnd: HWND, path: &std::path::Path) {
    with_app(hwnd, |app| {
        if let Err(e) = app.load_recording_file(path) {
            if !e.contains("cancelled") && e != "Nothing Recorded" {
                dialogs::error(app.hwnd, &e, app.topmost());
            }
        }
        app.update_title();
    });
}

/// Dispatch a command id as if the user clicked the toolbar button.
pub fn dispatch(hwnd: HWND, cmd: usize) {
    with_app(hwnd, |app| app.on_command(cmd));
}

/// Load an embedded recording (compiled-exe mode) into the app.
pub fn load_embedded(hwnd: HWND, payload: &rusty_core::compile::CompiledPayload) {
    with_app(hwnd, |app| {
        match rusty_core::event::events_from_bytes(&payload.events) {
            Ok(ev) if !ev.is_empty() => {
                let mut rec = rusty_core::recording::Recording::from_events(ev);
                rec.title = "embedded".to_string();
                app.rec = rec;
                app.set_hint("Playing embedded recording");
            }
            _ => {
                app.set_hint("Embedded recording is damaged");
            }
        }
        app.update_title();
    });
}

unsafe fn paint(hwnd: HWND, app: &mut App) {
    let mut ps: PAINTSTRUCT = std::mem::zeroed();
    let hdc = BeginPaint(hwnd, &mut ps);
    if !hdc.is_null() {
        draw_toolbar(hdc, app);
        if app.toolbar.captions {
            draw_caption_strip(hdc, app);
        }
    }
    EndPaint(hwnd, &ps);
}

unsafe fn draw_toolbar(hdc: HDC, app: &mut App) {
    let recording = app.state == RunState::Recording;
    let playing = app.state == RunState::Playing;

    if let Some(bmp) = app.toolbar.custom {
        let src = CreateCompatibleDC(hdc);
        let old = SelectObject(src, bmp);
        for i in 0..6 {
            let r = app.toolbar.button_rect(i);
            let cell_x = app.toolbar.cell_x(i, recording);
            BitBlt(hdc, r.left, r.top, app.toolbar.btn_w, app.toolbar.img_h, src, cell_x, 0, 0x00CC0020);
        }
        SelectObject(src, old);
        DeleteDC(src);
        return;
    }

    // built-in strip: classic light-gray toolbar buttons with vector icons
    // and small captions (the default GUI font cannot render glyph symbols,
    // so the icons are drawn with GDI primitives instead)
    const CAPTIONS: [&str; 6] = ["Aç", "Kaydet", "Kayıt", "Oynat", "Exe", "Menü"];
    for i in 0..6 {
        let r = app.toolbar.button_rect(i);
        let active = (i == 2 && recording) || (i == 3 && playing);
        let face = if active { rgb(0xE8, 0xB4, 0xB0) } else { rgb(0xF2, 0xF3, 0xF5) };
        let border = if active { rgb(0xB0, 0x3A, 0x32) } else { rgb(0x8A, 0x90, 0x99) };
        let br = CreateSolidBrush(face);
        let bo = CreateSolidBrush(border);
        let saved_br = SelectObject(hdc, br as HGDIOBJ);
        let saved_bo = SelectObject(hdc, bo as HGDIOBJ);
        FillRect(hdc, &r, bo);
        let inner = RECT {
            left: r.left + 1,
            top: r.top + 1,
            right: r.right - 1,
            bottom: r.bottom - 1,
        };
        FillRect(hdc, &inner, br);

        // icon area: top part of the button
        let cx = (r.left + r.right) / 2;
        let iy = r.top + 15;
        match i {
            0 => {
                // folder
                let f = RECT { left: cx - 9, top: iy - 5, right: cx + 9, bottom: iy + 8 };
                FillRect(hdc, &f, bo);
                let tab = RECT { left: cx - 9, top: iy - 8, right: cx - 3, bottom: iy - 4 };
                FillRect(hdc, &tab, bo);
            }
            1 => {
                // floppy disk
                let d = RECT { left: cx - 8, top: iy - 9, right: cx + 8, bottom: iy + 9 };
                FillRect(hdc, &d, bo);
                let label = RECT { left: cx - 5, top: iy - 9, right: cx + 1, bottom: iy - 2 };
                FillRect(hdc, &label, br);
                let slot = RECT { left: cx + 2, top: iy + 1, right: cx + 5, bottom: iy + 5 };
                FillRect(hdc, &slot, br);
            }
            2 => {
                // record circle
                let c = RECT { left: cx - 9, top: iy - 9, right: cx + 9, bottom: iy + 9 };
                let rec_brush = CreateSolidBrush(if recording { rgb(0x3A, 0x3A, 0x3A) } else { rgb(0xC8, 0x28, 0x28) });
                let ring = SelectObject(hdc, rec_brush as HGDIOBJ);
                Ellipse(hdc, c.left, c.top, c.right, c.bottom);
                SelectObject(hdc, ring);
                DeleteObject(rec_brush);
                if recording {
                    let s = RECT { left: cx - 4, top: iy - 4, right: cx + 4, bottom: iy + 4 };
                    let sb = CreateSolidBrush(rgb(0xF2, 0xF3, 0xF5));
                    let olds = SelectObject(hdc, sb as HGDIOBJ);
                    FillRect(hdc, &s, sb);
                    SelectObject(hdc, olds);
                    DeleteObject(sb);
                }
            }
            3 => {
                // play triangle
                let pts = [
                    POINT { x: cx - 7, y: iy - 8 },
                    POINT { x: cx + 9, y: iy },
                    POINT { x: cx - 7, y: iy + 8 },
                ];
                let tb = CreateSolidBrush(if playing { rgb(0x3A, 0x3A, 0x3A) } else { rgb(0x2E, 0x7D, 0x32) });
                let oldt = SelectObject(hdc, tb as HGDIOBJ);
                Polygon(hdc, pts.as_ptr(), 3);
                SelectObject(hdc, oldt);
                DeleteObject(tb);
            }
            4 => {
                // compile: box with an up arrow
                let b = RECT { left: cx - 9, top: iy - 3, right: cx + 9, bottom: iy + 9 };
                FillRect(hdc, &b, bo);
                let shaft = RECT { left: cx - 1, top: iy - 8, right: cx + 1, bottom: iy };
                FillRect(hdc, &shaft, bo);
                let head = [
                    POINT { x: cx - 5, y: iy - 6 },
                    POINT { x: cx + 5, y: iy - 6 },
                    POINT { x: cx, y: iy - 10 },
                ];
                let hb = CreateSolidBrush(rgb(0x8A, 0x90, 0x99));
                let oldh = SelectObject(hdc, hb as HGDIOBJ);
                Polygon(hdc, head.as_ptr(), 3);
                SelectObject(hdc, oldh);
                DeleteObject(hb);
            }
            _ => {
                // menu: three bars
                for k in 0..3 {
                    let bar = RECT {
                        left: cx - 9,
                        top: iy - 8 + k * 6,
                        right: cx + 9,
                        bottom: iy - 5 + k * 6,
                    };
                    FillRect(hdc, &bar, bo);
                }
            }
        }

        // caption under the icon
        SetBkMode(hdc, TRANSPARENT);
        SetTextColor(hdc, rgb(0x2A, 0x2E, 0x33));
        let text = wide(CAPTIONS[i]);
        let mut rc = RECT {
            left: r.left,
            top: r.bottom - 15,
            right: r.right,
            bottom: r.bottom,
        };
        DrawTextW(hdc, text.as_ptr(), -1, &mut rc, DT_CENTER | DT_VCENTER | DT_SINGLELINE);

        SelectObject(hdc, saved_bo);
        SelectObject(hdc, saved_br);
        DeleteObject(bo);
        DeleteObject(br);
    }
}

unsafe fn draw_caption_strip(hdc: HDC, app: &App) {
    let mut rc = RECT::default();
    GetClientRect(app.hwnd, &mut rc);
    // the hint strip lives BELOW the toolbar strip, not over it
    let strip_top = app.toolbar.pad as i32 + app.toolbar.img_h + 2;
    if strip_top >= rc.bottom {
        return;
    }
    let strip = RECT {
        left: rc.left + 2,
        top: strip_top,
        right: rc.right - 2,
        bottom: rc.bottom - 1,
    };
    let bg = CreateSolidBrush(rgb(0x24, 0x28, 0x2E));
    FillRect(hdc, &strip, bg);
    DeleteObject(bg);
    let text = wide(&app.hint);
    SetBkMode(hdc, TRANSPARENT);
    SetTextColor(hdc, rgb(0xD8, 0xDE, 0xE6));
    let mut r2 = strip;
    r2.left += 6;
    DrawTextW(hdc, text.as_ptr(), -1, &mut r2, DT_VCENTER | DT_SINGLELINE);
}

/// Window title used by diagnostics.
pub fn app_label() -> &'static str {
    "Rusty Task (Rust port)"
}