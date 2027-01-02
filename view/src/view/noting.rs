//! What a person does with the blocks of the notes: makes one, moves or closes one,
//! gives one to an agent, goes to what
//! came of it, and leaves an empty one.

use sorcerer_ide::protocol::messages::{
    WireBlock, WireDirection, WirePlaceAsked, WirePlaceShown, WireReviewGroup, WireRole, WireTask,
    WireToMake,
};

use crate::actions::action::{Action, AgentAction, PaneAction};
use crate::actions::row::Ran;
use crate::actions::typing::Typing;
use crate::arrange_step::ArrangeStep;
use crate::out_of_date::{is_up_to_date, why_out_of_date};
use crate::prompt::WantedOfAnAgent;
use crate::review_step::{Decision, PlaceInAFile, ReviewStep};
use crate::role_header::{is_closed, is_code, places_told_on};
use crate::selections::position::Position;
use crate::selections::selection::Selection;
use crate::tasks::given_for;
use crate::view::View;
use crate::view::given_indents::DoneWith;

/// Shown when a block is to be given that asks for nothing.
const ONLY_A_TEXT: &str = "a text is only for you: space q asks, space t makes a task";

/// Shown when a question is to be given that was answered.
const ANSWERED_ALREADY: &str = "it is answered: the answer is below it";

/// Shown when nobody knows any more what the agent of a task changed.
const NOT_KNOWN_ANY_MORE: &str =
    "what its agent changed is not known any more: space r has all that is to review";

/// Shown when nothing is there any more of what an agent offered.
const ALL_ARE_GONE: &str = "the places are all gone";

/// What a key that gives a block has to do.
enum WhatToDo {
    /// Open the block with this number, which is closed, and nothing more: what it asks for is not on the screen.
    Open(u64),
    /// Give the block with this number. The core refuses one that an agent is at work on.
    Give(u64),
    /// Go to the code, which this action does there.
    ShowItsCode(AgentAction),
}

/// An empty block that a person leaves, and where the cursor is then.
struct Leaving {
    block: u64,
    landing: Position,
}

impl View {
    pub(crate) fn run_about_the_agents(&mut self, action: &AgentAction) -> Ran {
        match action {
            AgentAction::Insert(what) => self.make_a_block_here(*what),
            AgentAction::FirstNote => self.make_a_block_here(WireToMake::AText),
            AgentAction::GiveBlock => self.give_the_block(),
            AgentAction::Fold => self.close_or_open_the_block(),
            AgentAction::MoveBlock(to) => self.move_the_block(*to),
            AgentAction::CodeOfTask(task) => self.ask_for_the_code_of(*task),
            AgentAction::ShowOffered(block) => self.ask_for_what_was_offered(*block),
            AgentAction::CodeAt { file, lines, line } => {
                self.go_to_the_code_at(file, *lines, *line)
            }
            AgentAction::KeepHere => self.decide_here(Decision::Accept),
            AgentAction::TakeBackHere => self.decide_here(Decision::Reject),
            AgentAction::AskQuestion => self.ask_for_an_instruction(WantedOfAnAgent::AnAnswer),
        }
    }

    // --- Making a block and leaving it ---

    /// Has the core make an empty block for `what`. The cursor is in it then, and what is pressed meanwhile is for it.
    fn make_a_block_here(&mut self, what: WireToMake) -> Ran {
        if self.take_out_the_indents(DoneWith::All) {
            return Ran::PausesAndRunsAgain;
        }
        self.drop_what_waits();
        let at = self.listed_block_at_the_head();
        self.exchange.ask_to_make_here(at, what);
        Ran::Pauses
    }

    /// Takes out what is before each cursor. In an empty block of the notes it takes the block out, as the line that one is.
    /// The cursor is then at the end of the block above, or where there is none at the beginning of the one below. The last
    /// block stays.
    pub(crate) fn delete_back_or_leave(&mut self) -> Ran {
        let Some(leaving) = self.empty_block_to_leave() else {
            return self.have_made(Typing::in_view(self).delete_back());
        };
        self.drop_what_waits();
        self.exchange.ask_to_leave(leaving.block, leaving.landing);
        Ran::Pauses
    }

    fn empty_block_to_leave(&self) -> Option<Leaving> {
        let [selection] = self.selections() else {
            return None;
        };
        let number = selection.head().block;
        let blocks = self.blocks();
        let index = blocks.iter().position(|block| block.number == number)?;
        let block = &blocks[index];
        if !Selection::is_empty(selection) || block.role.is_none() || !is_blank(block) {
            return None;
        }
        let above = index.checked_sub(1).map(|above| end_of(&blocks[above]));
        let below = blocks.get(index + 1).map(beginning_of);
        Some(Leaving {
            block: number,
            landing: above.or(below)?,
        })
    }

