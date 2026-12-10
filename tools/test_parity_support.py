"""Offline checks for the live parity harness's comparisons and supervision."""

from contextlib import redirect_stdout
import ctypes as c
from ctypes import wintypes as w
import io
import os
from pathlib import Path
import subprocess
import tempfile
import time
import unittest
from unittest.mock import patch

from parity_support import KEY_DOWN, KEY_UP, MOVE, require_events, require_timing, winapi
from run_parity_suite import HERE, Job, run_worker


class ComparisonTests(unittest.TestCase):
    def test_sequence_rejects_missing_extra_and_reordered_events(self):
        down = (KEY_DOWN, 0x1E41, 0x1E)
        up = (KEY_UP, 0x1E41, 0x1E)
        move = (MOVE, 120, 340)
        expected = [down, move, up]
        with redirect_stdout(io.StringIO()):
            require_events(expected, expected.copy())
        for actual in ([down, up], [*expected, move], [down, up, move]):
            with self.subTest(actual=actual):
                with self.assertRaisesRegex(RuntimeError, r"event \d+: expected"):
                    require_events(expected, actual)

    def test_timing_rejects_local_and_cumulative_drift(self):
        def at(*ticks):
            return [(MOVE, 0, 0, tick, 0) for tick in ticks]

        expected = at(0, 10, 20, 30)
        with redirect_stdout(io.StringIO()):
            require_timing(expected, at(100, 110, 121, 130), 5)
        with self.assertRaisesRegex(RuntimeError, "gap 0 drifted 8 ms"):
            require_timing(expected, at(100, 118, 120, 130), 5)
        with self.assertRaisesRegex(RuntimeError, "total duration drifted 9 ms"):
            require_timing(expected, at(100, 113, 126, 139), 5)


@unittest.skipUnless(os.name == "nt", "requires Windows job objects")
class SupervisionTests(unittest.TestCase):
    def test_supervised_timeout_terminates_the_worker_and_its_descendants(self):
        with tempfile.TemporaryDirectory() as temp:
            directory = Path(temp)
            attached = directory / "attached"
            worker_pid = directory / "worker.pid"
            child_pid = directory / "child.pid"
            grandchild_pid = directory / "grandchild.pid"
            child = directory / "child.py"
            child.write_text(
                "import os, subprocess, sys, time\n"
                "from pathlib import Path\n"
                f"Path({str(child_pid)!r}).write_text(str(os.getpid()))\n"
                "child = subprocess.Popen([sys.executable, '-c', "
                "'import time; time.sleep(60)'])\n"
                f"Path({str(grandchild_pid)!r}).write_text(str(child.pid))\n"
                "time.sleep(60)\n",
                encoding="utf-8",
            )
            worker = directory / "worker.py"
            worker.write_text(
                "import os, subprocess, sys, time\n"
                "from pathlib import Path\n"
                f"sys.path.insert(0, {str(HERE)!r})\n"
                "from parity_support import run_check\n"
                "def check(*args):\n"
                f"    Path({str(worker_pid)!r}).write_text(str(os.getpid()))\n"
                f"    if not Path({str(attached)!r}).is_file():\n"
                "        raise RuntimeError('worker started before job assignment')\n"
                f"    subprocess.Popen([sys.executable, {str(child)!r}])\n"
                "    time.sleep(60)\n"
                "raise SystemExit(run_check(check, 'offline job supervision probe'))\n",
                encoding="utf-8",
            )

            attach = Job.add

            def slow_attach(job, process):
                # Leave the launched worker time to run before assignment.
                # The supervisor must still keep it outside the check body.
                time.sleep(0.5)
                self.assertFalse(worker_pid.exists(), "check began before job assignment")
                attach(job, process)
                attached.touch()

            with patch.object(Job, "add", slow_attach):
                with self.assertRaises(subprocess.TimeoutExpired):
                    run_worker(
                        worker,
                        ["--port", str(worker), "--golden", str(worker),
                         "--artifact-dir", str(directory)],
                        3,
                    )

            for path in (worker_pid, child_pid, grandchild_pid):
                with self.subTest(process=path.stem):
                    self.assertTrue(path.is_file(), f"{path.stem} did not start")
                    self.assert_process_exited(int(path.read_text()))

    def assert_process_exited(self, pid):
        kernel = c.WinDLL("kernel32", use_last_error=True)
        open_process = winapi(kernel, "OpenProcess", w.HANDLE, w.DWORD, w.BOOL, w.DWORD)
        wait = winapi(kernel, "WaitForSingleObject", w.DWORD, w.HANDLE, w.DWORD)
        close = winapi(kernel, "CloseHandle", w.BOOL, w.HANDLE)
        terminate = winapi(kernel, "TerminateProcess", w.BOOL, w.HANDLE, w.UINT)
        process = open_process(0x00100001, False, pid)  # SYNCHRONIZE | PROCESS_TERMINATE
        if not process:
            # The process object can already have disappeared entirely.
            self.assertEqual(c.get_last_error(), 87)  # ERROR_INVALID_PARAMETER
            return
        try:
            result = wait(process, 3000)
            if result != 0:
                terminate(process, 1)
                wait(process, 3000)
            self.assertEqual(result, 0, f"process {pid} outlived the job")
        finally:
            close(process)


if __name__ == "__main__":
    unittest.main()
