//! What actions ask of the view and have it do, but for the operators.

use sorcerer_ide::protocol::messages::{WireByteInFile, WireNode, WirePlace};

use crate::actions::action::{Action, End, Object, Target};
use crate::actions::edits::PlannedEdits;
use crate::actions::row::{Ran, Repeated, Row};
use crate::actions::run::cannot_run_text;
use crate::buffers::Buffer;
use crate::choosing::Choosing;
use crate::context::Context;
use crate::effect::Effect;
use crate::exchange::Way;
use crate::key_target::KeyTarget;
use crate::keys::mapping::{Moves, Typed};
use crate::keys::settings_in_force::InForce;
use crate::pointed::Pointed;
use crate::prompt::Prompt;
use crate::selections::position::Position;
use crate::selections::selection_set::SelectionSet;
use crate::selections::targets::{Steps, position_of};
use crate::view::View;
use crate::view::given_indents::DoneWith;
use crate::view::not_told_yet::STAYS_WHILE_AT_WORK;
use crate::waiting::Waiting;

/// Shown where somebody removed the block with the cursor while keys that edit it waited for the core.
const KEYS_WERE_LET_GO: &str = "the block is gone, and so are the keys typed after that";

impl View {
    /// The prompt, while it is open.
    pub(crate) fn prompt(&self) -> Option<&Prompt> {
        self.keys.prompt()
    }

    /// Opens the prompt, changes its line, or closes it, and has the context say so.
    pub(crate) fn set_prompt(&mut self, prompt: Option<Prompt>) {
        self.keys.set_prompt(prompt);
    }

    /// Closes the prompt and gives it, for a changed one to take its place.
    pub(crate) fn take_prompt(&mut self) -> Option<Prompt> {
        self.keys.take_prompt()
    }

    /// Whether the prompt is open for something to show in the document: the chosen row of the list to add from or of that
    /// of the repository, or a new file.
    pub(crate) fn is_choosing(&self) -> bool {
        self.has_the_list_to_add_from() || self.is_finding() || self.is_naming_a_file()
    }

    pub(super) fn has_the_list_to_add_from(&self) -> bool {
        self.prompt().and_then(Prompt::list).is_some()
    }

    /// The action the prompt's line asks for, as [`Prompt::action`] says.
    pub(crate) fn action_in_the_prompt(&self) -> Result<Option<Action>, String> {
        self.keys
            .prompt()
            .map_or(Ok(None), |prompt| prompt.action(self.keys.mapping()))
    }

    /// Leaves `effect` for the window, after those it has not taken yet.
    pub(crate) fn ask_the_window(&mut self, effect: Effect) {
        self.effects.push_back(effect);
    }

    /// Opens the list of the window's color themes. The one that it paints in is chosen.
    pub(crate) fn open_the_list_of_themes(&mut self) {
        self.set_prompt(Some(Prompt::listing_themes(&self.themes)));
    }

    /// Closes the list and has the window paint in the theme called `name`.
    pub(crate) fn take_the_theme(&mut self, name: String) {
        self.set_prompt(None);
        self.ask_the_window(Effect::PaintIn(name));
    }

    /// The place in the text nearest to the pointer, while an action bound to a click or a drag
    /// runs. `None` otherwise, and where no text is shown.
    pub(crate) fn position_at_the_pointer(&self) -> Option<Position> {
        self.pointed.as_ref()?.position()
    }

    /// The rows the wheel turned, while an action bound to it runs.
    pub(crate) fn rows_turned(&self) -> Option<i32> {
        self.pointed.as_ref()?.rows_turned()
    }

    /// Leaves one selection, empty, at the pointer.
    pub(crate) fn place_the_cursor(&mut self) {
        if let Some(position) = self.position_at_the_pointer() {
            self.selections = SelectionSet::empty_at(position);
        }
    }

    /// Moves every head to the pointer and keeps the anchors.
    pub(crate) fn drag_the_selections(&mut self) {
        if let Some(position) = self.position_at_the_pointer() {
            self.selections = self.selections.extended_to(position);
        }
    }

