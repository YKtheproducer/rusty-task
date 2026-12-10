"""Shared validation, Win32 test receiver, and process ownership for live checks."""

import argparse
from contextlib import ExitStack
import ctypes as c
from ctypes import wintypes as w
from itertools import zip_longest
import os
from pathlib import Path
import shutil
import struct
import subprocess
import sys
import tempfile
import time

ROOT = Path(__file__).resolve().parent.parent
DEFAULT_PORT = ROOT / "target" / "release" / "rusty-task.exe"
DEFAULT_GOLDEN = ROOT / "core" / "tests" / "golden" / "sample1.rec"
RECORD = struct.Struct("<IIIII")
MOVE, LEFT_DOWN, LEFT_UP, RIGHT_DOWN, RIGHT_UP = 0x200, 0x201, 0x202, 0x204, 0x205
KEY_DOWN, KEY_UP = 0x100, 0x101
SKIP = 2
GOLDEN_STOP_SHORTCUT = (
    (KEY_DOWN, 0x1D11, 0x1D),
    (KEY_DOWN, 0x2A10, 0x2A),
    (KEY_DOWN, 0x3812, 0x38),
    (KEY_DOWN, 0x1352, 0x13),
)


class CheckUnavailable(Exception):
    pass


def add_options(parser):
    parser.add_argument("--port", default=DEFAULT_PORT, type=Path, help="release executable")
    parser.add_argument("--golden", default=DEFAULT_GOLDEN, type=Path, help="input .rec for replay")
    parser.add_argument("--artifact-dir", type=Path, help="keep a unique artifacts folder here")
    parser.add_argument("--max-gap-drift-ms", type=int, default=60, help="maximum per-gap and total-duration drift")
    return parser


def prerequisites(options):
    if os.name != "nt":
        raise CheckUnavailable("a Windows input desktop is required")
    if not options.port.is_file():
        raise CheckUnavailable(f"port executable missing: {options.port}")
    if not options.golden.is_file():
        raise CheckUnavailable(f"golden recording missing: {options.golden}")


def read_recording(path):
    data = path.read_bytes()
    if not data or len(data) % RECORD.size:
        raise RuntimeError(f"{path}: malformed .rec length {len(data)}")
    return list(RECORD.iter_unpack(data))


def write_recording(path, events):
    path.write_bytes(b"".join(RECORD.pack(*event) for event in events))


def signature(events):
    return [event[:3] for event in events]


def require_events(expected, actual):
    if not expected:
        raise RuntimeError("comparison has no expected events")
    for index, (want, got) in enumerate(zip_longest(expected, actual)):
        if want != got:
            raise RuntimeError(
                f"event {index}: expected {want}, got {got} "
                f"({len(expected)} expected, {len(actual)} captured)"
            )
    print(f"Verified {len(expected)} events in order")


def require_timing(expected, actual, tolerance):
    def gaps(events):
        return [b[3] - a[3] for a, b in zip(events, events[1:])]

    drift = [abs(a - b) for a, b in zip(gaps(expected), gaps(actual), strict=True)]
    largest = max(drift, default=0)
    if largest > tolerance:
        index = drift.index(largest)
        raise RuntimeError(f"gap {index} drifted {largest} ms (limit {tolerance} ms)")
    elapsed_drift = abs((actual[-1][3] - actual[0][3]) - (expected[-1][3] - expected[0][3]))
    if elapsed_drift > tolerance:
        raise RuntimeError(f"total duration drifted {elapsed_drift} ms (limit {tolerance} ms)")
    print(f"Largest gap drift: {largest} ms, total drift: {elapsed_drift} ms (limit {tolerance} ms)")


def replay_input(options, directory):
    events = read_recording(options.golden)
    if options.golden.resolve() == DEFAULT_GOLDEN.resolve():
        # This shipped historical fixture ends with the four recording-stop
        # downs. Validate that exact suffix before removing it from the input.
        if tuple(signature(events[-4:])) != GOLDEN_STOP_SHORTCUT:
            raise RuntimeError("the golden recording's expected stop shortcut changed")
        events = events[:-4]
    if len(events) < 2:
        raise RuntimeError("the replay fixture must contain at least two events")
    if any(b[3] < a[3] for a, b in zip(events, events[1:])):
        raise RuntimeError("the replay fixture must have monotonic timestamps")
    path = directory / "input.rec"
    write_recording(path, events)
    return path, events


