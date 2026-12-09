//! Recording buffer plus the two transformations the original applies to the
//! raw poll stream (stop-click trimming and the window-title basename).

use crate::event::{ty, Event, EventType, EVENT_LEN, GROW_CHUNK, LOAD_SLACK};

#[derive(Clone, Debug, Default)]
pub struct Recording {
    pub events: Vec<Event>,
    /// Milliseconds from the recording start (derived from absolute ticks).
    pub duration_ms: u32,
    /// Display title: the recording's file name (basename), if any.
    pub title: String,
    /// Allocation size the original would report for the event buffer.
    capacity_bytes: usize,
}

impl Recording {
    pub fn new() -> Self {
        Self { events: Vec::with_capacity(GROW_CHUNK / EVENT_LEN), duration_ms: 0, title: String::new(), capacity_bytes: GROW_CHUNK }
    }

    pub fn from_events(events: Vec<Event>) -> Self {
        let duration_ms = events.last().map(|e| e.tick).unwrap_or(0)
            .saturating_sub(events.first().map(|e| e.tick).unwrap_or(0));
        Self { events, duration_ms, title: String::new(), capacity_bytes: LOAD_SLACK }
    }

    pub fn len(&self) -> usize {
        self.events.len()
    }

    pub fn is_empty(&self) -> bool {
        self.events.is_empty()
    }

    /// Absolute tick of the first event — the reference used for every later tick.
    pub fn start_tick(&self) -> Option<u32> {
        self.events.first().map(|e| e.tick)
    }

    /// Grow policy of the original recorder: at least `100` more events of headroom.
    pub fn ensure_capacity(&mut self, count: usize) {
        let need_bytes = count * EVENT_LEN;
        if self.capacity_bytes < need_bytes {
            self.capacity_bytes += GROW_CHUNK;
        }
    }

    /// PARITY.md §4.3 — drop the trailing tail up to and including the left
    /// button-down on our own toolbar window (the user's stop click), walking
    /// backwards. Empty (type 0) records also stop the walk.
    pub fn trim_stop_click(&mut self, own_hwnd: u32) {
        let mut i = self.events.len();
        while i > 0 {
            i -= 1;
            let e = self.events[i];
            if e.ty == 0 {
                break;
            }
            if e.ty == ty::L_DOWN && e.hwnd == own_hwnd {
                self.events.truncate(i);
                return;
            }
        }
    }

    pub fn file_name(&self) -> String {
        self.title.rsplit(['\\', '/']).next().unwrap_or("").to_string()
    }

    pub fn events_of_window(&self, hwnd: u32) -> impl Iterator<Item = &Event> {
        self.events.iter().filter(move |e| e.hwnd == hwnd)
    }

    pub fn summary(&self) -> String {
        let mut kinds = [0usize; 7];
        for e in &self.events {
            let idx = match EventType::from_raw(e.ty) {
                Some(EventType::KeyDown) => 0,
                Some(EventType::KeyUp) => 1,
                Some(EventType::MouseMove) => 2,
                Some(EventType::LeftDown) => 3,
                Some(EventType::LeftUp) => 4,
                Some(EventType::RightDown) => 5,
                Some(EventType::RightUp) => 6,
                None => continue,
            };
            kinds[idx] += 1;
        }
        format!(
            "{} events ({:.1}s): {}↓ {}↑ {}move {}L↓ {}L↑ {}R↓ {}R↑",
            self.events.len(),
            self.duration_ms as f64 / 1000.0,
            kinds[0], kinds[1], kinds[2], kinds[3], kinds[4], kinds[5], kinds[6]
        )
    }
}

/// mm:ss used by the original window titles.
pub fn format_clock(ms: u32) -> String {
    let total = ms / 1000;
    format!("REC {:02}:{:02}", total / 60, total % 60)
}