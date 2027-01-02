//! The list in which a person finds a line of the whole repository by a text in it: what it shows, the place that `enter`
//! goes to, and the text that `n` goes on with. What it shares with the other lists is in `finding.rs`.

mod support;

use sorcerer_ide::protocol::messages::{Answer, Request, WireFound, WireWhat};
use sorcerer_ide_view::frame::Row;
use sorcerer_ide_view::input::Input;
use sorcerer_ide_view::view::View;
use support::by_hand::{answered, lasts_long, refused};
use support::found_list::{
    assert_closed, choices, chosen, first_head, first_lines, found_rows, line, list_read, marked,
    request_to_add, row_of_a_line, rows, said, texts,
};
use support::{A_PATH, Desk, VERSION_A, block, press, view_of_blocks_with_mapping};

const BUILT_IN: &str = "name = \"test\"\nparent = \"vim\"\n";

const NOW: &str = "fn now(&self) -> SystemTime {";
const AT: &str = "pub fn at(time: SystemTime) -> Self {";

const CHANGED_SINCE: &str = "it changed since it was listed: choose again";
const NO_LINE: &str = "no line has it";

/// A desk on nodes of version A whose core has read the repository.
fn desk_on(first_lines: &[&str]) -> Desk {
    let desk = Desk::on_nodes(first_lines);
    desk.core.read_the_repository();
    desk
}

/// How many matches are marked in the rows shown.
fn count_of_marks(view: &View) -> usize {
    let rows = view.frame().rows.into_iter();
    rows.map(|row| match row {
        Row::Line { found, .. } => found.len(),
        Row::Gap | Row::Doing { .. } | Row::Header { .. } => 0,
    })
    .sum()
}

// --- The place that is shown, with a core ----------------------------------------------------------

#[test]
fn a_text_is_found_and_its_definition_is_shown_with_the_cursor_on_it() {
    let mut desk = desk_on(&[AT]);

    desk.press("space s p s e l f . t i m e");
    assert_eq!(choices(&desk.view).label, "in all files: ");
    let row = &rows(&desk.view)[0];
    assert_eq!(row.text, format!("{A_PATH}:36  FixedClock::now  self.time"));
    assert_eq!(marked(row), ["self.time"]);
    desk.press("enter");

    assert_eq!(first_lines(&desk), [AT, NOW]);
    let now = &desk.view.blocks()[1];
    let place = now.text.find("self.time").unwrap();
    assert_eq!(first_head(&desk.view), (now.number, place));
    assert_closed(&desk.view);
}

#[test]
fn what_is_shown_already_is_gone_to() {
    let mut desk = Desk::on_version_a();
    desk.core.read_the_repository();

    desk.press("space s p s e l f . t i m e enter");

    assert_eq!(desk.view.blocks().len(), 1);
    let place = VERSION_A.find("self.time").unwrap();
    assert_eq!(first_head(&desk.view), (1, place));
}

#[test]
fn a_text_in_no_definition_shows_the_whole_file() {
    let mut desk = desk_on(&[]);

    desk.press("space s p c r a t e : : p l a t enter");

    let file = &desk.view.blocks()[0];
    assert_eq!((file.file.as_str(), file.kind.as_str()), (A_PATH, "file"));
    let place = VERSION_A.find("crate::plat").unwrap();
    assert_eq!(first_head(&desk.view), (file.number, place));
}

/// The definitions that are kept from before have other lines by now: by those, line 36 would be in `now`.
#[test]
fn a_line_of_a_file_that_does_not_parse_now_is_one_of_the_whole_file() {
    let mut desk = desk_on(&[AT]);
    desk.press("O { enter x escape");
    desk.core.read_the_repository();

    desk.press("space s p k space f o r space F");
    let row = &rows(&desk.view)[0];
    let line = "impl Clock for FixedClock {";
    assert_eq!(row.text, format!("{A_PATH}:36  {line}"));
    desk.press("enter");

    let file = &desk.view.blocks()[0];
    assert_eq!((file.file.as_str(), file.kind.as_str()), (A_PATH, "file"));
    let place = file.text.find("k for F").unwrap();
    assert_eq!(first_head(&desk.view), (file.number, place));
}

