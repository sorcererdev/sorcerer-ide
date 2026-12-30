//! What a person does in the tree of the files, and what the core says to it.

use sorcerer_ide::protocol::messages::{Answer, Reply, Request, WireRefusal};

use crate::actions::action::PanelAction;
use crate::actions::row::Ran;
use crate::frame::Side;
use crate::keys::built_in::TREE_PANEL;
use crate::keys::key_state::OpenPanel;
use crate::tree::Taken;
use crate::view::View;
use crate::view::finding::why_it_is_not_shown;
use crate::view::from_core::why_not_done;
use crate::view::given_indents::DoneWith;

/// Shown when the core answers with something else than what is in the folders and files, which it never does.
const NO_ANSWER_ABOUT_WHAT_IS_INSIDE: &str = "the core did not say what is in it";

impl View {
    // --- What the keys do ---

    /// Opens the tree as it was when it closed, and has all that is open in it read again. Nothing waits for that: the keys
    /// go over the rows that are there.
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
        self.tree.have_all_read();
        self.open_a_panel(OpenPanel::Tree);
        Ran::GoesOn
    }

    pub(super) fn run_in_the_tree(&mut self, action: PanelAction) -> Ran {
        match action {
            PanelAction::Row(step) => self.tree.go(step),
            PanelAction::OpenRow => self.tree.open_or_close(),
            PanelAction::GoIn => self.tree.go_in(),
            PanelAction::GoOut => self.tree.go_out(),
            PanelAction::ReadAgain => self.tree.have_all_read(),
            PanelAction::TakeRow => return self.take_the_row(),
            PanelAction::Review
            | PanelAction::Tree
            | PanelAction::Accept
            | PanelAction::Reject
            | PanelAction::GoToCode
            | PanelAction::StopTask
            | PanelAction::Close => {}
        }
        Ran::GoesOn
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
                self.tree.open_or_close();
                Ran::GivesUp
            }
            Taken::Nothing(why) => {
                self.give_notice(why);
                Ran::GivesUp
            }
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
        let tree = &mut self.tree;
        self.exchange.next_look_inside(|| tree.take_what_is_due())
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
    }

    /// The row of `file` that was taken is not shown, which is said. The row may be old, so the file is read again. What was
    /// typed behind it was for the block, and is let go.
    pub(super) fn stay_in_the_tree_after(&mut self, file: &str, refusal: &WireRefusal) {
        self.tree.have_the_file_read(file);
        self.exchange.let_go_of_the_keys_in_line();
        self.end_the_row_saying(why_it_is_not_shown(refusal));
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
