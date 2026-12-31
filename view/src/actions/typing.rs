//! The edits of the actions that type: `insert_text`, `indent`, `delete_back`, `break_line` and `open_line`.

use sorcerer_ide::kernel::note_line::belongs_to_the_line_above;

use sorcerer_ide::protocol::messages::WireBlock;

use crate::actions::action::Side;
use crate::actions::edits::{Indent, Landing, MadeOf, PlannedEdits, Replaced};
use crate::actions::last_line::as_whole_lines;
use crate::changes::GivenIndent;
use crate::keys::mapping::Covers;
use crate::selections::indentation::{Indentation, NewLine, closing_bracket_before_all};
use crate::selections::position::Position;
use crate::selections::selection::{Covered, Selection};
use crate::selections::text::{DocumentText, Line};
use crate::selections::through_the_list::where_its_line_goes_on;
use crate::view::View;

/// Where something is typed: at each of the `selections`, which cover text as `covers` says, in the
/// `text` of `blocks`. Nobody has typed after the `given_indents`.
pub(crate) struct Typing<'a> {
    selections: &'a [Selection],
    covers: Covers,
    text: DocumentText<'a>,
    blocks: &'a [WireBlock],
    given_indents: &'a [GivenIndent],
}

impl Typing<'_> {
    /// At the selections of `view`, as they and its text are now.
    pub(crate) fn in_view(view: &View) -> Typing<'_> {
        Typing {
            selections: view.selections(),
            covers: view.settings_in_force().selection,
            text: view.text(),
            blocks: view.blocks(),
            given_indents: view.given_indents(),
        }
    }

    /// `text` in place of what each selection covers, or at the head of one that covers nothing. Each
    /// is then empty, after its text.
    ///
    /// With `time` of version A of `fixed_clock.rs` selected, `now` is one edit, `now` for 1033..1037,
    /// and the head goes to 1036. Of a selection across two blocks the text goes in the first. A line end in
    /// the text becomes that of the line it goes into. In place of whole lines the text ends as they did, and the
    /// head is before a line end that is added for that.
    pub(crate) fn insert(&self, text: &str) -> PlannedEdits {
        let covered = self.selections.iter().map(|one| self.taken(one));
        let (replaced, landings): (Vec<_>, _) =
            covered.map(|covered| self.replaced(&covered, text)).unzip();
        PlannedEdits::of(replaced.concat(), landings, &self.text, self.blocks)
    }

    /// The blanks up to the next stop of the indentation, or a tab in a block that is indented by tabs, in place of
    /// what each selection covers. A person has typed them, as they have the text of [`Typing::insert`].
    pub(crate) fn indent(&self) -> PlannedEdits {
        let covered = self.selections.iter().map(|one| self.taken(one));
        let (replaced, landings): (Vec<_>, _) = covered
            .map(|covered| self.replaced(&covered, &self.up_to_the_next_stop(covered.start)))
            .unzip();
        PlannedEdits::of(replaced.concat(), landings, &self.text, self.blocks)
    }

    /// What goes in at `at` to come to the next stop.
    fn up_to_the_next_stop(&self, at: Position) -> String {
        let column = self.text.line_at(at).map(|line| line.column_of(at.byte));
        let level = self.text.level_in(at.block);
        column.zip(level).map_or(String::new(), |(column, level)| {
            level.up_to_the_next_stop(column)
        })
    }

    /// What `selection` covers, which for a cursor and nothing more is no text at its head.
    fn taken(&self, selection: &Selection) -> Covered {
        let covered = selection.covered(self.covers, &self.text);
        covered.unwrap_or(Covered::nothing_at(selection.head()))
    }

    /// `text` in place of what is `covered`, and the head behind it.
    fn replaced(&self, covered: &Covered, text: &str) -> (Vec<Replaced>, Landing) {
        let typed = self.with_the_line_ends_at(covered.start, text);
        let (covered, typed) = self.with_a_closing_bracket_in_its_place(covered, typed);
        let up_to_its_end = typed.len();
        let put_in = if covered.whole_lines && !typed.is_empty() {
            let line_end = self.text.line_end_like_that_at(covered.start);
            as_whole_lines(typed, covered.in_its_first_block(&self.text), line_end)
        } else {
            typed
        };
        let landing = Landing {
            back: put_in.len().saturating_sub(up_to_its_end),
            ..Landing::at(covered.start)
        };
        (Replaced::by_text(put_in, &covered, &self.text), landing)
    }

    /// `typed` in place of what is `covered`, but where that is a closing bracket with only blanks before it, in
    /// place of those blanks too, behind the indentation of the line that opened it.
    fn with_a_closing_bracket_in_its_place(
        &self,
        covered: &Covered,
        typed: String,
    ) -> (Covered, String) {
        let moved = self.indent_of_what_it_closes(covered, &typed);
        moved.map_or((*covered, typed.clone()), |(edge, indent)| {
            let from_the_edge = Covered {
                start: edge,
                ..*covered
            };
            (
                from_the_edge,
                indent + typed.trim_start_matches([' ', '\t']),
            )
        })
    }

    /// Where the line of what is `covered` is drawn from, and the indentation it gets with the closing bracket that
    /// `typed` begins with. `None` where it stays as it is, as it does for a text of several lines: those keep their
    /// indentations to each other.
    fn indent_of_what_it_closes(
        &self,
        covered: &Covered,
        typed: &str,
    ) -> Option<(Position, String)> {
        let is_one_line = typed.lines().count() == 1;
        let closing =
            closing_bracket_before_all(typed).filter(|_| is_one_line && !covered.whole_lines)?;
        let number = self.text.number_of_line_at(covered.start)?;
        let line = self.text.line(number)?;
        if covered.start.byte > line.first_non_blank() || self.text.is_begun_above(number) {
            return None;
        }
        let indentation = self.indentation_around(covered.start)?;
        let above = indentation.place_above(number, number).above?;
        let indent = indentation.of_the_line_that_opened(closing, above)?;
        let has_it = line.drawn_blanks_before(covered.start.byte) == indent;
        let is_in_its_place = has_it && typed.starts_with(closing);
        (!is_in_its_place).then(|| (line.at(line.edge()), indent))
    }

    fn indentation_around(&self, at: Position) -> Option<Indentation<'_>> {
        Indentation::around(at, &self.text, self.blocks)
    }

    /// `text` with each line end in it as the line of `start` ends: `a\nb` is `a\r\nb` where that is `\r\n`.
    fn with_the_line_ends_at(&self, start: Position, text: &str) -> String {
        let one_line_end = text.replace("\r\n", "\n").replace('\r', "\n");
        one_line_end.replace('\n', self.text.line_end_like_that_at(start))
    }

    /// Takes out the character before each head, or at a line's start the line end before it, `\n` or
    /// `\r\n`. In the indentation it is all from the last stop on. At a block's start there is nothing to take, and
    /// with no other head there is no edit.
    pub(crate) fn delete_back(&self) -> PlannedEdits {
        let heads = self.selections.iter().map(Selection::head);
        let (replaced, landings) = heads.map(|head| self.taken_before(head)).unzip();
        PlannedEdits::of(replaced, landings, &self.text, self.blocks)
    }

    /// Nothing in place of what goes before `head`. What that leaves of an indent that nobody typed after
    /// is still the editor's: of six blanks, four are given then where a level is four.
    fn taken_before(&self, head: Position) -> (Replaced, Landing) {
        let one_back = self.text.one_back_in_its_block(head);
        let start = self.stop_before(head).unwrap_or(one_back);
        let line = self.text.line_at(head);
        let is_given = self.indent_given_at(head).is_some();
        let left_of_an_indent = line
            .filter(|_| is_given)
            .map_or(0, |line| start.byte.saturating_sub(line.edge()));
        let landing = Landing {
            indent: Indent::of(left_of_an_indent),
            ..Landing::at(start)
        };
        (Replaced::by_nothing(start, head.byte - start.byte), landing)
    }

    /// The last stop before `head` on its line, where only blanks are before that. `None` at the left edge, behind
    /// text, and on a line that is begun in the block above.
    fn stop_before(&self, head: Position) -> Option<Position> {
        let number = self.text.number_of_line_at(head)?;
        let line = self.text.line(number)?;
        let is_in_its_indent = line.edge() < head.byte && head.byte <= line.first_non_blank();
        if !is_in_its_indent || self.text.is_begun_above(number) {
            return None;
        }
        let level = self.text.level_in(head.block)?;
        let left = level.up_to_the_stop_before(line.drawn_blanks_before(head.byte));
        Some(line.at(line.edge() + left.len()))
    }

    /// Ends the line at each head, and begins one below it with the same line end, indented as
    /// [`Indentation::of`] says. The head
    /// is after that indent.
    pub(crate) fn break_line(&self) -> PlannedEdits {
        let heads = self.selections.iter().map(Selection::head);
        let (replaced, landings) = heads.filter_map(|head| self.broken_at(head)).unzip();
        PlannedEdits::of(replaced, landings, &self.text, self.blocks)
    }

    /// What the line `head` is on becomes when it is broken there. Blanks after the head go, as the new
    /// line has its own: `  a b` broken after the `a` is `  a` and `  b`. An indent that nobody typed after
    /// goes to the new line, so `  a` with `enter` twice at its end has an empty line below it. `{}` broken in the
    /// middle is three lines, and the head is on the second.
    fn broken_at(&self, head: Position) -> Option<(Replaced, Landing)> {
        let line = self.text.line_at(head)?;
        let given = self.indent_given_at(head);
        let taken = given.map_or(head.byte..head.byte, |given| given.bytes.clone());
        let start = line.at(taken.start);
        let rest = line.at(line.past_the_blanks_at(taken.end));
        let count = rest.byte - start.byte;
        let start = if count == 0 {
            where_its_line_goes_on(start, self.blocks)
        } else {
            start
        };
        let broken_off = match given {
            Some(_) => BrokenOff::with(line.drawn_blanks_before(taken.end)),
            None => self.broken_off(head, rest)?,
        };
        let line_end = self.text.line_end_like_that_at(head);
        let BrokenOff { indent, closing } = broken_off;
        let closing_line = closing.map_or(String::new(), |closing| format!("{line_end}{closing}"));
        let replaced = Replaced {
            text: format!("{line_end}{indent}{closing_line}"),
            made_of: MadeOf::ANewLine,
            ..Replaced::by_nothing(start, count)
        };
        let landing = Landing {
            back: closing_line.len(),
            indent: Indent::of(indent.len()),
            ..Landing::at(start)
        };
        Some((replaced, landing))
    }

    /// The indentation of what is broken off a line at `head`, where the text from `rest` on goes with it. A line
    /// that is broken before its text only moves down, and keeps its own.
    fn broken_off(&self, head: Position, rest: Position) -> Option<BrokenOff> {
        let line = self.text.line_at(head)?;
        if line.has_text() && head.byte <= line.first_non_blank() {
            return Some(BrokenOff::with(line.into_drawn_indent()));
        }
        let rest = where_its_line_goes_on(rest, self.blocks);
        let behind = NewLine {
            above: Some(head),
            starts_with: self.text.line_at(rest)?.into_drawn_text_from(rest.byte),
            below: self.text.number_of_line_at(rest)? + 1,
        };
        let indentation = self.indentation_around(head)?;
        Some(if indentation.is_between_brackets(&behind) {
            let between = NewLine {
                starts_with: "",
                ..behind
            };
            BrokenOff {
                indent: indentation.of(&between),
                closing: Some(indentation.of(&behind)),
            }
        } else {
            BrokenOff::with(&indentation.of(&behind))
        })
    }

    /// The indent `head` is in or at an end of, which nobody has typed after.
    fn indent_given_at(&self, head: Position) -> Option<&GivenIndent> {
        self.given_indents.iter().find(|given| given.holds(head))
    }

    /// Makes a line on the `side` of each head's line, which holds only its indentation, with
    /// the head after it.
    pub(crate) fn open_line(&self, side: Side) -> PlannedEdits {
        let heads = self.selections.iter().map(Selection::head);
        let (replaced, landings) = heads
            .map(|head| match side {
                Side::Above => self.on_the_start_of_the_whole_line(head),
                Side::Below => head,
            })
            .filter_map(|head| self.opened_beside(head, side))
            .unzip();
        PlannedEdits::of(replaced, landings, &self.text, self.blocks)
    }

    fn opened_beside(&self, head: Position, side: Side) -> Option<(Replaced, Landing)> {
        let number = self.text.number_of_line_at(head)?;
        let line = self.text.line(number)?;
        let indentation = self.indentation_around(head)?;
        let line_end = self.text.line_end_like_that_at(head);
        let (at, text, back, indent) = match side {
            Side::Below => {
                let at = self.end_of_the_whole_line(&line);
                let indent = indentation.of(&NewLine {
                    above: Some(at),
                    starts_with: "",
                    below: self.text.number_of_line_at(at)? + 1,
                });
                (at, format!("{line_end}{indent}"), 0, indent)
            }
            Side::Above => {
                let indent = indentation.of(&indentation.place_above(number, number));
                let text = format!("{indent}{line_end}");
                (line.at(line.start()), text, line_end.len(), indent)
            }
        };
        let replaced = Replaced {
            text,
            made_of: MadeOf::ANewLine,
            ..Replaced::by_nothing(at, 0)
        };
        let landing = Landing {
            back,
            indent: Indent::of(indent.len()),
            ..Landing::at(at)
        };
        Some((replaced, landing))
    }

    /// Puts `mark` at the start of each head's line where that is blank, in place of its blanks. Below any other line, and
    /// below those that belong to it, a new line begins with it. The head is behind the mark.
    ///
    /// With `- [ ] ` on the line `a wish`, that stays as it is, and `- [ ] ` is the line below it.
    pub(crate) fn mark_a_line(&self, mark: &str) -> PlannedEdits {
        let heads = self.selections.iter().map(Selection::head);
        let (replaced, landings) = heads.filter_map(|head| self.marked_at(head, mark)).unzip();
        PlannedEdits::of(replaced, landings, &self.text, self.blocks)
    }

    fn marked_at(&self, head: Position, mark: &str) -> Option<(Replaced, Landing)> {
        let number = self.text.number_of_line_at(head)?;
        let line = self.text.line(number)?;
        let (at, count, text) = if line.has_text() {
            let last = self.text.line(self.last_that_belongs_to(number))?;
            let line_end = self.text.line_end_like_that_at(head);
            (last.at(last.end()), 0, format!("{line_end}{mark}"))
        } else {
            let blanks = line.end() - line.start();
            (line.at(line.start()), blanks, mark.to_string())
        };
        let replaced = Replaced {
            text,
            made_of: MadeOf::ANewLine,
            ..Replaced::by_nothing(at, count)
        };
        Some((replaced, Landing::at(at)))
    }

    /// The last of the lines that belong to line `number` of the notes, or that line itself.
    fn last_that_belongs_to(&self, number: usize) -> usize {
        let below = (number + 1..).take_while(|below| {
            let line = self.text.line(*below);
            line.is_some_and(|line| belongs_to_the_line_above(self.text_of_the_line(&line)))
        });
        below.last().unwrap_or(number)
    }

    /// All of `line`, but its line end.
    fn text_of_the_line(&self, line: &Line) -> &str {
        let number = line.at(line.start()).block;
        let block = self.blocks.iter().find(|block| block.number == number);
        block.map_or("", |block| &block.text[line.start()..line.end()])
    }

    /// Where `line` ends, which is in the block below where that goes on with it.
    fn end_of_the_whole_line(&self, line: &Line) -> Position {
        let end = where_its_line_goes_on(line.at(line.end()), self.blocks);
        let goes_on = self.text.line_at(end);
        goes_on.map_or(end, |line| line.at(line.end()))
    }

    /// The end of the block above, where that has begun the line of `head`, and else `head`.
    fn on_the_start_of_the_whole_line(&self, head: Position) -> Position {
        let number = self.text.number_of_line_at(head);
        let begun_above = number.filter(|number| self.text.is_begun_above(*number));
        let above = begun_above.and_then(|number| self.text.line(number.checked_sub(1)?));
        above.map_or(head, |line| {
            self.on_the_start_of_the_whole_line(line.at(line.end()))
        })
    }
}

/// What the lines begin with that are broken off another.
struct BrokenOff {
    /// The indentation of the line that a person types on next.
    indent: String,
    /// That of the closing bracket's line below it, where that gets one of its own.
    closing: Option<String>,
}

impl BrokenOff {
    /// One line with this `indent`.
    fn with(indent: &str) -> BrokenOff {
        BrokenOff {
            indent: indent.to_string(),
            closing: None,
        }
    }
}
