//! Main window registration, native frame, and toolbar input.
use std::cell::RefCell;
use std::collections::HashMap;
use std::ptr::{null, null_mut};

use crate::app::*;
use crate::dialogs;
use crate::ffi::*;
use crate::toolbar::{scale, Interaction, Toolbar, BUTTON_IDS};
use crate::util::*;

thread_local! {
    static WINDOWS: RefCell<HashMap<usize, App>> = RefCell::new(HashMap::new());
    static INTERACTION: RefCell<Interaction> = RefCell::new(Interaction::default());
}

/// Temporarily release the app map before calling code that can open a modal
/// window and pump messages reentrantly.
fn with_app<T>(hwnd: HWND, f: impl FnOnce(&mut App) -> T) -> Option<T> {
    let mut app = WINDOWS.with(|w| w.borrow_mut().remove(&(hwnd as usize)))?;
    let out = f(&mut app);
    if unsafe { IsWindow(hwnd) } != 0 {
        WINDOWS.with(|w| w.borrow_mut().insert(hwnd as usize, app));
    }
    Some(out)
}

pub const CLASS_NAME: &str = "RustyTaskClass";
const WINDOW_STYLE: DWORD = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX
    | WS_THICKFRAME | WS_CLIPCHILDREN;

pub fn register_class() {
    unsafe {
        let name = wide(CLASS_NAME);
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: 0,
            lpfnWndProc: wndproc,
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: GetModuleHandleW(null()),
            hIcon: null_mut(),
            hCursor: LoadCursorW(null_mut(), 32512 as *const u16), // IDC_ARROW
            hbrBackground: null_mut(),
            lpszMenuName: null(),
            lpszClassName: name.as_ptr(),
            hIconSm: null_mut(),
        };
        RegisterClassExW(&wc);
    }
}

fn window_dpi(hwnd: HWND) -> u32 {
    let dpi = unsafe { GetDpiForWindow(hwnd) };
    if dpi == 0 { 96 } else { dpi }
}

pub(crate) fn toolbar_outer_size(hwnd: HWND, toolbar: &Toolbar) -> (i32, i32) {
    let (w, h) = toolbar.window_size();
    let dpi = window_dpi(hwnd);
    let mut rect = RECT {
        right: scale(w, dpi),
        bottom: scale(h, dpi),
        ..RECT::default()
    };
    unsafe {
        let style = GetWindowLongW(hwnd, GWL_STYLE) as DWORD;
        let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE) as DWORD;
        AdjustWindowRectExForDpi(&mut rect, style, FALSE, ex_style, dpi);
    }
    (rect.right - rect.left, rect.bottom - rect.top)
}

fn client_rect(hwnd: HWND) -> RECT {
    let mut rect = RECT::default();
    unsafe { GetClientRect(hwnd, &mut rect) };
    rect
}

fn point_from_message(lp: LPARAM) -> POINT {
    POINT { x: lp as i16 as i32, y: (lp >> 16) as i16 as i32 }
}

fn hit_button(hwnd: HWND, point: POINT) -> Option<usize> {
    WINDOWS.with(|windows| {
        let windows = windows.borrow();
        let app = windows.get(&(hwnd as usize))?;
        app.toolbar.layout(client_rect(hwnd), window_dpi(hwnd)).hit(point)
    })
}

fn repaint(hwnd: HWND) {
    unsafe { InvalidateRect(hwnd, null(), FALSE) };
}

