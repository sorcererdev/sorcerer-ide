//! Taking typed edits of one file back: which edit a number names, whether another change is in its
//! way, and its reverse where its bytes are now.

use std::cmp::{Reverse, min};
use std::iter;
use std::ops::Range;
use std::sync::Arc;

use crate::kernel::edit::{Change, Edit};
use crate::kernel::hash::Version;
use crate::kernel::text::Text;

use super::author::Author;
use super::changes::{ChangeNumber, KeptChange};
use super::file_path::FilePath;
use super::open_file::OpenFile;
use super::refusal::Refusal;
use super::ways::Ways;

/// A file while typed edits are taken back in it, one after the other.
pub struct TakingBack {
    /// The file with those so far taken back.
    pub file: OpenFile,
    /// Those taken back so far, in that order.
    pub made: Vec<EditTakenBack>,
    /// The changes the file kept when this began, and the reversals since. The file drops an old
    /// change for each reversal once it has 256, and here none is dropped, so a request can take
    /// back every edit that was kept when it came.
    history: Vec<Arc<KeptChange>>,
}

/// An edit that was taken back, and the change that did it.
pub struct EditTakenBack {
    pub number: ChangeNumber,
    pub by: Arc<KeptChange>,
}

impl TakingBack {
    /// `file` with nothing taken back yet.
    pub fn starting_with(file: &OpenFile) -> TakingBack {
        TakingBack {
            file: file.clone(),
            made: Vec::new(),
            history: file.changes.with_a_number_of_their_own(),
        }
    }

    /// The same with the typed edit `number` of the file, which is at `path`, taken back by `author`
    /// too, or refused (see `reverse_of`).
    ///
    /// With `(` and `)` typed into version A as 1 and 2, taking 2 back gives version B by change 3,
    /// and then taking 1 back gives A by change 4.
    pub fn and(
        mut self,
        number: ChangeNumber,
        path: &FilePath,
        author: Author,
    ) -> Result<TakingBack, Refusal> {
        let reverse = self.reverse_of(number, path)?;
        let taken_back = self.file.taken_back(number, reverse, author);
        self.file = taken_back.file;
        self.history.push(Arc::clone(&taken_back.change));
        self.made.push(EditTakenBack {
            number,
            by: taken_back.change,
        });
        Ok(self)
    }

    /// The change that takes the typed edit `number` back in the text now.
    ///
    /// 1. Find the edit. It is refused as `EditNotKept` when the file no longer keeps it, or it was
    ///    not typed.
    /// 2. An edit is taken back once. A second time is refused as `ChangedSince`, by whoever took
    ///    it back, even when the text is again the one the edit gave. An edit made again by a redo
    ///    has the number of that redo.
    /// 3. When the text is the one the edit gave, it is the reverse as recorded. Otherwise it is
    ///    the reverse where the edit's bytes are now, or refused as `ChangedSince` (see
    ///    `reverse_now`).
    fn reverse_of(&self, number: ChangeNumber, path: &FilePath) -> Result<Change, Refusal> {
        let not_kept = || Refusal::EditNotKept { file: path.clone() };
        let changed_by = |author| Refusal::ChangedSince {
            file: path.clone(),
            author,
        };
        let (edit, since) = self.edit_and_since(number).ok_or_else(not_kept)?;
        let reverse = edit.reverse().ok_or_else(not_kept)?;
        let taken_back_by = since
            .iter()
            .find(|change| change.takes_back() == Some(number));
        if let Some(reversal) = taken_back_by {
            return Err(changed_by(reversal.made.author));
        }
        if edit.made.new == self.file.text().version() {
            return Ok(reverse.clone());
        }
        reverse_now(reverse, &edit.made.text, since).map_err(changed_by)
    }

    /// The change `number`, and the changes after it, oldest first.
    fn edit_and_since(&self, number: ChangeNumber) -> Option<(&KeptChange, &[Arc<KeptChange>])> {
        let at = self
            .history
            .iter()
            .position(|change| change.made.number == number)?;
        Some((&self.history[at], &self.history[at + 1..]))
    }
}

/// The reverse of an edit, moved to where the edit's bytes are in the text now. `reverse` is
/// measured in `gave`, the text the edit gave, and `since` are the changes from that to the text now.
///
/// One place that is touched now refuses it all, with the author who is in the way: of the changes
/// at which such a place went from untouched to touched, the latest one's. With `()` typed by the
/// person, and `x` between the brackets by session 1, that is session 1.
fn reverse_now(reverse: &Change, gave: &Text, since: &[Arc<KeptChange>]) -> Result<Change, Author> {
    let mut untouched = Vec::new();
    let mut last_touched_at = None;
    for place in places_of(reverse) {
        let in_each_text = place.in_each_text(gave, since);
        match in_each_text.last().cloned().flatten() {
            Some(now) => untouched.push((now, place)),
            None => last_touched_at = last_touched_at.max(latest_touch(&in_each_text)),
        }
    }
    match last_touched_at {
        Some(change) => Err(since[change].made.author),
        None => Ok(from_the_end_to_the_start(untouched)),
    }
}

