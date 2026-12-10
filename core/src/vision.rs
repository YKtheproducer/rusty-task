//! Vision-driven playback support (Advanced mode).
//!
//! Instead of sleeping a fixed number of milliseconds between steps, the
//! player can wait until a piece of the screen matches a reference template
//! (or until an area changes). Everything here is headless and testable:
//! screen capture is injected through [`ScreenSource`] so the matcher and the
//! wait loop are exercised by deterministic unit tests.

use std::time::{Duration, Instant};

/// An 8-bit grayscale frame, row-major.
#[derive(Clone, Debug, PartialEq)]
pub struct GrayFrame {
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

impl GrayFrame {
    pub fn new(width: u32, height: u32, data: Vec<u8>) -> Self {
        assert_eq!(data.len(), (width as usize) * (height as usize));
        Self { width, height, data }
    }

    /// Luma conversion from RGBA (Windows bitmaps are BGRA).
    pub fn from_bgra(bgra: &[u8], width: u32, height: u32) -> Self {
        let n = (width as usize) * (height as usize);
        let mut out = vec![0u8; n];
        for i in 0..n {
            let b = bgra[i * 4] as u32;
            let g = bgra[i * 4 + 1] as u32;
            let r = bgra[i * 4 + 2] as u32;
            out[i] = ((r * 299 + g * 587 + b * 114) / 1000) as u8;
        }
        Self::new(width, height, out)
    }

    #[allow(clippy::needless_range_loop)]
    pub fn downscale(&self, factor: u32) -> Self {
        let factor = factor.max(1);
        if factor == 1 {
            return self.clone();
        }
        let w = (self.width / factor).max(1);
        let h = (self.height / factor).max(1);
        let mut out = vec![0u8; (w * h) as usize];
        for y in 0..h {
            for x in 0..w {
                let mut sum = 0u32;
                let mut cnt = 0u32;
                for dy in 0..factor {
                    let sy = y * factor + dy;
                    if sy >= self.height {
                        continue;
                    }
                    for dx in 0..factor {
                        let sx = x * factor + dx;
                        if sx >= self.width {
                            continue;
                        }
                        sum += self.data[(sy * self.width + sx) as usize] as u32;
                        cnt += 1;
                    }
                }
                out[(y * w + x) as usize] = if cnt == 0 {
                    0
                } else {
                    (sum / cnt) as u8
                };
            }
        }
        Self::new(w, h, out)
    }

    /// Mean absolute difference between two same-sized frames (0..255).
    pub fn mad(&self, other: &GrayFrame) -> f64 {
        debug_assert_eq!(self.width, other.width);
        debug_assert_eq!(self.height, other.height);
        let n = self.data.len().min(other.data.len());
        if n == 0 {
            return 0.0;
        }
        let mut sum = 0u64;
        for i in 0..n {
            sum += (self.data[i] as i32 - other.data[i] as i32).unsigned_abs() as u64;
        }
        sum as f64 / n as f64
    }

    pub fn crop(&self, x: u32, y: u32, w: u32, h: u32) -> Self {
        let x = x.min(self.width.saturating_sub(1));
        let y = y.min(self.height.saturating_sub(1));
        let w = w.min(self.width - x);
        let h = h.min(self.height - y);
        let mut out = vec![0u8; (w * h) as usize];
        for row in 0..h {
            let src = ((y + row) * self.width + x) as usize;
            out[(row * w) as usize..(row * w + w) as usize]
                .copy_from_slice(&self.data[src..src + w as usize]);
        }
        Self::new(w, h, out)
    }

    /// CRC32-free cheap content hash for change detection bookkeeping.
    pub fn checksum(&self) -> u64 {
        let mut h: u64 = 1469598103934665603;
        for &b in &self.data {
            h ^= b as u64;
            h = h.wrapping_mul(1099511628211);
        }
        h
    }
}

/// Region of interest on the screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

/// A reference image plus where it came from.
#[derive(Clone, Debug)]
pub struct Template {
    pub name: String,
    pub frame: GrayFrame,
}

/// A successful match: top-left corner and NCC score.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Match {
    pub x: i32,
    pub y: i32,
    pub score: f32,
}

