//! The agent programs port of the agents feature: starts the program of an agent, and stops it.

use std::sync::Arc;

use crate::agents::internals::domain::program_said::{Heard, StopHow};
use crate::agents::internals::domain::program_start::{NotStarted, ProgramStart};

/// Starts programs that each work on one instruction with the core's tools, and then end.
///
/// The feature's commands depend on this trait, never on what implements it. When the core runs, `main.rs` fills it with
/// the program that the person has installed; in tests, with a double whose output the test writes.
pub trait AgentPrograms: Send + Sync {
    /// Starts one. What it says is told to `heard`, one thing after the other, and may be before this has returned. The
    /// last thing told, always and once, is that it has ended. A process that it started itself may still be there then. When
    /// it is not started nothing is told.
    fn start(
        &self,
        start: &ProgramStart,
        heard: Heard,
    ) -> Result<Arc<dyn RunningProgram>, NotStarted>;
}

/// A program that was started, whether it still runs or not.
pub trait RunningProgram: Send + Sync {
    /// Has it stop, and returns before it has: `heard` is told once it is gone. To ask again is harmless, and `AtOnce`
    /// after `EndTheTurn` is faster.
    fn stop(&self, how: StopHow);
}
