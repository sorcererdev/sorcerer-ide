//! The tree of the files in a test: what it shows, the ways to open it, and what a core by hand says is in a folder or a
//! file.

use sorcerer_ide::protocol::messages::{
    Answer, Request, WireDefinitionInside, WireEntry, WireFileInside, WireFolder, WireNode,
};
use sorcerer_ide_view::frame::Side;
use sorcerer_ide_view::input::Input;
use sorcerer_ide_view::view::View;

use super::by_hand::answered;
use super::documents::{lost_block, run, view_of_blocks_with_mapping};
use super::keys::Desk;

const BUILT_IN: &str = "name = \"test\"\nparent = \"vim\"\n";

/// The keys that open the folders down to `fixed_clock.rs` and then that file, from the first row of a tree with nothing
/// open. The cursor is on the file then.
pub const TO_THE_FILE: &str = "l l l l l l l";

// --- What is shown -------------------------------------------------------------------------------------

pub fn side(view: &View) -> Side {
    view.frame().side.expect("the tree is open")
}

/// The rows without the blanks before a mark and at the end: ` ▾ src ◦`.
pub fn rows(view: &View) -> Vec<String> {
    side(view).rows.iter().map(|row| short(&row.text)).collect()
}

fn short(text: &str) -> String {
    let text = text.trim_end();
    match text.strip_suffix(['●', '◦']) {
        Some(before) => format!("{} {}", before.trim_end(), &text[before.len()..]),
        None => text.to_string(),
    }
}

/// The row with the tree's cursor.
pub fn row_at_the_cursor(view: &View) -> String {
    let side = side(view);
    let cursor = side.cursor.expect("the cursor is on a row");
    short(&side.rows[cursor].text)
}

/// How many times the core was asked what is inside something.
pub fn looks_inside(desk: &Desk) -> usize {
    let seen = desk.link.requests_seen();
    let is_one = |request: &&Request| matches!(request, Request::Inside { .. });
    seen.iter().filter(is_one).count()
}

// --- Opening it ----------------------------------------------------------------------------------------

/// Opens the tree, which goes to the code under the cursor, and has the core answer.
pub fn open_the_tree_at_the_cursor(desk: &mut Desk) {
    run(&mut desk.view, "tree");
    desk.let_the_reply_come();
}

// --- A core by hand ------------------------------------------------------------------------------------

/// A view with no cursor in its text, whose tree is open and has asked for the root.
pub fn view_with_the_tree() -> View {
    let mut view = view_of_blocks_with_mapping(BUILT_IN, vec![lost_block(1)]);
    run(&mut view, "tree");
    assert_eq!(asked(&mut view), (vec!["".to_string()], vec![]));
    view
}

/// The folders and the files that the view asks for now.
pub fn asked(view: &mut View) -> (Vec<String>, Vec<String>) {
    match view.next_request() {
        Some(Request::Inside { folders, files }) => (folders, files),
        other => panic!("it does not ask what is inside: {other:?}"),
    }
}

pub fn entry(name: &str, is: &str) -> WireEntry {
    WireEntry {
        name: name.to_string(),
        is: is.to_string(),
        ignored: false,
        leads_to: None,
    }
}

pub fn folder(path: &str, entries: Vec<WireEntry>) -> WireFolder {
    WireFolder {
        path: path.to_string(),
        is: "there".to_string(),
        entries,
        more: 0,
        reason: None,
    }
}

pub fn file(path: &str, is: &str, definitions: Vec<WireDefinitionInside>) -> WireFileInside {
    WireFileInside {
        file: path.to_string(),
        is: is.to_string(),
        definitions,
        reason: None,
    }
}

pub fn definition(name: &str, lines: (usize, usize)) -> WireDefinitionInside {
    WireDefinitionInside {
        node: WireNode {
            position: 1,
            version: "0".repeat(8),
            hash: "0".repeat(8),
        },
        word: "fn".to_string(),
        name: name.to_string(),
        lines,
    }
}

pub fn inside(folders: Vec<WireFolder>, files: Vec<WireFileInside>) -> Input {
    answered(Answer::Inside { folders, files })
}

/// The core says that the root has `entries`.
pub fn the_root_has(view: &mut View, entries: Vec<WireEntry>) {
    view.take(inside(vec![folder("", entries)], vec![]));
}

/// The entries of 50 files, `f00` to `f49`.
pub fn fifty_files() -> Vec<WireEntry> {
    let names = (0..50).map(|number| format!("f{number:02}"));
    names.map(|name| entry(&name, "file")).collect()
}
