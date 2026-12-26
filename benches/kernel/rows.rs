//! The eight rows of the table: what each function is timed on, and its budget.

use std::ops::Range;
use std::time::Duration;

use sorcerer_ide::kernel::carry::carry;
use sorcerer_ide::kernel::diff::diff;
use sorcerer_ide::kernel::edit::{Change, Edit};
use sorcerer_ide::kernel::kept::Kept;
use sorcerer_ide::kernel::text::Text;
use sorcerer_ide::kernel::tree::{Parse, Tree};

use crate::harness::{self, Result};
use crate::rust_spans::{Spans, spans_of};

// Budgets for the 99th percentile: three times the worst p99 of three runs on the reference
// machine, rounded up to two significant figures, and never below 5 µs, because a developer's
// machine cannot hold a budget tighter than that (docs/measurements/2026-12-23-kernel.md).
const APPLY_ONE_EDIT: Duration = Duration::from_micros(5);
const KEPT_BYTES_OF_ONE_TYPED_EDIT: Duration = Duration::from_micros(370);
const MOVE_A_POSITION: Duration = Duration::from_micros(5);
const FOLLOW_A_RANGE: Duration = Duration::from_micros(5);
const BUILD_A_TREE: Duration = Duration::from_micros(9_800);
const CARRY_AFTER_A_TYPED_EDIT: Duration = Duration::from_millis(5);
const DIFF_THEN_CARRY: Duration = Duration::from_micros(6_100);
const KEPT_BYTES_OF_A_LARGE_DIFF: Duration = Duration::from_millis(3);
/// Runs of each function that are timed, after the warm-up.
const TIMED_RUNS: usize = 300;

/// Cursors moved in one timed run of the row `move a position`, and ranges followed in one of the
/// row `follow a range`. They are timed so many at a time because one call is shorter
/// than the clock's tick.
const CURSORS: usize = 1000;

/// The length of each range of the row `follow a range`.
const RANGE_BYTES: usize = 50;

/// Everything the rows share, made once and outside every timing.
pub struct Sample {
    source: String,
    text: Text,
    spans: Spans,
    tree: Tree,
    /// Where the typed character goes: the start of the middle line.
    middle: usize,
    lines: usize,
}

impl Sample {
    pub fn new(source: &str) -> Sample {
        let text = Text::new(source);
        let found = spans_of(source);
        let tree = Tree::build(&text, &found.as_kinds(), Parse::Clean).expect("the spans nest");
        let lines = source.lines().count();
        let middle = text.start_of_line(lines / 2 + 1).expect("the middle line");
        Sample {
            source: source.to_string(),
            text,
            spans: found,
            tree,
            middle,
            lines,
        }
    }

    /// The file's size, lines and nodes, printed before the table.
    pub fn description(&self) -> String {
        format!(
            "file: {} bytes, {} lines, {} nodes",
            self.source.len(),
            self.lines,
            self.tree.nodes().len()
        )
    }

    /// The change a keystroke makes: one space typed at the start of the middle line.
    fn keystroke(&self) -> Change {
        Change {
            edits: vec![Edit::Exact {
                range: self.middle..self.middle,
                text: " ".to_string(),
            }],
        }
    }

    /// The file with one line changed on disk: a comment added at the end of the middle line.
    fn changed_on_disk(&self) -> Text {
        let line_end = self.source[self.middle..]
            .find('\n')
            .map_or(self.source.len(), |at| self.middle + at);
        let changed = self.text.replace(line_end..line_end, " // edited");
        changed.expect("the middle line ends inside the text")
    }

    /// The file with every other line changed on disk: a comment added at the end of the first
    /// line, the third, and so on, so the diff has one edit for each.
    fn every_other_line_changed_on_disk(&self) -> Text {
        let changed: String = self
            .source
            .split_inclusive('\n')
            .enumerate()
            .map(
                |(number, line)| match (number % 2, line.strip_suffix('\n')) {
                    (0, Some(without_end)) => format!("{without_end} // edited\n"),
                    (0, None) => format!("{line} // edited"),
                    _ => line.to_string(),
                },
            )
            .collect();
        Text::new(&changed)
    }

    fn tree_of(&self, text: &Text) -> Tree {
        let found = spans_of(&text.to_string());
        Tree::build(text, &found.as_kinds(), Parse::Clean).expect("the spans nest")
    }
}

pub fn measure_all(sample: &Sample) -> Vec<Result> {
    vec![
        apply_one_edit(sample),
        kept_bytes_of_one_typed_edit(sample),
        move_a_position(sample),
        follow_a_range(sample),
        build_a_tree(sample),
        carry_after_a_typed_edit(sample),
        diff_then_carry(sample),
        kept_bytes_of_a_large_diff(sample),
    ]
}

/// Times `Text::replace` of the keystroke's one character.
fn apply_one_edit(sample: &Sample) -> Result {
    measure(
        "apply one edit",
        APPLY_ONE_EDIT,
        || (),
        |()| sample.text.replace(sample.middle..sample.middle, " "),
    )
}

