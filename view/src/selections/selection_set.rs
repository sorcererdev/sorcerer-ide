//! The selections of a document, as one value that every action changes together.

use crate::actions::action::{End, Object, Target};
use crate::keys::mapping::Covers;
use crate::keys::settings_in_force::InForce;
use crate::selections::objects::range_of;
use crate::selections::position::Position;
use crate::selections::selection::{Covered, Selection};
use crate::selections::targets::{Ground, gone_to, left_as_set};
use crate::selections::text::DocumentText;
use crate::selections::through_the_list::{ThroughTheList, on_the_line_it_is_in};
use sorcerer_ide::protocol::messages::{WireBlock, WireBlockChange};

/// The selections there are, of which the first has the cursor that is drawn. There is none until
/// the document shows text.
///
/// Every change gives a new set: `collapsed` of one selection from 1028 to 1031 at `End::Start` is
/// one empty selection at 1028.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SelectionSet(Vec<Selection>);

impl FromIterator<Selection> for SelectionSet {
    fn from_iter<S: IntoIterator<Item = Selection>>(selections: S) -> SelectionSet {
        SelectionSet(selections.into_iter().collect())
    }
}

impl SelectionSet {
    /// The one empty selection at `position`.
    pub(crate) fn empty_at(position: Position) -> SelectionSet {
        SelectionSet(vec![Selection::empty_at(position)])
    }

    pub fn as_slice(&self) -> &[Selection] {
        &self.0
    }

    /// The selection whose cursor is drawn.
    pub fn first(&self) -> Option<&Selection> {
        self.0.first()
    }

    /// Whether each of them is a cursor and nothing more.
    pub(crate) fn are_all_empty(&self) -> bool {
        self.0.iter().all(Selection::is_empty)
    }

    /// What each selection covers under the setting `covers`.
    pub(crate) fn covered(&self, covers: Covers, text: &DocumentText) -> Vec<Covered> {
        self.0
            .iter()
            .filter_map(|selection| selection.covered(covers, text))
            .collect()
    }

    /// Each on the text it was on, once somebody else has made `changes`, which left `text`.
    pub(crate) fn followed(
        &self,
        changes: &[WireBlockChange],
        text: &DocumentText,
    ) -> SelectionSet {
        self.each(|selection| selection.followed(changes, text))
    }

    /// Each with its ends where `through` has them, now that the blocks are others. Two that come to one place
    /// are one from then on.
    pub(crate) fn carried(&self, through: &ThroughTheList) -> SelectionSet {
        let carried = self.0.iter().filter_map(|one| one.carried(through));
        carried.collect::<SelectionSet>().without_repeats()
    }

    /// Those that `text`, which has changed, still has a place for. When none is left there is one,
    /// empty, at the start of the first block that shows its text, or none where no block does.
    pub(crate) fn kept_in(&self, text: &DocumentText) -> SelectionSet {
        let kept: Vec<Selection> = self
            .0
            .iter()
            .filter_map(|selection| selection.kept_in(text))
            .collect();
        if kept.is_empty() {
            let start = text.first_position();
            start.map(Selection::empty_at).into_iter().collect()
        } else {
            SelectionSet(kept)
        }
    }

    /// Those whose head is in a block that `is_the_same` in a document read from another connection. An
    /// anchor in one that is not goes to its head.
    pub(crate) fn in_blocks(&self, is_the_same: impl Fn(u64) -> bool) -> SelectionSet {
        let with_a_head = self.0.iter().filter(|one| is_the_same(one.head().block));
        with_a_head
            .map(|one| {
                if is_the_same(one.anchor().block) {
                    *one
                } else {
                    one.with_its_anchor_at_the_head()
                }
            })
            .collect()
    }

    /// Each cursor where it is, or at its line's end when it is behind that: what is typed goes in where
    /// it is drawn.
    pub(crate) fn not_past_their_line_ends(&self, text: &DocumentText) -> SelectionSet {
        self.each(|selection| {
            if selection.is_empty() {
                selection.not_past_its_line_end(text)
            } else {
                *selection
            }
        })
    }

    /// Each cursor on the line that it is in: from a block that has only the end of that line to the one above, as
    /// [`on_the_line_it_is_in`] says. A selection that covers something stays.
    pub(crate) fn on_the_lines_they_are_in(
        &self,
        blocks: &[WireBlock],
        text: &DocumentText,
    ) -> SelectionSet {
        self.each(|selection| {
            let its_place = on_the_line_it_is_in(selection.head(), blocks);
            if selection.is_empty() && its_place != selection.head() {
                Selection::empty_at(text.not_before_the_edge(its_place))
            } else {
                *selection
            }
        })
    }