/// Coarse-to-fine template matching:
/// 1. search a downscaled screen for candidate positions (cheap),
/// 2. refine the best candidates at full resolution (exact NCC).
///
/// Returns the best match when its score is at least `threshold`.
pub fn find_template(
    screen: &GrayFrame,
    template: &Template,
    region: Option<Rect>,
    threshold: f32,
) -> Option<Match> {
    find_template_while(screen, template, region, threshold, || true)
}

fn find_template_while(
    screen: &GrayFrame,
    template: &Template,
    region: Option<Rect>,
    threshold: f32,
    keep_searching: impl Fn() -> bool,
) -> Option<Match> {
    if template.frame.width == 0 || template.frame.height == 0 {
        return None;
    }
    let region = region.unwrap_or(Rect {
        x: 0,
        y: 0,
        w: screen.width as i32,
        h: screen.height as i32,
    });

    // clip the region to the screen
    let rx = region.x.max(0);
    let ry = region.y.max(0);
    let rw = region.x.saturating_add(region.w).min(screen.width as i32).saturating_sub(rx).max(0);
    let rh = region.y.saturating_add(region.h).min(screen.height as i32).saturating_sub(ry).max(0);
    if rw < template.frame.width as i32 || rh < template.frame.height as i32 {
        return None;
    }

    // coarse pass (8x) with squared-difference early exit to find candidates
    let coarse = 8u32;
    let cropped = (rx != 0 || ry != 0 || rw as u32 != screen.width || rh as u32 != screen.height)
        .then(|| screen.crop(rx as u32, ry as u32, rw as u32, rh as u32));
    let search = cropped.as_ref().unwrap_or(screen);
    let screen_c = search.downscale(coarse);
    let tmpl_c = template.frame.downscale(coarse);
    if screen_c.width < tmpl_c.width || screen_c.height < tmpl_c.height {
        return find_template_exact(
            screen,
            template,
            rx as u32,
            ry as u32,
            rw as u32,
            rh as u32,
            threshold,
            keep_searching,
        );
    }

    let max_x = screen_c.width - tmpl_c.width;
    let max_y = screen_c.height - tmpl_c.height;
    // keep the best coarse candidates (lowest SSD wins; ties by position)
    let mut best: Vec<(u32, u32, u64)> = Vec::new();
    let mut worst_best: u64 = u64::MAX;
    for cy in 0..=max_y {
        if !keep_searching() {
            return None;
        }
        for cx in 0..=max_x {
            let ssd = ssd_early(&screen_c, &tmpl_c, cx, cy, worst_best);
            let Some(ssd) = ssd else { continue };
            best.push((cx, cy, ssd));
            if best.len() > 4 {
                // drop the worst, recompute the bound
                best.sort_by(|a, b| a.2.cmp(&b.2));
                best.truncate(4);
                worst_best = best.last().unwrap().2;
            }
        }
    }
    if best.is_empty() {
        return None;
    }
    best.sort_by(|a, b| a.2.cmp(&b.2));
    let candidates: Vec<(u32, u32)> = best
        .into_iter()
        .take(4)
        .map(|(cx, cy, _)| (cx * coarse, cy * coarse))
        .collect();

    // multi-scale refine: half resolution first (cheap), full-resolution
    // polish around the winner. A full-resolution sweep of the whole window is
    // far too slow for a 60 ms polling loop.
    let screen_half = screen.downscale(2);
    let tmpl_half = template.frame.downscale(2);
    let rx = rx as u32;
    let ry = ry as u32;
    let last_x = rx + rw as u32 - template.frame.width;
    let last_y = ry + rh as u32 - template.frame.height;
    let mut best: Option<Match> = None;
    for &(ox, oy) in &candidates {
        let sx0 = rx + ox;
        let sy0 = ry + oy;
        let span = coarse / 2 + 2;
        // Keep the half-resolution grid aligned to the screen. Include the
        // nearest cell on either side of the ROI for odd pixel origins.
        let hmin_x = (sx0 / 2).saturating_sub(span).max(rx / 2);
        let hmin_y = (sy0 / 2).saturating_sub(span).max(ry / 2);
        let hmax_x = ((sx0 + template.frame.width + span * 2) / 2)
            .min(last_x.div_ceil(2))
            .min(screen_half.width.saturating_sub(tmpl_half.width));
        let hmax_y = ((sy0 + template.frame.height + span * 2) / 2)
            .min(last_y.div_ceil(2))
            .min(screen_half.height.saturating_sub(tmpl_half.height));
        let mut best_half: Option<Match> = None;
        for fy in hmin_y..=hmax_y {
            if !keep_searching() {
                return None;
            }
            for fx in hmin_x..=hmax_x {
                if let Some(score) = ncc_at(&screen_half, &tmpl_half, fx, fy) {
                    if best_half.map(|b| score > b.score).unwrap_or(true) {
                        best_half = Some(Match {
                            x: (fx * 2) as i32,
                            y: (fy * 2) as i32,
                            score,
                        });
                    }
                }
            }
        }
        let Some(cand) = best_half else { continue };
        // full-resolution polish in a small window around the half-res hit
        let pmin_x = (cand.x as u32).saturating_sub(1).max(rx);
        let pmin_y = (cand.y as u32).saturating_sub(1).max(ry);
        let pmax_x = (cand.x as u32 + 1).min(last_x);
        let pmax_y = (cand.y as u32 + 1).min(last_y);
        for fy in pmin_y..=pmax_y {
            if !keep_searching() {
                return None;
            }
            for fx in pmin_x..=pmax_x {
                if let Some(score) = ncc_at(screen, &template.frame, fx, fy) {
                    if best.map(|b| score > b.score).unwrap_or(true) {
                        best = Some(Match {
                            x: fx as i32,
                            y: fy as i32,
                            score,
                        });
                    }
                }
            }
        }
    }
    best.filter(|m| m.score >= threshold)
}

