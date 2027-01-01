//! The in-memory agent programs: the test double of the agent programs port of the agents feature.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError, TryLockError};

use crate::agents::internals::domain::program_said::{Heard, ProgramSaid, StopHow};
use crate::agents::internals::domain::program_start::{NotStarted, ProgramStart};
use crate::agents::internals::ports::agent_programs::{AgentPrograms, RunningProgram};

use super::claude_command::arguments;
use super::claude_output::ClaudeOutput;

/// Where the core's own program is, in tests.
const CORE: &str = "/a b/sorcerer-ide";

/// Programs that are never started, as a test sees them: it writes what each prints, and says when each ends. The command
/// line and the reader of the output are the real ones. The programs are counted from 0, in the order they were started.
///
/// What a program says is told on the thread of the test, before `prints` or `ends` returns.
#[derive(Clone, Default)]
pub struct TestPrograms(Arc<Mutex<Held>>);

#[derive(Default)]
struct Held {
    refusal: Option<NotStarted>,
    when_stopped: WhenStopped,
    while_it_starts: Option<Box<dyn FnOnce() + Send>>,
    programs: Vec<Arc<TestProgram>>,
}

#[derive(Clone, Copy, Default)]
enum WhenStopped {
    #[default]
    Ends,
    RunsOn,
}

/// What one program was started with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StartedAs {
    pub arguments: Vec<String>,
    /// All of its standard input.
    pub input: String,
}

struct TestProgram {
    started: StartedAs,
    when_stopped: WhenStopped,
    /// `None` once it has ended.
    running: Mutex<Option<Running>>,
    stops: Mutex<Vec<StopHow>>,
}

struct Running {
    output: ClaudeOutput,
    heard: Heard,
}

impl TestPrograms {
    /// The next program is not started, for this reason.
    pub fn refuse_the_next(&self, refusal: NotStarted) {
        self.held().refusal = Some(refusal);
    }

    /// The programs started from now on do not end when they are stopped, but only by `ends`.
    pub fn run_on_when_stopped(&self) {
        self.held().when_stopped = WhenStopped::RunsOn;
    }

    /// Does `what` while the next program is being started.
    pub fn while_the_next_starts(&self, what: impl FnOnce() + Send + 'static) {
        self.held().while_it_starts = Some(Box::new(what));
    }

    /// `program` prints `bytes`, which need not be whole lines. Once it has ended this does nothing.
    pub fn prints(&self, program: usize, bytes: impl AsRef<[u8]>) {
        self.program(program).prints(bytes.as_ref());
    }

    /// `program` ends by itself. Once it has ended this does nothing.
    pub fn ends(&self, program: usize) {
        self.program(program).ends();
    }

    pub fn started(&self) -> Vec<StartedAs> {
        let programs = &self.held().programs;
        programs
            .iter()
            .map(|program| program.started.clone())
            .collect()
    }

    /// How often `program` was told to stop, and how.
    pub fn stops(&self, program: usize) -> Vec<StopHow> {
        locked(&self.program(program).stops).clone()
    }

    fn program(&self, program: usize) -> Arc<TestProgram> {
        Arc::clone(&self.held().programs[program])
    }

    fn held(&self) -> MutexGuard<'_, Held> {
        locked(&self.0)
    }
}

impl AgentPrograms for TestPrograms {
    fn start(
        &self,
        start: &ProgramStart,
        heard: Heard,
    ) -> Result<Arc<dyn RunningProgram>, NotStarted> {
        let meanwhile = self.held().while_it_starts.take();
        meanwhile.into_iter().for_each(|what| what());
        let mut held = self.held();
        if let Some(refusal) = held.refusal.take() {
            return Err(refusal);
        }
        let output = ClaudeOutput::of(start);
        let program = Arc::new(TestProgram {
            started: StartedAs {
                arguments: arguments(start, CORE),
                input: start.instruction.clone(),
            },
            when_stopped: held.when_stopped,
            running: Mutex::new(Some(Running { output, heard })),
            stops: Mutex::default(),
        });
        held.programs.push(Arc::clone(&program));
        Ok(program)
    }
}

impl RunningProgram for TestProgram {
    fn stop(&self, how: StopHow) {
        locked(&self.stops).push(how);
        self.end_if_stopped();
    }
}

impl TestProgram {
    fn prints(&self, bytes: &[u8]) {
        if let Some(running) = &mut *locked(&self.running) {
            running.prints(bytes);
        }
        self.end_if_stopped();
    }

    fn ends(&self) {
        let ended = locked(&self.running).take();
        if let Some(Running { output, heard }) = ended {
            heard(ProgramSaid::Ended(output.ended()));
        }
    }

    /// Whoever hears what is printed may stop the program there and then. It ends once what it printed is told.
    fn end_if_stopped(&self) {
        let is_stopped = !locked(&self.stops).is_empty();
        let ends = matches!(self.when_stopped, WhenStopped::Ends);
        let is_printing = matches!(self.running.try_lock(), Err(TryLockError::WouldBlock));
        if ends && is_stopped && !is_printing {
            self.ends();
        }
    }
}

impl Running {
    fn prints(&mut self, bytes: &[u8]) {
        self.output.take(bytes).into_iter().for_each(&self.heard);
    }
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
