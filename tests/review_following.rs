//! What is to review in a file after each change to it: rules 1 to 4 of section 1 of the design "Work with agents".

mod support;

use std::collections::BTreeSet;

use proptest::prelude::*;
use proptest::test_runner::{Config, RngSeed};
use sorcerer_ide::review::{Hunk, HunkNumber, RowSeen, Seen};
use sorcerer_ide::workspace::{Author, LastChange};
use support::document_core::file;
use support::review_core::{FIRST, ReviewCore, second, seen, turned_back};
use support::{A_PATH, VERSION_A};

const PERSON: Author = Author::Person;
const DISK: Author = Author::Disk;

/// Line 36 of version A, and the two lines that session 1 puts in its place.
const LINE_36: &str = "        self.time\n";
const TWO_LINES: &str = "        let time = self.time;\n        time\n";

/// Version A in which session 1 has put two lines in place of line 36.
fn with_two_lines() -> ReviewCore {
    let core = ReviewCore::over(A_PATH, VERSION_A);
    core.replaces(FIRST, A_PATH, LINE_36, TWO_LINES);
    core
}

fn hunk(first_line: usize, new: &str, old: &str) -> (usize, String, String) {
    (first_line, new.to_string(), old.to_string())
}

/// The bytes from the start of `line` to the end of the file, as `dG` takes them out.
fn from_line_to_the_end(core: &ReviewCore, line: usize) -> std::ops::Range<usize> {
    let text = core.text(A_PATH);
    let above = text.split_inclusive('\n').take(line - 1).map(str::len);
    above.sum()..text.len()
}

#[test]
fn an_agents_lines_are_one_hunk_with_the_line_they_stand_for() {
    let core = with_two_lines();

    let hunks = core.hunks(A_PATH);
    assert_eq!(core.in_short(A_PATH), [hunk(36, TWO_LINES, LINE_36)]);
    assert_eq!(hunks[0].number, HunkNumber(1));
    assert_eq!(hunks[0].by, BTreeSet::from([seen(FIRST)]));
    let marked = core.marked(A_PATH);
    assert_eq!((marked.lines, marked.taken_out), (vec![(36, 37)], vec![]));
    assert_eq!(marked.change.number_or_zero(), 1);
}

#[test]
fn the_same_text_put_in_again_is_no_hunk() {
    let core = ReviewCore::over(A_PATH, VERSION_A);

    core.replaces(FIRST, A_PATH, LINE_36, LINE_36);

    assert_eq!(core.in_short(A_PATH), []);
}

#[test]
fn lines_only_taken_out_are_a_hunk_with_no_new_lines() {
    let core = ReviewCore::over(A_PATH, VERSION_A);
    let lines: Vec<&str> = VERSION_A.split_inclusive('\n').collect();
    let at = lines[27..31].concat();

    core.replaces(FIRST, A_PATH, &at, "");

    assert_eq!(core.in_short(A_PATH), [hunk(28, "", &at)]);
    assert_eq!(core.hunks(A_PATH)[0].old.len(), 4);
    let marked = core.marked(A_PATH);
    assert_eq!((marked.lines, marked.taken_out), (vec![], vec![28]));
}

#[test]
fn what_a_second_agent_changes_in_a_hunk_or_beside_it_is_of_both() {
    let core = with_two_lines();

    core.replaces(second(), A_PATH, "        time\n", "        time + 0\n");
    let new = "        let time = self.time;\n        time + 0\n";
    assert_eq!(core.in_short(A_PATH), [hunk(36, new, LINE_36)]);
    let both = BTreeSet::from([seen(FIRST), seen(second())]);
    assert_eq!(core.hunks(A_PATH)[0].by, both);

    let line_35 = "    fn now(&self) -> SystemTime {\n";
    let line_35_now = "    fn now(&self) -> Time {\n";
    core.replaces(second(), A_PATH, line_35, line_35_now);
    let one = hunk(
        35,
        &format!("{line_35_now}{new}"),
        &format!("{line_35}{LINE_36}"),
    );
    assert_eq!(core.in_short(A_PATH), std::slice::from_ref(&one));

    let line_30 = "        Self { time }\n";
    core.replaces(second(), A_PATH, line_30, "        FixedClock { time }\n");
    let above = hunk(30, "        FixedClock { time }\n", line_30);
    assert_eq!(core.in_short(A_PATH), [above, one]);
    let hunks = core.hunks(A_PATH);
    assert_eq!(hunks[0].by, BTreeSet::from([seen(second())]));
}

#[test]
fn an_agent_that_puts_its_own_change_right_again_leaves_nothing() {
    let core = with_two_lines();

    core.replaces(second(), A_PATH, TWO_LINES, LINE_36);

    assert_eq!(core.text(A_PATH), VERSION_A);
    assert_eq!(core.in_short(A_PATH), []);
}

