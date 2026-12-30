//! Keys pressed in the tree before the core has said what is in the folder that opened: typed at once they do what they do
//! typed slowly. The core has `src/platform/adapters/fixed_clock.rs`.

mod support;

use sorcerer_ide::protocol::messages::{Request, WireBlock};
use sorcerer_ide_view::input::Input;
use sorcerer_ide_view::view::View;
use support::by_hand::{list_changed, refused};
use support::tree::{
    TO_THE_FILE, asked, definition, entry, file, folder, inside, row_at_the_cursor, rows,
    the_root_has, view_with_the_tree,
};
use support::{Desk, block, press, run, view_of_blocks_with_mapping};

/// The tree is open on `src`, of which the core has said nothing yet, and the open `zz.rs` is below that.
fn desk() -> Desk {
    let mapping = "name = \"test\"\nparent = \"vim\"\n";
    let mut desk = Desk::on_a_file(mapping, "zz.rs", "fn z() {}\n");
    desk.core.disk.write("src/zz.rs", "fn z() {}\n");
    desk.press("space e g g");
    assert_eq!(rows(&desk.view)[..2], [" ▸ src", " ▾ zz.rs ●"]);
    desk
}

/// The rows, the row with the cursor, and the places of the blocks.
fn seen(view: &View) -> (Vec<String>, String, Vec<String>) {
    let blocks = view.blocks().iter();
    let blocks = blocks.map(|block| format!("{} {}", block.file, block.first_line));
    (rows(view), row_at_the_cursor(view), blocks.collect())
}

/// `a` is a folder, and `l` has opened it. The core is asked for that alone, and `j` is in line.
fn view_that_waits_for_a() -> View {
    let mut view = view_with_the_tree();
    the_root_has(&mut view, vec![entry("a", "folder"), entry("b", "file")]);
    press(&mut view, "l");
    assert_eq!(asked(&mut view), (vec!["a".to_string()], vec![]));
    press(&mut view, "j");
    assert_eq!(row_at_the_cursor(&view), " ▾ a", "the key waits");
    view
}

#[test]
fn what_is_typed_at_once_does_what_it_does_typed_slowly() {
    let to_the_file = TO_THE_FILE;
    let to_the_definition = format!("{TO_THE_FILE} G k k tab tab enter");
    for keys in [
        "l j enter",
        "tab j enter",
        "enter j j l",
        "l l l l h h l j",
        "tab tab j",
        to_the_file,
        &to_the_definition,
    ] {
        let mut slowly = desk();
        slowly.press(keys);
        let mut at_once = desk();
        at_once.press_with_the_reply_held(keys);
        at_once.let_the_reply_come();

        assert_eq!(seen(&at_once.view), seen(&slowly.view), "{keys}");
    }
}

#[test]
fn a_key_behind_a_folder_that_opens_acts_on_the_rows_that_come() {
    let mut view = view_that_waits_for_a();

    view.take(inside(vec![folder("a", vec![entry("c", "file")])], vec![]));

    assert_eq!(rows(&view), [" ▾ a", "   ▸ c", " ▸ b"]);
    assert_eq!(row_at_the_cursor(&view), "   ▸ c");
}

/// The tree has opened and all of it is asked for, which can take long. The folder that a person opens goes first.
#[test]
fn the_path_that_a_key_waits_for_is_asked_for_alone() {
    let mut view = view_with_the_tree();
    the_root_has(&mut view, vec![entry("a", "file"), entry("b", "folder")]);
    press(&mut view, "l");
    asked(&mut view);
    let one = vec![definition("one", (1, 1))];
    view.take(inside(vec![], vec![file("a", "listed", one)]));

    press(&mut view, "r");
    press(&mut view, "G l l");

    assert_eq!(asked(&mut view), (vec!["b".to_string()], vec![]));
    view.take(inside(vec![folder("b", vec![entry("c", "file")])], vec![]));
    assert_eq!(row_at_the_cursor(&view), "   ▸ c");
    let (folders, files) = asked(&mut view);
    assert_eq!(
        (folders, files),
        (vec!["".to_string()], vec!["a".to_string()])
    );
}

