//! `paste`: where the clipboard's text goes, what it takes the place of, and the wait for the window to
//! read it. What `p` and `P` give key by key is measured in `neovim.rs`.

mod support;

use sorcerer_ide::protocol::messages::WireBlockChange;
use sorcerer_ide_view::effect::Effect;
use sorcerer_ide_view::input::{Input, Pointer};
use sorcerer_ide_view::register::Register;
use sorcerer_ide_view::register::RegisterKind::{self, Characters, Lines};
use sorcerer_ide_view::view::View;
use support::asked::{edit_and_group_asked, edit_asked, edits_in, edits_sent};
use support::by_hand::{block_after, change, pushed, refused, replacing, text_of_main, typed};
use support::keys::{agent_renames_at, assert_typed};
use support::{
    Clipboard, Desk, VERSION_A, block, document, head, press, run, view_of_blocks_with_mapping,
};

const BUILT_IN: &str = "name = \"test\"\nparent = \"vim\"\n";

// --- What a test does ------------------------------------------------------------------------------

/// A desk on `text` with the cursor at `byte`, after `keys`.
fn after(text: &str, byte: usize, keys: &str) -> Desk {
    let mut desk = Desk::on_text(text).at(byte);
    desk.press(keys);
    desk
}

/// The same, with `held` on the clipboard before the keys.
fn after_holding(text: &str, byte: usize, held: &str, keys: &str) -> Desk {
    let mut desk = Desk::on_text(text).at(byte);
    desk.clipboard = Clipboard::holding(held);
    desk.press(keys);
    desk
}

/// The same, but the window has not read the clipboard yet, and nothing was sent to the core.
fn waiting_after(text: &str, byte: usize, keys: &str) -> Desk {
    let mut desk = Desk::on_text(text).at(byte);
    press(&mut desk.view, keys);
    desk
}

/// The window's answer: the clipboard holds `text`.
fn clipboard(text: &str) -> Input {
    Input::Clipboard(Some(text.to_string()))
}

/// The window reads the clipboard now, and `text` is on it.
fn give_the_clipboard(desk: &mut Desk, text: &str) {
    desk.clipboard = Clipboard::holding(text);
    desk.let_the_reply_come();
}

fn register(view: &View) -> Option<(&str, RegisterKind)> {
    let register = view.register()?;
    Some((register.text.as_str(), register.kind))
}

fn registered(text: &str, kind: RegisterKind) -> Register {
    Register {
        text: text.to_string(),
        kind,
    }
}

fn effects(view: &mut View) -> Vec<Effect> {
    std::iter::from_fn(|| view.next_effect()).collect()
}

/// A view of one block, `text`, that waits for the clipboard after `p`.
fn view_that_waits(text: &str) -> View {
    let mut view = view_of_blocks_with_mapping(BUILT_IN, vec![block(1, text)]);
    press(&mut view, "p");
    assert_eq!(effects(&mut view), [Effect::ReadClipboard]);
    view
}

// --- What was copied here --------------------------------------------------------------------------

#[test]
fn with_nothing_on_the_clipboard_there_is_nothing_to_paste() {
    let mut desk = Desk::on_text("ab\n");

    desk.press("p P");
    assert_eq!(desk.text(), "ab\n");
    run(&mut desk.view, "paste before");
    desk.let_the_reply_come();

    assert_eq!(desk.view.status(), "the clipboard holds no text");
    assert!(edits_sent(&desk).is_empty());
}

#[test]
fn a_count_is_one_request_and_one_undo() {
    let mut desk = after("a\nb\n", 0, "y y 2 p");
    assert_typed(&desk, "a\na\na\nb\n", 2, "normal");
    assert_eq!(edits_sent(&desk).len(), 1);

    desk.press("u");
    assert_eq!(desk.text(), "a\nb\n");
}

/// What was there is copied once the core has made the edit: until then it is in the text.
#[test]
fn a_paste_over_a_selection_is_one_edit() {
    let mut view = view_of_blocks_with_mapping(BUILT_IN, vec![block(1, "abc\ndef\n")]);
    Clipboard::default().press(&mut view, "y i w j v l p");

    assert_eq!(edit_asked(&mut view), ((4, 6), "abc".to_string()));
    assert_eq!(register(&view), Some(("abc", Characters)));
    view.take(typed(vec![replacing(1, (4, 6), "abc")]));

    assert_eq!(view.blocks()[0].text, "abc\nabcf\n");
    assert_eq!(register(&view), Some(("de", Characters)));
    assert_eq!(head(&view), 6);
    assert_eq!(view.context("mode"), Some("normal"));
    assert!(view.settled());
}

