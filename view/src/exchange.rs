//! The exchange with the core once the document is open: what is to be sent, what is awaited, the row of
//! actions that waits for it, and what was pressed meanwhile.

use std::collections::VecDeque;

use sorcerer_ide::protocol::messages::{Request, WireRefusal};

use crate::actions::action::Action;
use crate::actions::edits::{Landing, PlannedEdits};
use crate::actions::row::Row;
use crate::keys::lookup::Pressed;
use crate::pointed::Pointed;
use crate::selections::position::Position;

/// What the answer awaited is to.
pub(crate) enum Asked {
    /// These edits.
    Typed(PlannedEdits),
    /// The whole document, to be read again.
    DocumentAgain,
}

/// Something that is taken in its turn, behind a row that waits and what came before it: what it does
/// depends on what they leave.
pub(crate) enum InLine {
    /// A key.
    Pressed(Pressed),
    /// A click or a drag. The wheel does not wait.
    Pointed(Pointed),
    /// An action asked for by name.
    Action(Action),
}

/// The exchange with the core. One request is in flight at a time, edits before a reading.
///
/// With `x` typed, its edit is to be sent and the row waits. Once it is sent its answer is awaited, and
/// a `y` pressed then is in line. The answer lets the row go on to its end, and then the `y` is taken.
#[derive(Default)]
pub(crate) struct Exchange {
    /// The edits to send.
    to_type: Option<PlannedEdits>,
    tries: Tries,
    reading: Reading,
    awaited: Option<Asked>,
    /// Where the heads go once the document has been read again.
    landings: Vec<Landing>,
    paused: Option<Row>,
    /// The oldest first.
    in_line: VecDeque<InLine>,
}

/// How often the edits asked for last are asked for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Tries {
    #[default]
    First,
    /// Once more, after the core had closed the group they were to go in.
    Second,
}

/// Whether the document is to be read again, which is asked for once at a time. Only a change that
/// does not fit the copy, or a moment that has passed, begins a reading. The document that comes never
/// does, so none leads to the next.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Reading {
    #[default]
    NotNeeded,
    /// It is asked for once a moment has passed, so that many changes make one reading.
    InAMoment,
    /// It is asked for once nothing else is awaited.
    Needed,
}

/// What becomes of a row whose edits were refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AfterRefusal {
    /// The same edits are asked for once more, and the row goes on waiting.
    IsAskedAgain,
    /// The row has ended.
    Ends,
}

impl Exchange {
    // --- What is sent and awaited ---

    /// The next request about `document`, when no answer is awaited. Taking it means it is sent.
    pub(crate) fn next_request(&mut self, document: &str) -> Option<Request> {
        if self.awaited.is_some() {
            return None;
        }
        let (request, asked) = if let Some(planned) = self.to_type.take() {
            (request_to_type(document, &planned), Asked::Typed(planned))
        } else if self.reading == Reading::Needed {
            self.reading = Reading::NotNeeded;
            (request_to_read(document), Asked::DocumentAgain)
        } else {
            return None;
        };
        self.awaited = Some(asked);
        Some(request)
    }

    /// Whether nothing is to be sent and no answer is awaited.
    pub(crate) fn is_settled(&self) -> bool {
        self.awaited.is_none() && self.to_type.is_none() && self.reading != Reading::Needed
    }

    /// An answer has come: what it is to. `None` when none was awaited.
    pub(crate) fn answered(&mut self) -> Option<Asked> {
        self.awaited.take()
    }

    // --- The edits of a row ---

    /// Has `planned` sent. The row that asks for it is to be paused.
    pub(crate) fn ask_to_type(&mut self, planned: PlannedEdits) {
        self.to_type = Some(planned);
        self.tries = Tries::First;
    }

    /// `planned` was refused. Where that is because their group was closed, by an undo or by a key in
    /// another window, they are sent once more, in a group of their own. Any other refusal, and a
    /// second one, ends the row.
    pub(crate) fn refused(&mut self, planned: PlannedEdits, refusal: &WireRefusal) -> AfterRefusal {
        if refusal.reason == "group_closed" && self.tries == Tries::First {
            self.to_type = Some(planned);
            self.tries = Tries::Second;
            AfterRefusal::IsAskedAgain
        } else {
            self.end_the_row();
            AfterRefusal::Ends
        }
    }

