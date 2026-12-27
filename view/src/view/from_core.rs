//! What comes from the core: the answer to what was asked, and the changes that others make.

use sorcerer_ide::protocol::messages::{
    Answer, Push, Reply, WireBlockChange, WireMade, WireRefusal,
};

use crate::actions::edits::{Landing, PlannedEdits, place_after};
use crate::copy::{Applied, Left};
use crate::exchange::{AfterRefusal, Asked};
use crate::opening::Opening;
use crate::selections::position::Position;
use crate::selections::selection_set::SelectionSet;
use crate::view::View;

/// Shown when the core answers an edit with something else than an edit, which it never does.
const NO_ANSWER_TO_TYPING: &str = "the core did not say whether the text was changed";

impl View {
    /// Takes the answer to what was asked last, and goes on with the row that waited for it.
    pub(super) fn take_reply(&mut self, reply: &Reply) {
        match (self.exchange.answered(), reply) {
            (Some(Asked::Typed(planned)), Reply::Ok(Answer::Typed { made, changes, .. })) => {
                self.take_what_was_typed(&planned, made, changes);
            }
            (Some(Asked::Typed(planned)), Reply::Refused(refusal)) => {
                self.take_a_refusal_to_type(planned, refusal);
            }
            (Some(Asked::Typed(_)), Reply::Ok(_)) => {
                self.exchange.end_the_row();
                self.say_that_nothing_was_typed(NO_ANSWER_TO_TYPING.to_string());
            }
            (Some(Asked::DocumentAgain) | None, _) => self.take_the_document(reply),
        }
        if let Some(row) = self.exchange.row_to_go_on_with() {
            self.run_the_row(row);
        }
    }

    /// The edits of `planned` are made, in the changes that `made` numbers. `changes` may have some of
    /// others too. The heads land, at once or after the document has been read, when the copy could not
    /// take a change.
    ///
    /// Nothing is read to learn whether a block is saved: typing never costs a reading.
    fn take_what_was_typed(
        &mut self,
        planned: &PlannedEdits,
        made: &[WireMade],
        changes: &[WireBlockChange],
    ) {
        let landings = planned.landings_after(made, changes);
        match self.apply(made, changes).left {
            Left::Nothing => self.land(&landings),
            Left::ToReadAgain => self.exchange.read_again_and_land(landings),
        }
    }

    fn take_a_refusal_to_type(&mut self, planned: PlannedEdits, refusal: &WireRefusal) {
        match self.exchange.refused(planned, refusal) {
            AfterRefusal::IsAskedAgain => {}
            AfterRefusal::Ends => self.say_that_nothing_was_typed(refusal.text.clone()),
        }
    }

    /// Says `why` the edits of a row, which has ended, were not made. Nothing is left waiting.
    fn say_that_nothing_was_typed(&mut self, why: String) {
        self.drop_what_waits();
        self.give_notice(why);
    }

    /// Takes a reply of the opening exchange, or the document that was read again. Heads that waited
    /// for the document land in it.
    fn take_the_document(&mut self, reply: &Reply) {
        let had_opened = self.has_opened();
        let says_the_summary = self.status == self.document.copy().summary_text();
        self.keeping_the_head_in_the_window(|view| {
            view.document.take_reply(reply, view.colours.as_ref());
            // Until the exchange is done a block may still go in above, and the cursor starts there.
            if !had_opened {
                view.selections = SelectionSet::default();
            }
            view.put_the_selections_in_the_text();
            view.move_the_clicks_in_line(|at| at);
        });
        let opening = std::mem::replace(&mut self.opening, Opening::Done);
        self.opening = opening.after(reply, self.document.copy());
        // They are places in the text as it was at the reply that brought them. Where an agent changed
        // the text above one since, in what this document brings, the head is off by that length.
        let landings = self.exchange.landings_that_waited();
        match reply {
            Reply::Refused(refusal) => {
                self.status = refusal.text.clone();
                self.exchange.reading_refused();
            }
            // Reading again is nobody's action: what the status says of one stays.
            Reply::Ok(_) if had_opened && !says_the_summary => {}
            Reply::Ok(_) => self.status = self.document.copy().summary_text(),
        }
        if !landings.is_empty() && !matches!(reply, Reply::Refused(_)) {
            self.land(&landings);
        }
    }

