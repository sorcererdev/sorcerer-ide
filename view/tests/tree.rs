//! The tree of the files beside the document: what it shows, what its keys do, what the core is asked for it, and that no key
//! reaches the code while it is open.
//!
//! In version A of `fixed_clock.rs` the function `at` is on lines 28 to 31 with its comment, and `now` on 35 to 37.

mod support;

use sorcerer_ide::protocol::messages::{Request, WireEntry, WireFolder};
use sorcerer_ide_view::frame::SideRowIs;
use sorcerer_ide_view::input::Input;
use sorcerer_ide_view::view::View;
use support::by_hand::refused;
use support::tree::{
    TO_THE_FILE, asked, definition, entry, fifty_files, file, folder, inside, looks_inside,
    open_the_tree_at_the_cursor, row_at_the_cursor, rows, side, the_root_has, view_with_the_tree,
};
use support::{
    A_PATH, Desk, SYSTEM_CLOCK_PATH, VERSION_A, block, press, run, view_of_blocks_with_mapping,
};

const BUILT_IN: &str = "name = \"test\"\nparent = \"vim\"\n";

const NOW: &str = "fn now(&self) -> SystemTime {";
const AT: &str = "pub fn at(time: SystemTime) -> Self {";

const NO_CODE: &str = "this row is no code: there is nothing to show";
const CHANGED_SINCE: &str = "it changed since it was listed: choose again";

// --- What is shown -------------------------------------------------------------------------------------

/// The place and the name of each block.
fn blocks(view: &View) -> Vec<(&str, &str)> {
    let blocks = view.blocks().iter();
    blocks
        .map(|block| (block.file.as_str(), block.first_line.as_str()))
        .collect()
}

/// Opens the tree and closes all that is open in it, so that the cursor is on a folder in the root.
fn open_the_tree(desk: &mut Desk) {
    open_the_tree_at_the_cursor(desk);
    while !row_at_the_cursor(&desk.view).starts_with(" ▸") {
        desk.press("h");
    }
}

// --- Opening and closing -------------------------------------------------------------------------------

#[test]
fn the_tree_opens_beside_the_text_which_has_the_columns_left() {
    let long = format!("// {}\n", "a word or two ".repeat(20));
    let mut view = view_of_blocks_with_mapping(BUILT_IN, vec![block(1, &long)]);
    view.take(Input::Width { columns: 120 });
    let alone = view.frame().rows.len();

    run(&mut view, "tree");

    let frame = view.frame();
    assert_eq!(frame.side.map(|side| side.columns), Some(32));
    assert!(frame.rows.len() > alone, "the long line has more rows");
    assert_eq!(frame.cursor, None);

    view.take(Input::Width { columns: 60 });
    assert_eq!(side(&view).columns, 20, "a third of a narrow window");
}

#[test]
fn closing_it_gives_the_columns_back_and_the_same_rows() {
    let line =
        "a line that is broken in a narrow window, but not in a wide one, as it is so long\n";
    let mut view = view_of_blocks_with_mapping(BUILT_IN, vec![block(1, &line.repeat(50))]);
    view.take(Input::Width { columns: 100 });
    for _ in 0..30 {
        press(&mut view, "j");
    }
    for close in ["q", "escape", "space e"] {
        let before = view.frame();
        run(&mut view, "tree");
        asked(&mut view);
        view.take(refused("refused"));
        assert_ne!(view.frame().rows, before.rows);

        press(&mut view, close.split(' ').next().unwrap());
        close
            .split(' ')
            .skip(1)
            .for_each(|key| press(&mut view, key));

        assert_eq!(view.frame(), before, "{close}");
    }
}

#[test]
fn before_the_window_has_told_its_width_it_opens_and_nothing_is_broken() {
    let mut view = view_of_blocks_with_mapping(BUILT_IN, vec![block(1, &"a ".repeat(300))]);
    let before = view.frame().rows;

    run(&mut view, "tree");

    assert_eq!(side(&view).columns, 32);
    assert_eq!(view.frame().rows, before);
}

#[test]
fn an_empty_document_shows_its_start_page_beside_the_tree() {
    let mut view = view_of_blocks_with_mapping(BUILT_IN, vec![]);

    run(&mut view, "tree");

    assert!(view.frame().start_page.is_some());
    assert!(view.frame().side.is_some());
}

