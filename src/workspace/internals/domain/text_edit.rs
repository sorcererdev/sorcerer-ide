//! Typed edits: each a range of bytes as its author saw it, and the one change that several of them
//! make to a file as it is now.

use std::ops::Range;
use std::sync::Arc;

use crate::kernel::edit::{Change, Edit};
use crate::kernel::hex_start::HexStart;
use crate::kernel::text::Text;

use super::changes::{ChangeNumber, KeptChange};
use super::file_path::FilePath;
use super::open_file::{KnownVersion, OpenFile};
use super::refusal::Refusal;

/// One exact edit of a file: `text` in place of the bytes `range`, as they stood in `version`.
///
/// `(` typed after `time` in version A of `src/platform/adapters/fixed_clock.rs` has the version
/// `5613ed51`, the empty range `1037..1037` (a point) and the text `(`. A delete has an empty text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextEdit {
    pub file: FilePath,
    pub version: HexStart,
    /// The number of the last change that the author's text held. It says which time is meant when the
    /// file had `version` more than once; `None` is the latest time.
    pub last_change: Option<ChangeNumber>,
    pub range: Range<usize>,
    pub text: String,
}

/// Where typed edits land in a file as it is now.
pub struct Landed {
    /// The one change they make to the text now.
    pub change: Change,
    /// The changes made since the version they were measured in, oldest first. They were followed
    /// through each of these.
    pub since: Vec<Arc<KeptChange>>,
    /// Which edit each edit of `change` is, counted from 0 in the order they were sent. The edits of
    /// a change are in the order of their places: `1`, `0` for an edit at 20 sent before one at 10.
    pub order: Vec<usize>,
}

/// Where `edits`, all of the file at `path`, land in `file`.
///
/// 1. Find the version they name (see `OpenFile::known_version`). They all name one, and it is
///    still known, or they are refused as `TextChanged`.
/// 2. Check each range in the text of that version. One past its end, or that splits a character,
///    is refused as `NoSuchRange`.
/// 3. Follow each range through the changes since. One that a change touched is refused as
///    `TextChanged`.
/// 4. Put them in the order of their places. Two that share a byte are refused as `EditsOverlap`,
///    and so is a point strictly inside what another takes out.
///
/// `(` measured at 1,037 in version A, after another author renamed the parameter of `at` from
/// `time` to `instant`, lands 12 bytes further on, still after `self.time`.
pub fn land(file: &OpenFile, path: &FilePath, edits: &[&TextEdit]) -> Result<Landed, Refusal> {
    let text_changed = || Refusal::TextChanged { file: path.clone() };
    let measured_in = version_named_by_all(file, edits).ok_or_else(text_changed)?;
    if !edits.iter().all(|edit| has(&measured_in.text, &edit.range)) {
        return Err(Refusal::NoSuchRange { file: path.clone() });
    }
    let since = measured_in.since;
    let placed: Option<Vec<Placed>> = edits
        .iter()
        .enumerate()
        .map(|(sent, edit)| Placed::followed(edit, sent, &since))
        .collect();
    let apart = Apart::in_order(placed.ok_or_else(text_changed)?)
        .ok_or_else(|| Refusal::EditsOverlap { file: path.clone() })?;
    Ok(Landed {
        order: apart.0.iter().map(|edit| edit.sent).collect(),
        change: apart.one_change(),
        since,
    })
}

/// The version that every one of `edits` names, or `None` when they name two or the file no longer
/// knows it. `5613ed51` and all 32 digits of version A name one version. When one of them says by a
/// number which time of the version is meant, they all say the same.
fn version_named_by_all(file: &OpenFile, edits: &[&TextEdit]) -> Option<KnownVersion> {
    let first = edits.first()?;
    let known = file.known_version(&first.version, first.last_change)?;
    let hash = known.text.version().hash();
    let one_time = edits
        .iter()
        .all(|edit| edit.version.fits(&hash) && edit.last_change == first.last_change);
    one_time.then_some(known)
}

/// Whether `text` has the bytes `range`, whole characters only. `é: €` has `0..2`, the `é`, and
/// not `0..1` or `0..99`.
fn has(text: &Text, range: &Range<usize>) -> bool {
    text.slice(range.clone()).is_ok()
}

/// One edit at its place in the text now.
struct Placed<'a> {
    /// The bytes it replaces, in the text now.
    range: Range<usize>,
    /// Where the range started in the version it was measured in.
    measured_at: usize,
    text: &'a str,
    /// Its place among the edits as they were sent, from 0.
    sent: usize,
}

impl<'a> Placed<'a> {
    /// `edit` followed through the changes `since` it was measured, or `None` when one of them
    /// touched its range (see `Kept::follow_range`). A point is never touched.
    fn followed(edit: &'a TextEdit, sent: usize, since: &[Arc<KeptChange>]) -> Option<Placed<'a>> {
        let range = since.iter().try_fold(edit.range.clone(), |range, change| {
            let followed = change.kept.follow_range(range);
            (!followed.touched).then_some(followed.range)
        })?;
        Some(Placed {
            range,
            measured_at: edit.range.start,
            text: &edit.text,
            sent,
        })
    }
}

/// Edits of one text in the order of their places, none reaching into another.
struct Apart<'a>(Vec<Placed<'a>>);

impl<'a> Apart<'a> {
    /// `edits` in order, or `None` when one reaches into another.
    ///
    /// A point goes before a range that starts there, as its text goes before the first byte of the
    /// range. Points whose bytes are gone may land at one place: they keep the order they were
    /// measured in. Points measured at one place keep the order they were sent in.
    fn in_order(mut edits: Vec<Placed<'a>>) -> Option<Apart<'a>> {
        edits.sort_by_key(|edit| (edit.range.start, edit.range.end, edit.measured_at));
        let apart = edits
            .windows(2)
            .all(|pair| pair[0].range.end <= pair[1].range.start);
        apart.then_some(Apart(edits))
    }

    /// The edits as one change. The edits of a change are made one after the other, so each range
    /// moves on by what the edits before it put in and took out: deletes of `10..12` and `20..22`
    /// become `10..12` and then `18..20`.
    fn one_change(self) -> Change {
        let edits = self.0.into_iter().scan(Shift::default(), |shift, edit| {
            let range = shift.moved(&edit.range);
            *shift = shift.after(&edit);
            Some(Edit::Exact {
                range,
                text: edit.text.to_string(),
            })
        });
        Change {
            edits: edits.collect(),
        }
    }
}

/// What the edits made so far, all of them before the next one, did to the length of the text.
#[derive(Clone, Copy, Default)]
struct Shift {
    put_in: usize,
    taken_out: usize,
}

impl Shift {
    fn moved(self, range: &Range<usize>) -> Range<usize> {
        let moved = |at: usize| at - self.taken_out + self.put_in;
        moved(range.start)..moved(range.end)
    }

    fn after(self, edit: &Placed<'_>) -> Shift {
        Shift {
            put_in: self.put_in + edit.text.len(),
            taken_out: self.taken_out + edit.range.len(),
        }
    }
}
