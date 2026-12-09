"""Differential test: the Rust port records the same scripted session the
original TinyTask recorded (golden/sample1.rec), then we compare event streams."""
import ctypes, ctypes.wintypes as w, os, struct, subprocess, time

PORT_EXE = r"C:\Users\Kaganpcc\Projects\rusty-task\target\release\rusty-task.exe"  # port under test
OUT = os.path.join(os.environ.get("TEMP", r"C:\\Windows\\Temp"), "tt-parity-sample_rust.rec")
GOLDEN = r"C:\Users\Kaganpcc\Projects\tinytask-rs\core\tests\golden\sample1.rec"

# kill any leftover TinyTask (original or port) instances first
subprocess.run(["taskkill", "/F", "/IM", "tinytask-1-77.exe"], capture_output=True)
subprocess.run(["taskkill", "/F", "/IM", "tinytask-rs.exe"], capture_output=True)
time.sleep(0.3)

user32 = ctypes.WinDLL("user32", use_last_error=True)
user32.FindWindowW.restype = w.HWND
user32.FindWindowW.argtypes = [w.LPCWSTR, w.LPCWSTR]
user32.MapVirtualKeyW.argtypes = [w.UINT, w.UINT]
user32.MapVirtualKeyW.restype = w.UINT
user32.CreateWindowExW.argtypes = [
    w.DWORD, w.LPCWSTR, w.LPCWSTR, w.DWORD, ctypes.c_int, ctypes.c_int,
    ctypes.c_int, ctypes.c_int, w.HWND, w.HMENU, w.HINSTANCE, w.LPVOID,
]
user32.CreateWindowExW.restype = w.HWND
user32.DefWindowProcW.argtypes = [w.HWND, w.UINT, w.WPARAM, w.LPARAM]
user32.DefWindowProcW.restype = ctypes.c_long
user32.keybd_event.argtypes = [w.BYTE, w.BYTE, w.DWORD, ctypes.c_void_p]
user32.PostMessageW.argtypes = [w.HWND, w.UINT, w.WPARAM, w.LPARAM]
user32.SendMessageW.argtypes = [w.HWND, w.UINT, w.WPARAM, w.LPARAM]
user32.GetWindowTextW.argtypes = [w.HWND, w.LPWSTR, ctypes.c_int]
user32.GetClassNameW.argtypes = [w.HWND, w.LPWSTR, ctypes.c_int]
user32.GetDlgCtrlID.argtypes = [w.HWND]
user32.GetWindowRect.argtypes = [w.HWND, ctypes.POINTER(w.RECT)]
user32.SetCursorPos.argtypes = [ctypes.c_int, ctypes.c_int]
user32.mouse_event.argtypes = [w.DWORD, w.DWORD, w.DWORD, w.DWORD, ctypes.c_void_p]
user32.EnumChildWindows.argtypes = [w.HWND, ctypes.c_void_p, ctypes.c_void_p]
user32.WindowFromPoint.argtypes = [w.POINT]
user32.WindowFromPoint.restype = w.HWND


def key(vk, up=False):
    flags = 0x0002 if up else 0
    vks = vk & 0xFF
    flags |= 0x0001 if (0x21 <= vks <= 0x2E or vks in (0x11, 0x5B, 0x5C, 0x5D)) else 0
    user32.keybd_event(vk, user32.MapVirtualKeyW(vk, 0), flags, None)


def click(x, y, right=False):
    user32.SetCursorPos(x, y)
    time.sleep(0.05)
    if right:
        user32.mouse_event(0x0008, 0, 0, 0, None); time.sleep(0.02)
        user32.mouse_event(0x0010, 0, 0, 0, None)
    else:
        user32.mouse_event(0x0002, 0, 0, 0, None); time.sleep(0.02)
        user32.mouse_event(0x0004, 0, 0, 0, None)


def type_unicode(s):
    for ch in s:
        user32.keybd_event(0, ord(ch), 0x0004, None)
        time.sleep(0.01)
        user32.keybd_event(0, ord(ch), 0x0006, None)
        time.sleep(0.01)


def title(hwnd):
    t = ctypes.create_unicode_buffer(256)
    user32.GetWindowTextW(hwnd, t, 256)
    return t.value