/// Nothing would close it.
#[test]
fn a_mapping_with_no_layer_for_the_tree_does_not_open_it() {
    let toml = "name = \"test\"\n\n[[layer]]\nkeys.\"t\" = \"tree\"\n";
    let mut view = view_of_blocks_with_mapping(toml, vec![block(1, "one\n")]);

    press(&mut view, "t");

    assert_eq!(view.frame().side, None);
    assert!(view.status().contains("no layer with `panel == tree`"));
}

#[test]
fn what_begins_a_line_closes_the_tree_first() {
    let keys = [
        ("space f", "find file"),
        ("space a", "find definition"),
        ("space s p", "find text"),
        ("space s s", "search lines"),
        ("space n", "new file"),
        ("/", "search"),
        (":", "an action"),
    ];
    for (keys, what) in keys {
        let mut view = view_with_the_tree();
        view.take(refused("refused"));

        keys.split(' ').for_each(|key| press(&mut view, key));

        assert_eq!(view.frame().side, None, "{what}");
        assert!(view.frame().prompt.is_some(), "{what}");
    }
}

#[test]
fn what_was_open_is_open_when_it_opens_again() {
    let mut desk = Desk::on_version_a();
    open_the_tree_at_the_cursor(&mut desk);
    desk.press("G l");
    let before = side(&desk.view).rows;
    assert!(before.len() > 10, "the other file is open too");

    desk.press("q");
    let looks = looks_inside(&desk);
    run(&mut desk.view, "tree");

    let opened = desk.view.frame();
    assert_eq!(side(&desk.view).rows, before, "before any answer");
    desk.let_the_reply_come();
    assert_eq!(desk.view.frame(), opened);
    assert_eq!(looks_inside(&desk), looks + 1, "one request for all of it");
}

// --- The keys and the code -----------------------------------------------------------------------------

#[test]
fn no_key_of_the_code_does_anything_while_the_tree_is_open() {
    let mut desk = Desk::on_version_a().at(1033);
    desk.press("i z escape");
    let selections = desk.view.selections().to_vec();
    open_the_tree(&mut desk);
    desk.link.forget_the_requests_seen();

    desk.press("x d d i a u p > > v D ctrl-r space x cmd-v cmd-x .");

    assert_eq!(desk.link.requests_seen(), []);
    assert_eq!(desk.view.selections(), selections);
    assert!(desk.text().contains("zself.time") || desk.text().contains("self.ztime"));
    assert_eq!(desk.view.context("mode"), Some("normal"));
}

#[test]
fn the_wheel_moves_the_tree_and_takes_its_cursor_along() {
    let mut view = view_with_the_tree();
    the_root_has(&mut view, fifty_files());
    let text = view.frame().rows;

    view.take(Input::WheelBeside { rows: 5 });

    assert_eq!(rows(&view)[0], " ▸ f05");
    assert_eq!(row_at_the_cursor(&view), " ▸ f05");
    assert_eq!(view.frame().rows, text);
}

#[test]
fn the_list_of_keys_takes_rows_from_the_tree_and_the_text_alike() {
    let mut view = view_with_the_tree();
    the_root_has(&mut view, fifty_files());
    press(&mut view, "G");
    assert_eq!(rows(&view).len(), 20);

    run(&mut view, "show_keys");

    let frame = view.frame();
    assert_eq!(rows(&view).len(), 20 - frame.key_rows);
    assert_eq!(row_at_the_cursor(&view), " ▸ f49");
    let keys = frame.keys.expect("the list is open");
    assert!(keys.iter().all(|hint| hint.actions != "undo"));
}

// --- Going over it -------------------------------------------------------------------------------------

#[test]
fn l_opens_a_folder_and_h_closes_it() {
    let mut desk = Desk::on_version_a();
    open_the_tree(&mut desk);
    assert_eq!(rows(&desk.view)[0], " ▸ src ◦");

    desk.press("l");
    assert_eq!(rows(&desk.view)[..2], [" ▾ src ◦", "   ▸ platform ◦"]);
    assert_eq!(row_at_the_cursor(&desk.view), " ▾ src ◦");

    desk.press("h");
    assert_eq!(rows(&desk.view)[0], " ▸ src ◦");
    desk.press("tab");
    assert_eq!(rows(&desk.view)[1], "   ▸ platform ◦");
    desk.press("tab");
    assert_eq!(rows(&desk.view)[0], " ▸ src ◦");
}