#[test]
fn a_folder_with_no_rows_to_give_lets_go_of_what_was_typed_behind_it() {
    let mut cannot_be_read = folder("a", vec![]);
    cannot_be_read.is = "refused".to_string();
    let mut gone = folder("a", vec![]);
    gone.is = "gone".to_string();
    for answer in [
        inside(vec![gone], vec![]),
        inside(vec![cannot_be_read], vec![]),
        inside(vec![], vec![]),
        refused("refused"),
        Input::LinkClosed,
    ] {
        let mut view = view_that_waits_for_a();

        view.take(answer);

        assert!(
            row_at_the_cursor(&view).ends_with(" a"),
            "the `j` is let go"
        );
        press(&mut view, "j");
        assert!(!row_at_the_cursor(&view).ends_with(" a"), "the next acts");
    }
}

#[test]
fn what_was_read_already_opens_at_once_and_nothing_waits() {
    let mut view = view_that_waits_for_a();
    view.take(inside(vec![folder("a", vec![entry("c", "file")])], vec![]));

    press(&mut view, "h h l j");

    assert_eq!(rows(&view), [" ▾ a", "   ▸ c", " ▸ b"]);
    assert_eq!(row_at_the_cursor(&view), "   ▸ c");
    let (folders, _) = asked(&mut view);
    assert_eq!(folders, ["a"], "it is read again all the same");
}

#[test]
fn a_tree_that_opens_again_has_its_keys_at_once() {
    let mut view = view_that_waits_for_a();
    view.take(inside(vec![folder("a", vec![entry("c", "file")])], vec![]));

    press(&mut view, "q");
    press(&mut view, "space e");
    press(&mut view, "g g j");

    assert_eq!(row_at_the_cursor(&view), "   ▸ c");
}

/// `o` has nothing to put in the document, so the tree stays open, also once the folder is read.
#[test]
fn o_on_a_folder_that_is_read_only_then_leaves_the_tree_open() {
    let mut desk = desk();

    desk.press_with_the_reply_held("o j");
    desk.let_the_reply_come();

    assert!(desk.view.frame().side.is_some());
    assert_eq!(row_at_the_cursor(&desk.view), "   ▸ platform");
}

#[test]
fn without_a_core_no_key_of_the_tree_waits() {
    let mut desk = desk();
    desk.lose_the_connection();

    desk.press("l l j");

    assert_eq!(row_at_the_cursor(&desk.view), " ▾ zz.rs ●");
}

// --- Behind the key that opens the tree ----------------------------------------------------------------

const BEHIND_THE_OPENING: [&str; 8] = [
    "space e enter",
    "space e o",
    "space e l",
    "space e h",
    "space e tab",
    "space e j enter",
    "space e k enter",
    "space e G enter",
];

/// What is seen of a tree that may be closed again, as `o` does.
fn seen_or_closed(view: &View) -> (Option<(Vec<String>, String)>, Vec<String>) {
    let blocks = view.blocks().iter();
    let blocks = blocks.map(|block| format!("{} {:?}", block.file, block.lines));
    let is_open = view.frame().side.is_some();
    let tree = is_open.then(|| (rows(view), row_at_the_cursor(view)));
    (tree, blocks.collect())
}

fn assert_typed_at_once_does_the_same(new: impl Fn() -> Desk) {
    for keys in BEHIND_THE_OPENING {
        let mut slowly = new();
        slowly.press(keys);
        let mut at_once = new();
        at_once.press_with_the_reply_held(keys);
        at_once.let_the_reply_come();

        let (at_once, slowly) = (seen_or_closed(&at_once.view), seen_or_closed(&slowly.view));
        assert_eq!(at_once, slowly, "{keys}");
    }
}

fn desk_on_now() -> Desk {
    let desk = Desk::on_nodes(&["fn now(&self) -> SystemTime {"]);
    desk.core.disk.write("docs/a.md", "# One\n");
    desk.core.disk.write("zz.rs", "fn z() {}\n");
    desk
}

#[test]
fn keys_behind_the_first_opening_act_on_the_rows_that_come() {
    assert_typed_at_once_does_the_same(desk_on_now);
}

#[test]
fn keys_behind_an_opening_in_a_folder_never_read_act_on_the_rows_that_come() {
    assert_typed_at_once_does_the_same(|| {
        let mut desk = desk_on_now();
        desk.core.disk.write("docs/deep/b.md", "# One\n\n## Two\n");
        desk.press("space e q space f");
        "docs/deep/b.md"
            .chars()
            .for_each(|typed| desk.press(&typed.to_string()));
        desk.press("enter");
        desk
    });
}