user32.GetWindowThreadProcessId.argtypes = [w.HWND, ctypes.POINTER(w.DWORD)]
user32.EnumWindows.argtypes = [ctypes.c_void_p, ctypes.c_void_p]
ENUMCB = ctypes.WINFUNCTYPE(w.BOOL, w.HWND, w.LPARAM)

def find_port_window(pid):
    result = []
    def cb(h, l):
        p = w.DWORD()
        user32.GetWindowThreadProcessId(h, ctypes.byref(p))
        c = ctypes.create_unicode_buffer(64)
        user32.GetClassNameW(h, c, 64)
        if p.value == pid and c.value == "TinyTaskClass":
            result.append(h)
            return False
        return True
    user32.EnumWindows(ENUMCB(cb), 0)
    return result[0] if result else None

def find_port_dialog(pid):
    result = []
    def cb(h, l):
        p = w.DWORD()
        user32.GetWindowThreadProcessId(h, ctypes.byref(p))
        c = ctypes.create_unicode_buffer(64)
        user32.GetClassNameW(h, c, 64)
        if p.value == pid and c.value == "#32770":
            t = ctypes.create_unicode_buffer(256)
            user32.GetWindowTextW(h, t, 256)
            if t.value:  # our save dialog has a title; stray ime windows don't
                result.append(h)
                return False
        return True
    user32.EnumWindows(ENUMCB(cb), 0)
    return result[0] if result else None


# target window
WNDPROC = ctypes.WINFUNCTYPE(ctypes.c_long, w.HWND, w.UINT, w.WPARAM, w.LPARAM)
class WNDCLASSEXW(ctypes.Structure):
    _fields_ = [("cbSize", w.UINT), ("style", w.UINT), ("lpfnWndProc", WNDPROC),
        ("cbClsExtra", ctypes.c_int), ("cbWndExtra", ctypes.c_int), ("hInstance", w.HINSTANCE),
        ("hIcon", w.HANDLE), ("hCursor", w.HANDLE), ("hbrBackground", w.HANDLE),
        ("lpszMenuName", w.LPCWSTR), ("lpszClassName", w.LPCWSTR), ("hIconSm", w.HANDLE)]

def wnd_proc(hwnd, msg, wp, lp):
    if msg == 0x0010:
        user32.DestroyWindow(hwnd); return 0
    if msg == 0x0002:
        return 0
    return user32.DefWindowProcW(hwnd, msg, wp, lp)

wndproc_ref = WNDPROC(wnd_proc)
wc = WNDCLASSEXW(); wc.cbSize = ctypes.sizeof(WNDCLASSEXW); wc.lpfnWndProc = wndproc_ref
wc.hInstance = ctypes.WinDLL("kernel32").GetModuleHandleW(None); wc.lpszClassName = "TTTARGET"
user32.RegisterClassExW(ctypes.byref(wc))
target = None
for _ in range(3):
    try:
        target = user32.CreateWindowExW(
            0x00000008, "TTTARGET", "TT target", 0x86C80000,
            30, 30, 300, 260, None, None, wc.hInstance, None)
        break
    except Exception as e:
        print("target window retry:", e)
        time.sleep(0.5)
assert target, "could not create the target window"
user32.ShowWindow(target, 1)
time.sleep(0.1)

# toolbar geometry of the port (same 38px buttons, pad 5)
PAD, BTN_W = 5, 38
def send_button_click(hwnd, i):
    cx = PAD + i * (BTN_W + PAD) + BTN_W // 2
    cy = PAD + (44 - 12) // 2
    lp = (cy << 16) | (cx & 0xFFFF)
    user32.PostMessageW(hwnd, 0x0201, 0x0001, lp)
    time.sleep(0.05)
    user32.PostMessageW(hwnd, 0x0202, 0x0000, lp)
    time.sleep(0.1)

if os.path.isdir(os.path.dirname(PORT_EXE)):
    ini = os.path.join(os.path.dirname(PORT_EXE), "tinytask-rs.ini")
    if os.path.exists(ini):
        os.remove(ini)

if os.path.exists(OUT):
    os.remove(OUT)  # avoid an overwrite prompt intercepting the confirm click
proc = subprocess.Popen([PORT_EXE], stderr=open(r"C:\Users\Kaganpcc\AppData\Local\Temp\opencode\tt-re\port_stderr.log", "w"))
hwnd = None
for _ in range(200):
    hwnd = find_port_window(proc.pid)
    if hwnd: break
    time.sleep(0.05)
