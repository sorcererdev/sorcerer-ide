//! The claude program adapter: runs the `claude` program that the person has installed, with their own login.
#![cfg(unix)]

use std::ffi::OsStr;
use std::io::{ErrorKind, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use rustix::io::Errno;
use rustix::process::{Pid, Signal, WaitId, WaitIdOptions, kill_process, waitid};

use crate::agents::internals::domain::program_said::{
    Heard, ProgramEnd, ProgramSaid, StopHow, WhyFailed,
};
use crate::agents::internals::domain::program_start::{NotStarted, ProgramStart};
use crate::agents::internals::ports::agent_programs::{AgentPrograms, RunningProgram};

use super::claude_command::{PROGRAM, arguments};
use super::claude_output::ClaudeOutput;

/// How long a program has between one signal and the next, harder one.
const UNTIL_THE_NEXT_SIGNAL: Duration = Duration::from_secs(2);

/// How long a program that has given its result, or closed its output, has to end by itself.
const TO_END_BY_ITSELF: Duration = Duration::from_secs(10);

/// How long the output is read once the program is gone. A process that it left behind may hold it open for ever.
const FOR_THE_REST_OF_THE_OUTPUT: Duration = Duration::from_secs(1);

/// With this set to 1 an `@path` in what the agent is told is only text. Else the program itself would read that file, also
/// one outside the repository, and the path may come from the repository: the name of a Markdown section can be one.
const NO_FILE_MENTIONS: &str = "CLAUDE_CODE_DISABLE_FILE_MENTIONS";

/// Variables of the person's own `claude` that would change what an agent of a task may do. The first puts another program
/// between this one and its bridge, which then could not end it. The second leaves the login unread, and the third adds
/// plugins.
const NOT_PASSED_ON: [&str; 3] = [
    "CLAUDE_CODE_SHELL_PREFIX",
    "CLAUDE_CODE_SIMPLE",
    "CLAUDE_CODE_PLUGIN_DIRS",
];

/// The person's `claude`, run in the repository's root.
pub struct ClaudeProgram {
    root: PathBuf,
    /// The path of the core's own program, for the bridge. `None` when it cannot be written as text.
    core: Option<String>,
    /// Held while a program is started, by one at a time. On macOS a pipe is marked as not to be inherited only after it
    /// is made, so a program started in between would keep the input of this one open.
    starting: Arc<Mutex<()>>,
}

impl ClaudeProgram {
    /// The program for the repository whose root is `root`. The core's own path is read here, as the file may be another
    /// one by the time a program starts.
    pub fn in_folder(root: &Path) -> ClaudeProgram {
        let core = std::env::current_exe().ok();
        ClaudeProgram {
            root: root.to_path_buf(),
            core: core.and_then(|path| path.into_os_string().into_string().ok()),
            starting: Arc::default(),
        }
    }

    /// The command that starts the program. Its error stream goes nowhere, as it may say what is private. It has the
    /// person's environment but for the variables named above, and so their login, or their key if they have set one.
    fn command_for(&self, start: &ProgramStart) -> Result<Command, NotStarted> {
        let path = std::env::var_os("PATH").unwrap_or_default();
        let program = program_on_the_path(&path, PROGRAM).ok_or(NotStarted::NotFound)?;
        let core = self.core.as_deref().ok_or(NotStarted::Failed)?;
        let mut command = Command::new(program);
        command
            .args(arguments(start, core))
            .current_dir(&self.root)
            .env(NO_FILE_MENTIONS, "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        for name in NOT_PASSED_ON {
            command.env_remove(name);
        }
        Ok(command)
    }
}

/// The program called `name` in the folders of `path`, a PATH: the first that is there and may be run. Only absolute
/// folders count. With `.`, `bin` or an empty entry a file of the repository would be run as the person's program.
pub fn program_on_the_path(path: &OsStr, name: &str) -> Option<PathBuf> {
    std::env::split_paths(path)
        .filter(|folder| folder.is_absolute())
        .map(|folder| folder.join(name))
        .find(|file| may_be_run(file))
}

fn may_be_run(file: &Path) -> bool {
    std::fs::metadata(file)
        .is_ok_and(|about| about.is_file() && about.permissions().mode() & 0o111 != 0)
}

impl AgentPrograms for ClaudeProgram {
    /// Gives each program a thread of its own, which starts it, hears it, ends it and tells of its end. Nothing else
    /// sends it a signal or takes note of its death, so no signal goes to a number that is another process's by then.
    fn start(
        &self,
        start: &ProgramStart,
        heard: Heard,
    ) -> Result<Arc<dyn RunningProgram>, NotStarted> {
        let command = self.command_for(start)?;
        let instruction = start.instruction.clone();
        let starting = Arc::clone(&self.starting);
        let (happens, happened) = channel();
        let (tell_started, started) = channel();
        let of_the_threads = happens.clone();
        let run = move || {
            let (process, outcome) = match Process::start(command, &starting) {
                Ok(process) => (Some(process), Ok(())),
                Err(refused) => (None, Err(refused)),
            };
            // `start` waits for this below.
            let _ = tell_started.send(outcome);
            if let Some(process) = process {
                heard(ProgramSaid::Ended(end_of(|| {
                    process.run(instruction, &of_the_threads, &happened, &heard)
                })));
            }
        };
        thread::Builder::new()
            .spawn(run)
            .map_err(|_| NotStarted::Failed)?;
        started.recv().unwrap_or(Err(NotStarted::Failed))?;
        Ok(Arc::new(StopsAProgram(happens)))
    }
}

/// How a run ended. A panic has killed the program, as the process was dropped, and is an end with no answer.
fn end_of(run: impl FnOnce() -> ProgramEnd) -> ProgramEnd {
    catch_unwind(AssertUnwindSafe(run)).unwrap_or(ProgramEnd::Failed(WhyFailed::NoAnswer))
}

/// What the thread of a program waits for.
enum Happened {
    Printed(Vec<u8>),
    OutputClosed,
    /// The program is dead, and its number is still its own.
    Died,
    Stop(StopHow),
}

struct StopsAProgram(Sender<Happened>);

impl RunningProgram for StopsAProgram {
    fn stop(&self, how: StopHow) {
        // Nobody listens once the program is gone.
        let _ = self.0.send(Happened::Stop(how));
    }
}

/// A process that is killed when it is dropped, unless it has ended.
struct Process(Child);

impl Drop for Process {
    fn drop(&mut self) {
        // Both do nothing to a process whose end was taken note of.
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

impl Process {
    fn start(mut command: Command, starting: &Mutex<()>) -> Result<Process, NotStarted> {
        let _alone = starting.lock().unwrap_or_else(PoisonError::into_inner);
        match command.spawn() {
            Ok(child) => Ok(Process(child)),
            Err(error) if error.kind() == ErrorKind::NotFound => Err(NotStarted::NotFound),
            Err(_) => Err(NotStarted::Failed),
        }
    }

    /// Hears the program until it is gone, and gives how it ended.
    fn run(
        mut self,
        instruction: String,
        happens: &Sender<Happened>,
        happened: &Receiver<Happened>,
        heard: &Heard,
    ) -> ProgramEnd {
        self.write_and_read_beside(instruction, happens);
        let mut hearing = Hearing {
            output: ClaudeOutput::default(),
            open: true,
            heard,
        };
        self.hear_until_it_dies(happened, &mut hearing);
        let _ = self.0.wait();
        hearing.the_rest(happened);
        hearing.output.ended()
    }

    /// Starts the three threads that can each be held up by the program: one writes its input and closes it, one reads its
    /// output, and one waits for its death without taking note of it.
    fn write_and_read_beside(&mut self, instruction: String, happens: &Sender<Happened>) {
        let input = self.0.stdin.take();
        thread::spawn(move || {
            // A program that has ended, or reads no more, does not want the rest.
            input.map(|mut input| input.write_all(instruction.as_bytes()))
        });
        let output = self.0.stdout.take();
        let printed = happens.clone();
        thread::spawn(move || {
            if let Some(output) = output {
                pass_on(output, &printed);
            }
            printed.send(Happened::OutputClosed)
        });
        let program = Pid::from_child(&self.0);
        let died = happens.clone();
        thread::spawn(move || {
            wait_for_the_death_of(program);
            died.send(Happened::Died)
        });
    }

    fn hear_until_it_dies(&self, happened: &Receiver<Happened>, hearing: &mut Hearing<'_>) {
        let mut ending = Ending::default();
        loop {
            if let Some(signal) = ending.due(Instant::now()) {
                // One that is dying has no use for it.
                let _ = kill_process(Pid::from_child(&self.0), signal);
            }
            match next(happened, ending.next.map(|(at, _)| at)) {
                Some(Happened::Died) => return,
                Some(Happened::Stop(how)) => ending.bring_on(first_signal(how), Instant::now()),
                Some(other) => hearing.take(other),
                None => {}
            }
            if hearing.is_over() {
                ending.bring_on(Signal::TERM, Instant::now() + TO_END_BY_ITSELF);
            }
        }
    }
}

/// The next thing that happens, or `None` when nothing has by `deadline`.
fn next(happened: &Receiver<Happened>, deadline: Option<Instant>) -> Option<Happened> {
    let Some(deadline) = deadline else {
        return happened.recv().ok();
    };
    let left = deadline.saturating_duration_since(Instant::now());
    happened.recv_timeout(left).ok()
}

fn pass_on(mut output: impl Read, printed: &Sender<Happened>) {
    let mut buffer = [0; 64 * 1024];
    loop {
        match output.read(&mut buffer) {
            Ok(0) => return,
            Ok(length) => {
                if printed
                    .send(Happened::Printed(buffer[..length].to_vec()))
                    .is_err()
                {
                    return;
                }
            }
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            Err(_) => return,
        }
    }
}

/// Returns once the program is dead. It stays a dead process until its end is taken note of, so its number is given to no
/// other.
fn wait_for_the_death_of(program: Pid) {
    let only_look = WaitIdOptions::EXITED | WaitIdOptions::NOWAIT;
    while let Err(Errno::INTR) = waitid(WaitId::Pid(program), only_look) {}
}

/// The output as it is heard.
struct Hearing<'a> {
    output: ClaudeOutput,
    /// Whether more can come.
    open: bool,
    heard: &'a Heard,
}

impl Hearing<'_> {
    fn take(&mut self, happened: Happened) {
        match happened {
            Happened::Printed(bytes) => self.output.take(&bytes).into_iter().for_each(self.heard),
            Happened::OutputClosed => self.open = false,
            Happened::Died | Happened::Stop(_) => {}
        }
    }

    /// Whether the program has nothing more to say, and should be gone soon.
    fn is_over(&self) -> bool {
        !self.open || self.output.has_a_result()
    }

    /// Reads what the program printed just before its death.
    fn the_rest(&mut self, happened: &Receiver<Happened>) {
        let deadline = Instant::now() + FOR_THE_REST_OF_THE_OUTPUT;
        while self.open && Instant::now() < deadline {
            if let Some(happened) = next(happened, Some(deadline)) {
                self.take(happened);
            }
        }
    }
}

/// The signals that a program gets until it is gone, each harder than the one before: an interrupt, which ends its turn,
/// then the end signal, then a kill.
#[derive(Default)]
struct Ending {
    /// The next one, and when.
    next: Option<(Instant, Signal)>,
    /// The hardest one sent so far.
    sent: Option<Signal>,
}

impl Ending {
    /// Has `signal` sent at `at`, unless it or a harder one was sent before or a signal comes sooner.
    fn bring_on(&mut self, signal: Signal, at: Instant) {
        let was_sent = self
            .sent
            .is_some_and(|sent| hardness(sent) >= hardness(signal));
        let comes_sooner = self.next.is_some_and(|(sooner, _)| sooner <= at);
        if !was_sent && !comes_sooner {
            self.next = Some((at, signal));
        }
    }

    /// The signal to send now, if its time has come. The next harder one follows 2 seconds later.
    fn due(&mut self, now: Instant) -> Option<Signal> {
        let (_, signal) = self.next.filter(|(at, _)| *at <= now)?;
        self.sent = Some(signal);
        self.next = harder_than(signal).map(|harder| (now + UNTIL_THE_NEXT_SIGNAL, harder));
        Some(signal)
    }
}

fn first_signal(how: StopHow) -> Signal {
    match how {
        StopHow::EndTheTurn => Signal::INT,
        StopHow::AtOnce => Signal::TERM,
    }
}

fn harder_than(signal: Signal) -> Option<Signal> {
    match signal {
        Signal::INT => Some(Signal::TERM),
        Signal::TERM => Some(Signal::KILL),
        _ => None,
    }
}

fn hardness(signal: Signal) -> usize {
    match signal {
        Signal::INT => 0,
        Signal::TERM => 1,
        _ => 2,
    }
}
