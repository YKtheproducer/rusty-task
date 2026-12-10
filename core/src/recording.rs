//! Recording buffer plus the two transformations the original applies to the
//! raw poll stream (stop-click trimming and the window-title basename).

use std::path::{Path, PathBuf};
use crate::event::{ty, Event, EventType, EVENT_LEN, GROW_CHUNK, LOAD_SLACK};
use crate::vision::Template;

#[derive(Clone, Debug, Default)]
pub struct Recording {
    pub events: Vec<Event>,
    /// Milliseconds from the recording start (derived from absolute ticks).
    pub duration_ms: u32,
    /// Display title: the recording's file name (basename), if any.
    pub title: String,
    /// Visual-wait templates referenced by `ty::VISUAL_WAIT` events.
    pub visual_waits: Vec<Template>,
    /// Allocation size the original would report for the event buffer.
    capacity_bytes: usize,
}

impl Recording {
    pub fn new() -> Self {
        Self {
            events: Vec::with_capacity(GROW_CHUNK / EVENT_LEN),
            duration_ms: 0,
            title: String::new(),
            visual_waits: Vec::new(),
            capacity_bytes: GROW_CHUNK,
        }
    }

    pub fn from_events(events: Vec<Event>) -> Self {
        let duration_ms = events.last().map(|e| e.tick).unwrap_or(0)
            .saturating_sub(events.first().map(|e| e.tick).unwrap_or(0));
        Self {
            events,
            duration_ms,
            title: String::new(),
            visual_waits: Vec::new(),
            capacity_bytes: LOAD_SLACK,
        }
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

    /// Remove the recorded stop-hotkey downs from the recent input suffix.
    /// A modifier held earlier remains part of the recording.
    pub fn trim_stop_hotkey(&mut self, hotkey: u32) {
        let trigger = match hotkey {
            0 => 0x52, // Ctrl+Shift+Alt+R
            1 => 0x2C, // Print Screen
            8 => 0x77, // F8
            12 => 0x7B, // F12
            _ => return,
        };
        let oldest = self.duration_ms.saturating_sub(250);
        let Some(trigger_index) = self.events.iter().rposition(|event| {
            event.tick >= oldest && event.ty == ty::KEY_DOWN && event.vk() == trigger
        }) else {
            return;
        };

        // Collect the trigger and nearby, contiguous modifier downs. A pause
        // or any unrelated input marks the start of a separate gesture.
        let mut removed = [false; 256];
        removed[trigger as usize] = true;
        let mut from = trigger_index;
        if hotkey == 0 {
            let earliest = self.events[trigger_index].tick.saturating_sub(100);
            for (index, event) in self.events[..trigger_index].iter().enumerate().rev() {
                let vk = event.vk() as usize;
                if event.ty != ty::KEY_DOWN || event.tick < earliest
                    || !matches!(vk, 0x10..=0x12 | 0xA0..=0xA5) || removed[vk]
                {
                    break;
                }
                removed[vk] = true;
                from = index;
            }
        }
        self.events.drain(from..=trigger_index);
        let mut index = from;
        self.events.retain(|event| {
            if index > 0 {
                index -= 1;
                return true;
            }
            let vk = event.vk() as usize;
            event.ty != ty::KEY_UP || !std::mem::take(&mut removed[vk])
        });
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


// ------------------------------------------------------------------ assets

impl Recording {
    /// Add a visual-wait template and append its event at the end of the
    /// recording. Returns the asset id.
    pub fn push_visual_wait(&mut self, template: Template, timeout_ms: u32) -> usize {
        let id = self.visual_waits.len();
        self.visual_waits.push(template);
        let tick = self.events.last().map(|e| e.tick).unwrap_or(0) + 1;
        self.events.push(Event::new(
            ty::VISUAL_WAIT,
            id as u32,
            timeout_ms,
            tick,
            0,
        ));
        id
    }

    pub fn template_for(&self, id: u32) -> Option<&Template> {
        self.visual_waits.get(id as usize)
    }

    /// Template sidecar path: `<stem>.waitNN.png` next to the `.rec`.
    fn asset_path(stem: &Path, id: usize) -> PathBuf {
        let mut p = stem.as_os_str().to_os_string();
        p.push(format!(".wait{:02}.png", id));
        PathBuf::from(p)
    }

    /// Write every template next to a `.rec` file.
    pub fn save_visual_waits(&self, rec_path: &Path) -> std::io::Result<()> {
        // clear old sidecars first
        self.clear_visual_waits(rec_path)?;
        let stem = rec_path.with_extension("");
        for (id, t) in self.visual_waits.iter().enumerate() {
            t.save_png(&Self::asset_path(&stem, id))?;
        }
        Ok(())
    }

    pub fn clear_visual_waits(&self, rec_path: &Path) -> std::io::Result<()> {
        let stem = rec_path.with_extension("");
        for id in 0..64 {
            let p = Self::asset_path(&stem, id);
            if p.exists() {
                std::fs::remove_file(p)?;
            }
        }
        Ok(())
    }

    /// Load templates that belong to a `.rec` file (missing ones are skipped).
    pub fn load_visual_waits(rec_path: &Path) -> Vec<Template> {
        let stem = rec_path.with_extension("");
        let mut out = Vec::new();
        for id in 0..64 {
            let p = Self::asset_path(&stem, id);
            if !p.exists() {
                break;
            }
            match Template::load_png(&p, &format!("wait{:02}", id)) {
                Ok(t) => out.push(t),
                Err(_) => break,
            }
        }
        out
    }
}
