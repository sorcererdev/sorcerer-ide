//! What comes from the core: the answer to what was asked, and the changes that others make.

use std::collections::{BTreeMap, BTreeSet};

use sorcerer_ide::protocol::messages::{
    Answer, Push, Reply, WireBlock, WireBlockChange, WireMade, WireNodeToAdd, WireRefusal,
    WireSavedFile,
};

use crate::actions::edits::{Landing, PlannedEdits, place_after};
use crate::actions::lists_in_flight::{ListInFlight, turn_landed};
use crate::copy::{Applied, DocumentCopy, Left, Told};
use crate::cursor_told::CursorTold;
use crate::exchange::{AfterRefusal, Asked, Way};
use crate::finding::WhatWasFound;
use crate::keys::lookup::PendingKeys;
use crate::opening::{Awaited, Opening, ToShow};
use crate::out_of_date::{is_in_the_list, why_out_of_date};
use crate::progress::ProgressTold;
use crate::selections::position::Position;
use crate::selections::selection::Selection;
use crate::selections::selection_set::SelectionSet;
use crate::selections::through_the_list::ThroughTheList;
use crate::shown_document::{Held, RowSeen, SeenAt};
use crate::tasks::Tasks;
use crate::to_review::{Marks, SaidToReview};
use crate::view::View;
use crate::view::taken_out::LeftOutBy;
use crate::view::the_view::LastTyped;

/// Shown when the core answers an edit, an undo or a redo with something else than what it changed,
/// which it never does.
pub(super) const NO_ANSWER_ABOUT_THE_TEXT: &str =
    "the core did not say whether the text was changed";

/// Shown when the core answers a save with something else than what was saved, which it never does.
const NO_ANSWER_TO_SAVING: &str = "the core did not say what was saved";

/// Shown when the core answers with something else than the files, the nodes or the block it was asked for,
/// which it never does.
const NO_ANSWER_TO_ADDING: &str = "the core did not say what can be added";

/// Shown when the core answers with something else than that the block is taken out, which it never does.
const NO_ANSWER_TO_REMOVING: &str = "the core did not say whether the block was taken out";

/// Shown when the core answers with something else than that the block is moved or closed, which it never does.
const NO_ANSWER_TO_ARRANGING: &str = "the core did not say whether the block was moved or closed";

/// Shown after an undo or a redo of a block that cannot be shown again: its text went from the file, or a larger
/// block shows it. And after one that changed a text of a shown block's file which no shown block has.
pub(super) const NOT_ALL_IS_SHOWN: &str = "some of what came back is not shown";

/// Shown where the block with the cursor went, and an operator waited there for its motion.
const OPERATOR_WAS_LET_GO: &str = "the block is gone, and so is what waited for a motion";

/// Shown while there is no connection, whatever keys are pressed.
const CORE_IS_GONE: &str = "the core is not answering; trying again";

impl View {
    // --- The connection ---

    /// The connection has closed. Nothing that was asked for is asked again, as the core may have done it:
    /// the row that waits ends, and what is in line behind it is dropped. The copy stays, to move in.
    ///
    /// With the edit of an `a` in flight, or an `a` in line, the status row also asks to look at what was
    /// typed, until the first key after the document has come again. A notice that nobody has pressed a
    /// key since is put away until then.
    ///
    /// A prompt that a person types in stays, with its line: closed, the letters typed next would be commands in the code.
    /// Only the list to add from closes, as its rows are not asked for again.
    pub(super) fn take_the_close_of_the_link(&mut self) {
        if self.exchange.has_typing_in_doubt() {
            self.last_typed = LastTyped::IsInDoubt;
        }
        self.close_the_list_to_add_from();
        self.close_the_question();
        self.keep_the_panel_without_a_core();
        self.end_what_waits_for_the_core();
        // The next core tells of its tasks only if it has any.
        self.hear_of_the_tasks(0, &[]);
        self.tasks = Tasks::default();
        // Where the document had not come, the selections are those of the one before it.
        if self.has_opened() {
            self.files_before = Some(self.files_of_the_blocks());
        }
        self.opening = Opening::Closed;
        self.status = CORE_IS_GONE.to_string();
        self.done_by_an_agent = None;
        let before = self.notice_before_the_close.take();
        self.notice_before_the_close = self.notice.take().or(before);
    }

