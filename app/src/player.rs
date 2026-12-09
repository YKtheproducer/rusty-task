//! Playback engine: executes the core `PlaybackPlan` with precise pacing,
//! the original's stop keys (PAUSE / ScrollLock), key cleanup and looping
//! (PARITY.md Â§5).
use std::ffi::c_int;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread::{self, JoinHandle};

use rusty_core::event::EventType;
use rusty_core::plan::{build_plan, PlanStep, StepAction};
use rusty_core::recording::Recording;
use rusty_core::settings::{PlaybackMode, Settings};

use crate::ffi::*;
use crate::util::*;

pub enum PlayMsg {
    Started,
    LoopFinished(u32),
    Finished,
    Stopped,
}

pub struct Player {
    playing: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    thread: Mutex<Option<JoinHandle<()>>>,
}

impl Player {
    pub fn new() -> Self {
        Self {
            playing: Arc::new(AtomicBool::new(false)),
            stop: Arc::new(AtomicBool::new(false)),
            thread: Mutex::new(None),
        }
    }

    pub fn is_playing(&self) -> bool {
        self.playing.load(Ordering::SeqCst)
    }

    /// Same clean-state prologue as the recorder (PARITY.md Â§4.5).
    fn prepare_clean_state() {
        send_mouse_button(false, false);
        for vk in 0..0x100u32 {
            if vk == 0x14 || vk == 0x90 || vk == 0x91 {
                continue;
            }
            if async_key_down(vk) || static_key_down(vk) {
                let scan = unsafe { MapVirtualKeyW(vk, 0) };
                send_key(vk, scan, true);
            }
        }
        let zeros = [0u8; 256];
        unsafe {
            SetKeyboardState(zeros.as_ptr());
        }
        for vk in 0..0xFFu32 {
            let _ = unsafe { GetAsyncKeyState(vk as c_int) };
        }
        if unsafe { GetKeyState(VK_SCROLL) } & 0x0001 != 0 {
            let scan = unsafe { MapVirtualKeyW(VK_SCROLL as UINT, 0) };
            send_key(VK_SCROLL as u32, scan, false);
            send_key(VK_SCROLL as u32, scan, true);
        }
    }

    fn should_stop(stop: &AtomicBool) -> bool {
        if stop.load(Ordering::SeqCst) {
            return true;
        }
        // Physical key state works from any thread (the original read the
        // queue state, which only worked while its window had focus).
        async_key_down(VK_PAUSE as u32) || async_key_down(VK_SCROLL as u32)
    }

    pub fn start(&self, rec: Recording, settings: Settings, tx: mpsc::Sender<PlayMsg>) -> Result<(), String> {
        if self.is_playing() {
            return Err("already playing".into());
        }
        if rec.is_empty() {
            return Err("nothing recorded".into());
        }
        self.stop.store(false, Ordering::SeqCst);
        let playing = self.playing.clone();
        let stop = self.stop.clone();

        let handle = thread::spawn(move || {
            Self::prepare_clean_state();
            sleep_ms(1);

            let speed = settings.speed;
            let loops = if settings.continuous_playback {
                u32::MAX
            } else {
                settings.playback_loops.max(1)
            };
            let mut loop_no = 0u32;
            let _ = tx.send(PlayMsg::Started);

            'outer: loop {
                if Self::should_stop(&stop) {
                    break;
                }
                let plan = build_plan(&rec, speed);
                let advanced = settings.mode == PlaybackMode::Advanced;
                let mut source: Option<crate::screen::DesktopSource> = if advanced {
                    Some(crate::screen::DesktopSource::new())
                } else {
                    None
                };
                let clock = Qpc::new();
                for step in &plan.steps {
                    if step.delay_ms > 0 {
                        clock.wait_ms(step.delay_ms);
                    }
                    if Self::should_stop(&stop) {
                        let _ = tx.send(PlayMsg::Stopped);
                        break 'outer;
                    }
                    match step.action {
                        StepAction::Play(i) => {
                            let ev = &rec.events[i];
                            if ev.ty == rusty_core::event::ty::VISUAL_WAIT {
                                if !run_visual_wait(&rec, ev, &settings, source.as_mut()) {
                                    let _ = tx.send(PlayMsg::Stopped);
                                    break 'outer;
                                }
                                continue;
                            }
                            match play_event(ev) {
                                Ok(()) => {}
                                Err(e) => {
                                    let _ = tx.send(PlayMsg::Stopped);
                                    let _ = e;
                                    break 'outer;
                                }
                            }
                        }
                        StepAction::FastMove(i) => {
                            send_mouse_move(rec.events[i].data1 as i32, rec.events[i].data2 as i32);
                            sleep_ms(1);
                        }
                    }
                }
                // end-of-playback guard: half the double-click time if a mouse
                // button was part of the recording
                if plan.mouse_was_used {
                    sleep_ms(double_click_time() / 2);
                }
                loop_no += 1;
                let _ = tx.send(PlayMsg::LoopFinished(loop_no));
                if !settings.continuous_playback && loop_no >= loops {
                    break;
                }
                if Self::should_stop(&stop) {
                    break;
                }
            }

            playing.store(false, Ordering::SeqCst);
            let _ = tx.send(PlayMsg::Finished);
        });