#[test]
fn a_paste_over_a_selection_is_one_undo() {
    for keys in ["y y j v i w p", "y i w j V p", "y y j V j P"] {
        let mut desk = after("abc\ndef\nghi\n", 0, keys);
        assert_eq!(edits_sent(&desk).len(), 1, "{keys}");

        desk.press("u");
        assert_eq!(desk.text(), "abc\ndef\nghi\n", "{keys}");
    }
}

/// The text goes in the first block, and the part of the second that was selected goes. The two are no neighbors in
/// their file, so the line above keeps its line end.
#[test]
fn a_paste_over_a_selection_across_two_blocks() {
    let (edits, view) = pasted_in_two_blocks("abc\n", "def\n", "y l l v j p");

    assert_eq!(edits, [edit(1, (1, 3), "a"), edit(2, (0, 2), "")]);
    assert_eq!(register(&view), Some(("bc\nde", Characters)));
}

/// More of the file may follow a block, and its last line then has no line end. The lines of the block
/// below stay apart from it: they are in another edit.
#[test]
fn lines_pasted_at_the_end_of_a_block_above_another() {
    let (below, _) = pasted_in_two_blocks("abc\r\ndef", "ghi\r\nj\r\n", "y y j p");
    assert_eq!(below, [edit(1, (8, 8), "\r\nabc")]);

    let (over, view) = pasted_in_two_blocks("abc\ndef", "ghi\nj\n", "y y j V j p");
    assert_eq!(over, [edit(1, (4, 7), "abc"), edit(2, (0, 4), "")]);
    assert_eq!(register(&view), Some(("def\nghi\n", Lines)));
}

/// The block, the bytes and the text of an edit.
type Edit = (u64, (usize, usize), String);

fn edit(block: u64, range: (usize, usize), text: &str) -> Edit {
    (block, range, text.to_string())
}

/// The edits that `keys` ask for in a document of two blocks, and the view once they are made.
fn pasted_in_two_blocks(first: &str, second: &str, keys: &str) -> (Vec<Edit>, View) {
    let blocks = vec![block(1, first), block(2, second)];
    let mut view = view_of_blocks_with_mapping(BUILT_IN, blocks);
    Clipboard::default().press(&mut view, keys);
    let edits = view.next_request().and_then(edits_in).unwrap();
    let edits: Vec<Edit> = edits
        .into_iter()
        .map(|edit| (edit.block, edit.range, edit.text))
        .collect();
    view.take(typed(edits.iter().map(change_that_makes).collect()));
    (edits, view)
}

/// The first change to the block of `edit`, which makes it.
fn change_that_makes((block, range, text): &Edit) -> WireBlockChange {
    WireBlockChange {
        block: *block,
        ..replacing(1, *range, text)
    }
}

#[test]
fn a_refused_paste_leaves_the_text_and_the_queue_goes_on() {
    let mut view = view_of_blocks_with_mapping(BUILT_IN, vec![block(1, "abc\n")]);
    Clipboard::default().press(&mut view, "y l v l p escape i q");
    edit_asked(&mut view);
    view.take(refused("outside_the_block"));

    assert_eq!(view.blocks()[0].text, "abc\n");
    assert_eq!(register(&view), Some(("a", Characters)));
    assert_eq!(edit_asked(&mut view).1, "q");
}

/// An agent has changed the line that is selected. The line that was cut is still there to paste.
#[test]
fn a_paste_that_was_refused_can_be_made_again() {
    let mut view = view_of_blocks_with_mapping(BUILT_IN, vec![block(1, "one\ntwo\nthree\n")]);
    let mut on_it = Clipboard::default();
    on_it.press(&mut view, "d d V p");
    edit_asked(&mut view);
    view.take(typed(vec![replacing(1, (0, 4), "")]));
    on_it.serve(&mut view);
    assert_eq!(edit_asked(&mut view), ((0, 4), "one\n".to_string()));
    view.take(refused("text_changed"));
    on_it.serve(&mut view);
    assert_eq!(on_it.text.as_deref(), Some("one\n"));

    on_it.press(&mut view, "p");
    assert_eq!(edit_asked(&mut view), ((0, 4), "one\n".to_string()));
    view.take(typed(vec![replacing(2, (0, 4), "one\n")]));
    on_it.serve(&mut view);
    assert_eq!(view.blocks()[0].text, "one\nthree\n");
    assert_eq!(register(&view), Some(("two\n", Lines)));
    assert_eq!(on_it.text.as_deref(), Some("two\n"));
}