#[test]
fn a_line_that_a_person_types_in_is_reviewed() {
    let core = with_two_lines();
    core.replaces(PERSON, A_PATH, "        time\n", "        time;\n");
    let above = hunk(36, "        let time = self.time;\n", LINE_36);
    assert_eq!(core.in_short(A_PATH), [above]);

    let core = with_two_lines();
    core.replaces(PERSON, A_PATH, "let time", "let mut time");
    assert_eq!(
        core.in_short(A_PATH),
        [hunk(37, "        time\n", LINE_36)],
        "the old line stays with what is left"
    );
}

#[test]
fn a_hunk_that_a_person_takes_out_is_gone() {
    let core = with_two_lines();

    core.replaces(PERSON, A_PATH, "        let time = self.time;\n", "");
    assert_eq!(core.in_short(A_PATH), [hunk(36, "        time\n", LINE_36)]);
    core.replaces(PERSON, A_PATH, "        time\n", "");

    assert_eq!(core.in_short(A_PATH), []);
}

#[test]
fn what_a_person_types_elsewhere_only_moves_the_hunk() {
    let core = with_two_lines();

    core.types(PERSON, A_PATH, 0..0, "x");
    assert_eq!(core.marked(A_PATH).lines, [(36, 37)]);

    let start = core.text(A_PATH).find("        let time").unwrap();
    core.types(PERSON, A_PATH, start..start, "        // Now.\n");
    assert_eq!(core.marked(A_PATH).lines, [(37, 38)]);

    core.replaces(PERSON, A_PATH, "// Now.\n", "// Now.\n        // Then.\n");
    assert_eq!(core.marked(A_PATH).lines, [(38, 39)]);
    core.replaces(
        PERSON,
        A_PATH,
        "        time\n",
        "        time\n        // End.\n",
    );
    assert_eq!(core.marked(A_PATH).lines, [(38, 39)], "a line put below it");
}

#[test]
fn a_line_that_a_person_puts_into_a_hunk_divides_it() {
    let core = with_two_lines();

    core.replaces(
        PERSON,
        A_PATH,
        "self.time;\n",
        "self.time;\n        // Then.\n",
    );

    let above = hunk(36, "        let time = self.time;\n", LINE_36);
    assert_eq!(
        core.in_short(A_PATH),
        [above, hunk(38, "        time\n", "")]
    );
    let hunks = core.hunks(A_PATH);
    assert_ne!(hunks[0].number, hunks[1].number);
}

#[test]
fn what_the_disk_changes_in_a_hunk_is_part_of_it() {
    let core = with_two_lines();
    let on_the_disk = core
        .text(A_PATH)
        .replace("let time = self.time;", "let time=self.time;");

    core.takes_the_disks(DISK, A_PATH, &on_the_disk);

    let new = "        let time=self.time;\n        time\n";
    assert_eq!(core.in_short(A_PATH), [hunk(36, new, LINE_36)]);
    assert_eq!(core.hunks(A_PATH)[0].by, BTreeSet::from([seen(FIRST)]));
}

#[test]
fn what_the_disk_changes_elsewhere_is_not_to_review() {
    let core = with_two_lines();
    let on_the_disk = format!("// New.\n{}", core.text(A_PATH));

    core.takes_the_disks(DISK, A_PATH, &on_the_disk);

    assert_eq!(core.in_short(A_PATH), [hunk(37, TWO_LINES, LINE_36)]);
}

/// `cargo fmt` puts an agent's `use` in its order. No person has seen it.
#[test]
fn an_agents_line_that_the_disk_moves_is_still_to_review() {
    let core = ReviewCore::over(A_PATH, "use a;\nuse m;\nuse p;\n");
    core.types(FIRST, A_PATH, 0..0, "use z;\n");

    core.takes_the_disks(DISK, A_PATH, "use a;\nuse m;\nuse p;\nuse z;\n");

    assert_eq!(core.in_short(A_PATH), [hunk(4, "use z;\n", "")]);
    assert_eq!(core.hunks(A_PATH)[0].by, BTreeSet::from([seen(FIRST)]));
}

/// Two lines that go together are one hunk, also when they are indented anew. The reviewed line that they stood for stays
/// where it was.
#[test]
fn lines_that_the_disk_moves_together_are_one_hunk() {
    let core = ReviewCore::over(A_PATH, "a\nb\nc\nd\ne\nf\n");
    core.replaces(FIRST, A_PATH, "b\n", "one\ntwo\n");

    core.takes_the_disks(DISK, A_PATH, "a\nc\nd\ne\nf\n  one\n  two\n");

    assert_eq!(
        core.in_short(A_PATH),
        [hunk(2, "", "b\n"), hunk(6, "  one\n  two\n", "")]
    );
}