#[test]
fn l_on_an_open_folder_goes_to_its_first_row() {
    let mut desk = Desk::on_version_a();
    open_the_tree(&mut desk);

    desk.press("l l");

    assert_eq!(row_at_the_cursor(&desk.view), "   ▸ platform ◦");
}

#[test]
fn h_on_a_row_goes_to_what_it_is_in() {
    let mut desk = Desk::on_version_a();
    open_the_tree(&mut desk);
    desk.press(TO_THE_FILE);
    desk.press("j j j");
    assert_eq!(row_at_the_cursor(&desk.view), "             fn at ●");

    desk.press("h");
    assert_eq!(
        row_at_the_cursor(&desk.view),
        "           impl FixedClock ●"
    );
    desk.press("h");
    assert_eq!(row_at_the_cursor(&desk.view), "       ▾ fixed_clock.rs ●");
    desk.press("h h");
    assert_eq!(row_at_the_cursor(&desk.view), "     ▾ adapters ◦");
}

#[test]
fn a_file_opens_into_its_definitions_each_under_the_one_around_it() {
    let mut desk = Desk::on_nodes(&[AT]);
    open_the_tree(&mut desk);

    desk.press(TO_THE_FILE);

    assert_eq!(
        rows(&desk.view)[..10],
        [
            " ▾ src ◦",
            "   ▾ platform ◦",
            "     ▾ adapters ◦",
            "       ▾ fixed_clock.rs ◦",
            "           struct FixedClock",
            "           impl FixedClock ◦",
            "             fn at ●",
            "           impl Clock for Fi…",
            "             fn now",
            "       ▸ system_clock.rs",
        ]
    );
}

#[test]
fn a_file_with_nothing_in_it_to_list_says_why() {
    let mut view = view_with_the_tree();
    the_root_has(&mut view, vec![entry("a", "file"), entry("b", "file")]);
    for (keys, name, is) in [("l", "a", "has_none"), ("G l", "b", "does_not_parse")] {
        press(&mut view, keys);
        asked(&mut view);
        view.take(inside(vec![], vec![file(name, is, vec![])]));
    }

    assert_eq!(
        rows(&view),
        [
            " ▾ a",
            "     no definitions",
            " ▾ b",
            "     it does not parse"
        ]
    );
}

#[test]
fn g_g_and_the_capital_g_go_to_the_ends() {
    let mut desk = Desk::on_version_a();
    open_the_tree(&mut desk);
    desk.press(TO_THE_FILE);
    let last = rows(&desk.view).pop().unwrap();

    desk.press("G");
    assert_eq!(row_at_the_cursor(&desk.view), last);
    desk.press("g g");
    assert_eq!(row_at_the_cursor(&desk.view), " ▾ src ◦");
}

#[test]
fn half_a_window_down_is_ten_rows_and_ends_at_the_last() {
    let mut view = view_with_the_tree();
    let names: Vec<String> = (0..30).map(|number| format!("f{number:02}")).collect();
    the_root_has(
        &mut view,
        names.iter().map(|name| entry(name, "file")).collect(),
    );

    press(&mut view, "ctrl-d");
    assert_eq!(rows(&view)[0], " ▸ f10");
    press(&mut view, "ctrl-d");
    assert_eq!(row_at_the_cursor(&view), " ▸ f29");
    press(&mut view, "ctrl-u");
    press(&mut view, "ctrl-u");
    assert_eq!(row_at_the_cursor(&view), " ▸ f00");
}

// --- Putting it in the buffer --------------------------------------------------------------------------

