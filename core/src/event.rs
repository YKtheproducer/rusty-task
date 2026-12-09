//! The 20-byte event record and the raw `.rec` container.
//!
//! Verified against the shipped binary (see PARITY.md §3):
//! `.rec` is a plain little-endian array of 20-byte records with **no header**.

/// Bytes per event record.
pub const EVENT_LEN: usize = 20;
/// Buffer growth step used while recording (parity: 0x4e20 bytes).
pub const GROW_CHUNK: usize = 20_000;
/// Slack allocated when loading a recording (parity: 0x1000 bytes, zeroed).
pub const LOAD_SLACK: usize = 0x1000;

/// Message ids match the Win32 values the original used.
pub mod ty {
    pub const KEY_DOWN: u32 = 0x100;
    /// Vision wait (Advanced mode): data1 = template asset id, data2 = timeout ms.
    /// Unknown types are skipped by the original player too, so .rec files with
    /// visual waits stay loadable by TinyTask 1.77.
    pub const VISUAL_WAIT: u32 = 0x300;
    pub const KEY_UP: u32 = 0x101;
    pub const MOUSE_MOVE: u32 = 0x200;
    pub const L_DOWN: u32 = 0x201;
    pub const L_UP: u32 = 0x202;
    pub const R_DOWN: u32 = 0x204;
    pub const R_UP: u32 = 0x205;
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EventType {
    KeyDown,
    KeyUp,
    MouseMove,
    LeftDown,
    LeftUp,
    RightDown,
    RightUp,
}

impl EventType {
    pub fn from_raw(v: u32) -> Option<Self> {
        match v {
            ty::KEY_DOWN => Some(Self::KeyDown),
            ty::KEY_UP => Some(Self::KeyUp),
            ty::MOUSE_MOVE => Some(Self::MouseMove),
            ty::L_DOWN => Some(Self::LeftDown),
            ty::L_UP => Some(Self::LeftUp),
            ty::R_DOWN => Some(Self::RightDown),
            ty::R_UP => Some(Self::RightUp),
            _ => None,
        }
    }

    pub fn to_raw(self) -> u32 {
        match self {
            Self::KeyDown => ty::KEY_DOWN,
            Self::KeyUp => ty::KEY_UP,
            Self::MouseMove => ty::MOUSE_MOVE,
            Self::LeftDown => ty::L_DOWN,
            Self::LeftUp => ty::L_UP,
            Self::RightDown => ty::R_DOWN,
            Self::RightUp => ty::R_UP,
        }
    }

    pub fn is_mouse_button(self) -> bool {
        matches!(
            self,
            Self::LeftDown | Self::LeftUp | Self::RightDown | Self::RightUp
        )
    }
}

/// One input event, byte-identical layout with the original.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Event {
    pub ty: u32,
    pub data1: u32,
    pub data2: u32,
    pub tick: u32,
    pub hwnd: u32,
}

impl Event {
    pub const fn new(ty: u32, data1: u32, data2: u32, tick: u32, hwnd: u32) -> Self {
        Self { ty, data1, data2, tick, hwnd }
    }

    pub fn from_bytes(b: &[u8]) -> Self {
        debug_assert!(b.len() >= EVENT_LEN);
        Self {
            ty: u32::from_le_bytes([b[0], b[1], b[2], b[3]]),
            data1: u32::from_le_bytes([b[4], b[5], b[6], b[7]]),
            data2: u32::from_le_bytes([b[8], b[9], b[10], b[11]]),
            tick: u32::from_le_bytes([b[12], b[13], b[14], b[15]]),
            hwnd: u32::from_le_bytes([b[16], b[17], b[18], b[19]]),
        }
    }

    pub fn to_bytes(&self) -> [u8; EVENT_LEN] {
        let mut out = [0u8; EVENT_LEN];
        out[0..4].copy_from_slice(&self.ty.to_le_bytes());
        out[4..8].copy_from_slice(&self.data1.to_le_bytes());
        out[8..12].copy_from_slice(&self.data2.to_le_bytes());
        out[12..16].copy_from_slice(&self.tick.to_le_bytes());
        out[16..20].copy_from_slice(&self.hwnd.to_le_bytes());
        out
    }

    /// vk + (scan << 8) payload for key events.
    pub fn key(vk: u32, scan: u32, down: bool, tick: u32, hwnd: u32) -> Self {
        Self::new(
            if down { ty::KEY_DOWN } else { ty::KEY_UP },
            vk | (scan << 8),
            scan,
            tick,
            hwnd,
        )
    }

    pub fn vk(&self) -> u32 {
        self.data1 & 0xFF
    }

    pub fn scan(&self) -> u32 {
        (self.data1 >> 8) & 0xFF
    }

    pub fn is_key(&self) -> bool {
        matches!(EventType::from_raw(self.ty), Some(EventType::KeyDown) | Some(EventType::KeyUp))
    }
}

/// Why a candidate `.rec` would trip the original's "not a valid recording"
/// warning (PARITY.md §3). `None` means it loads silently.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct LoadIssue {
    pub size_is_small: bool,
    pub first_byte_nonzero: bool,
    pub misaligned: bool,
}

impl LoadIssue {
    pub fn any(&self) -> bool {
        self.size_is_small || self.first_byte_nonzero || self.misaligned
    }
}

/// Mirrors `FUN_00402f8e`: invalid iff (size < 2) || (first byte != 0) || (size % 20 != 0).
pub fn inspect_load(bytes: &[u8]) -> Option<LoadIssue> {
    let size_is_small = bytes.len() < 2;
    let first_byte_nonzero = !size_is_small && bytes[0] != 0;
    let misaligned = bytes.len() % EVENT_LEN != 0;
    if size_is_small || first_byte_nonzero || misaligned {
        Some(LoadIssue { size_is_small, first_byte_nonzero, misaligned })
    } else {
        None
    }
}

/// Strict parse used by the port's own loader.
pub fn events_from_bytes(bytes: &[u8]) -> Result<Vec<Event>, LoadIssue> {
    match inspect_load(bytes) {
        Some(issue) => Err(issue),
        None => Ok((0..bytes.len() / EVENT_LEN)
            .map(|i| Event::from_bytes(&bytes[i * EVENT_LEN..]))
            .collect()),
    }
}

pub fn events_to_bytes(events: &[Event]) -> Vec<u8> {
    let mut out = Vec::with_capacity(events.len() * EVENT_LEN);
    for e in events {
        out.extend_from_slice(&e.to_bytes());
    }
    out
}