def winapi(library, name, result, *arguments):
    function = getattr(library, name)
    function.restype = result
    function.argtypes = arguments
    return function


class Receiver:
    """Topmost test window covering every coordinate the fixture can click."""

    def __init__(self, points):
        self.points = points
        self.user32 = c.WinDLL("user32", use_last_error=True)
        # Match the port's physical, per-monitor coordinate space.
        awareness = winapi(self.user32, "SetProcessDpiAwarenessContext", w.BOOL, w.HANDLE)
        awareness(w.HANDLE(-4))  # DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2
        self.window_at = winapi(self.user32, "WindowFromPoint", w.HWND, w.POINT)
        self.get_ancestor = winapi(self.user32, "GetAncestor", w.HWND, w.HWND, w.UINT)
        self.foreground = winapi(self.user32, "GetForegroundWindow", w.HWND)
        self.activate = winapi(self.user32, "SetForegroundWindow", w.BOOL, w.HWND)
        self.set_cursor = winapi(self.user32, "SetCursorPos", w.BOOL, c.c_int, c.c_int)
        self.get_cursor = winapi(self.user32, "GetCursorPos", w.BOOL, c.POINTER(w.POINT))
        self.set_window = winapi(
            self.user32, "SetWindowPos", w.BOOL, w.HWND, w.HWND,
            c.c_int, c.c_int, c.c_int, c.c_int, w.UINT,
        )
        self.post = winapi(self.user32, "PostMessageW", w.BOOL, w.HWND, w.UINT, w.WPARAM, w.LPARAM)
        self.is_visible = winapi(self.user32, "IsWindowVisible", w.BOOL, w.HWND)
        self.cursor = w.POINT()
        if not self.get_cursor(c.byref(self.cursor)):
            raise CheckUnavailable("cannot read the Windows input desktop cursor")
        self.previous = self.foreground()
        try:
            import tkinter as tk
        except ImportError as error:
            raise CheckUnavailable("Python tkinter is required for the isolated input window") from error
        try:
            self.root = tk.Tk()
        except tk.TclError as error:
            raise CheckUnavailable(f"cannot create an input window: {error}") from error
        self.root.title("Rusty Task parity input window")
        self.root.attributes("-topmost", True)
        self.root.update()
        self.hwnd = self.get_ancestor(self.root.winfo_id(), 2)
        xs, ys = zip(*points)
        if not self.set_window(
            self.hwnd, w.HWND(-1), min(xs) - 40, min(ys) - 80,
            max(xs) - min(xs) + 80, max(ys) - min(ys) + 120, 0x0040,
        ):
            self.root.destroy()
            raise CheckUnavailable("cannot place the isolated input window")

    def __enter__(self):
        try:
            self.focus()
        except BaseException:
            self.root.destroy()
            raise
        return self

    def __exit__(self, *args):
        if self.foreground() == self.hwnd:
            self.set_cursor(self.cursor.x, self.cursor.y)
            if self.previous:
                self.activate(self.previous)
        self.root.destroy()

    def update(self):
        self.root.update()

    def focus(self):
        self.root.focus_force()
        self.activate(self.hwnd)
        try:
            self.wait_for(lambda: self.foreground() == self.hwnd, 2, "input window focus")
            self.guard()
        except RuntimeError as error:
            raise CheckUnavailable(str(error)) from error

    def guard(self):
        if self.foreground() != self.hwnd:
            raise RuntimeError("the isolated parity input window lost foreground focus")
        for point in self.points:
            hwnd = self.window_at(w.POINT(*point))
            if hwnd is None or self.get_ancestor(hwnd, 2) != self.hwnd:
                raise RuntimeError(f"the parity input window does not cover {point}")

    def wait_for(self, predicate, timeout, description, watch=None, guarded=False):
        deadline = time.monotonic() + timeout
        while True:
            self.update()
            if guarded:
                self.guard()
            result = predicate()
            if result:
                return result
            if watch is not None and watch.poll() is not None:
                raise RuntimeError(f"process exited with {watch.returncode} waiting for {description}")
            if time.monotonic() >= deadline:
                raise RuntimeError(f"timed out waiting for {description}")
            time.sleep(0.01)

    def settle(self, seconds):
        end = time.monotonic() + seconds
        self.wait_for(lambda: time.monotonic() >= end, seconds + 1, "input settling", guarded=True)

    def move(self, point):
        self.guard()
        if not self.set_cursor(*point):
            raise c.WinError(c.get_last_error())