#[test]
fn a_blank_is_part_of_the_text() {
    let mut desk = desk_on(&[AT]);

    desk.press("space s p r e a l space t i m e");
    assert_eq!(marked(&rows(&desk.view)[0]), ["real time"]);

    desk.press("escape space s p r e a l t i m e");
    assert_eq!(texts(&desk.view), [""; 0]);
    assert_eq!(said(&desk.view).as_deref(), Some(NO_LINE));
}

/// The core gives 200 characters of a line at most, and the match is near their beginning.
#[test]
fn the_match_in_a_long_line_is_in_sight() {
    let mut desk = Desk::on_nodes(&[AT]);
    let line = format!(
        "const LONG: &str = \"{} needle {}\";\n",
        "x".repeat(400),
        "y".repeat(400)
    );
    desk.core.disk.write("src/long.rs", &line);
    desk.core.read_the_repository();

    desk.press("space s p n e e d l e");

    let row = &rows(&desk.view)[0];
    assert_eq!(marked(row), ["needle"]);
    assert!(row.marks[0].start < 80, "{row:?}");
}

// --- The text that `n` goes on with ----------------------------------------------------------------

#[test]
fn n_goes_on_with_the_text() {
    let mut desk = desk_on(&[]);

    desk.press("space s p S e l f enter");
    assert_eq!(first_lines(&desk), [AT]);
    assert_eq!(desk.view.status(), "1 of 2");
    assert_eq!(count_of_marks(&desk.view), 2);

    desk.press("n");
    let place = desk.view.blocks()[0].text.find("Self { time }").unwrap();
    assert_eq!(first_head(&desk.view).1, place);
    assert_eq!(desk.view.status(), "2 of 2");

    desk.press("escape");
    assert_eq!(count_of_marks(&desk.view), 0);
}

/// The core looks in the file, where blanks are in front of a line that is drawn from the left edge.
#[test]
fn a_text_that_begins_in_the_hidden_blanks_is_gone_to_and_marked() {
    let mut desk = Desk::on_nodes(&[]);
    let text = "mod a {\n    fn zebra() {}\n    fn zebra2() {}\n}\n";
    desk.core.disk.write("src/zoo.rs", text);
    desk.core.read_the_repository();

    desk.press("space s p space f n space z e b enter");

    assert_eq!(first_lines(&desk), ["fn zebra() {}"]);
    let edge = desk.view.blocks()[0].text.find("fn").unwrap();
    assert_eq!(first_head(&desk.view).1, edge);
    assert_eq!(count_of_marks(&desk.view), 1);
    assert_eq!(desk.view.status(), "1 of 1");

    desk.press("space s p space f n space z e b r a 2 enter / space f n enter n");
    assert_eq!(desk.view.status(), "1 of 2", "round the end");
}

#[test]
fn a_refused_add_leaves_the_text_of_the_last_search() {
    let mut desk = desk_on(&[AT]);
    desk.press("/ S e l f enter");
    desk.press("space s p s e l f . t i m e");
    desk.core.agent_replaces(
        A_PATH,
        NOW,
        "fn now(&self) -> SystemTime {\n        self.at\n    }",
    );

    desk.press("enter");
    assert_eq!(said(&desk.view).as_deref(), Some(CHANGED_SINCE));
    desk.press("escape n");

    assert_eq!(desk.view.status(), "2 of 2");
}

// --- What the list shows ---------------------------------------------------------------------------

/// A line that is in no definition has no name, and the columns are as wide as the widest of the rows shown.
#[test]
fn the_row_has_the_place_the_name_and_the_line() {
    let mut view = view_that_asks_for("t i m e");
    let mut in_none = row_of_a_line("", 3, "use std::time;");
    let mut in_now = row_of_a_line("Clock::now", 12, "self.time");
    mark(&mut in_none, (9, 13));
    mark(&mut in_now, (5, 9));

    view.take(found_rows(vec![in_none, in_now], true));

    assert_eq!(
        texts(&view),
        [
            "src/b.rs:3               use std::time;",
            "src/b.rs:12  Clock::now  self.time",
        ]
    );
    let rows = rows(&view);
    assert_eq!(
        (marked(&rows[0]), marked(&rows[1])),
        (vec!["time"], vec!["time"])
    );
    assert_eq!(rows[0].marks, vec![34..38]);
}

fn mark(row: &mut WireFound, bytes: (usize, usize)) {
    row.line.as_mut().unwrap().in_piece = vec![bytes];
}

