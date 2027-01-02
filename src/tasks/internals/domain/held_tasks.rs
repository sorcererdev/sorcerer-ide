//! The tasks of this run of the core, and what each may do next.

use std::collections::BTreeMap;

use std::time::SystemTime;

use crate::agents::{ConversationId, ProgramEnd, StopHow, ToolCalled, WhyFailed};
use crate::documents::BlockNumber;
use crate::workspace::{EventsAnnounced, SessionNumber};

use super::refusal::TasksRefusal;
use super::saying::{Saying, kept_of};
use super::task::{Changes, Doing, Noted, State, Task, TaskNumber, Why};

/// How many tasks may be at work at one time.
pub const MOST_AT_ONCE: usize = 4;

/// How many tasks are kept, the newest ones. One that is at work is always kept.
const MOST_KEPT: usize = 20;

/// The most that is kept of the name of a tool, in characters.
const LONGEST_TOOL: usize = 64;

/// The tasks, by number. `Program` is what stops the program of one.
///
/// A task goes this way:
///
/// 1. `take_a_slot` gives it a number. Nobody sees it yet.
/// 2. Its program is started. When it is not, `give_the_slot_back` has it never been. Else `started` shows it.
/// 3. `heard` keeps up with what its agent says and does, and `ended` closes it. Both may come before `started` does.
/// 4. `forget` takes it out, or 20 newer ones do.
///
/// Nothing here stops a program or asks who has a ticket. What says that a program is to be stopped gives it back, and the
/// caller does it once it has let go of the lock.
#[derive(Debug)]
pub struct HeldTasks<Program> {
    tasks: BTreeMap<TaskNumber, Held<Program>>,
    last_number: u64,
    takes: Takes,
    /// How many events were followed, by all who follow them.
    followed: EventsAnnounced,
}

/// Whether new tasks are taken.
#[derive(Debug, PartialEq, Eq)]
enum Takes {
    Tasks,
    NoMore,
}

/// Whether an agent had the core's tools when its program ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolsAtTheEnd {
    /// Its session was still connected.
    There,
    /// Its session was closed, or never came.
    Gone,
}

#[derive(Debug)]
struct Held<Program> {
    task: Task,
    saying: Saying,
    /// `None` until it was started.
    program: Option<Program>,
    stop: Option<Stop>,
    /// How many events were announced when its end was first to be written: what its agent did is among those.
    before_its_end: Option<EventsAnnounced>,
}

/// That a task was told to stop.
#[derive(Clone, Debug)]
struct Stop {
    how: StopHow,
    /// What the task is once its program is gone.
    then: State,
}

/// A program that is to be stopped, and how.
pub type ToStop<Program> = (Program, StopHow);

impl<Program> Default for HeldTasks<Program> {
    fn default() -> HeldTasks<Program> {
        HeldTasks {
            tasks: BTreeMap::new(),
            last_number: 0,
            takes: Takes::Tasks,
            followed: EventsAnnounced::default(),
        }
    }
}

impl<Program: Clone> HeldTasks<Program> {
    /// Takes one of the 4 slots for the task that `task` makes of its number.
    pub fn take_a_slot(
        &mut self,
        task: impl FnOnce(TaskNumber) -> Task,
    ) -> Result<TaskNumber, TasksRefusal> {
        if self.takes == Takes::NoMore {
            return Err(TasksRefusal::Closing);
        }
        if self.at_work().count() >= MOST_AT_ONCE {
            return Err(TasksRefusal::TooMany);
        }
        self.last_number += 1;
        let number = TaskNumber(self.last_number);
        let held = Held {
            task: task(number),
            saying: Saying::default(),
            program: None,
            stop: None,
            before_its_end: None,
        };
        self.tasks.insert(number, held);
        Ok(number)
    }

    /// The program of the task was not started: the task never was.
    pub fn give_the_slot_back(&mut self, number: TaskNumber) {
        self.tasks.remove(&number);
    }

    /// The program of the task was started, so the task is shown. Gives it as it is now, and how to stop the program when
    /// a stop came meanwhile.
    pub fn started(
        &mut self,
        number: TaskNumber,
        program: Program,
        conversation: ConversationId,
    ) -> Option<(Task, Option<StopHow>)> {
        let held = self.tasks.get_mut(&number)?;
        held.program = Some(program);
        held.task.conversation = Some(conversation);
        let shown = (held.task.clone(), held.stop.as_ref().map(|stop| stop.how));
        self.drop_the_oldest();
        Some(shown)
    }

    /// The agent, whose session is `session` if it is known, said `words`.
    pub fn said(&mut self, number: TaskNumber, words: &str, session: Option<SessionNumber>) {
        if let Some(held) = self.tasks.get_mut(&number) {
            held.keep_words(words);
            held.is_at_work(None, session);
        }
    }