#[test]
fn a_hunk_that_the_disk_takes_away_and_puts_back_is_there_again() {
    let at_the_place = |old: &str, new: &str| {
        let core = ReviewCore::over(A_PATH, VERSION_A);
        core.replaces(FIRST, A_PATH, old, new);
        let (hunks, with_it) = (core.in_short(A_PATH), core.text(A_PATH));
        assert_eq!(hunks.len(), 1);

        core.takes_the_disks(DISK, A_PATH, VERSION_A);
        assert_eq!(core.in_short(A_PATH), [], "nothing differs");
        core.takes_the_disks(DISK, A_PATH, &with_it);
        assert_eq!(core.in_short(A_PATH), hunks);
    };

    at_the_place(LINE_36, TWO_LINES);
    at_the_place(LINE_36, "        self.time\n        // Now.\n");
    at_the_place(LINE_36, "");
}

#[test]
fn a_persons_discard_is_a_persons_change() {
    let core = with_two_lines();

    core.takes_the_disks(PERSON, A_PATH, VERSION_A);

    assert_eq!(core.in_short(A_PATH), []);
}

#[test]
fn an_undo_puts_the_hunk_back_as_it_was() {
    let core = with_two_lines();
    let before = core.hunks(A_PATH);

    core.replaces(PERSON, A_PATH, "        time\n", "        time;\n");
    let after = core.hunks(A_PATH);
    assert_ne!(after, before);

    for _ in 0..2 {
        core.undo();
        assert_eq!(core.hunks(A_PATH), before);
        core.redo();
        assert_eq!(core.hunks(A_PATH), after);
    }
}

#[test]
fn a_hunk_taken_out_with_all_below_it_comes_back() {
    let core = with_two_lines();
    core.replaces(PERSON, A_PATH, "        time\n", "        time;\n");
    let before = core.hunks(A_PATH);
    let to_the_end = from_line_to_the_end(&core, 34);

    core.types(PERSON, A_PATH, to_the_end, "");
    assert_eq!(core.in_short(A_PATH), []);

    core.undo();
    assert_eq!(core.hunks(A_PATH), before);
    core.redo();
    assert_eq!(core.in_short(A_PATH), []);
    core.undo();
    assert_eq!(core.hunks(A_PATH), before);
    core.undo();
    assert_eq!(core.in_short(A_PATH), [hunk(36, TWO_LINES, LINE_36)]);
}

#[test]
fn an_undo_finds_the_place_that_others_have_moved() {
    let core = with_two_lines();
    core.replaces(PERSON, A_PATH, "        time\n", "        time;\n");
    core.types(second(), A_PATH, 0..0, "// New.\n// Newer.\n");

    core.undo();

    let above = hunk(1, "// New.\n// Newer.\n", "");
    assert_eq!(core.in_short(A_PATH), [above, hunk(38, TWO_LINES, LINE_36)]);
}

#[test]
fn an_undo_beside_what_an_agent_changed_since_reviews_nothing() {
    let core = with_two_lines();
    core.replaces(PERSON, A_PATH, "        time\n", "        time;\n");
    core.replaces(second(), A_PATH, "let time", "let mut time");

    core.undo();

    let new = "        let mut time = self.time;\n        time\n";
    let hunks = core.hunks(A_PATH);
    assert_eq!(hunks.len(), 1);
    assert_eq!(
        (hunks[0].first_line, hunks[0].new.concat()),
        (36, new.into())
    );
    assert_eq!(hunks[0].by, BTreeSet::from([seen(FIRST), seen(second())]));
}

#[test]
fn an_undo_beside_lines_that_an_agent_took_out_keeps_their_place() {
    for line in ["a\n", "c\n"] {
        let core = ReviewCore::over(A_PATH, "a\nb\nc\nd\n");
        core.replaces(FIRST, A_PATH, "b\n", "");
        core.replaces(PERSON, A_PATH, line, "");

        core.undo();

        assert_eq!(core.text(A_PATH), "a\nc\nd\n");
        assert_eq!(core.in_short(A_PATH), [hunk(2, "", "b\n")]);
    }
}

/// The redo takes out the first word again. The place of the hunk has as many lines as when the undo put it back, but
/// another text by now, so the hunk is not gone.
#[test]
fn a_redo_beside_what_an_agent_has_put_in_since_hides_nothing() {
    let core = ReviewCore::over(A_PATH, "");
    core.types(FIRST, A_PATH, 0..0, "one");
    core.types(PERSON, A_PATH, 0..3, "");
    core.undo();
    core.types(FIRST, A_PATH, 0..0, "two");

    core.redo();

    assert_eq!(core.in_short(A_PATH), [hunk(1, "two", "")]);
}

#[test]
fn a_last_line_with_no_line_end_is_told_from_one_with_it() {
    let core = ReviewCore::over(A_PATH, "a\nb");

    core.types(FIRST, A_PATH, 3..3, "\nc");

    assert_eq!(core.in_short(A_PATH), [hunk(2, "b\nc", "b")]);
}

