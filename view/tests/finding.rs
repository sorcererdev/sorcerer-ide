//! The list in which a person finds a definition or a file of the whole repository by a few of its letters: what it
//! shows, what the core is asked for it, and the block that is shown for the chosen row.

mod support;

use sorcerer_ide::definitions::What;
use sorcerer_ide::definitions::commands::read_the_repository::read_the_repository;
use sorcerer_ide::protocol::messages::{Answer, Request, WireBlock, WireFound, WireWhat};
use sorcerer_ide_view::frame::ChoiceIs;
use sorcerer_ide_view::input::Input;
use sorcerer_ide_view::view::View;
use std::collections::VecDeque;
use std::ops::Range;
use std::sync::Arc;
use std::sync::mpsc::channel;
use std::thread;
use support::asked::edits_sent;
use support::by_hand::{answered, change, lasts_long, refused, typed};
use support::found_list::{
    assert_closed, choices, chosen, edits_asked, first_head, first_lines, found_rows, line,
    list_read, marked, node_of, request_to_add, row_of, row_of_a_line, rows, said, texts,
    two_comes,
};
use support::{
    A_PATH, Chance, Desk, SYSTEM_CLOCK, SYSTEM_CLOCK_PATH, block, document_at, head, press,
    view_of_blocks_with_mapping,
};

const BUILT_IN: &str = "name = \"test\"\nparent = \"vim\"\n";

const NOW: &str = "fn now(&self) -> SystemTime {";
const AT: &str = "pub fn at(time: SystemTime) -> Self {";
const FIXED_CLOCK: &str = "pub struct FixedClock {";

/// What is said of a row that is not there any more as it is listed.
const CHANGED_SINCE: &str = "it changed since it was listed: choose again";

const CORE_IS_GONE: &str = "the core is not answering; trying again";

/// Where the text of both functions begins: they are in an `impl`, and the four blanks before them are hidden.
const THE_LEFT_EDGE: usize = 4;

/// No row is drawn as the chosen one.
fn assert_nothing_is_chosen(view: &View) {
    let rows = rows(view);
    let chosen = rows.iter().find(|row| row.is == ChoiceIs::Chosen);
    assert_eq!(chosen, None);
}

/// A desk on nodes of version A whose core has read the repository.
fn desk_on(first_lines: &[&str]) -> Desk {
    let desk = Desk::on_nodes(first_lines);
    desk.core.read_the_repository();
    desk
}

// --- What is found, with a core --------------------------------------------------------------------

#[test]
fn a_definition_is_found_and_added_below() {
    let mut desk = desk_on(&[AT, FIXED_CLOCK]);

    desk.press("space a n o w");
    assert_eq!(choices(&desk.view).label, "definitions: ");
    assert_eq!(chosen(&desk.view), format!("FixedClock::now  fn  {A_PATH}"));
    assert_eq!(desk.view.context("list"), Some("open"));
    desk.press("enter");

    assert_eq!(first_lines(&desk), [AT, NOW, FIXED_CLOCK]);
    let now = desk.view.blocks()[1].number;
    assert_eq!(first_head(&desk.view), (now, THE_LEFT_EDGE));
    assert_closed(&desk.view);
    assert_eq!(desk.view.status(), "main  3 blocks");
    assert_eq!(desk.view.frame().scrolled, 0, "a jump does not slide");
}

#[test]
fn an_empty_document_gets_its_first_block() {
    let mut desk = desk_on(&[]);
    assert!(desk.view.selections().is_empty());

    desk.press("space a n o w enter");

    assert_eq!(first_lines(&desk), [NOW]);
    assert_eq!(head(&desk.view), THE_LEFT_EDGE);
}

/// The whole file is shown, and `now` is in it from byte 990 on.
#[test]
fn what_is_shown_already_is_gone_to() {
    let mut desk = Desk::on_version_a();
    desk.core.read_the_repository();

    desk.press("space a n o w enter");

    assert_eq!(desk.view.blocks().len(), 1);
    assert_eq!(first_head(&desk.view), (1, 990));
    assert_closed(&desk.view);
}

#[test]
fn a_file_is_found_by_its_name() {
    let mut desk = desk_on(&[NOW]);

    desk.press("space f");
    assert_eq!(choices(&desk.view).label, "files: ");
    assert_eq!(texts(&desk.view), [A_PATH, SYSTEM_CLOCK_PATH]);
    desk.press("s y s c l o");
    assert_eq!(texts(&desk.view), [SYSTEM_CLOCK_PATH]);
    desk.press("enter");

    let seen = desk.link.requests_seen();
    let whole = |request: &Request| matches!(request, Request::AddBlock { node: None, .. });
    assert!(seen.iter().any(whole), "{seen:?}");
    let added = &desk.view.blocks()[1];
    assert_eq!(
        (added.file.as_str(), added.kind.as_str()),
        (SYSTEM_CLOCK_PATH, "file")
    );
}

#[test]
fn an_ignored_file_stands_back_in_the_list_and_enter_opens_it() {
    let mut desk = Desk::on_nodes(&[NOW]);
    desk.core.disk.write("target/clock.log", "tick\n");
    desk.core.disk.ignore("target");
    desk.core.read_the_repository();

    desk.press("space f c l o c k");
    let shown = rows(&desk.view).into_iter();
    let shown: Vec<_> = shown.map(|row| (row.text, row.stands_back)).collect();
    let row = |path: &str, stands_back| (path.to_string(), stands_back);
    assert_eq!(
        shown,
        [
            row(A_PATH, false),
            row(SYSTEM_CLOCK_PATH, false),
            row("target/clock.log", true)
        ]
    );

    desk.press("ctrl-n ctrl-n enter");

    let added = &desk.view.blocks()[1];
    assert_eq!(
        (added.file.as_str(), added.text.as_str()),
        ("target/clock.log", "tick\n")
    );
}

