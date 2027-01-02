//! The `push_tasks` command of the protocol feature: tells every connection that watches of the tasks.

use std::time::UNIX_EPOCH;

use crate::protocol::main::Protocol;
use crate::protocol::messages::{Push, WireDoing, WireProgress, WireTask};
use crate::tasks::queries::tasks_now::tasks_now;
use crate::tasks::{Doing, State, Task};

/// The `push_tasks` command: pushes what is new of the tasks to every connection that watches, whichever document it
/// watches.
///
/// Where the agents at work only do something else, or write on, that is a small push: of `A clock can`, pushed before, and
/// `A clock can be set` it has ` be set` alone. A connection that does not hear those gets every task as it is now in its
/// place, and so do all of them where anything else is new.
///
/// It is called after each change to the tasks, by the one thread that waits for their news. The last thing told is right,
/// whichever thread tells it: the tasks are read and put in line in one go. It never waits for a client to read.
pub fn push_tasks(protocol: &Protocol) {
    let mut pushed = protocol.one_telling_at_a_time();
    let tasks = wire_tasks(protocol);
    match progress_between(&pushed, &tasks) {
        Some(progress) => protocol
            .link
            .push_progress(&Push::Progress { tasks: progress }, &all_of(&tasks)),
        None => protocol.link.push(&all_of(&tasks)),
    }
    *pushed = tasks;
}

/// Pushes every task as it is now to every connection that watches, when there are any. It is for a `Watch`: the one that has
/// just opened knows of none, and what is pushed from then on goes on from this list.
pub(super) fn push_every_task(protocol: &Protocol) {
    let mut pushed = protocol.one_telling_at_a_time();
    let tasks = wire_tasks(protocol);
    if !tasks.is_empty() {
        protocol.link.push(&all_of(&tasks));
    }
    *pushed = tasks;
}

fn wire_tasks(protocol: &Protocol) -> Vec<WireTask> {
    let tasks = tasks_now(&protocol.tasks);
    tasks.into_iter().map(wire_task).collect()
}

fn all_of(tasks: &[WireTask]) -> Push {
    let at_work = |task: &&WireTask| !matches!(&*task.state, "done" | "stopped" | "failed");
    Push::Tasks {
        working: tasks.iter().filter(at_work).count(),
        tasks: tasks.to_vec(),
    }
}

/// What a small push says for a client that has the tasks `before` to have them as `now`. `None` where it cannot say all of
/// that, and where there is nothing to say.
fn progress_between(before: &[WireTask], now: &[WireTask]) -> Option<Vec<WireProgress>> {
    if before.len() != now.len() {
        return None;
    }
    let others = before.iter().zip(now).filter(|(before, now)| before != now);
    let progress: Option<Vec<WireProgress>> = others
        .map(|(before, now)| progress_of(before, now))
        .collect();
    progress.filter(|progress| !progress.is_empty())
}

fn progress_of(before: &WireTask, now: &WireTask) -> Option<WireProgress> {
    let from = bytes_in_common(&before.words, &now.words);
    let progress = WireProgress {
        task: now.number,
        doing: now.doing.clone()?,
        from,
        text: now.words[from..].to_string(),
    };
    let says_it_all = before.after(&progress).as_ref() == Some(now);
    says_it_all.then_some(progress)
}

/// How many bytes `one` and `other` both begin with, in whole letters.
fn bytes_in_common(one: &str, other: &str) -> usize {
    let letters = one.chars().zip(other.chars());
    let same = letters.take_while(|(one, other)| one == other);
    same.map(|(letter, _)| letter.len_utf8()).sum()
}

/// A task as a reply and a push both carry it. Its conversation is not told, as nobody has a use for it yet.
pub(super) fn wire_task(task: Task) -> WireTask {
    let since_1970 = task.given_at.duration_since(UNIX_EPOCH);
    let place = task
        .place
        .map(|place| (place.file.to_string(), place.lines));
    // At no code: an older window reads no list with a task that has neither.
    let (file, lines) = place.unwrap_or_default();
    WireTask {
        number: task.number.0,
        title: task.title,
        file,
        lines,
        instruction: task.instruction,
        // A clock set before 1970 gives 0.
        given_at: since_1970.map_or(0, |time| time.as_secs()),
        state: state_name(&task.state).to_string(),
        why: match &task.state {
            State::Failed(why) => Some(why.text()),
            _ => None,
        },
        doing: (!task.state.is_over()).then(|| wire_doing(task.doing)),
        tool: match task.state {
            State::Working { tool } => tool,
            _ => None,
        },
        words: task.words,
        session: task.session.map(|session| session.get()),
        noted: task.noted.block().is_some(),
        in_block: task.noted.block().map(|block| block.0),
    }
}

fn wire_doing(doing: Doing) -> WireDoing {
    let (is, tool, about) = match doing {
        Doing::Thinks => ("thinks", None, None),
        Doing::Calls { tool, about } => ("calls", Some(tool), about),
        Doing::Says => ("says", None, None),
    };
    let is = is.to_string();
    WireDoing { is, tool, about }
}

fn state_name(state: &State) -> &'static str {
    match state {
        State::Starting => "starting",
        State::Working { .. } => "working",
        State::Stopping => "stopping",
        State::Done => "done",
        State::Stopped => "stopped",
        State::Failed(_) => "failed",
    }
}