/// Exact (slow) search used when the template is too large for the coarse pass.
fn find_template_exact(
    screen: &GrayFrame,
    template: &Template,
    rx: u32,
    ry: u32,
    rw: u32,
    rh: u32,
    threshold: f32,
    keep_searching: impl Fn() -> bool,
) -> Option<Match> {
    let max_x = (rx + rw).saturating_sub(template.frame.width);
    let max_y = (ry + rh).saturating_sub(template.frame.height);
    let mut best: Option<Match> = None;
    for y in ry..=max_y {
        if !keep_searching() {
            return None;
        }
        for x in rx..=max_x {
            if let Some(score) = ncc_at(screen, &template.frame, x, y) {
                if best.map(|b| score > b.score).unwrap_or(true) {
                    best = Some(Match { x: x as i32, y: y as i32, score });
                }
            }
        }
    }
    best.filter(|m| m.score >= threshold)
}

/// Squared-difference distance at one offset with early exit: returns None as
/// soon as the running sum exceeds `bound` (used to prune the coarse pass).
fn ssd_early(screen: &GrayFrame, tmpl: &GrayFrame, ox: u32, oy: u32, bound: u64) -> Option<u64> {
    let tw = tmpl.width as usize;
    let th = tmpl.height as usize;
    if ox + tw as u32 > screen.width || oy + th as u32 > screen.height {
        return None;
    }
    let mut acc: u64 = 0;
    let sw = screen.width as usize;
    for row in 0..th {
        let base = (oy as usize + row) * sw + ox as usize;
        let tbase = row * tw;
        for col in 0..tw {
            let d = screen.data[base + col] as i32 - tmpl.data[tbase + col] as i32;
            acc += (d * d) as u64;
            if acc > bound {
                return None;
            }
        }
    }
    Some(acc)
}