    /// There is another connection. The document is awaited as at the start, with the same file to show, and an open list of
    /// what the repository has gets its rows again behind it. So does an open tree.
    pub(super) fn open_again(&mut self) {
        let to_show = self.to_show.clone();
        self.opening = Opening::Awaiting(Awaited::Document { to_show });
        self.waits.the_link_was_opened_again();
        self.cursor_told = CursorTold::default();
        self.have_the_core_find_again();
        self.tree.have_all_read();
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
        if self.is_ahead_of_the_list(reply) {
            return self.exchange.keep_until_the_list(reply.clone());
        }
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
            (Some(Asked::Turned), Reply::Ok(answer)) => match Turned::of(answer) {
                Some(turned) => self.take_what_was_turned(turned),
                None => self.end_the_row_saying(NO_ANSWER_ABOUT_THE_TEXT.to_string()),
            },
            (Some(Asked::Saved), Reply::Ok(Answer::DocumentSaved { files })) => {
                self.take_what_was_saved(files);
            }
            (Some(Asked::Turned | Asked::Saved), Reply::Refused(refusal)) => {
                self.end_the_row_saying(refusal.text.clone());
            }
            (Some(Asked::Typed(_)), Reply::Ok(_)) => {
                self.end_the_row_saying(NO_ANSWER_ABOUT_THE_TEXT.to_string());
            }
            (Some(Asked::Saved), Reply::Ok(_)) => {
                self.end_the_row_saying(NO_ANSWER_TO_SAVING.to_string());
            }
            (Some(Asked::IndentsOut(planned)), reply) => {
                self.take_what_became_of_the_indents(planned, reply);
            }
            // What the look finds comes as pushes. A core that refuses is ending, and the link closes.
            (Some(Asked::ToLook), _) => {}
            (Some(Asked::Files), Reply::Ok(Answer::Files(files))) => self.list_the_files(files),
            (Some(Asked::Nodes { file }), Reply::Ok(Answer::NodesToAdd(nodes))) => {
                self.list_the_nodes(file, nodes);
            }
            (
                Some(Asked::Added { .. } | Asked::Made),
                Reply::Ok(Answer::BlockAdded { block, at, .. }),
            ) => {
                self.go_to_what_was_added(Position {
                    block: block.number,
                    byte: *at,
                });
            }
            (Some(Asked::Created { file }), Reply::Ok(Answer::Created { .. })) => {
                self.show_the_file_that_is_there(file);
            }
            (Some(Asked::Created { file }), Reply::Refused(refusal))
                if refusal.reason == "already_there" =>
            {
                self.show_the_file_that_is_there(file);
            }
            (Some(Asked::Created { .. }), Reply::Refused(refusal)) => {
                self.stay_in_the_list_after(refusal);
            }
            (Some(Asked::Added { .. }), Reply::Refused(refusal))
                if self.is_finding() || self.is_naming_a_file() =>
            {
                self.stay_in_the_list_after(refusal);
            }
            (Some(Asked::Added { file }), Reply::Refused(refusal)) if self.has_the_tree_open() => {
                self.stay_in_the_tree_after(&file, refusal);
            }
            (
                Some(
                    Asked::Files
                    | Asked::Nodes { .. }
                    | Asked::Created { .. }
                    | Asked::Added { .. }
                    | Asked::Made,
                ),
                reply,
            ) => {
                self.end_the_adding_saying(why_not_done(reply, NO_ANSWER_TO_ADDING));
            }
            (
                Some(Asked::Found { what, typed }),
                Reply::Ok(Answer::Found {
                    rows,
                    complete,
                    more,
                }),
            ) => {
                let found = WhatWasFound::by(typed, rows.clone(), *complete, *more);
                self.show_what_was_found(what, found);
            }
            (Some(Asked::Found { what, typed }), reply) => {
                let why = why_not_done(reply, NO_ANSWER_TO_ADDING);
                self.say_that_nothing_is_searched(what, typed, why);
            }
            (Some(Asked::Removed), Reply::Ok(Answer::BlockRemoved { .. })) => {
                self.read_again_without_the_block();
            }
            (Some(Asked::Removed), Reply::Ok(Answer::AllBlocksRemoved { .. })) => {
                self.all_were_taken_out();
                self.read_again_without_the_block();
            }
            (Some(Asked::Left { landing }), Reply::Ok(Answer::BlockRemoved { .. })) => {
                self.exchange.the_paused_row_has_moved_a_head();
                self.exchange
                    .read_again_and_land(vec![Landing::at(landing)]);
            }
            (
                Some(Asked::Arranged),
                Reply::Ok(Answer::BlockMoved { .. } | Answer::BlockClosed { .. }),
            ) => self.exchange.read_again(),
            (Some(Asked::Arranged), reply) => {
                self.end_the_row_saying(why_not_done(reply, NO_ANSWER_TO_ARRANGING));
            }
            (Some(Asked::Removed | Asked::Left { .. }), reply) => {
                self.stay_with_the_block_saying(why_not_done(reply, NO_ANSWER_TO_REMOVING));
            }
            (Some(Asked::Definition { look }), reply) => self.take_the_definition(look, reply),
            (Some(Asked::AboutATask { asked, sent }), reply) => {
                self.take_the_answer_about_the_task(asked, &sent, reply);
            }
            (Some(Asked::Deleted), reply) => self.take_what_became_of_the_deletion(reply),
            (Some(Asked::Inside), reply) => self.show_what_is_inside(reply),
            (Some(Asked::History { opening }), reply) => self.show_the_history(opening, reply),
            (Some(Asked::BroughtBack), reply) => self.take_what_came_back(reply),
            (Some(Asked::WholeFile(step)), reply) => {
                self.take_the_answer_about_the_whole_file(step, reply);
            }
            (Some(Asked::Review(step)), reply) => {
                self.take_the_answer_about_the_review(step, reply);
            }
            (Some(Asked::DocumentAgain) | None, _) => self.take_the_document(reply),
        }
        match self.exchange.row_to_go_on_with() {
            Some(row) => self.run_the_row(row),
            None if self.has_a_paused_row() => {}
            None => self.rest_the_heads(),
        }
    }

    /// Whether the changes of `reply` were made after a list that has not come yet, so that they are of blocks
    /// that are not here, or it shows a block that is not here yet. The reply is judged once that list is taken.
    /// Where a push was missed it does
    /// not come: the document is to be read then, and the reply is judged at once.
    fn is_ahead_of_the_list(&self, reply: &Reply) -> bool {
        let Reply::Ok(answer) = reply else {
            return false;
        };
        let (changes, shown): (&[WireBlockChange], &[u64]) = match answer {
            Answer::Typed { changes, .. }
            | Answer::Rejected { changes, .. }
            | Answer::BroughtBack { changes, .. } => (changes, &[]),
            _ => match Turned::of(answer) {
                Some(turned) => (turned.changes, turned.shown),
                None => return false,
            },
        };
        let copy = self.document.copy();
        !self.exchange.is_to_read_again()
            && (copy.is_before_the_finding_of(changes) || !copy.has_each(shown))
    }

    /// The row that waits has made an edit, which the core put in `group`.
    fn join_the_open_change(&mut self, group: u64) {
        self.changes = std::mem::take(&mut self.changes).edited(group);
        self.exchange.the_paused_row_has_edited();
    }

    /// Puts what the edits of `planned` took the place of on the clipboard, now that they are made. The
    /// paste that took it out has read the clipboard before.
    fn keep_what_was_replaced(&mut self, planned: &PlannedEdits) {
        if let Some(copied) = &planned.copied {
            self.put_on_the_clipboard(copied.clone());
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
        let landings = self.landings_of(planned, made, changes);
        match self.apply(made, changes).left {
            Left::Nothing => self.land_where_the_text_changed(landings),
            Left::ToReadAgain => self.exchange.read_again_and_land(landings),
        }
    }

    /// Where the edits of `planned` leave the heads. The changes of a reply whose list is missing are of blocks
    /// that are not here, so only they themselves say it.
    fn landings_of(
        &mut self,
        planned: &PlannedEdits,
        made: &[WireMade],
        changes: &[WireBlockChange],
    ) -> Vec<Landing> {
        let lists = self.exchange.lists_since_it_was_asked();
        let copy = self.document.copy();
        if copy.is_before_the_finding_of(changes) {
            return planned.landings_behind_their_texts(made, changes);
        }
        let planned_in = lists.first().map_or(copy, ListInFlight::before);
        planned.landings_after(&planned_in.own_changes(made), changes, &lists)
    }

    /// Edits that are refused end their row. Where the block of one has gone from the document the row goes on without them:
    /// the list that says so is on its way, and what a person types on is not to be commands in other code.
    fn take_a_refusal_to_type(&mut self, planned: PlannedEdits, refusal: &WireRefusal) {
        match self.exchange.refused(planned, refusal) {
            AfterRefusal::IsAskedAgain => {}
            AfterRefusal::Ends if refusal.reason == "no_such_block" => {
                self.let_go_of_the_edits_asked_for();
            }
            AfterRefusal::Ends => self.end_the_row_saying(refusal.text.clone()),
        }
    }

    /// Ends the row that waits when it wants an edit in a text that is out of date, as a refusal by the core
    /// does. It is so whether the text was so before the edit was planned or only after it.
    ///
    /// The core is not asked: the text shown is not the one the edit would be made in. Once the file is back
    /// the core gives the block again, or the document is read, and then the text can be edited again.
    pub(super) fn refuse_an_edit_of_a_text_out_of_date(&mut self) {
        let edited = |block: &&WireBlock| self.exchange.wants_to_edit(block.number);
        let mut edited = self.blocks().iter().filter(edited);
        if edited.clone().any(|block| !is_in_the_list(block)) {
            self.let_go_of_the_edits_asked_for();
            if let Some(row) = self.exchange.row_to_go_on_with() {
                self.run_the_row(row);
            }
            return;
        }
        let refusal = |block: &WireBlock| Some(why_out_of_date(block)?.refusal_text(&block.file));
        if let Some(why) = edited.find_map(refusal) {
            self.end_the_row_saying(why);
        }
    }

    /// Ends the row that waits, as what it asked for was not done, and says `why`. Nothing is left
    /// waiting.
    pub(super) fn end_the_row_saying(&mut self, why: String) {
        if let Some(row) = self.exchange.end_the_row() {
            self.take_the_end_of(row);
        }
        self.drop_what_waits();
        self.give_notice(why);
    }

    /// An undo or a redo has made `changes`, some of which others made and some of which the copy may
    /// have. The cursor goes to where the person's text changed, at once or after the document has been
    /// read, when the copy could not take a change. Where no text here changed it stays on its text.
    ///
    /// Where it has `shown` blocks again, the cursor goes to the first byte of the first of them, or to the text above
    /// that which came back too: a comment above a deleted function may be in the block above, and it is there or not by
    /// when the core parsed. Of a block that `stayed_away` nothing is to be seen, so that is said.
    ///
    /// Where it shows a block, or names nothing, as for a block that is moved back, the list of the blocks is another. And
    /// where none has come since it was asked for, the document is read again before the keys behind go on.
    fn take_what_was_turned(&mut self, turned: Turned) {
        let Turned { changes, shown, .. } = turned;
        let lists = self.exchange.lists_since_it_was_asked();
        let is_before_its_list = lists.is_empty() && turned.has_another_list();
        let where_it_was_turned = turn_landed(changes, &lists, self.document.copy());
        let left = self.take_changes(changes);
        let where_it_is_shown = self.landing_in_what_is_shown_again(shown);
        let landings = Vec::from_iter(self.the_upper(where_it_is_shown, where_it_was_turned));
        if left == Left::ToReadAgain || is_before_its_list || !self.document.copy().has_each(shown)
        {
            self.exchange.read_again_and_land(landings);
        } else {
            self.land_where_the_text_changed(landings);
            // The core leaves a block that an undo has made blank where it is: it began with no text. A redo that changed
            // no text has made none blank, as that of an agent's removal.
            if turned.way == Way::Redo && !changes.is_empty() {
                self.go_on_from_a_blank_block();
            }
        }
        let not_all = (!turned.stayed_away.is_empty()).then(|| NOT_ALL_IS_SHOWN.to_string());
        let said = self
            .what_went_text(turned.way, turned.went)
            .or_else(|| self.files_turned_text(turned.way, turned.group, changes));
        if let Some(text) = said.or(not_all) {
            self.give_notice(text);
        }
    }

    /// Where the cursor goes for the blocks `shown` again: to the first byte of the first one. Where it is in one of them
    /// already it stays: an agent had taken that block out from under it.
    fn landing_in_what_is_shown_again(&self, shown: &[u64]) -> Option<Landing> {
        let first = first_byte_of(*shown.first()?);
        let here = self.first_head().filter(|head| shown.contains(&head.block));
        Some(Landing::at(here.unwrap_or(first)))
    }

    /// The one of the two that is higher in the document, or the only one there is. In a document that does not have
    /// the block of `first_shown` yet it is that one.
    fn the_upper(&self, first_shown: Option<Landing>, turned: Option<Landing>) -> Option<Landing> {
        let place = |landing: &Landing| {
            let mut blocks = self.blocks().iter();
            let block = blocks.position(|block| block.number == landing.at.block);
            (block, landing.at.byte)
        };
        first_shown.into_iter().chain(turned).min_by_key(place)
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
        } else if !self.is_left {
            self.give_notice(saved_text(files));
        }
    }

    // --- The list to add from ---

    fn list_the_files(&mut self, files: &[String]) {
        let prompt = self.take_prompt();
        self.set_prompt(prompt.map(|prompt| prompt.with_files(files.to_vec())));
    }

    fn list_the_nodes(&mut self, file: String, nodes: &[WireNodeToAdd]) {
        let prompt = self.take_prompt();
        self.set_prompt(prompt.map(|prompt| prompt.with_nodes(file, nodes.to_vec())));
    }

    /// The core shows what was to be added at `at`, in a block that is new or was there. The document is read again, as the
    /// reply does not say where that block is among the others, and the cursor then goes to `at`. A list that waited for
    /// this closes, and from one of lines `n` goes on with the text that they have. The mode stays.
    fn go_to_what_was_added(&mut self, at: Position) {
        let found_by = self.text_of_the_listed_lines().map(str::to_string);
        self.close_the_list();
        if let Some(text) = found_by {
            self.go_on_with_the_text(text);
        }
        self.exchange.the_paused_row_has_moved_a_head();
        self.exchange.read_again_and_land(vec![Landing::at(at)]);
    }

    /// Nothing is added: closes the list, whose line is where `why` is said, and ends the row that waits.
    ///
    /// What was typed behind it was for the list, or for the block that was to be added, and is let go: the
    /// `x` of `fix` run as a command would take a character out of the text.
    pub(super) fn end_the_adding_saying(&mut self, why: String) {
        self.exchange.let_go_of_the_keys_in_line();
        self.close_the_list();
        self.end_the_row_saying(why);
    }

    /// Closes the prompt that is open for something to show, with a `j` that has begun `j k` in its line. A prompt that asks
    /// for an action stays.
    fn close_the_list(&mut self) {
        if self.is_choosing() {
            self.drop_the_pending_keys();
            self.set_prompt(None);
        }
    }

    /// Closes the list to add from, and no other prompt. Its rows were asked for once, by the
    /// row that opened it or took a file, and nobody asks another core for them: a person could type on and find nothing.
    fn close_the_list_to_add_from(&mut self) {
        if self.has_the_list_to_add_from() {
            self.close_the_list();
        }
    }

    // --- Taking a block out ---

    /// The core has taken the block out, or all of them. The document is read again, and the cursor goes to what took
    /// its place as where anybody takes a block out (see `carry_the_places`): when the list is told of, or with the
    /// document.
    fn read_again_without_the_block(&mut self) {
        self.exchange.the_paused_row_has_moved_a_head();
        self.exchange.read_again();
    }

    /// The block is not taken out: says `why`. The keys in line behind that were typed for the block that was to
    /// take its place. They do all that they do, but for their edits: those would be in the one that stays.
    fn stay_with_the_block_saying(&mut self, why: String) {
        self.exchange.nothing_is_taken_out();
        self.end_the_row_saying(why);
        self.let_go_of_what_was_typed_for_it();
    }

    // --- The document ---

    /// Takes a reply of the opening exchange, or the document that was read again. Heads that waited
    /// for the document land in it.
    fn take_the_document(&mut self, reply: &Reply) {
        let had_opened = self.has_opened();
        let is_of_another_connection = self.opening.awaits_the_document();
        let opens_for_the_first_time = is_of_another_connection && self.files_before.is_none();
        let says_the_summary = self.says_the_summary();
        let before = self.document.copy().clone();
        let edits_that_went = self.edits_that_went_text(reply);
        self.keeping_the_head_in_the_window(|view| {
            let seen = view.document.rows_to_hold(view.first_head());
            let kept = view.blocks_that_stay_after(&before, reply);
            view.document.take_reply(reply, &kept, view.colors.as_ref());
            // Another core may give the numbers anew, so nothing says there which row is which.
            if had_opened {
                view.hold_the_first_that_is_left(&seen, &before);
            }
            view.carry_the_places(before);
        });
        self.exchange.the_document_was_read();
        self.note_the_line_again();
        if is_of_another_connection {
            self.keep_the_clicks_in_the_blocks_of_before();
            self.notice = edits_that_went.or(self.notice.take());
        }
        let opening = std::mem::replace(&mut self.opening, Opening::Done);
        let is_refused_the_blocks = opening.is_refused_the_blocks(reply);
        self.opening = opening.after(reply, self.document.copy());
        if self.has_opened() {
            if !had_opened {
                self.knows_its_blocks = !is_refused_the_blocks;
            }
            self.show_the_notice_from_before_the_close();
        }
        self.say_what_stayed_as_all_went(had_opened);
        if opens_for_the_first_time {
            self.go_to_the_file_to_show();
        }
        // They are places in the text as it was at the reply that brought them. Where an agent changed
        // the text above one since, in what this document brings, the head is off by that length.
        let landings = self.exchange.landings_that_waited();
        let line_kept = self.exchange.line_that_waited();
        match reply {
            Reply::Refused(refusal) => {
                self.take_a_refusal_to_read(&refusal.text, &landings);
            }
            // Reading again is nobody's action: what the status says of one stays.
            Reply::Ok(_) if had_opened && !says_the_summary => {
                self.land_on_the_line_kept(line_kept, landings);
            }
            Reply::Ok(_) => {
                self.status = self.document.copy().summary_text();
                self.land_on_the_line_kept(line_kept, landings);
            }
        }
    }

    /// Says `why` the document is not read, and lands at none of `landings`. Where one waited, `why` is said
    /// before anything that is let go for want of it.
    fn take_a_refusal_to_read(&mut self, why: &str, landings: &[Landing]) {
        self.status = why.to_string();
        if !landings.is_empty() {
            self.give_notice(why.to_string());
        }
        // A row that waited for nothing else ends.
        if let Some(row) = self.exchange.row_to_go_on_with() {
            self.take_the_end_of(row);
        }
        self.stay_with_no_landing(landings);
    }

    /// The blocks that the document had, of the same file, when the last connection closed, too. In a
    /// view that opens for the first time there are none.
    fn blocks_of_before(&self) -> BTreeSet<u64> {
        let Some(files_before) = &self.files_before else {
            return BTreeSet::new();
        };
        let same_file = |block: &&WireBlock| files_before.get(&block.number) == Some(&block.file);
        let blocks = self.blocks().iter().filter(same_file);
        blocks.map(|block| block.number).collect()
    }

    /// The document came from another connection, which may give the numbers anew: a click or a drag in line
    /// that is in any other block has no place any more.
    fn keep_the_clicks_in_the_blocks_of_before(&mut self) {
        let of_before = self.blocks_of_before();
        self.move_the_clicks_in_line(|at| of_before.contains(&at.block).then_some(at));
    }

    /// The opening exchange is over. A notice that the close of a connection put away is shown again, as
    /// nobody has pressed a key since.
    fn show_the_notice_from_before_the_close(&mut self) {
        let before = self.notice_before_the_close.take();
        self.notice = self.notice.take().or(before);
    }

    /// What to say where `reply` is the first document of a core that was started again, and unsaved edits that are
    /// shown here went with the one before: which file they were in, or in how many. `None` where none went.
    fn edits_that_went_text(&self, reply: &Reply) -> Option<String> {
        let Reply::Ok(Answer::Document(document)) = reply else {
            return None;
        };
        let files = self.document.copy().files_whose_edits_went(document);
        let place = match files.len() {
            0 => return None,
            1 => files.into_iter().collect(),
            count => format!("{count} files"),
        };
        Some(format!(
            "the core was started again: unsaved edits in {place} are lost"
        ))
    }

    /// Puts the cursor at the start of the first block of the file that the window was started with, of those that
    /// show their text. With no file, or none of its blocks shown, it stays at the top. A block that is still to be
    /// added goes in at the top, where the cursor is. The window begins at the block.
    fn go_to_the_file_to_show(&mut self) {
        let ToShow::TheFile(file) = &self.to_show else {
            return;
        };
        let copy = self.document.copy();
        let is_of_the_file =
            |block: &&WireBlock| *file == block.file && copy.is_up_to_date(block.number);
        if let Some(block) = copy.blocks().iter().find(is_of_the_file) {
            let start = Position {
                block: block.number,
                byte: 0,
            };
            self.land(&[Landing::at(start)]);
            self.document.begin_at(start);
        }
    }

    /// Edits that the core made, or an undo, leave a selection at each of `landings`. A text that is out of
    /// date does not have them, so nothing lands in it, and with no landing left the selections stay.
    pub(super) fn land_where_the_text_changed(&mut self, landings: Vec<Landing>) {
        let copy = self.document.copy();
        let (here, not_here): (Vec<Landing>, Vec<Landing>) = landings
            .into_iter()
            .partition(|landing| copy.is_up_to_date(landing.at.block));
        if here.is_empty() {
            self.stay_with_no_landing(&not_here);
        } else {
            self.put_the_heads_at(&here);
            self.keep_the_head_in_sight();
        }
    }

    /// Nothing lands at `landings`, and the selections stay. What waits in line was typed for the first of them. So
    /// it is let go, unless the cursor is in that block already: an edit there is refused with the reason.
    fn stay_with_no_landing(&mut self, landings: &[Landing]) {
        let head = self.first_head();
        let is_elsewhere =
            |landing: &Landing| head.is_none_or(|head| head.block != landing.at.block);
        if landings.first().is_some_and(is_elsewhere) {
            self.let_go_of_what_was_typed_for_it();
        }
    }

    /// Leaves a selection at each of `landings`, places in the text as it is now, and shows the first.
    /// A head may then be where the settings in force do not let it rest: the next action of the row may
    /// set others, and the heads rest after it.
    pub(super) fn land(&mut self, landings: &[Landing]) {
        self.put_the_heads_at(landings);
        self.show_the_head();
    }

    fn put_the_heads_at(&mut self, landings: &[Landing]) {
        let text = self.text();
        let landed: SelectionSet = landings
            .iter()
            .map(|landing| landing.selection_in(&text))
            .collect();
        self.selections = landed
            .kept_in(&text)
            .on_the_lines_they_are_in(self.blocks(), &text)
            .without_repeats();
        self.take_the_indents_given_at(landings);
    }

    /// Takes what the core tells of itself. It leaves alone what waits, the keys so far, the notice
    /// and the status, but for how many blocks there are.
    ///
    /// A change to a block that the copy does not have says nothing, and neither does one to a block that
    /// is lost or whose file cannot be read: it was made before that was known, and the list that gives the block
    /// again has its text. While a definition is being deleted all of it is passed over, as the document is read
    /// again once the core has answered.
    pub(super) fn take_push(&mut self, push: &Push) {
        self.have_the_tree_follow(push);
        if self.exchange.is_deleting()
            && !matches!(push, Push::Tasks { .. } | Push::Progress { .. })
        {
            return;
        }
        match push {
            Push::BlockChanged { change, .. } => {
                if !self.document.copy().waits_for_the_list(change.block) {
                    self.take_changes(std::slice::from_ref(change));
                }
            }
            Push::FileSaved { file, version, .. } => self.take_a_save(file, version),
            Push::BlockLost { block, list, .. } => self.take_a_loss(*block, *list),
            Push::BlocksChanged {
                list,
                order,
                by,
                blocks,
                ..
            } => self.take_the_list(*list, order, by.as_deref(), blocks),
            Push::ToReview {
                file,
                change,
                lines,
                taken_out,
            } => self.hear_what_is_to_review(&SaidToReview {
                file,
                change: *change,
                marks: Marks { lines, taken_out },
            }),
            Push::Tasks { working, tasks } => self.hear_of_the_tasks(*working, tasks),
            Push::Progress { tasks } => self.hear_of_progress(tasks),
            Push::ListRead { what } => self.hear_of_another_list(*what),
        }
        self.note_the_line_again();
        self.judge_the_reply_that_was_kept();
    }

    /// Takes a reply that was kept until its list, if there is one. It is kept again where the list has not come.
    fn judge_the_reply_that_was_kept(&mut self) {
        if let Some(reply) = self.exchange.reply_kept_until_the_list() {
            self.take_reply(&reply);
        }
    }

    /// Shows block number `block` as lost, with the text it had. All else stays as it is: what is selected,
    /// the mode, and what waits.
    fn take_a_loss(&mut self, block: u64, list: u64) {
        let told = self.document.take_loss(block, list, self.colors.as_ref());
        if told == Told::ToReadAgain {
            self.exchange.read_again();
        }
    }

    /// Shows the blocks of `order`, as [`DocumentCopy::after_the_list`] has them. Every place that the view
    /// holds stays on its line, as after a reading. A status that said how many
    /// blocks there are says it anew.
    fn take_the_list(&mut self, list: u64, order: &[u64], by: Option<&str>, blocks: &[WireBlock]) {
        let says_the_summary = self.says_the_summary();
        match self.show_the_list(list, order, by, blocks) {
            Told::HadIt => {}
            Told::ToReadAgain => self.exchange.read_again(),
            Told::Taken if says_the_summary => {
                self.status = self.document.copy().summary_text();
            }
            Told::Taken => {}
        }
    }

    fn show_the_list(
        &mut self,
        list: u64,
        order: &[u64],
        by: Option<&str>,
        blocks: &[WireBlock],
    ) -> Told {
        let before = self.document.copy().clone();
        let done = by.and_then(|by| self.what_an_agent_did_text(by, order, blocks));
        let left_out_by = by.map_or(LeftOutBy::AnybodyElse, LeftOutBy::AnAgent);
        if by.is_some() {
            self.exchange.an_agent_left(order);
        }
        self.keeping_the_head_in_the_window(|view| {
            let seen = view.document.rows_to_hold(view.first_head());
            let kept = view.blocks_that_stay(&before, order, left_out_by);
            let colors = view.colors.as_ref();
            let told = view.document.take_list(list, order, blocks, &kept, colors);
            if told == Told::Taken {
                view.hold_the_first_that_is_left(&seen, &before);
                view.carry_the_places(before);
                view.done_by_an_agent = done.or(view.done_by_an_agent.take());
            }
            told
        })
    }

    /// The blocks have changed, and those of before are `before`: has the first of the rows `seen` that is shown still be
    /// where it was in the window, or as near to that as the rows allow. That is the row of the cursor, or with that out of
    /// sight, or its block gone, the first row that was seen of a block that is left. Nobody has scrolled, so nothing is
    /// counted.
    ///
    /// With a block of 40 lines taken out above, the cursor on line 20 of the block below stays on row 4 of the window.
    pub(super) fn hold_the_first_that_is_left(&mut self, seen: &[RowSeen], before: &DocumentCopy) {
        let through = ThroughTheList::of(before.blocks(), self.document.blocks());
        let now_at = |at: SeenAt| match at {
            SeenAt::Text(at) if !through.still_shows(at) => None,
            SeenAt::Text(at) => through.place(at).map(SeenAt::Text),
            of_an_answer @ SeenAt::OfAnAnswer { .. } => Some(of_an_answer),
        };
        let left = seen.iter().filter_map(|row| {
            let at = now_at(row.at)?;
            Some(RowSeen { at, ..*row })
        });
        let left: Vec<RowSeen> = left.collect();
        self.hold_the_first_of(&left);
    }

    /// Has the first of the rows `seen` that there is still be where it was in the window. Where the window showed nothing but
    /// words of an agent, and they are gone, it begins with what the agent was asked.
    fn hold_the_first_of(&mut self, seen: &[RowSeen]) {
        let mut rows = seen.iter();
        let is_held = rows.any(|row| self.document.hold(row.at, row.rows_above) != Held::IsGone);
        let asked = seen.iter().find_map(|row| match row.at {
            SeenAt::OfAnAnswer { asked, .. } => Some(asked),
            SeenAt::Text(_) => None,
        });
        if let Some(asked) = asked.filter(|_| !is_held) {
            self.document.begin_at_the_end_of(asked);
        }
    }

    /// Shows below each block that an agent works on what it does now. The row of the cursor stays where it is, or with that
    /// out of sight the first row that is seen. Nobody has scrolled, so nothing is counted.
    pub(super) fn show_what_the_agents_do(&mut self) {
        let told = ProgressTold::of(self.tasks.listed());
        if self.document.has_the_progress(&told) {
            return;
        }
        self.keeping_the_head_in_the_window(|view| {
            let seen = view.document.rows_to_hold(view.first_head());
            view.document.take_progress(told, view.colors.as_ref());
            view.hold_the_first_of(&seen);
        });
    }

    /// Whether the status row says how many blocks there are, and nothing of what somebody did.
    fn says_the_summary(&self) -> bool {
        self.status == self.document.copy().summary_text()
    }

    /// Brings every place that the view holds to the blocks there are now, `before` being those there were: each
    /// where `ThroughTheList` has it. The keys so far, what waits, the mode and an open composition are no
    /// places, and stay as they are, but for what was typed for a text that is gone.
    ///
    /// Until the opening exchange is done a block may still go in above, and the cursor starts there: so only
    /// blocks that were here before the connection closed keep a selection until then.
    pub(super) fn carry_the_places(&mut self, before: DocumentCopy) {
        self.see_what_is_shown_again(&before);
        self.carry_the_code_of_the_task(&before);
        if self.has_opened() {
            self.carry_them_through_the_list(before);
        } else {
            self.keep_them_in_the_blocks_of_before();
        }
        self.put_the_selections_in_the_text();
        self.move_the_clicks_in_line(Some);
    }

    /// The block that the person had taken out may be here again, by an undo in any window. If somebody else takes it
    /// out after that, what is typed for it is not to go into another block.
    fn see_what_is_shown_again(&mut self, before: &DocumentCopy) {
        let mut come = self
            .blocks()
            .iter()
            .filter(|block| !before.has(block.number));
        if come.any(|block| self.exchange.has_taken_out(block.number)) {
            self.exchange.nothing_is_taken_out();
        }
    }

    fn carry_them_through_the_list(&mut self, before: DocumentCopy) {
        let typed_for = self.place_typed_for();
        let after = self.document.copy();
        let through = ThroughTheList::of(before.blocks(), after.blocks());
        (self.selections, self.search) =
            self.every_selection(|selections| selections.carried(&through));
        self.exchange.carry_the_places(&through);
        self.changes = std::mem::take(&mut self.changes).carried(&through);
        // An edit with no answer may be on its way into the empty block: what is behind it was for there too.
        let has_edits = self.exchange.has_edits_with_no_answer();
        let goes_on = |place| {
            through.still_shows(place) || (!has_edits && through.goes_on_from_an_empty_block(place))
        };
        let is_gone = typed_for.is_some_and(|place| !goes_on(place));
        let is_in_one_taken_out = |place| {
            let now = through.place(place);
            now.is_some_and(|now| after.is_taken_out(now.block) && before.has(now.block))
        };
        let is_taken_out_now = typed_for.is_some_and(is_in_one_taken_out);
        if has_edits || self.exchange.is_turning() {
            let list = ListInFlight::of(before, after.clone());
            self.exchange.remember_the_list(list);
        }
        if is_gone {
            self.let_go_of_what_was_typed_for_it();
        }
        // What has begun, an operator or a sequence of keys, ends in the text that is shown still, and changes nothing.
        if is_taken_out_now {
            self.exchange.what_waits_was_typed_for_what_is_gone();
            self.say_who_took_it_out_and_not_only_that_keys_went();
        }
    }

    /// A refusal had said that the block is gone before the list came, which says who took it out and how it comes back.
    fn say_who_took_it_out_and_not_only_that_keys_went(&mut self) {
        if self.says_only_that_keys_were_let_go() {
            self.notice = None;
        }
    }

    /// The selections and what waits after the connection had closed: those in blocks that were here before.
    fn keep_them_in_the_blocks_of_before(&mut self) {
        let of_before = self.blocks_of_before();
        let typed_for = [self.place_typed_for(), self.place_the_search_came_from()];
        (self.selections, self.search) = self
            .every_selection(|selections| selections.in_blocks(|block| of_before.contains(&block)));
        // What is typed while a view opens for the first time is for the text that comes.
        let had_a_text = self.files_before.is_some();
        let mut typed_for = typed_for.into_iter().flatten();
        if had_a_text && typed_for.any(|place| !of_before.contains(&place.block)) {
            self.let_go_of_what_was_typed_for_it();
        }
    }

    /// The place that what waits is typed for: where the first cursor goes once the document has been read, or
    /// else where it is. While a block is being added it is in that one, and in no block that is here. Nor is it
    /// here where the person has the cursor's own block taken out: it is then in the one that takes its place.
    fn place_typed_for(&self) -> Option<Position> {
        if self.exchange.is_adding_a_block() || self.exchange.is_turning() {
            return None;
        }
        let place = self.exchange.first_landing().or_else(|| self.first_head());
        place.filter(|place| !self.exchange.has_taken_out(place.block))
    }

    /// The place that a search which is being typed goes back to when it is given up. With an `escape` in line, what is
    /// behind that was typed for there, though the cursor is at a match in another block.
    fn place_the_search_came_from(&self) -> Option<Position> {
        let came_from = &self.search.came_from()?.selections;
        came_from.first().map(Selection::head)
    }

    /// The text that [`View::place_typed_for`] is in is not shown, and what waits in line was typed for it. It is
    /// done all the same, but for its edits: they would be in another text. So an `escape` in line leaves typing, and
    /// a `j` that has begun `j k` is ended by the `k` and typed by no other key. An operator that waits gives up: the
    /// motion that comes next is for the text that is shown. That is said, as nothing else shows it.
    ///
    /// It is the same while a prompt or a panel is open. What goes into its line or its rows is no edit of the text, and all
    /// of it goes there. But an `escape` in line may close it, and the `x` behind that is for the text that is gone.
    ///
    /// Only the first cursor is asked, as no action makes a second one yet.
    pub(super) fn let_go_of_what_was_typed_for_it(&mut self) {
        if self.waiting().operator().is_some() {
            self.drop_what_waits();
            self.give_notice(OPERATOR_WAS_LET_GO.to_string());
        }
        self.exchange.what_waits_was_typed_for_what_is_gone();
        let begun = self.keys.take_the_pending_keys();
        self.keys
            .keep_the_keys(begun.map(PendingKeys::for_a_gone_target));
    }

    fn take_a_save(&mut self, file: &str, version: &str) {
        self.document.take_save(file, version, self.colors.as_ref());
    }

    /// Takes the `changes` of others, or of an undo, as [`View::apply`] does, and gives whether the
    /// copy is in step after them.
    ///
    /// The document is read again when it is not, and when the copy cannot tell whether a changed
    /// block is saved. The second can wait a moment, so that a person who types in another window does
    /// not have it read for every key.
    pub(super) fn take_changes(&mut self, changes: &[WireBlockChange]) -> Left {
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
            let own = view.document.copy().own_changes(made);
            let colors = view.colors.as_ref();
            let applied = view.document.take_changes(made, changes, colors);
            view.exchange.follow_what_to_paste_over(&applied.changes);
            view.follow_the_code_of_the_task(&applied.changes);
            (view.selections, view.search) = view
                .every_selection(|selections| selections.followed(&applied.changes, &view.text()));
            view.put_the_selections_in_the_text();
            view.move_the_clicks_in_line(|at| {
                let own = own.get(&at.block).copied();
                Some(place_after(at, own, &applied.changes))
            });
            view.changes = std::mem::take(&mut view.changes).followed(&applied.changes);
            applied
        })
    }

    /// Has each click and drag in line go where `followed` says, or to the nearest place before that
    /// the text, which has changed, still has. Where that is `None` it has no place any more.
    fn move_the_clicks_in_line(&mut self, followed: impl Fn(Position) -> Option<Position>) {
        let text = self.document.text();
        self.exchange.move_the_places_in_line(|at| {
            let nearest = Selection::empty_at(text.nearest(followed(at)?)?);
            Some(nearest.not_past_its_line_end(&text).head())
        });
    }

    /// Has `change_the_text` do its work, and moves the window by as little as will have the first
    /// head in it, if it was in it before. A head that was not moves no window.
    pub(super) fn keeping_the_head_in_the_window<T>(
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
            self.document.keep_in_sight(head);
        }
        done
    }

    /// Brings every selection to a place that the text, which has changed, still has, and where the
    /// settings in force let its head rest.
    ///
    /// In the middle of a row the heads do not rest yet. A `.` that repeats `c w x` at a line's end has
    /// taken the word out, and types `x` behind the last letter that is left. The settings in force are
    /// not those of typing then, and would pull the head before that letter. The heads rest once the row
    /// ends.
    fn put_the_selections_in_the_text(&mut self) {
        let text = self.text();
        let settings = (!self.has_a_paused_row()).then(|| self.settings_in_force());
        (self.selections, self.search) = self.every_selection(|selections| {
            let kept = selections
                .kept_in(&text)
                .not_past_their_line_ends(&text)
                .on_the_lines_they_are_in(self.blocks(), &text);
            match &settings {
                Some(settings) => kept.rested(settings, &text),
                None => kept,
            }
        });
        self.keep_the_search_at_its_match();
    }

    /// A moment has passed: whoever was changing a block whose mark is in doubt may have done by now. A list
    /// that a reply waits for should have come: the document that is read has what it would have told, and the
    /// reply waits no more.
    pub(super) fn read_what_waited_a_moment(&mut self) {
        if self.exchange.waits_for_a_list() || self.has_something_to_read_in_a_moment() {
            self.exchange.read_again();
        }
        self.judge_the_reply_that_was_kept();
    }

    /// Whether a mark is in doubt, and there is a core to ask.
    pub(super) fn has_something_to_read_in_a_moment(&self) -> bool {
        self.has_opened() && self.exchange.is_to_read_in_a_moment()
    }

    // --- The disk ---

    /// Has the core look at the disk, and then say again what is in all that is open in the tree. Before the document is
    /// there and while the core is gone nothing is asked.
    pub(super) fn have_the_disk_looked_at(&mut self) {
        if self.has_opened() {
            self.exchange.have_the_core_look();
            self.tree.have_all_read();
        }
    }
}

