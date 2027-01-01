//! Finding a definition, a file or a line of the repository: the list, what the core is asked for its rows, and the
//! block that is shown for the chosen one.

use sorcerer_ide::protocol::messages::{Request, WireRefusal, WireWhat};

use crate::actions::row::Ran;
use crate::finding::{Finding, WhatWasFound};
use crate::frame::Choices;
use crate::prompt::Prompt;
use crate::view::View;
use crate::view::given_indents::DoneWith;

/// Shown when the chosen row is not there any more as it is listed.
const CHANGED_SINCE: &str = "it changed since it was listed: choose again";

impl View {
    // --- What the keys do ---

    /// Opens the list, whose rows are due. The core is to look at the disk too, as files may have come of which nobody
    /// told it. Nothing here waits for either: what is typed next is in the line at once.
    ///
    /// An indent that nobody typed after goes out first, and then this runs again.
    pub(crate) fn open_the_list_to_find(&mut self, what: WireWhat) -> Ran {
        if self.take_out_the_indents(DoneWith::All) {
            return Ran::PausesAndRunsAgain;
        }
        self.drop_what_waits();
        self.set_prompt(Some(Prompt::to_find(what)));
        self.waits.a_list_was_opened();
        self.exchange.have_the_core_look();
        Ran::GoesOn
    }

    pub(super) fn finding(&self) -> Option<&Finding> {
        self.prompt()?.finding()
    }

    /// Whether the list is open. The prompt's line then finds its rows.
    pub(crate) fn is_finding(&self) -> bool {
        self.finding().is_some()
    }

    /// Whether the list is open and its rows are of another line than the one that is typed. A key that takes or chooses a
    /// row waits then for those that the person typed for.
    pub(crate) fn waits_for_rows(&self) -> bool {
        self.prompt().is_some_and(Prompt::has_rows_of_another_line)
    }

    /// Whether the list is open and the core is to be asked for its rows.
    pub(crate) fn has_rows_due(&self) -> bool {
        self.prompt().is_some_and(Prompt::has_rows_due)
    }

    /// Has the chosen row shown below the block with the first head, or at the bottom where there is no cursor. The list
    /// stays open until the core has said that it is, so that a line is never lost.
    ///
    /// It is the row that the person sees, also where the repository is another since: the core refuses it if it changed.
    ///
    /// Where nothing is chosen the list stays as it is, which says that. What was typed behind was for a block that does
    /// not come, and is let go.
    pub(crate) fn go_to_what_is_chosen(&mut self) -> Ran {
        if self.waits_for_rows() {
            return Ran::PausesAndRunsAgain;
        }
        let Some(chosen) = self.finding().and_then(Finding::chosen).cloned() else {
            self.exchange.let_go_of_the_keys_in_line();
            return Ran::GivesUp;
        };
        let place = self.place_for_a_new_block();
        let at = chosen.line.map(|line| line.at);
        self.exchange
            .ask_to_add(chosen.file, chosen.node, at, place);
        Ran::Pauses
    }

    /// The line of the list where it is one of lines: the text that every row of it has.
    pub(super) fn text_of_the_listed_lines(&self) -> Option<&str> {
        let prompt = self.prompt()?;
        let is_of_lines = prompt.finding()?.what() == WireWhat::Lines;
        is_of_lines.then(|| prompt.line())
    }

    // --- What the core is asked, and what it says ---

    /// The search for the line as it is now, when its rows are due and nothing else is to be sent or awaited.
    pub(super) fn next_search(&mut self) -> Option<Request> {
        let prompt = self.prompt().filter(|prompt| prompt.has_rows_due())?;
        let what = prompt.finding()?.what();
        let typed = prompt.line().to_string();
        self.exchange.next_search(what, typed)
    }

    /// Shows the rows that the core has `found`. An answer for a list that was closed since is let go.
    pub(super) fn show_what_was_found(&mut self, what: WireWhat, found: WhatWasFound) {
        if self.finds(what) {
            let prompt = self.take_prompt();
            self.set_prompt(prompt.map(|prompt| prompt.with_what_was_found(found)));
        }
    }

    /// The core refused to search for `typed`, which is said. The list and its line stay, and `typed` has no rows: so it is
    /// asked for again only once the line or the repository is another. What was typed behind a key that waited for the rows
    /// is let go.
    ///
    /// Where a row was taken meanwhile, nothing is said: the block comes, or its own refusal is said.
    pub(super) fn say_that_nothing_is_searched(
        &mut self,
        what: WireWhat,
        typed: String,
        why: String,
    ) {
        if !self.finds(what) {
            return;
        }
        self.show_what_was_found(what, WhatWasFound::nothing_as_refused(typed));
        if !self.exchange.is_adding_a_block() {
            self.exchange.let_go_of_the_keys_in_line();
            self.end_the_row_saying(why);
        }
    }

    /// The core has read the repository, and has another list of `what`. It reads the texts and the definitions together, so
    /// other definitions are other lines too.
    pub(super) fn hear_of_another_list(&mut self, what: WireWhat) {
        let has_other_lines = what == WireWhat::Definitions && self.finds(WireWhat::Lines);
        if self.finds(what) || has_other_lines {
            self.put_the_rows_in_doubt();
        }
    }

    fn finds(&self, what: WireWhat) -> bool {
        self.finding().is_some_and(|finding| finding.what() == what)
    }

    fn put_the_rows_in_doubt(&mut self) {
        let prompt = self.take_prompt();
        self.set_prompt(prompt.map(Prompt::with_the_rows_in_doubt));
    }

    /// The chosen row is not shown, or there is no new file, which is said. The prompt and its line stay, for the person
    /// to choose again or to mend the path. The core is to look at the disk, where the row may have changed. What was typed
    /// behind it was for the block, and is let go.
    pub(super) fn stay_in_the_list_after(&mut self, refusal: &WireRefusal) {
        self.exchange.let_go_of_the_keys_in_line();
        self.end_the_row_saying(why_it_is_not_shown(refusal));
        self.look_for_the_rows_again();
    }

    /// There is another connection, and maybe another core. Where the list is open its rows are asked for once more, and the
    /// core is to look at the disk, as when the list opened.
    pub(super) fn have_the_core_find_again(&mut self) {
        if self.is_finding() {
            self.look_for_the_rows_again();
        }
    }

    fn look_for_the_rows_again(&mut self) {
        self.put_the_rows_in_doubt();
        self.exchange.have_the_core_look();
    }

    /// What the window shows of the list while it is open.
    pub(super) fn choices_of_what_is_found(&self) -> Option<Choices> {
        let finding = self.finding()?;
        let waited = self.waited_for_the_repository();
        Some(finding.choices(self.said_over_the_prompt(), waited))
    }
}

/// The core's own text says nothing of the list, where the row is of a text that is not there any more.
pub(super) fn why_it_is_not_shown(refusal: &WireRefusal) -> String {
    let changed = matches!(
        refusal.reason.as_str(),
        "node_changed"
            | "read_again"
            | "node_gone"
            | "no_such_node"
            | "text_changed"
            | "no_such_range"
    );
    if changed {
        CHANGED_SINCE.to_string()
    } else {
        refusal.text.clone()
    }
}