#[test]
fn enter_puts_the_definition_in_the_buffer_and_the_keys_stay_in_the_tree() {
    let mut desk = Desk::on_nodes(&[AT]);
    open_the_tree(&mut desk);
    desk.press(TO_THE_FILE);
    desk.press("G k");
    assert_eq!(row_at_the_cursor(&desk.view), "             fn now");

    desk.press("enter");

    assert_eq!(blocks(&desk.view), [(A_PATH, AT), (A_PATH, NOW)]);
    let head = desk.view.selections()[0].head();
    assert_eq!(head.block, desk.view.blocks()[1].number);
    assert_eq!(row_at_the_cursor(&desk.view), "             fn now ●");
    assert_eq!(desk.view.frame().cursor, None);
    desk.press("j");
    assert_eq!(row_at_the_cursor(&desk.view), "       ▸ system_clock.rs");
}

#[test]
fn enter_on_a_file_opens_it_and_closes_it_and_adds_nothing() {
    let mut desk = Desk::on_nodes(&[AT]);
    open_the_tree(&mut desk);
    desk.press(TO_THE_FILE);
    let open = rows(&desk.view);
    assert_eq!(row_at_the_cursor(&desk.view), "       ▾ fixed_clock.rs ◦");

    desk.press("enter");
    assert_eq!(row_at_the_cursor(&desk.view), "       ▸ fixed_clock.rs ◦");
    desk.press("enter");
    assert_eq!(rows(&desk.view), open);
    assert_eq!(blocks(&desk.view), [(A_PATH, AT)]);
}

#[test]
fn command_enter_on_a_file_shows_the_whole_file_in_place_of_its_blocks() {
    let mut desk = Desk::on_nodes(&[AT, NOW]);
    open_the_tree(&mut desk);
    desk.press(TO_THE_FILE);

    desk.press("cmd-enter");

    assert_eq!(desk.view.blocks().len(), 1);
    assert_eq!(desk.text(), VERSION_A);
    assert_eq!(row_at_the_cursor(&desk.view), "       ▾ fixed_clock.rs ●");
}

#[test]
fn command_enter_on_what_is_shown_adds_nothing_and_goes_to_it() {
    let mut desk = Desk::on_nodes(&[AT, NOW]);
    open_the_tree(&mut desk);
    desk.press(TO_THE_FILE);
    desk.press("G k cmd-enter");

    assert_eq!(blocks(&desk.view), [(A_PATH, AT), (A_PATH, NOW)]);
    let head = desk.view.selections()[0].head();
    assert_eq!(head.block, desk.view.blocks()[1].number);
}

#[test]
fn enter_on_a_definition_that_has_a_block_takes_it_out_and_again_brings_it_back() {
    let mut desk = Desk::on_nodes(&[AT, NOW]);
    open_the_tree(&mut desk);
    desk.press(TO_THE_FILE);

    desk.press("G k enter");
    assert_eq!(blocks(&desk.view), [(A_PATH, AT)]);
    assert_eq!(row_at_the_cursor(&desk.view), "             fn now");

    desk.press("enter");
    assert_eq!(blocks(&desk.view), [(A_PATH, AT), (A_PATH, NOW)]);
    assert_eq!(row_at_the_cursor(&desk.view), "             fn now ●");
}

/// The text's cursor is in `at`, and `now` goes from below it.
#[test]
fn a_block_that_enter_takes_out_leaves_the_cursor_of_the_text_where_it_is() {
    let mut desk = Desk::on_nodes(&[AT, NOW]);
    let before = desk.view.selections()[0].head();
    open_the_tree(&mut desk);
    desk.press(TO_THE_FILE);

    desk.press("G k enter");

    assert_eq!(desk.view.selections()[0].head(), before);
}

#[test]
fn enter_takes_out_no_larger_block_that_has_the_definition_in_it() {
    let mut desk = Desk::on_version_a();
    open_the_tree(&mut desk);
    desk.press(TO_THE_FILE);

    desk.press("G k enter");

    assert_eq!(desk.view.blocks().len(), 1);
    assert_eq!(desk.text(), VERSION_A);
}

#[test]
fn enter_on_a_folder_opens_it() {
    let mut desk = Desk::on_version_a();
    open_the_tree(&mut desk);

    desk.press("enter");
    assert_eq!(rows(&desk.view)[1], "   ▸ platform ◦");
    desk.press("enter");
    assert_eq!(rows(&desk.view)[0], " ▸ src ◦");
}