    /// Ends the row that waits: what is left of it does not run.
    pub(crate) fn end_the_row(&mut self) {
        self.paused = None;
    }

    // --- The row that waits, and what is in line behind it ---

    /// Keeps `row`, which goes on once the exchange is settled.
    pub(crate) fn pause(&mut self, row: Row) {
        self.paused = Some(row);
    }

    pub(crate) fn has_a_paused_row(&self) -> bool {
        self.paused.is_some()
    }

    /// The row that waited, once there is nothing more for it to wait for.
    pub(crate) fn row_to_go_on_with(&mut self) -> Option<Row> {
        if self.is_settled() {
            self.paused.take()
        } else {
            None
        }
    }

    /// Puts `next` behind all that is in line.
    pub(crate) fn put_in_line(&mut self, next: InLine) {
        self.in_line.push_back(next);
    }

    /// Puts `next` before all that is in line, as it was pressed before them.
    pub(crate) fn put_first_in_line(&mut self, next: InLine) {
        self.in_line.push_front(next);
    }

    /// The first in line, once no row is paused and the exchange is settled. With a reading due the
    /// text is out of step, and an edit planned in it could be refused.
    pub(crate) fn next_in_line(&mut self) -> Option<InLine> {
        if self.has_a_paused_row() || !self.is_settled() {
            None
        } else {
            self.in_line.pop_front()
        }
    }

    /// Whether what comes now goes in line: a row waits, or something is in line before it.
    pub(crate) fn has_a_line(&self) -> bool {
        self.has_a_paused_row() || !self.in_line.is_empty()
    }

    /// Has the place of each click and drag in line go where `moved` says: the text has changed.
    pub(crate) fn move_the_places_in_line(&mut self, moved: impl Fn(Position) -> Option<Position>) {
        for next in &mut self.in_line {
            if let InLine::Pointed(pointed) = next {
                *pointed = pointed.with_its_place(&moved);
            }
        }
    }

    // --- Reading the document again ---

    /// Something has shown that the copy is not in step. A document on its way will do: what was told
    /// before it came is in it.
    pub(crate) fn read_again(&mut self) {
        if !self.awaits_the_document() {
            self.reading = Reading::Needed;
        }
    }

    /// Something in the copy is in doubt, and can wait a moment. A reading that comes sooner will do.
    pub(crate) fn read_in_a_moment(&mut self) {
        if !self.awaits_the_document() && self.reading == Reading::NotNeeded {
            self.reading = Reading::InAMoment;
        }
    }

    pub(crate) fn is_to_read_in_a_moment(&self) -> bool {
        self.reading == Reading::InAMoment
    }

    fn awaits_the_document(&self) -> bool {
        matches!(self.awaited, Some(Asked::DocumentAgain))
    }

    /// Has the document read again, and keeps `landings`, which are places in the text it will have.
    pub(crate) fn read_again_and_land(&mut self, landings: Vec<Landing>) {
        self.landings = landings;
        self.read_again();
    }

    /// The landings that waited for the document, which wait no more. Mostly there are none.
    pub(crate) fn landings_that_waited(&mut self) -> Vec<Landing> {
        std::mem::take(&mut self.landings)
    }

    /// The document could not be read again. A row that waited for nothing else ends.
    pub(crate) fn reading_refused(&mut self) {
        if self.is_settled() {
            self.end_the_row();
        }
    }
}

/// The request to make the edits of `planned`. Each is an undo of its own.
fn request_to_type(document: &str, planned: &PlannedEdits) -> Request {
    Request::TypeInBlocks {
        document: document.to_string(),
        edits: planned.edits.clone(),
        group: None,
    }
}

fn request_to_read(document: &str) -> Request {
    Request::DocumentText {
        document: document.to_string(),
    }
}
