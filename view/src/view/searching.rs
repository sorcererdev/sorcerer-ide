//! What a search has the view do: mark the matches, go to them, and go back to where it was begun.

use crate::actions::action::Target;
use crate::actions::row::Ran;
use crate::prompt::Prompt;
use crate::searching::{CameFrom, Search};
use crate::selections::matches::Sought;
use crate::selections::selection_set::SelectionSet;
use crate::view::View;

/// Shown where the text that is looked for is not in the document.
const NO_MATCH: &str = "no match";

impl View {
    /// Opens the prompt for a text to look for. Nothing is marked until some of it is typed.
    pub(crate) fn begin_a_search(&mut self) {
        self.drop_what_waits();
        self.search = std::mem::take(&mut self.search).begun(self.where_the_person_is());
        self.set_prompt(Some(Prompt::searching()));
        self.mark_the_matches();
    }

    /// Whether some text was looked for before, for `move next_match` to go on with.
    pub(crate) fn has_searched(&self) -> bool {
        self.search.text().is_some()
    }

    /// Whether the matches of the last text are marked, or would be if there were any.
    pub(crate) fn marks_the_matches(&self) -> bool {
        self.search.marked_text().is_some()
    }

    /// Takes the marks away. The text is remembered.
    pub(crate) fn hide_the_matches(&mut self) {
        self.search = std::mem::take(&mut self.search).without_marks();
        self.mark_the_matches();
    }

    /// Has the marks, the cursor and the window follow the prompt, whose line has changed or which has closed. A
    /// search that is given up leaves all three as they were when it was begun.
    pub(crate) fn follow_the_line_of_the_search(&mut self) {
        let Some(came_from) = self.search.came_from().cloned() else {
            return;
        };
        if self.lists_the_lines() {
            return;
        }
        if !self.is_searching() {
            self.search = std::mem::take(&mut self.search).given_up();
        }
        self.mark_the_matches();
        self.go_back_to(&came_from);
        if self.is_searching() {
            self.go_to_the_match_from(&came_from);
        }
    }

    /// Closes the prompt and stays at the first match, whose text is looked for from now on. For an empty line that
    /// is the text looked for before. Where there is none the search is given up.
    pub(crate) fn accept_the_search(&mut self) -> Ran {
        let typed = self.prompt().map_or("", Prompt::line);
        let text = Some(typed).filter(|line| !line.is_empty());
        let text = text.or(self.search.text()).map(str::to_string);
        self.set_prompt(None);
        let (Some(text), Some(came_from)) = (text, self.search.came_from().cloned()) else {
            self.follow_the_line_of_the_search();
            return Ran::GoesOn;
        };
        self.search = std::mem::take(&mut self.search).accepted(text);
        self.mark_the_matches();
        self.go_back_to(&came_from);
        self.go_to_the_match_from(&came_from);
        self.say_which_match_it_is();
        Ran::GoesOnFromAMatch
    }

    /// Marks the matches again before the heads go to `target`, when that is one of them: `escape` may have taken
    /// the marks away.
    pub(super) fn mark_the_matches_for(&mut self, target: &Target) {
        if target.is_a_match() {
            self.search = std::mem::take(&mut self.search).with_marks();
            self.mark_the_matches();
        }
    }

    /// Has the status row say `3 of 17`, or that there is no match.
    pub(super) fn say_which_match_it_is(&mut self) {
        let said = self.which_match_text();
        self.give_notice(said.unwrap_or_else(|| NO_MATCH.to_string()));
    }

    fn which_match_text(&self) -> Option<String> {
        let (text, head) = (self.text(), self.first_head()?);
        let matches = text.matches();
        let number = matches.number_at(head)?;
        Some(format!("{} of {}", number + 1, matches.count()))
    }

    /// Puts the selections, while a search is typed, where they belong in a text that has changed: at the first
    /// match from where the person came. The window stays.
    pub(super) fn keep_the_search_at_its_match(&mut self) {
        if self.is_searching()
            && let Some(came_from) = self.search.came_from()
        {
            self.selections = self.at_the_match_from(came_from);
        }
    }

    /// The selections and the search as `moved` has every place in them, for a text or blocks that are others.
    pub(super) fn every_selection(
        &self,
        moved: impl Fn(&SelectionSet) -> SelectionSet,
    ) -> (SelectionSet, Search) {
        (moved(&self.selections), self.search.with_its_places(&moved))
    }

    /// Whether the prompt is open for a text to look for.
    pub(crate) fn is_searching(&self) -> bool {
        self.prompt().and_then(Prompt::text_to_find).is_some()
    }

    pub(super) fn where_the_person_is(&self) -> CameFrom {
        let seen = self.document.first_line_seen();
        CameFrom {
            selections: self.selections.clone(),
            first_line_seen: seen
                .map(|(line, _)| SelectionSet::empty_at(line))
                .unwrap_or_default(),
            rows_above_it: seen.map_or(1, |(_, rows)| rows),
        }
    }

    /// Finds the matches of the text that is to be marked now: what is typed so far, or the last one looked for.
    fn mark_the_matches(&mut self) {
        let typed = self.prompt().and_then(Prompt::text_to_find);
        let marked = typed.or(self.search.marked_text());
        let sought = marked.and_then(Sought::of);
        self.document.look_for(sought);
    }

    pub(super) fn go_back_to(&mut self, came_from: &CameFrom) {
        self.selections = came_from.selections.clone();
        if let Some(line) = came_from.first_line_seen.first() {
            self.document
                .begin_above(line.head(), came_from.rows_above_it);
        }
    }

    fn go_to_the_match_from(&mut self, came_from: &CameFrom) {
        self.selections = self.at_the_match_from(came_from);
        if self.text().matches().count() > 0 {
            self.show_the_head();
        }
    }

    /// The selections of `came_from`, each gone to the first match that is not before it. They stay where there is
    /// none.
    fn at_the_match_from(&self, came_from: &CameFrom) -> SelectionSet {
        let text = self.text();
        let matches = text.matches();
        came_from.selections.with_heads_where(
            |head| matches.at_or_after(head),
            &self.settings_in_force(),
            &text,
        )
    }
}