/// Zero-mean normalised cross correlation at one offset.
fn ncc_at(screen: &GrayFrame, tmpl: &GrayFrame, ox: u32, oy: u32) -> Option<f32> {
    let tw = tmpl.width as usize;
    let th = tmpl.height as usize;
    if ox + tw as u32 > screen.width || oy + th as u32 > screen.height {
        return None;
    }
    let n = (tw * th) as f64;
    let mut s = 0f64;
    let mut t = 0f64;
    for row in 0..th {
        let base = (oy as usize + row) * screen.width as usize + ox as usize;
        let tbase = row * tw;
        s += sum_abs(&screen.data[base..base + tw]);
        t += sum_abs(&tmpl.data[tbase..tbase + tw]);
    }
    let sm = s / n;
    let tm = t / n;
    let mut num = 0f64;
    let mut sd = 0f64;
    let mut td = 0f64;
    for row in 0..th {
        let base = (oy as usize + row) * screen.width as usize + ox as usize;
        let tbase = row * tw;
        for col in 0..tw {
            let a = screen.data[base + col] as f64 - sm;
            let b = tmpl.data[tbase + col] as f64 - tm;
            num += a * b;
            sd += a * a;
            td += b * b;
        }
    }
    let den = (sd * td).sqrt();
    if den < 1e-6 {
        // degenerate: both areas are flat (e.g. a solid-colour template on a
        // solid background). Score by mean agreement instead of NaN.
        if sd < 1e-6 && td < 1e-6 {
            return Some(if (sm - tm).abs() < 8.0 { 1.0 } else { 0.0 });
        }
        return None;
    }
    Some((num / den) as f32)
}

fn sum_abs(data: &[u8]) -> f64 {
    data.iter().map(|&b| b as f64).sum()
}

/// What the player waits for.
#[derive(Clone, Debug)]
pub enum WaitTarget {
    /// Wait until the template appears.
    Appear(Template),
    /// Wait until the area stops matching this reference frame.
    Change(GrayFrame),
}

#[derive(Clone, Copy, Debug)]
pub struct WaitOptions {
    pub interval_ms: u64,
    pub timeout_ms: u64,
    pub threshold: f32,
    pub region: Option<Rect>,
}

impl Default for WaitOptions {
    fn default() -> Self {
        Self { interval_ms: 60, timeout_ms: 5000, threshold: 0.82, region: None }
    }
}

#[derive(Clone, Debug)]
pub enum WaitOutcome {
    Found(Match),
    Changed,
    Timeout { elapsed_ms: u64, polls: u32 },
}

/// Screen capture source (implemented by the Win32 layer; faked in tests).
pub trait ScreenSource {
    fn grab(&mut self) -> GrayFrame;
}

/// Wait for the target to appear/change, polling every `interval_ms`.
pub fn wait_for<S: ScreenSource>(
    source: &mut S,
    target: &WaitTarget,
    opts: &WaitOptions,
) -> WaitOutcome {
    let wait = |duration| {
        if duration != Duration::ZERO {
            std::thread::sleep(duration);
        }
        true
    };
    match target {
        WaitTarget::Appear(template) => wait_for_appearance(source, template, opts, wait),
        WaitTarget::Change(reference) => poll_for(source, opts, &wait, |frame| {
            let region = opts.region.unwrap_or(Rect {
                x: 0,
                y: 0,
                w: frame.width as i32,
                h: frame.height as i32,
            });
            let rx = region.x.max(0) as u32;
            let ry = region.y.max(0) as u32;
            let rw = (region.w as u32).min(frame.width.saturating_sub(rx));
            let rh = (region.h as u32).min(frame.height.saturating_sub(ry));
            let cropped = frame.crop(rx, ry, rw, rh);
            let reference_cropped = reference.crop(rx, ry, rw, rh);
            (cropped.mad(&reference_cropped) > 3.0).then_some(WaitOutcome::Changed)
        }),
    }
    .expect("non-cancellable wait returned early")
}

/// Wait for a borrowed template. The wait callback returns false when cancelled
/// and is called with zero duration to check cancellation during matching.
pub fn wait_for_appearance<S: ScreenSource>(
    source: &mut S,
    template: &Template,
    opts: &WaitOptions,
    wait: impl Fn(Duration) -> bool,
) -> Option<WaitOutcome> {
    poll_for(source, opts, &wait, |frame| {
        find_template_while(frame, template, opts.region, opts.threshold, || wait(Duration::ZERO))
            .map(WaitOutcome::Found)
    })
}

