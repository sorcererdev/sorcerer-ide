//! The edits of the actions that type: `insert_text`, `delete_back`, `break_line` and `open_line`.

use sorcerer_ide::protocol::messages::WireBlock;

use crate::actions::action::Side;
use crate::actions::edits::{Indent, Landing, MadeOf, PlannedEdits, Replaced};
use crate::actions::last_line::as_whole_lines;
use crate::changes::GivenIndent;
use crate::keys::mapping::Covers;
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

    /// What `selection` covers, which for a cursor and nothing more is no text at its head.
    fn taken(&self, selection: &Selection) -> Covered {
        let covered = selection.covered(self.covers, &self.text);
        covered.unwrap_or(Covered::nothing_at(selection.head()))
    }

    /// `text` in place of what is `covered`, and the head behind it.
    fn replaced(&self, covered: &Covered, text: &str) -> (Vec<Replaced>, Landing) {
        let typed = self.with_the_line_ends_at(covered.start, text);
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
        (Replaced::by_text(put_in, covered, &self.text), landing)
    }

    /// `text` with each line end in it as the line of `start` ends: `a\nb` is `a\r\nb` where that is `\r\n`.
    fn with_the_line_ends_at(&self, start: Position, text: &str) -> String {
        let one_line_end = text.replace("\r\n", "\n").replace('\r', "\n");
        one_line_end.replace('\n', self.text.line_end_like_that_at(start))
    }

    /// Takes out the character before each head, or at a line's start the line end before it, `\n` or
    /// `\r\n`. At a block's start there is nothing to take, and with no other head there is no edit.
    pub(crate) fn delete_back(&self) -> PlannedEdits {
        let heads = self.selections.iter().map(Selection::head);
        let (replaced, landings) = heads.map(|head| self.taken_before(head)).unzip();
        PlannedEdits::of(replaced, landings, &self.text, self.blocks)
    }

    /// Nothing in place of what goes before `head`. What that leaves of an indent that nobody typed after
    /// is still the editor's: of four blanks, three are given then.
    fn taken_before(&self, head: Position) -> (Replaced, Landing) {
        let start = self.text.one_back_in_its_block(head);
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

    /// Ends the line at each head, and begins one below it with the same indent and line end. The head
    /// is after that indent.
    pub(crate) fn break_line(&self) -> PlannedEdits {
        let heads = self.selections.iter().map(Selection::head);
        let (replaced, landings) = heads.filter_map(|head| self.broken_at(head)).unzip();
        PlannedEdits::of(replaced, landings, &self.text, self.blocks)
    }

    /// What the line `head` is on becomes when it is broken there. Blanks after the head go, as the new
    /// line has its own: `  a b` broken after the `a` is `  a` and `  b`. An indent that nobody typed after
    /// goes to the new line, so `  a` with `enter` twice at its end has an empty line below it.
    fn broken_at(&self, head: Position) -> Option<(Replaced, Landing)> {
        let line = self.text.line_at(head)?;
        let given = self.indent_given_at(head);
        let taken = given.map_or(head.byte..head.byte, |given| given.bytes.clone());
        let start = line.at(taken.start);
        let count = line.past_the_blanks_at(taken.end) - start.byte;
        let start = if count == 0 {
            where_its_line_goes_on(start, self.blocks)
        } else {
            start
        };
        let indent = line.drawn_blanks_before(taken.end);
        let replaced = Replaced {
            text: format!("{}{indent}", self.text.line_end_like_that_at(head)),
            made_of: MadeOf::ANewLine,
            ..Replaced::by_nothing(start, count)
        };
        let landing = Landing {
            indent: Indent::of(indent.len()),
            ..Landing::at(start)
        };
        Some((replaced, landing))
    }

    /// The indent `head` is in or at an end of, which nobody has typed after.
    fn indent_given_at(&self, head: Position) -> Option<&GivenIndent> {
        self.given_indents.iter().find(|given| given.holds(head))
    }

    /// Makes a line on the `side` of each head's line, which holds only the indent of that line, with
    /// the head after it.
    pub(crate) fn open_line(&self, side: Side) -> PlannedEdits {
        let heads = self.selections.iter().map(Selection::head);
        let (replaced, landings) = heads
            .filter_map(|head| self.opened_beside(head, side))
            .unzip();
        PlannedEdits::of(replaced, landings, &self.text, self.blocks)
    }

    fn opened_beside(&self, head: Position, side: Side) -> Option<(Replaced, Landing)> {
        let line = self.text.line_at(head)?;
        let indent = line.drawn_blanks_before(line.end());
        let line_end = self.text.line_end_like_that_at(head);
        let (at, text, back) = match side {
            Side::Below => (
                self.end_of_the_whole_line(&line),
                format!("{line_end}{indent}"),
                0,
            ),
            Side::Above => (
                line.at(line.start()),
                format!("{indent}{line_end}"),
                line_end.len(),
            ),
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

    /// Where `line` ends, which is in the block below where that goes on with it.
    fn end_of_the_whole_line(&self, line: &Line) -> Position {
        let end = where_its_line_goes_on(line.at(line.end()), self.blocks);
        let goes_on = self.text.line_at(end);
        goes_on.map_or(end, |line| line.at(line.end()))
    }
}