#[test]
fn the_letters_that_matched_are_marked() {
    let mut desk = desk_on(&[NOW]);

    desk.press("space a n o w space f i x");

    let row = &rows(&desk.view)[0];
    assert_eq!(row.text, format!("FixedClock::now  fn  {A_PATH}"));
    assert_eq!(marked(row), ["Fix", "now"]);
    desk.press("escape space f f i x");
    let row = &rows(&desk.view)[0];
    let before = A_PATH.find("fix").unwrap();
    assert_eq!((row.marks.len(), &row.marks[0]), (1, &(before..before + 3)));
}

/// The columns are as wide as the widest of the rows shown.
#[test]
fn the_names_and_the_words_are_in_columns() {
    let mut view = view_that_asks_for("n");
    view.take(found(&["now", "a::now"]));

    assert_eq!(
        texts(&view),
        ["now     fn  src/b.rs", "a::now  fn  src/b.rs"]
    );
}

/// The marks behind the cut go, and those before it stay. A Chinese character takes two columns.
#[test]
fn a_long_name_is_cut() {
    for (name, kept) in [
        ("n".repeat(41), "n".repeat(40)),
        ("名".repeat(21), "名".repeat(20)),
    ] {
        let mut view = view_that_asks_for("n");
        let one = name.chars().next().unwrap().len_utf8();
        let row = WireFound {
            in_name: vec![(0, one), (name.len() - one, name.len())],
            ..row_of(&name)
        };
        view.take(answered(Answer::Found {
            rows: vec![row],
            complete: true,
            more: false,
        }));

        let row = &rows(&view)[0];
        assert_eq!(row.text, format!("{kept}...  fn  src/b.rs"));
        assert_eq!((row.marks.len(), &row.marks[0]), (1, &(0..one)));
    }
}

#[test]
fn more_rows_than_fit_go_with_the_chosen_one() {
    let mut view = view_that_asks_for("n");
    let names: Vec<String> = (0..15).map(|number| format!("n{number:02}")).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    view.take(found(&names));
    assert_eq!(rows(&view).len(), 10);

    press(
        &mut view,
        "ctrl-n ctrl-n ctrl-n ctrl-n ctrl-n ctrl-n ctrl-n ctrl-n",
    );
    press(
        &mut view,
        "ctrl-n ctrl-n ctrl-n ctrl-n ctrl-n ctrl-n ctrl-n ctrl-n",
    );

    assert_eq!(rows(&view).len(), 10);
    assert_eq!(chosen(&view), "n14  fn  src/b.rs");
}

#[test]
fn with_no_row_enter_does_nothing() {
    let mut desk = desk_on(&[NOW]);
    desk.press("space a z z z");
    desk.link.forget_the_requests_seen();

    desk.press("enter ctrl-n ctrl-p");

    assert_eq!(line(&desk.view).as_deref(), Some("zzz"));
    assert!(desk.link.requests_seen().is_empty());
}

#[test]
fn it_closes_with_escape_and_with_a_backspace_on_the_empty_line() {
    for close in ["escape", "backspace backspace"] {
        let mut desk = desk_on(&[NOW]);
        desk.press("space a n");
        desk.press(close);
        assert_closed(&desk.view);
        assert_eq!(desk.view.blocks().len(), 1);
    }
}

// --- What changes meanwhile ------------------------------------------------------------------------

#[test]
fn a_repository_that_is_still_read_says_so() {
    let mut view = view_that_asks_for("n");
    view.take(answered(Answer::Found {
        rows: Vec::new(),
        complete: false,
        more: false,
    }));
    assert_eq!(said(&view), None);
    lasts_long(&mut view);
    assert_eq!(said(&view).as_deref(), Some("✦ reading the repository"));
    assert_eq!(view.next_request(), None);

    view.take(list_read(WireWhat::Files));
    assert_eq!(view.next_request(), None);
    view.take(list_read(WireWhat::Definitions));
    assert_eq!(view.next_request(), Some(find("n")));
    view.take(found(&["now"]));

    assert_eq!(texts(&view), ["now  fn  src/b.rs"]);
    assert_eq!(said(&view), None);
    assert_eq!(view.next_request(), None);
}

/// Each row was right when it was listed, and is refused. The list is there to choose again, with other rows.
#[test]
fn a_refused_add_leaves_the_list() {
    let mut desk = desk_on(&[AT]);
    desk.press("space a n o w");
    desk.core.agent_replaces(
        A_PATH,
        NOW,
        "fn now(&self) -> SystemTime {\n        self.at\n    }",
    );
    assert_refused(&mut desk, "now", CHANGED_SINCE);

    let mut desk = desk_on(&[AT]);
    desk.press("space f s y s");
    desk.core.disk.delete(SYSTEM_CLOCK_PATH);
    let refusal = desk.core.refusal_of_the_file(SYSTEM_CLOCK_PATH);
    assert_refused(&mut desk, "sys", &refusal.text);

    let mut desk = Desk::on_nodes(&[AT]);
    desk.core
        .disk
        .write_bytes("src/a.png", &[0x89, b'P', 0xff, 0xfe]);
    desk.core.read_the_repository();
    desk.press("space f p n g");
    let refusal = desk.core.refusal_of_the_file("src/a.png");
    assert_refused(&mut desk, "png", &refusal.text);
}

