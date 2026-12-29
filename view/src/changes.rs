//! What is one change: the edits that are undone together, the actions that are repeated together, and
//! the indents that go out with it when nobody types after them.

use std::ops::Range;

use sorcerer_ide::protocol::messages::WireBlockChange;

use crate::actions::action::Action;
use crate::keys::mapping::Typed;
use crate::selections::following::{TextAtThePlace, position_after};
use crate::selections::position::Position;
use crate::selections::text::DocumentText;
use crate::selections::through_the_list::ThroughTheList;

/// The change that is open, if one is.
///
/// A change opens with its first edit, or when a person begins to type. While characters go into the
/// text it stays open, so all that is typed from `i` to `escape` is one: with `n o w` typed, one undo
/// takes the three letters back. It closes when a row of actions ends and characters no longer go into
/// the text, and also after a row that moves a head and edits nothing, such as a click
/// in the middle of typing.
///
/// So `i` and then `escape`, with nothing typed between, is no change: it is forgotten.
///
/// The actions that ran in a change are kept in order, and are what `repeat` runs once it is closed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Changes {
    open: Option<OpenChange>,
    /// Those that the change gave. There are none once it is closed. A `c c` on a line of blanks gives
    /// one with no edit, so there can be one before a change has made an edit.
    given_indents: Vec<GivenIndent>,
    /// The last change that closed and can be made again.
    recorded: Option<Record>,
}

/// A change that more may join: a person types, or the row that began it still runs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct OpenChange {
    /// The core's number for what is undone together. `None` until the first edit is made: after `i`
    /// a person types, and nothing has changed yet.
    group: Option<u64>,
    recording: Recording,
}

/// Blanks the editor put at the start of a line, while nobody has typed after them.
///
/// After `enter` at the end of `  a` they are the bytes 4 to 6, the two blanks of the line below. There
/// is at least one.
///
/// They are all the blanks up to there that the line has in the file. How many of them are drawn is not said here,
/// as what the block hides may change when others edit it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct GivenIndent {
    pub block: u64,
    pub bytes: Range<usize>,
}

/// What a row did, as far as a change needs to know.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RowDone {
    /// Whether the core made an edit for it.
    pub edited: bool,
    /// Whether an action ran that is there to move a head, wherever that left it.
    pub moved_a_head: bool,
    /// Whether one of those was to go to the pointer.
    pub went_to_the_pointer: bool,
    /// Whether it ran the recorded change again.
    pub repeated: bool,
    /// Where a typed character went before the row, and where it goes after it.
    pub typed_before: Typed,
    pub typed_after: Typed,
}

/// A change as `repeat` runs it: never keys.
///
/// After `c w n o w escape` on `time` it is `operator change`, `move end_of_the_run_or_next_word_start`,
/// `set mode insert`, `insert_text now`, `move left` and `set mode normal`, with no count.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Record {
    pub actions: Vec<Action>,
    /// The count that waited when the change's first edit was asked for.
    pub count: Option<usize>,
}

/// What has run of a change so far, or of a row: the record it may come to be.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Recording {
    actions: Vec<Action>,
    /// `None` until one of them is there to edit.
    first_edit: Option<FirstEdit>,
}

/// How the first edit of a change was asked for: what waited then, and what it was to act on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct FirstEdit {
    pub count: Option<usize>,
    pub on: EditOn,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EditOn {
    /// The cursor, or what the row itself had selected: that can be done again anywhere.
    TheCursor,
    /// What was selected before the row began.
    AnEarlierSelection,
}

impl Changes {
    /// The group the next edit names; `None` asks for a new one.
    pub(crate) fn group(&self) -> Option<u64> {
        self.open.as_ref().and_then(|change| change.group)
    }

    /// The core has made an edit in `group`. That is another group than the open change had when a key
    /// in another window closed that one: the change goes on in the new one.
    pub(crate) fn edited(self, group: u64) -> Changes {
        Changes {
            open: Some(OpenChange {
                group: Some(group),
                ..self.open.unwrap_or_default()
            }),
            ..self
        }
    }

    /// `row` has ended. The change stays open where a person goes on typing.
    pub(crate) fn after_a_row(self, row: &RowDone, ran: Recording) -> Changes {
        if row.repeated {
            return self.closed_unrecorded();
        }
        let changes = if row.is_part_of_a_change(self.open.is_some()) {
            self.with_what_ran(ran)
        } else {
            self
        };
        if row.closes_the_change() {
            changes.closed()
        } else {
            changes
        }
    }

