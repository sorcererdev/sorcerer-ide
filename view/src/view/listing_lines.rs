//! What the list of the document's lines has the view do: show the lines around the chosen one, move the choice, and
//! go to the line.

use crate::actions::row::Ran;
use crate::frame::Choices;
use crate::line_list::{LinesAround, Words};
use crate::prompt::Prompt;
use crate::selections::position::Position;
use crate::view::View;

impl View {
    /// Opens the list of lines. The line with the cursor is chosen, or the first one below it that is in the list.
    pub(crate) fn open_the_list_of_lines(&mut self) {
        self.drop_what_waits();
        self.search = std::mem::take(&mut self.search).begun(self.where_the_person_is());
        self.set_prompt(Some(Prompt::listing_lines()));
    }

    /// Whether the list of lines is open. The prompt's line then narrows it.
    pub(crate) fn lists_the_lines(&self) -> bool {
        self.words_typed().is_some()
    }

    /// Chooses the line that `another` gives by its number, in the list as it is now.
    pub(crate) fn choose_the_line(&mut self, another: fn(&LinesAround) -> Option<usize>) {
        let number = self.lines_around().as_ref().and_then(another);
        let place = number.and_then(|number| {
            let line = self.text().line(number)?;
            Some(line.at(line.edge()))
        });
        if let Some(place) = place {
            self.search = std::mem::take(&mut self.search).with_the_line_chosen(place);
        }
    }

    /// Closes the list and has the heads go to the chosen line, at the first word that was typed. With no line in
    /// the list nothing is done, and it stays open.
    pub(crate) fn go_to_the_chosen_line(&mut self) -> Ran {
        let place = self.place_on_the_chosen_line();
        let (Some(place), Some(came_from)) = (place, self.search.came_from().cloned()) else {
            return Ran::GoesOn;
        };
        self.set_prompt(None);
        self.search = std::mem::take(&mut self.search).given_up();
        self.go_back_to(&came_from);
        self.selections = self.selections.with_heads_where(
            |_| Some(place),
            &self.settings_in_force(),
            &self.text(),
        );
        self.show_the_head();
        Ran::GoesOnFromAMatch
    }

    fn place_on_the_chosen_line(&self) -> Option<Position> {
        let line = self.text().line(self.lines_around()?.chosen()?)?;
        self.words_typed()?.place_on(&line)
    }

    /// What the window shows of the list of lines while it is open.
    pub(super) fn choices_of_lines(&self) -> Option<Choices> {
        let lines = self.lines_around()?;
        Some(lines.choices(&self.text(), self.blocks()))
    }

    /// The lines around the chosen one in the text as it is now, or `None` while the list is not open.
    fn lines_around(&self) -> Option<LinesAround> {
        let words = self.words_typed()?;
        let from = self.search.chosen_line().or(self.first_head());
        Some(LinesAround::of(&words, &self.text(), from))
    }

    fn words_typed(&self) -> Option<Words> {
        self.prompt()?.words_of_a_line().map(Words::of)
    }
}
