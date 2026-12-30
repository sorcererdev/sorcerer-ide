//! What is to review as a person reads it, and what they accept and reject of it: rules 5 and 6 of section 1 of the design
//! "Work with agents".

mod support;

use std::time::{Duration, UNIX_EPOCH};

use sorcerer_ide::agents::commands::close_session::{CloseSessionRequest, close_session};
use sorcerer_ide::review::{AgentSeen, RowIs, RowSeen};
use sorcerer_ide::workspace::{Author, SessionNumber};
use support::review_core::{FIRST, ReviewCore, second, seen};
use support::{A_PATH, VERSION_A};

const PERSON: Author = Author::Person;

/// Line 29 and line 36 of version A, and what the agents put in their places.
const LINE_29: &str = "        Self { time }\n";
const OTHER_29: &str = "        FixedClock { time }\n";
const LINE_36: &str = "        self.time\n";
const TWO_LINES: &str = "        let time = self.time;\n        time\n";
/// What a row is, such as `fn now`, and its first and its last line.
type RowInShort = (String, (usize, usize));

/// Version A in which session 1 has put two lines in place of line 36.
fn with_two_lines() -> ReviewCore {
    let core = ReviewCore::over(A_PATH, VERSION_A);
    core.replaces(FIRST, A_PATH, LINE_36, TWO_LINES);
    core
}

/// The same once session 2 has changed the line in `at`.
fn with_both_changed() -> ReviewCore {
    let core = with_two_lines();
    core.replaces(second(), A_PATH, LINE_29, OTHER_29);
    core
}

fn read(core: &ReviewCore, name: &str) -> RowSeen {
    core.row(name).as_seen()
}

fn read_all(core: &ReviewCore) -> Vec<RowSeen> {
    core.rows().iter().map(|row| row.as_seen()).collect()
}

/// The agents of each group, and what its rows are and on which lines.
fn groups(core: &ReviewCore) -> Vec<(Vec<AgentSeen>, Vec<RowInShort>)> {
    let groups = core.to_review().groups.into_iter();
    groups
        .map(|group| {
            let rows = group.rows.into_iter().map(|row| {
                let what = match row.what {
                    RowIs::Definition { word, name } => format!("{word} {name}"),
                    RowIs::RestOfFile => "the rest".to_string(),
                    of_a_whole_file => panic!("{of_a_whole_file:?}"),
                };
                (what, row.lines)
            });
            let by = group.by.iter().map(|agent| agent.agent).collect();
            (by, rows.collect())
        })
        .collect()
}

fn row(what: &str, lines: (usize, usize)) -> RowInShort {
    (what.to_string(), lines)
}

// The list

#[test]
fn a_row_is_the_definition_that_the_lines_are_in() {
    let core = with_two_lines();

    assert_eq!(
        groups(&core),
        [(vec![seen(FIRST)], vec![row("fn now", (35, 38))])]
    );
    let by = &core.to_review().groups[0].by[0];
    assert_eq!(by.client.as_deref(), Some("claude-code 2.1"));
    assert_eq!(by.first_change, UNIX_EPOCH + Duration::from_secs(1_000));
}

#[test]
fn the_rows_are_in_a_group_for_each_set_of_agents() {
    let core = with_both_changed();
    let (one, two) = (seen(FIRST), seen(second()));
    let (at, now) = (row("fn at", (28, 31)), row("fn now", (35, 38)));
    assert_eq!(
        groups(&core),
        [
            (vec![one], vec![now.clone()]),
            (vec![two], vec![at.clone()])
        ]
    );

    core.replaces(second(), A_PATH, "        time\n", "        time + ZERO\n");

    assert_eq!(
        groups(&core),
        [(vec![one, two], vec![now]), (vec![two], vec![at])]
    );
}

#[test]
fn what_is_in_no_definition_is_the_rest_of_the_file() {
    let core = ReviewCore::over("notes.txt", "one\ntwo\nthree\n");
    core.replaces(FIRST, "notes.txt", "one\n", "1\n");
    core.replaces(FIRST, "notes.txt", "three\n", "3\n4\n");

    assert_eq!(groups(&core)[0].1, [row("the rest", (1, 4))]);
}

#[test]
fn a_file_that_does_not_parse_is_one_row() {
    let core = with_both_changed();

    core.replaces(FIRST, A_PATH, "    fn now(", "    fn now((");

    assert_eq!(core.rows().len(), 1);
    assert_eq!(core.rows()[0].what, RowIs::RestOfFile);
}

#[test]
fn a_change_that_nobody_followed_yet_is_in_the_list() {
    let core = with_two_lines();
    let at = core.text(A_PATH).find(LINE_29).unwrap();
    core.types_unfollowed(second(), A_PATH, at..at + LINE_29.len(), OTHER_29);

    let rows = read_all(&core);

    assert_eq!(rows.len(), 2);
    core.follow();
    assert_eq!(read_all(&core), rows, "with the same numbers");
}

