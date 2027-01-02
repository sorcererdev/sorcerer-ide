//! The keys that move a block of the notes among the others, with its answer, and that close one to its header.

mod support;

use sorcerer_ide::protocol::commands::answer::answer;
use sorcerer_ide::protocol::messages::{Answer, Reply, Request, WireBlock, WireDirection};
use sorcerer_ide_view::buffers::Buffer;
use sorcerer_ide_view::color::colors::NoColors;
use sorcerer_ide_view::frame::Row;
use sorcerer_ide_view::input::Input;
use sorcerer_ide_view::keys::built_in::default_mapping;
use sorcerer_ide_view::keys::key::{KeyPress, Modifiers};
use sorcerer_ide_view::sorcerer_ide;
use sorcerer_ide_view::view::View;
use support::by_hand::{answered, refused_by_an_older_core, role};
use support::two_buffers::{NOTES, TwoBuffers};
use support::{TestCore, block, document, press};

/// The text `a`, the question `b` with its answer `c`, and the task `d`, with the cursor in `c`.
fn on_c() -> TwoBuffers {
    let core = TestCore::with_version_a();
    core.disk.write(NOTES, "a\n- [?] b\n- [ ] d\n");
    let mut two = TwoBuffers::over(core);
    two.press("space p j enter");
    two.core.task_agents.connects(0);
    two.core.task_agents.is_done(0, "c");
    two.take_the_answer_of_the_task("c");
    two.press("g g j j");
    assert_eq!(order(&two), "a b c d");
    assert_eq!(at(&two), ("c".to_string(), 0));
    two
}

