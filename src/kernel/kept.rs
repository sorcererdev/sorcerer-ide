//! Kept bytes: which bytes of one version of a file are in another, and where each run of them
//! landed. They let a syntax node, a note or a cursor follow its text across a change.

use std::cmp::{max, min};
use std::iter;
use std::ops::Range;

use super::edit::{Change, Edit, EditError};
use super::hash::Version;
use super::text::{Text, TextError};

/// How sure we are that a kept byte is the same byte. Weakest first, so `min` of two is the
/// weaker.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Evidence {
    /// It stayed in place inside a diffed range, so the diff could have lined it up differently.
    Guessed,
    /// A moved edit put it there.
    Moved,
    /// It stayed in place outside every diffed range.
    Exact,
}

/// `len` bytes that start at `old` in the first text start at `new` in the second.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Run {
    pub old: usize,
    pub new: usize,
    pub len: usize,
    pub place: Place,
    pub evidence: Evidence,
}

/// Whether a run's bytes stayed in place or a moved edit put them somewhere else. This is a fact
/// of its own, beside the evidence: bytes moved by one change and then lie inside a diffed range
/// of the next are guessed, but they are still not where they were.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Place {
    /// The bytes were never taken out of the text.
    Stayed,
    /// A moved edit put the bytes in, in this change or in one joined to it.
    Moved,
}

/// How much kept bytes say.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Coverage {
    /// They describe everything that happened between the two versions, so a byte they do not
    /// mention is gone.
    Whole,
    /// They vouch for some bytes and say nothing about the rest.
    Partial,
}

/// Which bytes of one version are in another, and where each run of them landed. A byte lands
/// at most once.
///
/// Adding a test of 81 bytes at byte 150 of a file of 233 bytes keeps bytes 0 to 150 in place
/// and moves bytes 150 to 233 to 231 to 314:
///
/// ```
/// use sorcerer_ide::kernel::edit::{Change, Edit};
/// use sorcerer_ide::kernel::kept::{Evidence, Kept, Place, Run};
/// use sorcerer_ide::kernel::text::Text;
///
/// let old = Text::new(&"x".repeat(233));
/// let insert = Edit::Exact { range: 150..150, text: "y".repeat(81) };
/// let applied = Kept::of_change(&old, &Change { edits: vec![insert] }).unwrap();
///
/// let exact = |old, new, len| Run {
///     old, new, len, place: Place::Stayed, evidence: Evidence::Exact,
/// };
/// assert_eq!(applied.kept.runs(), [exact(0, 0, 150), exact(150, 231, 83)]);
/// assert_eq!(applied.kept.move_position(209), 290);
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Kept {
    from: Version,
    to: Version,
    coverage: Coverage,
    runs: Vec<Run>,
    diffed: Vec<(Range<usize>, Range<usize>)>,
    new_len: usize,
}

/// What applying a change gave.
#[derive(Debug)]
pub struct Applied {
    pub text: Text,
    /// Whole, from the old text to `text`.
    pub kept: Kept,
    /// One partial `Kept` for each moved edit that names a version other than the old text's,
    /// from that version to `text`, in the order of the edits.
    pub brought_back: Vec<Kept>,
}

/// Why two kept bytes could not be joined.
#[derive(Debug, PartialEq, Eq)]
pub enum KeptError {
    /// The first kept bytes end at version `ends_at`, but the next start at `starts_at`.
    NotTheNextVersion {
        ends_at: Version,
        starts_at: Version,
    },
}

impl Kept {
    /// Applies the change to `old`, giving the new text, the kept bytes from `old` to it, and the
    /// bytes its moved edits brought back from earlier versions.
    ///
    /// Bytes outside the replaced ranges stayed in place. A moved edit that names `old`'s own
    /// version adds a moved run for those of its bytes that the change as a whole took out of
    /// their place, whatever the order of the edits: cut then paste, or paste then cut. Bytes
    /// that also stayed in place were copied, and the copy is new text. Where two moved edits
    /// bring the same bytes, the earlier edit moved them and the later one copied them.
    pub fn of_change(old: &Text, change: &Change) -> Result<Applied, EditError> {
        let old_version = old.version();
        check_what_edits_say_of_old_text(old, old_version, change)?;
        let (text, sources) = apply_edits(old, change)?;
        let in_place = sources.in_place_runs(&diffed_ranges(change));
        let moved = sources.moved_runs(&change.edits, old_version, &in_place);
        let new_text = NewText {
            version: text.version(),
            len: text.len(),
        };
        let kept = Kept {
            from: old_version,
            to: new_text.version,
            coverage: Coverage::Whole,
            runs: [in_place, moved].concat(),
            diffed: diffed_extents(change),
            new_len: new_text.len,
        }
        .in_order();
        let brought_back = sources.brought_back(&change.edits, old_version, new_text);
        Ok(Applied {
            text,
            kept,
            brought_back,
        })
    }

