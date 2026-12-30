//! The refused agent programs: the agent programs port on a system where the core does not serve.
#![cfg(not(unix))]

use std::sync::Arc;

use crate::agents::internals::domain::program_said::Heard;
use crate::agents::internals::domain::program_start::{NotStarted, ProgramStart};
use crate::agents::internals::ports::agent_programs::{AgentPrograms, RunningProgram};

/// Starts nothing.
#[derive(Debug, Default)]
pub struct RefusedAgentPrograms;

impl AgentPrograms for RefusedAgentPrograms {
    fn start(&self, _: &ProgramStart, _: Heard) -> Result<Arc<dyn RunningProgram>, NotStarted> {
        Err(NotStarted::NotOnThisSystem)
    }
}