/// What the core says of an undo or a redo that it has made.
#[derive(Clone, Copy)]
struct Turned<'a> {
    way: Way,
    group: u64,
    changes: &'a [WireBlockChange],
    /// The blocks that are shown again.
    shown: &'a [u64],
    /// Those that would be, but for a text that is gone or that a larger block shows.
    stayed_away: &'a [u64],
    /// Those that went with a step of an agent.
    went: &'a [u64],
}

impl Turned<'_> {
    /// `None` for any other answer.
    fn of(answer: &Answer) -> Option<Turned<'_>> {
        match answer {
            Answer::Undone {
                group,
                changes,
                shown,
                stayed_away,
                went,
            } => Some(Turned {
                way: Way::Undo,
                group: *group,
                changes,
                shown,
                stayed_away,
                went,
            }),
            Answer::Redone {
                group,
                changes,
                shown,
                stayed_away,
                went,
            } => Some(Turned {
                way: Way::Redo,
                group: *group,
                changes,
                shown,
                stayed_away,
                went,
            }),
            _ => None,
        }
    }

    /// Whether the list of the blocks is another now. It is so where a block is shown again, which is said of one that is
    /// moved back too, and where nothing is named, as for a block that was made and is gone.
    fn has_another_list(&self) -> bool {
        let Turned {
            changes,
            shown,
            stayed_away,
            went,
            ..
        } = self;
        let names_nothing = changes.is_empty() && stayed_away.is_empty() && went.is_empty();
        !shown.is_empty() || names_nothing
    }
}

fn first_byte_of(block: u64) -> Position {
    Position { block, byte: 0 }
}

/// The core's text of a refusal. Any other reply that comes here is not the answer to what was asked, and
/// `no_answer` says so.
pub(super) fn why_not_done(reply: &Reply, no_answer: &str) -> String {
    match reply {
        Reply::Refused(refusal) => refusal.text.clone(),
        Reply::Ok(_) => no_answer.to_string(),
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