/// The core had closed the group, and the edit is asked for once more.
#[test]
fn a_paste_that_is_asked_for_twice_copies_once_it_is_made() {
    let mut view = view_of_blocks_with_mapping(BUILT_IN, vec![block(1, "abc\n")]);
    let mut on_it = Clipboard::default();
    on_it.press(&mut view, "y l l v l p");
    edit_asked(&mut view);
    view.take(refused("group_closed"));
    on_it.serve(&mut view);
    assert_eq!(on_it.text.as_deref(), Some("a"));

    assert_eq!(edit_asked(&mut view), ((1, 3), "a".to_string()));
    view.take(typed(vec![replacing(1, (1, 3), "a")]));
    on_it.serve(&mut view);
    assert_eq!(on_it.text.as_deref(), Some("bc"));
    assert_eq!(register(&view), Some(("bc", Characters)));
}

#[test]
fn an_operator_is_only_given_up() {
    for keys in ["d p", "c P", "y p", "d \" + p"] {
        let mut desk = after("ab\ncd\n", 0, "y l");
        desk.press(keys);

        assert_typed(&desk, "ab\ncd\n", 0, "normal");
        assert_eq!(desk.view.context("waiting"), Some("nothing"), "{keys}");
        assert_eq!(desk.clipboard.times_read, 0, "{keys}");
    }
}

/// The longest request the core reads is 16 MiB, and a longer one closes the connection.
#[test]
fn a_paste_that_would_be_too_long_is_not_made() {
    for count in [
        "9 9 9 9 9 9 9",
        "9 9 9 9 9 9 9 9 9 9 9 9 9 9 9 9 9 9 9 9 9 9",
    ] {
        let desk = after("ab\n", 0, &format!("y l {count} p"));

        assert_typed(&desk, "ab\n", 0, "normal");
        assert_eq!(desk.view.status(), "the text to paste is too long");
        assert_eq!(desk.view.context("count"), Some("none"));
    }
}

// --- Line ends and the last line -------------------------------------------------------------------

/// Lines go below a last line that has no line end with one before them, and without their last.
#[test]
fn lines_pasted_below_a_last_line_with_no_line_end() {
    for (text, byte, keys, left, at) in [
        ("a\r\nb", 0, "d d p", "b\r\na", 3),
        ("a\nb", 0, "d d p", "b\na", 2),
        ("a\r\nb", 0, "y y j 2 p", "a\r\nb\r\na\r\na", 6),
        // The line `b` has no line end of its own, and gets that of the line above it.
        ("a\r\nb", 3, "y y p", "a\r\nb\r\nb", 6),
        ("  a\r\nb", 0, "y y j p", "  a\r\nb\r\n  a", 10),
        // Of an empty line its line end is all there is, so it stays.
        ("a\n\nb", 2, "y y j p", "a\n\nb\n\n", 5),
        ("a\r\n\r\nb", 3, "y y j p", "a\r\n\r\nb\r\n\r\n", 8),
        ("a\n\nb", 0, "y j G p", "a\n\nb\na\n\n", 5),
    ] {
        let desk = after(text, byte, keys);
        assert_typed(&desk, left, at, "normal");
    }
}

/// A last line that had no line end has none after a paste over it.
#[test]
fn whole_lines_pasted_over_at_the_end_of_a_text() {
    for (text, keys, left, at) in [
        ("abc\ndef", "y y j V p", "abc\nabc", 4),
        ("abc\ndef\n", "y y j V p", "abc\nabc\n", 4),
        ("abc\r\ndef", "y y j V p", "abc\r\nabc", 5),
        ("abc\r\ndef\r\n", "y y j V p", "abc\r\nabc\r\n", 5),
        ("abc\ndef", "y i w j V p", "abc\nabc", 4),
        ("abc\r\ndef", "y i w j V 2 p", "abc\r\nabc\r\nabc", 5),
        ("abc\r\ndef\r\n", "y i w j V p", "abc\r\nabc\r\n", 5),
        ("abc\ndef\nghi", "y y j V j p", "abc\nabc", 4),
        ("abc", "y y V p", "abc", 0),
        ("abc", "y i w V p", "abc", 0),
        ("\ndef", "y y j V p", "\n\n", 1),
        ("\r\ndef", "y y j V p", "\r\n\r\n", 2),
        ("\nabc\ndef", "y j G V p", "\nabc\n\nabc", 5),
    ] {
        let desk = after(text, 0, keys);
        assert_typed(&desk, left, at, "normal");
    }
}