fn poll_for<S: ScreenSource>(
    source: &mut S,
    opts: &WaitOptions,
    wait: &impl Fn(Duration) -> bool,
    evaluate: impl Fn(&GrayFrame) -> Option<WaitOutcome>,
) -> Option<WaitOutcome> {
    let start = Instant::now();
    let timeout = Duration::from_millis(opts.timeout_ms);
    let interval = Duration::from_millis(opts.interval_ms);
    let mut polls = 0u32;
    loop {
        if !wait(Duration::ZERO) {
            return None;
        }
        let frame = source.grab();
        polls = polls.saturating_add(1);
        if !wait(Duration::ZERO) {
            return None;
        }
        let outcome = evaluate(&frame);
        if !wait(Duration::ZERO) {
            return None;
        }
        if outcome.is_some() {
            return outcome;
        }
        let elapsed = start.elapsed();
        if elapsed >= timeout {
            return Some(WaitOutcome::Timeout {
                elapsed_ms: elapsed.as_millis() as u64,
                polls,
            });
        }
        if !wait(interval.min(timeout - elapsed)) {
            return None;
        }
    }
}

/// Deterministic source for tests: replays a list of frames.
pub struct MockSource {
    pub frames: Vec<GrayFrame>,
    pub idx: usize,
}

impl MockSource {
    pub fn new(frames: Vec<GrayFrame>) -> Self {
        Self { frames, idx: 0 }
    }
}

impl ScreenSource for MockSource {
    fn grab(&mut self) -> GrayFrame {
        let f = self.frames[self.idx.min(self.frames.len() - 1)].clone();
        if self.idx + 1 < self.frames.len() {
            self.idx += 1;
        }
        f
    }
}

/// A patch drawn on a blank scene, used by tests.
pub fn scene(width: u32, height: u32, patch: (u32, u32, u32, u32, u8)) -> GrayFrame {
    let (px, py, pw, ph, val) = patch;
    let mut data = vec![30u8; (width * height) as usize];
    for y in py..py + ph {
        for x in px..px + pw {
            data[(y * width + x) as usize] = val;
        }
    }
    GrayFrame::new(width, height, data)
}

