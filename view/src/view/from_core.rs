//! What comes from the core: the answer to what was asked, and the changes that others make.

use std::collections::BTreeMap;

use sorcerer_ide::protocol::messages::{
    Answer, Push, Reply, WireBlockChange, WireMade, WireRefusal, WireSavedFile,
};

use crate::actions::edits::{Landing, PlannedEdits, landing_of_a_turn, place_after};
use crate::copy::{Applied, Left};
use crate::exchange::{AfterRefusal, Asked};
use crate::opening::{Awaited, Opening};
use crate::selections::position::Position;
use crate::selections::selection::Selection;
use crate::selections::selection_set::SelectionSet;
use crate::view::View;

/// Shown when the core answers an edit, an undo or a redo with something else than what it changed,
/// which it never does.
const NO_ANSWER_ABOUT_THE_TEXT: &str = "the core did not say whether the text was changed";

/// Shown when the core answers a save with something else than what was saved, which it never does.
const NO_ANSWER_TO_SAVING: &str = "the core did not say what was saved";

/// Shown while there is no connection, whatever keys are pressed.
const CORE_IS_GONE: &str = "the core is not answering; trying again";

/// Shown with it, and until the next key, when nobody can say whether the last edit was made.
const LOOK_AT_WHAT_WAS_TYPED: &str = "Look at the last thing you typed";

impl View {
    // --- The connection ---

    /// The connection has closed. Nothing that was asked for is asked again, as the core may have done it:
    /// the row that waits ends, and what is in line behind it is dropped. The copy stays, to move in.
    ///
    /// With the edit of an `a` in flight the status row says so, and asks to look at what was typed.
    pub(super) fn take_the_close_of_the_link(&mut self) {
        let is_in_doubt = self.exchange.has_an_edit_in_doubt() || self.asks_to_look();
        self.end_what_waits_for_the_core();
        // Where the document had not come, the selections are those of the one before it.
        if self.has_opened() {
            self.files_before = self.files_of_the_blocks();
        }
        self.opening = Opening::Closed;
        self.status = CORE_IS_GONE.to_string();
        self.notice = is_in_doubt.then(|| format!("{CORE_IS_GONE}. {LOOK_AT_WHAT_WAS_TYPED}"));
    }

    /// There is another connection. The document is awaited as at the start, with the same file to show.
    pub(super) fn open_again(&mut self) {
        let show = self.show.clone();
        self.opening = Opening::Awaiting(Awaited::Document { show });
        if self.asks_to_look() {
            self.give_notice(LOOK_AT_WHAT_WAS_TYPED.to_string());
        }
    }

    /// Whether the status row asks to look at what was typed, and no key was pressed since.
    fn asks_to_look(&self) -> bool {
        let notice = self.notice.as_deref();
        notice.is_some_and(|notice| notice.ends_with(LOOK_AT_WHAT_WAS_TYPED))
    }

    /// Ends the row that waits, and closes the open change after it: what is typed next is another one. An
    /// operator, a count and a sequence of keys that wait with no row for the next key go on waiting.
    fn end_what_waits_for_the_core(&mut self) {
        // The blanks of a given indent stay, as nobody can be asked to take them out.
        self.set_the_given_indents(Vec::new());
        if let Some(row) = std::mem::take(&mut self.exchange).into_the_paused_row() {
            self.take_the_end_of(row);
            self.drop_what_waits();
        }
        self.changes = std::mem::take(&mut self.changes).closed();
    }

    /// The file of each block, by the block's number.
    fn files_of_the_blocks(&self) -> BTreeMap<u64, String> {
        let blocks = self.blocks().iter();
        blocks
            .map(|block| (block.number, block.file.clone()))
            .collect()
    }

    // --- Replies ---

