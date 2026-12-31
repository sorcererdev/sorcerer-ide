//! Any keys, clicks and turns of the wheel in the tree, ahead of the core's answers or behind them: its cursor is always on a
//! row, no text changes, and once the tree closes the window is as before, but for the blocks that were added. The keys
//! come from fixed seeds.

mod support;

use sorcerer_ide::protocol::messages::WireBlock;
use sorcerer_ide_view::frame::Frame;
use sorcerer_ide_view::input::Input;
use support::{Chance, Desk, run};

const SEEDS: std::ops::Range<u64> = 0..80;

const NOW: &str = "fn now(&self) -> SystemTime {";

/// Puts the row in the document, a whole file too.
const TAKE: &str = "cmd-enter";

/// The keys to press, those more often that go further. Two of them are only for the code.
const KEYS: [&str; 24] = [
    "j", "j", "j", "k", "k", "l", "l", "l", "l", "l", TAKE, "h", "h", "tab", "enter", "g g", "G",
    "ctrl-d", "ctrl-u", "r", "x", "i", "space j", "u",
];

const KEYS_TYPED_AHEAD: [&str; 15] = [
    "j", "j", "k", "l", "l", "l", "h", "tab", "enter", "G", "g g", "ctrl-d", "ctrl-u", "space e",
    TAKE,
];

#[test]
fn whatever_is_pressed_in_the_tree_the_code_is_as_before() {
    for seed in SEEDS {
        let mut chance = Chance(seed);
        let mut desk = desk_with_folders();
        desk.view.take(Input::Resize {
            rows: 3 + chance.below(12),
        });
        desk.view.take(Input::Width {
            columns: chance.below(130),
        });
        let before = desk.view.frame();
        let blocks_before = desk.view.blocks().to_vec();
        run(&mut desk.view, "tree");

        let mut so_far = format!("seed {seed}:");
        for _ in 0..40 {
            so_far += &do_something(&mut desk, &mut chance);
            assert_the_cursor_is_on_a_row(&desk, &so_far);
        }
        desk.let_the_reply_come();
        assert_the_cursor_is_on_a_row(&desk, &so_far);
        desk.press("q");

        for block in &blocks_before {
            let mut blocks = desk.view.blocks().iter();
            let is_there = blocks.any(|now| has_all_of(now, block));
            assert!(is_there || may_have_taken_a_block_out(&so_far), "{so_far}");
        }
        assert!(desk.view.blocks().iter().all(|block| !block.unsaved));
        if desk.view.blocks() == blocks_before && !so_far.contains("enter") {
            assert_eq!(without_the_status(&desk), said_nothing(before), "{so_far}");
        }
    }
}

/// All the keys are pressed before the core says anything, from the one that opens a tree of which nothing was read. A
/// `space e` among them closes the tree and opens it again.
#[test]
fn keys_typed_ahead_of_every_answer_do_what_they_do_typed_slowly() {
    for seed in SEEDS {
        let mut chance = Chance(seed);
        let rows = 5 + chance.below(12);
        let mut keys = vec!["space e"];
        let count = 1 + chance.below(14);
        keys.extend((0..count).map(|_| KEYS_TYPED_AHEAD[chance.below(KEYS_TYPED_AHEAD.len())]));
        let keys = keys.join(" ");
        let new = || {
            let mut desk = desk_with_folders();
            desk.view.take(Input::Resize { rows });
            desk
        };

        let mut slowly = new();
        slowly.press(&keys);
        let mut at_once = new();
        at_once.press_with_the_reply_held(&keys);
        at_once.let_the_reply_come();

        assert_eq!(
            at_once.view.frame().side,
            slowly.view.frame().side,
            "{keys}"
        );
        assert_eq!(at_once.view.blocks(), slowly.view.blocks(), "{keys}");
    }
}

/// Whether `enter` was pressed or a row clicked, which may take a block out. `cmd-enter` never does.
fn may_have_taken_a_block_out(so_far: &str) -> bool {
    so_far.contains(" enter") || so_far.contains("(enter)")
}

/// Whether `now` shows all that `block` did: a block may be taken in by a larger one that was added.
fn has_all_of(now: &WireBlock, block: &WireBlock) -> bool {
    now.file == block.file && now.lines.0 <= block.lines.0 && block.lines.1 <= now.lines.1
}

/// A desk with a block of one function, in a repository with some folders, of which Git ignores one.
fn desk_with_folders() -> Desk {
    let desk = Desk::on_nodes(&[NOW]);
    for number in 0..9 {
        let folder = ["docs", "src", "target"][number % 3];
        let path = format!("{folder}/{number}/f{number}.rs");
        desk.core.disk.write(&path, "fn a() {}\nfn b() {}\n");
    }
    desk.core.disk.write("README.md", "# One\n\n## Two\n");
    desk.core.disk.ignore("target");
    desk
}

/// Presses a key, clicks on a row or turns the wheel, and has the core answer or not. Gives what was done. A click does
/// what `enter` does, and is named so.
fn do_something(desk: &mut Desk, chance: &mut Chance) -> String {
    let is_held = chance.is_one_in(3);
    if chance.is_one_in(6) {
        let rows = i32::try_from(chance.below(9)).unwrap() - 4;
        desk.view.take(Input::WheelBeside { rows });
        return format!(" wheel {rows}");
    }
    if chance.is_one_in(6) {
        let row = chance.below(16);
        desk.view.take(Input::ClickBeside { row });
        if !is_held {
            desk.let_the_reply_come();
        }
        return format!(" enter by a click on {row}");
    }
    let key = KEYS[chance.below(KEYS.len())];
    if is_held {
        desk.press_with_the_reply_held(key);
        format!(" ({key})")
    } else {
        desk.let_the_reply_come();
        desk.press(key);
        format!(" {key}")
    }
}

/// While the root is still on its way there is no row.
fn assert_the_cursor_is_on_a_row(desk: &Desk, so_far: &str) {
    let side = desk.view.frame().side.expect("the tree is open");
    match side.cursor {
        Some(cursor) => assert!(cursor < side.rows.len(), "{so_far}"),
        None => assert!(side.rows.is_empty(), "{so_far}"),
    }
}

fn without_the_status(desk: &Desk) -> Frame {
    said_nothing(desk.view.frame())
}

/// The status row may have a notice of a key that did nothing.
fn said_nothing(frame: Frame) -> Frame {
    Frame {
        status: String::new(),
        ..frame
    }
}
