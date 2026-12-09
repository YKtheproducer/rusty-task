//! Native dialogs: explorer-style file pickers (Unicode), a small modal
//! number prompt, and the about box. No COM and no external crates.
use std::ffi::c_int;

use std::cell::Cell;
use std::path::PathBuf;

use crate::ffi::*;

use crate::util::{to_string, wide};

thread_local! {
    /// Result of the single modal prompt currently running on this UI thread.
    static PROMPT_RESULT: Cell<Option<(bool, u32)>> = const { Cell::new(None) };
}

const PROMPT_OK: usize = 1001;
const PROMPT_CANCEL: usize = 1002;
const PROMPT_EDIT: usize = 1003;
const PROMPT_LABEL: usize = 1004;

unsafe fn prompt_wndproc_inner(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_COMMAND => match wp & 0xFFFF {
            PROMPT_OK => {
                let edit = GetDlgItem(hwnd, PROMPT_EDIT as c_int);
                if !edit.is_null() {
                    let len = SendMessageW(edit, WM_GETTEXTLENGTH, 0, 0) as usize;
                    let mut buf = vec![0u16; len + 1];
                    SendMessageW(edit, WM_GETTEXT, (len + 1) as WPARAM, buf.as_mut_ptr() as LPARAM);
                    if let Ok(v) = to_string(&buf).trim().parse::<u32>() {
                        PROMPT_RESULT.with(|r| r.set(Some((true, v))));
                    }
                }
                DestroyWindow(hwnd);
                0
            }
            PROMPT_CANCEL => {
                DestroyWindow(hwnd);
                0
            }
            _ => DefWindowProcW(hwnd, msg, wp, lp),
        },
        WM_CLOSE => {
            DestroyWindow(hwnd);
            0
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

extern "system" fn prompt_wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe { prompt_wndproc_inner(hwnd, msg, wp, lp) }
}

/// Ask for a number; returns None on cancel or unparseable input.
pub fn prompt_number(owner: HWND, caption: &str, label: &str, initial: u32) -> Option<u32> {
    unsafe {
        let cls = wide("TTPrompt");
        let hinst = GetModuleHandleW(std::ptr::null());
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: 0,
            lpfnWndProc: prompt_wndproc,
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinst,
            hIcon: std::ptr::null_mut(),
            hCursor: std::ptr::null_mut(),
            hbrBackground: GetStockObject(1) as HBRUSH,
            lpszMenuName: std::ptr::null(),
            lpszClassName: cls.as_ptr(),
            hIconSm: std::ptr::null_mut(),
        };
        RegisterClassExW(&wc);

        let caption_w = wide(caption);
        // topmost + centered on the owner: without WS_EX_TOPMOST the prompt
        // opens BEHIND our own topmost toolbar, the user cannot close it, the
        // UI thread stays blocked in this modal loop and the toolbar stops
        // repainting (an empty gray window).
        let (ox, oy) = if !owner.is_null() {
            let mut r = RECT::default();
            unsafe { GetWindowRect(owner, &mut r) };
            (r.left + (r.right - r.left) / 2, r.top + (r.bottom - r.top) / 2)
        } else {
            (
                unsafe { GetSystemMetrics(SM_CXSCREEN) } / 2,
                unsafe { GetSystemMetrics(SM_CYSCREEN) } / 2,
            )
        };
        let dlg_x = ox - 200;
        let dlg_y = oy - 80;
        let dlg = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_CONTROLPARENT | WS_EX_TOPMOST,
            cls.as_ptr(),
            caption_w.as_ptr(),
            WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_CLIPSIBLINGS,
            dlg_x,
            dlg_y,
            400,
            160,
            owner,
            std::ptr::null_mut(),
            hinst,
            std::ptr::null(),
        );
        if dlg.is_null() {
            return None;
        }
        // keep it in front and focused
        unsafe {
            SetWindowPos(dlg, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW);
        }
        PROMPT_RESULT.with(|r| r.set(None));

        let label_w = wide(label);
        CreateWindowExW(
            0,
            wide("STATIC").as_ptr(),
            label_w.as_ptr(),
            WS_CHILD | WS_VISIBLE,
            16,
            14,
            350,
            18,
            dlg,
            PROMPT_LABEL as HMENU,
            hinst,
            std::ptr::null(),
        );
        let initial_w = wide(&initial.to_string());
        CreateWindowExW(
            WS_EX_CLIENTEDGE,
            wide("EDIT").as_ptr(),
            initial_w.as_ptr(),
            WS_CHILD | WS_VISIBLE | 0x0004 | 0x0020, // ES_NUMBER | ES_AUTOHSCROLL
            16,
            38,
            350,
            22,
            dlg,
            PROMPT_EDIT as HMENU,
            hinst,
            std::ptr::null(),
        );
        CreateWindowExW(
            0,
            wide("BUTTON").as_ptr(),
            wide("OK").as_ptr(),
            WS_CHILD | WS_VISIBLE | 0x0001, // BS_DEFPUSHBUTTON
            210,
            80,
            75,
            25,
            dlg,
            PROMPT_OK as HMENU,
            hinst,
            std::ptr::null(),
        );
        CreateWindowExW(
            0,
            wide("BUTTON").as_ptr(),
            wide("Cancel").as_ptr(),
            WS_CHILD | WS_VISIBLE | 0x00010000, // BS_PUSHBUTTON
            295,
            80,
            75,
            25,
            dlg,
            PROMPT_CANCEL as HMENU,
            hinst,
            std::ptr::null(),
        );

        unsafe {
            SetForegroundWindow(dlg);
            ShowWindow(dlg, SW_SHOW);
        }
        let mut msg: MSG = std::mem::zeroed();
        loop {
            let got = GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0);
            if got <= 0 {
                break;
            }
            if msg.message == WM_KEYDOWN {
                if msg.wParam == 0x0D {
                    SendMessageW(dlg, WM_COMMAND, PROMPT_OK as WPARAM, 0);
                    continue;
                }
                if msg.wParam == 0x1B {
                    SendMessageW(dlg, WM_COMMAND, PROMPT_CANCEL as WPARAM, 0);
                    continue;
                }
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        PROMPT_RESULT.with(|r| r.get()).map(|(ok, v)| ok.then_some(v)).flatten()
    }
}