/// `o` below an agent's last line, which has no line end and gets one, and `u`.
#[test]
fn a_line_opened_below_an_agents_last_line_does_not_review_it() {
    let core = ReviewCore::over(A_PATH, "a\nb");
    core.replaces(FIRST, A_PATH, "b", "agent");

    core.types(PERSON, A_PATH, 7..7, "\nmine");

    assert_eq!(core.in_short(A_PATH), [hunk(2, "agent\n", "b")]);
    core.undo();
    assert_eq!(core.in_short(A_PATH), [hunk(2, "agent", "b")]);
}

/// `dd` of the last line, which has no line end: the one above loses its own.
#[test]
fn the_last_line_taken_out_does_not_review_the_one_above() {
    let core = ReviewCore::over(A_PATH, "a\nb\nc");
    core.replaces(FIRST, A_PATH, "b", "agent");

    core.types(PERSON, A_PATH, 7..9, "");

    assert_eq!(core.in_short(A_PATH), [hunk(2, "agent", "b\n")]);
    core.undo();
    assert_eq!(core.in_short(A_PATH), [hunk(2, "agent\n", "b\n")]);
}

/// Another program's line ends are no words of a person's, and leave a hunk in one piece.
#[test]
fn a_person_who_changes_only_a_line_end_reviews_nothing() {
    let core = ReviewCore::over(A_PATH, "a\n");
    core.types(FIRST, A_PATH, 2..2, "one\ntwo\nthree\n");

    core.replaces(PERSON, A_PATH, "two\n", "two\r\n");

    assert_eq!(core.in_short(A_PATH), [hunk(2, "one\ntwo\r\nthree\n", "")]);
}

#[test]
fn a_change_is_followed_once_and_one_that_is_missing_is_asked_for() {
    let core = ReviewCore::over(A_PATH, VERSION_A);
    core.types_unfollowed(FIRST, A_PATH, 0..0, "// One.\n");
    let first = core.core.announced.take();
    core.types_unfollowed(FIRST, A_PATH, 0..0, "// Two.\n");
    let second = core.core.announced.take();
    let follow = sorcerer_ide::review::commands::follow_changes::follow_changes;

    follow(&core.review, &second);
    let both = [hunk(1, "// Two.\n// One.\n", "")];
    assert_eq!(core.in_short(A_PATH), both);
    follow(&core.review, &first);
    follow(&core.review, &second);

    assert_eq!(core.in_short(A_PATH), both);
    assert_eq!(core.marked(A_PATH).change, LastChange::of_number_or_zero(2));
}

/// A window that shows the old folder is told of nothing else there: the row to review is at the new path.
#[test]
fn an_agents_rename_tells_of_the_path_it_left_and_a_persons_does_not() {
    for (author, told) in [
        (FIRST, vec![A_PATH, "src/moved.rs"]),
        (Author::Person, vec![]),
    ] {
        let core = ReviewCore::over(A_PATH, VERSION_A);
        let request = sorcerer_ide::workspace::commands::rename_file::RenameFileRequest {
            file: file(A_PATH),
            to: file("src/moved.rs"),
            author,
        };
        let rename = sorcerer_ide::workspace::commands::rename_file::rename_file;
        rename(&core.core.workspace, &request).unwrap();

        let events = core.core.announced.take();
        let follow = sorcerer_ide::review::commands::follow_changes::follow_changes;
        let files: BTreeSet<_> = told.into_iter().map(file).collect();
        assert_eq!(follow(&core.review, &events), files, "{author}");
        assert!(core.hunks(A_PATH).is_empty());
    }
}

/// One step of a random run. A place is a number that is taken as a part of what there is.
#[derive(Clone, Debug)]
enum Step {
    /// Some whole lines are replaced by new ones.
    Lines {
        by: Who,
        at: usize,
        taken: usize,
        put: usize,
    },
    /// Some bytes, which may begin and end within lines, are replaced by `x`, a word of its own or nothing.
    Bytes {
        by: Who,
        at: usize,
        taken: usize,
        with_a_line_end: bool,
    },
    Undo,
    Redo,
    /// The disk takes one line out and puts it in elsewhere, as a formatter does when it sorts.
    Moves {
        from: usize,
        to: usize,
    },
    /// The person accepts the hunks whose bits are set: the first hunk has the lowest bit.
    Accept {
        which: u32,
    },
    Reject {
        which: u32,
    },
}

/// Every hunk.
const ALL: u32 = u32::MAX;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Who {
    First,
    Second,
    Person,
    Disk,
}

impl Who {
    fn author(self) -> Author {
        match self {
            Who::First => FIRST,
            Who::Second => second(),
            Who::Person => PERSON,
            Who::Disk => DISK,
        }
    }
}

fn anybody() -> BoxedStrategy<Who> {
    prop_oneof![
        3 => Just(Who::First),
        2 => Just(Who::Second),
        4 => Just(Who::Person),
        1 => Just(Who::Disk),
    ]
    .boxed()
}

fn agents() -> BoxedStrategy<Who> {
    prop_oneof![Just(Who::First), Just(Who::Second)].boxed()
}

