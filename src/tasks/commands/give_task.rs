//! The `give_task` command of the tasks feature: starts an agent on what a person asks for.

use std::sync::Arc;

use crate::agents::commands::expect_no_more::expect_no_more;
use crate::agents::commands::expect_session::expect_session_with_at_most;
use crate::agents::commands::start_program::{StartProgramRequest, start_program};
use crate::agents::commands::stop_program::stop_program;
use crate::agents::main::{Agents, StartedProgram};
use crate::agents::queries::session_of_ticket::session_of_ticket;
use crate::agents::queries::sessions::sessions;
use crate::agents::{ConversationId, Grant, Heard, ProgramSaid, Ticket};
use crate::documents::queries::place_in_block::{PlaceInBlockRequest, PlaceInFile, place_in_block};
use crate::platform::ports::clock::Clock;
use crate::tasks::internals::domain::asked::Asked;
use crate::tasks::internals::domain::held_tasks::ToolsAtTheEnd;
use crate::tasks::internals::domain::instruction::{BeginsWith, Context, GivenAt, Instruction};
use crate::tasks::internals::domain::refusal::TasksRefusal;
use crate::tasks::internals::domain::shared_tasks::SharedTasks;
use crate::tasks::internals::domain::task::{Changes, Doing, Noted, State, Task, TaskNumber};
use crate::tasks::main::Tasks;
use crate::workspace::SessionNumber;

/// What the caller asks `give_task` to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GiveTaskRequest {
    /// The cursor or the selection where the task is given. `None` where the person's buffer shows no code.
    pub place: Option<PlaceInBlockRequest>,
    /// What the person typed. It is not told from other text: a dash or a quote in it is a letter like any other.
    pub instruction: String,
    pub asked: Asked,
    /// What the person has in the editor, which the agent is told for context. It may be empty.
    pub seen: String,
    /// The conversation of an earlier task that it goes on from. Where that is not there any more the task fails as
    /// `NotTakenUp`, and nothing was done.
    pub goes_on_from: Option<ConversationId>,
}

/// The `give_task` command: starts one agent on one instruction, and gives the task.
///
/// 1. Find the place in its file, if the task is given at one.
/// 2. Take one of the 4 slots, and a ticket by which the core will know the agent's session.
/// 3. Start the program, with no lock held. What it says is kept with the task from then on.
///
/// `make now monotonic`, given with the cursor in `now`, is `task 1` with that title, on lines 35 to 37. When it is
/// refused there is no task, no slot is taken and no ticket is good. Only a person gives a task: no tool of an agent
/// leads here.
pub fn give_task(tasks: &Tasks, request: &GiveTaskRequest) -> Result<Task, TasksRefusal> {
    let instruction = Instruction::read(&request.instruction)?;
    let asked_at = request.place.as_ref();
    let place = asked_at.map(|at| place_in_block(&tasks.documents, at));
    let place = place.transpose()?;
    let told = told_to_the_agent(&instruction, request, place.as_ref());
    let slot = Slot::taken(tasks, &instruction, request.asked, place, told.len())?;
    let program = slot.start(StartProgramRequest {
        instruction: told,
        ticket: slot.ticket.clone(),
        tools: tasks.tools.to_do(request.asked).to_vec(),
        goes_on_from: request.goes_on_from.clone(),
    })?;
    slot.show(program)
}

fn told_to_the_agent(
    instruction: &Instruction,
    request: &GiveTaskRequest,
    place: Option<&PlaceInFile>,
) -> String {
    let is_selected = |at: &PlaceInBlockRequest| !at.range.is_empty();
    let given_at = if request.place.as_ref().is_some_and(is_selected) {
        GivenAt::ASelection
    } else {
        GivenAt::TheCursor
    };
    let begins = match request.goes_on_from {
        Some(_) => BeginsWith::AConversation,
        None => BeginsWith::Nothing,
    };
    let context = Context {
        seen: &request.seen,
        place: place.map(|place| (place, given_at)),
    };
    instruction.told(request.asked, begins, &context)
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
        asked: Asked,
        place: Option<PlaceInFile>,
        told_bytes: usize,
    ) -> Result<Slot<'a>, TasksRefusal> {
        let title = instruction.title();
        let given_at = tasks.clock.now();
        let new = |number| Task {
            number,
            title: title.clone(),
            asked,
            place,
            instruction: instruction.as_str().to_string(),
            given_at,
            told_bytes,
            state: State::Starting,
            doing: Doing::Thinks,
            words: String::new(),
            session: None,
            noted: Noted::No,
            changes: Changes::NotKnownYet,
            ended_at: None,
            conversation: None,
        };
        let number = tasks.shared.change(|held| held.take_a_slot(new))?;
        let at_most = Grant::of(tasks.tools.to_do(asked).iter().map(String::as_str));
        let name = Task::name_of(number, &title);
        let ticket = expect_session_with_at_most(&tasks.agents, &name, at_most);
        Ok(Slot {
            tasks,
            number,
            ticket,
            outcome: Outcome::NotStarted,
        })
    }

    fn start(&self, request: StartProgramRequest) -> Result<StartedProgram, TasksRefusal> {
        let started = start_program(&self.tasks.agents, request, self.heard())?;
        Ok(started)
    }

    /// Who hears the program of this task: it goes on when this command has long returned.
    fn heard(&self) -> Heard {
        let hearing = Hearing {
            agents: Arc::clone(&self.tasks.agents),
            shared: Arc::clone(&self.tasks.shared),
            clock: Arc::clone(&self.tasks.clock),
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
    clock: Arc<dyn Clock>,
    number: TaskNumber,
    ticket: Ticket,
}

impl Hearing {
    /// Keeps what was said with the task. A ticket is good for as long as its program runs.
    fn hear(&self, said: &ProgramSaid) {
        let number = self.number;
        let session = session_of_ticket(&self.agents, &self.ticket);
        match said {
            ProgramSaid::Thinks => self.shared.change(|held| held.thinks(number, session)),
            ProgramSaid::BeginsToSpeak => {
                self.shared
                    .change(|held| held.begins_to_speak(number, session));
            }
            ProgramSaid::Piece(piece) => {
                self.shared.change(|held| held.speaks_on(number, piece));
            }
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
                let at = self.clock.now();
                self.shared
                    .change(|held| held.ended(number, at, end, session, tools));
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