    // --- Moving a block and closing it ---

    /// Has the block with the cursor moved one place, with its exchange. The cursor stays on its character, and what
    /// is pressed meanwhile finds the new order.
    fn move_the_block(&mut self, to: WireDirection) -> Ran {
        self.arrange(|block| ArrangeStep::Move {
            block: block.number,
            to,
        })
    }

    /// Has the block with the cursor closed to its header, or opened where it is closed.
    fn close_or_open_the_block(&mut self) -> Ran {
        self.arrange(|block| ArrangeStep::Close {
            block: block.number,
            closed: !is_closed(block),
        })
    }

    fn arrange(&mut self, step: impl FnOnce(&WireBlock) -> ArrangeStep) -> Ran {
        if self.take_out_the_indents(DoneWith::All) {
            return Ran::PausesAndRunsAgain;
        }
        self.drop_what_waits();
        let head = self.first_head();
        let Some(block) = head.and_then(|head| self.block_number(head.block)) else {
            return Ran::GivesUp;
        };
        let step = step(block);
        self.exchange.ask_to_arrange(step);
        Ran::Pauses
    }

    // --- Giving a block ---

    /// Has the core start an agent on the block. That one is at work comes with the role of the block, and so does the end
    /// later: the keys are free as soon as the core has said that the agent was started.
    fn give_the_block(&mut self) -> Ran {
        if self.take_out_the_indents(DoneWith::All) {
            return Ran::PausesAndRunsAgain;
        }
        self.drop_what_waits();
        match self.what_to_do_with_the_block() {
            Ok(WhatToDo::Open(block)) => {
                let closed = false;
                self.exchange
                    .ask_to_arrange(ArrangeStep::Close { block, closed });
                Ran::Pauses
            }
            Ok(WhatToDo::Give(block)) => {
                self.the_block_is_to_be_sent(block);
                self.exchange
                    .ask_about_the_review(ReviewStep::GiveBlock(block));
                Ran::Pauses
            }
            Ok(WhatToDo::ShowItsCode(action)) => {
                self.go_on_in_a_pane(PaneAction::Other, vec![Action::Agent(action)]);
                Ran::GoesOn
            }
            Err(why) => {
                self.give_notice(why);
                Ran::GivesUp
            }
        }
    }

    /// What is to be done with the block at the cursor, or why there is nothing to do.
    fn what_to_do_with_the_block(&self) -> Result<WhatToDo, String> {
        let only_a_text = || ONLY_A_TEXT.to_string();
        let head = self.first_head().ok_or_else(only_a_text)?;
        let block = self.block_number(head.block).ok_or_else(only_a_text)?;
        if is_closed(block) {
            return Ok(WhatToDo::Open(block.number));
        }
        if let Some(why) = why_out_of_date(block) {
            return Err(why.refusal_text(&block.file));
        }
        match &block.role {
            Some(role) if is_code(role) => {
                Ok(WhatToDo::ShowItsCode(code_shown_by(block, head.byte)))
            }
            Some(role) if role.state.as_deref() == Some("done") => self.what_came_of(block, role),
            Some(role) if role.state.is_some() => Ok(WhatToDo::Give(block.number)),
            // The places stand in the header of an answer, and its question has them.
            Some(_) if places_told_on(block, self.blocks()) > 0 => Ok(WhatToDo::ShowItsCode(
                AgentAction::ShowOffered(block.number),
            )),
            _ => Err(only_a_text()),
        }
    }

    /// Where `enter` leads on a block that is done: for a task to the first change that its agent made, while this core knows
    /// the task, and else to the place in the code that it was asked at. A question changed nothing, and one that was asked
    /// at no code has its answer below it and nothing more.
    ///
    /// The places that its agent offers come first. Only a task that changed something, and has an answer to tell of its
    /// places, leads to its change before them.
    fn what_came_of(&self, block: &WireBlock, role: &WireRole) -> Result<WhatToDo, String> {
        let is_a_question = role.kind == "question";
        let offered = (role.offered > 0).then_some(AgentAction::ShowOffered(block.number));
        let task = self
            .task_of_the_block(block.number)
            .filter(|_| !is_a_question)
            .map(|task| AgentAction::CodeOfTask(task.number));
        let place = role.place.as_ref().map(code_asked_about);
        let why_not = if is_a_question {
            ANSWERED_ALREADY
        } else {
            NOT_KNOWN_ANY_MORE
        };
        let its_answer_has_the_places = places_told_on(block, self.blocks()) == 0;
        let action = if its_answer_has_the_places && role.changed > 0 {
            task.or(offered)
        } else {
            offered.or(task)
        };
        let action = action.or(place).ok_or_else(|| why_not.to_string())?;
        Ok(WhatToDo::ShowItsCode(action))
    }

