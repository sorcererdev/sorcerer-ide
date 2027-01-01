//! The `start_program` command of the agents feature: starts the program of an agent.

use crate::agents::internals::domain::program_said::Heard;
use crate::agents::internals::domain::program_start::{ConversationId, NotStarted, ProgramStart};
use crate::agents::internals::domain::ticket::Ticket;
use crate::agents::main::{Agents, StartedProgram};

/// What the caller asks `start_program` to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartProgramRequest {
    /// All that the agent is told.
    pub instruction: String,
    /// The one that `expect_session` gave out for it.
    pub ticket: Ticket,
    /// The names of the core's tools, such as `read_node`. It gets these and no other.
    pub tools: Vec<String>,
    /// The conversation that it goes on from, or `None` for a new one.
    pub goes_on_from: Option<ConversationId>,
}

/// The `start_program` command: starts a program that works on the instruction in a conversation of its own, and then ends.
/// That one is new, or a copy of the one that it goes on from.
///
/// `heard` is told what it says, one thing after the other, on a thread of the program's own and maybe before this has
/// returned. The last thing told, always and once, is `ProgramSaid::Ended`. When no program starts nothing is told.
pub fn start_program(
    agents: &Agents,
    request: StartProgramRequest,
    heard: Heard,
) -> Result<StartedProgram, NotStarted> {
    let start = ProgramStart {
        instruction: request.instruction,
        ticket: request.ticket,
        goes_on_from: request.goes_on_from,
        conversation: ConversationId::of(agents.random.sixteen()),
        tools: request.tools,
    };
    let running = agents.agent_programs.start(&start, heard)?;
    Ok(StartedProgram {
        running,
        conversation: start.conversation,
    })
}