/// No line end is added to a text that ends in one, or in one and blanks: it is all there as it is.
#[test]
fn characters_with_a_line_end_pasted_at_the_end_of_a_text() {
    for (text, keys, left, at) in [
        ("x\nab", "v $ y G $ p", "x\nabx\n", 4),
        ("x\r\nab", "v $ y G $ p", "x\r\nabx\r\n", 5),
        ("x\nab", "v $ y G $ 2 p", "x\nabx\nx\n", 4),
        ("x\n  ab", "v j l y G $ p", "x\n  abx\n  ", 6),
        ("x\r\n\tab", "v j y G $ p", "x\r\n\tabx\r\n\t", 6),
        // A last line that is there stays there.
        ("x\nab\n", "v $ y G $ p", "x\nabx\n\n", 4),
        ("x\r\nab\r\n", "v $ y G $ p", "x\r\nabx\r\n\r\n", 5),
        // The same over a selection, of characters and with lines.
        ("x\nab", "v $ y G $ v p", "x\nax\n", 3),
        ("x\nab", "y y G v $ p", "x\n\nx\n", 3),
        ("x\r\nab", "y y G v $ p", "x\r\n\r\nx\r\n", 5),
    ] {
        let desk = after(text, 0, keys);
        assert_typed(&desk, left, at, "normal");
    }
}

#[test]
fn no_line_is_left_with_half_a_line_end() {
    let copies = ["y y", "y l", "v $ y", "v j y", "y j", "j y y", "G y y"];
    let keys = copies.map(|copy| BEFORE_THE_KEY.map(|before| format!("{copy} {before}")));
    for text in WITH_BOTH_BYTES {
        for keys in keys.as_flattened() {
            for paste in ["p", "P"] {
                let left = after(text, 0, &format!("{keys}{paste}")).text();
                assert!(
                    has_only_whole_line_ends(&left),
                    "{keys}{paste} in {text:?} leaves {left:?}"
                );
            }
        }
    }
}

/// Files whose lines end in `\r\n`.
const WITH_BOTH_BYTES: [&str; 5] = [
    "a\r\nb\r\n",
    "a\r\nb",
    "a\r\n\r\n",
    "\r\n",
    "a\r\n\tb\r\n  ",
];

/// Moves, counts and selections to paste after.
const BEFORE_THE_KEY: [&str; 10] = [
    "", "2 ", "j ", "G ", "$ ", "G v ", "V ", "v $ ", "G V ", "v j ",
];

/// Whether every line of `text` ends in `\r\n`, and there is no `\r` or `\n` besides.
fn has_only_whole_line_ends(text: &str) -> bool {
    !text.replace("\r\n", "").contains(['\r', '\n'])
}

/// Other programs put `\n` on the clipboard, and also the two together.
#[test]
fn the_clipboard_brings_no_line_ends_of_its_own() {
    for text in WITH_BOTH_BYTES {
        for held in ["x\n", "x\ny", "x\r\ny\n", "\n", "\nx"] {
            for before in BEFORE_THE_KEY {
                let desk = after_holding(text, 0, held, &format!("{before}p"));
                let left = desk.text();
                assert_eq!(desk.clipboard.times_read, 1);
                assert!(
                    has_only_whole_line_ends(&left),
                    "{held:?} pasted after {before:?} in {text:?} leaves {left:?}"
                );
            }
        }
    }
}

/// Every line end in it becomes the one of the line it is pasted at, or where that has none the one of
/// the line above. The head is counted in the text as it goes in.
#[test]
fn pasted_text_takes_the_line_ends_of_the_line_it_is_pasted_at() {
    for (text, keys, held, left, at) in [
        // Whole lines beside the cursor, also with a count and at a last line with no line end.
        ("a\r\nb", "p", "x\ny\n", "a\r\nx\r\ny\r\nb", 3),
        ("a\nb", "p", "x\r\ny\r\n", "a\nx\ny\nb", 2),
        ("a\r\nb", "p", "\t x\ny\n", "a\r\n\t x\r\ny\r\nb", 5),
        ("a\r\nb", "2 p", "x\n", "a\r\nx\r\nx\r\nb", 3),
        ("a\nb", "2 P", "x\r\n", "x\nx\na\nb", 0),
        ("a\r\nb", "j p", "x\ny\n", "a\r\nb\r\nx\r\ny", 6),
        ("a\nb", "j P", "x\r\ny\r\n", "a\nx\ny\nb", 2),
        // Characters.
        ("ab\r\n", "p", "x\ny", "ax\r\nyb\r\n", 1),
        ("ab\n", "P", "x\r\ny", "x\nyab\n", 0),
        ("ab\r\n", "2 p", "x\ny", "ax\r\nyx\r\nyb\r\n", 1),
        // Over a selection: characters, then whole lines, by each kind of text.
        ("abc\r\n", "v l p", "x\ny", "x\r\nyc\r\n", 0),
        ("abc\r\n", "l v p", "x\ny\n", "a\r\nx\r\ny\r\nc\r\n", 3),
        ("abc\n", "l v p", "x\r\n", "a\nx\nc\n", 2),
        ("a\r\nb\r\nc", "j V p", "x\ny", "a\r\nx\r\ny\r\nc", 3),
        ("a\nb\nc", "j V 2 p", "x\r\n", "a\nx\nx\nc", 2),
        ("a\r\nb", "j V p", "x\ny\n", "a\r\nx\r\ny", 3),
        // Where there is no line end the text stays as it is.
        ("a", "p", "x\r\ny\r\n", "a\r\nx\r\ny", 3),
        ("a", "p", "x\ny\n", "a\nx\ny", 2),
        // A `\r` alone is no line end.
        ("a\r\nb", "p", "x\ry\n", "a\r\nx\ry\r\nb", 3),
        ("a\nb", "p", "x\ry\r\n", "a\nx\ry\nb", 2),
    ] {
        let desk = after_holding(text, 0, held, keys);

        assert_eq!(desk.text(), left, "{held:?} pasted with {keys} in {text:?}");
        assert_eq!(
            head(&desk.view),
            at,
            "{held:?} pasted with {keys} in {text:?}"
        );
    }
}

