//! What a person does in the tree of the files, and what the core says to it.

use sorcerer_ide::protocol::messages::{Answer, Push, Reply, Request, WireRefusal};

use crate::actions::action::PanelAction;
use crate::actions::row::Ran;
use crate::frame::Side;
use crate::keys::built_in::TREE_PANEL;
use crate::keys::key_state::OpenPanel;
use crate::tree::{BecameOfTheRows, Hand, PlaceInTheTree, RowsAwaited, Taken};
use crate::tree_rows::RowName;
use crate::view::View;
use crate::view::finding::why_it_is_not_shown;
use crate::view::from_core::why_not_done;
use crate::view::given_indents::DoneWith;

/// Shown when the core answers with something else than what is in the folders and files, which it never does.
const NO_ANSWER_ABOUT_WHAT_IS_INSIDE: &str = "the core did not say what is in it";

impl View {
    // --- What the keys do ---

    /// Opens the tree on the code under the cursor, and has all that is open in it read again. What is known of it is shown
    /// at once. Where the core never said what is on the way to that code, what is pressed next waits until it has.
    ///
    /// An indent that nobody typed after goes out first, and then this runs again.
    pub(super) fn open_the_tree(&mut self) -> Ran {
        if !self.has_keys_for_the_panel(TREE_PANEL) {
            return Ran::GivesUp;
        }
        if self.take_out_the_indents(DoneWith::All) {
            return Ran::PausesAndRunsAgain;
        }
        self.drop_what_waits();
        let place = self.place_in_the_code();
        self.open_a_panel(OpenPanel::Tree);
        let never_read = self.tree.opened_on(place);
        self.waiting_for(never_read, Ran::Pauses)
            .unwrap_or(Ran::GoesOn)
    }

    /// The file and the line of the cursor. `None` where the document has no block to put one in.
    fn place_in_the_code(&self) -> Option<PlaceInTheTree> {
        let head = self.first_head()?;
        let block = self.block_number(head.block)?;
        let above = block.text.get(..head.byte).unwrap_or(&block.text);
        Some(PlaceInTheTree {
            file: block.file.clone(),
            line: block.lines.0 + above.matches('\n').count(),
        })
    }

    pub(super) fn run_in_the_tree(&mut self, action: PanelAction) -> Ran {
        if action != PanelAction::ReadAgain {
            self.tree.a_person_goes_over_it(self.hand());
        }
        match action {
            PanelAction::Row(step) => self.tree.go(step),
            PanelAction::RowAtPointer => self.go_to_the_row_at_the_pointer(),
            PanelAction::OpenRow => return self.open_or_close_the_row(),
            PanelAction::GoIn => return self.go_in(),
            PanelAction::GoOut => self.tree.go_out(),
            PanelAction::ReadAgain => self.tree.have_all_read(),
            PanelAction::TakeRow => return self.take_the_row(),
            PanelAction::ToggleRow => return self.toggle_the_row(),
            PanelAction::Review
            | PanelAction::Tree
            | PanelAction::History
            | PanelAction::BringBack
            | PanelAction::Accept
            | PanelAction::Reject
            | PanelAction::GoToCode
            | PanelAction::StopTask
            | PanelAction::Close => {}
        }
        Ran::GoesOn
    }

    /// What the action that runs now was asked for with.
    fn hand(&self) -> Hand {
        match self.pointed {
            Some(_) => Hand::OnThePointer,
            None => Hand::OnTheKeys,
        }
    }

    /// Has the definition or the file of the row shown below the block with the first head, or at the bottom where there is
    /// no cursor. Where the document shows it already nothing is added. The text's cursor goes to it in either case, and the
    /// keys stay in the tree.
    ///
    /// On any other row nothing is to come, so what is left of the row of actions does not run: after `o` on a folder the
    /// tree is still open.
    fn take_the_row(&mut self) -> Ran {
        match self.tree.to_take() {
            Taken::Block { file, node } => {
                let place = self.place_for_a_new_block();
                self.exchange.ask_to_add(file, node, None, place);
                Ran::Pauses
            }
            Taken::Folder => {
                let opened = self.tree.open_or_close();
                self.waiting_for(opened, Ran::PausesAtItsEnd)
                    .unwrap_or(Ran::GivesUp)
            }
            Taken::Nothing(why) => {
                self.give_notice(why);
                Ran::GivesUp
            }
        }
    }