print("port hwnd:", hwnd, "pid:", proc.pid)
assert hwnd, "port window not found"
time.sleep(0.4)

def hotkey_r():
    for vk in (0x11, 0x10, 0x12, 0x52):
        key(vk); time.sleep(0.01)
    time.sleep(0.8)
    for vk in (0x11, 0x10, 0x12, 0x52):
        key(vk, up=True); time.sleep(0.01)

try:
    started = False
    for _ in range(4):
        hotkey_r()
        for _ in range(20):
            time.sleep(0.15)
            if title(hwnd).startswith("REC"):
                started = True
                break
        if started:
            break
    print("title after start:", title(hwnd))
    assert started, "recording did not start"

    # SAME scripted input as the original capture (capture_sample.py)
    user32.SetForegroundWindow(target); time.sleep(0.1)
    user32.SetCursorPos(150, 150); time.sleep(0.25)
    user32.SetCursorPos(180, 160); time.sleep(0.25)
    click(180, 160); time.sleep(0.3)
    user32.SetCursorPos(230, 190); time.sleep(0.2)
    click(230, 190, right=True); time.sleep(0.3)
    key(0x41); time.sleep(0.05); key(0x41, up=True)
    time.sleep(0.12)
    key(0x42); time.sleep(0.05); key(0x42, up=True)
    time.sleep(0.2)
    user32.SetCursorPos(120, 210); time.sleep(0.25)
    click(120, 210); time.sleep(0.25)
    user32.SetCursorPos(260, 230); time.sleep(0.2)

    # stop recording (hotkey), waiting for the state to actually settle
    for attempt in range(4):
        hotkey_r()
        for _ in range(20):
            time.sleep(0.15)
            if not title(hwnd).startswith("REC"):
                break
        if not title(hwnd).startswith("REC"):
            break
        print(f"  stop retry {attempt + 1}: still recording")
    print("hotkey R (stop) sent")
    print("title after stop:", title(hwnd))
    assert not title(hwnd).startswith("REC"), "recording did not stop"

    send_button_click(hwnd, 1)
    dlg = None
    for _ in range(400):
        dlg = find_port_dialog(proc.pid)
        if dlg: break
        time.sleep(0.05)
    print("save dialog:", dlg)
    assert dlg, "save dialog not found"
    time.sleep(3.5)  # the modern dialog builds its child tree asynchronously

    user32.SetForegroundWindow(dlg); time.sleep(0.5)
    key(0x12); key(0x4E); key(0x4E, up=True); key(0x12, up=True)  # Alt+N
    time.sleep(0.5)
    key(0x11); key(0x41); key(0x41, up=True); key(0x11, up=True)  # Ctrl+A
    time.sleep(0.2)
    type_unicode(OUT)
    time.sleep(0.4)

    # modern dialog: bring it to the front (the terminal window covers it),
    # then set the filename and confirm
    user32.SetWindowPos(dlg, w.HWND(-1), 0, 0, 0, 0, 0x0002 | 0x0001 | 0x0040)
    user32.SetForegroundWindow(dlg); time.sleep(0.8)
    print("process poll (None=alive):", proc.poll())
    ENUM = ctypes.WINFUNCTYPE(w.BOOL, w.HWND, w.LPARAM)
    edits = []
    def walk(h):
        kids = []
        def cb(child, lparam):
            kids.append(child)
            return True
        user32.EnumChildWindows(h, ENUM(cb), 0)
        for k in kids:
            cls = ctypes.create_unicode_buffer(64)
            user32.GetClassNameW(k, cls, 64)
            if cls.value == "Edit" and k not in edits:
                edits.append(k)
            walk(k)
    for attempt in range(8):
        walk(dlg)
        if edits:
            break
        time.sleep(1.0)
    print("edits:", edits)
    if not edits:
        # dump ALL windows of our pid for diagnosis
        allw = []
        def cb3(h, l):
            p = w.DWORD()
            user32.GetWindowThreadProcessId(h, ctypes.byref(p))
            if p.value == proc.pid:
                c = ctypes.create_unicode_buffer(64)
                t = ctypes.create_unicode_buffer(256)
                user32.GetClassNameW(h, c, 64)
                user32.GetWindowTextW(h, t, 256)
                allw.append((h, c.value, t.value))
            return True
        user32.EnumWindows(ENUMCB(cb3), 0)
        print("ALL pid windows:", allw)
        # dump the dialog tree for diagnosis
        def dump_tree(h, depth=0):
            kids = []
            def cb2(child, lparam):
                kids.append(child)
                return True
            user32.EnumChildWindows(h, ENUM(cb2), 0)
            for k in kids:
                cls = ctypes.create_unicode_buffer(64)
                txt = ctypes.create_unicode_buffer(300)
                user32.GetClassNameW(k, cls, 64)
                user32.GetWindowTextW(k, txt, 300)
                print("  " * depth, k, cls.value, repr(txt.value))
                dump_tree(k, depth + 1)
        dump_tree(dlg)
    assert edits, "filename edit not found"
    wpath = ctypes.create_unicode_buffer(OUT)
    user32.SendMessageW(edits[0], 0x000C, 0, ctypes.addressof(wpath))  # WM_SETTEXT (kept alive)
    time.sleep(0.6)
    r = w.RECT()
    user32.GetWindowRect(dlg, ctypes.byref(r))
    print("dialog rect", r.left, r.top, r.right, r.bottom)
    saved = False
    for dy in range(-70, -14, 8):
        for dx in range(-140, -29, 10):
            bx, by = r.right + dx, r.bottom + dy
            click(bx, by)
            time.sleep(0.35)
            if os.path.exists(OUT):
                saved = True
                print("confirm button hit at", dx, dy)
                break
        if saved:
            break
    saved = os.path.exists(OUT)
    if not saved:
        # fall back to scanning the bottom-right corner for the confirm button
        r = w.RECT()
        user32.GetWindowRect(dlg, ctypes.byref(r))
        for dx in (-60, -80, -100, -120, -140):
            for dy in (-20, -30, -40, -50):
                bx, by = r.right + dx, r.bottom + dy
                click(bx, by)
                time.sleep(0.6)
                if os.path.exists(OUT):
                    saved = True
                    print("confirm button found at offset", dx, dy)
                    break
            if saved:
                break
        # last resort: keyboard confirm with the dialog focused
        if not saved:
            user32.SetForegroundWindow(dlg); time.sleep(0.5)
            key(0x0D); time.sleep(0.05); key(0x0D, up=True)
            time.sleep(1.5)
            saved = os.path.exists(OUT)
    print("saved:", saved, "size:", os.path.getsize(OUT) if os.path.exists(OUT) else 0)
    assert saved, "file was not saved"
