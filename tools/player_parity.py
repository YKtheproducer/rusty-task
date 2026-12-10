"""Replay the original fixture in the ordinary port window and measure every gap."""

from parity_support import (
    Processes, Receiver, points_in, process_window, replay_input, run_check,
    start_capture, verify_replay,
)


def check(options, directory, port):
    fixture, recording = replay_input(options, directory)
    points = points_in(recording) or [(150, 150)]
    start = (min(x for x, _ in points) - 4, min(y for _, y in points) - 4)
    duration = recording[-1][3] - recording[0][3]
    with Receiver([*points, start]) as receiver, Processes(directory) as processes:
        player = processes.launch("player", port, fixture)
        hwnd = receiver.wait_for(
            lambda: process_window(receiver, player.pid), 5, "player window", watch=player,
        )
        receiver.focus()
        receiver.move(start)
        capture, output = start_capture(receiver, processes, port, duration)
        receiver.guard()
        if not receiver.post(hwnd, 0x0111, 0x8003, 0):  # WM_COMMAND / CMD_PLAY
            raise RuntimeError("cannot start the normal playback command")
        verify_replay(receiver, recording, capture, output, options.max_gap_drift_ms)


if __name__ == "__main__":
    raise SystemExit(run_check(check, __doc__))