    /// Opens or closes the folder or the file of the row. The definition of a row it has the document show, or takes out the
    /// block that shows that and no more. A definition inside a larger block stays: the cursor goes to it.
    fn toggle_the_row(&mut self) -> Ran {
        match self.tree.to_take() {
            Taken::Folder | Taken::Block { node: None, .. } => self.open_or_close_the_row(),
            Taken::Block { node: Some(_), .. } => match self.tree.block_of_the_row(self.blocks()) {
                Some(block) => {
                    self.exchange.ask_to_remove(block);
                    Ran::Pauses
                }
                None => self.take_the_row(),
            },
            Taken::Nothing(_) => self.take_the_row(),
        }
    }

    /// Whether the tree is open with its cursor on a definition, which only the core can put in the document or take out.
    pub(crate) fn is_on_a_definition_in_the_tree(&self) -> bool {
        let is_one = matches!(self.tree.to_take(), Taken::Block { node: Some(_), .. });
        self.has_the_tree_open() && is_one
    }

    /// Goes to the first row in what is open, which may still be on its way, or opens what is closed.
    fn go_in(&mut self) -> Ran {
        let not_read = self.tree.rows_not_read_at_the_cursor();
        if let Some(waits) = self.waiting_for(not_read, Ran::PausesAndRunsAgain) {
            return waits;
        }
        let opened = self.tree.go_in();
        self.waiting_for(opened, Ran::Pauses).unwrap_or(Ran::GoesOn)
    }

    fn open_or_close_the_row(&mut self) -> Ran {
        let opened = self.tree.open_or_close();
        self.waiting_for(opened, Ran::Pauses).unwrap_or(Ran::GoesOn)
    }

    /// Has the row of actions wait for `rows` of the tree as `pauses` says, so that `l j enter` and `space e j enter`
    /// typed at once do what they do typed slowly. `None` where there is nothing to wait for, or no core that could answer.
    fn waiting_for(&mut self, rows: Option<RowsAwaited>, pauses: Ran) -> Option<Ran> {
        let rows = rows.filter(|_| self.has_opened())?;
        self.exchange.wait_for_rows(rows);
        Some(pauses)
    }

    // --- What the pointer and the wheel do ---

    /// What the row `row` of the window is of, for a click on it. `None` below the last one, and with the tree closed.
    pub(super) fn row_of_the_tree_at(&self, row: usize) -> Option<RowName> {
        let is_open = self.has_the_tree_open();
        is_open.then(|| self.tree.name_of_the_row_at(row))?
    }

    /// Whether a click runs this action, and the row that it was on is there still.
    pub(crate) fn has_the_row_at_the_pointer(&self) -> bool {
        self.row_at_the_pointer().is_some()
    }

    fn row_at_the_pointer(&self) -> Option<usize> {
        let name = self.pointed.as_ref()?.row_of_the_tree()?;
        self.tree.row_of(name)
    }

    fn go_to_the_row_at_the_pointer(&mut self) {
        if let Some(row) = self.row_at_the_pointer() {
            self.tree.go_to(row);
        }
    }

    /// The tree may have closed since the wheel turned over it. It then stays as it was.
    pub(super) fn scroll_the_tree(&mut self, rows: i32) {
        if self.has_the_tree_open() {
            self.tree.a_person_goes_over_it(Hand::OnThePointer);
            self.tree.scrolled(rows);
        }
    }

    // --- What the core is asked, and what it says ---