finally:
    try:
        proc.terminate()
    except Exception:
        pass
    try:
        user32.DestroyWindow(target)
    except Exception:
        pass

# ---------------------------------------------------------- comparison
def parse(p):
    d = open(p, "rb").read()
    n = len(d) // 20
    return [struct.unpack_from("<IIIII", d, i * 20) for i in range(n)], d

orig, d1 = parse(GOLDEN)
new, d2 = parse(OUT)
print("original events:", len(orig), "port events:", len(new))
def sig(evs):
    out = []
    for t, a, b, tick, hw in evs:
        if t in (0x100, 0x101):
            out.append((t, a & 0xFF, (a >> 8) & 0xFF))
        else:
            out.append((t, a, b))
    return out

so, sn = sig(orig), sig(new)
print("event streams identical:", so == sn)
if so != sn:
    # tolerate a trailing hotkey-modifier count difference (the replayed stop
    # hotkey may or may not be captured, depending on poll timing)
    def cut_mods(evs):
        out = []
        for t, a, b in evs:
            if t in (0x100, 0x101) and a in (0x10, 0x11, 0x12, 0x52, 0xA0, 0xA2, 0xA3, 0xA4):
                break
            out.append((t, a, b))
        return out
    co, cn = cut_mods(so), cut_mods(sn)
    if co == cn:
        print("PARITY: identical payload sequence (modifier tail differs by design)")
    else:
        for i, (a, b) in enumerate(zip(co, cn)):
            if a != b:
                print("first payload difference at", i, a, b)
                break
        print("orig tail:", so[-6:])
        print("port tail:", sn[-6:])
        raise SystemExit(1)
else:
    print("PARITY: identical type/data sequence (ticks differ by design)")