    /// Moves the rows that the wheel turned over, and no head of the text: those of the tree, of the panel that covers the
    /// document, or of the text.
    pub(crate) fn scroll_with_the_wheel(&mut self) {
        let rows = self.rows_turned().unwrap_or(0);
        if matches!(self.pointed, Some(Pointed::WheelBeside { .. })) {
            self.scroll_the_tree(rows);
        } else if self.has_a_panel_over_the_text() {
            self.scroll_the_panel(rows);
        } else {
            self.document.move_the_window(rows);
        }
    }

    /// The value of every context, for an action to ask what can be set.
    pub(crate) fn whole_context(&self) -> &Context {
        self.keys.context()
    }

    /// Sets the mapping's context `name` to `value`. `can_run` has asked whether it can be set;
    /// where it cannot, the context stays as it was.
    pub(crate) fn set_context(&mut self, name: &str, value: &str) {
        self.keys.set_context(name, value);
    }

    /// Forgets a sequence that has begun, so the next key starts a new one.
    pub(crate) fn drop_the_pending_keys(&mut self) {
        self.keys.keep_the_keys(None);
    }

    /// Shows `text` in the status row until the next key is pressed or the next action is run by
    /// name.
    pub(crate) fn give_notice(&mut self, text: String) {
        self.notice = Some(text);
    }

    /// Moves the head of every selection to `target`; the anchor follows it, unless the settings in
    /// force say that a move keeps it.
    pub(crate) fn move_selections(&mut self, target: &Target) {
        self.send_the_heads_to(target, self.settings_in_force().moves);
    }

    /// Moves the head of every selection to `target` and keeps the anchor.
    pub(crate) fn extend_selections(&mut self, target: &Target) {
        self.send_the_heads_to(target, Moves::KeepsTheAnchor);
    }

    /// Makes every selection the `object` at its head, as the settings in force let a selection
    /// cover it.
    pub(crate) fn select_objects(&mut self, object: &Object) {
        let count = self.use_the_count();
        let covers = self.settings_in_force().selection;
        self.selections = self
            .selections
            .selecting(object, count, covers, &self.text());
    }

    /// Whether some selection has an `object` at its head that it can cover: one that is not
    /// empty. While an operator waits an empty one will do: the operator takes nothing from it, and
    /// the cursor goes into it.
    pub(crate) fn has_an_object_to_select(&self, object: &Object) -> bool {
        let (count, text) = (self.keys.waiting().count(), self.text());
        if self.keys.waiting().operator().is_some() {
            return self.selections.have_an_object(object, count, &text);
        }
        let covers = self.settings_in_force().selection;
        self.selections
            .have_an_object_to_cover(object, count, covers, &text)
    }

    /// Moves every head to `target`, and the window with it for a half-window target.
    fn send_the_heads_to(&mut self, target: &Target, moves: Moves) {
        self.mark_the_matches_for(target);
        self.say_if_nothing_is_left_to_review_at(target);
        let count = self.use_the_count();
        let settings = InForce {
            moves,
            ..self.settings_in_force()
        };
        let steps = Steps::of_a_move(count, settings.selection);
        let ground = self.document.ground_for(target, count, steps);
        let moved = self.selections.moved(target, &ground, &settings);
        let was_in_sight = self.has_the_head_in_sight(&self.selections);
        self.document.move_the_window_with(target, count);
        let sees_text = self.document.first_text_in_the_window().is_some();
        let goes_by_what_is_seen =
            !was_in_sight && sees_text || self.document.has_words_in_the_window();
        self.selections = if target.is_a_half_window() && goes_by_what_is_seen {
            self.heads_after_a_half_window(moved, &settings)
        } else {
            moved
        };
    }

    /// Where the heads are once the window has moved by a half, where the first one was out of sight or words that an agent
    /// writes are seen. They are where a half window has `moved` them, if that is in sight. Else they stay if they are in
    /// sight, and else go to the first text that is. Where only words are seen there is none, and the heads stay behind: so a
    /// person reads through 60 lines of words with the cursor at the question above them.
    fn heads_after_a_half_window(&self, moved: SelectionSet, settings: &InForce) -> SelectionSet {
        if self.has_the_head_in_sight(&moved) {
            return moved;
        }
        if self.has_the_head_in_sight(&self.selections) {
            return self.selections.clone();
        }
        let seen = self.document.first_text_in_the_window();
        let there = self
            .selections
            .with_heads_where(|_| seen, settings, &self.text());
        there.without_repeats()
    }

