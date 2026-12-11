# Rusty Task — a TinyTask 1.77-compatible Rust port

**[English](README.en.md) | [Türkçe](README.md)**

**A keyboard/mouse macro recorder and player, rewritten from scratch in Rust,
compatible with the TinyTask 1.77 recording format.** It ships as one
statically linked Windows executable without a console or installer.
Recording uses Windows input hooks, playback injects Windows input, and
visual waits read the desktop through screen capture.

> Original program: TinyTask 1.77 — "Copyright © 2019, All Rights Reserved".
> This repository does not redistribute the original binary; it was used only
> for behavioral analysis. The Rust code is newly written here
> (MIT + the attribution note above).

## Why Rusty Task?

| | Original TinyTask 1.77 | Rusty Task |
|---|---|---|
| Language / runtime | C (ANSI Win32) | Rust, statically linked (no VC++ runtime) |
| File paths | ANSI fixed buffers (lossy on Turkish/Unicode paths) | Full Unicode |
| Timing | `GetTickCount` + timers | QPC capture timestamps and absolute playback deadlines |
| Saving | Deletes the file, then writes | Temp file and rename, with direct-write fallback |
| Hotkeys | Depends on thread input state | Global Windows key state |
| Hotkey repeat | Re-triggers while held | Edge-triggered, fires once |
| Compiled exe | Never plays when the loop setting is 0 | Loop count clamped to `>= 1` |
| Memory access | None (screen + input) | None (screen + input) |
| Build dependencies | — | Rust crates including `image` for PNG and hand-written Win32 bindings |

The checked-in golden files provide historical TinyTask 1.77 compatibility
evidence. The current test procedure and results are recorded in the
[December 10 report](CHANGES-2026-12-10.md) and [test guide](tools/README.md).

## Quick start

```bat
cd C:\Users\Kaganpcc\Projects\rusty-task
cargo build --release
target\release\rusty-task.exe
```

Build with the stable Rust MSVC toolchain. Cargo fetches the locked crate
dependencies for the first build. The Windows executable links the VC++
runtime statically and embeds the common-controls manifest.

- The compact window has a native Windows frame and six toolbar actions.
  **Open**, **Save**, **Record**, **Play**, **Exe**, and **Menu**. During recording
  or playback, the active button becomes **Stop** (labeled **Durdur**).
- Drag the title bar to move the window. Use **Tab** or the left and right arrow keys to
  select an action and **Enter** or **Space** to activate it. Right-click
  opens the same menu as the **Menu** button.
- The optional status strip shows recording and playback feedback. The window
  remembers its last position and honors the saved custom toolbar bitmap.
- Default hotkeys: **Ctrl+Shift+Alt+R** start/stop recording,
  **Ctrl+Shift+Alt+P** start/stop playback (configurable in the INI).
- **PAUSE** or **ScrollLock** stops a playback.
- If the toolbar ever disappears, **Ctrl+Shift+Alt+S** brings it back.
- Settings live in `target\release\rusty-task.ini` (`[RustyTask]` section,
  the original's keys plus `playback_loops` and `continuous_playback`).
  An explicit `sample_ms` entry selects legacy polling at 1–100 ms. With
  the entry absent, Windows input hooks capture short taps, key repeats,
  and mouse events in arrival order.

## Architecture

```
core/   headless core (testable, no Win32)
        event.rs      20-byte event records + .rec validation rules
        recording.rs recording buffer, "stop-click" tail trimming
        plan.rs       playback plan: speed rules, 100x fast-forward
        settings.rs   speed semantics, hotkeys, INI model
        ini.rs        [RustyTask] read/write
        compile.rs    compiled-exe: embedded recording read/write (legacy + native)
app/    Win32 presentation layer
        ffi.rs        hand-written Win32 declarations
        mainwin.rs    window, message loop, toolbar, context menu
        recorder.rs   input-hook recorder with optional legacy polling
        player.rs     input injection with absolute playback deadlines
        dialogs.rs    file pickers, number prompt, about box
        menu.rs       speed/loop/hotkey/toolbar menus
```

## Historical parity evidence

The table summarizes the December 9, 2026 fixtures and measurements.
The original behavior is described in [`PARITY.en.md`](PARITY.en.md).

| Test | Result |
|---|---|
| `.rec` format (20-byte records, no header, validation rules) | byte-identical |
| Recorder differential: original and port recorded the same scripted input | 19/19 events **identical** (types, key/scan codes, coordinates) |
| Playback: the port replayed the original recording, another instance recorded it | 15/15 events **identical**, gaps within ±60 ms |
| Current automated tests | `cargo test --workspace` |

## Robustness changes over the original

1. **Unicode paths** — all file I/O through the W APIs; no ANSI fixed buffers.
2. **Saving** uses a temporary file and rename for `.rec` and INI files.
   A failed rename falls back to a direct write, which can be interrupted.
3. **Timing** uses a high-resolution timer against absolute deadlines.
   Ordinary injection overhead no longer shifts every later event.
4. **Background hotkeys** — hotkey and stop keys are read with
   `GetAsyncKeyState`; they work even when the window is not focused (the
   original read the thread queue state and missed keys).
5. **Compiled-exe loop bug** — when the loop marker was 0 the original's
   compiled exe never played; the port clamps to `>= 1`.
6. **Edge triggering** — no repeated toggling while a hotkey is held.
7. The "load anyway" confirmation for damaged `.rec` files is preserved.
8. Recording suppresses the initial releases of already-held inputs.
   Playback releases the keys and buttons it still holds on completion,
   cancellation, or failure.
9. The player reports failed mouse movement injection. Keys and buttons use
   legacy Windows injection APIs, which provide no delivery status.

Shortcuts read Windows' combined key state. A replayed Play shortcut,
Pause, or Scroll Lock can stop playback. Window focus, desktop layout,
and Windows scheduling can affect real-time replay.

## Advanced mode (vision-driven playback)

In classic mode the waits between steps come from the recording (fixed
timers). In advanced mode playback waits for a screen visual instead:

1. Right-click → **Playback Mode → Advanced (waits for visuals)**.
2. Put the cursor over the UI element you want to watch → right-click →
   **Add Visual Wait (cursor area)…** (a 96x96 sample is captured).
3. Save the recording → the template is written next to the .rec as
   xxx.wait00.png.
4. Play → the engine grabs the screen, searches for the template
   (NCC matching and multi-scale search) and continues when found.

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