/// The register keeps the line ends that were copied. So the clipboard still has the same text, and is
/// pasted as the characters it was copied as.
#[test]
fn lines_copied_in_one_block_take_the_line_ends_of_another() {
    let (first, second) = ("a\nb\n", "x\r\ny\r\n");
    let (lines, view) = pasted_in_two_blocks(first, second, "y j j j p");
    assert_eq!(lines, [edit(2, (3, 3), "a\r\nb\r\n")]);
    assert_eq!(register(&view), Some(("a\nb\n", Lines)));
    let (lines, _) = pasted_in_two_blocks(second, first, "y y j j p");
    assert_eq!(lines, [edit(2, (2, 2), "x\n")]);

    let blocks = vec![block(1, first), block(2, second)];
    let mut view = view_of_blocks_with_mapping(BUILT_IN, blocks);
    press(&mut view, "v $ y j j \" + p");
    view.take(clipboard("a\n"));
    assert_eq!(edit_asked(&mut view), ((1, 1), "a\r\n".to_string()));
    assert_eq!(register(&view), Some(("a\n", Characters)));
}

/// `\n` is one byte on the clipboard and two in the text, and what goes in is what is counted.
#[test]
fn the_longest_paste_is_counted_with_the_line_ends_it_gets() {
    let held = "\n".repeat(1024 * 1024);
    let into = |text: &str| {
        let mut view = view_of_blocks_with_mapping(BUILT_IN, vec![block(1, text)]);
        press(&mut view, "\" + p");
        view.take(clipboard(&held));
        view
    };

    assert_eq!(edit_asked(&mut into("a\nb\n")).1, held);
    let mut view = into("a\r\nb\r\n");
    assert_eq!(view.next_request(), None);
    assert_eq!(view.status(), "the text to paste is too long");
}

/// What a mapping types with a line end and blanks is no new line with an indent: it is all there.
#[test]
fn text_typed_with_a_line_end_and_blanks_gets_no_other() {
    let toml = format!(
        "{BUILT_IN}[[layer]]\nwhen = \"mode == normal\"\nkeys.\"z\" = \"insert_text x\\n  \"\n"
    );
    let mut view = view_of_blocks_with_mapping(&toml, vec![block(1, "")]);
    press(&mut view, "z");

    assert_eq!(edit_asked(&mut view), ((0, 0), "x\n  ".to_string()));
}

// --- The clipboard ---------------------------------------------------------------------------------

#[test]
fn a_text_from_the_clipboard_is_lines_when_it_ends_in_a_line_end() {
    let of = |text: &str, last: Option<&Register>| Register::of_clipboard(text.to_string(), last);

    assert_eq!(of("x\n", None), registered("x\n", Lines));
    assert_eq!(of("x\r\n", None), registered("x\r\n", Lines));
    assert_eq!(of("x\ny", None), registered("x\ny", Characters));
    for last in [registered("x\n", Characters), registered("x\n", Lines)] {
        assert_eq!(of("x\n", Some(&last)), last);
        assert_eq!(of("y\n", Some(&last)), registered("y\n", Lines));
        assert_eq!(of("y", Some(&last)), registered("y", Characters));
    }
}

