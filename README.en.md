# Rusty Task — a TinyTask 1.77-compatible Rust port

**[English](README.en.md) | [Türkçe](README.md)**

**A keyboard/mouse macro recorder and player, rewritten from scratch in Rust,
behavior-compatible with TinyTask 1.77.** A single static `.exe` (371 KB, no
runtime dependencies), no console window, no installer. It reads the original's
`.rec` files as-is and writes files the original accepts.

It works through screen capture and input injection; no process memory is ever
read — so anti-tamper protections that block memory-reading macros don't block
it.

> Original program: TinyTask 1.77 — "Copyright © 2019, All Rights Reserved".
> This repository does not redistribute the original binary; it was used only
> for behavioral analysis. The Rust code is newly written here
> (MIT + the attribution note above).

## Why Rusty Task?

| | Original TinyTask 1.77 | Rusty Task |
|---|---|---|
| Language / runtime | C (ANSI Win32) | Rust, statically linked (no VC++ runtime) |
| File paths | ANSI fixed buffers (lossy on Turkish/Unicode paths) | Full Unicode |
| Timing | `GetTickCount` + timers (wraps after 49.7 days, drifts) | `QueryPerformanceCounter` + hybrid sleep/spin |
| Saving | Deletes the file, then writes (data loss on crash) | Atomic temp + rename |
| Hotkeys | Missed when the window is not focused | Physical key state: always works |
| Hotkey repeat | Re-triggers while held | Edge-triggered, fires once |
| Compiled exe | Never plays when the loop setting is 0 | Loop count clamped to `>= 1` |
| Memory access | None (screen + input) | None (screen + input) |
| External dependencies | — | **None** (hand-written Win32 FFI, single file) |

Verification: live differential tests against the original binary — recorder
stream byte-identical, replayed stream byte-identical (±60 ms timing),
compiled exe byte-identical. Full details in [`PARITY.en.md`](PARITY.en.md).

## Quick start

```bat
cd C:\Users\Kaganpcc\Projects\rusty-task
cargo build --release
target\release\rusty-task.exe
```

Toolchain: Rust 1.100+ (MSVC). There are **no crate dependencies** — Win32
calls go through hand-written FFI, so the build works fully offline.
One exe, no console window (Windows subsystem + an embedded comctl32 v6
manifest so the file dialogs render correctly).

- The window opens centered; a single window with the 6-button toolbar:
  **Open**, **Save**, **Record** (red circle), **Play** (green triangle),
  **Exe**, **Menu** — as compact as TinyTask.
- A strip at the bottom shows short hints ("Recording…", "20 events", …).
- Default hotkeys: **Ctrl+Shift+Alt+R** start/stop recording,
  **Ctrl+Shift+Alt+P** start/stop playback (configurable in the INI).
- **PAUSE** or **ScrollLock** stops a playback.
- If the toolbar ever disappears, **Ctrl+Shift+Alt+S** brings it back.
- Settings live in `target\release\rusty-task.ini` (`[RustyTask]` section,
  the original's keys plus `playback_loops`, `continuous_playback`, `sample_ms`).

## Architecture

```
core/   headless core (testable, no Win32)
        event.rs      20-byte event records + .rec validation rules
        recording.rs recording buffer, "stop-click" tail trimming
        plan.rs       playback plan: speed rules, 100x fast-forward
        settings.rs   speed semantics, hotkeys, INI model
        ini.rs        [RustyTask] read/write (atomic save)
        compile.rs    compiled-exe: embedded recording read/write (legacy + native)
app/    Win32 presentation layer (zero dependencies)
        ffi.rs        hand-written Win32 declarations
        mainwin.rs    window, message loop, toolbar, context menu
        recorder.rs   10 ms polling recorder (configurable precision)
        player.rs     playback engine: SendInput + QPC pacing
        dialogs.rs    file pickers, number prompt, about box
        menu.rs       speed/loop/hotkey/toolbar menus
```

## Parity evidence

The original binary (sha256 `75e06ac5…`) was reverse engineered with Ghidra;
every rule is recorded in [`PARITY.en.md`](PARITY.en.md). Verified:

| Test | Result |
|---|---|
| `.rec` format (20-byte records, no header, validation rules) | byte-identical |
| Recorder differential: original and port recorded the same scripted input | 19/19 events **identical** (types, key/scan codes, coordinates) |
| Playback: the port replayed the original recording, another instance recorded it | 15/15 events **identical**, gaps within ±60 ms |
| Golden tests (`cargo test`) | 22 tests green |

## Robustness changes over the original

1. **Unicode paths** — all file I/O through the W APIs; no ANSI fixed buffers.
2. **Atomic saves** — `.rec` and INI are written via temp + rename (the
   original deleted then wrote them → crash risk).
3. **Timing** — `QueryPerformanceCounter` + hybrid sleep/spin; no 49.7-day
   `GetTickCount` wrap, no timer-based drift.
4. **Background hotkeys** — hotkey and stop keys are read with
   `GetAsyncKeyState`; they work even when the window is not focused (the
   original read the thread queue state and missed keys).
5. **Compiled-exe loop bug** — when the loop marker was 0 the original's
   compiled exe never played; the port clamps to `>= 1`.
6. **Edge triggering** — no repeated toggling while a hotkey is held.
7. The "load anyway" confirmation for damaged `.rec` files is preserved.
8. **Stuck-key protection** at record/playback start and on error paths.
9. Clear error reporting when input cannot be delivered (elevated targets).

## Advanced mode (vision-driven playback)

In classic mode the waits between steps come from the recording (fixed
timers). In advanced mode playback waits for a screen visual instead:

1. Right-click → **Playback Mode → Advanced (waits for visuals)**.
2. Put the cursor over the UI element you want to watch → right-click →
   **Add Visual Wait (cursor area)…** (a 96x96 sample is captured).
3. Save the recording → the template is written next to the .rec as
   xxx.wait00.png.
4. Play → the engine grabs the screen, searches for the template
   (NCC matching, multi-scale search, ~100 ms) and continues when found.

If the visual never appears, playback waits for the timeout
   (Vision Timeout, default 8 s) and continues. The same recording plays with
   fixed timing in classic mode.

Capture uses GDI BitBlt, templates are PNG (the image crate), the matcher is
ours (no extra dependency, unit-tested): position finding, thresholds,
timeouts, change detection.

## Diagnostics flags

| Flag | Behavior |
|---|---|
| `--selftest-record <ms> <file>` | UI-less capture: record for `<ms>` and write a `.rec` |
| `--compile <in.rec> <out.exe>` | UI-less compile: embed a recording into a standalone exe |
| `--dialogtest` | Opens the save dialog, reports the result on stdout |
| `<file>.rec` (argument) | Loads the file (drag & drop / command line) |

A recording embedded in an exe (a compiled exe) hides its window, plays the
recording automatically and exits when done — same behavior as the original.

## License / attribution

The original software's copyright notice is above. The Rust code in this
repository is yours to license. The original binary is never redistributed.