        *self.thread.lock().unwrap() = Some(handle);
        Ok(())
    }

    pub fn stop(&self) {
        self.stop.store(true, Ordering::SeqCst);
    }

    pub fn plan(rec: &Recording, settings: &Settings) -> Vec<PlanStep> {
        build_plan(rec, settings.speed).steps
    }
}

/// Play one event through the input API (PARITY.md Â§5).
pub fn play_event(e: &rusty_core::event::Event) -> Result<(), &'static str> {
    if e.ty == rusty_core::event::ty::VISUAL_WAIT {
        // advanced-mode events are executed by the caller (they need the
        // recording's templates); a no-op in classic mode.
        return Ok(());
    }
    match EventType::from_raw(e.ty) {
        Some(EventType::KeyDown) => {
            send_key(e.vk(), e.scan(), false);
            Ok(())
        }
        Some(EventType::KeyUp) => {
            send_key(e.vk(), e.scan(), true);
            Ok(())
        }
        Some(EventType::MouseMove) => {
            send_mouse_move(e.data1 as i32, e.data2 as i32);
            Ok(())
        }
        Some(EventType::LeftDown) => {
            send_mouse_button(true, false);
            Ok(())
        }
        Some(EventType::LeftUp) => {
            send_mouse_button(false, false);
            Ok(())
        }
        Some(EventType::RightDown) => {
            send_mouse_button(true, true);
            Ok(())
        }
        Some(EventType::RightUp) => {
            send_mouse_button(false, true);
            Ok(())
        }
        None => {
            if e.ty == 0 {
                Ok(())
            } else {
                Err("unknown event type")
            }
        }
    }
}

/// Drain helper: event name for diagnostics.
pub fn event_name(e: &rusty_core::event::Event) -> String {
    match EventType::from_raw(e.ty) {
        Some(EventType::KeyDown) => format!("keyâ†“ {}", virtual_key_name(e.vk())),
        Some(EventType::KeyUp) => format!("keyâ†‘ {}", virtual_key_name(e.vk())),
        Some(EventType::MouseMove) => format!("move {},{}", e.data1, e.data2),
        Some(EventType::LeftDown) => "Lâ†“".into(),
        Some(EventType::LeftUp) => "Lâ†‘".into(),
        Some(EventType::RightDown) => "Râ†“".into(),
        Some(EventType::RightUp) => "Râ†‘".into(),
        None => format!("?{}", e.ty),
    }
}

/// Directly execute a vector-independent step for tests.
pub fn step_summary(step: &PlanStep) -> String {
    match step.action {
        StepAction::Play(i) => format!("#{} ({}ms)", i, step.delay_ms),
        StepAction::FastMove(i) => format!("ff#{} ({}ms)", i, step.delay_ms),
    }
}

/// Execute a visual-wait event in advanced mode: poll the screen until the
/// template appears (or the timeout hits). Returns false to abort playback.
fn run_visual_wait(
    rec: &Recording,
    ev: &rusty_core::event::Event,
    settings: &Settings,
    source: Option<&mut crate::screen::DesktopSource>,
) -> bool {
    let Some(template) = rec.template_for(ev.data1) else {
        crate::diag::log(&format!("visual wait: missing template #{}", ev.data1));
        return true; // nothing to wait for: continue
    };
    let Some(src) = source else {
        // classic mode: a visual wait is just its recorded timeout
        let ms = ev.data2.min(60_000);
        crate::util::sleep_ms(ms);
        return true;
    };
    let opts = rusty_core::vision::WaitOptions {
        interval_ms: 40,
        timeout_ms: settings.vision_timeout_ms.max(ev.data2.max(200) as u64),
        threshold: settings.vision_threshold,
        region: None,
    };
    let outcome = rusty_core::vision::wait_for(
        src,
        &rusty_core::vision::WaitTarget::Appear(template.clone()),
        &opts,
    );
    match outcome {
        rusty_core::vision::WaitOutcome::Found(m) => {
            crate::diag::log(&format!(
                "visual wait #{} matched at ({},{}) score={:.2}",
                ev.data1, m.x, m.y, m.score
            ));
            true
        }
        rusty_core::vision::WaitOutcome::Changed => true,
        rusty_core::vision::WaitOutcome::Timeout { elapsed_ms, polls } => {
            // diagnostics: what was the best score we saw?
            let frame = rusty_core::vision::ScreenSource::grab(src);
            let best = rusty_core::vision::find_template_best(
                &frame,
                template,
                None,
            );
            crate::diag::log(&format!(
                "visual wait #{} timed out after {} ms ({} polls); best score={:?} screen={}x{} template={}x{}",
                ev.data1, elapsed_ms, polls,
                best.map(|m| (m.x, m.y, (m.score * 1000.0) as i32)),
                frame.width, frame.height,
                template.frame.width, template.frame.height
            ));
            true // keep playing; the timeline continues without the visual
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn event_names() {
        let e = rusty_core::event::Event::new(rusty_core::event::ty::KEY_DOWN, 0x41, 30, 0, 0);
        assert_eq!(event_name(&e), "keyâ†“ A");
    }
}
