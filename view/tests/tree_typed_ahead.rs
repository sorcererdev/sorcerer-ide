//! Keys pressed in the tree before the core has said what is in the folder that opened: typed at once they do what they do
//! typed slowly. The core has `src/platform/adapters/fixed_clock.rs`.

mod support;

use sorcerer_ide_view::input::Input;
use sorcerer_ide_view::view::View;
use support::by_hand::refused;
use support::tree::{
    TO_THE_FILE, asked, definition, entry, file, folder, inside, row_at_the_cursor, rows,
    the_root_has, view_with_the_tree,
};
use support::{Desk, press};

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
