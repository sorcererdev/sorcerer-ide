//! The tree of the files opens on the code under the cursor, and keeps up with what changes: with what an agent does, with
//! the disk once the person comes back, and with another connection.
//!
//! In version A of `fixed_clock.rs` the function `at` is on lines 28 to 31 with its comment, and `now` on 35 to 37.

mod support;

use sorcerer_ide::protocol::messages::{
    Message, Push, WireBlock, WireDefinitionInside, WireFileInside, WireWhat,
};
use sorcerer_ide::workspace::commands::rename_file::{RenameFileRequest, rename_file};
use sorcerer_ide::workspace::{Author, FilePath, SessionNumber};
use sorcerer_ide_view::input::Input;
use sorcerer_ide_view::view::View;
use support::by_hand::{change, list_changed, lost, pushed, refused};
use support::tree::{
    asked, definition, entry, fifty_files, file, folder, inside, looks_inside,
    open_the_tree_at_the_cursor, row_at_the_cursor, rows, side, the_root_has, view_with_the_tree,
};
use support::{A_PATH, Desk, block, press, run, view_of_blocks_with_mapping};

const BUILT_IN: &str = "name = \"test\"\nparent = \"vim\"\n";

const NOW: &str = "fn now(&self) -> SystemTime {";
const AT: &str = "pub fn at(time: SystemTime) -> Self {";

// --- A core by hand ------------------------------------------------------------------------------------

/// A view whose cursor is on line 12 of `src/a.rs`, of which a block shows the lines from 11 on. The tree is open, and it
/// has asked for all that is on the way there.
fn view_with_the_tree_on_line_12() -> View {
    let shown = WireBlock {
        kind: "function_item".to_string(),
        lines: (11, 13),
        ..block(1, "one\ntwo\nthree\n")
    };
    let mut view = view_of_blocks_with_mapping(BUILT_IN, vec![shown]);
    press(&mut view, "j");
    run(&mut view, "tree");
    let folders = vec!["".to_string(), "src".to_string()];
    assert_eq!(asked(&mut view), (folders, vec!["src/a.rs".to_string()]));
    view
}

/// `src/a.rs` with `outer` on lines 10 to 20, `inner` on 11 to 13 and `other` on 30.
fn the_file() -> WireFileInside {
    file("src/a.rs", "listed", definitions())
}

fn definitions() -> Vec<WireDefinitionInside> {
    vec![
        definition("outer", (10, 20)),
        definition("inner", (11, 13)),
        definition("other", (30, 30)),
    ]
}

/// The core says what is in the root and in `src`, and not yet what is in the file.
fn the_folders() -> Input {
    let root = folder("", vec![entry("docs", "folder"), entry("src", "folder")]);
    let src = folder("src", vec![entry("a.rs", "file"), entry("b.rs", "file")]);
    inside(vec![root, src], vec![])
}

fn to_review(file: &str) -> Input {
    Input::FromCore(Message::Push(Push::ToReview {
        file: file.to_string(),
        change: 1,
        lines: vec![(1, 1)],
        taken_out: vec![],
    }))
}

fn list_read(what: WireWhat) -> Input {
    Input::FromCore(Message::Push(Push::ListRead { what }))
}

/// A view with no cursor in its text, whose tree has the open folder `src` with `a.rs`, and the closed one `docs`. Nothing
/// is due, and the cursor is on `src`.
fn view_with_src_open() -> View {
    let mut view = view_with_the_tree();
    let folders = vec![entry("docs", "folder"), entry("src", "folder")];
    the_root_has(&mut view, folders);
    press(&mut view, "j l");
    asked(&mut view);
    let entries = vec![entry("a.rs", "file")];
    view.take(inside(vec![folder("src", entries)], vec![]));
    assert_eq!(rows(&view), [" ▸ docs", " ▾ src ◦", "   ▸ a.rs ◦"]);
    assert_eq!(view.next_request(), None);
    view
}

// --- Where it opens ------------------------------------------------------------------------------------

