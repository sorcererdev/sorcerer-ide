//! The rows below a block that an agent works on, which are of no block: one line, or the words of its answer so far. Those are
//! laid out as the block that they will be, so that no row moves when it comes.

use sorcerer_ide::protocol::messages::{WireBlock, WireRole};

use crate::color::colors::Colors;
use crate::columns::cut_to_fit;
use crate::doing::BEGINS;
use crate::frame::Row;
use crate::layout::BlockLayout;
use crate::local_time::LocalTime;
use crate::out_of_date::SHOWN;
use crate::progress::Progress;

/// What is below the text of a block.
#[derive(Default)]
pub(crate) enum Below {
    #[default]
    Nothing,
    TheLine(String),
    TheAnswer(Box<AnswerSoFar>),
}

/// The words of an answer that is no block yet, as the block that they would be now, and its layout.
pub(crate) struct AnswerSoFar {
    pub(crate) block: WireBlock,
    pub(crate) layout: BlockLayout,
}

impl Below {
    /// What `progress` has below `asked`, in a window of so many `columns`. This is what was there before: an answer with
    /// the same words goes on as it is laid out, as this is asked with each key that is typed.
    pub(crate) fn goes_on_with(
        self,
        progress: Option<&Progress>,
        asked: &WireBlock,
        columns: Option<usize>,
        colors: &dyn Colors,
    ) -> Below {
        match (progress, self) {
            (None, _) => Below::Nothing,
            (Some(Progress::Begins), _) => Below::TheLine(BEGINS.to_string()),
            (Some(Progress::Does(line)), _) => Below::TheLine(line.clone()),
            (Some(Progress::Says(words)), Below::TheAnswer(answer))
                if answer.block.text == *words =>
            {
                Below::TheAnswer(answer).in_columns(columns)
            }
            (Some(Progress::Says(words)), _) => {
                let answer = AnswerSoFar::of(words, asked, colors);
                Below::TheAnswer(Box::new(answer)).in_columns(columns)
            }
        }
    }

    /// This in a window of so many `columns`.
    pub(crate) fn in_columns(self, columns: Option<usize>) -> Below {
        match self {
            Below::TheAnswer(answer) => {
                let AnswerSoFar { block, layout } = *answer;
                let layout = layout.in_columns(columns, &block);
                Below::TheAnswer(Box::new(AnswerSoFar { block, layout }))
            }
            other => other,
        }
    }

    /// How many rows it has. Those of an answer are a gap, its header and its text.
    pub(crate) fn row_count(&self) -> usize {
        match self {
            Below::Nothing => 0,
            Below::TheLine(_) => 1,
            Below::TheAnswer(answer) => answer.layout.row_count(),
        }
    }

    /// Row `row` of these, from 0, below the block number `asked`, or the gap behind the last.
    pub(crate) fn row(&self, row: usize, asked: u64, columns: Option<usize>) -> Row {
        match self {
            Below::TheLine(line) if row == 0 => Row::Doing {
                block: asked,
                text: columns.map_or_else(|| line.clone(), |columns| cut_to_fit(line, columns)),
            },
            Below::TheAnswer(answer) if row > 0 => {
                answer
                    .layout
                    .row_of_no_block(&answer.block, row - 1, columns)
            }
            _ => Row::Gap,
        }
    }

    /// The answer, and the row of it that row `row` of these is: 0 is its header. `None` for the gap above that.
    pub(crate) fn answer_on(&self, row: usize) -> Option<(&AnswerSoFar, usize)> {
        match self {
            Below::TheAnswer(answer) => Some((answer, row.checked_sub(1)?)),
            _ => None,
        }
    }
}

impl AnswerSoFar {
    /// `words` as the answer to `asked`. The lines are broken and colored as in the file of that, which is of the same kind.
    fn of(words: &str, asked: &WireBlock, colors: &dyn Colors) -> AnswerSoFar {
        let block = block_of_an_answer(words, asked);
        let layout = BlockLayout::of_no_block(&block, LocalTime::default(), colors);
        AnswerSoFar { block, layout }
    }

    /// The byte of the words that row `row` begins with. `None` for its header and the gap below it.
    pub(crate) fn byte_on(&self, row: usize) -> Option<usize> {
        self.layout.first_byte_of_row(row.checked_sub(1)?)
    }

    /// The row that has `byte` of the words, or `None` where there are not so many.
    pub(crate) fn row_of(&self, byte: usize) -> Option<usize> {
        let has_it = byte < self.block.text.len();
        let row = has_it.then(|| self.layout.row_with_the_byte(byte))??;
        Some(1 + row)
    }
}

/// It has the number 0, which the core gives to no block.
fn block_of_an_answer(words: &str, asked: &WireBlock) -> WireBlock {
    let role = WireRole {
        kind: "answer".to_string(),
        of: Some(asked.number),
        closed: false,
        state: None,
        at: None,
        why: None,
        place: None,
        changed: 0,
        offered: 0,
        sent: None,
    };
    WireBlock {
        number: 0,
        file: asked.file.clone(),
        kind: asked.kind.clone(),
        first_line: String::new(),
        state: SHOWN.to_string(),
        reason: None,
        lines: (1, words.lines().count()),
        text: words.to_string(),
        version: String::new(),
        last_change: 0,
        finding: 0,
        unsaved: false,
        to_review: Vec::new(),
        taken_out: Vec::new(),
        brought: None,
        role: Some(Box::new(role)),
    }
}
