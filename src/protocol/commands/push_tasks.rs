//! The `push_tasks` command of the protocol feature: tells every connection that watches of the tasks.

use std::time::UNIX_EPOCH;

use crate::protocol::main::Protocol;
use crate::protocol::messages::{Push, WireTask};
use crate::tasks::queries::tasks_now::tasks_now;
use crate::tasks::{State, Task};

/// The `push_tasks` command: pushes every task as it is now to every connection that watches, whichever document it
/// watches.
///
/// It is called after each change to the tasks, by the one thread that waits for their news, and for a `Watch` when there
/// are tasks. The last list told is right, whichever thread tells it: the tasks are read and put in line in one go.
/// It never waits for a client to read.
pub fn push_tasks(protocol: &Protocol) {
    let _one_at_a_time = protocol.one_telling_at_a_time();
    let tasks = tasks_now(&protocol.tasks);
    protocol.link.push(&Push::Tasks {
        working: tasks.iter().filter(|task| !task.state.is_over()).count(),
        tasks: tasks.into_iter().map(wire_task).collect(),
    });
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