/// Which change was the latest at which a place went from untouched to touched, counted from 0.
/// `in_each_text` has the place in the text before the first change, and then after each.
fn latest_touch(in_each_text: &[Option<Range<usize>>]) -> Option<usize> {
    in_each_text
        .windows(2)
        .rposition(|texts| texts[0].is_some() && texts[1].is_none())
}

/// The places as one change, the last in the text first, so that each offset is still right when
/// its turn comes.
fn from_the_end_to_the_start(mut places: Vec<(Range<usize>, Place)>) -> Change {
    places.sort_by_key(|(now, _)| Reverse(now.start));
    let edits = places.into_iter().flat_map(|(now, place)| place.edits(now));
    Change {
        edits: edits.collect(),
    }
}

/// One place where a reverse changes the text: it takes out the bytes the edit put in there, brings
/// back those the edit took out, or both.
///
/// For `NEW` typed over `fghij` at byte 5, `put_in` is `5..8` and it brings back `fghij`.
struct Place {
    /// In the text the edit gave. Empty where the edit only took bytes out.
    put_in: Range<usize>,
    /// `None` where the edit only put bytes in.
    brings_back: Option<BroughtBack>,
}

/// The bytes `bytes` of version `from`, which are `text`.
struct BroughtBack {
    text: String,
    from: Version,
    bytes: Range<usize>,
}

/// The places of a reverse. It has for each place a delete, or a moved edit, or a delete and then a
/// moved edit at its start (see `Change::reverse`), and it goes from the end of the text to the
/// start, so all its offsets are in the text the edit gave.
fn places_of(reverse: &Change) -> Vec<Place> {
    let mut places: Vec<Place> = Vec::new();
    for edit in &reverse.edits {
        match edit {
            Edit::Exact { range, .. } | Edit::Guessed { range, .. } => places.push(Place {
                put_in: range.clone(),
                brings_back: None,
            }),
            Edit::Moved {
                at,
                text,
                from,
                bytes,
            } => {
                let brings_back = Some(BroughtBack {
                    text: text.clone(),
                    from: *from,
                    bytes: bytes.clone(),
                });
                match places.last_mut() {
                    Some(last) if last.put_in.start == *at => last.brings_back = brings_back,
                    _ => places.push(Place {
                        put_in: *at..*at,
                        brings_back,
                    }),
                }
            }
        }
    }
    places
}

impl Place {
    /// Where `put_in` is in the text the edit gave and after each change since, or `None` where the
    /// place is touched.
    ///
    /// - The bytes to take out must all be there, side by side.
    /// - Where bytes come back, the byte on each side of the place must be there too, and still be
    ///   beside it: text put in between since stands where the bytes were. At an edge of the text
    ///   there is no such byte, and the place must be at that edge still.
    ///
    /// So `;` typed right after a `(` is not in the way of the `(`, and `x` typed where `time` was
    /// deleted is in the way of `time`.
    fn in_each_text(&self, gave: &Text, since: &[Arc<KeptChange>]) -> Vec<Option<Range<usize>>> {
        let followed = self.bytes_to_follow(gave);
        let lengths =
            iter::once(gave.len()).chain(since.iter().map(|change| change.made.text.len()));
        if followed.is_empty() {
            // The edit left an empty text, so both edges must be where the bytes come back.
            return lengths
                .map(|length| (length == 0).then_some(0..0))
                .collect();
        }
        let before_put_in = self.put_in.start - followed.start;
        Ways::of(followed, since)
            .in_one_piece()
            .zip(lengths)
            .map(|(piece, length)| {
                let piece = piece.filter(|piece| self.is_at_its_edges(piece, gave, length))?;
                let start = piece.start + before_put_in;
                Some(start..start + self.put_in.len())
            })
            .collect()
    }

    /// The bytes to take out, and where bytes come back the one on each side as well.
    fn bytes_to_follow(&self, gave: &Text) -> Range<usize> {
        match self.brings_back {
            None => self.put_in.clone(),
            Some(_) => self.put_in.start.saturating_sub(1)..min(self.put_in.end + 1, gave.len()),
        }
    }

    /// Whether `piece`, the bytes followed, is still at each edge of the text, now `length` long,
    /// that bytes come back at. A place that only takes bytes out has no need to be.
    fn is_at_its_edges(&self, piece: &Range<usize>, gave: &Text, length: usize) -> bool {
        let start_holds = self.put_in.start > 0 || piece.start == 0;
        let end_holds = self.put_in.end < gave.len() || piece.end == length;
        self.brings_back.is_none() || (start_holds && end_holds)
    }

    /// The edits that change this place back, where `now` is `put_in` in the text now.
    fn edits(self, now: Range<usize>) -> impl Iterator<Item = Edit> {
        let brought_back = self.brings_back.map(|brought| Edit::Moved {
            at: now.start,
            text: brought.text,
            from: brought.from,
            bytes: brought.bytes,
        });
        let taken_out = (!now.is_empty()).then(|| Edit::Exact {
            range: now,
            text: String::new(),
        });
        taken_out.into_iter().chain(brought_back)
    }
}