    /// The version the kept bytes are from.
    pub fn from_version(&self) -> Version {
        self.from
    }

    /// The version the kept bytes are in.
    pub fn to_version(&self) -> Version {
        self.to
    }

    /// Whether the kept bytes describe everything that happened, or vouch for some bytes only.
    pub fn coverage(&self) -> Coverage {
        self.coverage
    }

    /// Sorted by `old`; touching runs of one place and one evidence that also touch in `new` are
    /// one run.
    pub fn runs(&self) -> &[Run] {
        &self.runs
    }

    /// Each diffed range as (range in the old text, range in the new text). The range in the new
    /// text runs from where the diffed range's start landed to where its end landed, so text
    /// inserted inside it, or right at either edge, is included.
    pub fn diffed(&self) -> &[(Range<usize>, Range<usize>)] {
        &self.diffed
    }

    /// Joins kept bytes from A to B with `next`, from B to C, into kept bytes from A to C.
    ///
    /// A byte is kept when both kept it. A joined run takes the weaker evidence of its parts, and
    /// the result is whole only when both are. A diffed range of the first keeps its range in A
    /// and has its range in B moved on to C; a diffed range of `next` has its range in B moved
    /// back to A, and is dropped when no byte of A is in it.
    ///
    /// ```
    /// use sorcerer_ide::kernel::edit::{Change, Edit};
    /// use sorcerer_ide::kernel::kept::Kept;
    /// use sorcerer_ide::kernel::text::Text;
    ///
    /// let insert = |at: usize, text: &str| Change {
    ///     edits: vec![Edit::Exact { range: at..at, text: text.to_string() }],
    /// };
    /// let a = Text::new("xxxx");
    /// let first = Kept::of_change(&a, &insert(2, "y")).unwrap();
    /// let second = Kept::of_change(&first.text, &insert(3, "y")).unwrap();
    ///
    /// let joined = first.kept.then(&second.kept).unwrap();
    /// let at_once = Kept::of_change(&a, &insert(2, "yy")).unwrap();
    /// assert_eq!(joined, at_once.kept);
    /// ```
    pub fn then(&self, next: &Kept) -> Result<Kept, KeptError> {
        if self.to != next.from {
            return Err(KeptError::NotTheNextVersion {
                ends_at: self.to,
                starts_at: next.from,
            });
        }
        let runs = self
            .runs
            .iter()
            .flat_map(|run| next.followed(run))
            .collect();
        let diffed = self
            .diffed_moved_on(next)
            .chain(next.diffed_moved_back(self));
        Ok(Kept {
            from: self.from,
            to: next.to,
            coverage: weaker_coverage(self.coverage, next.coverage),
            runs,
            diffed: diffed.collect(),
            new_len: next.new_len,
        }
        .in_order())
    }

    /// Where the position `old` is in the new text. A kept byte goes where it landed. A byte that
    /// is gone, or the end of the old text, goes to where the next byte after it that stayed in
    /// place landed, or to the end of the new text if there is none.
    ///
    /// After deleting bytes 70 to 150 of a file, byte 100 is at 70, where byte 150 landed.
    pub fn move_position(&self, old: usize) -> usize {
        self.landing_of(old)
            .unwrap_or_else(|| self.landing_of_next_in_place_byte(old))
    }

    /// The smallest range of the new text that holds every kept byte of `old`, or `None` when
    /// none was kept. An empty range holds no bytes, so it gives `None`.
    ///
    /// After inserting 81 bytes at 150, the range 152 to 227 is at 233 to 308.
    pub fn move_range(&self, old: Range<usize>) -> Option<Range<usize>> {
        self.runs_overlapping(old.clone())
            .filter_map(|run| run.landing_of(&old))
            .reduce(|first, second| min(first.start, second.start)..max(first.end, second.end))
    }

