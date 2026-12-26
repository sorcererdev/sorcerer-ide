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
use super::where_now::WhereNow;

/// A file while typed edits are taken back in it, the newest first.
///
/// It looks back over the file's changes once. When an edit's turn comes it has passed every change
/// after that edit, so `where_now` says where the bytes of the text the edit gave are.
pub struct TakingBack {
    /// The file with those so far taken back.
    pub file: OpenFile,
    /// Those taken back so far, in that order.
    pub made: Vec<EditTakenBack>,
    /// The changes the file kept when this began, and the reversals since. The file drops an old
    /// change for each reversal once it has `KEPT_CHANGES`, and here none is dropped, so a request
    /// can take back every edit that was kept when it came.
    history: Vec<Arc<KeptChange>>,
    /// How many changes of `history` led to the text that has been looked back to.
    looked_back_to: usize,
    /// Where the bytes of that text are now.
    where_now: WhereNow,
}

/// An edit that was taken back, and the change that did it.
pub struct EditTakenBack {
    pub number: ChangeNumber,
    pub by: Arc<KeptChange>,
}

impl TakingBack {
    /// `file`, which is at `path`, with all the typed edits of `numbers` taken back by `author`,
    /// the newest first; or why the first that cannot be is refused (see `and`). A number that is
    /// there twice is refused when its second turn comes.
    ///
    /// With `(` and `)` typed into version A as 1 and 2, taking 2 back gives version B by change 3,
    /// and then taking 1 back gives A by change 4.
    pub fn all_of(
        numbers: &[ChangeNumber],
        file: &OpenFile,
        path: &FilePath,
        author: Author,
    ) -> Result<TakingBack, Refusal> {
        let mut newest_first = numbers.to_vec();
        newest_first.sort_by_key(|number| Reverse(*number));
        newest_first
            .into_iter()
            .try_fold(TakingBack::starting_with(file), |so_far, number| {
                so_far.and(number, path, author)
            })
    }

    fn starting_with(file: &OpenFile) -> TakingBack {
        let history = file.changes.with_a_number_of_their_own();
        TakingBack {
            looked_back_to: history.len(),
            where_now: WhereNow::of_the_text_now(file.text().len()),
            file: file.clone(),
            made: Vec::new(),
            history,
        }
    }

    /// The same with the edit `number` taken back too, where none before it has been.
    ///
    /// 1. Find the edit. It is refused as `EditNotKept` when the file no longer keeps it, or it was
    ///    not typed.
    /// 2. Look back to the text it gave.
    /// 3. Work out its reverse in the text now. It is refused as `ChangedSince` when somebody is in
    ///    the way (see `reverse_now`).
    /// 4. Make the reverse a typed edit of `author`.
    fn and(
        self,
        number: ChangeNumber,
        path: &FilePath,
        author: Author,
    ) -> Result<TakingBack, Refusal> {
        let at = self
            .place_of_the_typed_edit(number)
            .ok_or_else(|| Refusal::EditNotKept { file: path.clone() })?;
        let looking_back = self.looking_back_to_the_text_after(at);
        let reverse = looking_back
            .reverse_now(at)
            .map_err(|author| Refusal::ChangedSince {
                file: path.clone(),
                author,
            })?;
        Ok(looking_back.with_the_reversal(number, reverse, author))
    }

    /// The index in `history` of the typed edit `number`. The numbers there have no gaps, so they
    /// are in order.
    fn place_of_the_typed_edit(&self, number: ChangeNumber) -> Option<usize> {
        let at = self
            .history
            .binary_search_by_key(&number, |change| change.made.number)
            .ok()?;
        self.history[at].reverse().map(|_| at)
    }

    fn looking_back_to_the_text_after(self, at: usize) -> TakingBack {
        let passed = self.history[at + 1..self.looked_back_to].iter().rev();
        let where_now = passed.fold(self.where_now, |where_now, change| where_now.before(change));
        TakingBack {
            where_now,
            looked_back_to: at + 1,
            ..self
        }
    }