/// `enter` is refused for the reason `why`. The line is still `typed`, and the core has been asked for the rows again.
fn assert_refused(desk: &mut Desk, typed: &str, why: &str) {
    let blocks = desk.view.blocks().len();
    desk.link.forget_the_requests_seen();

    desk.press("enter");

    assert_eq!(said(&desk.view).as_deref(), Some(why));
    assert_eq!(line(&desk.view).as_deref(), Some(typed));
    assert_eq!(desk.view.blocks().len(), blocks);
    let seen = desk.link.requests_seen();
    let last = &seen[seen.len() - 2..];
    assert_eq!(last[0], Request::LookAtTheDisk);
    assert!(matches!(&last[1], Request::Find { typed: found, .. } if found == typed));

    // The next key takes the notice away.
    desk.press("x");
    assert_eq!(said(&desk.view), None);
}

/// A list that lost the function here would add no block for `enter`. The letters behind it would then go into the line of
/// the list, and the last `u` would take back the note.
#[test]
fn what_is_typed_behind_enter_goes_to_the_block_though_its_file_was_read_while_it_did_not_parse() {
    let mut desk = desk_on(&[NOW]);
    desk.press("O / / n o t e escape space a s t a r t enter i x");

    while_the_repository_was_read_last_now(desk, |desk| {
        desk.press("escape u space a s y s t enter i j k escape u");

        let blocks = desk.view.blocks();
        let has_the_note = |block: &WireBlock| block.text.contains("//note");
        assert!(blocks.iter().any(has_the_note), "{blocks:?}");
        let of_the_clock = blocks.iter().filter(|block| block.file != A_PATH);
        let shown: Vec<&str> = of_the_clock.map(|block| block.text.as_str()).collect();
        assert_eq!(shown.len(), 2, "{shown:?}");
        assert!(shown.iter().all(|text| SYSTEM_CLOCK.contains(text)));
        assert_closed(&desk.view);
    });
}

/// Reads the repository as it is, and has no other reading end while `the_person_acts`.
fn while_the_repository_was_read_last_now(mut desk: Desk, the_person_acts: impl FnOnce(&mut Desk)) {
    let definitions = Arc::clone(&desk.core.definitions);
    let (is_read, wait_until_it_is_read) = channel();
    let (goes_on, wait_to_go_on) = channel::<()>();
    let reading = thread::spawn(move || {
        // A reading ends once this returns, and until then no other begins.
        let tell = |what| {
            if what == What::Definitions {
                is_read.send(()).unwrap();
                let _ = wait_to_go_on.recv();
            }
        };
        read_the_repository(&definitions, tell).unwrap();
    });
    wait_until_it_is_read.recv().unwrap();
    the_person_acts(&mut desk);
    drop(goes_on);
    reading.join().unwrap();
}

/// The row stays in the list, and the core says why it is not shown.
#[test]
fn a_definition_of_a_file_that_does_not_parse_is_refused_for_that() {
    let mut desk = desk_on(&[AT]);
    desk.press("O { escape");
    desk.core.read_the_repository();
    desk.press("space a n o w");
    let why = format!("{A_PATH} does not parse as it stands; person changed it last.");
    assert_refused(&mut desk, "now", &why);
}

/// Another window takes out the block that the new one was to go below.
#[test]
fn the_list_stays_where_the_cursors_block_was_taken_out() {
    let mut desk = desk_on(&[AT, FIXED_CLOCK]);
    desk.press("space a n o w");
    desk.core.remove_elsewhere(desk.view.blocks()[0].number);

    desk.press("enter");
    assert_eq!(line(&desk.view).as_deref(), Some("now"));
    assert!(said(&desk.view).is_some());

    desk.press("enter");
    assert_eq!(first_lines(&desk), [FIXED_CLOCK, NOW]);
}

#[test]
fn a_refused_search_is_said_and_the_list_stays() {
    let mut view = view_that_asks_for("f");

    view.take(refused("unreadable"));
    assert_eq!(said(&view).as_deref(), Some("no."));
    assert_eq!(view.next_request(), None);

    press(&mut view, "i");
    assert_eq!(line(&view).as_deref(), Some("fi"));
    assert_eq!(said(&view), None);
    assert_eq!(view.next_request(), Some(find("fi")));
    view.take(refused("unreadable"));
    assert_eq!(view.next_request(), None);

    another_list_comes(&mut view, found(&["fit"]));
    assert_eq!(chosen(&view), "fit  fn  src/b.rs");
    assert_eq!(view.next_request(), None);
}

#[test]
fn what_is_behind_a_refused_search_is_let_go() {
    let mut view = view_that_asks_for("n");
    view.take(found(&["now"]));
    press(&mut view, "o enter escape x");
    assert_eq!(view.next_request(), Some(find("no")));

    view.take(refused("unreadable"));

    assert_eq!(view.next_request(), None);
    assert_eq!(line(&view).as_deref(), Some("no"));
    assert_eq!(said(&view).as_deref(), Some("no."));
    assert_eq!(texts(&view), [""; 0]);
}

#[test]
fn the_chosen_row_stays_when_the_repository_changes() {
    let mut view = view_that_asks_for("n");
    view.take(found(&["now", "new", "next"]));
    press(&mut view, "ctrl-n");

    another_list_comes(&mut view, found(&["nap", "now", "new", "next"]));

    assert_eq!(chosen(&view), "new   fn  src/b.rs");
}