    /// The runs whose old bytes overlap `old`, in order.
    fn runs_overlapping(&self, old: Range<usize>) -> impl Iterator<Item = &Run> {
        let first = self.runs.partition_point(|run| run.old_end() <= old.start);
        let end = old.end;
        self.runs[first..]
            .iter()
            .take_while(move |run| run.old < end)
    }

    /// A run of the kept bytes before these, followed through these: the parts of it these kept,
    /// at the place they landed, each with the weaker evidence of the two.
    fn followed(&self, earlier: &Run) -> impl Iterator<Item = Run> {
        let earlier = *earlier;
        self.runs_overlapping(earlier.new_range())
            .map(move |later| earlier.followed_by(later))
    }

    /// The diffed ranges of these kept bytes, with their new side moved on through `next`.
    fn diffed_moved_on<'a>(
        &'a self,
        next: &'a Kept,
    ) -> impl Iterator<Item = (Range<usize>, Range<usize>)> + 'a {
        self.diffed
            .iter()
            .map(|(old, new)| (old.clone(), next.move_extent(new)))
    }

    /// The diffed ranges of these kept bytes, with their old side moved back through `earlier`,
    /// leaving out those that held no byte of `earlier`'s old text.
    fn diffed_moved_back<'a>(
        &'a self,
        earlier: &'a Kept,
    ) -> impl Iterator<Item = (Range<usize>, Range<usize>)> + 'a {
        self.diffed
            .iter()
            .filter_map(|(old, new)| Some((earlier.move_range_back(old)?, new.clone())))
    }

    /// Where a range of the old text is in the new text, moving each end as a position. The
    /// range never ends before it starts, even when a move put its end before its start.
    fn move_extent(&self, old: &Range<usize>) -> Range<usize> {
        let start = self.move_position(old.start);
        start..max(start, self.move_position(old.end))
    }

    /// The smallest range of the old text holding every byte that landed in `new`, or `None`
    /// when no byte of the old text landed there.
    fn move_range_back(&self, new: &Range<usize>) -> Option<Range<usize>> {
        self.runs
            .iter()
            .filter_map(|run| run.origin_of(new))
            .reduce(|first, second| min(first.start, second.start)..max(first.end, second.end))
    }

    /// Where the byte `old` landed, if it was kept.
    fn landing_of(&self, old: usize) -> Option<usize> {
        self.runs_overlapping(old..old + 1)
            .next()
            .map(|run| run.new + (old - run.old))
    }

    /// Where the first byte after `old` that stayed in place landed, or the end of the new text.
    /// Moved bytes are passed over: they are no longer next to `old`.
    fn landing_of_next_in_place_byte(&self, old: usize) -> usize {
        self.runs
            .iter()
            .find(|run| run.old > old && run.place == Place::Stayed)
            .map_or(self.new_len, |run| run.new)
    }

    /// The same kept bytes with the runs sorted by `old` and touching runs joined, and the
    /// diffed ranges sorted with repeats left out. Every `Kept` is made through here.
    fn in_order(self) -> Kept {
        Kept {
            runs: joined_where_touching(sorted_by_old(self.runs)),
            diffed: sorted_without_repeats(self.diffed),
            ..self
        }
    }

    /// The stretches between the runs that stayed in place, from the start of the text to its
    /// end, leaving out empty ones. It relies on those runs being in the same order in both
    /// texts, which holds for the kept bytes of one change: edits never reorder bytes in place.
    fn gaps_between_in_place_runs(&self, old_len: usize) -> Vec<Gap> {
        let in_place: Vec<&Run> = self
            .runs
            .iter()
            .filter(|run| run.place == Place::Stayed)
            .collect();
        let gap_starts = iter::once((0, 0)).chain(in_place.iter().map(|run| run.ends()));
        let gap_ends = in_place
            .iter()
            .map(|run| (run.old, run.new))
            .chain(iter::once((old_len, self.new_len)));
        gap_starts
            .zip(gap_ends)
            .map(|((old_start, new_start), (old_end, new_end))| Gap {
                old: old_start..old_end,
                new: new_start..new_end,
            })
            .filter(|gap| !(gap.old.is_empty() && gap.new.is_empty()))
            .collect()
    }
}

