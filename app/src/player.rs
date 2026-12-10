//! Playback engine for the core schedule and visual waits.
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use rusty_core::event::{ty, Event, EventType};
use rusty_core::plan::{build_plan, end_delay_ms, PlanStep, StepAction};
use rusty_core::recording::Recording;
use rusty_core::settings::{PlaybackMode, Settings};
use rusty_core::vision::{wait_for_appearance, WaitOptions, WaitOutcome};

use crate::ffi::*;
use crate::screen::DesktopSource;
use crate::util::*;

#[derive(Debug)]
pub enum PlayMsg {
    Started,
    LoopFinished(u32),
    Finished,
    Stopped,
    Failed(String),
}

pub struct Player {
    stop: Arc<AtomicBool>,
    worker: Mutex<Option<JoinHandle<()>>>,
}

impl Player {
    pub fn new() -> Self {
        Self {
            stop: Arc::new(AtomicBool::new(false)),
            worker: Mutex::new(None),
        }
    }

    pub fn is_playing(&self) -> bool {
        self.worker
            .lock()
            .unwrap()
            .as_ref()
            .is_some_and(|worker| !worker.is_finished())
    }

    pub fn start(
        &self,
        rec: Recording,
        settings: Settings,
        tx: mpsc::Sender<PlayMsg>,
    ) -> Result<(), String> {
        if rec.is_empty() {
            return Err("nothing recorded".into());
        }
        self.start_worker(tx, move |stop, tx| run(&rec, &settings, stop, tx))
    }