#[test]
fn where_the_chosen_row_goes_none_is_chosen_until_a_key_does_or_other_rows_come() {
    let mut view = view_that_asks_for("n");
    view.take(found(&["now", "new"]));
    press(&mut view, "ctrl-n");

    another_list_comes(&mut view, found(&["nap", "now"]));
    assert_nothing_is_chosen(&view);
    press(&mut view, "ctrl-n");
    assert_eq!(chosen(&view), "nap  fn  src/b.rs");

    another_list_comes(&mut view, found(&["new"]));
    assert_nothing_is_chosen(&view);
    another_list_comes(&mut view, found(&["now", "new"]));
    assert_eq!(chosen(&view), "now  fn  src/b.rs");

    another_list_comes(&mut view, found(&["new"]));
    assert_nothing_is_chosen(&view);
    press(&mut view, "e");
    assert_eq!(view.next_request(), Some(find("ne")));
    view.take(found(&["new"]));
    assert_eq!(chosen(&view), "new  fn  src/b.rs");
}

#[test]
fn a_row_chosen_while_the_repository_is_still_read_stays() {
    for key in ["ctrl-n", "ctrl-p"] {
        let mut view = view_that_asks_for("n");
        view.take(found_so_far(&["narrow"]));
        assert_nothing_is_chosen(&view);
        press(&mut view, key);
        assert_eq!(chosen(&view), "narrow  fn  src/b.rs");

        another_list_comes(&mut view, found(&["now", "narrow"]));

        assert_eq!(chosen(&view), "narrow  fn  src/b.rs");
        press(&mut view, "enter");
        assert_eq!(view.next_request(), Some(adding("narrow")));
    }
}

/// The core has another list, is asked for its rows, and gives `rows`.
fn another_list_comes(view: &mut View, rows: Input) {
    view.take(list_read(WireWhat::Definitions));
    let asked = view.next_request();
    assert!(matches!(asked, Some(Request::Find { .. })), "{asked:?}");
    view.take(rows);
}

#[test]
fn another_line_chooses_the_first() {
    let mut view = view_that_asks_for("n");
    view.take(found(&["now", "new"]));
    press(&mut view, "ctrl-n");
    press(&mut view, "e");
    assert_eq!(chosen(&view), "new  fn  src/b.rs");

    assert_eq!(view.next_request(), Some(find("ne")));
    view.take(found(&["next", "new"]));

    assert_eq!(chosen(&view), "next  fn  src/b.rs");
}

// --- Keys typed ahead of the core's answers --------------------------------------------------------

#[test]
fn one_search_for_all_that_was_typed() {
    let mut view = view_of_one();
    press(&mut view, "space a n o w");

    assert_eq!(view.next_request(), Some(Request::LookAtTheDisk));
    assert_eq!(view.next_request(), None);
    view.take(answered(Answer::Looking));
    assert_eq!(view.next_request(), Some(find("now")));
    view.take(found(&["now"]));
    assert_eq!(view.next_request(), None);
}

#[test]
fn letters_typed_while_a_search_is_awaited() {
    let mut view = view_that_asks_for("n");
    press(&mut view, "o w");
    assert_eq!(line(&view).as_deref(), Some("now"));

    view.take(found(&["new"]));

    assert_eq!(texts(&view), ["new  fn  src/b.rs"]);
    assert_eq!(view.next_request(), Some(find("now")));
}

/// The row that `no` finds is not the one that the person typed for.
#[test]
fn enter_waits_for_the_rows_of_its_line() {
    let mut view = view_that_asks_for("n o");
    press(&mut view, "w enter x");

    view.take(found(&["node"]));
    assert_eq!(view.next_request(), Some(find("now")));
    view.take(found(&["now", "a::now"]));
    assert_eq!(view.next_request(), Some(adding("now")));
    two_comes(&mut view);

    assert_closed(&view);
    assert_eq!(edits_asked(&mut view), [(2, (0, 1), String::new())]);
}

#[test]
fn behind_an_edit() {
    let mut view = view_of_one();
    press(&mut view, "i a");
    assert_eq!(edits_asked(&mut view), [(1, (0, 0), "a".to_string())]);
    press(&mut view, "escape space a n o w enter i x");
    assert_eq!(view.next_request(), None);

    view.take(typed(vec![change(1, 0, "a")]));
    assert_eq!(view.next_request(), Some(Request::LookAtTheDisk));
    view.take(answered(Answer::Looking));
    assert_eq!(view.next_request(), Some(find("now")));
    view.take(found(&["now"]));
    assert_eq!(view.next_request(), Some(adding("now")));
    two_comes(&mut view);

    assert_eq!(edits_asked(&mut view), [(2, (0, 0), "x".to_string())]);
}

#[test]
fn ctrl_n_waits_too() {
    let mut view = view_of_one();
    press(&mut view, "space a n o w ctrl-n enter");

    assert_eq!(view.next_request(), Some(Request::LookAtTheDisk));
    view.take(answered(Answer::Looking));
    assert_eq!(view.next_request(), Some(find("now")));
    view.take(found(&["now", "a::now"]));

    assert_eq!(view.next_request(), Some(adding("a::now")));
}

/// The `d d` was for the block that did not come: it is run neither on another nor in the line.
#[test]
fn what_is_behind_a_refused_add_is_let_go() {
    let mut view = view_that_asks_for("n o w");
    view.take(found(&["now"]));
    press(&mut view, "enter d d");
    assert_eq!(view.next_request(), Some(adding("now")));

    view.take(refused("node_changed"));

    assert_eq!(line(&view).as_deref(), Some("now"));
    assert_eq!(said(&view).as_deref(), Some(CHANGED_SINCE));
    assert_eq!(view.next_request(), Some(Request::LookAtTheDisk));
    view.take(answered(Answer::Looking));
    assert_eq!(view.next_request(), Some(find("now")));
}

