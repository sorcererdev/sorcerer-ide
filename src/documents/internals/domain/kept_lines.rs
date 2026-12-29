//! The lines of a stretch that a guessed change kept whole. Only on those has an edit from before still a
//! place.

use std::cmp::max;
use std::iter;
use std::ops::Range;

use crate::kernel::edit::Edit;
use crate::kernel::text::Text;
use crate::workspace::ChangeMade;

/// The lines of a stretch that one change kept whole.
///
/// A guess says only which bytes went and came. Those it kept may be alike by chance: when `one();` became
/// `and_more();`, the diff kept the `n` and the `e`, and a key from beside the `n` does not belong in
/// `and_more`. A whole line is not alike by chance as easily, and it is what a person sees.
///
/// A line is measured in the text before the change, with its line end. It is kept when no byte of it was
/// replaced, no text was put strictly inside it, and it begins a line still. So lines put in above it or below
/// it leave it kept, and a text put on the same line does not. What is put or taken at the end of the file's
/// text touches the last line, which has no line end of its own.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeptLines {
    runs: Vec<Run>,
    /// The bytes of the stretch before the change.
    before: Range<usize>,
    /// Those after it.
    after: Range<usize>,
}

/// Lines next to each other that were kept with nothing put between them.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Run {
    /// The places on them in the file's text before the change. The place after the last byte of the text is
    /// on its last line.
    places: Range<usize>,
    /// Where the first of those places is in the text after it.
    first_is_at: usize,
}

impl KeptLines {
    /// The lines that `change` kept of the stretch that was at `before` and is at `after` now.
    ///
    /// Say `one();` is changed in `fn a() {`, `one();`, `two();`, `}`. Then two runs were kept: the line of
    /// `fn a`, and the two lines from `two();` on.
    pub fn of(change: &ChangeMade, before: &Range<usize>, after: &Range<usize>) -> KeptLines {
        let first = line_at(&change.before, before.start).start;
        let end = line_at(&change.before, before.end).end;
        KeptLines {
            runs: runs_kept(change, &(first..end)),
            before: before.clone(),
            after: after.clone(),
        }
    }

    /// Where `range`, counted from the first byte of the stretch before the change, is after it. `None` when
    /// a line of its bytes was not kept, when a text was put between two of its lines, and when its place is
    /// outside the stretch now.
    ///
    /// A range with no bytes is on the line that its place is on. The place at the stretch's end is on the
    /// stretch's last line, just after its line end: what is typed there goes below that line.
    pub fn where_is(&self, range: &Range<usize>) -> Option<Range<usize>> {
        let place = self.before.start + range.start;
        let is_below_its_line = place == self.before.end && !self.before.is_empty();
        let first = if is_below_its_line { place - 1 } else { place };
        let last = max(first, (place + range.len()).saturating_sub(1));
        let mut runs = self.runs.iter();
        let run = runs.find(|run| run.places.contains(&first) && run.places.contains(&last))?;
        let start = run.first_is_at + place - run.places.start;
        let end = start + range.len();
        let is_in_the_stretch = self.after.start <= start && end <= self.after.end;
        is_in_the_stretch.then(|| start - self.after.start..end - self.after.start)
    }
}

/// The runs of whole lines that `change` kept among the places `lines`, from the top down.
fn runs_kept(change: &ChangeMade, lines: &Range<usize>) -> Vec<Run> {
    let gaps: Vec<Gap> = iter::once(Gap::at_the_top())
        .chain(gaps_that_reach(change, lines))
        .collect();
    let ends = gaps.iter().skip(1).map(|gap| gap.broken.start);
    let ends = ends.chain(iter::once(lines.end));
    gaps.iter()
        .zip(ends)
        .filter_map(|(gap, end)| gap.lines_behind_it(change, &(lines.start..end)))
        .collect()
}

/// Lines that one edit broke, and where what was behind it is after the change.
struct Gap {
    /// The places on those lines. There are none when whole lines were put between two others.
    broken: Range<usize>,
    /// The first place behind the bytes that the edit replaced, in the text before the change.
    behind: usize,
    /// Where that place is in the text after it.
    behind_is_at: usize,
}

impl Gap {
    fn at_the_top() -> Gap {
        Gap {
            broken: 0..0,
            behind: 0,
            behind_is_at: 0,
        }
    }

    /// The lines from this gap to the place `among.end`, those before `among.start` left out. A text that was
    /// put before the first of them without a line end took that line into its own, and it is not kept.
    fn lines_behind_it(&self, change: &ChangeMade, among: &Range<usize>) -> Option<Run> {
        let from = max(self.broken.end, among.start);
        if from >= among.end {
            return None;
        }
        let is_at = |place: usize| self.behind_is_at + place - self.behind;
        let begins_a_line = line_at(&change.text, is_at(from)).start == is_at(from);
        let first = if begins_a_line {
            from
        } else {
            line_at(&change.before, from).end
        };
        (first < among.end).then(|| Run {
            places: first..among.end,
            first_is_at: is_at(first),
        })
    }
}

/// The gaps that the edits of `change` made, down to the last that reaches `lines`. Of an edit that ends above
/// them only the bytes it replaced count, not their lines.
fn gaps_that_reach(change: &ChangeMade, lines: &Range<usize>) -> impl Iterator<Item = Gap> {
    let replaced = replaced_in_the_text_before(&change.edits).into_iter();
    let that_reach_them = replaced
        .zip(&change.edits)
        .take_while(|(replaced, _)| replaced.start < lines.end);
    that_reach_them.map(|(replaced, edit)| Gap {
        behind: replaced.end,
        behind_is_at: edit.replaced().start + edit.inserted().len(),
        broken: if replaced.end < lines.start {
            replaced
        } else {
            lines_broken_at(&change.before, &replaced)
        },
    })
}

/// What each of `edits` replaced, in the text before all of them. They are in order from the top.
fn replaced_in_the_text_before(edits: &[Edit]) -> Vec<Range<usize>> {
    let (mut put_in, mut taken_out) = (0, 0);
    let ranges = edits.iter().map(|edit| {
        let replaced = edit.replaced();
        let start = replaced.start + taken_out - put_in;
        put_in += edit.inserted().len();
        taken_out += replaced.len();
        start..start + replaced.len()
    });
    ranges.collect()
}

/// The places on the lines of `text` that an edit of `replaced` breaks: each line with a byte in it, or the
/// one that it is strictly inside of. At the start of a line an edit that replaces nothing breaks none.
fn lines_broken_at(text: &Text, replaced: &Range<usize>) -> Range<usize> {
    let last = line_at(text, replaced.end);
    let spares_the_last = last.start == replaced.end && replaced.end < text.len();
    let end = if spares_the_last {
        replaced.end
    } else {
        last.end
    };
    line_at(text, replaced.start).start..end
}

/// The places on the line of `text` that `place` is on, its line end with them. The last line has the place
/// after the last byte too.
fn line_at(text: &Text, place: usize) -> Range<usize> {
    let line = text
        .line_column(place)
        .expect("the place lies inside the text, on a character boundary")
        .line;
    let start_of = |line: usize| text.start_of_line(line);
    let start = start_of(line).expect("the text has the line of its own place");
    start..start_of(line + 1).unwrap_or(text.len() + 1)
}