fn a_step(by: BoxedStrategy<Who>) -> impl Strategy<Value = Step> {
    let lines = (by.clone(), any::<usize>(), 0..4usize, 0..4usize);
    let bytes = (by, any::<usize>(), 0..9usize, any::<bool>());
    prop_oneof![
        4 => lines.prop_map(|(by, at, taken, put)| Step::Lines { by, at, taken, put }),
        2 => bytes.prop_map(|(by, at, taken, with_a_line_end)| Step::Bytes { by, at, taken, with_a_line_end }),
        3 => Just(Step::Undo),
        1 => Just(Step::Redo),
    ]
}

fn a_reject() -> impl Strategy<Value = Step> {
    any::<u32>().prop_map(|which| Step::Reject { which })
}

fn a_decision() -> impl Strategy<Value = Step> {
    let accept = any::<u32>().prop_map(|which| Step::Accept { which });
    prop_oneof![1 => accept, 2 => a_reject()]
}

fn a_move() -> impl Strategy<Value = Step> {
    let places = (any::<usize>(), any::<usize>());
    places.prop_map(|(from, to)| Step::Moves { from, to })
}

/// A run over one file whose lines are all different. What an agent puts in has a word of its own, `a7.`, and what the
/// others put in another.
struct Run {
    core: ReviewCore,
    /// What every new line gets: `\n`, or `\r\n` as in a file of Windows.
    line_end: &'static str,
    words: usize,
    /// The words of agents that each step of the history of the document made reviewed, with whether it is made or
    /// undone now.
    looked_at: Vec<(u64, BTreeSet<String>, bool)>,
    /// The words of agents that a person looked at, in a line that the undo of that step left as it was. That can be
    /// only when somebody else has divided the line that the person typed in: the undo reaches one part of it.
    left_alone: BTreeSet<String>,
    /// The words of agents in the hunks that a person accepted. No undo changes that.
    accepted: BTreeSet<String>,
}

impl std::fmt::Debug for Run {
    fn fmt(&self, to: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(to, "{:?}", self.core.text(PATH))
    }
}

/// A file of up to 8 lines, with either line end, where the last line may have none.
fn a_file() -> impl Strategy<Value = Run> {
    let line_end = prop_oneof![3 => Just("\n"), 1 => Just("\r\n")];
    let parts = (0..9usize, any::<bool>(), line_end);
    parts.prop_map(|(count, last_has_an_end, line_end)| {
        Run::of_lines(count, last_has_an_end, line_end)
    })
}

const PATH: &str = "notes.txt";

impl Run {
    fn of_lines(count: usize, last_has_an_end: bool, line_end: &'static str) -> Run {
        let text: String = (0..count)
            .map(|line| format!("line {line}{line_end}"))
            .collect();
        let text = if last_has_an_end {
            text
        } else {
            text.trim_end().to_string()
        };
        Run {
            core: ReviewCore::over(PATH, &text),
            line_end,
            words: 0,
            looked_at: Vec::new(),
            left_alone: BTreeSet::new(),
            accepted: BTreeSet::new(),
        }
    }

    fn word(&mut self, by: Who) -> String {
        self.words += 1;
        let letter = match by {
            Who::First | Who::Second => 'a',
            Who::Person => 'p',
            Who::Disk => 'd',
        };
        format!("{letter}{}.", self.words)
    }

    /// The bytes that `step` replaces, and what it puts there. Nothing for an undo and a redo.
    fn edit(&mut self, step: &Step) -> Option<(Who, std::ops::Range<usize>, String)> {
        let text = self.core.text(PATH);
        let line_end = self.line_end;
        match *step {
            Step::Lines { by, at, taken, put } => {
                let starts = starts_of_lines(&text);
                let first = at % starts.len();
                let end = (first + taken).min(starts.len() - 1);
                let new: String = (0..put).map(|_| self.word(by) + line_end).collect();
                Some((by, starts[first]..starts[end], new))
            }
            Step::Bytes {
                by,
                at,
                taken,
                with_a_line_end,
            } => {
                let start = at % (text.len() + 1);
                let end = (start + taken).min(text.len());
                let new = self.word(by) + if with_a_line_end { line_end } else { "" };
                Some((by, start..end, new))
            }
            Step::Undo
            | Step::Redo
            | Step::Accept { .. }
            | Step::Reject { .. }
            | Step::Moves { .. } => None,
        }
    }

    fn play(&mut self, step: &Step) {
        match step {
            Step::Undo | Step::Redo => return self.turn(matches!(step, Step::Undo)),
            Step::Accept { which } => return self.accepts(*which),
            Step::Reject { which } => return self.rejects(*which),
            Step::Moves { from, to } => return self.moves_a_line(*from, *to),
            Step::Lines { .. } | Step::Bytes { .. } => {}
        }
        let Some((by, range, new)) = self.edit(step) else {
            return;
        };
        let before = self.core.text(PATH);
        if before[range.clone()] == new {
            return;
        }
        let after = format!("{}{new}{}", &before[..range.start], &before[range.end..]);
        match by {
            Who::Disk => self.core.takes_the_disks(DISK, PATH, &after),
            Who::Person => {
                self.types_and_goes_back_and_forth(range, &new);
            }
            Who::First | Who::Second => self.core.types(by.author(), PATH, range, &new),
        }
        assert_eq!(self.core.text(PATH), after);
    }

