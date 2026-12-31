//! What a person does with a line of the notes that is for an agent: marks it, gives it, and goes to what came of it.

use std::ops::Range;

use sorcerer_ide::kernel::note_line::{NOTES_FILE, NoteKind, NoteMark, NoteState};
use sorcerer_ide::protocol::messages::{WireBlock, WireReviewGroup, WireTask};

use crate::actions::action::{Action, AgentAction};
use crate::actions::row::Ran;
use crate::actions::typing::Typing;
use crate::out_of_date::why_out_of_date;
use crate::review_step::{Decision, LineToGive, ReviewStep};
use crate::view::View;
use crate::view::given_indents::DoneWith;

/// Shown when a line without a mark is to be given.
const ONLY_A_NOTE: &str = "a note is only for you: space q asks, space t makes a task";

/// Shown when a line is to be given whose agent has not ended yet.
const AT_WORK_ALREADY: &str = "the agent is at work on this line";

/// Shown when a question is to be given that was answered.
const ANSWERED_ALREADY: &str = "it is answered: the answer is below it";

/// Shown when nobody knows any more what the agent of a task changed.
const NOT_KNOWN_ANY_MORE: &str =
    "what its agent changed is not known any more: space r has all that is to review";

/// What a key that gives a line has to do.
enum WhatToDo {
    Give(LineToGive),
    /// Go to the code that this task changed.
    ShowItsCode(u64),
}

/// The line of the notes that the cursor is on.
struct LineHere<'a> {
    block: &'a WireBlock,
    bytes: Range<usize>,
}

impl View {
    pub(crate) fn run_about_the_agents(&mut self, action: AgentAction) -> Ran {
        match action {
            AgentAction::InsertQuestion => self.mark_a_line(NoteKind::Question),
            AgentAction::InsertTask => self.mark_a_line(NoteKind::Task),
            AgentAction::GiveLine => self.give_the_line(),
            AgentAction::CodeOfTask(task) => self.ask_for_the_code_of(task),
            AgentAction::KeepHere => self.decide_here(Decision::Accept),
            AgentAction::TakeBackHere => self.decide_here(Decision::Reject),
        }
    }

    fn mark_a_line(&mut self, kind: NoteKind) -> Ran {
        let state = NoteState::Open;
        let mark = NoteMark { kind, state }.text();
        self.have_made(Typing::in_view(self).mark_a_line(&mark))
    }

    /// Has the core start an agent on the line. The number of the task comes into the mark as any change of the text does,
    /// and so does the answer later: the keys are free as soon as the core has said that the agent was started.
    fn give_the_line(&mut self) -> Ran {
        if self.take_out_the_indents(DoneWith::All) {
            return Ran::PausesAndRunsAgain;
        }
        self.drop_what_waits();
        match self.what_to_do_with_the_line() {
            Ok(WhatToDo::Give(line)) => {
                self.exchange
                    .ask_about_the_review(ReviewStep::GiveLine(line));
                Ran::Pauses
            }
            Ok(WhatToDo::ShowItsCode(task)) => {
                let show_it = Action::Agent(AgentAction::CodeOfTask(task));
                self.go_on_in_the_other_buffer(vec![show_it]);
                Ran::GoesOn
            }
            Err(why) => {
                self.give_notice(why);
                Ran::GivesUp
            }
        }
    }

    /// What is to be done with the line at the cursor, or why there is nothing to do. A line that says it was given, and on
    /// which no agent is at work, was given in an earlier run of the core: it can be given again.
    fn what_to_do_with_the_line(&self) -> Result<WhatToDo, String> {
        let here = self.line_here().ok_or_else(|| ONLY_A_NOTE.to_string())?;
        if let Some(why) = why_out_of_date(here.block) {
            return Err(why.refusal_text(&here.block.file));
        }
        let line = &here.block.text[here.bytes.clone()];
        let (mark, asked) = NoteMark::read(line).ok_or_else(|| ONLY_A_NOTE.to_string())?;
        match (mark.state, mark.kind) {
            (NoteState::Given(task), _) if self.is_at_work_on_the_notes(task) => {
                Err(AT_WORK_ALREADY.to_string())
            }
            (NoteState::Open | NoteState::Failed(_) | NoteState::Given(_), _) => {
                Ok(WhatToDo::Give(LineToGive::of(here.block, here.bytes)))
            }
            (NoteState::Done(_), NoteKind::Question) => Err(ANSWERED_ALREADY.to_string()),
            (NoteState::Done(task), NoteKind::Task) if self.is_known(task, asked) => {
                Ok(WhatToDo::ShowItsCode(task))
            }
            (NoteState::Done(_), NoteKind::Task) => Err(NOT_KNOWN_ANY_MORE.to_string()),
        }
    }

    fn line_here(&self) -> Option<LineHere<'_>> {
        let head = self.first_head()?;
        let line = self.text().line_at(head)?;
        Some(LineHere {
            block: self.block_number(head.block)?,
            bytes: line.start()..line.end(),
        })
    }

    fn is_at_work_on_the_notes(&self, number: u64) -> bool {
        let is_over = |task: &WireTask| matches!(&*task.state, "done" | "stopped" | "failed");
        self.task_of_the_notes(number)
            .is_some_and(|task| !is_over(task))
    }

    /// Whether task `number` of this run of the core is the one that the line with the text `asked` was given as. Another
    /// run gave the same numbers to other lines.
    fn is_known(&self, number: u64, asked: &str) -> bool {
        self.task_of_the_notes(number)
            .is_some_and(|task| task.instruction.starts_with(asked.trim()))
    }

    fn task_of_the_notes(&self, number: u64) -> Option<&WireTask> {
        let mut listed = self.tasks.listed().iter();
        listed.find(|task| task.number == number && task.file == NOTES_FILE)
    }

    // --- The code of a task ---

    /// Asks the core where the changes of the task are now.
    fn ask_for_the_code_of(&mut self, task: u64) -> Ran {
        self.drop_what_waits();
        self.exchange
            .ask_about_the_review(ReviewStep::CodeOfTask(task));
        Ran::Pauses
    }

    /// Goes to the first change of `task` in `groups`, the list as it is now. What its agent wrote into the notes is no
    /// code.
    pub(super) fn go_to_the_code_of(&mut self, task: u64, groups: &[WireReviewGroup]) {
        let of_the_task = groups.iter().filter(|group| group.task == Some(task));
        let mut rows = of_the_task.flat_map(|group| &group.rows);
        match rows.find(|row| row.file != NOTES_FILE) {
            Some(row) => self.go_to_where_it_is_now(row, groups),
            None => self.stop_reviewing_saying(format!("task {task} has left nothing to review")),
        }
    }
}