    /// The agent thinks.
    pub fn thinks(&mut self, number: TaskNumber, session: Option<SessionNumber>) {
        if let Some(held) = self.tasks.get_mut(&number) {
            held.task.doing = Doing::Thinks;
            held.is_at_work(None, session);
        }
    }

    /// The agent begins to write a saying. What it did before stands until there is a letter of it.
    pub fn begins_to_speak(&mut self, number: TaskNumber, session: Option<SessionNumber>) {
        if let Some(held) = self.tasks.get_mut(&number) {
            held.saying.begin();
            held.is_at_work(None, session);
        }
    }

    /// The saying that the agent writes goes on with `piece`.
    pub fn speaks_on(&mut self, number: TaskNumber, piece: &str) {
        if let Some(held) = self.tasks.get_mut(&number) {
            held.saying.go_on_with(piece);
            let so_far = held.saying.kept().to_string();
            held.keep_words(&so_far);
        }
    }

    /// The agent called a tool. One that is not the core's stops the task: the program to stop is given, if it is known.
    pub fn called(
        &mut self,
        number: TaskNumber,
        tool: &ToolCalled,
        session: Option<SessionNumber>,
    ) -> Option<ToStop<Program>> {
        let held = self.tasks.get_mut(&number)?;
        held.task.doing = call_of(tool);
        match tool {
            ToolCalled::OfTheCore { tool, .. } => {
                held.is_at_work(Some(short_name(tool)), session);
                None
            }
            ToolCalled::Other(tool) => {
                let why = Why::OtherTool(short_name(tool));
                held.stop(StopHow::AtOnce, State::Failed(why))
            }
        }
    }

    /// The program is gone. With an answer the task is done, unless no session had its tools or it was stopped.
    ///
    /// With no answer and the tools gone it is `NoTools`. A program that ends by itself loses them too, a moment before or
    /// after its end is told, so `NoTools` does not say which of the two came first.
    pub fn ended(
        &mut self,
        number: TaskNumber,
        at: SystemTime,
        end: ProgramEnd,
        session: Option<SessionNumber>,
        tools: ToolsAtTheEnd,
    ) {
        let Some(held) = self.tasks.get_mut(&number) else {
            return;
        };
        held.task.session = session.or(held.task.session);
        held.task.ended_at = Some(at);
        if let ProgramEnd::Answered(words) = &end {
            held.keep_words(words);
        }
        let by_itself = match (end, held.task.session, tools) {
            (ProgramEnd::Answered(_), Some(_), _) => State::Done,
            (ProgramEnd::Answered(_), None, _)
            | (ProgramEnd::Failed(WhyFailed::NoAnswer), _, ToolsAtTheEnd::Gone) => {
                State::Failed(Why::NoTools)
            }
            (ProgramEnd::Failed(why), _, _) => State::Failed(Why::TheProgram(why)),
        };
        let stopped = held.stop.as_ref().map(|stop| stop.then.clone());
        held.task.state = stopped.unwrap_or(by_itself);
        self.drop_the_oldest();
    }

    /// The person stops the task. One that is over stays as it is, but for one whose block would be given again: it is stopped,
    /// so no other comes in its place.
    pub fn stop(&mut self, number: TaskNumber) -> Result<Option<ToStop<Program>>, TasksRefusal> {
        let held = self.tasks.get_mut(&number);
        let held = held.ok_or(TasksRefusal::NoSuchTask { task: number })?;
        if held.is_to_begin_anew() {
            held.task.state = State::Stopped;
        }
        Ok(held.stop(StopHow::EndTheTurn, State::Stopped))
    }

    /// Stops every task, and takes no more from now on.
    pub fn stop_all(&mut self) -> Vec<ToStop<Program>> {
        self.takes = Takes::NoMore;
        let all = self.tasks.values_mut();
        all.filter_map(|held| held.stop(StopHow::AtOnce, State::Stopped))
            .collect()
    }

    /// Takes out a task that is over.
    pub fn forget(&mut self, number: TaskNumber) -> Result<(), TasksRefusal> {
        let held = self.tasks.get(&number);
        let held = held.ok_or(TasksRefusal::NoSuchTask { task: number })?;
        if held.is_needed() {
            return Err(TasksRefusal::StillWorking { task: number });
        }
        self.tasks.remove(&number);
        Ok(())
    }

    /// A block of the person's notes asks for the task.
    pub fn is_in_block(
        &mut self,
        number: TaskNumber,
        block: BlockNumber,
    ) -> Result<(), TasksRefusal> {
        let held = self.tasks.get_mut(&number);
        let held = held.ok_or(TasksRefusal::NoSuchTask { task: number })?;
        held.task.noted = Noted::In(block);
        Ok(())
    }

