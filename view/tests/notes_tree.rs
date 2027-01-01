//! The keys that move a block of the notes with all that is under it, and that fold what is under it away.

mod support;

use sorcerer_ide::protocol::commands::answer::answer;
use sorcerer_ide::protocol::messages::{Reply, Request, WireBlock, WireDirection, WireRole};
use sorcerer_ide_view::buffers::Buffer;
use sorcerer_ide_view::color::colors::NoColors;
use sorcerer_ide_view::frame::Row;
use sorcerer_ide_view::keys::built_in::default_mapping;
use sorcerer_ide_view::sorcerer_ide;
use sorcerer_ide_view::view::View;
use support::by_hand::{answered, refused_by_an_older_core};
use support::two_buffers::{NOTES, TwoBuffers};
use support::{TestCore, block, document, press};

/// The notes `a`, `b`, `c` and `d`, where `b` and `c` are under `a`, with the cursor in `c`.
fn on_c() -> TwoBuffers {
    let core = TestCore::with_version_a();
    core.disk.write(NOTES, "a\n- [ ] b\n- [ ] c\n- [ ] d\n");
    let mut two = TwoBuffers::over(core);
    two.press("space p j alt-l j alt-l");
    assert_eq!(tree(&two), "a .b .c d");
    assert_eq!(at(&two), ("c".to_string(), 0));
    two
}

/// The text of each block, with a dot before it for each level and a `+` behind it where it is folded.
fn tree(two: &TwoBuffers) -> String {
    let in_short = |block: &WireBlock| {
        let role = block.role.as_ref().unwrap();
        let folded = if role.folded { "+" } else { "" };
        let text = block.text.trim_end_matches('\n');
        format!("{}{text}{folded}", ".".repeat(role.depth))
    };
    let blocks = two.view(Buffer::Notes).blocks().iter();
    blocks.map(in_short).collect::<Vec<_>>().join(" ")
}

/// The text of the block with the cursor, and the byte where it is.
fn at(two: &TwoBuffers) -> (String, usize) {
    let notes = two.view(Buffer::Notes);
    let head = notes.selections()[0].head();
    let mut blocks = notes.blocks().iter();
    let block = blocks.find(|block| block.number == head.block).unwrap();
    (block.text.trim_end_matches('\n').to_string(), head.byte)
}

fn status(two: &TwoBuffers) -> String {
    two.buffers.view().status().into_owned()
}

/// Another window does `request`, and both buffers here hear of it with the next key.
fn another_window_asks(two: &TwoBuffers, request: Request) {
    let reply = answer(&two.core.protocol, request);
    assert!(matches!(reply, Reply::Ok(_)), "{reply:?}");
}

fn folds_a(two: &TwoBuffers) -> Request {
    Request::FoldBlock {
        document: "notes".to_string(),
        block: two.view(Buffer::Notes).blocks()[0].number,
        folded: true,
    }
}

#[test]
fn a_block_is_moved_each_way_and_one_undo_takes_it_back() {
    for (keys, moved) in [
        ("alt-k", "a .c .b d"),
        ("alt-h", "a .b c d"),
        ("alt-l", "a .b ..c d"),
        ("k alt-j", "a .c .b d"),
        ("g g alt-j", "d a .b .c"),
    ] {
        let mut two = on_c();

        two.press(keys);
        assert_eq!(tree(&two), moved, "{keys}");

        two.press("u");
        assert_eq!(tree(&two), "a .b .c d", "{keys}");
        two.press("ctrl-r");
        assert_eq!(tree(&two), moved, "{keys}");
    }
}

#[test]
fn the_cursor_stays_on_its_character() {
    let mut two = on_c();
    two.press("a o d e escape h");
    assert_eq!(at(&two), ("code".to_string(), 2));

    for key in ["alt-k", "alt-h", "u", "alt-j", "alt-l"] {
        two.press(key);
        assert_eq!(at(&two), ("code".to_string(), 2), "{key}");
    }
}

/// Each is for the order that the one before leaves, also where nothing has come from the core yet.
#[test]
fn keys_pressed_at_once_find_the_order_that_the_last_left() {
    for (keys, left) in [
        ("alt-h alt-j", "a .b d c"),
        ("alt-k j i ! escape", "a .c .!b d"),
        ("k alt-j u j i ! escape", "a .b .!c d"),
        ("alt-h u k i ! escape", "a .!b .c d"),
    ] {
        let mut two = on_c();

        two.press_at_once(keys);
        two.settle();

        assert_eq!(tree(&two), left, "{keys}");
    }
}

#[test]
fn a_block_with_no_place_to_go_to_stays_and_it_is_said() {
    for (keys, why) in [
        ("alt-j", "it is the last one there"),
        ("k alt-k", "it is the first one there"),
        ("k alt-l", "there is nothing above that it could go under"),
        ("g g alt-h", "it is under no other block"),
    ] {
        let mut two = on_c();

        two.press(keys);

        assert_eq!(tree(&two), "a .b .c d", "{keys}");
        assert!(status(&two).contains(why), "{keys}: {}", status(&two));
    }
}

