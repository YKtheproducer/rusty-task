"""Verify a compiled exe: hidden window, autoplay, self-close, replay parity."""
import ctypes, ctypes.wintypes as w, os, struct, subprocess, time

PORT_EXE = r"C:\Users\Kaganpcc\Projects\rusty-task\target\release\rusty-task.exe"
GOLDEN = r"C:\Users\Kaganpcc\Projects\rusty-task\core\tests\golden\sample1.rec"
COMPILED = os.path.join(os.environ.get("TEMP", r"C:\\Windows\\Temp"), "tt-parity-compiled.exe")
CAPTURE = os.path.join(os.environ.get("TEMP", r"C:\\Windows\\Temp"), "tt-parity-sample_compiled.rec")

subprocess.run(["taskkill", "/F", "/IM", "tinytask-rs.exe"], capture_output=True)
subprocess.run(["taskkill", "/F", "/IM", "compiled_test.exe"], capture_output=True)
time.sleep(0.3)
for f in (COMPILED, CAPTURE):
    if os.path.exists(f):
        os.remove(f)

# compile the original recording into a standalone exe via the CLI
r = subprocess.run([PORT_EXE, "--compile", GOLDEN, COMPILED], capture_output=True, text=True)
print("compile:", r.stdout.strip(), r.stderr.strip())
assert os.path.exists(COMPILED), "compiled exe missing"

# start a headless recorder in parallel
rec = subprocess.Popen([PORT_EXE, "--selftest-record", "6000", CAPTURE])
print("recorder pid:", rec.pid)
time.sleep(1.0)

# run the compiled exe: it should hide its window, autoplay, and exit
compiled = subprocess.Popen([COMPILED])
print("compiled pid:", compiled.pid)
rc = compiled.wait(timeout=60)
print("compiled exit code:", rc)
assert rc == 0, "compiled exe did not exit cleanly"

for _ in range(100):
    if os.path.exists(CAPTURE):
        break
    time.sleep(0.2)
rec.terminate()
print("capture exists:", os.path.exists(CAPTURE))
assert os.path.exists(CAPTURE)


def parse(p):
    d = open(p, "rb").read()
    n = len(d) // 20
    return [struct.unpack_from("<IIIII", d, i * 20) for i in range(n)]


orig = parse(GOLDEN)
new = parse(CAPTURE)
print("original events:", len(orig), "compiled replay:", len(new))


def sig(evs):
    out = []
    for t, a, b, tick, hw in evs:
        if t in (0x100, 0x101):
            out.append((t, a & 0xFF, (a >> 8) & 0xFF))
        else:
            out.append((t, a, b))
    return out


MODS = {0x10, 0x11, 0x12, 0xA0, 0xA1, 0xA2, 0xA3, 0xA4, 0xA5}


def payload(evs):
    out = []
    for t, a, b in sig(evs):
        if t in (0x100, 0x101) and a in MODS:
            break
        out.append((t, a, b))
    return out


def anchored(orig_evs, cap_evs, count):
    """Find the recording's first event inside the capture, then take the
    next `count` events. Survives ambient mouse noise from games."""
    want = payload(orig_evs)
    have = sig(cap_evs)
    for i in range(len(have)):
        if have[i] == want[0]:
            seg = have[i:i + count]
            if len(seg) == count and all(have[i + j] == want[j] for j in range(min(count, len(want)))):
                return seg
    return None


so, sn = payload(orig), payload(new)
anchored_seg = anchored(orig, new, len(so))
print("compared:", len(so), len(sn))
sn2 = anchored_seg if anchored_seg is not None else sn
print("streams identical:", so == sn2)
sn = sn2
if so != sn:
    for i, (a, b) in enumerate(zip(so, sn)):
        if a != b:
            print("first difference at", i, a, b)
            break
else:
    print("COMPILE-TO-EXE PARITY: standalone exe replays the original stream")