impl Change {
    /// The change that takes the new text back to `old`, byte for byte, worked out from what the
    /// change did as a whole rather than edit by edit. Every range it inserted is deleted by an
    /// exact edit, and every range it removed comes back as a moved edit naming `old`'s version.
    /// The edits go from the end of the text to the start, so each offset is still right when
    /// its turn comes.
    ///
    /// ```
    /// use sorcerer_ide::kernel::edit::{Change, Edit};
    /// use sorcerer_ide::kernel::text::Text;
    ///
    /// let old = Text::new("one two");
    /// let typing = Change { edits: vec![Edit::Exact { range: 3..3, text: "!".into() }] };
    ///
    /// let undo = typing.reverse(&old).unwrap();
    /// assert_eq!(undo.edits, [Edit::Exact { range: 3..4, text: String::new() }]);
    /// ```
    pub fn reverse(&self, old: &Text) -> Result<Change, EditError> {
        let kept = Kept::of_change(old, self)?.kept;
        let old_version = old.version();
        let edits_back = kept
            .gaps_between_in_place_runs(old.len())
            .iter()
            .rev()
            .map(|gap| gap.edits_back(old, old_version))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Change {
            edits: edits_back.concat(),
        })
    }
}

/// The version and length of a change's new text.
#[derive(Clone, Copy)]
struct NewText {
    version: Version,
    len: usize,
}

/// A stretch between two runs that stayed in place: `old` in the old text, `new` in the new.
struct Gap {
    old: Range<usize>,
    new: Range<usize>,
}

impl Gap {
    /// The edits that put the old bytes of the gap back in place of its new bytes: delete the new
    /// bytes, then bring back the old ones. Either is left out when it would be empty.
    fn edits_back(&self, old: &Text, old_version: Version) -> Result<Vec<Edit>, EditError> {
        let delete = (!self.new.is_empty()).then(|| Edit::Exact {
            range: self.new.clone(),
            text: String::new(),
        });
        let bring_back = if self.old.is_empty() {
            None
        } else {
            Some(Edit::Moved {
                at: self.new.start,
                text: old.slice(self.old.clone())?,
                from: old_version,
                bytes: self.old.clone(),
            })
        };
        Ok(delete.into_iter().chain(bring_back).collect())
    }
}

/// Refuses what an edit says about the old text when it cannot be true: a moved edit whose text
/// is not as long as its bytes, a moved edit from the old text naming bytes it does not have,
/// and a diffed range past the end of the old text or with an end inside a character.
fn check_what_edits_say_of_old_text(
    old: &Text,
    old_version: Version,
    change: &Change,
) -> Result<(), EditError> {
    change.edits.iter().try_for_each(|edit| {
        edit.check_moved_length()?;
        match edit {
            Edit::Moved { from, bytes, .. } if *from == old_version => {
                Ok(check_range_in(old, bytes)?)
            }
            Edit::Guessed { diffed, .. } => Ok(check_range_in(old, diffed)?),
            _ => Ok(()),
        }
    })
}

/// Refuses a range that ends before it starts, or whose ends are past the end of `text` or
/// inside a character. Only the ends are looked at, so a range over a whole large file costs
/// no more than a short one.
fn check_range_in(text: &Text, range: &Range<usize>) -> Result<(), TextError> {
    if range.start > range.end {
        return text.slice(range.clone()).map(drop);
    }
    text.slice(range.start..range.start)?;
    text.slice(range.end..range.end).map(drop)
}

/// The new text, and where each of its bytes came from.
fn apply_edits(old: &Text, change: &Change) -> Result<(Text, Sources), EditError> {
    let start = (old.clone(), Sources::all_old(old.len()));
    change
        .edits
        .iter()
        .enumerate()
        .try_fold(start, |(text, sources), (number, edit)| {
            let text = text.replace(edit.replaced(), edit.inserted())?;
            let sources = sources.replaced(edit.replaced(), Piece::inserted_by(number, edit));
            Ok((text, sources))
        })
}