    /// The disk puts one line elsewhere. A last line with no line end stays without one, whichever line it is then.
    fn moves_a_line(&mut self, from: usize, to: usize) {
        let text = self.core.text(PATH);
        let mut lines: Vec<&str> = text
            .split_inclusive('\n')
            .map(|line| line.trim_end_matches(['\r', '\n']))
            .collect();
        if lines.is_empty() {
            return;
        }
        let moved = lines.remove(from % lines.len());
        lines.insert(to % (lines.len() + 1), moved);
        let last_end = if text.ends_with('\n') {
            self.line_end
        } else {
            ""
        };
        let after = lines.join(self.line_end) + last_end;
        self.core.takes_the_disks(DISK, PATH, &after);
    }

    /// A person's edit, its undo and its redo: the hunks are what they were, each time.
    fn types_and_goes_back_and_forth(&mut self, range: std::ops::Range<usize>, new: &str) {
        let (before, after) = self.does_undoes_and_redoes(|core| {
            core.types(PERSON, PATH, range, new);
        });
        let to_review = words_to_review(&after.1);
        let touched: BTreeSet<String> = agents_words(&before.0)
            .difference(&to_review)
            .cloned()
            .collect();
        let left_as_they_were = words_in_whole_lines_of_both(&before.0, &after.0);
        let was_to_review = words_to_review(&before.1);
        let hidden: Vec<&String> = was_to_review
            .intersection(&left_as_they_were)
            .filter(|word| touched.contains(*word))
            .collect();
        assert_eq!(hidden, [""; 0], "the person typed in none of them");
        self.note(touched);
    }

    /// Has the person do one step of the history, undo it and redo it. The text and the hunks before it and after it.
    fn does_undoes_and_redoes(
        &self,
        step: impl FnOnce(&ReviewCore),
    ) -> ((String, Vec<Hunk>), (String, Vec<Hunk>)) {
        let now = || (self.core.text(PATH), self.core.hunks(PATH));
        let before = now();
        step(&self.core);
        let after = now();
        self.core.undo();
        assert_eq!(now(), before, "after the undo");
        self.core.redo();
        assert_eq!(now(), after, "after the redo");
        (before, after)
    }

    /// The newest step of the history made the `words` of agents reviewed.
    fn note(&mut self, words: BTreeSet<String>) {
        self.core.undo();
        let group = self.core.core.redo().group.0;
        self.core.follow();
        self.looked_at.retain(|(_, _, is_made)| *is_made);
        self.looked_at.push((group, words, true));
    }

    /// The hunks that `which` has a bit for, as a person has read them, and the others. `None` when there are none.
    fn chosen(&self, which: u32) -> Option<(RowSeen, Vec<Hunk>, Vec<Hunk>)> {
        let hunks = self.core.hunks(PATH).into_iter().enumerate();
        let (chosen, others): (Vec<_>, Vec<_>) =
            hunks.partition(|(at, _)| which >> (at % 32) & 1 == 1);
        let without_place = |hunks: Vec<(usize, Hunk)>| hunks.into_iter().map(|(_, hunk)| hunk);
        let (chosen, others): (Vec<Hunk>, Vec<Hunk>) = (
            without_place(chosen).collect(),
            without_place(others).collect(),
        );
        let row = RowSeen {
            file: file(PATH),
            hunks: chosen.iter().map(|hunk| hunk.number).collect(),
            seen: Seen::of(&chosen),
        };
        (!chosen.is_empty()).then_some((row, chosen, others))
    }

    /// The other hunks and the text are what they were.
    fn accepts(&mut self, which: u32) {
        let Some((row, chosen, others)) = self.chosen(which) else {
            return;
        };
        let text = self.core.text(PATH);
        let decided = self.core.accept(std::slice::from_ref(&row));
        assert_eq!(decided.done, [row]);
        assert_eq!(self.core.hunks(PATH), others);
        assert_eq!(self.core.text(PATH), text);
        self.accepted.extend(words_to_review(&chosen));
    }

