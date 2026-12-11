//! Minimal hand-written Win32 FFI (no crates; builds fully offline).

#![allow(non_camel_case_types, dead_code, non_snake_case)]

use std::os::raw::{c_int, c_void};

pub type HWND = *mut c_void;
pub type HDC = *mut c_void;
pub type HINSTANCE = *mut c_void;
pub type HMENU = *mut c_void;
pub type HICON = *mut c_void;
pub type HCURSOR = *mut c_void;
pub type HGDIOBJ = *mut c_void;
pub type HBRUSH = *mut c_void;
pub type HBITMAP = *mut c_void;
pub type HMODULE = *mut c_void;
pub type HANDLE = *mut c_void;
pub type WPARAM = usize;
pub type LPARAM = isize;
pub type LRESULT = isize;
pub type BOOL = i32;
pub type LONG = i32;
pub type DWORD = u32;
pub type UINT = u32;
pub type WORD = u16;
pub type ATOM = u16;
pub type SHORT = i16;

pub const TRUE: BOOL = 1;
pub const FALSE: BOOL = 0;
pub const NULL: usize = 0;
pub const VK_LBUTTON: u32 = 0x01;
pub const VK_RBUTTON: u32 = 0x02;
pub const CREATE_WAITABLE_TIMER_HIGH_RESOLUTION: DWORD = 0x0000_0002;
pub const TIMER_MODIFY_STATE: DWORD = 0x0000_0002;
pub const SYNCHRONIZE: DWORD = 0x0010_0000;
pub const INFINITE: DWORD = 0xFFFF_FFFF;
pub const WAIT_OBJECT_0: DWORD = 0;

pub const WS_OVERLAPPED: u32 = 0x0000_0000;
pub const WS_POPUP: u32 = 0x8000_0000;
pub const WS_CHILD: u32 = 0x4000_0000;
pub const WS_VISIBLE: u32 = 0x1000_0000;
pub const WS_BORDER: u32 = 0x0080_0000;
pub const WS_DLGFRAME: u32 = 0x0040_0000;
pub const WS_SYSMENU: u32 = 0x0008_0000;
pub const WS_CAPTION: u32 = 0x00C0_0000;
pub const WS_CLIPSIBLINGS: u32 = 0x0400_0000;
pub const WS_CLIPCHILDREN: u32 = 0x0200_0000;
pub const WS_THICKFRAME: u32 = 0x0004_0000;
pub const WS_MINIMIZEBOX: u32 = 0x0002_0000;

pub const WS_EX_TOPMOST: u32 = 0x0000_0008;
pub const WS_EX_TOOLWINDOW: u32 = 0x0000_0080;
pub const WS_EX_CONTROLPARENT: u32 = 0x0001_0000;

pub const SW_HIDE: c_int = 0;
pub const SW_SHOW: c_int = 5;
pub const SW_SHOWNA: c_int = 8;
pub const SW_RESTORE: c_int = 9;

pub const HWND_TOP: HWND = 0 as HWND;
pub const HWND_TOPMOST: HWND = -1isize as HWND;
pub const HWND_NOTOPMOST: HWND = -2isize as HWND;

pub const WM_DESTROY: u32 = 0x0002;
pub const WM_PAINT: u32 = 0x000F;
pub const WM_TIMER: u32 = 0x0113;
pub const WM_COMMAND: u32 = 0x0111;
pub const WM_LBUTTONDOWN: u32 = 0x0201;
pub const WM_LBUTTONUP: u32 = 0x0202;
pub const WM_RBUTTONUP: u32 = 0x0205;
pub const WM_NCHITTEST: u32 = 0x0084;
pub const WM_CLOSE: u32 = 0x0010;
pub const WM_SETTEXT: u32 = 0x000C;
pub const WM_GETTEXT: u32 = 0x000D;
pub const WM_GETTEXTLENGTH: u32 = 0x000E;
pub const WM_KEYDOWN: u32 = 0x0100;
pub const WM_SETFOCUS: u32 = 0x0007;
pub const WM_KILLFOCUS: u32 = 0x0008;
pub const WM_GETMINMAXINFO: u32 = 0x0024;
pub const WM_ERASEBKGND: u32 = 0x0014;
pub const WM_MOUSEMOVE: u32 = 0x0200;
pub const WM_MOUSELEAVE: u32 = 0x02A3;
pub const WM_CAPTURECHANGED: u32 = 0x0215;
pub const WM_DPICHANGED: u32 = 0x02E0;
pub const WM_NCLBUTTONDOWN: u32 = 0x00A1;
pub const HTCAPTION: usize = 2;