#[test]
fn o_puts_it_in_the_buffer_and_closes_the_tree() {
    let mut desk = Desk::on_nodes(&[AT]);
    open_the_tree(&mut desk);
    desk.press(TO_THE_FILE);

    desk.press("G k o");

    let frame = desk.view.frame();
    assert_eq!(frame.side, None);
    assert!(frame.cursor.is_some());
    assert_eq!(blocks(&desk.view), [(A_PATH, AT), (A_PATH, NOW)]);
    desk.press("x");
    assert!(desk.view.blocks()[1].text.contains("    n now(&self)"));
}

#[test]
fn o_on_a_folder_leaves_the_tree_open() {
    let mut desk = Desk::on_version_a();
    open_the_tree(&mut desk);

    desk.press("o");

    assert_eq!(rows(&desk.view)[1], "   ▸ platform ◦");
}

#[test]
fn a_row_that_only_says_something_is_not_taken() {
    let mut view = view_with_the_tree();
    the_root_has(&mut view, vec![entry("a", "file")]);
    press(&mut view, "l");
    asked(&mut view);
    view.take(inside(vec![], vec![file("a", "has_none", vec![])]));

    press(&mut view, "l");
    press(&mut view, "o");

    assert_eq!(view.status(), NO_CODE);
    assert!(view.frame().side.is_some());
    assert_eq!(view.next_request(), None);
}

#[test]
fn a_link_says_where_it_leads_and_is_not_taken() {
    let mut view = view_with_the_tree();
    let link = WireEntry {
        leads_to: Some("../shared".to_string()),
        ..entry("shared", "link")
    };
    the_root_has(&mut view, vec![link]);
    assert_eq!(rows(&view), ["   shared → ../shared"]);
    assert_eq!(side(&view).rows[0].is, SideRowIs::StandsBack);

    press(&mut view, "l");
    press(&mut view, "enter");

    assert_eq!(rows(&view).len(), 1);
    assert_eq!(
        view.status(),
        "shared is a link to ../shared, which is not followed"
    );
    assert_eq!(view.next_request(), None);
}

/// The letters behind it would else be keys of the tree on another row.
#[test]
fn keys_behind_an_enter_wait_for_its_block() {
    let mut desk = Desk::on_nodes(&[AT]);
    open_the_tree(&mut desk);
    desk.press(TO_THE_FILE);
    desk.press("G k");

    desk.press_with_the_reply_held("enter q x");
    assert!(desk.view.frame().side.is_some());
    assert_eq!(desk.view.blocks().len(), 1);

    desk.let_the_reply_come();
    assert_eq!(desk.view.frame().side, None);
    assert!(desk.view.blocks()[1].text.contains("    n now(&self)"));
}

#[test]
fn a_definition_that_changed_since_is_refused_and_its_file_is_asked_again() {
    let mut desk = Desk::on_nodes(&[AT]);
    open_the_tree(&mut desk);
    desk.press(TO_THE_FILE);
    desk.press("G k");
    desk.core.agent_replaces(
        A_PATH,
        NOW,
        "fn now(&self) -> SystemTime {\n        todo!()\n    }",
    );
    let looks = looks_inside(&desk);

    desk.press_with_the_reply_held("enter q x");
    desk.let_the_reply_come();

    assert_eq!(desk.view.status(), CHANGED_SINCE);
    assert_eq!(desk.view.blocks().len(), 1);
    assert_eq!(
        row_at_the_cursor(&desk.view),
        "             fn now",
        "q was for the block"
    );
    // Once for the refusal, and once more where the agent's change is told of while that is asked.
    assert!(looks_inside(&desk) > looks);
    desk.press("enter");
    assert_eq!(desk.view.blocks().len(), 2, "it was read again");
}

// --- The marks and the looks ---------------------------------------------------------------------------

#[test]
fn a_row_is_marked_when_all_of_it_is_shown_and_otherwise_when_a_part_is() {
    let mut desk = Desk::on_nodes(&["impl FixedClock {"]);
    open_the_tree(&mut desk);
    desk.press(TO_THE_FILE);

    let rows = rows(&desk.view);
    assert_eq!(rows[3], "       ▾ fixed_clock.rs ◦");
    assert_eq!(
        rows[4..9],
        [
            "           struct FixedClock",
            "           impl FixedClock ●",
            "             fn at ●",
            "           impl Clock for Fi…",
            "             fn now",
        ]
    );
}