#[test]
fn the_tree_opens_on_the_definition_under_the_cursor() {
    let mut desk = Desk::on_version_a().at(1033);

    open_the_tree_at_the_cursor(&mut desk);

    assert_eq!(row_at_the_cursor(&desk.view), "             fn now ●");
    assert_eq!(looks_inside(&desk), 1, "one request for all of the way");
}

#[test]
fn it_goes_by_the_lines_of_the_file_and_not_by_those_of_the_block() {
    let mut desk = Desk::on_nodes(&[AT]);

    open_the_tree_at_the_cursor(&mut desk);

    assert_eq!(row_at_the_cursor(&desk.view), "             fn at ●");
}

#[test]
fn where_the_cursor_is_in_no_definition_it_opens_on_the_file() {
    let mut desk = Desk::on_version_a();

    open_the_tree_at_the_cursor(&mut desk);

    assert_eq!(row_at_the_cursor(&desk.view), "       ▾ fixed_clock.rs ●");
}

#[test]
fn with_no_block_it_opens_as_it_was_left() {
    let mut view = view_with_src_open();
    press(&mut view, "j");
    press(&mut view, "q");

    run(&mut view, "tree");

    assert_eq!(rows(&view), [" ▸ docs", " ▾ src ◦", "   ▸ a.rs ◦"]);
    assert_eq!(row_at_the_cursor(&view), "   ▸ a.rs ◦");
}

/// The way there comes in parts. The rows only grow below, and the cursor goes down among them.
#[test]
fn each_answer_takes_the_cursor_nearer_to_the_code() {
    let mut view = view_with_the_tree_on_line_12();

    view.take(the_folders());
    assert_eq!(row_at_the_cursor(&view), "   ▾ a.rs ◦");
    assert_eq!(
        asked(&mut view),
        (vec![], vec!["src/a.rs".to_string()]),
        "it is still due"
    );

    view.take(inside(vec![], vec![the_file()]));
    assert_eq!(row_at_the_cursor(&view), "         fn inner ●");
    assert_eq!(view.next_request(), None);
}

#[test]
fn a_file_that_no_folder_has_leaves_the_cursor_on_the_deepest_folder_there_is() {
    let mut view = view_with_the_tree_on_line_12();
    let root = folder("", vec![entry("docs", "folder"), entry("src", "folder")]);
    let src = folder("src", vec![entry("b.rs", "file")]);

    view.take(inside(
        vec![root, src],
        vec![file("src/a.rs", "gone", vec![])],
    ));

    assert_eq!(row_at_the_cursor(&view), " ▾ src ◦");
}

#[test]
fn a_key_that_moves_the_cursor_ends_the_wish() {
    for (key, stays_on) in [
        ("k", "       fn outer ◦"),
        ("j", "       fn other"),
        ("g g", " ▸ docs"),
    ] {
        let mut view = view_with_the_tree_on_line_12();
        view.take(the_folders());
        asked(&mut view);
        view.take(inside(vec![], vec![the_file()]));
        press(&mut view, "q");
        run(&mut view, "tree");
        asked(&mut view);

        press(&mut view, key);
        assert_eq!(row_at_the_cursor(&view), stays_on, "all is known here");
        view.take(the_folders());
        asked(&mut view);
        view.take(inside(vec![], vec![the_file()]));

        assert_eq!(row_at_the_cursor(&view), stays_on);
    }
}

/// `space e j` typed at once: the `j` goes on from the row that the tree opens on.
#[test]
fn a_key_behind_the_first_opening_acts_once_the_code_is_there() {
    let mut view = view_with_the_tree_on_line_12();

    press(&mut view, "j");
    view.take(the_folders());
    assert_eq!(row_at_the_cursor(&view), "   ▾ a.rs ◦", "it waits still");
    asked(&mut view);
    view.take(inside(vec![], vec![the_file()]));

    assert_eq!(row_at_the_cursor(&view), "       fn other");
}