#[test]
fn the_clipboard_is_asked_of_the_window_once() {
    let mut desk = waiting_after("a\nb\n", 0, "p");

    assert_eq!(effects(&mut desk.view), [Effect::ReadClipboard]);
    assert!(desk.view.settled());
    assert_eq!(desk.view.next_request(), None);
    desk.view.take(clipboard("x\n"));
    desk.let_the_reply_come();

    assert_typed(&desk, "a\nx\nb\n", 2, "normal");
    assert_eq!(desk.clipboard.times_read, 0);
    assert_eq!(register(&desk.view), None);
    desk.press("u");
    assert_eq!(desk.text(), "a\nb\n");
}

#[test]
fn the_clipboard_by_its_names_with_a_count_before_or_after() {
    for keys in ["3 p", "3 \" + p", "\" + 3 p", "3 \" \" p"] {
        let desk = after_holding("a\n", 0, "x", keys);

        assert_typed(&desk, "axxx\n", 3, "normal");
        assert_eq!(desk.view.context("count"), Some("none"), "{keys}");
    }
}

#[test]
fn the_clipboard_with_what_was_copied_last_is_of_its_kind() {
    // The line end of `a` and nothing more, as characters.
    let mut desk = after("a\nb\n", 0, "v $ y");
    assert_eq!(register(&desk.view), Some(("a\n", Characters)));
    assert_eq!(desk.clipboard.text.as_deref(), Some("a\n"));

    desk.press("p");
    assert_eq!(desk.text(), "aa\n\nb\n");
}

/// What was selected goes on the clipboard once the core has made the edit: until then it is in the text.
#[test]
fn the_clipboard_pasted_over_a_selection() {
    let mut view = view_of_blocks_with_mapping(BUILT_IN, vec![block(1, "abc\n")]);
    press(&mut view, "v l p");
    assert_eq!(effects(&mut view), [Effect::ReadClipboard]);
    view.take(clipboard("x"));

    assert_eq!(edit_asked(&mut view), ((0, 2), "x".to_string()));
    assert_eq!(register(&view), None);
    assert_eq!(effects(&mut view), []);
    view.take(typed(vec![replacing(1, (0, 2), "x")]));

    assert_eq!(view.blocks()[0].text, "xc\n");
    assert_eq!(register(&view), Some(("ab", Characters)));
    assert_eq!(effects(&mut view), [Effect::ToClipboard("ab".to_string())]);
}

/// What another program has put there since the copy goes in, and by its own kind.
#[test]
fn a_clipboard_that_another_program_has_changed() {
    for (copy, held, left) in [
        ("y y", "x", "axb\ncd\n"),
        ("y y", "x\n", "ab\nx\ncd\n"),
        ("y l", "x\ny\n", "ab\nx\ny\ncd\n"),
        ("v $ y", "x\n", "ab\nx\ncd\n"),
    ] {
        let mut desk = after("ab\ncd\n", 0, copy);
        desk.clipboard = Clipboard::holding(held);
        desk.press("p");

        assert_eq!(desk.text(), left, "{copy} and then {held:?}");
    }
}

/// A person types ahead of a slow core and a slow window. What is pasted is what was copied just before.
#[test]
fn a_copy_and_a_paste_in_one_breath() {
    for (keys, left) in [
        ("y y p", "ab\nab\ncd\n"),
        ("d d p", "cd\nab\n"),
        ("x p", "ba\ncd\n"),
        ("y l d d P", "ab\ncd\n"),
    ] {
        let mut desk = Desk::on_text("ab\ncd\n");
        desk.clipboard = Clipboard::holding("older");
        desk.press_with_the_reply_held(keys);
        desk.let_the_reply_come();

        assert_eq!(desk.text(), left, "{keys}");
        assert_eq!(desk.clipboard.times_read, 1, "{keys}");
    }
}

#[test]
fn a_refused_paste_leaves_the_clipboard_as_it_was() {
    let mut view = view_of_blocks_with_mapping(BUILT_IN, vec![block(1, "abc\n")]);
    press(&mut view, "v l p");
    effects(&mut view);
    view.take(clipboard("x"));
    edit_asked(&mut view);
    view.take(refused("text_changed"));

    assert_eq!(effects(&mut view), []);
    assert_eq!(register(&view), None);
}

/// `P` leaves the clipboard alone, so that one text can take the place of several.
#[test]
fn the_clipboard_pasted_over_one_selection_after_another() {
    let mut desk = Desk::on_text("one two three\n");
    desk.clipboard = Clipboard::holding("X");

    for (keys, left) in [("v i w P", "X two three\n"), ("w v i w P", "X X three\n")] {
        desk.press(keys);

        assert_eq!(desk.text(), left);
        assert_eq!(desk.clipboard.text.as_deref(), Some("X"), "{keys}");
        assert_eq!(register(&desk.view), None, "{keys}");
    }
}

