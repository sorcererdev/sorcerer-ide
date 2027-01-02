//! What stands below a question or a task while an agent works on it: what the agent does, or the words that it writes. They
//! are in no block, as the answer is one only once the agent has ended.

use std::collections::BTreeMap;

use sorcerer_ide::kernel::words::text_of_words;
use sorcerer_ide::protocol::messages::{WireBlock, WireTask};

use crate::doing::doing_text;
use crate::role_header::{has_an_answer, is_closed};
use crate::tasks::is_over;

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
    /// What is known from `task`. `None` for one whose agent is gone and has no answer. One that is done has its words until
    /// the block of its answer is there.
    fn of(task: &WireTask) -> Option<Progress> {
        match &task.doing {
            Some(doing) if doing.is == "says" => {
                Progress::of_words(&task.words).or_else(|| Some(Progress::Does(doing_text(doing))))
            }
            Some(doing) => Some(Progress::Does(doing_text(doing))),
            None if task.state == "done" => Progress::of_words(&task.words),
            // A core from before this news says of no agent what it does.
            None => (!is_over(task)).then_some(Progress::Begins),
        }
    }

    fn of_words(words: &str) -> Option<Progress> {
        let text = text_of_words(words);
        (!text.is_empty()).then_some(Progress::Says(text))
    }
}

/// What the agents of the tasks do, by the number of the block that each was given.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ProgressTold(BTreeMap<u64, Option<Progress>>);

impl ProgressTold {
    /// That of `tasks`, oldest first. A block that was given again has that of its newest task.
    pub(crate) fn of(tasks: &[WireTask]) -> ProgressTold {
        let of_a_block = |task: &WireTask| Some((task.in_block?, Progress::of(task)));
        ProgressTold(tasks.iter().filter_map(of_a_block).collect())
    }

    /// What stands below `block`, one of `blocks`. `None` for one that no agent works on, and for one that is closed to its
    /// header.
    ///
    /// The core tells that a question is done before it tells of the answer. Until that is there its words stay.
    pub(crate) fn below(&self, block: &WireBlock, blocks: &[WireBlock]) -> Option<&Progress> {
        if is_closed(block) {
            return None;
        }
        match block.role.as_deref()?.state.as_deref()? {
            "at_work" => match self.0.get(&block.number) {
                Some(told) => told.as_ref(),
                None => Some(&Progress::Begins),
            },
            "done" if !has_an_answer(block.number, blocks) => self.words_of(block.number),
            _ => None,
        }
    }

    fn words_of(&self, asked: u64) -> Option<&Progress> {
        let told = self.0.get(&asked)?.as_ref();
        told.filter(|told| matches!(told, Progress::Says(_)))
    }
}