/// The lines of the code are those of the moment when the tree opened. What comes later may have moved them.
#[test]
fn once_it_is_there_the_cursor_stays_on_its_row_whatever_changes() {
    let mut view = view_with_the_tree_on_line_12();
    view.take(the_folders());
    asked(&mut view);
    view.take(inside(vec![], vec![the_file()]));

    view.take(to_review("src/a.rs"));
    asked(&mut view);
    let later = vec![
        definition("new", (10, 14)),
        definition("outer", (20, 30)),
        definition("inner", (21, 23)),
    ];
    let src = folder("src", vec![entry("a.rs", "file")]);
    view.take(inside(vec![src], vec![file("src/a.rs", "listed", later)]));

    assert_eq!(row_at_the_cursor(&view), "         fn inner");
}

#[test]
fn a_place_far_down_is_shown_in_the_middle_with_what_is_around_it() {
    let mut view = view_with_the_tree_on_line_12();
    let files = fifty_files().into_iter();
    let entries = files.chain([entry("src", "folder"), entry("t", "file")]);
    let src = folder("src", vec![entry("a.rs", "file")]);

    view.take(inside(
        vec![folder("", entries.collect()), src],
        vec![the_file()],
    ));

    assert_eq!(row_at_the_cursor(&view), "         fn inner ●");
    let rows = rows(&view);
    assert!(rows.contains(&" ▾ src ◦".to_string()), "{rows:?}");
    assert!(rows.contains(&"       fn other".to_string()), "{rows:?}");
}

/// Under a person who goes over the rows the row that they are on stays where it is on the screen.
#[test]
fn rows_that_come_above_leave_the_cursor_where_it_is_on_the_screen() {
    let mut view = view_with_the_tree();
    let mut entries = vec![entry("a", "folder")];
    entries.extend(fifty_files());
    the_root_has(&mut view, entries.clone());
    press(&mut view, "l");
    asked(&mut view);
    let has = |names: &[&str]| folder("a", names.iter().map(|name| entry(name, "file")).collect());
    view.take(inside(vec![has(&["one"])], vec![]));
    press(&mut view, "r");
    asked(&mut view);
    press(&mut view, "j j j j");
    let before = side(&view).cursor;

    let root = folder("", entries);
    view.take(inside(vec![root, has(&["more", "one", "two"])], vec![]));

    assert_eq!(row_at_the_cursor(&view), " ▸ f02");
    assert_eq!(side(&view).cursor, before);
}

// --- What an agent does --------------------------------------------------------------------------------

#[test]
fn a_file_that_an_agent_makes_comes_into_its_open_folder() {
    let mut desk = Desk::on_version_a();
    open_the_tree_at_the_cursor(&mut desk);
    let on = row_at_the_cursor(&desk.view);

    desk.core
        .agent_makes_a_file("src/platform/adapters/a.rs", "fn a() {}\n");
    desk.take_all_that_is_told();

    assert_eq!(rows(&desk.view)[3], "       ▸ a.rs");
    assert_eq!(row_at_the_cursor(&desk.view), on);
}

/// The folder above is open, and has not heard of this one.
#[test]
fn a_folder_that_an_agent_makes_comes_with_its_first_file() {
    let mut desk = Desk::on_version_a();
    open_the_tree_at_the_cursor(&mut desk);

    desk.core
        .agent_makes_a_file("src/new/deep/a.rs", "fn a() {}\n");
    desk.take_all_that_is_told();

    assert_eq!(rows(&desk.view)[..2], [" ▾ src ◦", "   ▸ new"]);
}

#[test]
fn a_definition_that_an_agent_writes_comes_into_its_open_file() {
    let mut desk = Desk::on_nodes(&[NOW]);
    open_the_tree_at_the_cursor(&mut desk);

    let new = "pub fn before(&self) {}";
    desk.core.agent_puts_above(A_PATH, AT, new);
    desk.take_all_that_is_told();

    let rows = rows(&desk.view);
    assert!(rows.contains(&"             fn before".to_string()));
    assert_eq!(row_at_the_cursor(&desk.view), "             fn now ●");
}