    /// The reverse of the edit at `at` in `history`, moved to where the edit's bytes are now, or the
    /// author who is in the way.
    ///
    /// An edit is taken back once. A second time it is whoever took it back that is in the way, even
    /// when the text is again the one the edit gave. An edit made again by a redo has the number of
    /// that redo.
    ///
    /// That the text has the version the edit gave says nothing either: an agent may have deleted
    /// the text and written the same again, and then it is the agent's.
    fn reverse_now(&self, at: usize) -> Result<Change, Author> {
        let edit = &self.history[at];
        if let Some(author) = self.where_now.taken_back_by(edit.made.number) {
            return Err(author);
        }
        let reverse = edit.reverse().expect("only a typed edit is looked back to");
        let gave = &edit.made.text;
        let length = self.file.text().len();
        let (untouched, touched): (Vec<_>, Vec<_>) = places_of(reverse)
            .into_iter()
            .map(|place| (place.range_now(&self.where_now, gave, length), place))
            .partition(|(now, _)| now.is_some());
        if touched.is_empty() {
            let where_they_are = untouched
                .into_iter()
                .filter_map(|(now, place)| Some((now?, place)));
            return Ok(from_the_end_to_the_start(where_they_are.collect()));
        }
        let touched: Vec<Place> = touched.into_iter().map(|(_, place)| place).collect();
        Err(author_in_the_way(&touched, gave, &self.history[at + 1..]))
    }

    fn with_the_reversal(
        mut self,
        number: ChangeNumber,
        reverse: Change,
        author: Author,
    ) -> TakingBack {
        let taken_back = self.file.taken_back(number, reverse, author);
        self.where_now = self.where_now.after(&taken_back.change);
        self.file = taken_back.file;
        self.history.push(Arc::clone(&taken_back.change));
        self.made.push(EditTakenBack {
            number,
            by: taken_back.change,
        });
        self
    }
}

/// Who is in the way of an edit whose places `touched` are touched now: of the changes at which one
/// of them went from untouched to touched, the latest one's author. With `()` typed by the person,
/// and `x` between the brackets by session 1, that is session 1.
///
/// `gave` is the text the edit gave, and `since` are the changes from that to the text now.
fn author_in_the_way(touched: &[Place], gave: &Text, since: &[Arc<KeptChange>]) -> Author {
    let latest_touch = touched
        .iter()
        .filter_map(|place| latest_touch(&place.in_each_text(gave, since)))
        .max()
        .expect("every place is untouched in the text its edit gave");
    since[latest_touch].made.author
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
    /// Where `put_in` is in the text now, which is `length` bytes long, or `None` where the place is
    /// touched. `where_now` is of `gave`, the text the edit gave.
    ///
    /// - The bytes to take out must all be there, side by side.
    /// - Where bytes come back, the byte on each side of the place must be there too, and still be
    ///   beside it: text put in between since stands where the bytes were. At an edge of the text
    ///   there is no such byte, and the place must be at that edge still.
    ///
    /// So `;` typed right after a `(` is not in the way of the `(`, and `x` typed where `time` was
    /// deleted is in the way of `time`.
    fn range_now(&self, where_now: &WhereNow, gave: &Text, length: usize) -> Option<Range<usize>> {
        let piece = where_now.in_one_piece(&self.bytes_to_follow(gave));
        self.put_in_within(piece?, gave, length)
    }

    /// The same for the text the edit gave and for the text after each change since.
    fn in_each_text(&self, gave: &Text, since: &[Arc<KeptChange>]) -> Vec<Option<Range<usize>>> {
        let lengths =
            iter::once(gave.len()).chain(since.iter().map(|change| change.made.text.len()));
        Ways::of(self.bytes_to_follow(gave), since)
            .in_one_piece()
            .zip(lengths)
            .map(|(piece, length)| self.put_in_within(piece?, gave, length))
            .collect()
    }

    /// The bytes to take out, and where bytes come back the one on each side as well. There are none
    /// when the edit left an empty text.
    fn bytes_to_follow(&self, gave: &Text) -> Range<usize> {
        match self.brings_back {
            None => self.put_in.clone(),
            Some(_) => self.put_in.start.saturating_sub(1)..min(self.put_in.end + 1, gave.len()),
        }
    }

    /// Where `put_in` is in `piece`, which is where the bytes followed are in a text of `length`
    /// bytes; or `None` when bytes come back at an edge of the text and the piece is no longer there.
    fn put_in_within(
        &self,
        piece: Range<usize>,
        gave: &Text,
        length: usize,
    ) -> Option<Range<usize>> {
        let start_holds = self.put_in.start > 0 || piece.start == 0;
        let end_holds = self.put_in.end < gave.len() || piece.end == length;
        let holds = self.brings_back.is_none() || (start_holds && end_holds);
        holds.then(|| {
            let start = piece.start + (self.put_in.start - self.bytes_to_follow(gave).start);
            start..start + self.put_in.len()
        })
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
