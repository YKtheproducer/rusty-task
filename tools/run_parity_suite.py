"""Run isolated, time-bounded live Windows macro checks in sequence."""

import argparse
import ctypes as c
from ctypes import wintypes as w
from pathlib import Path
import subprocess
import sys

from parity_support import CheckUnavailable, SKIP, add_options, prerequisites, terminate, winapi

HERE = Path(__file__).resolve().parent
CHECKS = (
    ("recorder", "recorder_parity.py"),
    ("ordinary playback", "player_parity.py"),
    ("compiled playback", "compiled_exe_parity.py"),
)


class BasicLimits(c.Structure):
    _fields_ = [
        ("process_time", c.c_int64), ("job_time", c.c_int64), ("flags", w.DWORD),
        ("minimum_workspace", c.c_size_t), ("maximum_workspace", c.c_size_t),
        ("active_processes", w.DWORD), ("affinity", c.c_size_t),
        ("priority", w.DWORD), ("schedule", w.DWORD),
    ]


class ExtendedLimits(c.Structure):
    _fields_ = [
        ("basic", BasicLimits), ("io_counters", c.c_uint64 * 6),
        ("process_memory", c.c_size_t), ("job_memory", c.c_size_t),
        ("peak_process_memory", c.c_size_t), ("peak_job_memory", c.c_size_t),
    ]


class Job:
    """Terminate the check's descendants even when its Python worker times out."""

    def __enter__(self):
        kernel = c.WinDLL("kernel32", use_last_error=True)
        create_job = winapi(kernel, "CreateJobObjectW", w.HANDLE, c.c_void_p, w.LPCWSTR)
        self.close = winapi(kernel, "CloseHandle", w.BOOL, w.HANDLE)
        self.assign = winapi(kernel, "AssignProcessToJobObject", w.BOOL, w.HANDLE, w.HANDLE)
        set_limits = winapi(
            kernel, "SetInformationJobObject", w.BOOL, w.HANDLE, c.c_int, c.c_void_p, w.DWORD,
        )
        self.handle = create_job(None, None)
        if not self.handle:
            raise c.WinError(c.get_last_error())
        limits = ExtendedLimits()
        limits.basic.flags = 0x2000  # JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE
        if not set_limits(self.handle, 9, c.byref(limits), c.sizeof(limits)):
            error = c.get_last_error()
            self.close(self.handle)
            raise c.WinError(error)
        return self

    def __exit__(self, *args):
        self.close(self.handle)

    def add(self, proc):
        if not self.assign(self.handle, int(proc._handle)):
            raise c.WinError(c.get_last_error())


def run_worker(script, forwarded, timeout):
    with Job() as job:
        proc = subprocess.Popen(
            [sys.executable, "-u", str(HERE / script), "--supervised", *forwarded],
            stdin=subprocess.PIPE,
        )
        try:
            job.add(proc)
            with proc.stdin as gate:
                gate.write(b"1")
            return proc.wait(timeout=timeout)
        finally:
            proc.stdin.close()
            terminate(proc)


def main():
    parser = add_options(argparse.ArgumentParser(description=__doc__))
    parser.add_argument("--timeout", type=float, default=30, help="seconds per check")
    parser.add_argument("--repeat", type=int, default=1, help="run each check this many times")
    args = parser.parse_args()
    if not 0 < args.timeout < float("inf"):
        parser.error("--timeout must be finite and positive")
    if args.repeat < 1:
        parser.error("--repeat must be positive")
    try:
        prerequisites(args)
    except CheckUnavailable as error:
        print(f"SKIP suite: {error}")
        return SKIP
    forwarded = [
        "--port", str(args.port), "--golden", str(args.golden),
        "--max-gap-drift-ms", str(args.max_gap_drift_ms),
    ]
    if args.artifact_dir:
        forwarded += ["--artifact-dir", str(args.artifact_dir)]
    failed = skipped = 0
    for run in range(1, args.repeat + 1):
        for label, script in CHECKS:
            print(f"\nRun {run}/{args.repeat}: {label}", flush=True)
            try:
                status = run_worker(script, forwarded, args.timeout)
            except subprocess.TimeoutExpired:
                print(f"FAIL {label}: exceeded {args.timeout:g} seconds", flush=True)
                failed += 1
            except OSError as error:
                print(f"FAIL {label}: {error}", flush=True)
                failed += 1
            else:
                if status == SKIP:
                    skipped += 1
                elif status == 0:
                    print(f"PASS {label}", flush=True)
                else:
                    print(f"FAIL {label}: exit status {status}", flush=True)
                    failed += 1
    checked = len(CHECKS) * args.repeat
    print(f"\n{checked - failed - skipped} passed, {failed} failed, {skipped} skipped")
    return 1 if failed else SKIP if skipped else 0


if __name__ == "__main__":
    raise SystemExit(main())
