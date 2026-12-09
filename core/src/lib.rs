//! Headless core of Rusty Task (a TinyTask 1.77-compatible port).
//!
//! No Win32, no windowing, no GPU: pure data structures so every rule derived
//! from the shipped `tinytask-1-77.exe` is unit-testable and deterministic.
//!
//! See `PARITY.md` (repository root) for the reverse-engineering ledger that
//! this module implements.

pub mod compile;
pub mod event;
pub mod ini;
pub mod plan;
pub mod recording;
pub mod settings;
pub mod vision;

pub use compile::{CompiledPayload, ORIGINAL_EXE_SIZE};
pub use event::{Event, EventType, EVENT_LEN, GROW_CHUNK, LOAD_SLACK};
pub use plan::{build_plan, PlanStep, StepAction};
pub use recording::Recording;
pub use settings::{Settings, Speed};

pub use crate::event::LoadIssue;