use rusty_core::event::{ty, Event};
use rusty_core::plan::{build_plan, StepAction};
use rusty_core::recording::Recording;
use rusty_core::settings::Speed;

fn main() {
    let v = vec![
        Event::new(ty::MOUSE_MOVE, 0, 0, 0, 1),
        Event::new(ty::MOUSE_MOVE, 1, 1, 100, 1),
        Event::new(ty::MOUSE_MOVE, 2, 2, 200, 1),
        Event::new(ty::L_DOWN, 2, 2, 300, 1),
        Event::new(ty::MOUSE_MOVE, 3, 3, 400, 1),
        Event::new(ty::MOUSE_MOVE, 4, 4, 500, 1),
        Event::new(ty::L_UP, 4, 4, 600, 1),
    ];
    let plan = build_plan(&Recording::from_events(v), Speed::Max);
    for s in &plan.steps {
        println!("{:?} delay={}", s.action, s.delay_ms);
    }
    println!("---");
    let mut v2 = Vec::new();
    for i in 0..7u32 {
        v2.push(Event::new(ty::MOUSE_MOVE, 100 + i, 100 + i, i * 100, 1));
    }
    v2.push(Event::new(ty::L_DOWN, 106, 106, 700, 1));
    v2.push(Event::new(ty::L_UP, 106, 106, 760, 1));
    v2.push(Event::new(ty::KEY_DOWN, 0x41, 30, 900, 1));
    v2.push(Event::new(ty::KEY_UP, 0x41, 30, 950, 1));
    let plan2 = build_plan(&Recording::from_events(v2), Speed::Max);
    for s in &plan2.steps {
        match s.action {
            StepAction::Play(i) => println!("Play({}) delay={}", i, s.delay_ms),
            StepAction::FastMove(i) => println!("FastMove({}) delay={}", i, s.delay_ms),
        }
    }
}