fn invoke_button(hwnd: HWND, index: usize) {
    with_app(hwnd, |app| app.on_command(BUTTON_IDS[index]));
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        if std::env::var_os("RT_TRACE").is_some() {
            let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
            crate::diag::log(&format!("msg {:#06x} wp={:#x} lp={:#x} ex={:#x}", msg, wp, lp, ex));
        }
        match msg {
            0x0001 => {
                SetTimer(hwnd, TIMER_UI, 50, null());
                0
            }
            WM_ERASEBKGND => 1,
            WM_PAINT => {
                paint(hwnd);
                0
            }
            WM_TIMER => {
                with_app(hwnd, |app| app.on_tick());
                0
            }
            WM_MOUSEMOVE => {
                let hover = hit_button(hwnd, point_from_message(lp));
                INTERACTION.with(|input| {
                    let mut input = input.borrow_mut();
                    if !input.tracking {
                        let mut event = TRACKMOUSEEVENT {
                            cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as DWORD,
                            dwFlags: 2, // TME_LEAVE
                            hwndTrack: hwnd,
                            dwHoverTime: 0,
                        };
                        input.tracking = TrackMouseEvent(&mut event) != 0;
                    }
                    if input.hover != hover {
                        input.hover = hover;
                        repaint(hwnd);
                    }
                });
                0
            }
            WM_MOUSELEAVE => {
                INTERACTION.with(|input| {
                    let mut input = input.borrow_mut();
                    input.tracking = false;
                    if input.hover.take().is_some() {
                        repaint(hwnd);
                    }
                });
                0
            }
            WM_LBUTTONDOWN => {
                let mut point = point_from_message(lp);
                let hit = hit_button(hwnd, point);
                INTERACTION.with(|input| {
                    let mut input = input.borrow_mut();
                    input.focus = None;
                    input.hover = hit;
                    input.pressed = hit;
                });
                repaint(hwnd);
                if hit.is_some() {
                    SetCapture(hwnd);
                } else if ClientToScreen(hwnd, &mut point) != 0 {
                    let coordinates = (point.x as u16 as usize) | ((point.y as u16 as usize) << 16);
                    SendMessageW(hwnd, WM_NCLBUTTONDOWN, HTCAPTION, coordinates as LPARAM);
                }
                0
            }
            WM_LBUTTONUP => {
                let hit = hit_button(hwnd, point_from_message(lp));
                let pressed = INTERACTION.with(|input| {
                    let mut input = input.borrow_mut();
                    input.hover = hit;
                    input.pressed.take()
                });
                if let Some(index) = pressed {
                    ReleaseCapture();
                    repaint(hwnd);
                    if hit == Some(index) {
                        invoke_button(hwnd, index);
                    }
                }
                0
            }
            WM_CAPTURECHANGED => {
                if INTERACTION.with(|input| input.borrow_mut().pressed.take().is_some()) {
                    repaint(hwnd);
                }
                0
            }
            WM_KILLFOCUS => {
                if INTERACTION.with(|input| input.borrow_mut().focus.take().is_some()) {
                    repaint(hwnd);
                }
                0
            }
            WM_KEYDOWN => {
                if matches!(wp, 0x09 | 0x25 | 0x27) { // Tab, Left, Right
                    let reverse = wp == 0x25 || (wp == 0x09 && static_key_down(0x10));
                    INTERACTION.with(|input| {
                        let mut input = input.borrow_mut();
                        let count = BUTTON_IDS.len();
                        input.focus = Some(if reverse {
                            input.focus.map_or(count - 1, |i| (i + count - 1) % count)
                        } else {
                            input.focus.map_or(0, |i| (i + 1) % count)
                        });
                    });
                    repaint(hwnd);
                    return 0;
                }
                if matches!(wp, 0x0D | 0x20) && lp & (1 << 30) == 0 { // Enter, Space
                    if let Some(index) = INTERACTION.with(|input| input.borrow().focus) {
                        if BUTTON_IDS[index] == CMD_RECORD {
                            with_app(hwnd, |app| app.toggle_record_from_key(wp as u32));
                        } else {
                            invoke_button(hwnd, index);
                        }
                        return 0;
                    }
                }
                DefWindowProcW(hwnd, msg, wp, lp)
            }
            WM_RBUTTONUP => {
                with_app(hwnd, |app| app.show_menu());
                0
            }
            0x0112 => { // WM_SYSCOMMAND
                let cmd = wp & 0xFFF0;
                if cmd == 0xF020 {
                    with_app(hwnd, |app| app.on_sys_command(cmd));
                }
                DefWindowProcW(hwnd, msg, wp, lp)
            }
            0x0006 => { // WM_ACTIVATE
                with_app(hwnd, |app| {
                    if wp & 0xFFFF != 0 {
                        app.note_activated();
                    } else {
                        app.note_deactivated();
                    }
                });
                DefWindowProcW(hwnd, msg, wp, lp)
            }
            0x0005 => { // WM_SIZE
                repaint(hwnd);
                0
            }
            WM_GETMINMAXINFO => {
                let result = DefWindowProcW(hwnd, msg, wp, lp);
                if let Some(bounds) = (lp as *mut MINMAXINFO).as_mut() {
                    with_app(hwnd, |app| {
                        let (w, h) = toolbar_outer_size(hwnd, &app.toolbar);
                        bounds.ptMinTrackSize.x = w;
                        bounds.ptMinTrackSize.y = h;
                        bounds.ptMaxTrackSize.y = h;
                    });
                }
                result
            }
            WM_DPICHANGED => {
                if let Some(rect) = (lp as *const RECT).as_ref() {
                    SetWindowPos(hwnd, null_mut(), rect.left, rect.top, rect.right - rect.left,
                        rect.bottom - rect.top, SWP_NOZORDER);
                }
                repaint(hwnd);
                0
            }
            WM_COMMAND => {
                with_app(hwnd, |app| app.on_command(wp & 0xFFFF));
                0
            }
            WM_CLOSE => {
                let app = WINDOWS.with(|w| w.borrow_mut().remove(&(hwnd as usize)));
                if let Some(mut app) = app {
                    if IsIconic(hwnd) == 0 {
                        let mut rect = RECT::default();
                        if GetWindowRect(hwnd, &mut rect) != 0 {
                            app.settings.window_x = rect.left;
                            app.settings.window_y = rect.top;
                        }
                    }
                    app.save_settings();
                    app.shutdown_workers();
                }
                DestroyWindow(hwnd);
                0
            }
            WM_DESTROY => {
                KillTimer(hwnd, TIMER_UI);
                WINDOWS.with(|w| w.borrow_mut().remove(&(hwnd as usize)));
                INTERACTION.with(|input| *input.borrow_mut() = Interaction::default());
                PostQuitMessage(0);
                0
            }
            _ => DefWindowProcW(hwnd, msg, wp, lp)
        }
    }
}