#[test]
fn a_file_that_goes_takes_its_rows_along_and_the_cursor_keeps_its_place() {
    let mut view = view_with_the_tree();
    let names = ["a", "b", "c", "d", "e"];
    let files = |names: &[&str]| names.iter().map(|name| entry(name, "file")).collect();
    the_root_has(&mut view, files(&names));
    press(&mut view, "j l");
    asked(&mut view);
    let one = vec![definition("one", (1, 1))];
    view.take(inside(vec![], vec![file("b", "listed", one)]));
    press(&mut view, "j");
    assert_eq!(row_at_the_cursor(&view), "     fn one");

    view.take(to_review("b"));
    asked(&mut view);
    let root = folder("", files(&["a", "c", "d", "e"]));
    view.take(inside(vec![root], vec![file("b", "gone", vec![])]));

    assert_eq!(rows(&view), [" ▸ a", " ▸ c", " ▸ d", " ▸ e"]);
    assert_eq!(side(&view).cursor, Some(2));
}

/// The cursor stays with the text it is on, and not with the number that this has among those of its name. Once that text is
/// another it is on the one at its place.
#[test]
fn a_definition_of_the_same_name_that_comes_above_takes_no_cursor() {
    let mut view = view_with_the_tree();
    the_root_has(&mut view, vec![entry("a.rs", "file")]);
    press(&mut view, "l");
    asked(&mut view);
    view.take(news(&["one", "two"]));
    press(&mut view, "j j");
    assert_eq!(view.status(), "a.rs  fn new  line 2");

    for (texts, is_on) in [
        (&["above", "one", "two"][..], 3),
        (&["above", "two"], 2),
        (&["above", "changed", "below"], 2),
    ] {
        press(&mut view, "r");
        asked(&mut view);
        view.take(news(texts));
        assert_eq!(view.status(), format!("a.rs  fn new  line {is_on}"));
    }
}

/// `a.rs` has a `fn new` on each line, with these texts.
fn news(texts: &[&str]) -> Input {
    let with_a_text = |(number, text): (usize, &&str)| {
        let mut new = definition("new", (number + 1, number + 1));
        new.node.hash = text.to_string();
        new
    };
    let definitions = texts.iter().enumerate().map(with_a_text).collect();
    let root = folder("", vec![entry("a.rs", "file")]);
    inside(vec![root], vec![file("a.rs", "listed", definitions)])
}

#[test]
fn a_file_that_an_agent_moves_leaves_its_old_folder() {
    let mut desk = Desk::on_nodes(&[NOW]);
    for path in ["docs/x.md", "lib/a.rs", "lib/b.rs"] {
        desk.core.disk.write(path, "");
    }
    open_the_tree_at_the_cursor(&mut desk);
    desk.press("g g l j j l");
    let before = [" ▾ docs", "   ▸ x.md", " ▾ lib", "   ▸ a.rs", "   ▸ b.rs"];
    assert_eq!(rows(&desk.view)[..5], before);

    let request = RenameFileRequest {
        file: FilePath::new("lib/a.rs").unwrap(),
        to: FilePath::new("docs/a.rs").unwrap(),
        author: Author::Session(SessionNumber::FIRST),
    };
    rename_file(&desk.core.workspace, &request).unwrap();
    desk.take_all_that_is_told();

    let after = [" ▾ docs", "   ▸ a.rs", "   ▸ x.md", " ▾ lib", "   ▸ b.rs"];
    assert_eq!(rows(&desk.view)[..5], after);
}

#[test]
fn a_renamed_folder_is_closed_under_its_new_name() {
    let mut view = view_with_src_open();

    view.take(to_review("src/a.rs"));
    view.take(to_review("lib/a.rs"));
    let (folders, _) = asked(&mut view);
    assert_eq!(folders, ["", "src"]);
    let root = folder("", vec![entry("docs", "folder"), entry("lib", "folder")]);
    let gone = sorcerer_ide::protocol::messages::WireFolder {
        is: "gone".to_string(),
        ..folder("src", vec![])
    };
    view.take(inside(vec![root, gone], vec![]));

    assert_eq!(rows(&view), [" ▸ docs", " ▸ lib"]);
}

#[test]
fn a_change_in_a_closed_folder_asks_nothing() {
    let mut view = view_with_src_open();

    view.take(to_review("docs/plan.md"));
    view.take(to_review("docs/deep/plan.md"));

    assert_eq!(view.next_request(), None);
    assert!(view.settled());
}