#[test]
fn a_change_followed_after_its_session_closed_has_the_name() {
    let core = ReviewCore::over(A_PATH, VERSION_A);
    let start = VERSION_A.find(LINE_36).unwrap();
    let line_36 = start..start + LINE_36.len();
    core.types_unfollowed(FIRST, A_PATH, line_36, TWO_LINES);
    let session = SessionNumber::FIRST;
    close_session(&core.agents, &CloseSessionRequest { session });
    core.follow();

    let by = &core.to_review().groups[0].by[0];
    assert_eq!(by.client.as_deref(), Some("claude-code 2.1"));
}

// Accept

#[test]
fn what_is_accepted_is_reviewed_and_an_undo_does_not_bring_it_back() {
    let core = with_two_lines();
    core.replaces(PERSON, A_PATH, LINE_29, OTHER_29);
    let text = core.text(A_PATH);

    let decided = core.accept(&[read(&core, "now")]);

    assert_eq!((decided.done.len(), decided.changed.len()), (1, 0));
    assert_eq!(core.rows(), []);
    assert_eq!(core.text(A_PATH), text);
    core.undo();
    assert_eq!(core.text(A_PATH), VERSION_A.replace(LINE_36, TWO_LINES));
    assert_eq!(core.rows(), []);
}

#[test]
fn a_row_that_changed_since_it_was_read_is_not_accepted() {
    let core = with_both_changed();
    let rows = [read(&core, "at"), read(&core, "now")];
    core.types_unfollowed(FIRST, A_PATH, 0..0, "// Moves all.\n");
    let time = core.text(A_PATH).find("        time\n").unwrap();
    core.types_unfollowed(FIRST, A_PATH, time..time, "        // Not read.\n");

    let decided = core.accept(&rows);

    assert_eq!(decided.done, rows[..1]);
    assert_eq!(decided.changed, rows[1..]);
    core.follow();
    let left: Vec<RowIs> = core.rows().into_iter().map(|row| row.what).collect();
    assert_eq!(left.len(), 2, "the first line and `now`: {left:?}");
    // Nothing is accepted twice.
    assert_eq!(core.accept(&rows[..1]).changed, rows[..1]);
}

// Reject

#[test]
fn what_is_rejected_is_the_text_from_before_and_an_undo_has_the_hunk_again() {
    let core = with_two_lines();
    let (text, hunks) = (core.text(A_PATH), core.hunks(A_PATH));

    let rejected = core.reject(&[read(&core, "now")]);

    assert_eq!(rejected.decided.changed, []);
    assert_eq!(rejected.typed.unwrap().files.len(), 1);
    assert_eq!(core.text(A_PATH), VERSION_A);
    assert_eq!(core.hunks(A_PATH), []);
    for _ in 0..2 {
        core.undo();
        assert_eq!(core.text(A_PATH), text);
        assert_eq!(core.hunks(A_PATH), hunks);
        core.redo();
        assert_eq!(core.text(A_PATH), VERSION_A);
        assert_eq!(core.hunks(A_PATH), []);
    }
}

#[test]
fn lines_that_were_taken_out_come_back_once() {
    let core = ReviewCore::over(A_PATH, VERSION_A);
    let text = core.text(A_PATH);
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    core.replaces(FIRST, A_PATH, &lines[26..30].concat(), "");
    let without = core.text(A_PATH);

    core.reject(&read_all(&core));

    assert_eq!(core.text(A_PATH), VERSION_A);
    assert_eq!(core.rows(), []);
    core.undo();
    assert_eq!(core.text(A_PATH), without);
    assert_eq!(core.rows().len(), 1);
    core.redo();
    assert_eq!(core.text(A_PATH), VERSION_A);
}

/// Lines 2 to 4 come back by a reject, an agent takes out the line below them, and the reject is undone. Then two hunks
/// with no lines of their own are at line 2, and the one of the lines 2 to 4 is still the upper one.
#[test]
fn hunks_that_only_took_lines_out_keep_their_order() {
    let core = ReviewCore::over("notes.txt", "1\n2\n3\n4\n5\n6\n");
    core.replaces(FIRST, "notes.txt", "2\n3\n4\n", "");
    core.reject(&read_all(&core));
    core.replaces(second(), "notes.txt", "5\n", "");

    core.undo();

    assert_eq!(core.text("notes.txt"), "1\n6\n");
    let taken_out = core.in_short("notes.txt").into_iter().map(|hunk| hunk.2);
    assert_eq!(taken_out.collect::<String>(), "2\n3\n4\n5\n");
}

#[test]
fn a_line_that_the_person_typed_in_stays() {
    let core = with_two_lines();
    core.replaces(PERSON, A_PATH, "        time\n", "        time // mine\n");

    core.reject(&[read(&core, "now")]);

    let left = format!("{LINE_36}        time // mine\n");
    assert_eq!(core.text(A_PATH), VERSION_A.replace(LINE_36, &left));
}