/// The diffed range of every guessed edit, in the change's old text.
fn diffed_ranges(change: &Change) -> Vec<Range<usize>> {
    change
        .edits
        .iter()
        .filter_map(|edit| match edit {
            Edit::Guessed { diffed, .. } => Some(diffed.clone()),
            _ => None,
        })
        .collect()
}

/// Each diffed range paired with its extent in the new text: its start and its end followed
/// through every edit of the change, with text inserted right at either edge counted inside.
fn diffed_extents(change: &Change) -> Vec<(Range<usize>, Range<usize>)> {
    diffed_ranges(change)
        .into_iter()
        .map(|diffed| {
            let extent = change.edits.iter().fold(diffed.clone(), extent_after);
            (diffed, extent)
        })
        .collect()
}

/// Where a diffed range is after one edit. Its start stays before text inserted right at it,
/// and its end goes after text inserted right at it, so the inserted text is inside.
fn extent_after(extent: Range<usize>, edit: &Edit) -> Range<usize> {
    let replaced = edit.replaced();
    let inserted = edit.inserted().len();
    let shifted = |position: usize| position - replaced.len() + inserted;
    let start = if extent.start <= replaced.start {
        extent.start
    } else if extent.start >= replaced.end {
        shifted(extent.start)
    } else {
        replaced.start
    };
    let end = if extent.end >= replaced.end {
        shifted(extent.end)
    } else if extent.end <= replaced.start {
        extent.end
    } else {
        replaced.start + inserted
    };
    start..end
}

fn weaker_coverage(first: Coverage, second: Coverage) -> Coverage {
    if first == Coverage::Whole && second == Coverage::Whole {
        Coverage::Whole
    } else {
        Coverage::Partial
    }
}

/// A joined run stayed in place only if both its parts did.
fn moved_in_either(first: Place, second: Place) -> Place {
    if first == Place::Stayed && second == Place::Stayed {
        Place::Stayed
    } else {
        Place::Moved
    }
}

fn sorted_by_old(runs: Vec<Run>) -> Vec<Run> {
    let mut sorted = runs;
    sorted.sort_by_key(|run| run.old);
    sorted
}

/// Joins each run to the one before it when they touch in both texts and have one evidence.
fn joined_where_touching(runs: Vec<Run>) -> Vec<Run> {
    runs.into_iter()
        .fold(Vec::new(), |mut joined: Vec<Run>, run| {
            match joined.last_mut() {
                Some(last) if last.continues_into(&run) => last.len += run.len,
                _ => joined.push(run),
            }
            joined
        })
}

fn sorted_without_repeats(
    diffed: Vec<(Range<usize>, Range<usize>)>,
) -> Vec<(Range<usize>, Range<usize>)> {
    let mut sorted = diffed;
    sorted.sort_by_key(|(old, new)| (old.start, old.end, new.start, new.end));
    sorted.dedup();
    sorted
}

impl Run {
    fn old_end(&self) -> usize {
        self.old + self.len
    }

    fn new_end(&self) -> usize {
        self.new + self.len
    }

    fn new_range(&self) -> Range<usize> {
        self.new..self.new_end()
    }

    /// Where the run ends, in the old text and in the new.
    fn ends(&self) -> (usize, usize) {
        (self.old_end(), self.new_end())
    }

    /// The part of the run that holds the old bytes `old`, which lie inside it.
    fn part(&self, old: Range<usize>) -> Run {
        Run {
            old: old.start,
            new: self.new + (old.start - self.old),
            len: old.len(),
            place: self.place,
            evidence: self.evidence,
        }
    }

    /// Where the run's bytes from `old` landed, or `None` when the run has none of them.
    fn landing_of(&self, old: &Range<usize>) -> Option<Range<usize>> {
        let start = max(self.old, old.start);
        let end = min(self.old_end(), old.end);
        let landed = |position: usize| self.new + (position - self.old);
        (start < end).then(|| landed(start)..landed(end))
    }

    /// Where the run's bytes that landed in `new` came from, or `None` when none landed there.
    fn origin_of(&self, new: &Range<usize>) -> Option<Range<usize>> {
        let start = max(self.new, new.start);
        let end = min(self.new_end(), new.end);
        let origin = |position: usize| self.old + (position - self.new);
        (start < end).then(|| origin(start)..origin(end))
    }