    /// No change is open: the next edit begins one.
    pub(crate) fn closed(self) -> Changes {
        let closed = self.open.and_then(OpenChange::into_record);
        Changes {
            recorded: closed.or(self.recorded),
            ..Changes::default()
        }
    }

    /// The last change that was recorded, for `repeat`.
    pub(crate) fn recorded(&self) -> Option<&Record> {
        self.recorded.as_ref()
    }

    /// No change is open, and what is recorded is what was: the change was a repeat.
    fn closed_unrecorded(self) -> Changes {
        Changes {
            recorded: self.recorded,
            ..Changes::default()
        }
    }

    /// With `ran` at the end of the open change, or as the beginning of one.
    fn with_what_ran(self, ran: Recording) -> Changes {
        let change = self.open.unwrap_or_default();
        Changes {
            open: Some(OpenChange {
                recording: change.recording.followed_by(ran),
                ..change
            }),
            ..self
        }
    }

    /// The indents the change gave that nobody has typed after.
    pub(crate) fn given_indents(&self) -> &[GivenIndent] {
        &self.given_indents
    }

    pub(crate) fn with_given_indents(self, given_indents: Vec<GivenIndent>) -> Changes {
        Changes {
            given_indents,
            ..self
        }
    }

    /// The same once `changes` are made to the text, whoever made them: each given indent is where its
    /// blanks are then.
    pub(crate) fn followed(self, changes: &[WireBlockChange]) -> Changes {
        let followed = self
            .given_indents
            .iter()
            .filter_map(|indent| indent.followed(changes))
            .collect();
        self.with_given_indents(followed)
    }

    /// The same once the blocks are others: the given indents are where `through` has them, and the rest is as
    /// it was.
    pub(crate) fn carried(self, through: &ThroughTheList) -> Changes {
        let given = self.given_indents.iter();
        let carried = given.filter_map(|indent| indent.carried(through)).collect();
        self.with_given_indents(carried)
    }
}

impl OpenChange {
    /// The record of the change, now that nothing more joins it. `None` when no edit was made.
    fn into_record(self) -> Option<Record> {
        self.group?;
        self.recording.into_record()
    }
}

impl RowDone {
    /// Whether the open change, if there is one, closes after the row.
    pub(crate) fn closes_the_change(&self) -> bool {
        self.typed_after != Typed::IntoTheText || self.is_a_move_while_typing() || self.repeated
    }

    fn is_a_move_while_typing(&self) -> bool {
        let still_types = [self.typed_before, self.typed_after] == [Typed::IntoTheText; 2];
        still_types && self.moved_a_head && !self.edited
    }

    /// Whether what the row ran is part of a change: it edited, or it has a person type now, or it ran
    /// while a change `is_open`. A move that closes the change is no part of it, nor is a drag that
    /// ends typing: a repeat has no pointer.
    fn is_part_of_a_change(&self, is_open: bool) -> bool {
        let only_moved = self.is_a_move_while_typing() || self.went_to_the_pointer;
        self.edited || (!only_moved && (is_open || self.has_a_person_type()))
    }

    fn has_a_person_type(&self) -> bool {
        self.typed_before != Typed::IntoTheText && self.typed_after == Typed::IntoTheText
    }
}

impl Recording {
    /// That of `actions` that make no edit.
    pub(crate) fn of(actions: Vec<Action>) -> Recording {
        Recording {
            actions,
            first_edit: None,
        }
    }

    /// The same, with `edit` made by its actions.
    pub(crate) fn with_the_edit(self, edit: FirstEdit) -> Recording {
        Recording {
            first_edit: Some(edit),
            ..self
        }
    }

    /// Whether one of its actions is there to edit.
    pub(crate) fn has_an_edit(&self) -> bool {
        self.first_edit.is_some()
    }

    /// This one and then `later`: `insert_text n` and then `insert_text o` is `insert_text no`.
    pub(crate) fn followed_by(self, later: Recording) -> Recording {
        Recording {
            actions: later.actions.into_iter().fold(self.actions, joined),
            first_edit: self.first_edit.or(later.first_edit),
        }
    }

    /// The record of a change that made an edit. `None` where the first was on a selection that a person
    /// had made: the record would have nothing to say what to select.
    fn into_record(self) -> Option<Record> {
        let first = self.first_edit?;
        (first.on == EditOn::TheCursor).then_some(Record {
            actions: self.actions,
            count: first.count,
        })
    }
}