#[test]
fn tab_folds_away_what_is_under_the_block_and_shows_it_again() {
    let mut two = on_c();

    two.press("g g tab");
    assert_eq!(tree(&two), "a+ d");
    let header = &two.buffers.frame().rows[0];
    let Row::Header { text, .. } = header else {
        panic!("not a header: {header:?}");
    };
    assert_eq!(text, "note  ▸");
    two.press("j");
    assert_eq!(at(&two).0, "d");

    two.press("k tab");
    assert_eq!(tree(&two), "a .b .c d");
    two.press_at_once("tab tab tab");
    two.settle();
    assert_eq!(tree(&two), "a+ d");
}

#[test]
fn tab_on_a_block_with_nothing_under_it_says_so() {
    let mut two = on_c();

    two.press("tab");

    assert_eq!(tree(&two), "a .b .c d");
    assert!(status(&two).contains("nothing is under it"));
}

/// Nothing is undone unseen: the cursor is on it, in sight.
#[test]
fn an_undo_shows_what_it_changes() {
    let mut two = on_c();
    two.press("a ! escape g g tab");
    assert_eq!(tree(&two), "a+ d");

    two.press("u");

    assert_eq!(tree(&two), "a .b .c d");
    assert_eq!(at(&two).0, "c");
}

#[test]
fn space_x_takes_out_all_that_is_under_the_block_and_u_brings_it_back() {
    for (keys, back) in [("g g", "a .b .c d"), ("g g tab", "a+ d")] {
        let mut two = on_c();
        two.press(keys);

        two.press("space x");
        assert_eq!(tree(&two), "d", "{keys}");

        two.press("u");
        two.take_what_has_come();
        assert_eq!(tree(&two), back);
    }
}

/// `backspace` takes out an empty line, as far as anybody sees, and never the text of others.
#[test]
fn backspace_leaves_an_empty_block_with_others_under_it() {
    for folds in ["", "tab "] {
        let mut two = on_c();
        two.press(&format!("g g {folds}x i backspace"));

        assert!(status(&two).contains("space x"), "{}", status(&two));
        assert_eq!(two.mode(), Some("insert"));
        two.press("n e w escape");
        let all = if folds.is_empty() {
            "new .b .c d"
        } else {
            "new+ d"
        };
        assert_eq!(tree(&two), all);
    }
}

// --- Two windows ---

/// The cursor goes to a block that is in sight. What is typed next is for that one, and the one folded away is as it was.
#[test]
fn another_window_folds_over_the_cursor() {
    let mut two = on_c();

    another_window_asks(&two, folds_a(&two));
    two.take_what_has_come();

    assert_eq!(tree(&two), "a+ d");
    let (block, _) = at(&two);
    assert!(["a", "d"].contains(&block.as_str()), "{block}");
    two.press("g g tab");
    assert_eq!(tree(&two), "a .b .c d");
}

/// Letters that were typed for a block that went out of sight are in that block or nowhere.
#[test]
fn letters_on_their_way_go_into_no_other_block() {
    let mut two = on_c();
    two.press("a");

    another_window_asks(&two, folds_a(&two));
    two.press_at_once("x y z");
    two.settle();
    two.take_what_has_come();
    two.press("escape g g");
    if tree(&two).contains('+') {
        two.press("tab");
    }

    let text = tree(&two);
    let others = text.replace(['x', 'y', 'z'], "");
    assert_eq!(others, "a .b .c d");
    assert!(
        text.starts_with("a .b .c") && text.ends_with(" d"),
        "{text}"
    );
}

#[test]
fn another_window_moves_the_block_with_the_cursor() {
    let mut two = on_c();
    let c = two.view(Buffer::Notes).blocks()[2].number;

    let request = Request::MoveBlock {
        document: "notes".to_string(),
        block: c,
        to: WireDirection::Up,
    };
    another_window_asks(&two, request);
    two.take_what_has_come();

    assert_eq!(
        (tree(&two), at(&two).0),
        ("a .c .b d".to_string(), "c".to_string())
    );
}

// --- An older core ---

#[test]
fn an_older_core_moves_and_folds_nothing_and_it_is_said() {
    for (key, name) in [("tab", "fold_block"), ("alt-j", "move_block")] {
        let role = WireRole {
            kind: "note".to_string(),
            depth: 0,
            folded: false,
            state: None,
            at: None,
            why: None,
            place: None,
            changed: 0,
            sent: None,
        };
        let note = WireBlock {
            role: Some(Box::new(role)),
            ..block(1, "a\n")
        };
        let mut notes = View::opening_the_notes(Box::new(NoColors), default_mapping());
        notes.take(document(vec![]));
        notes.next_request();
        notes.take(answered(
            sorcerer_ide::protocol::messages::Answer::NoteBlocksOpen,
        ));
        notes.next_request();
        notes.take(document(vec![note]));

        press(&mut notes, key);
        assert!(notes.next_request().is_some());
        notes.take(refused_by_an_older_core(name));

        let is_older = "the core is older than this window and cannot do that: restart it";
        assert_eq!(notes.status(), is_older);
    }
}