    /// The reviewed text is what it was, but for line ends that a last line without one needs by now.
    fn rejects(&mut self, which: u32) {
        let Some((row, chosen, others)) = self.chosen(which) else {
            return;
        };
        let (before, after) = self.does_undoes_and_redoes(|core| {
            let rejected = core.reject(std::slice::from_ref(&row));
            assert_eq!(rejected.decided.done, [row]);
        });
        let numbers =
            |hunks: &[Hunk]| -> Vec<HunkNumber> { hunks.iter().map(|hunk| hunk.number).collect() };
        assert_eq!(numbers(&after.1), numbers(&others));
        let reviewed = |(text, hunks): &(String, Vec<Hunk>)| {
            turned_back(text, hunks).replace(['\r', '\n'], "")
        };
        assert_eq!(reviewed(&after), reviewed(&before));
        self.note(BTreeSet::new());
        // An old line is a reviewed one, and may have the word of an agent: a person typed in it.
        let old = chosen.iter().flat_map(|hunk| &hunk.old);
        self.accepted
            .extend(old.flat_map(|line| agents_words(line)));
    }

    fn turn(&mut self, is_undo: bool) {
        let core = &self.core.core;
        let before = self.core.text(PATH);
        let turned = if is_undo {
            core.try_to_undo()
        } else {
            core.try_to_redo()
        };
        self.core.follow();
        let Ok(turned) = turned else {
            return;
        };
        let lines_before: BTreeSet<&str> = before.split_inclusive('\n').collect();
        let after = self.core.text(PATH);
        let same_lines = after
            .split_inclusive('\n')
            .filter(|line| lines_before.contains(line));
        let same_words: BTreeSet<String> = same_lines.flat_map(agents_words).collect();
        for (group, words, is_made) in &mut self.looked_at {
            if *group == turned.group.0 {
                *is_made = !is_undo;
                self.left_alone
                    .extend(words.intersection(&same_words).cloned());
            }
        }
    }

    /// - The hunks are down the file, none in another, and their new lines are the file's.
    /// - Each word of an agent is in a hunk, unless a person looked at it by a step that is not undone.
    fn check(&self) {
        let text = self.core.text(PATH);
        let hunks = self.core.hunks(PATH);
        let lines: Vec<&str> = text.split_inclusive('\n').collect();
        let mut above = 1;
        for hunk in &hunks {
            assert!(hunk.first_line >= above, "{hunks:?}");
            above = hunk.first_line + hunk.new.len();
            assert_eq!(hunk.new, lines[hunk.first_line - 1..above - 1]);
            assert_ne!(hunk.new, hunk.old);
        }
        let numbers: BTreeSet<_> = hunks.iter().map(|hunk| hunk.number).collect();
        assert_eq!(numbers.len(), hunks.len(), "each has a number of its own");
        let made = self.looked_at.iter().filter(|(_, _, is_made)| *is_made);
        let looked_at: BTreeSet<_> = made.flat_map(|(_, words, _)| words.clone()).collect();
        let to_review = words_to_review(&hunks);
        let unseen: Vec<_> = agents_words(&text)
            .into_iter()
            .filter(|word| !to_review.contains(word) && !looked_at.contains(word))
            .filter(|word| !self.left_alone.contains(word) && !self.accepted.contains(word))
            .collect();
        assert_eq!(unseen, [""; 0], "in {text:?} with {hunks:?}");
    }
}

fn starts_of_lines(text: &str) -> Vec<usize> {
    let ends = text.match_indices('\n').map(|(at, _)| at + 1);
    let starts: BTreeSet<usize> = [0, text.len()].into_iter().chain(ends).collect();
    starts.into_iter().collect()
}

/// The words of agents in `text`, each whole.
fn agents_words(text: &str) -> BTreeSet<String> {
    let words = text.match_indices('a').filter_map(|(at, _)| {
        let end = at + text[at..].find('.')?;
        let is_number = end > at + 1 && text[at + 1..end].bytes().all(|it| it.is_ascii_digit());
        is_number.then(|| text[at..=end].to_string())
    });
    words.collect()
}

fn words_to_review(hunks: &[sorcerer_ide::review::Hunk]) -> BTreeSet<String> {
    let new = hunks.iter().flat_map(|hunk| &hunk.new);
    new.flat_map(|line| agents_words(line)).collect()
}

/// The words of agents in the lines of `before` that are in `after` as well, whatever their line end.
fn words_in_whole_lines_of_both(before: &str, after: &str) -> BTreeSet<String> {
    let bare = |text: &str| -> BTreeSet<String> {
        let lines = text.split('\n');
        lines
            .map(|line| line.trim_end_matches('\r').to_string())
            .collect()
    };
    let in_both = &bare(before) & &bare(after);
    in_both.iter().flat_map(|line| agents_words(line)).collect()
}

fn config() -> Config {
    Config {
        rng_seed: RngSeed::Fixed(20_261_229),
        failure_persistence: None,
        ..Config::default()
    }
}