/// Others take out all that was selected, or put something else in its place. What is under the cursor
/// then is not what the person chose to paste over.
#[test]
fn what_is_selected_can_go_while_the_clipboard_is_awaited() {
    for (keys, range, text) in [
        ("l v l", (0, 4), ""),
        ("l v l", (1, 3), ""),
        ("l v l", (1, 3), "xy"),
        ("l v l", (0, 4), "xy"),
        ("V", (0, 7), ""),
    ] {
        let mut view = view_of_blocks_with_mapping(BUILT_IN, vec![block(1, "abcdef\ngh\n")]);
        press(&mut view, &format!("{keys} \" + p"));
        view.take(pushed(replacing(1, range, text)));
        view.take(clipboard("x"));

        assert_eq!(view.next_request(), None, "{keys} {range:?}");
        assert_eq!(view.status(), "the text to paste over is gone");
        assert_eq!(register(&view), None);
    }
}

#[test]
fn what_is_left_of_a_selection_is_pasted_over() {
    for (range, text, pasted_over) in [
        ((0, 2), "", (0, 1)),
        ((2, 6), "", (1, 2)),
        ((0, 0), "xy", (3, 5)),
        ((1, 1), "xy", (1, 5)),
        ((3, 3), "xy", (1, 3)),
    ] {
        let mut view = view_of_blocks_with_mapping(BUILT_IN, vec![block(1, "abcdef\n")]);
        press(&mut view, "l v l \" + p");
        view.take(pushed(replacing(1, range, text)));
        view.take(clipboard("x"));

        assert_eq!(edit_asked(&mut view), (pasted_over, "x".to_string()));
    }
}

/// The first paste takes the place of all that was selected. That is no reason to give the second up.
#[test]
fn two_pastes_in_one_row_are_both_made() {
    let toml = format!(
        "{BUILT_IN}[[layer]]\nwhen = \"mode == visual\"\n\
         keys.\"z\" = [\"paste after\", \"set mode normal\", \"paste after\"]\n"
    );
    let mut view = view_of_blocks_with_mapping(&toml, vec![block(1, "abcd\n")]);
    let mut on_it = Clipboard::holding("x");
    on_it.press(&mut view, "v l z");
    assert_eq!(edit_asked(&mut view), ((0, 2), "x".to_string()));
    view.take(typed(vec![replacing(1, (0, 2), "x")]));
    on_it.serve(&mut view);

    assert_eq!(edit_asked(&mut view), ((1, 1), "ab".to_string()));
}

#[test]
fn what_comes_while_the_clipboard_is_awaited_runs_after_it() {
    let mut desk = waiting_after("ab\ncd\n", 0, "p x j i q");
    assert_typed(&desk, "ab\ncd\n", 0, "normal");
    desk.view.take(Input::Click(Pointer { row: 1, column: 0 }));
    press(&mut desk.view, "z escape");
    assert_eq!(desk.text(), "ab\ncd\n");

    // `x` takes the `X` out, `q` goes before the `d`, and `z` where the click was.
    give_the_clipboard(&mut desk, "X");
    assert_eq!(desk.text(), "zab\ncqd\n");
    assert!(desk.view.settled());
}

#[test]
fn a_drag_waits_for_the_clipboard_too() {
    let mut desk = waiting_after("abcd\n", 0, "P");
    desk.view.take(Input::Drag(Pointer { row: 1, column: 2 }));
    assert_eq!(desk.view.context("mode"), Some("normal"));

    give_the_clipboard(&mut desk, "X");
    assert_eq!(desk.text(), "Xabcd\n");
    assert_eq!(desk.view.context("mode"), Some("visual"));
}

#[test]
fn a_clipboard_with_no_text_ends_the_row() {
    for (keys, mode) in [("p", "normal"), ("P", "normal"), ("v l 2 p", "visual")] {
        for holds in [None, Some(String::new())] {
            let mut desk = Desk::on_text("abc\n");
            desk.clipboard.text = holds;
            desk.press(keys);

            assert_eq!(desk.view.status(), "the clipboard holds no text");
            assert_eq!(desk.view.context("mode"), Some(mode), "{keys}");
            assert_eq!(desk.view.context("count"), Some("none"), "{keys}");
            assert_eq!(register(&desk.view), None, "{keys}");
            assert!(edits_sent(&desk).is_empty(), "{keys}");
            // The next one asks again.
            desk.press("p");
            assert_eq!(desk.clipboard.times_read, 2, "{keys}");
        }
    }
}

