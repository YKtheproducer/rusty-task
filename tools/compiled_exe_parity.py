"""Compile the fixture and verify hidden autoplay, replay timing, and self-close."""

from parity_support import (
    Processes, Receiver, points_in, process_window, replay_input, run_check,
    start_capture, verify_replay,
)


def check(options, directory, port):
    fixture, recording = replay_input(options, directory)
    points = points_in(recording) or [(150, 150)]
    start = (min(x for x, _ in points) - 4, min(y for _, y in points) - 4)
    duration = recording[-1][3] - recording[0][3]
    compiled = directory / "compiled.exe"
    with Receiver([*points, start]) as receiver, Processes(directory) as processes:
        compiler = processes.launch("compile", port, "--compile", fixture, compiled)
        if compiler.wait(timeout=10) or not compiled.is_file():
            raise RuntimeError("compiler did not produce a standalone executable")
        receiver.move(start)
        capture, output = start_capture(receiver, processes, port, duration)
        player = processes.launch("compiled", compiled)
        seen_hidden = False

        def finished():
            nonlocal seen_hidden
            hwnd = process_window(receiver, player.pid)
            if hwnd:
                if receiver.is_visible(hwnd):
                    raise RuntimeError("compiled playback window became visible")
                seen_hidden = True
            return player.poll() is not None

        receiver.wait_for(finished, duration / 1000 + 6, "compiled player exit", guarded=True)
        if not seen_hidden or player.returncode:
            raise RuntimeError(f"compiled player did not autoplay and close cleanly: {player.returncode}")
        verify_replay(receiver, recording, capture, output, options.max_gap_drift_ms)


if __name__ == "__main__":
    raise SystemExit(run_check(check, __doc__))