/// `actions` and then `next`. Typed text joins the text typed just before it, and `delete_back` takes the
/// last character of that away. With no such text it is an action like any other.
///
/// Text of one character stays, with the `delete_back` after it, until more is typed: after `o x backspace`
/// the indent of the new line is the person's, which it is not after `o` alone.
fn joined(mut actions: Vec<Action>, next: Action) -> Vec<Action> {
    match (actions.as_mut_slice(), next) {
        ([.., Action::InsertText(Some(typed))], Action::InsertText(Some(more))) => {
            typed.push_str(&more);
        }
        (
            [.., Action::InsertText(Some(typed)), Action::DeleteBack],
            Action::InsertText(Some(more)),
        ) if is_one_character(typed) && !may_be_in_the_indentation(typed) => {
            *typed = more;
            actions.pop();
        }
        ([.., Action::InsertText(Some(typed))], Action::DeleteBack)
            if !is_one_character(typed) && !may_be_in_the_indentation(typed) =>
        {
            typed.truncate(without_its_last_character(typed).len());
        }
        (_, next) => actions.push(next),
    }
    actions
}

/// Whether `delete_back` may do something else behind `typed` than take its last character away: blanks at a line's
/// start go by the level, and a closing bracket there may have moved its line. Both depend on the place.
fn may_be_in_the_indentation(typed: &str) -> bool {
    let on_its_line = typed.rsplit('\n').next().unwrap_or_default();
    let mut behind_the_blanks = on_its_line.trim_start_matches([' ', '\t']).chars();
    match (behind_the_blanks.next(), behind_the_blanks.next()) {
        (None, _) => !on_its_line.is_empty(),
        (Some(only), None) => matches!(only, ')' | ']' | '}'),
        _ => false,
    }
}

/// `text` as `delete_back` leaves it: `\r\n` goes as one.
fn without_its_last_character(text: &str) -> &str {
    let mut characters = text.chars();
    characters.next_back();
    text.strip_suffix("\r\n").unwrap_or(characters.as_str())
}

fn is_one_character(text: &str) -> bool {
    without_its_last_character(text).is_empty()
}

impl GivenIndent {
    /// What is before `head` on its line in `text`, given as the indent of that. `None` where nothing is there,
    /// and where something else than blanks is among it: the text is then another than the one it was given in.
    pub(crate) fn before(head: Position, text: &DocumentText) -> Option<GivenIndent> {
        let line = text.line_at(head)?;
        let is_there = line.start() < head.byte && head.byte <= line.first_non_blank();
        is_there.then(|| GivenIndent {
            block: head.block,
            bytes: line.start()..head.byte,
        })
    }

    pub(crate) fn start(&self) -> Position {
        Position {
            block: self.block,
            byte: self.bytes.start,
        }
    }

    pub(crate) fn end(&self) -> Position {
        Position {
            block: self.block,
            byte: self.bytes.end,
        }
    }

    /// The same once `changes` are made. Text put at either end of it goes outside. `None` when a change
    /// put something in it or took some of it out: it is then no longer what the editor gave.
    fn followed(&self, changes: &[WireBlockChange]) -> Option<GivenIndent> {
        let start = position_after(self.start(), changes, TextAtThePlace::GoesBeforeIt);
        let end = position_after(self.end(), changes, TextAtThePlace::GoesAfterIt);
        let is_whole = start.byte + self.bytes.len() == end.byte;
        is_whole.then_some(GivenIndent {
            block: self.block,
            bytes: start.byte..end.byte,
        })
    }

    /// The same once the blocks are others. `None` when its blanks are not known to be there still, on one line
    /// of one block.
    fn carried(&self, through: &ThroughTheList) -> Option<GivenIndent> {
        let (start, end) = through.stretch(self.start(), self.end())?;
        (start.block == end.block).then_some(GivenIndent {
            block: start.block,
            bytes: start.byte..end.byte,
        })
    }

    /// Whether `position` is in it or at one of its ends.
    pub(crate) fn holds(&self, position: Position) -> bool {
        self.block == position.block && (self.bytes.start..=self.bytes.end).contains(&position.byte)
    }

    /// Whether one of `positions` is on its line in `text`.
    pub(crate) fn is_on_the_line_of_any(
        &self,
        positions: &[Position],
        text: &DocumentText,
    ) -> bool {
        text.number_of_line_at(self.start()).is_some_and(|line| {
            let mut lines = positions.iter().map(|at| text.number_of_line_at(*at));
            lines.any(|other| other == Some(line))
        })
    }

    /// Whether its line in `text` holds these blanks and nothing else.
    pub(crate) fn is_all_of_its_line(&self, text: &DocumentText) -> bool {
        text.line_at(self.start())
            .is_some_and(|line| line.bytes() == self.bytes && line.first_non_blank() == line.end())
    }
}