#[test]
fn a_clipboard_that_nobody_asked_for_does_nothing() {
    let mut desk = after("abc\n", 0, "y l");
    run(&mut desk.view, "prompt_accept");
    let (frame, status) = (desk.view.frame(), "prompt_accept cannot run now");

    desk.view.take(clipboard("x"));
    desk.let_the_reply_come();
    assert_eq!(desk.view.status(), status);
    assert_eq!(desk.view.frame(), frame);

    // It is not kept for the next paste, and a second answer to one is nobody's either.
    press(&mut desk.view, "p");
    assert_eq!(effects(&mut desk.view), [Effect::ReadClipboard]);
    assert_eq!(desk.view.next_request(), None);
    desk.view.take(clipboard("y"));
    desk.view.take(clipboard("z"));
    desk.let_the_reply_come();
    assert_eq!(desk.text(), "aybc\n");
}

#[test]
fn an_agent_edits_above_while_the_clipboard_is_awaited() {
    let mut desk = Desk::on_version_a().at(1036);
    press(&mut desk.view, "p");
    agent_renames_at(&desk);
    desk.take_pushes_up_to(1);

    give_the_clipboard(&mut desk, "now");

    let renamed = VERSION_A.replace("pub fn at(", "pub fn at_time(");
    let pasted = renamed.replace("        self.time\n", "        self.timenow\n");
    assert_eq!(desk.text(), pasted);
    assert_eq!(head(&desk.view), 1036 + "_time".len() + "now".len());
}

/// A change is missed while the clipboard is awaited. The document is read for it, and the paste waits
/// for that when the window answers first.
#[test]
fn a_document_that_is_read_while_the_clipboard_is_awaited() {
    for window_is_first in [true, false] {
        let mut view = view_that_waits("ab\n");
        view.take(pushed(change(5, 0, "o")));
        assert_eq!(view.next_request(), Some(text_of_main()));
        let the_document = document(vec![block_after(5, "abo\n")]);

        if window_is_first {
            view.take(clipboard("x"));
            assert_eq!(view.next_request(), None);
            view.take(the_document);
        } else {
            view.take(the_document);
            assert_eq!(view.next_request(), None);
            assert!(view.settled());
            view.take(clipboard("x"));
        }

        assert_eq!(
            edit_and_group_asked(&mut view),
            ((1, 1), "x".to_string(), None),
            "{window_is_first}"
        );
    }
}

/// The reading is refused. The paste still has its answer to wait for, and gets it.
#[test]
fn a_reading_that_is_refused_while_the_clipboard_is_awaited() {
    let mut view = view_that_waits("ab\n");
    view.take(pushed(change(5, 0, "o")));
    assert_eq!(view.next_request(), Some(text_of_main()));
    view.take(refused("no_such_document"));
    press(&mut view, "i q");
    assert_eq!(view.next_request(), None);

    view.take(clipboard("x"));
    assert_eq!(edit_asked(&mut view), ((1, 1), "x".to_string()));
    view.take(refused("no."));
    assert_eq!(edit_asked(&mut view).1, "q");
}

/// The window has answered, and the reading that the paste then waits for is refused: the row ends, and
/// what is in line goes on.
#[test]
fn a_reading_that_is_refused_after_the_clipboard_has_come() {
    let mut view = view_that_waits("ab\n");
    view.take(pushed(change(5, 0, "o")));
    assert_eq!(view.next_request(), Some(text_of_main()));
    view.take(clipboard("x"));
    press(&mut view, "i q");
    view.take(refused("no_such_document"));

    assert_eq!(edit_asked(&mut view), ((0, 0), "q".to_string()));
    view.take(refused("no."));
    press(&mut view, "escape p");
    assert_eq!(effects(&mut view), [Effect::ReadClipboard]);
}

/// With no text shown there is nowhere to paste, and what the clipboard held is not kept.
#[test]
fn the_block_can_go_while_the_clipboard_is_awaited() {
    let mut view = view_that_waits("ab\n");
    view.take(pushed(change(5, 0, "o")));
    assert_eq!(view.next_request(), Some(text_of_main()));
    view.take(document(vec![]));

    view.take(clipboard("x"));
    assert_eq!(view.status(), "paste after cannot run now");
    assert_eq!(view.next_request(), None);

    press(&mut view, "space ?");
    assert!(view.frame().keys.is_some());
}

/// The wheel does not wait, and leaves alone what the paste waits with.
#[test]
fn the_wheel_turns_while_the_clipboard_is_awaited() {
    let mut desk = waiting_after("a\n", 0, "2 p");
    desk.view.take(Input::Wheel { rows: 1 });

    give_the_clipboard(&mut desk, "x");
    assert_eq!(desk.text(), "axx\n");
}