    /// Whether the first head of `selections` is in the window.
    fn has_the_head_in_sight(&self, selections: &SelectionSet) -> bool {
        let first = selections.first();
        first.is_some_and(|first| self.document.has_in_the_window(first.head()))
    }

    /// Where `target` is a place to review and there is none on that side of the first selection, says so.
    fn say_if_nothing_is_left_to_review_at(&mut self, target: &Target) {
        let way = match target {
            Target::NextToReview => "below",
            Target::PreviousToReview => "above",
            _ => return,
        };
        let first = self.selections.first();
        let ground = self.document.ground_for(target, None, Steps::Lines);
        if first.is_some_and(|first| position_of(target, first, &ground).is_none()) {
            self.give_notice(format!("no more to review {way}"));
        }
    }

    /// The count that waits, which waits no more.
    fn use_the_count(&mut self) -> Option<usize> {
        let count = self.keys.waiting().count();
        self.wait_for(self.keys.waiting().clone().without_the_count());
        count
    }

    /// What waits for a later action.
    pub(crate) fn waiting(&self) -> &Waiting {
        self.keys.waiting()
    }

    /// Makes `waiting` what waits, and has the contexts say so.
    pub(crate) fn wait_for(&mut self, waiting: Waiting) {
        self.keys.wait_for(waiting);
    }

    /// Forgets the count and the operator that wait.
    pub(crate) fn drop_what_waits(&mut self) {
        self.wait_for(Waiting::default());
    }

    /// Makes every selection empty, at the end of it that `end` names.
    pub(crate) fn collapse_selections(&mut self, end: End) {
        self.selections = self.selections.collapsed(end, &self.text());
    }

    /// Pulls every head back to where the settings in force let it rest.
    pub(crate) fn rest_the_heads(&mut self) {
        self.selections = self
            .selections
            .rested(&self.settings_in_force(), &self.text());
    }

    /// Moves the window by as little as will show the first head. On a block's first line the
    /// header above it is shown too, when there is room.
    pub(crate) fn show_the_head(&mut self) {
        if let Some(selection) = self.selections.first() {
            self.document.show(selection.head());
        }
    }

    /// Whether `action` has moved the window by a half and left the first head out of sight, as
    /// [`View::heads_after_a_half_window`] says. Then the window does not go back to that.
    pub(crate) fn has_left_the_head_behind(&self, action: &Action) -> bool {
        let (Action::Move(target) | Action::Extend(target)) = action else {
            return false;
        };
        target.is_a_half_window()
            && self.document.has_words_in_the_window()
            && !self.has_the_head_in_sight(&self.selections)
    }

    /// The same after an edit has put the head there. The person typed and did not scroll, so the rows that the window
    /// moves by are not counted: with `enter` on the last row the text is in its new place at once.
    pub(crate) fn keep_the_head_in_sight(&mut self) {
        if let Some(head) = self.first_head() {
            self.document.keep_in_sight(head);
        }
    }

    // --- Typing ---

    /// Has `planned` sent to the core, for which the row that asks for it waits, or does nothing when
    /// it has no edit. A count that waits is given up. Edits that are longer than the core can be sent are not
    /// made, whatever their text comes from: the clipboard, or a repeat of what that held.
    pub(crate) fn have_made(&mut self, planned: PlannedEdits) -> Ran {
        self.drop_what_waits();
        if planned.edits.is_empty() {
            return Ran::GoesOn;
        }
        if self.is_where_nothing_is_typed(&planned) {
            return self.let_go_of_an_edit();
        }
        if let Some(why) = self.why_it_stays_as_it_is(&planned) {
            self.give_notice(why);
            return Ran::GivesUp;
        }
        if planned.are_too_long() {
            return self.give_up_a_text_too_long();
        }
        self.exchange.ask_to_type(planned, self.changes.group());
        Ran::Pauses
    }

    /// Whether what runs was typed for a text that is gone, so that no edit of it is made.
    pub(crate) fn lets_go_of_edits(&self) -> bool {
        self.key_target == KeyTarget::Gone
    }