#[test]
fn a_row_that_changed_since_it_was_read_is_not_rejected_and_the_others_are() {
    let core = with_both_changed();
    let rows = [read(&core, "at"), read(&core, "now")];
    core.types_unfollowed(FIRST, A_PATH, 0..0, "// Moves all.\n");
    core.replaces(FIRST, A_PATH, "        time\n", "        time + ZERO\n");

    let rejected = core.reject(&rows);

    assert_eq!(rejected.decided.done, rows[..1]);
    assert_eq!(rejected.decided.changed, rows[1..]);
    let two_lines = TWO_LINES.replace(" time\n", " time + ZERO\n");
    assert_eq!(
        core.text(A_PATH),
        format!("// Moves all.\n{}", VERSION_A.replace(LINE_36, &two_lines))
    );
    let typed = core.reject(&rows).typed;
    assert_eq!(typed, None, "neither is there any more");
}

/// The core has not heard of what another program wrote. The first try finds out, and the second is made on that text.
#[test]
fn a_change_of_the_disk_that_nobody_knew_of_is_taken_in_first() {
    let core = with_two_lines();
    core.core.agent_saves(A_PATH);
    core.follow();
    let row = read(&core, "now");
    let text = core.text(A_PATH);
    core.core
        .disk
        .write(A_PATH, &format!("// From the disk.\n{text}"));

    let rejected = core.reject(std::slice::from_ref(&row));

    assert_eq!(rejected.decided.done, [row]);
    assert_eq!(core.text(A_PATH), format!("// From the disk.\n{VERSION_A}"));
}

/// Another editor writes a line where an agent took one out. That line is not the agent's.
#[test]
fn a_reject_leaves_a_line_that_the_disk_put_where_an_agent_took_one_out() {
    let core = ReviewCore::over(A_PATH, "1\n2\n3\n");
    core.replaces(FIRST, A_PATH, "2\n", "");
    core.takes_the_disks(Author::Disk, A_PATH, "1\nmine\n3\n");

    core.reject(&read_all(&core));

    assert_eq!(core.text(A_PATH), "1\n2\nmine\n3\n");
}

/// The person takes out a line of their own with one of an agent, an agent adds a line beside them, and the person undoes.
/// The agent's line is to review again, and the person's is not.
#[test]
fn a_reject_leaves_a_persons_line_that_an_undo_brought_back() {
    let core = ReviewCore::over(A_PATH, "1\nmine\n2\n");
    core.types(FIRST, A_PATH, 7..7, "x\ny\n");
    core.replaces(PERSON, A_PATH, "mine\nx\n", "");
    core.types(second(), A_PATH, 4..4, "z\n");

    core.undo();

    assert_eq!(core.text(A_PATH), "1\nmine\nx\ny\nz\n2\n");
    let of_both = (3, "x\ny\nz\n".to_string(), String::new());
    assert_eq!(core.in_short(A_PATH), [of_both]);
    core.reject(&read_all(&core));
    assert_eq!(core.text(A_PATH), "1\nmine\n2\n");
}

/// A reject of two hunks is made, undone and made again, and an agent puts a line beside one of them before the last.
#[test]
fn a_reject_made_again_beside_a_new_line_has_the_old_line_once() {
    let core = ReviewCore::over(A_PATH, "1\n2\n3\n4\n5\n");
    core.types(FIRST, A_PATH, 2..2, "x\n");
    core.replaces(FIRST, A_PATH, "4\n", "");
    core.reject(&read_all(&core));
    core.undo();
    core.types(FIRST, A_PATH, 2..2, "y\n");

    core.redo();
    core.reject(&read_all(&core));

    assert_eq!(core.text(A_PATH), "1\n2\n3\n4\n5\n");
}

/// An agent has put a line below the last one, which had no line end. The person rejects it all, and then only the first
/// of two lines, with a line of their own below it.
#[test]
fn a_last_line_with_no_line_end_is_joined_to_nothing() {
    let core = ReviewCore::over("notes.txt", "one");
    core.types(FIRST, "notes.txt", 0..3, "1\ntwo");
    core.replaces(PERSON, "notes.txt", "two", "mine");

    core.reject(&read_all(&core));

    assert_eq!(core.text("notes.txt"), "one\nmine");
}

/// The line end that a last line gets is that of the file.
#[test]
fn a_last_line_gets_the_line_end_of_its_file() {
    let core = ReviewCore::over("notes.txt", "one\r\ntwo");
    core.replaces(FIRST, "notes.txt", "two", "2\r\nthree");
    core.replaces(PERSON, "notes.txt", "three", "mine");

    core.reject(&read_all(&core));

    assert_eq!(core.text("notes.txt"), "one\r\ntwo\r\nmine");
}
