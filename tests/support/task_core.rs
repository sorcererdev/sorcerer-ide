//! The tasks over a core in memory, and what the programs of their agents print, for the tests of tasks. No program is
//! started.

use std::ops::Range;
use std::sync::Arc;
use std::time::Duration;

use serde_json::json;
use sorcerer_ide::agents::commands::claim_session::{ClaimSessionRequest, claim_session};
use sorcerer_ide::agents::commands::open_session::{OpenSessionRequest, open_session};
use sorcerer_ide::agents::main::{Agents, TestPrograms};
use sorcerer_ide::agents::{Claimed, Grant, Ticket};
use sorcerer_ide::documents::queries::place_in_block::PlaceInBlockRequest;
use sorcerer_ide::documents::{BlockNow, DocumentName};
use sorcerer_ide::kernel::hex_start::HexStart;
use sorcerer_ide::platform::ports::clock::Clock;
use sorcerer_ide::tasks::commands::give_task::{GiveTaskRequest, give_task};
use sorcerer_ide::tasks::commands::stop_task::stop_task;
use sorcerer_ide::tasks::main::Tasks;
use sorcerer_ide::tasks::queries::tasks_now::tasks_now;
use sorcerer_ide::tasks::{Asked, Task, TaskNumber, TasksRefusal};
use sorcerer_ide::workspace::SessionNumber;

use super::document_core::Core;
use super::moved_clock::MovedClock;

/// A document over version A, with `at` as block 1 and `now` as block 2, and the tasks given in it.
pub struct TaskCore {
    pub core: Core,
    pub agents: Arc<Agents>,
    pub programs: TestPrograms,
    pub tasks: Arc<Tasks>,
    /// It stands at 1,000 seconds.
    pub clock: Arc<MovedClock>,
}

impl TaskCore {
    pub fn new() -> TaskCore {
        TaskCore::over(Core::with_at_and_now())
    }

    pub fn over(core: Core) -> TaskCore {
        TaskCore::with(core, |tasks| tasks)
    }

    /// One that tells news of a task `apart` from the news before, by its clock.
    pub fn with_news_apart(apart: Duration) -> TaskCore {
        let core = Core::with_at_and_now();
        TaskCore::with(core, |tasks| tasks.with_news_apart(apart))
    }

    fn with(core: Core, set_up: impl FnOnce(Tasks) -> Tasks) -> TaskCore {
        let clock = Arc::new(MovedClock::at_seconds(1_000));
        let (agents, programs) = Agents::in_memory_with_programs(Arc::clone(&clock) as Arc<_>);
        let agents = Arc::new(agents);
        let tasks = set_up(Tasks::in_memory(
            Arc::clone(&core.documents),
            Arc::clone(&agents),
            Arc::clone(&clock) as Arc<dyn Clock>,
        ));
        TaskCore {
            core,
            agents,
            programs,
            tasks: Arc::new(tasks),
            clock,
        }
    }

    /// A task with the cursor in `now`.
    pub fn gives(&self, instruction: &str) -> Task {
        self.try_to_give(instruction).unwrap()
    }

    pub fn try_to_give(&self, instruction: &str) -> Result<Task, TasksRefusal> {
        give_task(&self.tasks, &in_now(&self.core, 44..44, instruction))
    }

    /// The session of `program` connects and shows its ticket, as its bridge does. `None` when the ticket is not good.
    pub fn connects(&self, program: usize) -> Option<SessionNumber> {
        connects(&self.agents, self.ticket_of(program))
    }

    /// The ticket on the command line of `program`.
    pub fn ticket_of(&self, program: usize) -> Ticket {
        ticket_of(&self.programs, program)
    }

    pub fn stops(&self, task: u64) -> Result<(), TasksRefusal> {
        stop_task(&self.tasks, TaskNumber(task))
    }

    pub fn now(&self) -> Vec<Task> {
        tasks_now(&self.tasks)
    }

    pub fn task(&self, number: u64) -> Task {
        let mut tasks = self.now().into_iter();
        tasks.find(|task| task.number.0 == number).unwrap()
    }
}

/// A new session that shows `ticket`, as the bridge of a program does. `None` when the ticket is not good.
pub fn connects(agents: &Agents, ticket: Ticket) -> Option<SessionNumber> {
    let may_call = Grant::default();
    let session = open_session(agents, &OpenSessionRequest { may_call });
    let claimed = claim_session(agents, &ClaimSessionRequest { session, ticket });
    (claimed == Claimed::Yes).then_some(session)
}

/// The ticket on the command line of `program`.
pub fn ticket_of(programs: &TestPrograms, program: usize) -> Ticket {
    let started = &programs.started()[program];
    let servers = started.arguments.iter().find(|it| it.contains("--task"));
    let (_, rest) = servers.unwrap().split_once(r#""--task",""#).unwrap();
    Ticket::read(&rest[..32]).unwrap()
}

/// `instruction`, given at the bytes `range` of the block of `now`.
pub fn in_now(core: &Core, range: Range<usize>, instruction: &str) -> GiveTaskRequest {
    let block: BlockNow = core.block(2);
    GiveTaskRequest {
        place: Some(PlaceInBlockRequest {
            document: DocumentName::main(),
            block: block.number,
            version: HexStart::parse(&block.version.to_string()).unwrap(),
            last_change: block.last_change,
            finding: block.finding,
            range,
        }),
        instruction: instruction.to_string(),
        asked: Asked::AChange,
        seen: String::new(),
        goes_on_from: None,
    }
}

/// `instruction`, given where the person's buffer shows no code.
pub fn at_no_code(asked: Asked, instruction: &str) -> GiveTaskRequest {
    GiveTaskRequest {
        place: None,
        instruction: instruction.to_string(),
        asked,
        seen: String::new(),
        goes_on_from: None,
    }
}

/// The line that a program prints when its agent says `text`.
pub fn says(text: &str) -> String {
    let content = json!([{"type": "text", "text": text}]);
    format!(
        "{}\n",
        json!({"type": "assistant", "message": {"content": content}})
    )
}

/// The line that a program prints when its agent calls `tool`, by the program's own name for it.
pub fn calls(tool: &str) -> String {
    let content = json!([{"type": "tool_use", "name": tool, "input": {}}]);
    format!(
        "{}\n",
        json!({"type": "assistant", "message": {"content": content}})
    )
}

/// The line that a program prints when its agent has ended, with its last words.
pub fn answers(text: &str) -> String {
    format!(
        "{}\n",
        json!({"type": "result", "is_error": false, "result": text})
    )
}