    /// Makes no edit where one would have been made, and says so. A refusal that is on the status row says it
    /// already. What an edit leaves behind is left all the same: nothing waits, and nothing is selected.
    pub(crate) fn let_go_of_an_edit(&mut self) -> Ran {
        self.drop_what_waits();
        self.collapse_where_nothing_is_typed();
        if self.notice.is_none() {
            let why = self.why_nothing_is_typed_here();
            self.give_notice(why.unwrap_or_else(|| KEYS_WERE_LET_GO.to_string()));
        }
        Ran::GoesOn
    }

    /// Whether the status row says that keys were let go, and not who took their block out.
    pub(super) fn says_only_that_keys_were_let_go(&self) -> bool {
        self.notice.as_deref() == Some(KEYS_WERE_LET_GO)
    }

    // --- Undo, redo and save ---

    /// Has the newest change taken back, or the one undone last made again, as often as the count
    /// that waits says. A change that is open closes first, also when the core then refuses. An indent
    /// that nobody typed after goes out before that, in the change's own group, and this then runs again.
    pub(crate) fn turn_the_changes(&mut self, way: Way) -> Ran {
        if self.take_out_the_indents(DoneWith::All) {
            return Ran::PausesAndRunsAgain;
        }
        let times = self.use_the_count().unwrap_or(1);
        self.drop_what_waits();
        self.changes = std::mem::take(&mut self.changes).closed();
        self.exchange.ask_to_turn(way, times);
        Ran::Pauses
    }

    /// Has the row go on with the recorded change, with its count waiting. A count that waits now takes the
    /// place of the recorded one. A change that is open closes first, as before an undo, and is then the one to
    /// repeat.
    pub(crate) fn repeat(&mut self) -> Ran {
        if self.take_out_the_indents(DoneWith::All) {
            return Ran::PausesAndRunsAgain;
        }
        self.changes = std::mem::take(&mut self.changes).closed();
        let Some(record) = self.changes.recorded().cloned() else {
            self.drop_what_waits();
            self.give_notice(cannot_run_text(&Action::Repeat));
            return Ran::GivesUp;
        };
        self.wait_for(Waiting::with(self.waiting().count().or(record.count)));
        Ran::Repeats(Repeated {
            contexts_before: self.contexts_set_by(&record.actions),
            actions: record.actions,
        })
    }

    /// The contexts that `actions` set, each with the value it has now.
    fn contexts_set_by(&self, actions: &[Action]) -> Vec<(String, String)> {
        let set = actions.iter().filter_map(|action| match action {
            Action::Set { context, .. } => Some(context),
            _ => None,
        });
        set.filter_map(|name| Some((name.clone(), self.whole_context().value(name)?.to_string())))
            .collect()
    }

    /// Has `row`, which has ended, leave nobody typing who did not type before it. Only a repeat has
    /// anything to put back: of a change that a click closed, or one that was refused halfway, no action
    /// has left typing.
    pub(super) fn leave_typing_after_a_repeat(&mut self, row: &Row) {
        if self.settings_in_force().typed != Typed::IntoTheText {
            return;
        }
        for (context, value) in row.contexts_to_put_back() {
            self.set_context(context, value);
        }
        self.rest_the_heads();
    }

    /// Has every file of the document that has unsaved edits written to the disk.
    pub(crate) fn save_the_files(&mut self) -> Ran {
        self.drop_what_waits();
        self.exchange.ask_to_save();
        Ran::Pauses
    }

    /// Has the notes written to the disk, and no code that they show.
    pub(crate) fn save_the_files_of_the_notes(&mut self) -> Ran {
        self.drop_what_waits();
        self.exchange.ask_to_save_the_notes();
        Ran::Pauses
    }

    // --- Adding a block ---

    /// Opens the list to add from, with no row until the core has given the files. What is pressed
    /// meanwhile waits behind them, and then narrows them.
    pub(crate) fn open_the_list_to_add_from(&mut self) -> Ran {
        self.drop_what_waits();
        self.set_prompt(Some(Prompt::choosing(Choosing::of_files())));
        self.exchange.ask_for_the_files();
        Ran::Pauses
    }

    /// Has the nodes of `file` for the rows of the list, once the core has given them.
    pub(crate) fn list_the_nodes_of(&mut self, file: String) -> Ran {
        self.exchange.ask_for_the_nodes(file);
        Ran::Pauses
    }