/// The name of the file is at the end of its path, and the number stands behind it.
#[test]
fn a_long_path_and_a_long_name_are_cut() {
    let mut view = view_that_asks_for("n");
    let row = WireFound {
        file: format!("src/{}/clock.rs", "a".repeat(50)),
        ..row_of_a_line(&"n".repeat(30), 7, "one")
    };

    view.take(found_rows(vec![row], true));

    let (beginning, end, name) = ("a".repeat(15), "a".repeat(9), "n".repeat(24));
    let shown = format!("src/{beginning}...{end}/clock.rs:7  {name}...  one");
    assert_eq!(texts(&view), [shown]);
}

#[test]
fn more_rows_than_were_given_are_said() {
    let mut view = view_that_asks_for("n");

    view.take(answered(Answer::Found {
        rows: vec![row_of_a_line("now", 1, "n")],
        complete: true,
        more: true,
    }));

    let more = "there are more: type more of the text";
    assert_eq!(said(&view).as_deref(), Some(more));
}

/// It is said of a text that was searched for in the whole repository, and of nothing else.
#[test]
fn no_line_has_it() {
    let mut view = view_that_asks_for("n");
    view.take(found_rows(Vec::new(), false));
    assert_eq!(said(&view), None);
    lasts_long(&mut view);
    assert_eq!(said(&view).as_deref(), Some("✦ reading the repository"));

    view.take(list_read(WireWhat::Definitions));
    assert_eq!(view.next_request(), Some(find("n")));
    view.take(found_rows(Vec::new(), true));
    assert_eq!(said(&view).as_deref(), Some(NO_LINE));

    press(&mut view, "backspace");
    assert_eq!(view.next_request(), Some(find("")));
    view.take(found_rows(Vec::new(), true));
    assert_eq!(said(&view), None);

    press(&mut view, "o");
    assert_eq!(view.next_request(), Some(find("o")));
    view.take(refused("unreadable"));
    assert_eq!(said(&view).as_deref(), Some("no."));
}

// --- What changes meanwhile ------------------------------------------------------------------------

/// The core reads the texts and the definitions together, and tells of both as another list of definitions.
#[test]
fn another_list_of_definitions_has_the_lines_asked_for_again() {
    let mut view = view_that_asks_for("n");
    let (one, two) = (row_of_a_line("a", 1, "n 1"), row_of_a_line("a", 2, "n 2"));
    view.take(found_rows(vec![one, two], true));
    press(&mut view, "ctrl-n");

    view.take(list_read(WireWhat::Files));
    assert_eq!(view.next_request(), None);
    view.take(list_read(WireWhat::Definitions));
    assert_eq!(view.next_request(), Some(find("n")));
    let (one, two) = (row_of_a_line("a", 5, "n 1"), row_of_a_line("a", 6, "n 2"));
    view.take(found_rows(vec![one, two], true));

    assert_eq!(view.next_request(), None);
    assert_eq!(chosen(&view), "src/b.rs:6  a  n 2");
}

#[test]
fn a_place_that_changed_leaves_the_list_open() {
    let mut view = view_that_asks_for("n");
    let row = row_of_a_line("now", 1, "n");
    view.take(found_rows(vec![row.clone()], true));
    press(&mut view, "enter d d");
    assert_eq!(view.next_request(), Some(request_to_add(&row)));

    view.take(refused("text_changed"));

    assert_eq!(said(&view).as_deref(), Some(CHANGED_SINCE));
    assert_eq!(line(&view).as_deref(), Some("n"));
    assert_eq!(view.next_request(), Some(Request::LookAtTheDisk));
    view.take(answered(Answer::Looking));
    assert_eq!(view.next_request(), Some(find("n")));
    view.take(found_rows(vec![row], true));
    assert_eq!(view.next_request(), None);
}

/// A view of one block with the list of lines open, and the search for `keys` awaited.
fn view_that_asks_for(keys: &str) -> View {
    let mut view = view_of_blocks_with_mapping(BUILT_IN, vec![block(1, "one\n")]);
    press(&mut view, "space s p");
    press(&mut view, keys);
    assert_eq!(view.next_request(), Some(Request::LookAtTheDisk));
    view.take(looking());
    assert_eq!(view.next_request(), Some(find(&keys.replace(' ', ""))));
    view
}

fn looking() -> Input {
    answered(Answer::Looking)
}

fn find(typed: &str) -> Request {
    Request::Find {
        what: WireWhat::Lines,
        typed: typed.to_string(),
    }
}