    /// This run followed by `later`, a run of the next kept bytes whose old bytes overlap this
    /// run's new bytes: the overlap, from this run's old text to `later`'s new text.
    fn followed_by(&self, later: &Run) -> Run {
        let start = max(self.new, later.old);
        let end = min(self.new_end(), later.old_end());
        Run {
            old: self.old + (start - self.new),
            new: later.new + (start - later.old),
            len: end - start,
            place: moved_in_either(self.place, later.place),
            evidence: min(self.evidence, later.evidence),
        }
    }

    /// Whether `next` carries straight on from this run, in both texts, with one place and one
    /// evidence.
    fn continues_into(&self, next: &Run) -> bool {
        self.ends() == (next.old, next.new)
            && self.place == next.place
            && self.evidence == next.evidence
    }

    /// The run cut where a diffed range starts or ends. Each part inside a diffed range is
    /// guessed; the rest keep the run's evidence.
    fn marked_by(self, diffed: &[Range<usize>]) -> Vec<Run> {
        let edges_inside = diffed
            .iter()
            .flat_map(|range| [range.start, range.end])
            .filter(|edge| self.old < *edge && *edge < self.old_end());
        let mut cuts: Vec<usize> = iter::once(self.old)
            .chain(edges_inside)
            .chain(iter::once(self.old_end()))
            .collect();
        cuts.sort_unstable();
        cuts.dedup();
        cuts.windows(2)
            .map(|cut| {
                let part = self.part(cut[0]..cut[1]);
                if diffed.iter().any(|range| range.contains(&cut[0])) {
                    Run {
                        evidence: Evidence::Guessed,
                        ..part
                    }
                } else {
                    part
                }
            })
            .collect()
    }

    /// The parts of the run whose old bytes lie in none of `taken`, which is sorted and does not
    /// overlap itself.
    fn parts_outside(&self, taken: &[Range<usize>]) -> Vec<Run> {
        let overlapping = taken
            .iter()
            .filter(|range| range.start < self.old_end() && self.old < range.end);
        let (mut parts, rest_start) =
            overlapping.fold((Vec::new(), self.old), |(mut parts, from), range| {
                if from < range.start {
                    parts.push(self.part(from..range.start));
                }
                (parts, max(from, range.end))
            });
        if rest_start < self.old_end() {
            parts.push(self.part(rest_start..self.old_end()));
        }
        parts
    }
}

/// Where each byte of a text came from: pieces in the order of the text.
struct Sources {
    pieces: Vec<Piece>,
}

/// Bytes next to each other in the text that came from one place.
#[derive(Clone, Copy)]
struct Piece {
    source: Source,
    len: usize,
}

#[derive(Clone, Copy)]
enum Source {
    /// Bytes of the change's old text from `at` on, never taken out.
    Old { at: usize },
    /// Bytes of the text that edit number `edit` inserted, from `at` bytes into that text on.
    Inserted { edit: usize, at: usize },
}

/// The piece of a moved edit's text that is in the new text, as a moved run from the version
/// the edit names.
struct MovedPiece {
    edit: usize,
    at: usize,
    from: Version,
    run: Run,
}

impl Sources {
    fn all_old(len: usize) -> Sources {
        let whole = Piece {
            source: Source::Old { at: 0 },
            len,
        };
        Sources {
            pieces: iter::once(whole).filter(|piece| piece.len > 0).collect(),
        }
    }

    /// The sources after `range` is replaced by the bytes of `inserted`.
    fn replaced(&self, range: Range<usize>, inserted: Piece) -> Sources {
        let before = self
            .placed()
            .filter_map(|(start, piece)| piece.within(start, 0..range.start));
        let after = self
            .placed()
            .filter_map(|(start, piece)| piece.within(start, range.end..usize::MAX));
        let inserted = iter::once(inserted).filter(|piece| piece.len > 0);
        Sources {
            pieces: before.chain(inserted).chain(after).collect(),
        }
    }

