//! The indents the editor gave that nobody has typed after: where they are, and when they go out again.

use sorcerer_ide::protocol::messages::{Answer, Reply};

use crate::actions::edits::{Indent, Landing, PlannedEdits, Replaced};
use crate::changes::GivenIndent;
use crate::copy::Left;
use crate::selections::position::Position;
use crate::selections::selection::Selection;
use crate::selections::selection_set::SelectionSet;
use crate::view::View;

/// Which given indents are done with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DoneWith {
    /// All of them: their change is about to close.
    All,
    /// Those on a line that no head is on.
    ThoseNoHeadIsOn,
}

impl View {
    /// The indents the open change gave that nobody has typed after.
    pub(crate) fn given_indents(&self) -> &[GivenIndent] {
        self.changes.given_indents()
    }

    pub(super) fn set_the_given_indents(&mut self, given_indents: Vec<GivenIndent>) {
        self.changes = std::mem::take(&mut self.changes).with_given_indents(given_indents);
    }

    /// Asks for those that are `done_with` to be taken out, in the open change, where their line holds
    /// nothing else. Whether anything was asked for, so that a row has to wait for it.
    ///
    /// They are given no longer, whatever the answer is, so that nothing is asked for twice.
    pub(super) fn take_out_the_indents(&mut self, done_with: DoneWith) -> bool {
        let (stay, go) = self.those_that_stay_and_go(done_with);
        self.set_the_given_indents(stay);
        let planned = self.taken_out(&go);
        if planned.edits.is_empty() {
            return false;
        }
        self.want_the_columns_after(&go);
        self.exchange
            .ask_to_take_indents_out(planned, self.changes.group());
        true
    }

    /// The given indents that stay given, and those that are `done_with`.
    fn those_that_stay_and_go(&self, done_with: DoneWith) -> (Vec<GivenIndent>, Vec<GivenIndent>) {
        let text = self.text();
        let heads = self.heads();
        let given = self.given_indents().iter().cloned();
        given.partition(|indent| match done_with {
            DoneWith::All => false,
            DoneWith::ThoseNoHeadIsOn => indent.is_on_the_line_of_any(&heads, &text),
        })
    }

    /// Has each head on a line of one of `indents` want the column after that indent, where the next
    /// character would have gone. So `j` after `o` and `escape` goes to column 2 of the line below, when
    /// `o` gave two blanks.
    fn want_the_columns_after(&mut self, indents: &[GivenIndent]) {
        let text = self.text();
        let wanting = |selection: &Selection| {
            let head = selection.head();
            let mut on_its_line = indents
                .iter()
                .filter(|indent| indent.is_on_the_line_of_any(&[head], &text));
            on_its_line.next().map_or(*selection, |indent| {
                let at_its_end = Selection::empty_at(indent.end());
                selection.with_head(head, at_its_end.column_wanted(&text))
            })
        };
        let selections: SelectionSet = self.selections().iter().map(wanting).collect();
        self.selections = selections;
    }

    /// Nothing in place of each of `indents` that is all there is of its line. Nobody lands: the
    /// selections stay on their text.
    fn taken_out(&self, indents: &[GivenIndent]) -> PlannedEdits {
        let text = self.text();
        let replaced = indents
            .iter()
            .filter(|indent| !self.document.copy().is_out_of_date(indent.block))
            .filter(|indent| indent.is_all_of_its_line(&text))
            .map(|indent| Replaced::by_nothing(indent.start(), indent.bytes.len()))
            .collect();
        PlannedEdits::of(replaced, Vec::new(), &text, self.blocks())
    }

    /// Takes the answer to that. Where their group was closed meanwhile, `planned` is asked for once more in a group of
    /// its own, as typed text is. It then takes an undo of its own, which is better than blanks that stay in the file.
    /// After any other refusal the blanks stay, and nobody is told.
    pub(super) fn take_what_became_of_the_indents(&mut self, planned: PlannedEdits, reply: &Reply) {
        match reply {
            Reply::Ok(Answer::Typed {
                group,
                made,
                changes,
            }) => {
                self.changes = std::mem::take(&mut self.changes).edited(*group);
                if self.apply(made, changes).left == Left::ToReadAgain {
                    self.exchange.read_again();
                }
            }
            Reply::Ok(_) => {}
            Reply::Refused(refusal) => self.exchange.refused_to_take_indents_out(planned, refusal),
        }
    }

    /// An edit has left a head at each of `landings`. Those that gave their line an indent have given
    /// it now. On any other line that a head is on somebody has typed, so what was given there is theirs.
    pub(super) fn take_the_indents_given_at(&mut self, landings: &[Landing]) {
        let heads = self.heads();
        let text = self.text();
        let stay = self
            .given_indents()
            .iter()
            .filter(|indent| !indent.is_on_the_line_of_any(&heads, &text))
            .cloned();
        let given_now = landings
            .iter()
            .filter(|landing| landing.indent == Indent::Given)
            .filter_map(|landing| {
                let head = landing.selection_in(&text).head();
                GivenIndent::before(head, &text)
            });
        let all = stay.chain(given_now).collect();
        self.set_the_given_indents(all);
    }

    pub(crate) fn heads(&self) -> Vec<Position> {
        self.selections().iter().map(Selection::head).collect()
    }
}