    /// The task, if it is over and its end is still to be written in its block. That is so once: whoever gets it here writes
    /// it. It waits until all that was announced before its end was followed. One whose conversation is gone is in no list from
    /// then on, as another comes in its place.
    pub fn take_the_end(&mut self, number: TaskNumber) -> Option<Task> {
        let held = self.tasks.get_mut(&number)?;
        let Noted::In(block) = held.task.noted else {
            return None;
        };
        if !held.task.state.is_over() {
            return None;
        }
        if held.is_to_begin_anew() {
            return self.tasks.remove(&number).map(|held| held.task);
        }
        if !held.ended_before(self.followed) {
            return None;
        }
        held.task.noted = Noted::Written(block);
        Some(held.task.clone())
    }

    /// The first `up_to` events were followed. A task whose end waited for that says so from then on, which is news.
    pub fn were_followed(&mut self, up_to: EventsAnnounced) {
        self.followed = self.followed.max(up_to);
        let followed = self.followed;
        let ended = self.tasks.values_mut();
        for held in ended.filter(|held| held.ended_before(followed)) {
            held.task.changes = Changes::AllFollowed;
        }
    }

    /// Each task that is over ended before the events that come after `announced`, where that was not noted yet.
    pub fn note_the_ends(&mut self, announced: EventsAnnounced) {
        let over = self.tasks.values_mut();
        for held in over.filter(|held| held.task.state.is_over()) {
            held.before_its_end.get_or_insert(announced);
        }
    }

    /// The tasks whose program was started, the oldest first.
    pub fn shown(&self) -> impl Iterator<Item = &Task> {
        let shown = self.tasks.values().filter(|held| held.program.is_some());
        shown.map(|held| &held.task)
    }

    /// The tasks that have a slot: their program runs, or is being started.
    pub fn at_work(&self) -> impl Iterator<Item = &Task> {
        let all = self.tasks.values().map(|held| &held.task);
        all.filter(|task| !task.state.is_over())
    }

    fn drop_the_oldest(&mut self) {
        let oldest_kept = self.tasks.keys().rev().nth(MOST_KEPT - 1).copied();
        self.tasks
            .retain(|number, held| Some(*number) >= oldest_kept || held.is_needed());
    }
}

impl<Program: Clone> Held<Program> {
    /// Whether it cannot go yet: it is at work, or whoever starts it has still to be told how it is.
    fn is_needed(&self) -> bool {
        !self.task.state.is_over() || self.program.is_none()
    }

    /// Something was heard of it. `tool` is the one it called, or `None` when it said something. One that is stopping is
    /// so until it is gone.
    fn is_at_work(&mut self, tool: Option<String>, session: Option<SessionNumber>) {
        self.task.session = session.or(self.task.session);
        self.task.state = match (&self.task.state, tool) {
            (State::Starting, tool) => State::Working { tool },
            (State::Working { .. }, Some(tool)) => State::Working { tool: Some(tool) },
            (as_it_is, _) => as_it_is.clone(),
        };
    }

    /// Keeps `words` as what the agent said last, once there is a letter in them.
    fn keep_words(&mut self, words: &str) {
        let kept = kept_of(words);
        if !kept.is_empty() {
            self.task.words = kept.to_string();
            self.task.doing = Doing::Says;
        }
    }

    /// Has it stop, and gives the program to stop, unless it is over or its program is not known yet: whoever starts that
    /// is told then. What it was first stopped for stays.
    fn stop(&mut self, how: StopHow, then: State) -> Option<ToStop<Program>> {
        if self.task.state.is_over() {
            return None;
        }
        self.task.state = State::Stopping;
        let first = self.stop.take();
        let then = first.as_ref().map_or(then, |first| first.then.clone());
        let was_at_once = first.is_some_and(|first| first.how == StopHow::AtOnce);
        let how = if was_at_once { StopHow::AtOnce } else { how };
        self.stop = Some(Stop { how, then });
        self.program.clone().map(|program| (program, how))
    }

    /// Whether another task is to come in its place, as its conversation is gone and its block was not told yet.
    fn is_to_begin_anew(&self) -> bool {
        let refused = State::Failed(Why::TheProgram(WhyFailed::NotTakenUp));
        self.task.state == refused && matches!(self.task.noted, Noted::In(_))
    }

    /// Whether it ended, and all that was announced before that is among the first `followed` events.
    fn ended_before(&self, followed: EventsAnnounced) -> bool {
        self.before_its_end.is_some_and(|before| before <= followed)
    }
}

fn short_name(tool: &str) -> String {
    let letters = tool.chars().filter(|letter| !letter.is_control());
    letters.take(LONGEST_TOOL).collect()
}

/// What an agent does that called `tool`.
fn call_of(tool: &ToolCalled) -> Doing {
    let (tool, about) = match tool {
        ToolCalled::OfTheCore { tool, about } => (tool, about.clone()),
        ToolCalled::Other(tool) => (tool, None),
    };
    let tool = short_name(tool);
    Doing::Calls { tool, about }
}