/// `narrow` was found before the core had read `now`. What is typed behind the `enter` was for the block, and the
/// `escape` too: with it, `x` would be a command in the code.
#[test]
fn enter_takes_no_row_while_the_repository_is_still_read() {
    for behind in ["i x", "escape x"] {
        let mut view = view_that_asks_for("n o w");
        press(&mut view, "enter");
        press(&mut view, behind);

        view.take(found_so_far(&["narrow"]));

        assert_eq!(view.next_request(), None);
        assert_eq!(texts(&view), ["narrow  fn  src/b.rs"]);
        assert_nothing_is_chosen(&view);
        assert_eq!(line(&view).as_deref(), Some("now"));
        lasts_long(&mut view);
        assert_eq!(said(&view).as_deref(), Some("✦ reading the repository"));
    }
}

#[test]
fn what_is_behind_an_enter_without_a_row_is_let_go() {
    for behind in ["i f o o escape x", "escape x", "ctrl-n enter d d"] {
        for nothing in [found(&[]), found_so_far(&[])] {
            let mut view = view_that_asks_for("z z");
            press(&mut view, "enter");
            press(&mut view, behind);

            view.take(nothing);

            assert_eq!(view.next_request(), None);
            assert_eq!(line(&view).as_deref(), Some("zz"));
        }
    }
}

/// The core told of another list just before, and may be searching it. The keys do not wait for those rows. Where the block
/// is refused, as the row changed since, that is said and the list stays.
#[test]
fn enter_takes_the_row_that_is_shown_as_chosen() {
    for is_searched_again in [false, true] {
        let mut view = view_that_asks_for("n");
        view.take(found(&["na", "nb", "nc"]));
        view.take(list_read(WireWhat::Definitions));
        if is_searched_again {
            assert_eq!(view.next_request(), Some(find("n")));
        }
        press(&mut view, "ctrl-n ctrl-n");
        assert_eq!(chosen(&view), "nc  fn  src/b.rs");
        press(&mut view, "enter i x");
        if is_searched_again {
            assert_eq!(view.next_request(), None);
            view.take(found(&["na", "nb", "nd"]));
        }

        assert_eq!(view.next_request(), Some(adding("nc")));
        view.take(refused("node_changed"));

        assert_eq!(said(&view).as_deref(), Some(CHANGED_SINCE));
        assert_eq!(line(&view).as_deref(), Some("n"));
        assert_eq!(view.next_request(), Some(Request::LookAtTheDisk));
    }
}

/// The search was asked for before the `enter`. Its refusal is not that of the block.
#[test]
fn a_refused_search_leaves_the_row_that_was_taken() {
    let mut view = view_that_asks_for("n");
    view.take(found(&["now"]));
    view.take(list_read(WireWhat::Definitions));
    assert_eq!(view.next_request(), Some(find("n")));
    press(&mut view, "enter i x");

    view.take(refused("unreadable"));

    assert_eq!(view.next_request(), Some(adding("now")));
    two_comes(&mut view);
    assert_eq!(edits_asked(&mut view), [(2, (0, 0), "x".to_string())]);
}

/// There is no wait for the rows that are asked for again, as nobody has seen what they may have.
#[test]
fn enter_takes_nothing_where_nothing_is_shown_as_chosen() {
    let mut view = view_that_asks_for("n");
    view.take(found_so_far(&["narrow"]));
    view.take(list_read(WireWhat::Definitions));
    assert_eq!(view.next_request(), Some(find("n")));
    press(&mut view, "enter");

    view.take(found(&["now"]));

    assert_eq!(view.next_request(), None);
    assert_eq!(chosen(&view), "now  fn  src/b.rs");
}

/// Of two that look the same, the second is chosen where it is the second still. With one of them gone nobody can say which
/// one that is, so none is chosen.
#[test]
fn the_same_one_of_two_that_look_the_same_stays_chosen() {
    let twin = |node: &str| WireFound {
        node: Some(node_of(node)),
        ..row_of("new")
    };
    let with_the_second_chosen = || {
        let mut view = view_that_asks_for("n");
        view.take(found_rows(vec![twin("1"), twin("2")], true));
        press(&mut view, "ctrl-n");
        view
    };

    let mut view = with_the_second_chosen();
    another_list_comes(
        &mut view,
        found_rows(vec![row_of("n"), twin("1"), twin("2")], true),
    );
    press(&mut view, "enter");
    assert_eq!(view.next_request(), Some(request_to_add(&twin("2"))));

    let mut view = with_the_second_chosen();
    another_list_comes(&mut view, found_rows(vec![twin("1")], true));
    assert_nothing_is_chosen(&view);
}

#[test]
fn an_answer_for_a_list_that_was_closed() {
    let mut view = view_that_asks_for("n");
    press(&mut view, "escape space f");

    view.take(found(&["now"]));

    assert_eq!(texts(&view), [""; 0]);
    assert_eq!(view.next_request(), Some(Request::LookAtTheDisk));
    view.take(answered(Answer::Looking));
    let files = Request::Find {
        what: WireWhat::Files,
        typed: String::new(),
    };
    assert_eq!(view.next_request(), Some(files));
}

/// A `j k` that a person closes the list with, as they leave typing, before one answer has come.
#[test]
fn a_list_closed_by_two_keys_leaves_nothing_behind() {
    let own =
        "parent = \"vim\"\n[[layer]]\nwhen = \"list == open\"\nkeys.\"j k\" = \"prompt_cancel\"\n";
    let mut view = view_of_blocks_with_mapping(own, vec![block(1, "one\ntwo\n")]);

    press(&mut view, "space a n j k");

    assert_closed(&view);
    assert_eq!(view.next_request(), Some(Request::LookAtTheDisk));
    view.take(answered(Answer::Looking));
    assert_eq!(view.next_request(), None);
}