    fn start_worker(
        &self,
        tx: mpsc::Sender<PlayMsg>,
        run: impl FnOnce(&AtomicBool, &mpsc::Sender<PlayMsg>) -> PlayMsg + Send + 'static,
    ) -> Result<(), String> {
        let mut slot = self.worker.lock().unwrap();
        if slot.as_ref().is_some_and(|worker| !worker.is_finished()) {
            return Err("already playing".into());
        }
        if let Some(worker) = slot.take() {
            let _ = worker.join();
        }

        self.stop.store(false, Ordering::Relaxed);
        let stop = Arc::clone(&self.stop);
        let worker = thread::Builder::new()
            .name("playback".into())
            .spawn(move || {
                let outcome =
                    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(&stop, &tx)))
                        .unwrap_or_else(|_| {
                            PlayMsg::Failed("Playback worker exited unexpectedly".into())
                        });
                let _ = tx.send(outcome);
            })
            .map_err(|err| format!("Could not start playback: {err}"))?;
        *slot = Some(worker);
        Ok(())
    }

    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }

    pub fn shutdown(&self) {
        let mut slot = self.worker.lock().unwrap();
        self.stop();
        if let Some(worker) = slot.take() {
            let _ = worker.join();
        }
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// Release pre-existing held input before playback begins.
fn prepare_clean_state() {
    if async_key_down(VK_LBUTTON) {
        send_mouse_button(false, false);
    }
    if async_key_down(VK_RBUTTON) {
        send_mouse_button(false, true);
    }
    for vk in 8..0x100u32 {
        if matches!(vk, 0x14 | 0x90 | 0x91) {
            continue;
        }
        if async_key_down(vk) || static_key_down(vk) {
            let scan = unsafe { MapVirtualKeyW(vk, 0) };
            send_key(vk, scan, true);
        }
    }
    let zeros = [0u8; 256];
    unsafe { SetKeyboardState(zeros.as_ptr()) };
    for vk in 0..0xFF {
        unsafe { GetAsyncKeyState(vk) };
    }
    if unsafe { GetKeyState(VK_SCROLL) } & 1 != 0 {
        let scan = unsafe { MapVirtualKeyW(VK_SCROLL as UINT, 0) };
        send_key(VK_SCROLL as u32, scan, false);
        send_key(VK_SCROLL as u32, scan, true);
    }
}

fn should_stop(stop: &AtomicBool) -> bool {
    stop.load(Ordering::Relaxed)
        || async_key_down(VK_PAUSE as u32)
        || async_key_down(VK_SCROLL as u32)
}

const STOP_POLL_INTERVAL: Duration = Duration::from_millis(8);

fn wait_until(deadline: Instant, cancelled: impl Fn() -> bool, sleep: impl Fn(Duration)) -> bool {
    loop {
        if cancelled() {
            return false;
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return true;
        }
        sleep(remaining.min(STOP_POLL_INTERVAL));
    }
}

fn run_pass(
    steps: &[PlanStep],
    mut deadline: Instant,
    wait_until: impl Fn(Instant) -> bool,
    mut play: impl FnMut(StepAction) -> Result<Duration, PlayMsg>,
) -> Result<(), PlayMsg> {
    for step in steps {
        // Only time intentionally spent on barriers shifts subsequent events.
        // Timer jitter and the cost of delivering ordinary input never accumulate.
        deadline += Duration::from_millis(u64::from(step.delay_ms));
        if !wait_until(deadline) {
            return Err(PlayMsg::Stopped);
        }
        deadline += play(step.action)?;
    }
    Ok(())
}

fn run(
    rec: &Recording,
    settings: &Settings,
    stop: &AtomicBool,
    tx: &mpsc::Sender<PlayMsg>,
) -> PlayMsg {
    let cancelled = || should_stop(stop);
    if cancelled() {
        return PlayMsg::Stopped;
    }
    let plan = build_plan(rec, settings.speed);
    if cancelled() {
        return PlayMsg::Stopped;
    }
    let timer = PlaybackTimer::new();
    let wait_until = |deadline| wait_until(deadline, cancelled, |duration| timer.wait(duration));
    let wait = |duration| wait_until(Instant::now() + duration);

    prepare_clean_state();
    if !wait(Duration::from_millis(1)) || tx.send(PlayMsg::Started).is_err() {
        return PlayMsg::Stopped;
    }

    let mut source = (settings.mode == PlaybackMode::Advanced).then(DesktopSource::new);
    let end_delay = Duration::from_millis(u64::from(end_delay_ms(double_click_time(), &plan)));
    let mut loop_no = 0u32;
    loop {
        let mut inputs = HeldInputs::new();
        let pass = run_pass(&plan.steps, Instant::now(), wait_until, |action| {
            let elapsed = match action {
                StepAction::Play(index) => {
                    let event = &rec.events[index];
                    if event.ty == ty::VISUAL_WAIT {
                        let started = Instant::now();
                        if !run_visual_wait(rec, event, settings, source.as_mut(), wait)
                            .map_err(PlayMsg::Failed)?
                        {
                            return Err(PlayMsg::Stopped);
                        }
                        started.elapsed()
                    } else {
                        inputs.play(event).map_err(cursor_error)?;
                        Duration::ZERO
                    }
                }
                StepAction::FastMove(index) => {
                    let event = &rec.events[index];
                    send_mouse_move(event.data1 as i32, event.data2 as i32).map_err(cursor_error)?;
                    let started = Instant::now();
                    if !wait(Duration::from_millis(1)) {
                        return Err(PlayMsg::Stopped);
                    }
                    started.elapsed()
                }
            };
            Ok(elapsed)
        });
        // Each pass starts without any input left held by the previous pass.
        drop(inputs);
        if let Err(outcome) = pass {
            return outcome;
        }
        if !wait(end_delay) {
            return PlayMsg::Stopped;
        }
        loop_no = loop_no.saturating_add(1);
        if tx.send(PlayMsg::LoopFinished(loop_no)).is_err() {
            return PlayMsg::Stopped;
        }
        if !settings.continuous_playback && loop_no >= settings.loops_display() {
            return PlayMsg::Finished;
        }
        if !wait(Duration::from_millis(25)) {
            return PlayMsg::Stopped;
        }
    }
}

fn cursor_error(error: std::io::Error) -> PlayMsg {
    PlayMsg::Failed(format!("Could not move the cursor: {error}"))
}

struct HeldInputs {
    keys: [Option<u32>; 256],
    left: bool,
    right: bool,
}

impl HeldInputs {
    fn new() -> Self {
        Self {
            keys: [None; 256],
            left: false,
            right: false,
        }
    }

    fn play(&mut self, event: &Event) -> std::io::Result<()> {
        match EventType::from_raw(event.ty) {
            Some(EventType::KeyDown | EventType::KeyUp) => {
                let up = event.ty == ty::KEY_UP;
                let vk = event.vk();
                let scan = event.scan();
                send_key(vk, scan, up);
                self.keys[vk as usize] = (!up).then_some(scan);
            }
            Some(EventType::MouseMove) => {
                return send_mouse_move(event.data1 as i32, event.data2 as i32);
            }
            Some(EventType::LeftDown | EventType::LeftUp) => {
                self.left = event.ty == ty::L_DOWN;
                send_mouse_button(self.left, false);
            }
            Some(EventType::RightDown | EventType::RightUp) => {
                self.right = event.ty == ty::R_DOWN;
                send_mouse_button(self.right, true);
            }
            // Legacy players skip unrecognized entries.
            None => {}
        }
        Ok(())
    }
}

impl Drop for HeldInputs {
    fn drop(&mut self) {
        if self.left {
            send_mouse_button(false, false);
        }
        if self.right {
            send_mouse_button(false, true);
        }
        for (vk, scan) in self.keys.iter().enumerate() {
            if let Some(scan) = *scan {
                send_key(vk as u32, scan, true);
            }
        }
    }
}

fn run_visual_wait(
    rec: &Recording,
    event: &Event,
    settings: &Settings,
    source: Option<&mut DesktopSource>,
    wait: impl Fn(Duration) -> bool,
) -> Result<bool, String> {
    let Some(source) = source else {
        return Ok(wait(Duration::from_millis(u64::from(event.data2.min(60_000)))));
    };
    let template = rec
        .template_for(event.data1)
        .ok_or_else(|| format!("Visual wait template #{} is missing", event.data1))?;
    let options = WaitOptions {
        interval_ms: 40,
        timeout_ms: settings.vision_timeout_ms.max(u64::from(event.data2.max(200))),
        threshold: settings.vision_threshold,
        region: None,
    };
    let Some(outcome) = wait_for_appearance(source, template, &options, wait) else {
        return Ok(false);
    };
    match outcome {
        WaitOutcome::Found(m) => crate::diag::log(&format!(
            "visual wait #{} matched at ({},{}) score={:.2}", event.data1, m.x, m.y, m.score
        )),
        WaitOutcome::Timeout { elapsed_ms, polls } => crate::diag::log(&format!(
            "visual wait #{} timed out after {elapsed_ms} ms ({polls} polls)", event.data1
        )),
        WaitOutcome::Changed => {}
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn cancellation_interrupts_a_long_wait() {
        let waits = Cell::new(0);
        let completed = wait_until(
            Instant::now() + Duration::from_secs(3_600),
            || waits.get() == 1,
            |duration| {
                assert_eq!(duration, STOP_POLL_INTERVAL);
                waits.set(waits.get() + 1);
            },
        );
        assert!(!completed);
        assert_eq!(waits.get(), 1);
    }

    #[test]
    fn an_elapsed_deadline_does_not_sleep() {
        assert!(wait_until(Instant::now(), || false, |_| panic!("unexpected sleep")));
    }

    #[test]
    fn event_and_timer_overhead_do_not_accumulate_on_the_timeline() {
        let ms = Duration::from_millis;
        let start = Instant::now();
        let simulated_now = Cell::new(start);
        let actions = Cell::new(0);
        let steps: Vec<_> = (0..100)
            .map(|index| PlanStep {
                action: StepAction::Play(index),
                delay_ms: 5,
            })
            .collect();
        run_pass(
            &steps,
            start,
            |deadline| {
                let barrier = if actions.get() > 49 { 40 } else { 0 };
                assert_eq!(deadline, start + ms(5 * (actions.get() + 1) + barrier));
                simulated_now.set(simulated_now.get().max(deadline) + ms(1));
                true
            },
            |action| {
                let StepAction::Play(index) = action else { unreachable!() };
                assert_eq!(index as u64, actions.get());
                actions.set(actions.get() + 1);
                let barrier = if index == 49 { 40 } else { 0 };
                simulated_now.set(simulated_now.get() + ms(2 + barrier));
                Ok(ms(barrier))
            },
        )
        .unwrap();
        assert_eq!(actions.get(), 100);
        assert_eq!(simulated_now.get(), start + ms(543));
    }

    #[test]
    fn owns_one_worker_and_joins_before_restart() {
        let player = Player::new();
        let (tx, rx) = mpsc::channel();
        player
            .start_worker(tx.clone(), |stop, tx| {
                tx.send(PlayMsg::Started).unwrap();
                while !stop.load(Ordering::Relaxed) {
                    thread::yield_now();
                }
                PlayMsg::Stopped
            })
            .unwrap();
        assert!(matches!(rx.recv_timeout(Duration::from_secs(1)), Ok(PlayMsg::Started)));
        assert!(player.is_playing());
        assert!(player.start_worker(tx.clone(), |_, _| PlayMsg::Finished).is_err());

        player.shutdown();
        assert!(!player.is_playing());
        assert!(matches!(rx.try_recv(), Ok(PlayMsg::Stopped)));
        assert!(rx.try_recv().is_err());

        player
            .start_worker(tx, |stop, _| {
                assert!(!stop.load(Ordering::Relaxed));
                PlayMsg::Finished
            })
            .unwrap();
        assert!(matches!(rx.recv_timeout(Duration::from_secs(1)), Ok(PlayMsg::Finished)));
    }
}