// ------------------------------------------------------------------ file pickers

pub const FILTER_REC: (&str, &str, &str) = ("Recording Files (*.rec)", "*.rec", "rec");
pub const FILTER_EXE: (&str, &str, &str) = ("Programs (*.exe)", "*.exe", "exe");

fn pick(owner: HWND, save: bool, filter: (&str, &str, &str), initial: &str) -> Option<PathBuf> {
    unsafe {
        let mut f = Vec::new();
        f.extend_from_slice(&wide(filter.0)[..wide(filter.0).len() - 1]);
        f.push(0);
        f.extend_from_slice(&wide(filter.1)[..wide(filter.1).len() - 1]);
        f.push(0);
        f.push(0);

        let mut file = wide(initial);
        let cap = 1024usize;
        file.resize(cap, 0);
        let def_ext = wide(filter.2);

        let mut ofn: OPENFILENAMEW = std::mem::zeroed();
        ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as DWORD;
        // A null owner avoids child-of-tiny-window placement quirks on some
        // Windows builds; the dialog is still system-modal for our app.
        ofn.hwndOwner = std::ptr::null_mut();
        let _ = owner;
        ofn.lpstrFilter = f.as_ptr();
        ofn.nFilterIndex = 1;
        ofn.lpstrFile = file.as_mut_ptr();
        ofn.nMaxFile = cap as DWORD;
        ofn.Flags = OFN_EXPLORER
            | OFN_NOCHANGEDIR
            | OFN_PATHMUSTEXIST
            | if save { OFN_OVERWRITEPROMPT } else { OFN_FILEMUSTEXIST };
        ofn.lpstrDefExt = def_ext.as_ptr();

        let ok = if save {
            GetSaveFileNameW(&mut ofn)
        } else {
            GetOpenFileNameW(&mut ofn)
        };
        if ok == 0 {
            // CommDlgExtendedError is informative for diagnostics; the dialog
            // was cancelled or could not be constructed.
            let _ = CommDlgExtendedError();
            return None;
        }
        let path = to_string(&file);
        (!path.is_empty()).then(|| PathBuf::from(path))
    }
}

pub fn pick_save(owner: HWND, filter: (&str, &str, &str), initial: &str) -> Option<PathBuf> {
    pick(owner, true, filter, initial)
}

pub fn pick_open(owner: HWND, filter: (&str, &str, &str), initial: &str) -> Option<PathBuf> {
    pick(owner, false, filter, initial)
}

fn box_flags(base: u32, topmost: bool) -> u32 {
    if topmost {
        base | MB_TOPMOST
    } else {
        base
    }
}

pub fn about(owner: HWND, text: &str, topmost: bool) {
    let text_w = wide(text);
    let caption = wide("About Rusty Task (Rust port)");
    unsafe {
        MessageBoxW(
            owner,
            text_w.as_ptr(),
            caption.as_ptr(),
            box_flags(MB_ICONINFORMATION | MB_SETFOREGROUND, topmost),
        );
    }
}

pub fn confirm(owner: HWND, text: &str, caption: &str, topmost: bool) -> bool {
    let text_w = wide(text);
    let cap_w = wide(caption);
    unsafe {
        MessageBoxW(
            owner,
            text_w.as_ptr(),
            cap_w.as_ptr(),
            box_flags(MB_YESNO | MB_ICONWARNING | MB_SETFOREGROUND | MB_DEFBUTTON2, topmost),
        ) == IDYES
    }
}

pub fn info(owner: HWND, text: &str, topmost: bool) {
    let text_w = wide(text);
    let cap_w = wide("Rusty Task");
    unsafe {
        MessageBoxW(
            owner,
            text_w.as_ptr(),
            cap_w.as_ptr(),
            box_flags(MB_ICONINFORMATION | MB_SETFOREGROUND, topmost),
        );
    }
}

pub fn error(owner: HWND, text: &str, topmost: bool) {
    let text_w = wide(text);
    let cap_w = wide("Rusty Task");
    unsafe {
        MessageBoxW(
            owner,
            text_w.as_ptr(),
            cap_w.as_ptr(),
            box_flags(MB_ICONERROR | MB_SETFOREGROUND, topmost),
        );
    }
}