    /// Closes the list, and has `node` of `file` added below the block with the first head, or at the bottom where there
    /// is no cursor. Where the document shows it already nothing is added. The cursor goes to it in either case.
    pub(crate) fn add_the_node(&mut self, file: String, node: WireNode) -> Ran {
        self.set_prompt(None);
        self.ask_to_show(file, Some(node), None);
        Ran::Pauses
    }

    /// Has the core show `node` of `file`, or the whole file with no node: in the code below the block with the first head,
    /// or at the bottom where there is no cursor, and in the notes at the block with that head, where the core says the place.
    /// With `byte` the cursor goes to that place in it then.
    ///
    /// Every list and the tree ask through this, so none of them has to know which buffer it is open in.
    pub(super) fn ask_to_show(
        &mut self,
        file: String,
        node: Option<WireNode>,
        byte: Option<WireByteInFile>,
    ) {
        match self.buffer() {
            Buffer::Code => {
                let place = self.place_for_a_new_block();
                self.exchange.ask_to_add(file, node, byte, place);
            }
            Buffer::Notes => {
                let at = self.listed_block_at_the_head();
                self.exchange.ask_to_put_code(at, file, node, byte);
            }
        }
    }

    /// The block with the first head. With that one taken out by an agent it is the nearest block above that the document has.
    pub(super) fn listed_block_at_the_head(&self) -> Option<u64> {
        let head = self.first_head()?;
        self.document.copy().listed_at_or_above(head.block)
    }

    /// Below the block with the first head. With that one taken out by an agent it is below the nearest block above that the
    /// document has.
    fn place_for_a_new_block(&self) -> WirePlace {
        let Some(head) = self.first_head() else {
            return WirePlace::Bottom;
        };
        let above = self.document.copy().listed_at_or_above(head.block);
        above.map_or(WirePlace::Top, WirePlace::Below)
    }

    // --- Taking a block out ---

    /// Has the block with the first head taken out of the document. What is pressed meanwhile is for the block that
    /// takes its place. An indent that nobody typed after goes out before the block does: after that there is
    /// nothing here to take it out of.
    pub(crate) fn take_the_block_out(&mut self) -> Ran {
        if self.take_out_the_indents(DoneWith::All) {
            return Ran::PausesAndRunsAgain;
        }
        self.drop_what_waits();
        let Some(head) = self.first_head() else {
            self.give_notice(cannot_run_text(&Action::RemoveFromDocument));
            return Ran::GivesUp;
        };
        if self.document.copy().is_taken_out(head.block) {
            return self.have_done_with_the_kept(&[head.block]);
        }
        self.exchange.ask_to_remove(head.block);
        Ran::Pauses
    }

    /// Has every block taken out of the document, those with no cursor to put in them too. An indent that nobody typed
    /// after goes out first, as in `take_the_block_out`.
    pub(crate) fn take_every_block_out(&mut self) -> Ran {
        if self.take_out_the_indents(DoneWith::All) {
            return Ran::PausesAndRunsAgain;
        }
        self.drop_what_waits();
        let shown: Vec<u64> = self.blocks().iter().map(|block| block.number).collect();
        if shown.is_empty() {
            self.give_notice(cannot_run_text(&Action::RemoveAllFromDocument));
            return Ran::GivesUp;
        }
        if self.document.copy().listed().next().is_none() {
            return self.have_done_with_the_kept(&shown);
        }
        let going = self.blocks_that_go_with_all();
        if going.is_empty() {
            self.give_notice(STAYS_WHILE_AT_WORK.to_string());
            return Ran::GivesUp;
        }
        self.exchange.ask_to_remove_all(going);
        Ran::Pauses
    }

    /// Shows the blocks `kept` no longer, which an agent had taken out already: there is nothing to ask of the core.
    fn have_done_with_the_kept(&mut self, kept: &[u64]) -> Ran {
        self.exchange.has_no_more_of(kept.to_vec());
        self.let_go_of_the_blocks(kept);
        Ran::GoesOn
    }

    /// Whether a row of actions waits for the core.
    pub(crate) fn has_a_paused_row(&self) -> bool {
        self.exchange.has_a_paused_row()
    }
}