    /// One for each place: of those that are the same, the first. Two cursors at 1037 would type every
    /// character twice there.
    pub fn without_repeats(&self) -> SelectionSet {
        let apart = self.0.iter().enumerate().filter(|(index, selection)| {
            let before = &self.0[..*index];
            !before.iter().any(|one| one.is_at_the_place_of(selection))
        });
        apart.map(|(_, selection)| *selection).collect()
    }

    /// Each with its head gone to `target`, as [`gone_to`] says.
    pub(crate) fn moved(
        &self,
        target: &Target,
        ground: &Ground,
        settings: &InForce,
    ) -> SelectionSet {
        self.each(|selection| gone_to(target, selection, ground, settings))
    }

    /// Each with its head where `place` has it for the head it had, as a move there. One for which there is no such
    /// place stays.
    pub(crate) fn with_heads_where(
        &self,
        place: impl Fn(Position) -> Option<Position>,
        settings: &InForce,
        text: &DocumentText,
    ) -> SelectionSet {
        self.each(|selection| match place(selection.head()) {
            Some(place) => left_as_set(selection.with_head(place, None), settings, text),
            None => *selection,
        })
    }

    /// Each with its anchor where it was and its head at `position`.
    pub(crate) fn extended_to(&self, position: Position) -> SelectionSet {
        self.each(|selection| selection.with_head(position, None))
    }

    /// Each where it is, with its head wanting the column it is at and none it wanted before.
    pub(crate) fn wanting_the_columns_they_are_at(&self) -> SelectionSet {
        self.each(|selection| selection.with_head(selection.head(), None))
    }

    /// Each where it is, now that the lines are broken into other rows: a column that was wanted was one of a row that
    /// is gone. The end of the line is still that.
    pub(crate) fn wanting_no_column_of_before(&self) -> SelectionSet {
        self.each(Selection::wanting_no_column_of_before)
    }

    /// Each made to cover the `object` at its head, `count` being the count typed before it. One
    /// with no such object, or with one that covers nothing, as the inside of `()`, stays as it is.
    pub(crate) fn selecting(
        &self,
        object: &Object,
        count: Option<usize>,
        covers: Covers,
        text: &DocumentText,
    ) -> SelectionSet {
        self.each(|selection| {
            selection_over(object, selection, count, covers, text).unwrap_or(*selection)
        })
    }

    /// Whether some selection has an `object` at its head that it can cover: one that is not
    /// empty.
    pub(crate) fn have_an_object_to_cover(
        &self,
        object: &Object,
        count: Option<usize>,
        covers: Covers,
        text: &DocumentText,
    ) -> bool {
        self.0
            .iter()
            .any(|selection| selection_over(object, selection, count, covers, text).is_some())
    }

    /// Whether some selection has an `object` at its head, empty or not.
    pub(crate) fn have_an_object(
        &self,
        object: &Object,
        count: Option<usize>,
        text: &DocumentText,
    ) -> bool {
        let has_one = |selection: &Selection| {
            range_of(object, selection.head(), count.unwrap_or(1), text).is_some()
        };
        self.0.iter().any(has_one)
    }

    /// Each empty, at the end of it that `end` names.
    pub(crate) fn collapsed(&self, end: End, text: &DocumentText) -> SelectionSet {
        self.each(|selection| selection.collapsed_to(end, text))
    }

    /// Each with its head where `settings` let it rest.
    pub(crate) fn rested(&self, settings: &InForce, text: &DocumentText) -> SelectionSet {
        self.each(|selection| selection.rested(settings, text))
    }

    fn each(&self, changed: impl Fn(&Selection) -> Selection) -> SelectionSet {
        self.0.iter().map(changed).collect()
    }
}

/// The selection that covers the `object` at the head of `selection` under `covers`. `None` when
/// there is no such object or it is empty.
fn selection_over(
    object: &Object,
    selection: &Selection,
    count: Option<usize>,
    covers: Covers,
    text: &DocumentText,
) -> Option<Selection> {
    let covered = range_of(object, selection.head(), count.unwrap_or(1), text)?;
    Selection::covering(covered, covers, text)
}