/// With `now` typed as `n`, `o`, `j`, `enter`, the `j` that waits goes into the line first.
#[test]
fn a_begun_j_is_in_the_line_that_enter_waits_for() {
    let own =
        "parent = \"vim\"\n[[layer]]\nwhen = \"list == open\"\nkeys.\"j k\" = \"prompt_cancel\"\n";
    let mut view = view_of_blocks_with_mapping(own, vec![block(1, "one\n")]);
    press(&mut view, "space a o j enter");

    view.next_request().unwrap();
    view.take(answered(Answer::Looking));
    assert_eq!(view.next_request(), Some(find("oj")));
    view.take(found(&["obj"]));
    assert_eq!(view.next_request(), Some(adding("obj")));
}

/// The rows of an answer may be older than a push behind it, and never than one before it.
#[test]
fn a_push_beside_an_answer() {
    let mut view = view_that_asks_for("n");
    view.take(list_read(WireWhat::Definitions));
    view.take(found(&["now"]));
    assert_eq!(view.next_request(), None);

    let mut view = view_that_asks_for("n");
    view.take(found(&["now"]));
    view.take(list_read(WireWhat::Definitions));
    assert_eq!(view.next_request(), Some(find("n")));
    view.take(found(&["now"]));
    assert_eq!(view.next_request(), None);
}

#[test]
fn the_link_closes_while_an_add_is_awaited() {
    let mut view = view_that_asks_for("n o w");
    view.take(found(&["now"]));
    press(&mut view, "enter i x");
    assert_eq!(view.next_request(), Some(adding("now")));

    view.take(Input::LinkClosed);
    assert_eq!(line(&view).as_deref(), Some("now"));
    assert!(view.settled(), "nothing is asked of a core that is gone");
    view.take(Input::LinkOpened);
    view.take(document_at(0, vec![block(1, "one\n")]));

    // Another core may have another list, so the rows are asked for once more.
    assert_eq!(view.next_request(), Some(Request::LookAtTheDisk));
    view.take(answered(Answer::Looking));
    assert_eq!(view.next_request(), Some(find("now")));
    view.take(found(&["now"]));
    assert_eq!(view.next_request(), None);
    assert_eq!(line(&view).as_deref(), Some("now"));
    press(&mut view, "enter");
    assert_eq!(view.next_request(), Some(adding("now")));
}

/// The person types on whatever becomes of the core, and each letter is in the line.
#[test]
fn the_link_closes_while_a_person_types() {
    let clock = SYSTEM_CLOCK.lines().next().unwrap();
    for (opens, typed, shown) in [("space a", "n o w", NOW), ("space f", "s y s", clock)] {
        let mut desk = desk_on(&[AT]);
        let text = desk.text();
        desk.press(opens);
        desk.press(typed);
        let before = line(&desk.view).unwrap();

        desk.lose_the_connection();
        assert_eq!(said(&desk.view).as_deref(), Some(CORE_IS_GONE));
        press(&mut desk.view, "enter i x ctrl-n enter");
        assert_eq!(line(&desk.view), Some(format!("{before}ix")));
        desk.start_the_core_again();
        desk.core.add_at_the_bottom(A_PATH, AT);
        desk.connect_again();
        desk.press("d d");
        assert_eq!(line(&desk.view), Some(format!("{before}ixdd")));
        assert_eq!((edits_sent(&desk), desk.text()), (vec![], text));

        desk.press("backspace backspace backspace backspace enter");
        assert_closed(&desk.view);
        assert_eq!(first_lines(&desk), [AT, shown]);
    }
}

/// What was typed behind the `enter` was for the block, and is let go. What is typed later is in the line.
#[test]
fn the_link_closes_behind_enter() {
    let mut desk = desk_on(&[AT]);
    let text = desk.text();
    desk.press("space a n o w");
    press(&mut desk.view, "enter i x");
    desk.view.next_request().unwrap();

    desk.lose_the_connection();
    desk.connect_again();
    desk.press("i q");

    assert_eq!(line(&desk.view).as_deref(), Some("nowiq"));
    assert_eq!((edits_sent(&desk), desk.text()), (vec![], text));
    desk.press("backspace backspace enter");
    assert_eq!(first_lines(&desk), [AT, NOW]);
}

/// From the first key to a letter in the added block, before the core has answered once.
#[test]
fn keys_typed_ahead_go_to_the_line_and_to_the_added_block() {
    let mut desk = desk_on(&[AT]);

    desk.press_with_the_reply_held("space a n o w enter i x escape");
    desk.let_the_reply_come();

    let now = "    xfn now(&self) -> SystemTime {";
    assert_eq!(desk.view.blocks()[1].text.lines().next(), Some(now));
    assert_eq!(edits_sent(&desk).len(), 1);
}

// --- Keys at random moments ------------------------------------------------------------------------

const SEEDS: Range<u64> = 0..400;

/// More `enter`s than in life, and an `escape` now and then. `i`, `x` and `d` would change the code.
const KEYS: [&str; 14] = [
    "enter", "enter", "enter", "enter", "ctrl-n", "ctrl-n", "ctrl-p", "n", "o", "i", "x", "d", "d",
    "escape",
];

/// What the core finds some of, whatever is typed. Two look the same.
const NAMES: [&str; 5] = ["na", "nb", "new", "new", "nd"];

