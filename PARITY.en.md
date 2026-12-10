# TinyTask 1.77 — Reverse-Engineering Ledger (for the Rusty Task port)

**[English](PARITY.en.md) | [Türkçe](PARITY.md)**

> Status: Step 1 (survey/analysis) **complete**. The binary was reverse
> engineered with local Ghidra 12.1.4 + REA tooling (REA's remote analysis
> providers were not installed, so the deep analysis ran on local Ghidra while
> REA's PE tools provided import/resource evidence).

## 1. Target identity (observed)

| | |
|---|---|
| File | `C:\Users\Kaganpcc\Downloads\tinytask-1-77-0-0\tinytask-1-77.exe` |
| SHA-256 | `75e06ac5b7c1adb01ab994633466685e3dcef31d635eba1734fe16c7893ffe12` |
| Format | PE32, i386, 36,352 bytes, image base 0x400000 |
| Version/identity | "TinyTask 1.77", class `TinyTaskClass`, "Copyright © 2019, All Rights Reserved", build date "Nov 4 2019 @ 03:40:02" |
| Sections | .text 0x1000 (raw 0x200), .rdata 0x5000 (raw 0x3a00), .data 0x6000 (raw 0x4600), .rsrc 0x7000 (raw 0x5000) |
| Resources | RT_ICON 4002, RT_GROUP_ICON 4001, RT_VERSION, RT_MANIFEST, RT_BITMAP 4002 (toolbar), 3× RT_DIALOG |
| Import summary | KERNEL32 (file I/O, INI, Heap), USER32 (GetAsyncKeyState/keybd_event/mouse_event/SetCursorPos/GetCursorPos/SetKeyboardState/MapVirtualKeyA/GetKeyState/VkKeyScanA — **polling based**, NO SetWindowsHookEx), GDI32 (BitBlt → toolbar), comdlg32 (GetOpen/SaveFileName), SHELL32 (ShellExecute) |

REA evidence IDs: imports `ev_e22ce4d81502a6d647da22db8e6d5b4fa7ad98923ab55aca64b710280d210908`, resources `ev_49d9ceea41a45225c69138afc87ba3a42d75b3f3f17426be3d94da282fa013f4`.

## 2. Function map (Ghidra decompile, 42 functions)

| RVA | Role |
|---|---|
| `0x401000` | WinMain: class registration, window, INI load, exe-embed mode, message loop |
| `0x401489` | Main window proc: all WM_COMMAND menus (0x8000–0x801b), timers, save/load/compile |
| `0x401489::0x8002` | Record start/stop preparation (key cleanup, ScrollLock off) |
| `0x401489::0x8003` | Playback start/loop |
| `0x4032fd` | **Recording poll loop** (10 ms) |
| `0x4034c6` | **Playback engine** (one event per timer tick) |
| `0x402f8e` | `.rec` loader + validation |
| `0x403ea0` | File writer (append capable) |
| `0x403d51` | File reader |
| `0x403c71` | File size (NULL → own exe) |
| `0x403842` | Monochrome mask generation for the toolbar |
| `0x40392f` | Toolbar image (default resource 4002 / custom BMP) + window sizing |
| `0x403b09` | File-exists check (wildcard directory resolution, `.`/`..` skipping) |

## 3. Event record format — `Event` = 20 bytes, little-endian, ordered array; `.rec` = the raw bytes of that array (NO header)

```
offset  size   meaning
0x00    u32    type    (same numeric space as WM_KEYDOWN/UP)
0x04    u32    data1   (key: vk | scan<<8 ; mouse: x)
0x08    u32    data2   (key: scan code  ; mouse: y)
0x0c    u32    tick    (GetTickCount() ms, absolute)
0x10    u32    hwnd    (GetForegroundWindow() at event time)
```

Type constants (produced when recording, interpreted when playing):

| type | meaning | data1 | data2 |
|---|---|---|---|
| 0x100 | key down (WM_KEYDOWN) | vk \| scan<<8 | scan |
| 0x101 | key up (WM_KEYUP) | vk \| scan<<8 | scan |
| 0x200 | mouse move (WM_MOUSEMOVE) | x | y |
| 0x201 | left button down | x | y |
| 0x202 | left button up | x | y |
| 0x204 | right button down | x | y |
| 0x205 | right button up | x | y |

- Modifier state is not stored per key event; separate modifier events follow.
- Coordinates are screen-absolute (GetCursorPos space); mouse clicks also carry
  x,y but playback does **not** move the cursor on a click (it clicks in place).

### Load validation (`0x402f8e`) — replicated verbatim
```
invalid iff (size < 2) || (first byte != 0) || (size % 20 != 0)
   → "This file does not appear to be a valid recording." warning (caption: the file path)
   → "No" cancels the load; "Yes" loads it anyway
```
Note: the first record's low type byte must be 0 (0x100/0x200 are fine; a file
starting with 0x201 warns). The event count then equals (allocation − 0x1000) / 20
(the file is loaded into a buffer with 0x1000 zeroed slack).