    /// Takes the answer to what was asked last, and goes on with the row that waited for it.
    pub(super) fn take_reply(&mut self, reply: &Reply) {
        match (self.exchange.answered(), reply) {
            (
                Some(Asked::Typed(planned)),
                Reply::Ok(Answer::Typed {
                    group,
                    made,
                    changes,
                }),
            ) => {
                self.join_the_open_change(*group);
                self.keep_what_was_replaced(&planned);
                self.take_what_was_typed(&planned, made, changes);
            }
            (Some(Asked::Typed(planned)), Reply::Refused(refusal)) => {
                self.take_a_refusal_to_type(planned, refusal);
            }
            (
                Some(Asked::Turned),
                Reply::Ok(Answer::Undone { changes, .. } | Answer::Redone { changes, .. }),
            ) => self.take_what_was_turned(changes),
            (Some(Asked::Saved), Reply::Ok(Answer::DocumentSaved { files })) => {
                self.take_what_was_saved(files);
            }
            (Some(Asked::Turned | Asked::Saved), Reply::Refused(refusal)) => {
                self.end_the_row_saying(refusal.text.clone());
            }
            (Some(Asked::Typed(_) | Asked::Turned), Reply::Ok(_)) => {
                self.end_the_row_saying(NO_ANSWER_ABOUT_THE_TEXT.to_string());
            }
            (Some(Asked::Saved), Reply::Ok(_)) => {
                self.end_the_row_saying(NO_ANSWER_TO_SAVING.to_string());
            }
            (Some(Asked::IndentsOut), reply) => self.take_what_became_of_the_indents(reply),
            (Some(Asked::DocumentAgain) | None, _) => self.take_the_document(reply),
        }
        match self.exchange.row_to_go_on_with() {
            Some(row) => self.run_the_row(row),
            None if self.has_a_paused_row() => {}
            None => self.rest_the_heads(),
        }
    }

    /// The row that waits has made an edit, which the core put in `group`.
    fn join_the_open_change(&mut self, group: u64) {
        self.changes = std::mem::take(&mut self.changes).edited(group);
        self.exchange.the_paused_row_has_edited();
    }

    /// Puts what the edits of `planned` took the place of in the register, now that they are made. The
    /// clipboard stays as it is: a paste only reads it.
    fn keep_what_was_replaced(&mut self, planned: &PlannedEdits) {
        if let Some(copied) = &planned.copied {
            self.register = Some(copied.clone());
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
            AfterRefusal::Ends => self.end_the_row_saying(refusal.text.clone()),
        }
    }

    /// Ends the row that waits, as what it asked for was not done, and says `why`. Nothing is left
    /// waiting.
    fn end_the_row_saying(&mut self, why: String) {
        if let Some(row) = self.exchange.end_the_row() {
            self.take_the_end_of(row);
        }
        self.drop_what_waits();
        self.give_notice(why);
    }

    /// An undo or a redo has made `changes`, some of which others made and some of which the copy may
    /// have. The cursor goes to where the person's text changed, at once or after the document has been
    /// read, when the copy could not take a change. Where no text here changed it stays on its text.
    fn take_what_was_turned(&mut self, changes: &[WireBlockChange]) {
        let landings = Vec::from_iter(landing_of_a_turn(&self.document.copy().not_had(changes)));
        match self.take_changes(changes) {
            Left::ToReadAgain => self.exchange.read_again_and_land(landings),
            Left::Nothing if landings.is_empty() => {}
            Left::Nothing => self.land(&landings),
        }
    }

    /// Says what became of each of `files`. One that was not saved ends the row, so that a window
    /// that saves and closes stays open to say why.
    fn take_what_was_saved(&mut self, files: &[WireSavedFile]) {
        for saved in files {
            if let Some(version) = &saved.version {
                self.take_a_save(&saved.file, version);
            }
        }
        if files.iter().any(|file| file.refusal.is_some()) {
            self.end_the_row_saying(saved_text(files));
        } else {
            self.give_notice(saved_text(files));
        }
    }

    /// Takes a reply of the opening exchange, or the document that was read again. Heads that waited
    /// for the document land in it.
    fn take_the_document(&mut self, reply: &Reply) {
        let had_opened = self.has_opened();
        let says_the_summary = self.status == self.document.copy().summary_text();
        let indents = self.indents_and_the_text_up_to_them();
        self.keeping_the_head_in_the_window(|view| {
            view.document.take_reply(reply, view.colours.as_ref());
            // Until the exchange is done a block may still go in above, and the cursor starts there.
            if !had_opened {
                view.selections = view.selections.in_blocks(|block| view.had_the_block(block));
            }
            view.put_the_selections_in_the_text();
            view.move_the_clicks_in_line(|at| at);
        });
        self.keep_the_indents_still_there(indents);
        let opening = std::mem::replace(&mut self.opening, Opening::Done);
        self.opening = opening.after(reply, self.document.copy());
        // They are places in the text as it was at the reply that brought them. Where an agent changed
        // the text above one since, in what this document brings, the head is off by that length.
        let landings = self.exchange.landings_that_waited();
        match reply {
            Reply::Refused(refusal) => {
                self.status = refusal.text.clone();
                // A row that waited for nothing else ends.
                if let Some(row) = self.exchange.row_to_go_on_with() {
                    self.take_the_end_of(row);
                }
            }
            // Reading again is nobody's action: what the status says of one stays.
            Reply::Ok(_) if had_opened && !says_the_summary => {}
            Reply::Ok(_) => self.status = self.document.copy().summary_text(),
        }
        if !landings.is_empty() && !matches!(reply, Reply::Refused(_)) {
            self.land(&landings);
        }
    }