pub const MB_OK: u32 = 0x0000_0000;
pub const MB_YESNO: u32 = 0x0000_0004;
pub const MB_ICONINFORMATION: u32 = 0x0000_0040;
pub const MB_ICONWARNING: u32 = 0x0000_0030;
pub const MB_ICONERROR: u32 = 0x0000_0010;
pub const MB_DEFBUTTON2: u32 = 0x0000_0100;
pub const WS_EX_CLIENTEDGE: u32 = 0x0000_0200;
pub const MB_SETFOREGROUND: u32 = 0x0001_0000;
pub const MB_TOPMOST: u32 = 0x0004_0000;

pub const IDYES: c_int = 6;
pub const IDNO: c_int = 7;

pub const MF_STRING: u32 = 0x0000_0000;
pub const MF_SEPARATOR: u32 = 0x0000_0800;
pub const MF_CHECKED: u32 = 0x0000_0008;
pub const MF_POPUP: u32 = 0x0000_0010;

pub const TPM_LEFTALIGN: u32 = 0x0000;
pub const TPM_RIGHTBUTTON: u32 = 0x0002;

pub const VK_PAUSE: c_int = 0x13;
pub const VK_SCROLL: c_int = 0x91;

pub const SM_CXSCREEN: c_int = 0;
pub const SM_CYSCREEN: c_int = 1;
pub const SM_XVIRTUALSCREEN: c_int = 76;
pub const SM_YVIRTUALSCREEN: c_int = 77;
pub const SM_CXVIRTUALSCREEN: c_int = 78;
pub const SM_CYVIRTUALSCREEN: c_int = 79;
pub const SM_CXBORDER: c_int = 5;
pub const SM_CYBORDER: c_int = 6;
pub const SM_CXDOUBLECLK: c_int = 36;
pub const SM_CYDOUBLECLK: c_int = 37;

pub const MOUSEEVENTF_MOVE: DWORD = 0x0001;
pub const MOUSEEVENTF_ABSOLUTE: DWORD = 0x8000;
pub const MOUSEEVENTF_VIRTUALDESK: DWORD = 0x4000;
pub const MOUSEEVENTF_LEFTDOWN: DWORD = 0x0002;
pub const MOUSEEVENTF_LEFTUP: DWORD = 0x0004;
pub const MOUSEEVENTF_RIGHTDOWN: DWORD = 0x0008;
pub const MOUSEEVENTF_RIGHTUP: DWORD = 0x0010;

pub const KEYEVENTF_EXTENDEDKEY: DWORD = 0x0001;
pub const KEYEVENTF_KEYUP: DWORD = 0x0002;
pub const KEYEVENTF_UNICODE: DWORD = 0x0004;

pub const INPUT_MOUSE: DWORD = 0;
pub const INPUT_KEYBOARD: DWORD = 1;

pub const GWL_EXSTYLE: c_int = -20;
pub const GWL_STYLE: c_int = -16;

pub const SWP_NOSIZE: u32 = 0x0001;
pub const SWP_NOMOVE: u32 = 0x0002;
pub const SWP_NOZORDER: u32 = 0x0004;
pub const SWP_SHOWWINDOW: u32 = 0x0040;