#[test]
fn what_is_told_of_a_block_has_its_file_read_again() {
    let shown = || block(1, "one\n");
    let pushes = [
        pushed(change(1, 0, "x")),
        list_changed(1, &[1], vec![shown()]),
        lost(1, 1),
    ];
    for push in pushes {
        let mut view = view_of_blocks_with_mapping(BUILT_IN, vec![shown()]);
        run(&mut view, "tree");
        asked(&mut view);
        view.take(the_folders());
        asked(&mut view);
        view.take(inside(vec![], vec![the_file()]));

        view.take(push.clone());

        let folders_and_files = (vec!["src".to_string()], vec!["src/a.rs".to_string()]);
        assert_eq!(asked(&mut view), folders_and_files, "{push:?}");
    }
}

#[test]
fn another_list_of_the_repository_has_all_that_is_open_read_again() {
    for what in [WireWhat::Files, WireWhat::Definitions] {
        let mut view = view_with_src_open();

        view.take(list_read(what));

        assert_eq!(asked(&mut view).0, ["", "src"], "{what:?}");
    }
}

#[test]
fn many_changes_while_one_request_is_out_ask_once_more() {
    let mut view = view_with_src_open();
    view.take(to_review("src/a.rs"));
    assert_eq!(asked(&mut view).0, ["src"]);

    for name in ["b", "c", "d"] {
        view.take(to_review(&format!("src/{name}.rs")));
        assert_eq!(view.next_request(), None, "one is out");
    }
    let old = || vec![folder("src", vec![entry("a.rs", "file")])];
    view.take(inside(old(), vec![]));

    assert_eq!(asked(&mut view).0, ["src"], "that answer may be older");
    view.take(inside(old(), vec![]));
    assert_eq!(view.next_request(), None);
}

// --- The disk and the connection -----------------------------------------------------------------------

#[test]
fn r_reads_every_open_row_again() {
    let mut desk = Desk::on_version_a();
    open_the_tree_at_the_cursor(&mut desk);
    let looks = looks_inside(&desk);
    desk.core.disk.write("a.txt", "one\n");
    desk.core.disk.write("src/platform/a.txt", "one\n");

    desk.press("r");

    assert_eq!(looks_inside(&desk), looks + 1);
    let rows = rows(&desk.view);
    assert!(rows.contains(&" ▸ a.txt".to_string()), "{rows:?}");
    assert!(rows.contains(&"     ▸ a.txt".to_string()), "{rows:?}");
}

#[test]
fn coming_back_to_the_window_reads_them_again() {
    let mut desk = Desk::on_version_a();
    open_the_tree_at_the_cursor(&mut desk);
    desk.core.disk.write("a.txt", "one\n");

    desk.become_active();

    assert!(rows(&desk.view).contains(&" ▸ a.txt".to_string()));
}

#[test]
fn after_a_new_connection_the_tree_stays_and_is_read_again() {
    let mut desk = Desk::on_version_a().at(1033);
    open_the_tree_at_the_cursor(&mut desk);
    let before = side(&desk.view);

    desk.lose_the_connection();
    assert_eq!(side(&desk.view), before);
    desk.core.disk.write("a.txt", "one\n");
    desk.connect_again();

    assert!(rows(&desk.view).contains(&" ▸ a.txt".to_string()));
    assert_eq!(row_at_the_cursor(&desk.view), "             fn now ●");
}

#[test]
fn a_closed_tree_asks_nothing() {
    let mut view = view_with_src_open();
    press(&mut view, "q");

    view.take(to_review("src/a.rs"));
    view.take(list_read(WireWhat::Files));

    assert_eq!(view.next_request(), None);
    assert!(view.settled());
}

/// The wish has had its answer then, and does not come up at the next one.
#[test]
fn a_refusal_ends_the_wish_too() {
    let mut view = view_with_the_tree_on_line_12();

    view.take(refused("refused"));
    press(&mut view, "r");
    asked(&mut view);
    view.take(the_folders());

    assert_eq!(row_at_the_cursor(&view), " ▸ docs");
}