/// The text of each block, with a `+` behind it where it is closed.
fn order(two: &TwoBuffers) -> String {
    let in_short = |block: &WireBlock| {
        let closed = block.role.as_ref().unwrap().closed;
        let text = block.text.trim_end_matches('\n');
        format!("{text}{}", if closed { "+" } else { "" })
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

#[test]
fn a_block_is_moved_with_its_exchange_and_one_undo_takes_it_back() {
    for (keys, moved) in [
        ("alt-k", "b c a d"),
        ("alt-j", "a d b c"),
        ("k alt-j", "a d b c"),
        ("g g alt-j", "b c a d"),
        ("G alt-k", "a d b c"),
    ] {
        let mut two = on_c();

        two.press(keys);
        assert_eq!(order(&two), moved, "{keys}");

        two.press("u");
        assert_eq!(order(&two), "a b c d", "{keys}");
        two.press("ctrl-r");
        assert_eq!(order(&two), moved, "{keys}");
    }
}

/// With Option a Mac's `j` types `∆` and its `k` types `˚`.
#[test]
fn what_a_mac_types_with_the_key_goes_into_no_text() {
    for (name, typed, moved) in [("j", '∆', "a d b c"), ("k", '˚', "b c a d")] {
        let mut two = on_c();

        two.buffers.take(Input::Key(KeyPress {
            name: name.to_string(),
            modifiers: Modifiers {
                option: true,
                ..Modifiers::default()
            },
            typed: Some(typed),
        }));
        two.settle();

        assert_eq!(order(&two), moved, "{name}");
    }
}

#[test]
fn the_cursor_stays_on_its_character() {
    let mut two = on_c();
    two.press("g g a x y z escape h");
    assert_eq!(at(&two), ("axyz".to_string(), 2));

    for key in ["alt-j", "alt-j", "u", "ctrl-r", "alt-k"] {
        two.press(key);
        assert_eq!(at(&two), ("axyz".to_string(), 2), "{key}");
    }
}

/// Each is for the order that the one before leaves, also where nothing has come from the core yet.
#[test]
fn keys_pressed_at_once_find_the_order_that_the_last_left() {
    for (keys, left) in [
        ("alt-j alt-k alt-k", "b c a d"),
        ("g g alt-j j i ! escape", "b c a !d"),
        ("g g alt-j u j j j i ! escape", "a b c !d"),
    ] {
        let mut two = on_c();

        two.press_at_once(keys);
        two.settle();

        assert_eq!(order(&two), left, "{keys}");
    }
}

#[test]
fn a_block_with_no_place_to_go_to_stays_and_it_is_said() {
    for (keys, why) in [
        ("G alt-j", "it is the last one there"),
        ("g g alt-k", "it is the first one there"),
    ] {
        let mut two = on_c();

        two.press(keys);

        assert_eq!(order(&two), "a b c d", "{keys}");
        assert!(status(&two).contains(why), "{keys}: {}", status(&two));
    }
}

/// These two moved a block under another one, which there is no more. They are for nothing now, as any key with no action.
#[test]
fn no_key_puts_a_block_under_another() {
    for key in ["alt-h", "alt-l"] {
        let mut two = on_c();

        two.press(key);

        assert_eq!(order(&two), "a b c d", "{key}");
        assert_eq!(at(&two), ("c".to_string(), 0), "{key}");
        assert_eq!(two.mode(), Some("normal"), "{key}");
    }
}

/// No block is drawn further in than another, whatever it belongs to.
#[test]
fn every_block_begins_at_the_left() {
    let two = on_c();

    let rows = two.buffers.frame().rows;
    let lines = rows.iter().filter_map(|row| match row {
        Row::Line { runs, .. } => Some(runs.iter().map(|run| run.text.as_str()).collect()),
        _ => None,
    });
    let lines: Vec<String> = lines.collect();

    assert_eq!(lines, ["a", "b", "c", "d"]);
}

#[test]
fn tab_closes_the_one_block_and_opens_it_again() {
    for (keys, closed) in [
        ("g g", "a+ b c d"),
        ("g g j", "a b+ c d"),
        ("g g j j", "a b c+ d"),
        ("G", "a b c d+"),
    ] {
        let mut two = on_c();

        two.press(&format!("{keys} tab"));
        assert_eq!(order(&two), closed, "{keys}");
        two.press("tab");
        assert_eq!(order(&two), "a b c d", "{keys}");

        two.press_at_once("tab tab tab");
        two.settle();
        assert_eq!(order(&two), closed, "{keys}");
    }
}

#[test]
fn a_closed_block_says_so_in_its_header() {
    let mut two = on_c();

    two.press("g g tab");

    let header = &two.buffers.frame().rows[0];
    let Row::Header { text, .. } = header else {
        panic!("not a header: {header:?}");
    };
    assert_eq!(text, "text  ▸");
}

/// Nothing is undone unseen: the cursor is on it, in sight.
#[test]
fn an_undo_opens_what_it_changes() {
    let mut two = on_c();
    two.press("g g a ! escape tab");
    assert_eq!(order(&two), "a!+ b c d");

    two.press("u");

    assert_eq!(order(&two), "a b c d");
    assert_eq!(at(&two).0, "a");
}

#[test]
fn space_x_takes_out_the_exchange_and_u_brings_it_back_as_it_was() {
    for (keys, before) in [("k", "a b c d"), ("tab", "a b c+ d"), ("k tab", "a b+ c d")] {
        let mut two = on_c();
        two.press(keys);

        two.press("space x");
        assert_eq!(order(&two), "a d", "{keys}");

        two.press("u");
        two.take_what_has_come();
        assert_eq!(order(&two), before, "{keys}");
    }
}

/// An empty line is left so, and a text that nothing belongs to is no more than that.
#[test]
fn backspace_leaves_an_empty_text_whatever_is_beside_it() {
    let mut two = on_c();

    two.press("g g x i backspace");

    assert_eq!(order(&two), "b c d");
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
    let reply = answer(&two.core.protocol, request);
    assert!(matches!(reply, Reply::Ok(_)), "{reply:?}");
    two.take_what_has_come();

    assert_eq!(
        (order(&two), at(&two).0),
        ("b c a d".to_string(), "c".to_string())
    );
}

// --- An older core ---

#[test]
fn an_older_core_moves_and_closes_nothing_and_it_is_said() {
    for (key, name) in [("tab", "close_block"), ("alt-j", "move_block")] {
        let note = WireBlock {
            role: Some(Box::new(role("text"))),
            ..block(1, "a\n")
        };
        let mut notes = View::opening_the_notes(Box::new(NoColors), default_mapping());
        notes.take(document(vec![]));
        notes.next_request();
        notes.take(answered(Answer::NoteBlocksOpen));
        notes.next_request();
        notes.take(document(vec![note]));

        press(&mut notes, key);
        assert!(notes.next_request().is_some());
        notes.take(refused_by_an_older_core(name));

        let is_older = "the core is older than this window and cannot do that: restart it";
        assert_eq!(notes.status(), is_older);
    }
}