    /// Leaves a selection at each of `landings`, places in the text as it is now, and shows the first.
    fn land(&mut self, landings: &[Landing]) {
        let text = self.text();
        let landed: SelectionSet = landings
            .iter()
            .map(|landing| landing.selection_in(&text))
            .collect();
        self.selections = landed;
        self.put_the_selections_in_the_text();
        self.selections = self.selections.without_repeats();
        self.show_the_head();
    }

    /// Takes what the core tells of itself. It leaves alone what waits, the keys so far, the notice
    /// and the status.
    pub(super) fn take_push(&mut self, push: &Push) {
        match push {
            Push::BlockChanged { change, .. } => self.take_changes(std::slice::from_ref(change)),
            Push::FileSaved { file, version, .. } => {
                self.document
                    .take_save(file, version, self.colours.as_ref());
            }
        }
    }

    /// Takes the `changes` of others, as [`View::apply`] does. The document is read again when the
    /// copy is not in step after it, and when it cannot tell whether a changed block is saved.
    /// The second can wait a moment, so that a person who types in another window does not
    /// have it read for every key.
    fn take_changes(&mut self, changes: &[WireBlockChange]) {
        let applied = self.apply(&[], changes);
        let copy = self.document.copy();
        if applied.left == Left::ToReadAgain {
            self.exchange.read_again();
        } else if applied
            .changes
            .iter()
            .any(|change| copy.is_in_doubt_after(change))
        {
            self.exchange.read_in_a_moment();
        }
    }

    /// Applies `changes` to the copy, but for those it has, and has the selections and the clicks in line
    /// stay on their text. `made` numbers those that are the view's own edits.
    fn apply(&mut self, made: &[WireMade], changes: &[WireBlockChange]) -> Applied {
        self.keeping_the_head_in_the_window(|view| {
            let applied = view.document.take_changes(changes, view.colours.as_ref());
            view.selections = view.selections.followed(&applied.changes, &view.text());
            view.put_the_selections_in_the_text();
            view.move_the_clicks_in_line(|at| place_after(at, made, &applied.changes));
            applied
        })
    }

    /// Has each click and drag in line go where `followed` says, or to the nearest place before that
    /// the text, which has changed, still has.
    fn move_the_clicks_in_line(&mut self, followed: impl Fn(Position) -> Position) {
        let text = self.document.text();
        self.exchange
            .move_the_places_in_line(|at| text.nearest(followed(at)));
    }

    /// Has `change_the_text` do its work, and moves the window by as little as will have the first
    /// head in it, if it was in it before. A head that was not moves no window.
    fn keeping_the_head_in_the_window<T>(
        &mut self,
        change_the_text: impl FnOnce(&mut View) -> T,
    ) -> T {
        let is_in_it = |view: &View| {
            let head = view.first_head();
            head.is_some_and(|head| view.document.has_in_the_window(head))
        };
        let was_in_it = is_in_it(self);
        let done = change_the_text(self);
        if let Some(head) = self.first_head().filter(|_| was_in_it) {
            self.document.keep_in_the_window(head);
        }
        done
    }

    /// Brings every selection to a place that the text, which has changed, still has, and where the
    /// settings in force let its head rest.
    fn put_the_selections_in_the_text(&mut self) {
        self.selections = self.selections.kept_in(&self.text());
        self.rest_the_heads();
    }

    /// A moment has passed: a block that is behind may have its text by now, and whoever was changing
    /// a block whose mark is in doubt may have done.
    pub(super) fn read_what_waited_a_moment(&mut self) {
        if self.has_something_to_read_in_a_moment() {
            self.exchange.read_again();
        }
    }

    /// Whether a block is behind its file, or a mark is in doubt.
    pub(super) fn has_something_to_read_in_a_moment(&self) -> bool {
        self.exchange.is_to_read_in_a_moment() || self.document.copy().has_a_block_behind()
    }
}