## 4. Recording behavior (`0x4032fd`) — 10 ms polling

1. Every 10 ms: look for `GetAsyncKeyState` changes on virtual keys 1..0xff.
   - vk 1 (left button): down → 0x201, up → 0x202 (x,y = cursor)
   - vk 2 (right button): down → 0x204, up → 0x205 (x,y = cursor)
   - else: down → 0x100, up → 0x101, data1 = vk | (MapVirtualKey(vk,0) << 8), data2 = MapVirtualKey(vk,0)
2. If no key change, look for a cursor change: if the `(x + y) & 0xff` signature
   changed → 0x200 (x,y).
3. Every event stores `GetForegroundWindow()` and `GetTickCount()`.
4. The buffer grows by 20,000 bytes initially; counter +1.
5. Before recording starts:
   - `mouse_event(LEFTUP)` (release a stuck left button)
   - physically release every key (except 0x14/0x90/0x91) via keybd_event KEYUP,
   - `SetKeyboardState(zero)` + flush 0..0xff `GetAsyncKeyState`,
   - if ScrollLock is on, toggle it off via VkKeyScan(0x91),
   - 1 ms wait; state = RECORDING; start `tick` saved; cursor signature and key states primed.
6. On stop: duration is saved; tail trimming (see 4.3).

## 4.3 Tail trimming (end of recording)

Walk backwards: skip events whose type != 0 and NOT (type == 0x201 AND
hwnd == the TinyTask window); stop at the first "left click on the TinyTask
window" event → count = that event's index (i.e. it and everything after is
dropped). The remaining tail is zeroed with 20-byte records. This is how the
Stop click stays out of the recording.

## 5. Playback behavior (`0x4034c6`) — one event per timer tick

- **Stop**: PAUSE (0x13) or ScrollLock (0x91) `GetKeyState` high bit → stop.
- Per event type:
  - 0x100/0x101: `keybd_event(vk, MapVirtualKey(vk,0), (extended?1:0) | (type==0x101?2:0), 0)`
    - extended: vk 0x21..0x2e (PageUp..Delete) or 0x11/0x5b/0x5c/0x5d
  - 0x200: `mouse_event(MOVE|ABSOLUTE, x*65535/SM_CXSCREEN, y*65535/SM_CYSCREEN)` + `SetCursorPos(x,y)`
  - 0x201/0x202: `mouse_event(LEFTDOWN|LEFTUP)` — no cursor move; sets the
    "mouse was used" flag
  - 0x204/0x205: `mouse_event(RIGHTDOWN|RIGHTUP)`
- **Delay to the next event** = `tick[i+1] − tick[i]`, then the speed rule:
  - internal speed 0 → unchanged (1x), 1 → ×2 (½x), 2..99 → ÷speed, 100 → special fast mode
- **100x (max) mode**: mouse-move-only (0x200) runs are skipped as bursts: every
  6th move emits a move + `SetCursorPos` + `Sleep(1)`; stops at a non-move event;
  the following timer delay is 1 ms (nothing moved) / 75 ms (a burst happened).
- **End**: if anything was clicked, `Sleep(GetDoubleClickTime()/2)`; then
  WM_COMMAND 0x8003 is posted to the main window ("done").
- **Loop**: re-entering `0x8003` increments the loop counter; the next pass
  resets the index and sets a 25 ms timer
  (condition: (hi << 16 == 0) && (loop count < loop limit || continuous mode)).
  The loop limit does not come from the INI (default 0); it is set from the menu
  (>= 2 → that value, otherwise 1).

## 6. Speed dictionary (INI/version)