    /// Whether the document had `block`, of the same file, when the last connection closed. In a view that
    /// opens for the first time it is so for none.
    fn had_the_block(&self, block: u64) -> bool {
        let mut blocks = self.blocks().iter();
        let now = blocks.find(|one| one.number == block);
        now.is_some_and(|now| self.files_before.get(&block) == Some(&now.file))
    }

    /// Leaves a selection at each of `landings`, places in the text as it is now, and shows the first.
    /// A head may then be where the settings in force do not let it rest: the next action of the row may
    /// set others, and the heads rest after it.
    pub(super) fn land(&mut self, landings: &[Landing]) {
        let text = self.text();
        let landed: SelectionSet = landings
            .iter()
            .map(|landing| landing.selection_in(&text))
            .collect();
        self.selections = landed.kept_in(&text).without_repeats();
        self.take_the_indents_given_at(landings);
        self.show_the_head();
    }

    /// Takes what the core tells of itself. It leaves alone what waits, the keys so far, the notice
    /// and the status.
    pub(super) fn take_push(&mut self, push: &Push) {
        match push {
            Push::BlockChanged { change, .. } => {
                self.take_changes(std::slice::from_ref(change));
            }
            Push::FileSaved { file, version, .. } => self.take_a_save(file, version),
        }
    }

    fn take_a_save(&mut self, file: &str, version: &str) {
        self.document
            .take_save(file, version, self.colours.as_ref());
    }

    /// Takes the `changes` of others, or of an undo, as [`View::apply`] does, and gives whether the
    /// copy is in step after them.
    ///
    /// The document is read again when it is not, and when the copy cannot tell whether a changed
    /// block is saved. The second can wait a moment, so that a person who types in another window does
    /// not have it read for every key.
    fn take_changes(&mut self, changes: &[WireBlockChange]) -> Left {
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
        applied.left
    }

    /// Applies `changes` to the copy, but for those it has, and has the selections and the clicks in line
    /// stay on their text. `made` numbers those that are the view's own edits.
    pub(super) fn apply(&mut self, made: &[WireMade], changes: &[WireBlockChange]) -> Applied {
        self.keeping_the_head_in_the_window(|view| {
            let applied = view.document.take_changes(changes, view.colours.as_ref());
            view.exchange.follow_what_to_paste_over(&applied.changes);
            view.selections = view.selections.followed(&applied.changes, &view.text());
            view.put_the_selections_in_the_text();
            view.move_the_clicks_in_line(|at| place_after(at, made, &applied.changes));
            view.changes = std::mem::take(&mut view.changes).followed(&applied.changes);
            applied
        })
    }

    /// Has each click and drag in line go where `followed` says, or to the nearest place before that
    /// the text, which has changed, still has.
    fn move_the_clicks_in_line(&mut self, followed: impl Fn(Position) -> Position) {
        let text = self.document.text();
        self.exchange.move_the_places_in_line(|at| {
            let nearest = Selection::empty_at(text.nearest(followed(at))?);
            Some(nearest.not_past_its_line_end(&text).head())
        });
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
        let text = self.text();
        self.selections = self
            .selections
            .kept_in(&text)
            .not_past_their_line_ends(&text);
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
        let is_in_doubt =
            || self.exchange.is_to_read_in_a_moment() || self.document.copy().has_a_block_behind();
        self.has_opened() && is_in_doubt()
    }
}

/// What became of each of `files`, such as `src/a.rs saved; src/b.rs: ` with the core's refusal after
/// it. With no file there was `nothing to save`.
fn saved_text(files: &[WireSavedFile]) -> String {
    if files.is_empty() {
        return "nothing to save".to_string();
    }
    let of_each: Vec<String> = files.iter().map(saved_file_text).collect();
    of_each.join("; ")
}

/// `src/a.rs saved`, or the core's refusal, with the file's name before it where it does not name it.
fn saved_file_text(saved: &WireSavedFile) -> String {
    match &saved.refusal {
        None => format!("{} saved", saved.file),
        Some(refusal) if refusal.text.contains(&saved.file) => refusal.text.clone(),
        Some(refusal) => format!("{}: {}", saved.file, refusal.text),
    }
}
