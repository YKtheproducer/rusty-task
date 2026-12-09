"""Run all three live parity checks against the original TinyTask 1.77.

Prerelease build first:
    cargo build --release

Prerequisites: the original tinytask-1-77.exe folder must exist under
Downloads (used by the recorder differential), and no other TinyTask
instances may be running.
"""
import os
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
TESTS = [
    ("recorder differential (original vs port)", "recorder_parity.py"),
    ("player replay (port replays original .rec)", "player_parity.py"),
    ("compiled standalone exe (compile + autoplay)", "compiled_exe_parity.py"),
]


def main() -> int:
    failures = 0
    for label, script in TESTS:
        print("=" * 70)
        print(label)
        print("=" * 70)
        r = subprocess.run([sys.executable, os.path.join(HERE, script)])
        if r.returncode != 0:
            failures += 1
            print(f"FAILED: {script}")
    print("=" * 70)
    if failures:
        print(f"{failures} parity check(s) FAILED")
        return 1
    print("ALL PARITY CHECKS PASSED")
    return 0


if __name__ == "__main__":
    sys.exit(main())