proptest! {
    #![proptest_config(config())]

    /// Two agents, a person and the disk change a file in any way, and the person undoes, redoes, accepts and rejects.
    #[test]
    fn no_change_by_an_agent_goes_unshown(
        mut run in a_file(),
        steps in prop::collection::vec(
            prop_oneof![9 => a_step(anybody()), 2 => a_decision(), 1 => a_move()],
            1..25,
        ),
    ) {
        for step in &steps {
            run.play(step);
            run.check();
        }
    }

    /// With agents alone, the reviewed text is the text from before them, byte for byte, and a reject of all gives it.
    #[test]
    fn what_agents_do_leaves_the_reviewed_text_as_it_was(
        mut run in a_file(),
        steps in prop::collection::vec(a_step(agents()), 1..25),
    ) {
        let before = run.core.text(PATH);
        for step in &steps {
            run.play(step);
            run.check();
            assert_eq!(turned_back(&run.core.text(PATH), &run.core.hunks(PATH)), before);
        }
        run.play(&Step::Reject { which: ALL });
        assert_eq!(run.core.text(PATH), before);
    }

    /// Where a person and the disk change only lines that are in no hunk, the reviewed text is what their changes alone
    /// would have made, also after an undo and a redo. A reject does not change it, and one of all makes it the text.
    #[test]
    fn the_reviewed_text_is_the_text_without_the_agents(
        steps in prop::collection::vec(prop_oneof![5 => a_step(anybody()), 1 => a_reject()], 1..25),
    ) {
        let mut run = Run::of_lines(8, true, "\n");
        let mut alone = Alone::of(&run.core.text(PATH));
        for step in steps.iter().chain([&Step::Reject { which: ALL }]) {
            match step {
                Step::Lines { by: by @ (Who::Person | Who::Disk), at, put, .. } => {
                    alone.changes_a_line(&mut run, *by, *at, *put);
                }
                Step::Bytes { by: Who::Person | Who::Disk, .. } => {}
                Step::Undo | Step::Redo => alone.turns(&run, matches!(step, Step::Undo)),
                _ => run.play(step),
            }
            let hunks = run.core.hunks(PATH);
            assert_eq!(turned_back(&run.core.text(PATH), &hunks), alone.lines.concat());
        }
        assert_eq!(run.core.text(PATH), alone.lines.concat());
    }
}

/// The lines of a file as the person and the disk alone would have them. All are different.
struct Alone {
    lines: Vec<String>,
    /// By the group of a person's step: the line that it changed, and what it made of it.
    steps: Vec<(u64, String, String)>,
}

impl Alone {
    fn of(text: &str) -> Alone {
        Alone {
            lines: text.split_inclusive('\n').map(String::from).collect(),
            steps: Vec::new(),
        }
    }

    /// A line that is in no hunk gets a word, and `put` new lines below it.
    fn changes_a_line(&mut self, run: &mut Run, by: Who, at: usize, put: usize) {
        let text = run.core.text(PATH);
        let hunks = run.core.hunks(PATH);
        let is_in_none = |line: &usize| {
            let of = |hunk: &sorcerer_ide::review::Hunk| {
                hunk.first_line..hunk.first_line + hunk.new.len()
            };
            !hunks.iter().any(|hunk| of(hunk).contains(&(line + 1)))
        };
        let lines: Vec<&str> = text.split_inclusive('\n').collect();
        let outside: Vec<usize> = (0..lines.len()).filter(is_in_none).collect();
        if outside.is_empty() {
            return;
        }
        let line = outside[at % outside.len()];
        let old = lines[line].to_string();
        let more: String = (0..put).map(|_| run.word(by) + "\n").collect();
        let new = format!("{}{}\n{more}", old.trim_end(), run.word(by));
        let start: usize = lines[..line].iter().map(|line| line.len()).sum();
        if by == Who::Disk {
            let after = format!("{}{new}{}", &text[..start], &text[start + old.len()..]);
            run.core.takes_the_disks(DISK, PATH, &after);
        } else {
            run.core.types(PERSON, PATH, start..start + old.len(), &new);
            run.core.undo();
            let group = run.core.core.redo().group.0;
            run.core.follow();
            self.steps.push((group, old.clone(), new.clone()));
        }
        self.puts(&old, &new);
    }

    fn puts(&mut self, old: &str, new: &str) {
        let old: Vec<String> = old.split_inclusive('\n').map(String::from).collect();
        let first = self.lines.iter().position(|line| *line == old[0]).unwrap();
        assert_eq!(self.lines[first..first + old.len()], old);
        let new = new.split_inclusive('\n').map(String::from);
        self.lines.splice(first..first + old.len(), new);
    }

    fn turns(&mut self, run: &Run, is_undo: bool) {
        let core = &run.core.core;
        let turned = if is_undo {
            core.try_to_undo()
        } else {
            core.try_to_redo()
        };
        run.core.follow();
        let Ok(turned) = turned else {
            return;
        };
        let step = self.steps.iter().find(|step| step.0 == turned.group.0);
        // A step that is not here is a reject, which changes nothing that is reviewed.
        let Some((_, old, new)) = step.cloned() else {
            return;
        };
        if is_undo {
            self.puts(&new, &old);
        } else {
            self.puts(&old, &new);
        }
    }
}