def points_in(events):
    return [tuple(c.c_int32(value).value for value in event[1:3])
            for event in events if event[0] in (MOVE, LEFT_DOWN, LEFT_UP, RIGHT_DOWN, RIGHT_UP)]


def process_window(receiver, pid):
    user32 = receiver.user32
    callback_type = c.WINFUNCTYPE(w.BOOL, w.HWND, w.LPARAM)
    enumerate_windows = winapi(user32, "EnumWindows", w.BOOL, callback_type, w.LPARAM)
    process_id = winapi(user32, "GetWindowThreadProcessId", w.DWORD, w.HWND, c.POINTER(w.DWORD))
    class_name = winapi(user32, "GetClassNameW", c.c_int, w.HWND, w.LPWSTR, c.c_int)
    found = None

    @callback_type
    def collect(window, _):
        nonlocal found
        owner = w.DWORD()
        process_id(window, c.byref(owner))
        if owner.value == pid:
            name = c.create_unicode_buffer(64)
            class_name(window, name, len(name))
            if name.value == "RustyTaskClass":
                found = window
                return False
        return True

    enumerate_windows(collect, 0)
    return found


class Processes:
    def __init__(self, directory):
        self.directory = directory
        self.stack = ExitStack()

    def __enter__(self):
        self.stack.__enter__()
        return self

    def __exit__(self, *args):
        return self.stack.__exit__(*args)

    def launch(self, label, *args, env=None):
        log = self.stack.enter_context((self.directory / f"{label}.log").open("wb"))
        proc = subprocess.Popen(
            [str(arg) for arg in args], cwd=self.directory, env=env, stdout=log,
            stderr=subprocess.STDOUT,
        )
        self.stack.callback(terminate, proc)
        return proc


def terminate(proc):
    if proc.poll() is None:
        proc.kill()
    proc.wait(timeout=5)


def require_exit(receiver, proc, timeout, label):
    receiver.wait_for(lambda: proc.poll() is not None, timeout, label, guarded=True)
    if proc.returncode:
        raise RuntimeError(f"{label} exited with status {proc.returncode}")


def start_capture(receiver, processes, port, duration):
    output = processes.directory / "capture.rec"
    ready = processes.directory / "capture.ready"
    env = {**os.environ, "RUSTY_TASK_CAPTURE_READY": str(ready)}
    capture = processes.launch(
        "capture", port, "--selftest-record", max(1500, duration + 1500), output, env=env,
    )
    receiver.wait_for(ready.exists, 5, "recorder readiness", watch=capture, guarded=True)
    return capture, output


def verify_replay(receiver, recording, capture, output, tolerance):
    duration = (recording[-1][3] - recording[0][3]) / 1000
    require_exit(receiver, capture, duration + 7, "capture")
    actual = read_recording(output)
    require_events(signature(recording), signature(actual))
    require_timing(recording, actual, tolerance)


def run_check(check, description):
    parser = add_options(argparse.ArgumentParser(description=description))
    parser.add_argument("--supervised", action="store_true", help=argparse.SUPPRESS)
    options = parser.parse_args()
    if options.supervised and sys.stdin.buffer.read(1) != b"1":
        return 1
    try:
        prerequisites(options)
        if options.max_gap_drift_ms < 0:
            raise RuntimeError("the timing tolerance must be nonnegative")
        with ExitStack() as stack:
            if options.artifact_dir:
                options.artifact_dir.mkdir(parents=True, exist_ok=True)
                directory = Path(tempfile.mkdtemp(prefix="rusty-task-parity-", dir=options.artifact_dir))
            else:
                directory = Path(stack.enter_context(tempfile.TemporaryDirectory(prefix="rusty-task-parity-")))
            directory = directory.resolve()
            print(f"Artifacts: {directory}")
            port = directory / "rusty-task.exe"
            shutil.copy2(options.port, port)
            try:
                check(options, directory, port)
            except Exception:
                for log in directory.glob("*.log"):
                    print(f"{log.name}:\n{log.read_text(errors='replace')[-4000:]}")
                raise
    except CheckUnavailable as error:
        print(f"SKIP: {error}")
        return SKIP
    except (RuntimeError, OSError, subprocess.SubprocessError) as error:
        print(f"FAIL: {error}")
        return 1
    return 0
