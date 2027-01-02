//! What stands below a question or a task while an agent works on it: what the agent does, or the words that it writes. They
//! are in no block, as the answer is one only once the agent has ended.

use std::collections::BTreeMap;

use sorcerer_ide::kernel::words::text_of_words;
use sorcerer_ide::protocol::messages::{WireBlock, WireTask};

use crate::doing::doing_text;
use crate::role_header::{is_at_work, is_closed};

/// What an agent at work does now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Progress {
    /// Nothing was told of it yet.
    Begins,
    /// `reading src/clock.rs`.
    Does(String),
    /// What it has written so far, as the text that its answer would have.
    Says(String),
}

impl Progress {
    fn of(task: &WireTask) -> Progress {
        let Some(doing) = &task.doing else {
            return Progress::Begins;
        };
        let words = match doing.is.as_str() {
            "says" => text_of_words(&task.words),
            _ => String::new(),
        };
        if words.is_empty() {
            Progress::Does(doing_text(doing))
        } else {
            Progress::Says(words)
        }
    }
}

/// What the agents of the tasks do, by the number of the block that each was given.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ProgressTold(BTreeMap<u64, Progress>);

impl ProgressTold {
    /// That of `tasks`, oldest first. A block that was given again has that of its newest task.
    pub(crate) fn of(tasks: &[WireTask]) -> ProgressTold {
        let of_a_block = |task: &WireTask| Some((task.in_block?, Progress::of(task)));
        ProgressTold(tasks.iter().filter_map(of_a_block).collect())
    }

    /// What stands below `block`. `None` for one that no agent works on, and for one that is closed to its header.
    pub(crate) fn below(&self, block: &WireBlock) -> Option<&Progress> {
        let is_at_work = block.role.as_deref().is_some_and(is_at_work);
        let has_it = is_at_work && !is_closed(block);
        has_it.then(|| self.0.get(&block.number).unwrap_or(&Progress::Begins))
    }
}