| INI `speed` | Menu label | Behavior |
|---|---|---|
| 0 (default) | "Play Speed: 1x" | delay unchanged |
| 1 | "Play Speed: ½x" | delay ×2 |
| 2 | "Play Speed: 2x" | delay ÷2 |
| 3..99 | "&Play Custom Speed: %dx" | delay ÷N |
| 100 | "Play Speed: 100x" | fast-forward burst mode |

- The custom-speed prompt says "Playback speed multiplier (1-100)"; the code
  accepts 1..1000, capping at 1000. **(Parity trap: custom 1 = ½x**; the menu's
  "1x" really is normal speed.

## 7. Compile-EXE (dual mode) — `Compile`

- `.rec` save (menu 0x8001): delete the target file → write the event array raw.
- `.exe` compile (menu 0x8004): copy own exe to the target → on that copy:
  - replace the 5-byte `@@@@@` (loops, 0x406044) and `$$$$$` (speed, 0x40604c)
    fields with `%05d` values (searched everywhere in the file),
  - zero the 4-byte PE checksum field at PE signature + 0x58,
  - append the event array to the file,
  - "Compile successful!" message.
- Running it: if own size is 36352+ (larger than the pristine image) → embed mode:
  - INI is not loaded; the 0x406044/0x40604c markers are read (atoi → speed & 0xff, loops),
  - events are read from own file at **offset 36352**,
  - window hidden (SW_HIDE), auto-close after playback.
- **BUG FOUND**: if the loop marker is 0 (loops never set in the INI), the
  compiled exe never plays (0 < 0 fails). In the Rust port: clamp loops to >= 1
  when embedding.

## 8. INI settings (`<name>.ini` derived from the exe path, `[TinyTask]`)

| key | default | meaning |
|---|---|---|
| window_x / window_y | screen center | window position |
| speed | 0 | internal speed value (see §6) |
| speed_custom | 8 | custom speed multiplier |
| record_key | 0 | 0 = Ctrl+Shift+Alt+R, 1 = PrintScreen, 8 = F8, 12 = F12 |
| play_key | 0 | 0 = Ctrl+Shift+Alt+P, 1 = PrintScreen, 8 = F8, 12 = F12 |
| topmost | 0 | always on top |
| hide_captions | 0 | caption strip height (0/12) |
| toolbar_padding | 5 | button padding |
| toolbar_image | (empty) | custom toolbar BMP path |

All settings are written on close. INI read/write goes through the Win32
`GetPrivateProfile*` APIs.

## 9. Toolbar / window (for the app layer port)

- 6 buttons: Open(0x8000) Save(0x8001) Record(0x8002) Play(0x8003) Menu(0x8005)
  + strip resource `RT_BITMAP 4002`, 7 cells (the 6th cell is the record
  highlight), button width = image/7.
- WM_PAINT: two BitBlt passes (normal + mask); right-click 0x8005 = context menu.
- WM_LBUTTONDOWN: `((x & 0xffff) - (pad>>1)) / (pad + btnW)` → clamped 0..5 →
  WM_COMMAND 0x8000+i.
- Custom BMP: if width/7 < 10, height < 10 or width > screen width → warning and
  fall back to the stock image.
- Menus: ½x/1x/2x/100x/custom speed, continuous playback, loop count,
  record/playback hotkey (with conflict check), always on top, show captions,
  custom/default toolbar, website, about. The custom-speed and loop prompts are
  read through a STATIC edit injected into a MessageBox.

The original behavior and the December 9, 2026 verification below are
historical reference. The [December 10 report](CHANGES-2026-12-10.md)
records the current changes and verification.

## 10. Compatibility ledger (port tracking)

| Module | Status | Note |
|---|---|---|
| core/event.rs | done | 20-byte records, LE encode/decode |
| core/recording.rs | done | buffer, tail trimming, counters |
| core/codec.rs | done (event.rs + recording.rs) | .rec read/write + validation, byte-identical |
| core/settings.rs | done | INI keys |
| core/plan.rs | done | speed rules, 100x burst plan |
| core/compile.rs | done | markers, append, embed read |
| app (window/toolbar/menus) | done | Win32 port |
| app recorder | done | Windows input hooks by default, legacy polling with explicit `sample_ms` |
| app player | done | SendInput + precise pacing |

## 11. Deliberate robustness improvements ("more error-free")

1. Unicode/wide file paths (the original used the ANSI `*A` APIs).
2. Timing: `QueryPerformanceCounter` + high-resolution waits (no 49.7-day
   `GetTickCount` wrap).
3. Atomic writes (temp + rename) — the original deleted then wrote files.
4. Loop marker clamped to >= 1 (the embed mode's "never plays" bug).
5. Windows input hooks capture short taps and their order. Explicit `sample_ms` selects legacy polling.
6. Correct multi-monitor/virtual-screen mapping, high-DPI awareness.
7. Buffer/bounds checks (255-byte fixed buffers removed).
8. Failed mouse movement injection reports an error.
9. Stuck-key protection between playback end and a new playback.
10. Atomic settings writes; fall back to defaults on a corrupt INI.

## 11.1 Historical verification results (2026-12-09)

| Verification | Method | Result |
|---|---|---|
| `.rec` format | golden capture from the original binary + round-trip | 380 bytes, 19 events, byte-identical |
| Recorder differential | both programs recorded the same scripted input | 19/19 events identical (types, scan codes, x/y) |
| Playback parity | the port replayed the original recording, another instance recorded it | 15/15 events identical, gaps within ±60 ms |
| Speed semantics | unit tests (½x/2x/Nx/100x burst) | rules ported verbatim |
| Compile-EXE | the port compiled an exe, ran it; another instance recorded | 15/15 events identical, autoplay + self-close ✓ |

## 11.2 Port bugs found and fixed during bring-up

1. **Missing manifest**: the modern common file dialog (GetSaveFileNameW)
   fast-failed (0xC0000409) in a process without the comctl32 v6 activation
   context. `app/build.rs` embeds the manifest into the PE
   (`/MANIFEST:EMBED /MANIFESTINPUT`).
2. **Re-entrant panic**: the `thread_local RefCell` borrow was held across the
   modal dialog call; the dialog's own pump re-delivered WM_TIMER to the window,
   double-borrowing → panic → abort across the FFI boundary (0xC0000409).
   Fix: `with_app()` — take the app out of the map, run, put it back.
3. **Queue-state hotkey reads**: `GetKeyState` missed keys when the window was
   in the background (recording sometimes failed to start). The physical
   `GetAsyncKeyState` state is used instead.
4. **QPC wait bug**: `wait_ms` computed its target after the Sleep → waits were
   ~2× too long. Fixed to take the start timestamp first.
5. **Tiny client area**: the window frame (title bar from WS_SYSMENU) ate most
   of the height, leaving a 17 px client and an invisible toolbar. The window
   size is now derived from the desired CLIENT size via `AdjustWindowRectEx`.
6. **Console window**: `#![windows_subsystem = "windows"]` added (single window,
   no black console).
7. **Toolbar glyphs**: the default GUI font cannot render ▶/●/≡; the buttons are
   now drawn with GDI primitives (Ellipse/Polygon/FillRect) plus labels.
8. **Hint strip overlapped the buttons**: the strip is now a separate bar below
   the toolbar.
9. **Menu + modal dialogs**: the context menu (TrackPopupMenu) is itself a modal
   loop; opening the number prompt/about box from a command delivered inside it
   corrupted the menu (items and buttons vanished). Menu commands are now
   deferred until the menu loop has finished (menu_open + pending_menu_cmd)
   and the toolbar is force-repainted after any modal dialog.
10. **Show hotkey**: Ctrl+Shift+Alt+S raises the toolbar when hidden, minimized
    or off-screen (a fullscreen game covers even topmost windows).


## 11.3 Verified defects in the original software (fixed in the port)

- Tail trimming after the stop click only works for the left button.
- In 100x mode a right-click clears the `DAT_00406d18` flag (move bursts can
  continue after a click) — kept for parity, documented in `plan.rs`.
- The custom speed prompt claims "(1-100)" but the code accepts 1..1000.
- A compiled exe with loop marker 0 never plays.
- The target file is deleted before saving (partial-write risk).
- The hotkey re-triggers every 50 ms while held.

## 12. License / attribution

Original: TinyTask 1.77 — "Copyright © 2019, All Rights Reserved" (freeware).
Port: a rewrite in Rust; **behavior-compatible** (the `.rec` format and behavior
are byte-identical). The original binary is never distributed; it was analyzed
locally only. The license of the Rust code is the repository's choice
(recommendation: MIT + the attribution note above).