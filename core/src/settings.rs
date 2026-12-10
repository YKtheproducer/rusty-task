//! Playback speed semantics and the INI settings model (PARITY.md §6, §8).

/// The internal speed value the original stores in the INI (`speed` key).
///
/// | value | label    | delay applied to the recorded gap |
/// |-------|----------|------------------------------------|
/// | 0     | "1x"     | unchanged                          |
/// | 1     | "½x"     | ×2                                 |
/// | 2     | "2x"     | ÷2                                 |
/// | 3..99 | "%dx"    | ÷N                                 |
/// | 100   | "100x"   | fast-forward burst mode            |
/// | 1..=1000 via the custom dialog ("1..100" text, clamped at 1000) |
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Speed {
    /// "1x" — as recorded.
    Normal,
    /// "½x" — half speed.
    Half,
    /// "Nx" for N in 2..=99.
    Fast(u32),
    /// "100x" — mouse-move fast-forward.
    Max,
}

impl Speed {
    pub fn from_internal(value: u32) -> Self {
        match value {
            0 => Speed::Normal,
            1 => Speed::Half,
            2..=99 => Speed::Fast(value),
            _ => Speed::Max,
        }
    }

    pub fn to_internal(self) -> u32 {
        match self {
            Speed::Normal => 0,
            Speed::Half => 1,
            Speed::Fast(n) => n,
            Speed::Max => 100,
        }
    }

    pub fn label(self) -> String {
        match self {
            Speed::Normal => "Play Speed: 1x".to_string(),
            Speed::Half => "Play Speed: ½x".to_string(),
            Speed::Fast(n) => format!("Play Speed: {}x", n),
            Speed::Max => "Play Speed: 100x".to_string(),
        }
    }

    /// Scale a recorded gap (ms) exactly like `FUN_004034c6`.
    pub fn delay_ms(self, recorded_gap: u32) -> u32 {
        match self {
            Speed::Normal => recorded_gap,
            Speed::Half => recorded_gap.saturating_mul(2),
            Speed::Fast(n) => recorded_gap / n.max(1),
            Speed::Max => 1,
        }
    }
}


/// How the player advances between steps.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PlaybackMode {
    /// Fixed recorded timing (classic TinyTask behaviour).
    Classic,
    /// Wait for screen visuals instead of fixed delays (advanced mode).
    Advanced,
}

impl Default for PlaybackMode {
    fn default() -> Self {
        PlaybackMode::Classic
    }
}

/// Hotkey selection shared by record/play.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Hotkey {
    CtrlShiftAlt(char),
    PrintScreen,
    F8,
    F12,
}

impl Hotkey {
    pub fn from_ini(v: u32) -> Self {
        match v {
            1 => Hotkey::PrintScreen,
            8 => Hotkey::F8,
            12 => Hotkey::F12,
            _ => Hotkey::CtrlShiftAlt(if v == 0 { 'R' } else { 'P' }),
        }
    }

    pub fn label(self) -> String {
        match self {
            Hotkey::CtrlShiftAlt('R') => "Control + Shift + Alt + R".to_string(),
            Hotkey::CtrlShiftAlt(_) => "Control + Shift + Alt + P".to_string(),
            Hotkey::PrintScreen => "Print Screen".to_string(),
            Hotkey::F8 => "F8".to_string(),
            Hotkey::F12 => "F12".to_string(),
        }
    }
}

/// All `[TinyTask]` INI keys with the original's defaults.
#[derive(Clone, PartialEq, Debug)]
pub struct Settings {
    pub window_x: i32,
    pub window_y: i32,
    pub speed: Speed,
    pub speed_custom: u32,
    pub record_key: u32,
    pub play_key: u32,
    /// Default on: a six-button toolbar is useless buried under a browser or a
    /// game window, so Rusty Task starts "always on top" (toggleable).
    pub topmost: bool,
    pub hide_captions: bool,
    pub toolbar_padding: u32,
    pub toolbar_image: String,
    pub playback_loops: u32,
    pub continuous_playback: bool,
    pub keep_visible: bool,
    pub sample_ms: Option<u32>,
    pub mode: PlaybackMode,
    pub vision_timeout_ms: u64,
    pub vision_threshold: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            window_x: i32::MIN, // sentinel: center
            window_y: i32::MIN,
            speed: Speed::Normal,
            speed_custom: 8,
            record_key: 0,
            play_key: 0,
            topmost: true,
            hide_captions: false,
            toolbar_padding: 5,
            toolbar_image: String::new(),
            playback_loops: 0,
            continuous_playback: false,
            keep_visible: true,
            sample_ms: None,
            mode: PlaybackMode::Classic,
            vision_timeout_ms: 8000,
            vision_threshold: 0.85,
        }
    }
}

impl Settings {
    pub fn speed_custom_effective(&self) -> u32 {
        // The original clamps: <1 → 1, >1000 → 1000.
        self.speed_custom.clamp(1, 1000)
    }

    /// Effective custom speed is used as the internal value directly, which
    /// means a custom multiplier of **1 behaves like ½x** (documented quirk).
    pub fn custom_speed(&self) -> Speed {
        Speed::from_internal(self.speed_custom_effective())
    }

    pub fn loops_display(&self) -> u32 {
        if self.playback_loops < 2 {
            1
        } else {
            self.playback_loops
        }
    }
}
