//! The `push_tasks` command of the protocol feature: tells every connection that watches of the tasks.

use std::time::UNIX_EPOCH;

use crate::agents::WhyFailed;
use crate::protocol::main::Protocol;
use crate::protocol::messages::{Push, WireTask};
use crate::tasks::queries::tasks_now::tasks_now;
use crate::tasks::{State, Task, Why};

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
    WireTask {
        number: task.number.0,
        title: task.title,
        file: task.place.file.as_str().to_string(),
        lines: task.place.lines,
        instruction: task.instruction,
        // A clock set before 1970 gives 0.
        given_at: since_1970.map_or(0, |time| time.as_secs()),
        state: state_name(&task.state).to_string(),
        why: why_text(&task.state),
        tool: match task.state {
            State::Working { tool } => tool,
            _ => None,
        },
        words: task.words,
        session: task.session.map(|session| session.get()),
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

/// Why a task failed, for the person to read. The program's own text for it is never passed on, as it may name an account
/// or a folder.
fn why_text(state: &State) -> Option<String> {
    let State::Failed(why) = state else {
        return None;
    };
    let text = match why {
        Why::TheProgram(WhyFailed::NotLoggedIn) => "not logged in: run claude in a terminal",
        Why::TheProgram(WhyFailed::LimitReached) => "the usage limit of the account is reached",
        Why::TheProgram(WhyFailed::ServiceFailed) => "the service behind claude failed",
        Why::TheProgram(WhyFailed::NoAnswer) => "claude ended with no answer",
        Why::NoTools => "the agent lost, or never had, the tools of the core",
        Why::OtherTool(tool) => {
            return Some(format!(
                "the agent called {tool}, which is not a tool of the core"
            ));
        }
    };
    Some(text.to_string())
}