/// Rows that are not all there yet, rows of another repository and refusals come at any moment, and the link closes and
/// opens at any. Until the core has added
/// a block, or an `escape` was handled, the list is open with every letter that was typed for it: so none was a command.
/// And an `enter` on a row that is shown as chosen always adds that very row.
#[test]
fn no_key_that_was_typed_for_the_list_reaches_the_code() {
    for (what, opens) in [
        (WireWhat::Definitions, "space a"),
        (WireWhat::Lines, "space s p"),
    ] {
        for seed in SEEDS {
            let mut typing = TypingInTheList::of(seed, what, opens);
            while typing.is_open && typing.log.len() < 80 {
                typing.goes_on();
            }
        }
    }
}

/// A person who types in the list, a core that answers when chance says so, and what the view has to make of it.
struct TypingInTheList {
    view: View,
    /// What the list is of.
    what: WireWhat,
    chance: Chance,
    /// What the core has not answered yet.
    asked: Option<Request>,
    /// Whether that is a search which was sent before the `enter` that takes a row.
    is_searching: bool,
    /// The line, with every letter that was typed for it and not let go.
    line: String,
    /// The rows that the core gave last.
    rows: Vec<WireFound>,
    /// The line that they are of. `None` until the first have come.
    rows_of: Option<String>,
    /// Whether the core had read the repository when it gave them.
    has_all_rows: bool,
    /// Whether a key has chosen a row since the line changed.
    chosen_by_a_key: bool,
    /// The keys that are not handled yet, each with the row that a person saw chosen when they pressed it.
    waiting: VecDeque<(&'static str, Option<WireFound>)>,
    /// The row that an `enter` has taken.
    adding: Option<WireFound>,
    is_open: bool,
    link: LinkIs,
    /// The core has read the repository.
    is_read: bool,
    log: Vec<String>,
}

/// How the link is, as far as it matters to a key that is pressed.
#[derive(Clone, Copy, PartialEq, Eq)]
enum LinkIs {
    Open,
    Closed,
    /// There is another one, whose document has not come. Every key waits.
    Opening,
    /// The document has come, and keys wait behind the look at the disk that the list asks for then.
    OpenAndLooking,
}

impl TypingInTheList {
    fn of(seed: u64, what: WireWhat, opens: &str) -> TypingInTheList {
        let mut view = view_of_one();
        press(&mut view, opens);
        TypingInTheList {
            asked: view.next_request(),
            view,
            what,
            chance: Chance(seed),
            is_searching: false,
            line: String::new(),
            rows: Vec::new(),
            rows_of: None,
            has_all_rows: false,
            chosen_by_a_key: false,
            waiting: VecDeque::new(),
            adding: None,
            is_open: true,
            link: LinkIs::Open,
            is_read: false,
            log: vec![format!("{opens}, seed {seed}")],
        }
    }

    /// One key, one answer or one push. Then the view is as it has to be.
    fn goes_on(&mut self) {
        match self.chance.below(9) {
            0..5 => self.a_key_is_pressed(),
            5..7 => self.the_core_answers(),
            7 => self.another_list_is_told_of(),
            _ => self.the_link_changes(),
        }
        if self.is_open {
            self.asked = self.asked.take().or_else(|| self.view.next_request());
            self.assert_the_list_has_every_key();
        }
    }

    /// It closes, and all that was awaited or waited is given up. Or there is another one.
    fn the_link_changes(&mut self) {
        if self.link == LinkIs::Closed {
            self.log.push("link opens".to_string());
            self.view.take(Input::LinkOpened);
            self.link = LinkIs::Opening;
            self.is_read = self.chance.is_one_in(2);
        } else {
            self.log.push("link closes".to_string());
            self.view.take(Input::LinkClosed);
            self.link = LinkIs::Closed;
            self.asked = None;
            self.adding = None;
            self.waiting.clear();
        }
    }

    fn the_document_comes(&mut self) {
        self.log.push("document".to_string());
        self.view.take(document_at(0, vec![block(1, "one\n")]));
        self.link = if self.waiting.is_empty() {
            LinkIs::Open
        } else {
            LinkIs::OpenAndLooking
        };
    }

    fn a_key_is_pressed(&mut self) {
        let key = KEYS[self.chance.below(KEYS.len())];
        self.log.push(key.to_string());
        self.waiting
            .push_back((key, self.row_chosen_for_the_line()));
        press(&mut self.view, key);
        self.handle_the_keys();
    }

    fn another_list_is_told_of(&mut self) {
        self.is_read |= self.chance.is_one_in(3);
        self.log.push(format!("push, read: {}", self.is_read));
        self.view.take(list_read(WireWhat::Definitions));
    }

    fn the_core_answers(&mut self) {
        if self.link == LinkIs::Opening {
            return self.the_document_comes();
        }
        let is_refused = self.chance.is_one_in(5);
        match self.asked.take() {
            None => {}
            Some(Request::Find { typed, .. }) => self.answer_the_search(typed, is_refused),
            Some(Request::AddBlock { .. }) => self.answer_the_add(is_refused),
            Some(_) => {
                self.view.take(answered(Answer::Looking));
                self.link = LinkIs::Open;
                self.handle_the_keys();
            }
        }
    }

    fn answer_the_search(&mut self, typed: String, is_refused: bool) {
        self.log
            .push(format!("answer to {typed:?}, refused: {is_refused}"));
        self.is_searching = false;
        self.has_all_rows = self.is_read || is_refused;
        self.rows_of = Some(typed);
        if is_refused {
            self.rows = Vec::new();
            self.view.take(refused("unreadable"));
            if self.adding.is_none() {
                self.waiting.clear();
            }
        } else {
            self.rows = self.rows_by_chance();
            self.view.take(found_rows(self.rows.clone(), self.is_read));
        }
        self.handle_the_keys();
    }