    /// Whether the core is to be asked what is in something that is open. While the tree is closed it is not.
    pub(super) fn has_paths_due(&self) -> bool {
        self.has_the_tree_open() && self.tree.has_paths_due()
    }

    /// The question what is in the paths that are due, when nothing else is to be sent or awaited.
    pub(super) fn next_look_inside(&mut self) -> Option<Request> {
        if !self.has_paths_due() {
            return None;
        }
        let alone = self.exchange.rows_awaited().cloned();
        let tree = &mut self.tree;
        self.exchange
            .next_look_inside(|| tree.take_what_is_due(alone.as_ref()))
    }

    /// Shows what the core says is in the paths that it was asked for. They stay in the tree also where that was closed
    /// since.
    pub(super) fn show_what_is_inside(&mut self, reply: &Reply) {
        match reply {
            Reply::Ok(Answer::Inside { folders, files }) => {
                self.tree.take_what_is_inside(folders, files);
            }
            reply => {
                let why = why_not_done(reply, NO_ANSWER_ABOUT_WHAT_IS_INSIDE);
                self.tree.take_a_refusal(&why);
            }
        }
        self.see_to_the_rows_awaited();
    }

    /// Has the row that waits for rows go on once they are read. Where the folder or the file that it opened is gone or cannot
    /// be read the row ends, and what was typed behind it is let go, as it was for the rows in there.
    fn see_to_the_rows_awaited(&mut self) {
        let Some(rows) = self.exchange.rows_awaited() else {
            return;
        };
        match self.tree.what_became_of(rows) {
            BecameOfTheRows::ToCome => {}
            BecameOfTheRows::There => self.exchange.no_rows_are_awaited(),
            BecameOfTheRows::Missing => self.end_the_row_for_the_panel(),
        }
    }

    /// The row of `file` that was taken is not shown, which is said. The row may be old, so the file is read again. What was
    /// typed behind it was for the block, and is let go.
    pub(super) fn stay_in_the_tree_after(&mut self, file: &str, refusal: &WireRefusal) {
        self.tree.hear_of_a_file(file);
        self.exchange.let_go_of_the_keys_in_line();
        self.end_the_row_saying(why_it_is_not_shown(refusal));
    }

    /// What the core tells of has the open rows that it may be about read again. A closed tree asks nothing, and is read
    /// again when it opens.
    ///
    /// A new list of the blocks gives in full only those that are new or are other than before. Only their files count.
    pub(super) fn have_the_tree_follow(&mut self, push: &Push) {
        let files = match push {
            Push::ToReview { file, .. } => vec![file.clone()],
            Push::BlockChanged { change, .. } => self.files_of_the_block(change.block),
            Push::BlockLost { block, .. } => self.files_of_the_block(*block),
            Push::BlocksChanged { blocks, .. } => {
                blocks.iter().map(|block| block.file.clone()).collect()
            }
            Push::ListRead { .. } => return self.tree.have_all_read(),
            Push::FileSaved { .. } | Push::Tasks { .. } => return,
        };
        for file in files {
            self.tree.hear_of_a_file(&file);
        }
    }

    /// The file of block `number`, and none where the document does not have it.
    fn files_of_the_block(&self, number: u64) -> Vec<String> {
        let block = self.block_number(number);
        block.map(|block| block.file.clone()).into_iter().collect()
    }

    // --- What it shows ---

    /// The tree as the window shows it, while it is open.
    pub(super) fn frame_of_the_tree(&self) -> Option<Side> {
        let columns = self.columns_of_the_tree();
        let is_open = self.has_the_tree_open();
        is_open.then(|| self.tree.frame(self.blocks(), columns))
    }

    /// What there is to say of the row with the tree's cursor. While the core is gone that is said instead.
    pub(super) fn status_of_the_tree(&self) -> Option<String> {
        let shows_it = self.has_the_tree_open() && !self.core_is_gone();
        shows_it.then(|| self.tree.status())?
    }
}
