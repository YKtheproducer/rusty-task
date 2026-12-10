//! Playback scheduling — a functional transcription of the original's
//! timer-driven event engine (`FUN_004034c6`, PARITY.md §5).
//!
//! `delay_ms` is the wait **before** each step, mirroring
//! `SetTimer(hwnd, id, delay)` in the original.

use crate::event::{ty, EventType};
use crate::recording::Recording;
use crate::settings::Speed;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum StepAction {
    /// Play the event at `index` through the input API.
    Play(usize),
    /// 100x fast-forward: reposition the cursor only, no key/click.
    FastMove(usize),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PlanStep {
    pub action: StepAction,
    pub delay_ms: u32,
}

#[derive(Clone, Debug, Default)]
pub struct PlaybackPlan {
    pub steps: Vec<PlanStep>,
    /// True when any mouse button event was played (drives the end-of-playback
    /// `Sleep(GetDoubleClickTime()/2)` in the original).
    pub mouse_was_used: bool,
    /// Last event index consumed by the plan (for progress display).
    pub last_index: usize,
    /// True when the 100x burst path emitted at least one move.
    pub had_burst: bool,
}

/// Build the full playback schedule up front; deterministic and unit-testable.
pub fn build_plan(rec: &Recording, speed: Speed) -> PlaybackPlan {
    let mut plan = PlaybackPlan::default();
    let n = rec.events.len();
    if n == 0 {
        return plan;
    }
    let mut i = 0usize;
    // The original assigns this flag when *playing* a mouse button event and
    // only keeps it true for LEFT-down (`DAT_00406d18 = ty == 0x201`); right
    // buttons clear it. Replicated verbatim for parity.
    let mut left_down_active = false;
    // delay applied to the next Play step (set while advancing)
    let mut pending_delay: u32 = 0;

    while i < n {
        let e = rec.events[i];
        let delay = std::mem::replace(&mut pending_delay, 0);
        plan.steps.push(PlanStep { action: StepAction::Play(i), delay_ms: delay });
        if EventType::from_raw(e.ty).is_some_and(EventType::is_mouse_button) {
            plan.mouse_was_used = true;
            left_down_active = e.ty == ty::L_DOWN;
        }
        i += 1;
        if i >= n {
            break;
        }
        if speed != Speed::Max {
            let gap = rec.events[i].tick.saturating_sub(e.tick);
            pending_delay = speed.delay_ms(gap);
            continue;
        }
        // 100x: burst through the move run that follows the event just played
        let mut did_move = false;
        if !left_down_active {
            while i < n && rec.events[i].ty == ty::MOUSE_MOVE {
                let next_is_move = i + 1 < n && rec.events[i + 1].ty == ty::MOUSE_MOVE;
                if i % 6 == 0 || !next_is_move {
                    plan.steps.push(PlanStep { action: StepAction::FastMove(i), delay_ms: 0 });
                    did_move = true;
                }
                i += 1;
            }
        }
        plan.had_burst |= did_move;
        pending_delay = if did_move { 75 } else { 1 };
    }
    plan.last_index = n - 1;
    plan
}

/// The original's post-playback guard: half the double-click time, but only
/// when the recording contained mouse button events.
pub fn end_delay_ms(double_click_time_ms: u32, plan: &PlaybackPlan) -> u32 {
    if plan.mouse_was_used {
        double_click_time_ms / 2
    } else {
        0
    }
}

/// Total schedule duration estimate (delays only).
pub fn total_duration_ms(plan: &PlaybackPlan) -> u32 {
    plan.steps.iter().fold(0, |total, step| total.saturating_add(step.delay_ms))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::Event;

    #[test]
    fn plan_duration_saturates_for_long_recordings() {
        let rec = Recording::from_events(vec![
            Event::new(ty::KEY_DOWN, 0, 0, 0, 0),
            Event::new(ty::KEY_UP, 0, 0, u32::MAX / 2, 0),
            Event::new(ty::MOUSE_MOVE, 0, 0, u32::MAX, 0),
        ]);
        let plan = build_plan(&rec, Speed::Half);
        assert_eq!(plan.steps[1].delay_ms, u32::MAX - 1);
        assert_eq!(plan.steps[2].delay_ms, u32::MAX);
        assert_eq!(total_duration_ms(&plan), u32::MAX);
        assert_eq!(build_plan(&rec, Speed::Fast(0)).steps[1].delay_ms, u32::MAX / 2);
    }

    #[test]
    fn terminal_mouse_burst_consumes_the_last_event() {
        let rec = Recording::from_events(vec![
            Event::new(ty::MOUSE_MOVE, 0, 0, 0, 0),
            Event::new(ty::MOUSE_MOVE, 1, 0, 1, 0),
            Event::new(ty::MOUSE_MOVE, 2, 0, 2, 0),
        ]);
        let plan = build_plan(&rec, Speed::Max);
        assert_eq!(plan.steps.len(), 2);
        assert_eq!(plan.steps[1].action, StepAction::FastMove(2));
        assert_eq!(plan.last_index, 2);
    }
}
