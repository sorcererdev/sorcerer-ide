//! Operators: what a waiting one takes from a selection, and what a copy leaves behind.

use crate::actions::action::{Object, Target};
use crate::effect::Effect;
use crate::register::{Register, RegisterKind, RegisterName};
use crate::selections::objects::range_of;
use crate::selections::position::Position;
use crate::selections::selection::{Covered, Selection};
use crate::selections::selection_set::SelectionSet;
use crate::selections::targets::{Ground, covered_to};
use crate::selections::text::DocumentText;

/// The text a waiting operator takes from one selection, and where it leaves the cursor.
///
/// From byte 1034 of version A of `fixed_clock.rs`, the object `inside_word` is 1033 to 1037 with
/// the cursor at 1033. The object `line` is 1020 to 1038 with the cursor at 1034, where it was.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Taken {
    pub covered: Covered,
    pub cursor: Position,
}

impl Taken {
    /// What lies from the head of `from` to `target`, as the target reaches. The cursor is left at
    /// the head or at the target, whichever is nearer to the document's top. `None` when the target
    /// is not there, or there is nothing up to it.
    pub fn up_to(target: &Target, from: &Selection, ground: &Ground) -> Option<Taken> {
        let (reached, covered) = covered_to(target, from, ground)?;
        let (cursor, _) = ground.text.in_order(from.head(), reached);
        (!covered.is_empty()).then_some(Taken { covered, cursor })
    }

    /// The `object` at the head of `from`. The cursor is left at its start, or for `line` where it
    /// was. An empty object gives no text, and the cursor goes into it all the same: from the `f` of
    /// `f()` it is left on the `)`. Where a word becomes whole lines the cursor is left at the word's
    /// start, not the line's. `None` when there is no such object.
    pub fn over(
        object: &Object,
        from: &Selection,
        count: Option<usize>,
        text: &DocumentText,
    ) -> Option<Taken> {
        let covered = range_of(object, from.head(), count.unwrap_or(1), text)?;
        let cursor = match object {
            Object::Line => from.head(),
            Object::InsideWordOrWholeLines => {
                range_of(&Object::InsideWord, from.head(), 1, text)?.start
            }
            _ => covered.start,
        };
        Some(Taken { covered, cursor })
    }
}

/// What an operator takes from all the selections together, and the selections it leaves.
pub struct TakenFromAll {
    pub covered: Vec<Covered>,
    pub selections: SelectionSet,
}

impl TakenFromAll {
    /// What `taken` gives for each of `selections`. Each that gives something is then empty, where
    /// that leaves the cursor, and each that gives nothing stays as it is.
    pub fn by(
        selections: &SelectionSet,
        taken: impl Fn(&Selection) -> Option<Taken>,
    ) -> TakenFromAll {
        let selections = selections.as_slice();
        let taken: Vec<Option<Taken>> = selections.iter().map(taken).collect();
        TakenFromAll {
            covered: taken.iter().flatten().map(|taken| taken.covered).collect(),
            selections: selections
                .iter()
                .zip(taken)
                .map(|(selection, taken)| {
                    taken.map_or(*selection, |taken| Selection::empty_at(taken.cursor))
                })
                .collect(),
        }
    }
}

/// The register after a copy of `covered`, or `None` when that covers nothing. Each text begins a
/// line of its own below the one before, and whole lines end in a line end where the document has
/// none: line 2 of `a\nb` is `b\n`.
pub fn copied(covered: &[Covered], text: &DocumentText) -> Option<Register> {
    let texts: Vec<&str> = covered
        .iter()
        .flat_map(|covered| text.texts_between(covered.start, covered.end))
        .collect();
    let (last, above) = texts.split_last()?;
    let above: String = above.iter().map(|text| with_a_line_end(text)).collect();
    let is_lines = covered.iter().any(|covered| covered.whole_lines);
    Some(if is_lines {
        Register {
            text: above + &with_a_line_end(last),
            kind: RegisterKind::Lines,
        }
    } else {
        Register {
            text: above + last,
            kind: RegisterKind::Characters,
        }
    })
}

/// What the window must do after a copy to the register `name`: put the text on the clipboard for
/// `+`, and otherwise nothing.
pub fn effect_of_copying(name: Option<RegisterName>, copied: &Register) -> Option<Effect> {
    (name == Some(RegisterName::Clipboard)).then(|| Effect::ToClipboard(copied.text.clone()))
}

fn with_a_line_end(text: &str) -> String {
    if text.ends_with('\n') {
        text.to_string()
    } else {
        format!("{text}\n")
    }
}
