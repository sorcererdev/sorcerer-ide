//! What a person does with a line of the notes that is for an agent: marks it, gives it, and goes to what came of it.

use std::ops::Range;

use sorcerer_ide::kernel::note_line::{
    NOTES_FILE, NoteKind, NoteMark, NoteState, place_in_the_code,
};
use sorcerer_ide::protocol::messages::{WireBlock, WireReviewGroup, WireTask};

use crate::actions::action::{Action, AgentAction, PaneAction};
use crate::actions::row::Ran;
use crate::actions::typing::Typing;
use crate::out_of_date::{is_up_to_date, why_out_of_date};
use crate::prompt::WantedOfAnAgent;
use crate::review_step::{Decision, LineToGive, PlaceInAFile, ReviewStep};
use crate::tasks::{given_for, is_over};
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
            AgentAction::AskQuestion => self.ask_for_an_instruction(WantedOfAnAgent::AnAnswer),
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
                self.go_on_in_a_pane(PaneAction::Other, vec![show_it]);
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
        match mark.state {
            NoteState::Given(task) if self.is_at_work_on_the_notes(task) => {
                Err(AT_WORK_ALREADY.to_string())
            }
            NoteState::Open | NoteState::Failed(_) | NoteState::Given(_) => {
                Ok(WhatToDo::Give(LineToGive::of(here.block, here.bytes)))
            }
            NoteState::Done(task) => self.what_came_of(task, mark.kind, asked),
        }
    }

    /// Where `enter` leads on the done line of `task`, whose text is `asked`. A question of the notes changed nothing and
    /// has no place in the code, and neither has one that was asked where no code was shown. One that was asked in the code
    /// has.
    fn what_came_of(&self, task: u64, kind: NoteKind, asked: &str) -> Result<WhatToDo, String> {
        match (self.known_task(task, asked), kind) {
            (Some(known), NoteKind::Question) if code_given_for(known).is_some() => {
                Ok(WhatToDo::ShowItsCode(task))
            }
            (_, NoteKind::Question) => Err(ANSWERED_ALREADY.to_string()),
            (Some(_), NoteKind::Task) => Ok(WhatToDo::ShowItsCode(task)),
            (None, NoteKind::Task) => Err(NOT_KNOWN_ANY_MORE.to_string()),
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
        self.task_of_the_notes(number)
            .is_some_and(|task| !is_over(task))
    }

    /// Task `number` of this run of the core, if it is the one that the line with the text `asked` was given as. Another
    /// run gave the same numbers to other lines.
    fn known_task(&self, number: u64, asked: &str) -> Option<&WireTask> {
        let is_the_same = |task: &&WireTask| match code_given_for(task) {
            Some((file, lines)) => {
                let place = place_in_the_code(file, lines.0);
                has_the_title_and_the_place(asked, &task.title, &place)
            }
            None => task.instruction.trim_start().starts_with(asked.trim()),
        };
        self.task_of_the_notes(number).filter(is_the_same)
    }

    fn task_of_the_notes(&self, number: u64) -> Option<&WireTask> {
        let mut listed = self.tasks.listed().iter();
        listed.find(|task| task.number == number && (task.noted || task.file == NOTES_FILE))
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
    /// code. Where it has left none, a task that was given in the code leads to the place it was given at, and any other to
    /// the first block that its agent brought.
    pub(super) fn go_to_the_code_of(&mut self, task: u64, groups: &[WireReviewGroup]) {
        let of_the_task = groups.iter().filter(|group| group.task == Some(task));
        let mut rows = of_the_task.flat_map(|group| &group.rows);
        if let Some(row) = rows.find(|row| row.file != NOTES_FILE) {
            return self.go_to_where_it_is_now(row, groups);
        }
        let mut listed = self.tasks.listed().iter();
        let given = listed
            .find(|other| other.number == task)
            .and_then(code_given_for)
            .map(|(file, lines)| PlaceInAFile::where_a_task_was_given(file, lines));
        match given.or_else(|| self.first_code_brought_for(task)) {
            Some(place) => self.go_to_the_place(place),
            None => self.stop_reviewing_saying(format!("task {task} has left nothing to review")),
        }
    }

    /// The beginning of the first block that the agent of `task` brought and that is still shown.
    fn first_code_brought_for(&self, task: u64) -> Option<PlaceInAFile> {
        let its_agent_brought = |block: &&WireBlock| {
            let brought = block.brought.as_deref();
            brought.is_some_and(|brought| brought.task == Some(task)) && is_up_to_date(block)
        };
        let block = self.blocks().iter().find(its_agent_brought)?;
        Some(PlaceInAFile::first_line_of(block))
    }
}

/// Whether `asked`, the text of a line, is that of a task with this `title` that was given at `place` in the code:
/// `read it once  @ src/a.rs:35` for `read it once` and `@ src/a.rs:35`. The
/// title has no control character, so a tab does not count.
fn has_the_title_and_the_place(asked: &str, title: &str, place: &str) -> bool {
    asked.replace('\t', "").starts_with(title) && asked.contains(place)
}

/// The file and the lines of the code that `task` was given for. `None` for one of the notes, and for one that was given
/// where no code was shown.
fn code_given_for(task: &WireTask) -> Option<(&str, (usize, usize))> {
    given_for(task).filter(|(file, _)| *file != NOTES_FILE)
}
