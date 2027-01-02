//! Builds the tasks feature: with its real adapters when the core runs, or with
//! in-memory doubles for tests.
//!
//! [`Tasks`] is the feature as its commands and queries take it, as their first
//! argument: the documents that a task is given in, the agents whose programs work on it, the clock that says when it was
//! given, and the tasks of this run. The program's `main.rs` calls [`Tasks::real`], a test calls
//! [`Tasks::in_memory`]. This is the only file of the feature that names an adapter.

use std::sync::Arc;
use std::time::Duration;

use crate::agents::main::{Agents, StartedProgram};
use crate::documents::main::Documents;
use crate::platform::adapters::system_clock::SystemClock;
use crate::platform::ports::clock::Clock;
use crate::tasks::internals::domain::asked::ToolsOfTasks;
use crate::tasks::internals::domain::shared_tasks::SharedTasks;

/// An agent that writes has news with each word, and a window has enough of it 10 times in a second.
const NEWS_APART: Duration = Duration::from_millis(100);

pub struct Tasks {
    /// The documents that a place is named in.
    pub(super) documents: Arc<Documents>,
    /// The agents, which know the sessions and start the programs.
    pub(super) agents: Arc<Agents>,
    /// The names of the core's tools that the agent of a task may call, for a change and for an answer.
    pub(super) tools: ToolsOfTasks,
    /// The tasks of this run. Whatever hears a program holds on to them too.
    pub(super) shared: Arc<SharedTasks<StartedProgram>>,
    /// How long after the last news of a task the next one is told.
    pub(super) news_apart: Duration,
    // The ports, each filled by `real` and `in_memory` below.
    pub(super) clock: Arc<dyn Clock>,
}

impl Tasks {
    /// The feature as the running core uses it, with its real adapters. `tools` are the names of the core's tools, such as
    /// `read_node`: the agent of a task gets these and no other. They are handed down, as this feature does not rest on
    /// the one that has them.
    pub fn real(documents: Arc<Documents>, agents: Arc<Agents>, tools: ToolsOfTasks) -> Self {
        Self {
            documents,
            agents,
            tools,
            shared: Arc::default(),
            news_apart: NEWS_APART,
            // Each port's real adapter.
            clock: Arc::new(SystemClock),
        }
    }

    /// The feature as a test uses it: on the given documents and agents, which are themselves in memory, so nothing
    /// touches the disk, the network or the real clock, and no program is started. Its agents get `nodes` and
    /// `add_blocks` for an answer, and `replace_node` and `remove_blocks` too for a change.
    pub fn in_memory(
        documents: Arc<Documents>,
        agents: Arc<Agents>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        let names = |names: &[&str]| names.iter().map(ToString::to_string).collect();
        Self {
            documents,
            agents,
            tools: ToolsOfTasks {
                all: names(&["nodes", "replace_node", "add_blocks", "remove_blocks"]),
                reading: names(&["nodes", "add_blocks"]),
            },
            shared: Arc::default(),
            news_apart: Duration::ZERO,
            // Each port's in-memory double.
            clock,
        }
    }

    /// The same with this time between two pieces of news. One in memory has none until this is called, so it tells each
    /// at once.
    pub fn with_news_apart(self, news_apart: Duration) -> Self {
        Self { news_apart, ..self }
    }
}
