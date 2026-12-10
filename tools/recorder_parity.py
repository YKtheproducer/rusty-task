"""Exercise the live recorder with a short tap, same-sum moves and a click."""

import ctypes as c
from ctypes import wintypes as w

from parity_support import (
    KEY_DOWN, KEY_UP, LEFT_DOWN, LEFT_UP, MOVE, Processes, Receiver,
    read_recording, require_events, require_exit, run_check, signature,
    start_capture, winapi,
)


class KeyInput(c.Structure):
    _fields_ = [("vk", w.WORD), ("scan", w.WORD), ("flags", w.DWORD),
                ("time", w.DWORD), ("extra", w.WPARAM)]


class MouseInput(c.Structure):
    _fields_ = [("x", w.LONG), ("y", w.LONG), ("data", w.DWORD), ("flags", w.DWORD),
                ("time", w.DWORD), ("extra", w.WPARAM)]


class InputData(c.Union):
    _fields_ = [("key", KeyInput), ("mouse", MouseInput)]


class Input(c.Structure):
    _fields_ = [("kind", w.DWORD), ("data", InputData)]


def check(options, directory, port):
    start, a, b, destination = (130, 170), (180, 220), (195, 205), (451, 205)
    with Receiver([start, a, b, destination]) as receiver, Processes(directory) as processes:
        send_input = winapi(receiver.user32, "SendInput", w.UINT, w.UINT, c.POINTER(Input), c.c_int)

        def send(*actions):
            receiver.guard()
            inputs = (Input * len(actions))(*actions)
            sent = send_input(len(inputs), inputs, c.sizeof(Input))
            if sent != len(inputs):
                raise RuntimeError(f"SendInput delivered {sent}/{len(inputs)} events")

        def key(vk, scan, flags=0):
            return Input(1, InputData(key=KeyInput(vk, scan, flags, 0, 0)))

        def mouse(flags):
            return Input(0, InputData(mouse=MouseInput(0, 0, 0, flags, 0, 0)))

        receiver.move(start)
        capture, output = start_capture(receiver, processes, port, 900)
        receiver.move(a)
        receiver.settle(0.06)
        receiver.move(b)
        receiver.settle(0.06)
        receiver.move(destination)
        receiver.settle(0.06)
        # A single SendInput call delivers both edges without an intervening sleep.
        send(key(0x41, 0x1E), key(0x41, 0x1E, 2))
        receiver.settle(0.06)
        # Extended right Ctrl and left Ctrl must stay distinct and ordered.
        send(key(0xA3, 0x1D, 1), key(0xA2, 0x1D), key(0xA3, 0x1D, 3), key(0xA2, 0x1D, 2))
        receiver.settle(0.06)
        send(mouse(2), mouse(4))
        require_exit(receiver, capture, 8, "capture")
        actual = read_recording(output)
        require_events([
            (MOVE, *a), (MOVE, *b), (MOVE, *destination),
            (KEY_DOWN, 0x1E41, 0x1E), (KEY_UP, 0x1E41, 0x1E),
            (KEY_DOWN, 0x1DA3, 0x1D), (KEY_DOWN, 0x1DA2, 0x1D),
            (KEY_UP, 0x1DA3, 0x1D), (KEY_UP, 0x1DA2, 0x1D),
            (LEFT_DOWN, *destination), (LEFT_UP, *destination),
        ], signature(actual))
        tap_ms = actual[4][3] - actual[3][3]
        if not 0 <= tap_ms < 10:
            raise RuntimeError(f"fast-tap fixture captured a {tap_ms} ms press instead of a sub-10 ms tap")
        print(f"Captured both edges of a {tap_ms} ms key tap")


if __name__ == "__main__":
    raise SystemExit(run_check(check, __doc__))
