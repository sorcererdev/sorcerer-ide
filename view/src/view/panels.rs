//! The two panels, of which one at most is open: that of what agents changed, over the document, and the tree of the files,
//! beside it. Which one is open, how it opens and closes, and the columns that this leaves for the text.

use crate::actions::action::PanelAction;
use crate::actions::row::Ran;
use crate::keys::key_state::OpenPanel;
use crate::keys::lookup::has_a_layer_for_the_panel;
use crate::tree::Tree;
use crate::view::View;

impl View {
    /// Whether a panel is open. No key reaches the code then.
    pub(crate) fn has_a_panel_open(&self) -> bool {
        self.keys.panel().is_some()
    }

    /// Whether the panel of what agents changed is open, which covers the document.
    pub(super) fn has_the_review_open(&self) -> bool {
        self.keys.review_panel().is_some()
    }

    /// Whether the tree of the files is open, beside the document.
    pub(crate) fn has_the_tree_open(&self) -> bool {
        matches!(self.keys.panel(), Some(OpenPanel::Tree))
    }

    /// Whether the panel is open that `action` does something in. What opens a panel is for none.
    pub(crate) fn has_the_panel_open_for(&self, action: PanelAction) -> bool {
        match action {
            PanelAction::Review | PanelAction::Tree => false,
            PanelAction::Row(_)
            | PanelAction::OpenRow
            | PanelAction::ReadAgain
            | PanelAction::Close => self.has_a_panel_open(),
            PanelAction::Accept
            | PanelAction::Reject
            | PanelAction::GoToCode
            | PanelAction::StopTask => self.has_the_review_open(),
            PanelAction::GoIn
            | PanelAction::GoOut
            | PanelAction::TakeRow
            | PanelAction::RowAtPointer => self.has_the_tree_open(),
        }
    }

    /// Opens or closes a panel, or does `action` in the one that is open.
    pub(crate) fn run_in_the_panel(&mut self, action: PanelAction) -> Ran {
        match action {
            PanelAction::Review => self.read_what_is_to_review(),
            PanelAction::Tree => self.open_the_tree(),
            PanelAction::Close => {
                self.close_the_panel();
                Ran::GoesOn
            }
            action if self.has_the_tree_open() => self.run_in_the_tree(action),
            action => self.run_in_the_review(action),
        }
    }

    // --- Opening and closing ---

    /// Whether some key of the mapping does something in `panel`, which is `review` or `tree`. With none the panel is not
    /// to open, as nothing would close it, and this is said.
    pub(super) fn has_keys_for_the_panel(&mut self, panel: &str) -> bool {
        let has_keys = has_a_layer_for_the_panel(self.keys.mapping(), panel);
        if !has_keys {
            self.give_notice(no_layer_text(panel));
        }
        has_keys
    }

    pub(super) fn open_a_panel(&mut self, panel: OpenPanel) {
        self.set_the_panel(Some(panel));
    }

    pub(super) fn close_the_panel(&mut self) {
        self.set_the_panel(None);
    }

    /// The text is broken anew where the panel leaves it other columns.
    fn set_the_panel(&mut self, panel: Option<OpenPanel>) {
        let before = self.columns_for_the_text();
        self.keys.set_panel(panel);
        if self.columns_for_the_text() != before {
            self.lay_the_text_out();
        }
    }

    // --- The columns ---

    /// The window has room for so many `columns`, those of the tree among them.
    pub(super) fn take_the_width(&mut self, columns: usize) {
        self.columns = Some(columns);
        self.lay_the_text_out();
    }

    /// The columns that the window has for the text: all, or those that the tree leaves. `None` before it has told of any.
    fn columns_for_the_text(&self) -> Option<usize> {
        let told = self.columns?;
        Some(told - self.columns_of_the_tree().min(told))
    }

    /// The columns that the tree takes now, which are none while it is closed.
    pub(super) fn columns_of_the_tree(&self) -> usize {
        if self.has_the_tree_open() {
            Tree::columns(self.columns)
        } else {
            0
        }
    }

    /// Breaks the lines of the text for the columns it has. The next `j` goes by the column that the cursor is drawn at now.
    fn lay_the_text_out(&mut self) {
        if let Some(columns) = self.columns_for_the_text() {
            self.document.take_the_width(columns, self.first_head());
            self.selections = self.selections.wanting_no_column_of_before();
        }
    }
}

/// Shown in place of the panel where no key of the mapping would do anything in it.
fn no_layer_text(panel: &str) -> String {
    format!("the mapping has no layer with `panel == {panel}`, so no key would close the panel")
}