/// `docs` is open too and due, and is not on the way to `src/deep/a.rs`.
#[test]
fn the_way_to_the_code_is_asked_for_in_one_request_and_nothing_with_it() {
    let mut view = view_on("src/deep/a.rs");
    run(&mut view, "tree");
    let (folders, files) = asked(&mut view);
    assert_eq!(folders, ["", "src", "src/deep"]);
    assert_eq!(files, ["src/deep/a.rs"]);

    let root = folder("", vec![entry("docs", "folder"), entry("src", "folder")]);
    view.take(inside(vec![root], vec![]));
    let (folders, _) = asked(&mut view);
    assert_eq!(folders, ["src", "src/deep"], "the rest of it");
    let src = folder("src", vec![entry("deep", "folder")]);
    let deep = folder("src/deep", vec![entry("a.rs", "file")]);
    let one = vec![definition("one", (1, 1))];
    view.take(inside(
        vec![src, deep],
        vec![file("src/deep/a.rs", "listed", one)],
    ));
    press(&mut view, "g g l");
    let (folders, _) = asked(&mut view);
    assert_eq!(folders, ["docs"]);
    view.take(inside(vec![folder("docs", vec![])], vec![]));
    press(&mut view, "q");

    view.take(list_changed(1, &[2], vec![shown(2, "lib/b.rs")]));
    run(&mut view, "tree");

    let (folders, files) = asked(&mut view);
    assert_eq!(folders, ["", "lib"]);
    assert_eq!(files, ["lib/b.rs"]);
}

/// The way is not read to its end, and never will be. The line goes on from the row that is nearest to the code.
#[test]
fn a_way_that_ends_early_never_holds_the_keys() {
    let root = || folder("", vec![entry("a", "file"), entry("src", "folder")]);
    let mut beyond_the_first_1000 = folder("src", vec![entry("b", "file")]);
    beyond_the_first_1000.more = 5000;
    let mut gone = folder("src/deep", vec![]);
    gone.is = "gone".to_string();
    let mut unreadable = folder("src/deep", vec![]);
    unreadable.is = "refused".to_string();
    let src = || folder("src", vec![entry("deep", "folder")]);
    let no_file = || vec![file("src/deep/a.rs", "gone", vec![])];
    for (says, answer) in [
        (
            "beyond",
            inside(vec![root(), beyond_the_first_1000], no_file()),
        ),
        ("gone", inside(vec![root(), src(), gone], no_file())),
        (
            "unreadable",
            inside(vec![root(), src(), unreadable], no_file()),
        ),
        ("nothing", inside(vec![], vec![])),
        ("refused", refused("refused")),
    ] {
        let mut view = view_on("src/deep/a.rs");
        run(&mut view, "tree");
        asked(&mut view);
        press(&mut view, "g g q");
        assert!(view.frame().side.is_some(), "the keys wait");

        view.take(answer);
        // What showed a file or a folder that is gone is read once more, and then nothing is to come.
        if let Some(Request::Inside { folders, .. }) = view.next_request() {
            let empty = folders.iter().map(|path| folder(path, vec![]));
            view.take(inside(empty.collect(), vec![]));
        }

        assert!(view.frame().side.is_none(), "{says}: the keys have acted");
    }
}

#[test]
fn a_lost_connection_lets_go_of_the_keys_behind_the_opening() {
    let mut view = view_on("src/deep/a.rs");
    run(&mut view, "tree");
    asked(&mut view);
    press(&mut view, "q");

    view.take(Input::LinkClosed);
    assert!(view.frame().side.is_some());

    press(&mut view, "q");
    assert!(view.frame().side.is_none(), "the next acts");
}

/// With no cursor in the text there is no way to go but the root, which was never read.
#[test]
fn with_no_cursor_the_keys_wait_for_the_root() {
    let mut view = view_with_the_tree();

    press(&mut view, "j l");
    the_root_has(&mut view, vec![entry("a", "file"), entry("b", "folder")]);

    assert_eq!(row_at_the_cursor(&view), " ▾ b");
    assert_eq!(asked(&mut view), (vec!["b".to_string()], vec![]));
}

/// The cursor is on the first line of a block of `file`.
fn view_on(file: &str) -> View {
    let mapping = "name = \"test\"\nparent = \"vim\"\n";
    view_of_blocks_with_mapping(mapping, vec![shown(1, file)])
}

fn shown(number: u64, file: &str) -> WireBlock {
    WireBlock {
        file: file.to_string(),
        ..block(number, "one\n")
    }
}
