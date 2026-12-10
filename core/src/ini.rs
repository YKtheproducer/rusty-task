//! `[RustyTask]` INI reading/writing, byte-compatible with the original's
//! `GetPrivateProfile*` output, but with atomic replacement (PARITY.md §8).

use std::fs;
use std::path::Path;

use crate::settings::{Settings, Speed};

pub const SECTION: &str = "RustyTask";

/// Parse the flat `key=value` mapping. Unknown keys ignored, like the original.
pub fn parse(text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with(';') || line.starts_with('#') || line.starts_with('[')
        {
            continue;
        }
        if let Some(eq) = line.find('=') {
            let k = line[..eq].trim().to_string();
            let v = line[eq + 1..].trim().to_string();
            if !k.is_empty() {
                out.push((k, v));
            }
        }
    }
    out
}

fn get<'a>(pairs: &'a [(String, String)], key: &str) -> Option<&'a str> {
    pairs.iter().rev().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
}

fn get_int(pairs: &[(String, String)], key: &str, default: i64) -> i64 {
    get(pairs, key).and_then(|v| v.trim().parse::<i64>().ok()).unwrap_or(default)
}

pub fn load_from_text(text: &str) -> Settings {
    let pairs = parse(text);
    let mut s = Settings::default();
    s.window_x = get_int(&pairs, "window_x", i32::MIN as i64) as i32;
    s.window_y = get_int(&pairs, "window_y", i32::MIN as i64) as i32;
    s.speed = Speed::from_internal(get_int(&pairs, "speed", 0) as u32);
    s.speed_custom = get_int(&pairs, "speed_custom", 8).clamp(1, 1000) as u32;
    s.record_key = get_int(&pairs, "record_key", 0) as u32;
    s.play_key = get_int(&pairs, "play_key", 0) as u32;
    s.topmost = get_int(&pairs, "topmost", 1) != 0;
    s.hide_captions = get_int(&pairs, "hide_captions", 0) != 0;
    s.toolbar_padding = get_int(&pairs, "toolbar_padding", 5).clamp(0, 255) as u32;
    if let Some(v) = get(&pairs, "toolbar_image") {
        s.toolbar_image = v.to_string();
    }
    let loops = get_int(&pairs, "playback_loops", 0);
    s.playback_loops = loops.max(0) as u32;
    s.continuous_playback = get_int(&pairs, "continuous_playback", 0) != 0;
    s.keep_visible = get_int(&pairs, "keep_visible", 1) != 0;
    s.sample_ms = get(&pairs, "sample_ms")
        .and_then(|value| value.parse::<u32>().ok())
        .map(|value| value.clamp(1, 100));
    s.mode = match get_int(&pairs, "mode", 0) {
        1 => crate::settings::PlaybackMode::Advanced,
        _ => crate::settings::PlaybackMode::Classic,
    };
    s.vision_timeout_ms = get_int(&pairs, "vision_timeout_ms", 8000).max(200) as u64;
    s.vision_threshold = (get_int(&pairs, "vision_threshold_pct", 85).clamp(50, 99) as f32) / 100.0;
    s
}

pub fn load(path: &Path) -> Settings {
    match fs::read(path) {
        Ok(bytes) => {
            // The original uses ANSI; accept both and never fail.
            let text = String::from_utf8_lossy(&bytes);
            load_from_text(&text)
        }
        Err(_) => Settings::default(),
    }
}

/// Render the INI exactly like the original's shutdown path (decimal ints).
pub fn render(s: &Settings) -> String {
    let mut out = String::new();
    out.push_str(&format!("[{}]\n", SECTION));
    out.push_str(&format!("window_x={}\n", s.window_x));
    out.push_str(&format!("window_y={}\n", s.window_y));
    out.push_str(&format!("speed={}\n", s.speed.to_internal()));
    out.push_str(&format!("speed_custom={}\n", s.speed_custom_effective()));
    out.push_str(&format!("record_key={}\n", s.record_key & 0xFF));
    out.push_str(&format!("play_key={}\n", s.play_key & 0xFF));
    out.push_str(&format!("topmost={}\n", u8::from(s.topmost)));
    out.push_str(&format!("hide_captions={}\n", u8::from(s.hide_captions)));
    out.push_str(&format!("toolbar_padding={}\n", s.toolbar_padding & 0xFF));
    out.push_str(&format!("toolbar_image={}\n", s.toolbar_image));
    out.push_str(&format!("playback_loops={}\n", s.playback_loops));
    out.push_str(&format!(
        "continuous_playback={}\n",
        u8::from(s.continuous_playback)
    ));
    out.push_str(&format!("keep_visible={}\n", u8::from(s.keep_visible)));
    if let Some(sample_ms) = s.sample_ms {
        out.push_str(&format!("sample_ms={sample_ms}\n"));
    }
    out.push_str(&format!("mode={}\n", match s.mode {
        crate::settings::PlaybackMode::Advanced => 1,
        crate::settings::PlaybackMode::Classic => 0,
    }));
    out.push_str(&format!("vision_timeout_ms={}\n", s.vision_timeout_ms));
    out.push_str(&format!("vision_threshold_pct={}\n", (s.vision_threshold * 100.0).round() as i64));
    out
}

/// Atomic write: temp file next to the target + rename (no truncation window).
pub fn save(path: &Path, s: &Settings) -> std::io::Result<()> {
    let text = render(s);
    let tmp = path.with_extension("ini.tmp");
    fs::write(&tmp, text.as_bytes())?;
    match fs::rename(&tmp, path) {
        Ok(()) => Ok(()),
        Err(_) => fs::write(path, text.as_bytes()),
    }
}