    /// The newest task of this run of the core that the block asked for.
    fn task_of_the_block(&self, block: u64) -> Option<&WireTask> {
        let listed = self.tasks.listed().iter();
        listed
            .filter(|task| task.in_block == Some(block))
            .max_by_key(|task| task.number)
    }

    // --- The code of a task ---

    /// Goes to these lines of the code, in the block that shows them, or has one added first.
    fn go_to_the_code_at(&mut self, file: &str, lines: (usize, usize), line: usize) -> Ran {
        self.drop_what_waits();
        self.go_to_the_place(PlaceInAFile::on_a_line(file, line, lines));
        if self.exchange.is_settled() {
            Ran::GoesOnFromALanding
        } else {
            Ran::Pauses
        }
    }

    /// Asks the core where the changes of the task are now.
    fn ask_for_the_code_of(&mut self, task: u64) -> Ran {
        self.drop_what_waits();
        self.exchange
            .ask_about_the_review(ReviewStep::CodeOfTask(task));
        Ran::Pauses
    }

    /// Has the core show what the agent offered that worked on `block` of the notes.
    fn ask_for_what_was_offered(&mut self, block: u64) -> Ran {
        self.drop_what_waits();
        self.exchange
            .ask_about_the_review(ReviewStep::ShowOffered(block));
        Ran::Pauses
    }

    /// Goes to the `first` place that was offered and says how many are `gone`. The document is read again, as the reply does
    /// not say where the new blocks are.
    pub(super) fn go_to_what_was_offered(&mut self, first: Option<&WirePlaceShown>, gone: usize) {
        let Some(first) = first else {
            return self.stop_reviewing_saying(ALL_ARE_GONE.to_string());
        };
        // A block that is new begins with the place.
        let beginning = Position {
            block: first.block,
            byte: 0,
        };
        let shown = self.block_number(first.block).map(|block| {
            let place = PlaceInAFile::on_a_line(&block.file, first.line, block.lines);
            place.within(block)
        });
        self.read_again_and_go_to(shown.unwrap_or(beginning));
        match gone {
            0 => {}
            1 => self.give_notice("1 of them is gone".to_string()),
            gone => self.give_notice(format!("{gone} of them are gone")),
        }
    }

    /// Goes to the first change of `task` in `groups`, the list as it is now. Where it has left none, a task that was given in
    /// the code leads to the place it was given at, and any other to the first block that its agent brought.
    pub(super) fn go_to_the_code_of(&mut self, task: u64, groups: &[WireReviewGroup]) {
        let of_the_task = groups.iter().filter(|group| group.task == Some(task));
        let mut rows = of_the_task.flat_map(|group| &group.rows);
        if let Some(row) = rows.next() {
            return self.go_to_where_it_is_now(row, groups);
        }
        let mut listed = self.tasks.listed().iter();
        let given = listed
            .find(|other| other.number == task)
            .and_then(given_for)
            .map(|(file, lines)| PlaceInAFile::where_something_was_asked(file, lines));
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

/// Where something was asked: the cursor goes to the first line of that.
fn code_asked_about(place: &WirePlaceAsked) -> AgentAction {
    AgentAction::CodeAt {
        file: place.file.clone(),
        lines: place.lines,
        line: place.lines.0,
    }
}

/// The code that `block` of the notes shows, with the cursor at `byte` of it: in the code it goes to the same line.
fn code_shown_by(block: &WireBlock, byte: usize) -> AgentAction {
    let above = block.text.get(..byte).unwrap_or(&block.text);
    AgentAction::CodeAt {
        file: block.file.clone(),
        lines: block.lines,
        line: block.lines.0 + above.matches('\n').count(),
    }
}

/// Whether nothing is in the block but the end of its one line.
fn is_blank(block: &WireBlock) -> bool {
    matches!(&*block.text, "" | "\n" | "\r\n")
}

fn beginning_of(block: &WireBlock) -> Position {
    Position {
        block: block.number,
        byte: 0,
    }
}

/// Behind the last character of the block's last line.
fn end_of(block: &WireBlock) -> Position {
    let text = &block.text;
    let text = text.strip_suffix('\n').unwrap_or(text);
    let text = text.strip_suffix('\r').unwrap_or(text);
    Position {
        block: block.number,
        byte: text.len(),
    }
}