    /// Each piece with the offset where it starts in the text.
    fn placed(&self) -> impl Iterator<Item = (usize, Piece)> + '_ {
        self.pieces.iter().scan(0, |start, piece| {
            let placed = (*start, *piece);
            *start += piece.len;
            Some(placed)
        })
    }

    /// The bytes of the old text that were never taken out, as runs marked by the diffed ranges.
    fn in_place_runs(&self, diffed: &[Range<usize>]) -> Vec<Run> {
        self.placed()
            .filter_map(|(new, piece)| match piece.source {
                Source::Old { at } => Some(Run {
                    old: at,
                    new,
                    len: piece.len,
                    place: Place::Stayed,
                    evidence: Evidence::Exact,
                }),
                Source::Inserted { .. } => None,
            })
            .flat_map(|run| run.marked_by(diffed))
            .collect()
    }

    /// The bytes that moved edits from the old text put in, as moved runs. Bytes that stayed in
    /// place, or that an earlier moved edit of the change already brought, were copied and are
    /// left out.
    fn moved_runs(&self, edits: &[Edit], old_version: Version, in_place: &[Run]) -> Vec<Run> {
        let mut moved: Vec<MovedPiece> = self
            .moved_pieces(edits)
            .filter(|piece| piece.from == old_version)
            .collect();
        moved.sort_by_key(|piece| (piece.edit, piece.at));
        let in_place_bytes = in_place.iter().map(|run| run.old..run.old_end()).collect();
        let (_, runs) = moved.iter().fold(
            (in_place_bytes, Vec::new()),
            |(taken, runs): (Vec<Range<usize>>, Vec<Run>), piece| {
                let parts = piece.run.parts_outside(&taken);
                (taken_with(taken, &parts), [runs, parts].concat())
            },
        );
        runs
    }

    /// One partial `Kept` for each moved edit naming another version than the old text's: the
    /// pieces of its text still in the new text, from that version to the new text.
    fn brought_back(&self, edits: &[Edit], old_version: Version, new_text: NewText) -> Vec<Kept> {
        edits
            .iter()
            .enumerate()
            .filter_map(|(number, edit)| match edit {
                Edit::Moved { from, .. } if *from != old_version => Some((number, *from)),
                _ => None,
            })
            .map(|(number, from)| {
                Kept {
                    from,
                    to: new_text.version,
                    coverage: Coverage::Partial,
                    runs: self
                        .moved_pieces(edits)
                        .filter(|piece| piece.edit == number)
                        .map(|piece| piece.run)
                        .collect(),
                    diffed: Vec::new(),
                    new_len: new_text.len,
                }
                .in_order()
            })
            .collect()
    }

    /// The pieces that moved edits inserted, in the order of the text.
    fn moved_pieces<'a>(&'a self, edits: &'a [Edit]) -> impl Iterator<Item = MovedPiece> + 'a {
        self.placed()
            .filter_map(move |(new, piece)| match piece.source {
                Source::Inserted { edit, at } => match &edits[edit] {
                    Edit::Moved { from, bytes, .. } => Some(MovedPiece {
                        edit,
                        at,
                        from: *from,
                        run: Run {
                            old: bytes.start + at,
                            new,
                            len: piece.len,
                            place: Place::Moved,
                            evidence: Evidence::Moved,
                        },
                    }),
                    _ => None,
                },
                Source::Old { .. } => None,
            })
    }
}

/// `taken` with `parts` added, still sorted.
fn taken_with(taken: Vec<Range<usize>>, parts: &[Run]) -> Vec<Range<usize>> {
    let mut all = taken;
    all.extend(parts.iter().map(|part| part.old..part.old_end()));
    all.sort_by_key(|range| range.start);
    all
}

impl Piece {
    /// The bytes edit number `number` inserted.
    fn inserted_by(number: usize, edit: &Edit) -> Piece {
        Piece {
            source: Source::Inserted {
                edit: number,
                at: 0,
            },
            len: edit.inserted().len(),
        }
    }

    /// The part of this piece, which starts at `start` in the text, that lies in `window`.
    fn within(&self, start: usize, window: Range<usize>) -> Option<Piece> {
        let from = max(start, window.start);
        let to = min(start + self.len, window.end);
        (from < to).then(|| Piece {
            source: self.source.further_on(from - start),
            len: to - from,
        })
    }
}

impl Source {
    /// The source of the byte `by` bytes further on.
    fn further_on(self, by: usize) -> Source {
        match self {
            Source::Old { at } => Source::Old { at: at + by },
            Source::Inserted { edit, at } => Source::Inserted { edit, at: at + by },
        }
    }
}
