//! The three panels, of which one at most is open: what agents changed, over the document, the tree of the files,
//! beside it, and the versions of a definition, over it too. Which one is open, how it opens and closes, and the columns
//! that this leaves for the text.

use crate::actions::action::PanelAction;
use crate::actions::row::Ran;
use crate::frame::Panel;
use crate::history_panel::HistoryStep;
use crate::keys::key_state::OpenPanel;
use crate::keys::lookup::has_a_layer_for_the_panel;
use crate::tree::Tree;
use crate::view::View;

impl View {
    /// Whether a panel is open. No key reaches the code then.
    pub(crate) fn has_a_panel_open(&self) -> bool {
        self.keys.panel().is_some()
    }

    /// Whether a panel is open that covers the document: that of what agents changed, or that of the versions.
    pub(super) fn has_a_panel_over_the_text(&self) -> bool {
        self.keys.review_panel().is_some() || self.has_the_history_open()
    }

    /// Whether the tree of the files is open, beside the document.
    pub(crate) fn has_the_tree_open(&self) -> bool {
        matches!(self.keys.panel(), Some(OpenPanel::Tree))
    }

    /// Whether the panel of the versions of a definition is open, which covers the document too.
    fn has_the_history_open(&self) -> bool {
        self.keys.history_panel().is_some()
    }

    /// Whether the panel is open that `action` does something in. What opens a panel is for none.
    pub(crate) fn has_the_panel_open_for(&self, action: PanelAction) -> bool {
        match action {
            PanelAction::Review | PanelAction::Tree | PanelAction::History => false,
            PanelAction::Row(_)
            | PanelAction::OpenRow
            | PanelAction::ReadAgain
            | PanelAction::Close => self.has_a_panel_open(),
            PanelAction::Accept
            | PanelAction::Reject
            | PanelAction::GoToCode
            | PanelAction::StopTask => self.keys.review_panel().is_some(),
            PanelAction::BringBack => self.has_the_history_open(),
            PanelAction::GoIn
            | PanelAction::GoOut
            | PanelAction::TakeRow
            | PanelAction::ToggleRow
            | PanelAction::RowAtPointer => self.has_the_tree_open(),
        }
    }

    /// Opens or closes a panel, or does `action` in the one that is open.
    pub(crate) fn run_in_the_panel(&mut self, action: PanelAction) -> Ran {
        match action {
            PanelAction::Review => self.read_what_is_to_review(),
            PanelAction::Tree => self.open_the_tree(),
            PanelAction::History => self.open_the_history(),
            PanelAction::Close => {
                self.close_the_panel();
                Ran::GoesOn
            }
            action if self.has_the_tree_open() => self.run_in_the_tree(action),
            action if self.has_the_history_open() => self.run_in_the_history(action),
            action => self.run_in_the_review(action),
        }
    }

    // --- A panel over the document ---

    /// The panel over the document as the window shows it, while one is open.
    pub(super) fn frame_of_the_panel(&self) -> Option<Panel> {
        match self.keys.panel()? {
            OpenPanel::Review(panel) => Some(panel.frame()),
            OpenPanel::History(panel) => Some(panel.frame(self.columns)),
            OpenPanel::Tree => None,
        }
    }

    /// Moves the rows of the panel over the document by `rows`, down when positive.
    pub(super) fn scroll_the_panel(&mut self, rows: i32) {
        self.in_the_panel(|panel| panel.scrolled(rows));
        self.take_in_the_history(HistoryStep::Wheel(rows));
    }

    /// Has the panel that is open take a window of `height` rows, of which the list of keys has `taken`.
    pub(super) fn fit_the_panel(&mut self, height: usize, taken: usize) {
        self.in_the_panel(|panel| panel.fit(height, taken));
        if let Some(panel) = self.keys.history_panel_mut() {
            panel.fit(height, taken);
        }
        self.tree.fit(height, taken);
    }

    // --- Opening and closing ---

    /// Whether some key of the mapping does something in `panel`, such as `review`. With none the panel is not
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

    /// The one way by which a panel comes, goes or takes the place of another. The core is asked for nothing of a panel that
    /// is gone, so a row that waits for the rows of the one before would wait for ever, and every key behind it: it ends here.
    ///
    /// The text is broken anew where the panel leaves it other columns.
    fn set_the_panel(&mut self, panel: Option<OpenPanel>) {
        if self.exchange.waits_for_a_panel() {
            self.end_the_row_for_the_panel();
        }
        let before = self.columns_for_the_text();
        self.keys.set_panel(panel);
        if self.columns_for_the_text() != before {
            self.lay_the_text_out();
        }
    }

    /// Ends the row that waits for something of the panel, and lets go of what was pressed behind it.
    pub(super) fn end_the_row_for_the_panel(&mut self) {
        self.exchange.let_go_of_the_keys_in_line();
        if let Some(row) = self.exchange.end_the_row() {
            self.take_the_end_of(row);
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