pub const COLOR_BTNFACE: c_int = 15;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct POINT {
    pub x: LONG,
    pub y: LONG,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct RECT {
    pub left: LONG,
    pub top: LONG,
    pub right: LONG,
    pub bottom: LONG,
}

#[repr(C)]
pub struct MINMAXINFO {
    pub ptReserved: POINT,
    pub ptMaxSize: POINT,
    pub ptMaxPosition: POINT,
    pub ptMinTrackSize: POINT,
    pub ptMaxTrackSize: POINT,
}

#[repr(C)]
pub struct TRACKMOUSEEVENT {
    pub cbSize: DWORD,
    pub dwFlags: DWORD,
    pub hwndTrack: HWND,
    pub dwHoverTime: DWORD,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct MSG {
    pub hwnd: HWND,
    pub message: UINT,
    pub wParam: WPARAM,
    pub lParam: LPARAM,
    pub time: DWORD,
    pub pt: POINT,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct WNDCLASSEXW {
    pub cbSize: UINT,
    pub style: UINT,
    pub lpfnWndProc: WNDPROC,
    pub cbClsExtra: c_int,
    pub cbWndExtra: c_int,
    pub hInstance: HINSTANCE,
    pub hIcon: HICON,
    pub hCursor: HCURSOR,
    pub hbrBackground: HBRUSH,
    pub lpszMenuName: *const u16,
    pub lpszClassName: *const u16,
    pub hIconSm: HICON,
}

pub type WNDPROC = extern "system" fn(HWND, UINT, WPARAM, LPARAM) -> LRESULT;

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct PAINTSTRUCT {
    pub hdc: HDC,
    pub fErase: BOOL,
    pub rcPaint: RECT,
    pub fRestore: BOOL,
    pub fIncUpdate: BOOL,
    pub rgbReserved: [BYTE; 32],
}

pub type BYTE = u8;

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct BITMAP {
    pub bmType: LONG,
    pub bmWidth: LONG,
    pub bmHeight: LONG,
    pub bmWidthBytes: LONG,
    pub bmPlanes: WORD,
    pub bmBitsPixel: WORD,
    pub bmBits: *mut c_void,
}

/// Matches Win32 BITMAPINFOHEADER layout (the ffi names stay stable).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct BITMAPINFOHEADER_FFI {
    pub biSize: DWORD,
    pub biWidth: LONG,
    pub biHeight: LONG,
    pub biPlanes: WORD,
    pub biBitCount: WORD,
    pub biCompression: DWORD,
    pub biSizeImage: DWORD,
    pub biXPelsPerMeter: LONG,
    pub biYPelsPerMeter: LONG,
    pub biClrUsed: DWORD,
    pub biClrImportant: DWORD,
}

pub const IMAGE_BITMAP: UINT = 0;
pub const LR_LOADFROMFILE: UINT = 0x0010;
pub const LR_CREATEDIBSECTION: UINT = 0x2000;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct MOUSEINPUT {
    pub dx: LONG,
    pub dy: LONG,
    pub mouseData: DWORD,
    pub dwFlags: DWORD,
    pub time: DWORD,
    pub dwExtraInfo: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct KEYBDINPUT {
    pub wVk: WORD,
    pub wScan: WORD,
    pub dwFlags: DWORD,
    pub time: DWORD,
    pub dwExtraInfo: usize,
}

#[repr(C)]
pub struct INPUT {
    pub kind: DWORD,
    pub data: InputData,
}

#[repr(C)]
pub union InputData {
    pub mi: MOUSEINPUT,
    pub ki: KEYBDINPUT,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct OPENFILENAMEW {
    pub lStructSize: DWORD,
    pub hwndOwner: HWND,
    pub hInstance: HINSTANCE,
    pub lpstrFilter: *const u16,
    pub lpstrCustomFilter: *mut u16,
    pub nMaxCustFilter: DWORD,
    pub nFilterIndex: DWORD,
    pub lpstrFile: *mut u16,
    pub nMaxFile: DWORD,
    pub lpstrFileTitle: *mut u16,
    pub nMaxFileTitle: DWORD,
    pub lpstrInitialDir: *const u16,
    pub lpstrTitle: *const u16,
    pub Flags: DWORD,
    pub nFileOffset: WORD,
    pub nFileExtension: WORD,
    pub lpstrDefExt: *const u16,
    pub lCustData: usize,
    pub lpfnHook: *const c_void,
    pub lpTemplateName: *const u16,
    pub pvReserved: *const c_void,
    pub dwReserved: DWORD,
    pub FlagsEx: DWORD,
}

pub const OFN_PATHMUSTEXIST: DWORD = 0x0000_0800;
pub const OFN_FILEMUSTEXIST: DWORD = 0x0000_1000;
pub const OFN_OVERWRITEPROMPT: DWORD = 0x0000_0002;
pub const OFN_NOCHANGEDIR: DWORD = 0x0008_0000;
pub const OFN_EXPLORER: DWORD = 0x0008_0000;

#[link(name = "user32")]
#[link(name = "kernel32")]
#[link(name = "gdi32")]
#[link(name = "comdlg32")]
#[link(name = "shell32")]
extern "system" {
    pub fn RegisterClassExW(lpWndClass: *const WNDCLASSEXW) -> ATOM;
    pub fn CreateWindowExW(
        dwExStyle: DWORD,
        lpClassName: *const u16,
        lpWindowName: *const u16,
        dwStyle: DWORD,
        X: c_int,
        Y: c_int,
        nWidth: c_int,
        nHeight: c_int,
        hWndParent: HWND,
        hMenu: HMENU,
        hInstance: HINSTANCE,
        lpParam: *const c_void,
    ) -> HWND;
    pub fn DefWindowProcW(hWnd: HWND, Msg: UINT, wParam: WPARAM, lParam: LPARAM) -> LRESULT;
    pub fn DestroyWindow(hWnd: HWND) -> BOOL;
    pub fn ShowWindow(hWnd: HWND, nCmdShow: c_int) -> BOOL;
    pub fn IsWindowVisible(hWnd: HWND) -> BOOL;
    pub fn IsWindow(hWnd: HWND) -> BOOL;
    pub fn IsIconic(hWnd: HWND) -> BOOL;
    pub fn UpdateWindow(hWnd: HWND) -> BOOL;
    pub fn GetMessageW(lpMsg: *mut MSG, hWnd: HWND, wMsgFilterMin: UINT, wMsgFilterMax: UINT) -> BOOL;
    pub fn TranslateMessage(lpMsg: *const MSG) -> BOOL;
    pub fn DispatchMessageW(lpMsg: *const MSG) -> LRESULT;
    pub fn PostQuitMessage(nExitCode: c_int);
    pub fn GetDlgItem(hDlg: HWND, nIDDlgItem: c_int) -> HWND;
    pub fn PostMessageA(hWnd: HWND, Msg: UINT, wParam: WPARAM, lParam: LPARAM) -> BOOL;
    pub fn SendMessageW(hWnd: HWND, Msg: UINT, wParam: WPARAM, lParam: LPARAM) -> LRESULT;
    pub fn SetTimer(hWnd: HWND, nIDEvent: usize, uElapse: UINT, lpTimerFunc: *const c_void) -> usize;
    pub fn KillTimer(hWnd: HWND, uIDEvent: usize) -> BOOL;
    pub fn GetClientRect(hWnd: HWND, lpRect: *mut RECT) -> BOOL;
    pub fn GetWindowRect(hWnd: HWND, lpRect: *mut RECT) -> BOOL;
    pub fn AdjustWindowRectEx(lpRect: *mut RECT, dwStyle: DWORD, bMenu: BOOL, dwExStyle: DWORD) -> BOOL;
    pub fn AdjustWindowRectExForDpi(lpRect: *mut RECT, dwStyle: DWORD, bMenu: BOOL, dwExStyle: DWORD, dpi: UINT) -> BOOL;
    pub fn GetDpiForWindow(hwnd: HWND) -> UINT;
    pub fn MonitorFromPoint(point: POINT, flags: DWORD) -> HANDLE;
    pub fn LoadCursorW(instance: HINSTANCE, name: *const u16) -> HCURSOR;
    pub fn TrackMouseEvent(event: *mut TRACKMOUSEEVENT) -> BOOL;
    pub fn SetCapture(hwnd: HWND) -> HWND;
    pub fn ReleaseCapture() -> BOOL;
    pub fn ClientToScreen(hwnd: HWND, point: *mut POINT) -> BOOL;
    pub fn InvalidateRect(hWnd: HWND, lpRect: *const RECT, bErase: BOOL) -> BOOL;
    pub fn BeginPaint(hWnd: HWND, lpPaint: *mut PAINTSTRUCT) -> HDC;
    pub fn EndPaint(hWnd: HWND, lpPaint: *const PAINTSTRUCT) -> BOOL;
    pub fn MoveWindow(hWnd: HWND, X: c_int, Y: c_int, nWidth: c_int, nHeight: c_int, bRepaint: BOOL) -> BOOL;
    pub fn SetWindowPos(hWnd: HWND, hWndInsertAfter: HWND, X: c_int, Y: c_int, cx: c_int, cy: c_int, uFlags: u32) -> BOOL;
    pub fn GetWindowLongW(hWnd: HWND, nIndex: c_int) -> LONG;
    pub fn SetWindowLongW(hWnd: HWND, nIndex: c_int, dwNewLong: LONG) -> LONG;
    pub fn SetWindowTextW(hWnd: HWND, lpString: *const u16) -> BOOL;
    pub fn GetWindowTextW(hWnd: HWND, lpString: *mut u16, nMaxCount: c_int) -> c_int;
    pub fn MessageBoxW(hWnd: HWND, lpText: *const u16, lpCaption: *const u16, uType: UINT) -> c_int;
    pub fn GetSystemMetrics(nIndex: c_int) -> c_int;
    pub fn GetDC(hWnd: HWND) -> HDC;
    pub fn ReleaseDC(hWnd: HWND, hDC: HDC) -> c_int;
    pub fn FillRect(hDC: HDC, lprc: *const RECT, hbr: HBRUSH) -> c_int;
    pub fn DrawTextW(hDC: HDC, lpchText: *const u16, cchText: c_int, lprc: *mut RECT, uFormat: UINT) -> c_int;
    pub fn SetBkMode(hDC: HDC, mode: c_int) -> c_int;
    pub fn SetTextColor(hDC: HDC, color: DWORD) -> DWORD;
    pub fn CreateSolidBrush(color: DWORD) -> HBRUSH;
    pub fn DeleteObject(ho: HGDIOBJ) -> BOOL;
    pub fn TextOutW(hDC: HDC, x: c_int, y: c_int, lpString: *const u16, c: c_int) -> BOOL;
    pub fn Ellipse(hDC: HDC, left: c_int, top: c_int, right: c_int, bottom: c_int) -> BOOL;
    pub fn Polygon(hDC: HDC, lpPoints: *const POINT, nCount: c_int) -> BOOL;
    pub fn GetStockObject(i: c_int) -> HGDIOBJ;
    pub fn CreateCompatibleBitmap(hdc: HDC, cx: c_int, cy: c_int) -> HBITMAP;
    pub fn CreateFontW(height: c_int, width: c_int, escapement: c_int, orientation: c_int, weight: c_int, italic: DWORD, underline: DWORD, strikeout: DWORD, charset: DWORD, out_precision: DWORD, clip_precision: DWORD, quality: DWORD, pitch_family: DWORD, face: *const u16) -> HGDIOBJ;
    pub fn GetDIBits(hdc: HDC, hbm: HBITMAP, start: UINT, lines: UINT, lpvBits: *mut c_void, lpbmi: *mut BITMAPINFOHEADER_FFI, usage: UINT) -> c_int;
    pub fn TrackPopupMenu(hMenu: HMENU, uFlags: UINT, x: c_int, y: c_int, nReserved: c_int, hWnd: HWND, prcRect: *const RECT) -> BOOL;
    pub fn CreatePopupMenu() -> HMENU;
    pub fn AppendMenuW(hMenu: HMENU, uFlags: UINT, uIDNewItem: usize, lpNewItem: *const u16) -> BOOL;
    pub fn DestroyMenu(hMenu: HMENU) -> BOOL;
    pub fn GetCursorPos(lpPoint: *mut POINT) -> BOOL;
    pub fn SetCursorPos(X: c_int, Y: c_int) -> BOOL;
    pub fn mouse_event(dwFlags: DWORD, dx: DWORD, dy: DWORD, dwData: DWORD, dwExtraInfo: usize) -> ();
    pub fn keybd_event(bVk: BYTE, bScan: BYTE, dwFlags: DWORD, dwExtraInfo: usize) -> ();
    pub fn GetAsyncKeyState(nVirtKey: c_int) -> SHORT;
    pub fn GetKeyState(nVirtKey: c_int) -> SHORT;
    pub fn MapVirtualKeyW(uCode: UINT, uMapType: UINT) -> UINT;
    pub fn VkKeyScanW(c: u16) -> SHORT;
    pub fn SetKeyboardState(lpKeyState: *const BYTE) -> BOOL;
    pub fn GetDoubleClickTime() -> UINT;
    pub fn GetTickCount() -> DWORD;
    pub fn GetForegroundWindow() -> HWND;
    pub fn GetModuleHandleW(lpModuleName: *const u16) -> HMODULE;
    pub fn GetModuleFileNameW(hModule: HMODULE, lpFilename: *mut u16, nSize: DWORD) -> DWORD;
    pub fn Sleep(dwMilliseconds: DWORD);
    pub fn QueryPerformanceCounter(lpPerformanceCount: *mut i64) -> BOOL;
    pub fn QueryPerformanceFrequency(lpFrequency: *mut i64) -> BOOL;
    pub fn SendInput(cInputs: UINT, pInputs: *const INPUT, cbSize: c_int) -> UINT;
    pub fn SetForegroundWindow(hWnd: HWND) -> BOOL;
    pub fn DestroyCursor(hCursor: HCURSOR) -> BOOL;
    pub fn CreateWaitableTimerExW(lpTimerAttributes: *const c_void, lpTimerName: *const u16, dwFlags: DWORD, dwDesiredAccess: DWORD) -> HANDLE;
    pub fn SetWaitableTimer(hTimer: *mut c_void, lpDueTime: *const i64, lPeriod: LONG, pfnCompletionRoutine: *const c_void, lpArgToCompletionRoutine: *const c_void, fResume: BOOL) -> BOOL;
    pub fn WaitForSingleObject(hHandle: *mut c_void, dwMilliseconds: DWORD) -> DWORD;
    pub fn CloseHandle(hObject: *mut c_void) -> BOOL;
    pub fn GetLastError() -> u32;
    pub fn GetSaveFileNameW(lpofn: *mut OPENFILENAMEW) -> BOOL;
    pub fn GetOpenFileNameW(lpofn: *mut OPENFILENAMEW) -> BOOL;
    pub fn LoadImageW(hInst: HINSTANCE, name: *const u16, kind: UINT, cx: c_int, cy: c_int, fuLoad: UINT) -> HGDIOBJ;
    pub fn GetObjectW(ho: HGDIOBJ, c: c_int, pv: *mut BITMAP) -> c_int;
    pub fn CreateCompatibleDC(hdc: HDC) -> HDC;
    pub fn DeleteDC(hdc: HDC) -> BOOL;
    pub fn SelectObject(hdc: HDC, ho: HGDIOBJ) -> HGDIOBJ;
    pub fn BitBlt(hdc: HDC, x: c_int, y: c_int, cx: c_int, cy: c_int, hdcSrc: HDC, x1: c_int, y1: c_int, rop: DWORD) -> BOOL;
    pub fn StretchBlt(hdc: HDC, x: c_int, y: c_int, cx: c_int, cy: c_int, src: HDC, sx: c_int, sy: c_int, sw: c_int, sh: c_int, rop: DWORD) -> BOOL;
    pub fn CommDlgExtendedError() -> DWORD;
    pub fn ShellExecuteW(hWnd: HWND, lpOperation: *const u16, lpFile: *const u16, lpParameters: *const u16, lpDirectory: *const u16, nShowCmd: c_int) -> HINSTANCE;
}

#[link(name = "dwmapi")]
extern "system" {
    pub fn DwmSetWindowAttribute(hwnd: HWND, attribute: DWORD, value: *const c_void, size: DWORD) -> i32;
}

#[repr(C)]
pub struct GdiplusStartupInput {
    pub version: u32,
    pub debug_callback: *const c_void,
    pub suppress_background_thread: BOOL,
    pub suppress_external_codecs: BOOL,
}

#[link(name = "gdiplus")]
extern "system" {
    pub fn GdiplusStartup(token: *mut usize, input: *const GdiplusStartupInput, output: *mut c_void) -> i32;
    pub fn GdiplusShutdown(token: usize);
    pub fn GdipCreateFromHDC(hdc: HDC, graphics: *mut HANDLE) -> i32;
    pub fn GdipDeleteGraphics(graphics: HANDLE) -> i32;
    pub fn GdipSetSmoothingMode(graphics: HANDLE, mode: i32) -> i32;
    pub fn GdipCreateSolidFill(color: u32, brush: *mut HANDLE) -> i32;
    pub fn GdipDeleteBrush(brush: HANDLE) -> i32;
    pub fn GdipFillEllipseI(graphics: HANDLE, brush: HANDLE, x: i32, y: i32, w: i32, h: i32) -> i32;
    pub fn GdipFillPolygonI(graphics: HANDLE, brush: HANDLE, points: *const POINT, count: i32, mode: i32) -> i32;
    pub fn GdipCreatePath(mode: i32, path: *mut HANDLE) -> i32;
    pub fn GdipDeletePath(path: HANDLE) -> i32;
    pub fn GdipAddPathArcI(path: HANDLE, x: i32, y: i32, w: i32, h: i32, start: f32, sweep: f32) -> i32;
    pub fn GdipClosePathFigure(path: HANDLE) -> i32;
    pub fn GdipFillPath(graphics: HANDLE, brush: HANDLE, path: HANDLE) -> i32;
    pub fn GdipCreatePen1(color: u32, width: f32, unit: i32, pen: *mut HANDLE) -> i32;
    pub fn GdipDeletePen(pen: HANDLE) -> i32;
    pub fn GdipSetPenStartCap(pen: HANDLE, cap: i32) -> i32;
    pub fn GdipSetPenEndCap(pen: HANDLE, cap: i32) -> i32;
    pub fn GdipSetPenLineJoin(pen: HANDLE, join: i32) -> i32;
    pub fn GdipDrawLinesI(graphics: HANDLE, pen: HANDLE, points: *const POINT, count: i32) -> i32;
}

pub const DT_CENTER: UINT = 0x0000_0021;
pub const DT_VCENTER: UINT = 0x0000_0004;
pub const DT_SINGLELINE: UINT = 0x0000_0020;
pub const DT_END_ELLIPSIS: UINT = 0x0000_8000;
pub const DT_NOPREFIX: UINT = 0x0000_0800;
pub const TRANSPARENT: c_int = 1;
pub const WHITE_BRUSH: c_int = 0;

#[inline]
pub fn rgb(r: u8, g: u8, b: u8) -> DWORD {
    (r as DWORD) | ((g as DWORD) << 8) | ((b as DWORD) << 16)
}