/// Times `Kept::of_change` for the same keystroke: the new text, its version and its kept bytes.
/// The old text's version was read before, as it is when the old text was the last change's
/// new text.
fn kept_bytes_of_one_typed_edit(sample: &Sample) -> Result {
    let change = sample.keystroke();
    sample.text.version();
    measure(
        "kept bytes of one typed edit",
        KEPT_BYTES_OF_ONE_TYPED_EDIT,
        || (),
        |()| Kept::of_change(&sample.text, &change),
    )
}

/// Times `Kept::move_position` over 1,000 cursors spread through the file, in one batch per
/// run, and reports one call.
fn move_a_position(sample: &Sample) -> Result {
    let kept = Kept::of_change(&sample.text, &sample.keystroke())
        .expect("the keystroke applies")
        .kept;
    let cursors: Vec<usize> = (0..CURSORS)
        .map(|n| sample.text.len() * n / CURSORS)
        .collect();
    let moved_all = |()| {
        cursors
            .iter()
            .map(|&cursor| kept.move_position(cursor))
            .sum::<usize>()
    };
    measure("move a position", MOVE_A_POSITION, || (), moved_all).per_call(CURSORS as u32)
}

/// Times `Kept::follow_range` over 1,000 ranges of 50 bytes spread through the file, in one batch
/// per run, and reports one call.
fn follow_a_range(sample: &Sample) -> Result {
    let kept = Kept::of_change(&sample.text, &sample.keystroke())
        .expect("the keystroke applies")
        .kept;
    let ranges: Vec<Range<usize>> = (0..CURSORS)
        .map(|n| (sample.text.len() - RANGE_BYTES) * n / CURSORS)
        .map(|start| start..start + RANGE_BYTES)
        .collect();
    let followed_all = |()| {
        ranges
            .iter()
            .map(|range| kept.follow_range(range.clone()).range.start)
            .sum::<usize>()
    };
    measure("follow a range", FOLLOW_A_RANGE, || (), followed_all).per_call(CURSORS as u32)
}

/// Times `Tree::build` on the whole file, the spans having been collected before.
fn build_a_tree(sample: &Sample) -> Result {
    let spans = sample.spans.as_kinds();
    measure(
        "build a tree",
        BUILD_A_TREE,
        || (),
        |()| Tree::build(&sample.text, &spans, Parse::Clean),
    )
}

/// Times `carry` from the old tree to the tree of the typed text, with the kept bytes of the
/// keystroke and both trees ready.
fn carry_after_a_typed_edit(sample: &Sample) -> Result {
    let applied =
        Kept::of_change(&sample.text, &sample.keystroke()).expect("the keystroke applies");
    let new_tree = sample.tree_of(&applied.text);
    measure(
        "carry after a typed edit",
        CARRY_AFTER_A_TYPED_EDIT,
        || (),
        |()| carry(&sample.tree, &new_tree, &applied.kept),
    )
}

/// Times `diff`, `Kept::of_change` and `carry` together for one line changed on disk, with both
/// trees ready.
fn diff_then_carry(sample: &Sample) -> Result {
    let new_text = sample.changed_on_disk();
    let new_tree = sample.tree_of(&new_text);
    measure(
        "diff, then carry",
        DIFF_THEN_CARRY,
        || (),
        |()| {
            let change = diff(&sample.text, &new_text);
            let applied = Kept::of_change(&sample.text, &change).expect("the diff applies");
            carry(&sample.tree, &new_tree, &applied.kept)
        },
    )
}

/// Times `Kept::of_change` for the diff of the file and the file with every other line changed
/// on disk: 2,500 edits for the generated file. The diff was worked out before, and the old
/// text's version read.
fn kept_bytes_of_a_large_diff(sample: &Sample) -> Result {
    let change = diff(&sample.text, &sample.every_other_line_changed_on_disk());
    sample.text.version();
    measure(
        "kept bytes of a large diff",
        KEPT_BYTES_OF_A_LARGE_DIFF,
        || (),
        |()| Kept::of_change(&sample.text, &change),
    )
}

/// `harness::measure` with the runs of this table.
fn measure<Input, Output>(
    name: &str,
    budget: Duration,
    prepare: impl FnMut() -> Input,
    run: impl FnMut(Input) -> Output,
) -> Result {
    harness::measure(name, budget, TIMED_RUNS, prepare, run)
}

impl Result {
    /// The same result for one call, when each timed run made `calls` of them. The clock ticks
    /// in tens of nanoseconds, so a call shorter than that is timed in a batch.
    fn per_call(self, calls: u32) -> Result {
        Result {
            median: self.median / f64::from(calls),
            p99: self.p99 / f64::from(calls),
            worst: self.worst / f64::from(calls),
            ..self
        }
    }
}