#[test]
fn the_mark_comes_with_the_block_and_goes_with_it() {
    let mut desk = Desk::on_nodes(&[AT, NOW]);
    open_the_tree(&mut desk);
    desk.press(TO_THE_FILE);
    assert_eq!(rows(&desk.view)[8], "             fn now ●");

    desk.press("G k o space x");
    assert_eq!(desk.view.blocks().len(), 1);
    open_the_tree_at_the_cursor(&mut desk);

    assert_eq!(rows(&desk.view)[8], "             fn now");
}

#[test]
fn what_git_ignores_stands_back() {
    let mut desk = Desk::on_version_a();
    desk.core.disk.write("target/a.o", "");
    desk.core.disk.ignore("target");
    open_the_tree(&mut desk);

    let side = side(&desk.view);
    let of = |name: &str| {
        let mut rows = side.rows.iter();
        rows.find(|row| row.text.contains(name)).unwrap().is
    };
    assert_eq!(of("src"), SideRowIs::Plain);
    assert_eq!(of("target"), SideRowIs::StandsBack);
}

#[test]
fn a_long_name_is_cut_and_the_status_row_has_all_of_it() {
    let mut view = view_with_the_tree();
    let name = "a_file_with_a_name_that_is_longer_than_the_tree.rs";
    the_root_has(&mut view, vec![entry(name, "file")]);

    assert_eq!(side(&view).rows[0].text, " ▸ a_file_with_a_name_that_i…");
    assert_eq!(view.status(), name);
    press(&mut view, "l");
    asked(&mut view);
    let now = definition("now", (3, 5));
    view.take(inside(vec![], vec![file(name, "listed", vec![now])]));
    press(&mut view, "l");
    assert_eq!(view.status(), format!("{name}  fn now  lines 3-5"));
}

/// The mark is in the column before the last, with a blank before it.
#[test]
fn no_text_of_a_row_reaches_the_column_of_the_marks() {
    let mut view = view_with_the_tree();
    let names = [
        "a",
        "漢字の名前のファイルはとても長いのです.rs",
        "tab\there",
        "e\u{301}.rs",
    ];
    the_root_has(&mut view, names.map(|name| entry(name, "file")).to_vec());

    for columns in [0, 3, 9, 20, 60, 120] {
        view.take(Input::Width { columns });
        for row in side(&view).rows {
            let width: usize = row.text.chars().map(cells).sum();
            let room = side(&view).columns.saturating_sub(3);
            assert!(width <= room, "{columns}: {:?}", row.text);
        }
    }
}

fn cells(character: char) -> usize {
    match character {
        '\u{301}' => 0,
        '\u{3000}'..='\u{9fff}' => 2,
        _ => 1,
    }
}

#[test]
fn a_folder_of_more_than_1000_says_how_many_more() {
    let mut view = view_with_the_tree();
    let mut root = folder("", vec![entry("a", "file")]);
    root.more = 19_000;
    view.take(inside(vec![root], vec![]));

    press(&mut view, "G");

    assert_eq!(rows(&view)[1], "   … 19,000 more: space f fi…");
    assert_eq!(
        view.status(),
        "… 19,000 more: space f finds one by its path"
    );
}

// --- What the core is asked ----------------------------------------------------------------------------

#[test]
fn an_open_folder_with_nothing_in_it_says_so() {
    let mut view = view_with_the_tree();
    the_root_has(&mut view, vec![entry("a", "folder"), entry("b", "file")]);
    press(&mut view, "l");
    asked(&mut view);
    view.take(inside(vec![folder("a", vec![])], vec![]));

    assert_eq!(rows(&view), [" ▾ a", "     empty", " ▸ b"]);
    assert_eq!(side(&view).rows[1].is, SideRowIs::StandsBack);
    press(&mut view, "l enter");
    assert_eq!(view.status(), NO_CODE);
}