pub fn template_at(frame: &GrayFrame, x: u32, y: u32, w: u32, h: u32, name: &str) -> Template {
    Template { name: name.to_string(), frame: frame.crop(x, y, w, h) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_a_template_at_the_right_spot() {
        let screen = scene(320, 200, (120, 60, 48, 32, 200));
        let tmpl = template_at(&screen, 120, 60, 48, 32, "patch");
        let m = find_template(&screen, &tmpl, None, 0.9).expect("must find");
        assert_eq!((m.x, m.y), (120, 60));
        assert!(m.score > 0.95);
    }

    #[test]
    fn no_match_when_the_patch_is_elsewhere() {
        // distinctly greyer patch: a solid block elsewhere must not match
        let screen = scene(320, 200, (10, 10, 48, 32, 200));
        let other = scene(320, 200, (250, 150, 48, 32, 240));
        let tmpl = template_at(&other, 250, 150, 48, 32, "patch");
        assert!(find_template(&screen, &tmpl, None, 0.9).is_none());
    }

    #[test]
    fn region_limits_the_search() {
        let screen = scene(320, 200, (120, 60, 48, 32, 200));
        let tmpl = template_at(&screen, 120, 60, 48, 32, "patch");
        // a region that excludes the patch must not match
        let region = Rect { x: 0, y: 0, w: 100, h: 50 };
        assert!(find_template(&screen, &tmpl, Some(region), 0.9).is_none());
    }

    #[test]
    fn offset_region_reports_screen_coordinates() {
        let screen = scene(320, 200, (120, 60, 48, 32, 200));
        let template = template_at(&screen, 120, 60, 48, 32, "patch");
        let region = Rect { x: 91, y: 33, w: 95, h: 80 };
        let found = find_template(&screen, &template, Some(region), 0.9).unwrap();
        assert_eq!((found.x, found.y), (120, 60));
    }

    #[test]
    fn visual_wait_cancels_during_the_search() {
        let frame = scene(320, 200, (120, 60, 48, 32, 200));
        let template = template_at(&frame, 120, 60, 48, 32, "patch");
        let mut source = MockSource::new(vec![frame.clone(), frame]);
        let checks = std::cell::Cell::new(0);
        let result = wait_for_appearance(&mut source, &template, &WaitOptions::default(), |delay| {
            assert!(delay.is_zero(), "cancel before another poll");
            checks.set(checks.get() + 1);
            checks.get() < 3
        });
        assert!(result.is_none());
        assert_eq!(source.idx, 1);
    }

    #[test]
    fn wait_for_returns_after_the_target_appears() {
        let base = scene(320, 200, (120, 60, 48, 32, 30));
        let with_patch = scene(320, 200, (120, 60, 48, 32, 210));
        let tmpl = template_at(&with_patch, 120, 60, 48, 32, "patch");
        let mut src = MockSource::new(vec![
            base.clone(),
            base.clone(),
            base,
            with_patch.clone(),
            with_patch,
        ]);
        let outcome = wait_for(
            &mut src,
            &WaitTarget::Appear(tmpl),
            &WaitOptions { interval_ms: 1, timeout_ms: 60_000, ..Default::default() },
        );
        match outcome {
            WaitOutcome::Found(m) => assert_eq!((m.x, m.y), (120, 60)),
            other => panic!("expected Found, got {:?}", other),
        }
    }

    #[test]
    fn wait_for_times_out() {
        let base = scene(320, 200, (120, 60, 48, 32, 30));
        let other = scene(320, 200, (120, 60, 48, 32, 210));
        let tmpl = template_at(&other, 120, 60, 48, 32, "patch");
        let mut src = MockSource::new(vec![base]);
        let outcome = wait_for(
            &mut src,
            &WaitTarget::Appear(tmpl),
            &WaitOptions { interval_ms: 1, timeout_ms: 50, ..Default::default() },
        );
        assert!(matches!(outcome, WaitOutcome::Timeout { .. }));
    }

    #[test]
    fn wait_for_change_detects_a_difference() {
        let a = scene(320, 200, (120, 60, 48, 32, 30));
        let b = scene(320, 200, (120, 60, 48, 32, 200));
        let mut src = MockSource::new(vec![a.clone(), a.clone(), b]);
        let outcome = wait_for(
            &mut src,
            &WaitTarget::Change(a),
            &WaitOptions { interval_ms: 1, timeout_ms: 60_000, ..Default::default() },
        );
        assert!(matches!(outcome, WaitOutcome::Changed));
    }

    #[test]
    fn downscale_keeps_dimensions_divisible() {
        let f = scene(321, 203, (100, 100, 48, 32, 200));
        let d = f.downscale(4);
        assert_eq!(d.width, 80);
        assert_eq!(d.height, 50);
    }

    #[test]
    fn bgra_conversion_uses_luma() {
        // pure red (BGRA = 0,0,255,255) → bright
        let bgra = [0u8, 0, 255, 255];
        let g = GrayFrame::from_bgra(&bgra, 1, 1);
        assert_eq!(g.data[0], 76);
    }
}

// ------------------------------------------------------------------ file I/O

/// PNG encode/decode for templates (the `image` crate).
impl Template {
    pub fn save_png(&self, path: &std::path::Path) -> std::io::Result<()> {
        let img = image::GrayImage::from_raw(
            self.frame.width,
            self.frame.height,
            self.frame.data.clone(),
        )
        .ok_or_else(|| {
            std::io::Error::new(std::io::ErrorKind::InvalidData, "bad frame dimensions")
        })?;
        img.save(path)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e.to_string()))
    }

    pub fn load_png(path: &std::path::Path, name: &str) -> std::io::Result<Self> {
        let img = image::open(path)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e.to_string()))?;
        let gray = img.to_luma8();
        Ok(Self {
            name: name.to_string(),
            frame: GrayFrame::new(gray.width(), gray.height(), gray.into_raw()),
        })
    }
}


/// Best match regardless of threshold (diagnostics / tuning).
pub fn find_template_best(
    screen: &GrayFrame,
    template: &Template,
    region: Option<Rect>,
) -> Option<Match> {
    find_template(screen, template, region, 0.0)
}