pub fn create_window(app_settings_loader: impl FnOnce(HWND) -> App, embedded: bool) -> Option<HWND> {
    unsafe {
        let name = wide(CLASS_NAME);
        let title = wide("Rusty Task");
        let hwnd = CreateWindowExW(
            0, name.as_ptr(), title.as_ptr(), WINDOW_STYLE, 100, 100, 360, 120,
            null_mut(), null_mut(), GetModuleHandleW(null()), null(),
        );
        if hwnd.is_null() {
            return None;
        }
        let mut app = app_settings_loader(hwnd);

        // Apply Windows 11 frame colors/corners. Older Windows versions keep
        // their native caption when an attribute is unsupported.
        let frame = [(33, 2), (34, rgb(216, 224, 235)), (35, rgb(246, 248, 252)), (36, rgb(43, 56, 75))];
        for (attribute, value) in frame {
            DwmSetWindowAttribute(hwnd, attribute, (&value as *const DWORD).cast(), 4);
        }
        let mut x = app.settings.window_x;
        let mut y = app.settings.window_y;
        let saved = x != i32::MIN && y != i32::MIN
            && !MonitorFromPoint(POINT { x, y }, 0).is_null();
        if saved {
            // Move first so the sizing calculation uses the restored monitor's DPI.
            SetWindowPos(hwnd, null_mut(), x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER);
        }
        let (width, height) = toolbar_outer_size(hwnd, &app.toolbar);
        if !saved {
            x = (GetSystemMetrics(SM_CXSCREEN) - width) / 2;
            y = (GetSystemMetrics(SM_CYSCREEN) - height) / 2;
        }
        app.settings.window_x = x;
        app.settings.window_y = y;
        let topmost = app.settings.topmost;
        WINDOWS.with(|windows| windows.borrow_mut().insert(hwnd as usize, app));

        MoveWindow(hwnd, x, y, width, height, FALSE);
        // Avoid showing an embedded player even briefly when applying z-order.
        if !embedded {
            SetWindowPos(hwnd, if topmost { HWND_TOPMOST } else { HWND_NOTOPMOST },
                0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE);
            ShowWindow(hwnd, SW_SHOW);
            UpdateWindow(hwnd);
        }
        Some(hwnd)
    }
}

/// Load a recording requested on the command line.
pub fn load_request(hwnd: HWND, path: &std::path::Path) {
    with_app(hwnd, |app| {
        if let Err(error) = app.load_recording_file(path) {
            if !error.contains("cancelled") && error != "Nothing Recorded" {
                dialogs::error(app.hwnd, &error, app.topmost());
            }
        }
        app.update_title();
    });
}

/// Dispatch a command id as if the user clicked the toolbar button.
pub fn dispatch(hwnd: HWND, command: usize) {
    with_app(hwnd, |app| app.on_command(command));
}

/// Load an embedded recording (compiled-exe mode) into the app.
pub fn load_embedded(hwnd: HWND, payload: &rusty_core::compile::CompiledPayload) {
    with_app(hwnd, |app| {
        match rusty_core::event::events_from_bytes(&payload.events) {
            Ok(events) if !events.is_empty() => {
                let mut recording = rusty_core::recording::Recording::from_events(events);
                recording.title = "embedded".to_string();
                app.rec = recording;
                app.set_hint("Playing embedded recording");
            }
            _ => app.set_hint("Embedded recording is damaged"),
        }
        app.update_title();
    });
}

unsafe fn paint(hwnd: HWND) {
    let mut ps: PAINTSTRUCT = std::mem::zeroed();
    let dc = BeginPaint(hwnd, &mut ps);
    if !dc.is_null() {
        WINDOWS.with(|windows| {
            let windows = windows.borrow();
            let Some(app) = windows.get(&(hwnd as usize)) else { return };
            let client = client_rect(hwnd);
            if client.right <= 0 || client.bottom <= 0 {
                return;
            }
            let dpi = window_dpi(hwnd);
            let input = INTERACTION.with(|input| *input.borrow());
            let active = match app.state {
                RunState::Idle => None,
                RunState::Recording => Some(2),
                RunState::Playing => Some(3),
            };
            let buffer = CreateCompatibleDC(dc);
            if !buffer.is_null() {
                let bitmap = CreateCompatibleBitmap(dc, client.right, client.bottom);
                if !bitmap.is_null() {
                    let previous = SelectObject(buffer, bitmap);
                    app.toolbar.draw(buffer, client, dpi, input, active, &app.hint);
                    BitBlt(dc, 0, 0, client.right, client.bottom, buffer, 0, 0, 0x00CC0020);
                    SelectObject(buffer, previous);
                    DeleteObject(bitmap);
                    DeleteDC(buffer);
                    return;
                }
                DeleteDC(buffer);
            }
            app.toolbar.draw(dc, client, dpi, input, active, &app.hint);
        });
    }
    EndPaint(hwnd, &ps);
}

pub fn app_label() -> &'static str {
    "Rusty Task (Rust port)"
}