/// The core answers as much as it can in a moment. What is left out is still due.
#[test]
fn a_path_that_is_left_out_of_the_reply_is_asked_for_again() {
    let mut view = view_with_the_tree();
    the_root_has(&mut view, vec![entry("a", "file"), entry("b", "file")]);
    let one = || file("a", "listed", vec![definition("one", (1, 1))]);
    for (keys, read) in [("l", one()), ("G l", file("b", "has_none", vec![]))] {
        press(&mut view, keys);
        asked(&mut view);
        view.take(inside(vec![], vec![read]));
    }

    press(&mut view, "r");
    let (_, files) = asked(&mut view);
    assert_eq!(files, ["a", "b"]);

    view.take(inside(
        vec![folder("", vec![entry("a", "file"), entry("b", "file")])],
        vec![one()],
    ));
    assert!(!view.settled());
    let (_, files) = asked(&mut view);
    assert_eq!(files, ["b"]);

    view.take(inside(vec![], vec![file("b", "has_none", vec![])]));
    assert!(view.settled());
    let shown = [" ▾ a", "     fn one", " ▾ b", "     no definitions"];
    assert_eq!(rows(&view), shown);
}

/// Else it would be asked without end.
#[test]
fn a_reply_with_nothing_in_it_and_a_refusal_are_said_and_asked_no_more() {
    let replies = [
        (inside(vec![], vec![]), "it cannot be read"),
        (refused("too_many_paths"), "no."),
    ];
    for (reply, why) in replies {
        let mut view = view_with_the_tree();

        view.take(reply);

        assert_eq!(rows(&view), [format!("   {why}")]);
        assert_eq!(view.next_request(), None);
        press(&mut view, "r");
        assert_eq!(asked(&mut view), (vec!["".to_string()], vec![]));
    }
}

#[test]
fn a_folder_that_is_gone_goes_from_the_tree_and_what_it_was_in_is_read_again() {
    let mut view = view_with_the_tree();
    the_root_has(&mut view, vec![entry("a", "folder")]);
    press(&mut view, "l");
    asked(&mut view);

    let gone = WireFolder {
        is: "gone".to_string(),
        ..folder("a", vec![])
    };
    view.take(inside(vec![gone], vec![]));

    assert_eq!(asked(&mut view), (vec!["".to_string()], vec![]));
    the_root_has(&mut view, vec![entry("b", "file")]);
    assert_eq!(rows(&view), [" ▸ b"]);
    assert_eq!(view.next_request(), None);
}

#[test]
fn a_closed_tree_asks_nothing_and_takes_the_answer_that_was_on_its_way() {
    let mut view = view_with_the_tree();
    press(&mut view, "q");

    the_root_has(&mut view, vec![entry("a", "folder")]);

    assert_eq!(view.next_request(), None);
    assert!(view.settled());
    run(&mut view, "tree");
    assert_eq!(rows(&view), [" ▸ a"]);
}

#[test]
fn an_edit_goes_before_what_is_due_in_the_tree() {
    let mut desk = Desk::on_nodes(&[AT]);
    open_the_tree(&mut desk);
    desk.press(TO_THE_FILE);
    desk.press("G k");
    desk.link.forget_the_requests_seen();

    press(&mut desk.view, "r");
    press(&mut desk.view, "enter");
    desk.let_the_reply_come();

    let seen = desk.link.requests_seen();
    assert!(matches!(seen[0], Request::AddBlock { .. }), "{seen:?}");
    assert!(
        matches!(seen.last(), Some(Request::Inside { .. })),
        "{seen:?}"
    );
}

#[test]
fn without_a_core_the_tree_stays_and_another_connection_has_it_read_again() {
    let mut desk = Desk::on_version_a();
    open_the_tree(&mut desk);
    desk.press(TO_THE_FILE);
    let before = rows(&desk.view);
    press(&mut desk.view, "r");
    desk.view.next_request();

    desk.lose_the_connection();
    assert_eq!(rows(&desk.view), before);
    assert!(desk.view.status().starts_with("the core is not answering"));
    press(&mut desk.view, "k");
    desk.core.disk.write(SYSTEM_CLOCK_PATH, "fn now() {}\n");
    desk.core.disk.write("src/platform/adapters/a.rs", "");
    desk.connect_again();

    assert_eq!(rows(&desk.view)[3], "       ▸ a.rs");
}