    fn rows_by_chance(&mut self) -> Vec<WireFound> {
        let names = NAMES.into_iter().enumerate();
        let rows = names.filter(|_| !self.chance.is_one_in(3));
        rows.map(|(number, name)| WireFound {
            node: Some(node_of(&number.to_string())),
            ..match self.what {
                WireWhat::Lines => row_of_a_line(name, number + 1, "one"),
                WireWhat::Definitions | WireWhat::Files => row_of(name),
            }
        })
        .collect()
    }

    fn answer_the_add(&mut self, is_refused: bool) {
        self.log.push(format!("added: {}", !is_refused));
        if is_refused {
            self.view.take(refused("node_changed"));
            // After a link that closed it may go on: what was typed last is in doubt.
            assert!(said(&self.view).is_some_and(|said| said.starts_with(CHANGED_SINCE)));
            self.adding = None;
            self.waiting.clear();
        } else {
            two_comes(&mut self.view);
            assert_closed(&self.view);
            self.is_open = false;
        }
    }

    /// Goes through the keys that need not wait any more. A key that takes or chooses a row waits for those of the line,
    /// and every key waits for the block.
    fn handle_the_keys(&mut self) {
        let is_gone = self.link == LinkIs::Closed;
        while self.is_open && self.adding.is_none() && (is_gone || self.link == LinkIs::Open) {
            let is_due = self.rows_of.as_ref() != Some(&self.line);
            let next = self.waiting.front().map(|(key, _)| *key);
            let waits = |key| is_due && !is_gone && ["enter", "ctrl-n", "ctrl-p"].contains(&key);
            if next.is_none_or(waits) {
                return;
            }
            let (key, was_chosen) = self.waiting.pop_front().unwrap();
            match key {
                // With no core there is no block to come, and there are no rows of another line.
                "enter" if is_gone => {}
                "ctrl-n" | "ctrl-p" if is_gone && is_due => {}
                "enter" => self.enter_is_handled(was_chosen),
                "ctrl-n" | "ctrl-p" => self.chosen_by_a_key = true,
                "escape" => {
                    assert_closed(&self.view);
                    self.is_open = false;
                }
                letter => {
                    self.line.push_str(letter);
                    self.chosen_by_a_key = false;
                }
            }
        }
    }

    /// It adds the row that was chosen when it was pressed, if there was one. Where it adds nothing, what is behind it is
    /// let go. From here on nothing else is asked for before that row, and it is asked for by its own file and node.
    fn enter_is_handled(&mut self, was_chosen: Option<WireFound>) {
        self.adding = was_chosen.or_else(|| self.row_chosen());
        if self.adding.is_none() {
            return self.waiting.clear();
        }
        self.is_searching = matches!(self.asked, Some(Request::Find { .. }));
        assert!(self.has_all_rows || self.chosen_by_a_key, "{:?}", self.log);
    }

    /// The row that a person sees chosen, where the rows are of the line and no key waits.
    fn row_chosen_for_the_line(&self) -> Option<WireFound> {
        let is_seen = self.waiting.is_empty() && self.rows_of.as_ref() == Some(&self.line);
        self.row_chosen().filter(|_| is_seen)
    }

    fn row_chosen(&self) -> Option<WireFound> {
        self.rows.get(place_of_the_chosen(&self.view)?).cloned()
    }

    fn assert_the_list_has_every_key(&self) {
        let log = &self.log;
        assert_eq!(line(&self.view).as_ref(), Some(&self.line), "{log:?}");
        assert!(self.view.frame().choices.is_some(), "{log:?}");
        let is_for_the_list = match (&self.asked, &self.adding) {
            (Some(Request::LookAtTheDisk), _) | (None, None) => true,
            (Some(Request::Find { .. }), None) => true,
            // The search was sent before the `enter`.
            (Some(Request::Find { .. }), Some(_)) => self.is_searching,
            (Some(asked), Some(row)) => *asked == request_to_add(row),
            _ => false,
        };
        assert!(is_for_the_list, "{:?} after {log:?}", self.asked);
    }
}

/// The place of the row that a person sees chosen.
fn place_of_the_chosen(view: &View) -> Option<usize> {
    let rows = view.frame().choices?.rows;
    rows.iter().position(|row| row.is == ChoiceIs::Chosen)
}

// --- What the core says, by hand -------------------------------------------------------------------

/// A view of block 1, `one`.
fn view_of_one() -> View {
    view_of_blocks_with_mapping(BUILT_IN, vec![block(1, "one\n")])
}

/// The same with the list of definitions open, and the search for `keys` awaited.
fn view_that_asks_for(keys: &str) -> View {
    let mut view = view_of_one();
    press(&mut view, "space a");
    press(&mut view, keys);
    assert_eq!(view.next_request(), Some(Request::LookAtTheDisk));
    view.take(answered(Answer::Looking));
    assert_eq!(view.next_request(), Some(find(&keys.replace(' ', ""))));
    view
}

fn find(typed: &str) -> Request {
    Request::Find {
        what: WireWhat::Definitions,
        typed: typed.to_string(),
    }
}

/// All that the core has found, as functions of `src/b.rs`.
fn found(names: &[&str]) -> Input {
    found_rows(names.iter().map(|name| row_of(name)).collect(), true)
}

/// The same of a core that still reads the repository.
fn found_so_far(names: &[&str]) -> Input {
    found_rows(names.iter().map(|name| row_of(name)).collect(), false)
}

/// The request to add what is listed as `name` below block 1.
fn adding(name: &str) -> Request {
    request_to_add(&row_of(name))
}
