//! The `give_task` command of the tasks feature: starts an agent on what a person asks for.

use std::sync::Arc;

use crate::agents::commands::expect_no_more::expect_no_more;
use crate::agents::commands::expect_session::expect_session;
use crate::agents::commands::start_program::{StartProgramRequest, start_program};
use crate::agents::commands::stop_program::stop_program;
use crate::agents::main::{Agents, StartedProgram};
use crate::agents::queries::session_of_ticket::session_of_ticket;
use crate::agents::queries::sessions::sessions;
use crate::agents::{Heard, ProgramSaid, Ticket};
use crate::documents::queries::place_in_block::{PlaceInBlockRequest, PlaceInFile, place_in_block};
use crate::tasks::internals::domain::held_tasks::ToolsAtTheEnd;
use crate::tasks::internals::domain::instruction::{GivenAt, Instruction};
use crate::tasks::internals::domain::refusal::TasksRefusal;
use crate::tasks::internals::domain::shared_tasks::SharedTasks;
use crate::tasks::internals::domain::task::{State, Task, TaskNumber};
use crate::tasks::main::Tasks;
use crate::workspace::SessionNumber;

/// What the caller asks `give_task` to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GiveTaskRequest {
    /// The cursor or the selection that the task is about.
    pub place: PlaceInBlockRequest,
    /// What the person typed. It is not told from other text: a dash or a quote in it is a letter like any other.
    pub instruction: String,
}

/// The `give_task` command: starts one agent on one instruction, and gives the task.
///
/// 1. Find the place in its file.
/// 2. Take one of the 4 slots, and a ticket by which the core will know the agent's session.
/// 3. Start the program, with no lock held. What it says is kept with the task from then on.
///
/// `make now monotonic`, given with the cursor in `now`, is `task 1` with that title, on lines 35 to 37. When it is
/// refused there is no task, no slot is taken and no ticket is good. Only a person gives a task: no tool of an agent
/// leads here.
pub fn give_task(tasks: &Tasks, request: &GiveTaskRequest) -> Result<Task, TasksRefusal> {
    let instruction = Instruction::read(&request.instruction)?;
    let place = place_in_block(&tasks.documents, &request.place)?;
    let given_at = if request.place.range.is_empty() {
        GivenAt::TheCursor
    } else {
        GivenAt::ASelection
    };
    let told = instruction.with_its_place(&place, given_at);
    let slot = Slot::taken(tasks, &instruction, place)?;
    let program = slot.start(told)?;
    slot.show(program)
}

/// A slot that is taken for a task, and its ticket. Dropping it before `show` gives both back, a panic included.
struct Slot<'a> {
    tasks: &'a Tasks,
    number: TaskNumber,
    ticket: Ticket,
    outcome: Outcome,
}

#[derive(PartialEq, Eq)]
enum Outcome {
    NotStarted,
    Started,
}

impl<'a> Slot<'a> {
    fn taken(
        tasks: &'a Tasks,
        instruction: &Instruction,
        place: PlaceInFile,
    ) -> Result<Slot<'a>, TasksRefusal> {
        let title = instruction.title();
        let given_at = tasks.clock.now();
        let new = |number| Task {
            number,
            title: title.clone(),
            place,
            instruction: instruction.as_str().to_string(),
            given_at,
            state: State::Starting,
            words: String::new(),
            session: None,
            conversation: None,
        };
        let number = tasks.shared.change(|held| held.take_a_slot(new))?;
        let ticket = expect_session(&tasks.agents, &Task::name_of(number, &title));
        Ok(Slot {
            tasks,
            number,
            ticket,
            outcome: Outcome::NotStarted,
        })
    }

    fn start(&self, told: String) -> Result<StartedProgram, TasksRefusal> {
        let request = StartProgramRequest {
            instruction: told,
            ticket: self.ticket.clone(),
            tools: self.tasks.tools.clone(),
        };
        let started = start_program(&self.tasks.agents, request, self.heard())?;
        Ok(started)
    }

    /// Who hears the program of this task: it goes on when this command has long returned.
    fn heard(&self) -> Heard {
        let hearing = Hearing {
            agents: Arc::clone(&self.tasks.agents),
            shared: Arc::clone(&self.tasks.shared),
            number: self.number,
            ticket: self.ticket.clone(),
        };
        Box::new(move |said| hearing.hear(&said))
    }

    /// Shows the task, whose program runs. A stop that came while it was started reached no program, so it is sent now.
    fn show(mut self, program: StartedProgram) -> Result<Task, TasksRefusal> {
        self.outcome = Outcome::Started;
        let conversation = program.conversation.clone();
        let shown = self.tasks.shared.change(|held| {
            let program = program.clone();
            held.started(self.number, program, conversation)
        });
        let (task, stop) = shown.ok_or(TasksRefusal::NoSuchTask { task: self.number })?;
        if let Some(how) = stop {
            stop_program(&program, how);
        }
        Ok(task)
    }
}

impl Drop for Slot<'_> {
    fn drop(&mut self) {
        if self.outcome == Outcome::NotStarted {
            expect_no_more(&self.tasks.agents, &self.ticket);
            let shared = &self.tasks.shared;
            shared.change(|held| held.give_the_slot_back(self.number));
        }
    }
}

/// What hears the program of one task.
struct Hearing {
    agents: Arc<Agents>,
    shared: Arc<SharedTasks<StartedProgram>>,
    number: TaskNumber,
    ticket: Ticket,
}

impl Hearing {
    /// Keeps what was said with the task. A ticket is good for as long as its program runs.
    fn hear(&self, said: &ProgramSaid) {
        let number = self.number;
        let session = session_of_ticket(&self.agents, &self.ticket);
        match said {
            ProgramSaid::Words(words) => {
                self.shared.change(|held| held.said(number, words, session));
            }
            ProgramSaid::Called(tool) => {
                let to_stop = self
                    .shared
                    .change(|held| held.called(number, tool, session));
                if let Some((program, how)) = to_stop {
                    stop_program(&program, how);
                }
            }
            ProgramSaid::Ended(end) => {
                expect_no_more(&self.agents, &self.ticket);
                let end = end.clone();
                let tools = self.tools_now(session);
                self.shared
                    .change(|held| held.ended(number, end, session, tools));
            }
        }
    }

    fn tools_now(&self, session: Option<SessionNumber>) -> ToolsAtTheEnd {
        let connected = sessions(&self.agents);
        if connected.iter().any(|one| Some(one.number) == session) {
            ToolsAtTheEnd::There
        } else {
            ToolsAtTheEnd::Gone
        }
    }
}
