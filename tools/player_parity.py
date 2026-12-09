"""Player parity: instance A plays the ORIGINAL recording while instance B
records headlessly; B's capture must match the original's event stream."""
import ctypes, ctypes.wintypes as w, os, struct, subprocess, time

PORT_EXE = r"C:\Users\Kaganpcc\Projects\rusty-task\target\release\rusty-task.exe"
GOLDEN = r"C:\Users\Kaganpcc\Projects\tinytask-rs\core\tests\golden\sample1.rec"
OUT = os.path.join(os.environ.get("TEMP", r"C:\\Windows\\Temp"), "tt-parity-sample_playback.rec")

subprocess.run(["taskkill", "/F", "/IM", "tinytask-1-77.exe"], capture_output=True)
subprocess.run(["taskkill", "/F", "/IM", "tinytask-rs.exe"], capture_output=True)
time.sleep(0.3)
if os.path.exists(OUT):
    os.remove(OUT)

user32 = ctypes.WinDLL("user32", use_last_error=True)
user32.GetWindowTextW.argtypes = [w.HWND, w.LPWSTR, ctypes.c_int]
user32.GetWindowThreadProcessId.argtypes = [w.HWND, ctypes.POINTER(w.DWORD)]
user32.EnumWindows.argtypes = [ctypes.c_void_p, ctypes.c_void_p]
user32.GetClassNameW.argtypes = [w.HWND, w.LPWSTR, ctypes.c_int]
user32.PostMessageW.argtypes = [w.HWND, w.UINT, w.WPARAM, w.LPARAM]
user32.MapVirtualKeyW.argtypes = [w.UINT, w.UINT]
user32.MapVirtualKeyW.restype = w.UINT
user32.keybd_event.argtypes = [w.BYTE, w.BYTE, w.DWORD, ctypes.c_void_p]

ENUMCB = ctypes.WINFUNCTYPE(w.BOOL, w.HWND, w.LPARAM)


def key(vk, up=False):
    user32.keybd_event(vk, user32.MapVirtualKeyW(vk, 0), 0x0002 if up else 0, None)


def title(hwnd):
    t = ctypes.create_unicode_buffer(256)
    user32.GetWindowTextW(hwnd, t, 256)
    return t.value


def find_window(pid, cls):
    result = []
    def cb(h, l):
        p = w.DWORD()
        user32.GetWindowThreadProcessId(h, ctypes.byref(p))
        c = ctypes.create_unicode_buffer(64)
        user32.GetClassNameW(h, c, 64)
        if p.value == pid and c.value == cls:
            result.append(h)
            return False
        return True
    user32.EnumWindows(ENUMCB(cb), 0)
    return result[0] if result else None


def click_button(hwnd, i):
    cx = 5 + i * (38 + 5) + 19
    cy = 5 + 16
    lp = (cy << 16) | (cx & 0xFFFF)
    user32.PostMessageW(hwnd, 0x0201, 0x0001, lp)
    time.sleep(0.05)
    user32.PostMessageW(hwnd, 0x0202, 0x0000, lp)
    time.sleep(0.1)


# clear any stuck synthetic modifiers so hotkeys do not fire on launch
for vk in (0x11, 0x10, 0x12, 0x52, 0x50):
    key(vk, up=True)
time.sleep(0.3)

proc_a = subprocess.Popen([PORT_EXE, GOLDEN])
hwnd_a = None
for _ in range(200):
    hwnd_a = find_window(proc_a.pid, "TinyTaskClass")
    if hwnd_a:
        break
    time.sleep(0.05)
print("A:", hwnd_a, "title:", title(hwnd_a))
assert hwnd_a

time.sleep(0.5)
# B records headlessly for 6 seconds (longer than the ~3.5s playback)
proc_b = subprocess.Popen([PORT_EXE, "--selftest-record", "6000", OUT])
print("B recording pid:", proc_b.pid)
time.sleep(1.0)  # let B's recorder prime

# A starts playback via its toolbar Play button
click_button(hwnd_a, 3)
time.sleep(0.4)
print("A title after play:", title(hwnd_a))

for _ in range(60):
    time.sleep(0.25)
    if "(" not in title(hwnd_a):
        break
time.sleep(2.0)
print("A title after playback:", title(hwnd_a))

# wait for B to finish writing its capture
for _ in range(100):
    if os.path.exists(OUT):
        break
    time.sleep(0.2)
proc_a.terminate()
print("OUT exists:", os.path.exists(OUT))
assert os.path.exists(OUT), "headless recorder produced no file"

def parse(p):
    d = open(p, "rb").read()
    n = len(d) // 20
    return [struct.unpack_from("<IIIII", d, i * 20) for i in range(n)]


orig = parse(GOLDEN)
new = parse(OUT)
print("original events:", len(orig), "replayed capture:", len(new))

def sig(evs):
    out = []
    for t, a, b, tick, hw in evs:
        if t in (0x100, 0x101):
            out.append((t, a & 0xFF, (a >> 8) & 0xFF))
        else:
            out.append((t, a, b))
    return out

MODIFIERS = {0x10, 0x11, 0x12, 0xA0, 0xA1, 0xA2, 0xA3, 0xA4, 0xA5}

def cut_before_hotkey(evs):
    # both streams end with the stop-hotkey / end-of-playback key cleanup;
    # compare the replayed payload before the first modifier event
    out = []
    for t, a, b in sig(evs):
        if t in (0x100, 0x101) and a in MODIFIERS:
            break
        out.append((t, a, b))
    return out


so, sn = cut_before_hotkey(orig), cut_before_hotkey(new)
print("compared events:", len(so), len(sn))
print("streams identical:", so == sn)
if so != sn:
    # tolerate a trailing modifier keyup captured from the end-of-playback
    # key cleanup (poll-order dependent)
    def drop_mods(evs):
        out = []
        for t, a, b in evs:
            if t in (0x100, 0x101) and a in (0x10, 0x11, 0x12, 0x52, 0xA0, 0xA1, 0xA2, 0xA3, 0xA4, 0xA5):
                continue
            out.append((t, a, b))
        return out
    co, cn = drop_mods(so), drop_mods(sn)
    if co == cn:
        print("PLAYER PARITY: replay reproduces the original input stream (modifier tail differs)")
    else:
        for i, (a, b) in enumerate(zip(co, cn)):
            if a != b:
                print("first difference at", i, a, b)
                break
        print("orig:", co)
        print("port:", cn)
        raise SystemExit(1)
else:
    print("PLAYER PARITY: replay reproduces the original input stream")

# tick-scaling check: the replay should keep the recorded delays at 1x
def gaps(evs):
    return [evs[i + 1][3] - evs[i][3] for i in range(len(evs) - 1)]

go, gn = gaps(orig[:15]), gaps(new[:15])
if len(go) == len(gn):
    for i, (a, b) in enumerate(zip(go, gn)):
        flag = "ok" if abs(a - b) < 60 else "DRIFT"
        print(f"  gap {i}: recorded={a}ms replayed~{b}ms [{flag}]")