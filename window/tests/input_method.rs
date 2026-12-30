//! The system's input method: what it is told and what it types, which keys it gets, and which stay with
//! the window. Each test settles a view on a core served in memory, and then makes the window over it.
#![cfg(target_os = "macos")]

mod support;

use std::sync::Arc;

use gpui::{
    Bounds, Context, Entity, EntityInputHandler, TestAppContext, VisualTestContext, Window, point,
    px, size,
};
use sorcerer_ide_view::frame::CursorShape;
use sorcerer_ide_window::document_window::DocumentWindow;
use sorcerer_ide_window::shaped_rows::{LINE_HEIGHT, MARGIN};
use sorcerer_ide_window::start::view_with_the_mapping;
use sorcerer_ide_window::text_input::{byte_range_of, utf16_range_of};
use support::{
    A_PATH, Answers, J_K, TestCore, character_width, click, cursor_painted, goes_on, held_down,
    is_near, key_down, last_key, last_painted, on_row, press_as_reported, row_painted, text_of,
    window_of_20_rows,
};

// --- What it composes and types --------------------------------------------------------------------

#[gpui::test]
fn a_composition_reaches_the_view_as_one_text(cx: &mut TestAppContext) {
    let core = TestCore::holding("one\n");
    let settled = core.settled_view(A_PATH);
    let link = Arc::clone(&settled.link);
    let (window, cx) = window_of_20_rows(settled, cx);
    cx.simulate_keystrokes("i");

    compose(&window, cx, "´");
    assert!(link.texts_typed().is_empty());
    end_with(&window, cx, "é");

    assert_eq!(link.texts_typed(), ["é"]);
    assert_eq!(row_painted(1, &window, cx), "éone");
    assert_eq!(last_painted(&window, cx).composition, None);
}

#[gpui::test]
fn a_composition_is_painted_at_the_cursor_which_goes_after_it(cx: &mut TestAppContext) {
    let core = TestCore::holding("one\n");
    let (window, cx) = window_of_20_rows(core.settled_view(A_PATH), cx);
    let width = character_width(&window, cx);
    cx.simulate_keystrokes("l i");

    compose(&window, cx, "ab");

    let painted = last_painted(&window, cx);
    let (composition, cursor) = (painted.composition.unwrap(), painted.cursor.unwrap());
    assert_eq!((composition.row, composition.text.as_str()), (1, "ab"));
    assert!(is_near(composition.x, width));
    assert!(is_near(composition.width, width * 2.));
    assert_eq!((cursor.row, cursor.shape), (1, CursorShape::Bar));
    assert!(is_near(cursor.x, width * 3.));
    assert_eq!(text_of(&painted.rows[1]), "one", "it is not in the text");
}

#[gpui::test]
fn a_composition_in_the_prompt_is_painted_at_its_end(cx: &mut TestAppContext) {
    let core = TestCore::holding("one\n");
    let (window, cx) = window_of_20_rows(core.settled_view(A_PATH), cx);
    let width = character_width(&window, cx);
    cx.simulate_keystrokes(": a");

    compose(&window, cx, "´");

    let composition = last_painted(&window, cx).composition.unwrap();
    assert_eq!(composition.row, 19);
    assert!(is_near(composition.x, width * 2.));
}

/// A `j` that may begin `j k` is painted as a composition is, but the system has marked nothing: with a
/// marked range it would keep the `k` for its input method. Its list of words goes behind the `j`, where
/// the next letter does.
#[gpui::test]
fn a_begun_sequence_is_painted_at_the_cursor_and_is_no_composition(cx: &mut TestAppContext) {
    let core = TestCore::holding("one\n");
    let view = view_with_the_mapping(Some(A_PATH.to_string()), Some(Ok(J_K.to_string())));
    let settled = core.settled(view);
    let link = Arc::clone(&settled.link);
    let (window, cx) = window_of_20_rows(settled, cx);
    let width = character_width(&window, cx);

    cx.simulate_keystrokes("i a j");

    let painted = last_painted(&window, cx);
    let (open, cursor) = (painted.typed_so_far.unwrap(), painted.cursor.unwrap());
    assert_eq!((open.row, open.text.as_str()), (1, "j"));
    assert!(is_near(open.x, width));
    assert_eq!((cursor.row, cursor.shape), (1, CursorShape::Bar));
    assert!(is_near(cursor.x, width * 2.));
    assert_eq!(text_of(&painted.rows[1]), "aone", "it is not in the text");
    assert_eq!(painted.composition, None);
    by_the_input_method(&window, cx, |document, window, cx| {
        assert_eq!(document.marked_text_range(window, cx), None);
        let selected = document.selected_text_range(false, window, cx).unwrap();
        assert_eq!(selected.range, 1..1);
        let element = Bounds::new(point(px(0.), px(0.)), size(px(800.), px(400.)));
        let words = document.bounds_for_range(1..1, element, window, cx);
        assert!(is_near(words.unwrap().origin.x, MARGIN + width * 2.));
    });

    assert!(!goes_on(cx, key_down("k->k")), "the `k` stays");
    let painted = last_painted(&window, cx);
    assert_eq!(painted.typed_so_far, None);
    assert_eq!(painted.cursor.unwrap().shape, CursorShape::Block);
    assert_eq!(text_of(&painted.rows[1]), "aone");
    assert_eq!(link.texts_typed(), ["a"]);
}

/// The letter goes to the system's input method, which gives it back as text.
#[gpui::test]
fn a_letter_after_a_begun_sequence_is_typed_behind_it(cx: &mut TestAppContext) {
    let core = TestCore::holding("one\n");
    let view = view_with_the_mapping(Some(A_PATH.to_string()), Some(Ok(J_K.to_string())));
    let settled = core.settled(view);
    let link = Arc::clone(&settled.link);
    let (window, cx) = window_of_20_rows(settled, cx);

    cx.simulate_keystrokes("i j");
    assert!(last_painted(&window, cx).typed_so_far.is_some());
    cx.simulate_keystrokes("b");

    assert_eq!(last_painted(&window, cx).typed_so_far, None);
    assert_eq!(row_painted(1, &window, cx), "jbone");
    assert_eq!(link.texts_typed(), ["j", "b"]);
}

#[test]
fn utf16_ranges_are_bytes() {
    let line = "a€𝄞b";
    for (units, bytes) in [
        (0..1, 0..1),
        (1..2, 1..4),
        (2..4, 4..8),
        (4..5, 8..9),
        (5..5, 9..9),
    ] {
        assert_eq!(byte_range_of(line, units.clone()), bytes);
        assert_eq!(utf16_range_of(line, bytes), units);
    }
    assert_eq!(byte_range_of(line, 2..3), 4..4, "within a character");
    assert_eq!(byte_range_of(line, 4..90), 8..9, "past the end");
}

/// The line is `a€b` with the head on the `b`, and `𝄞` is being composed there.
#[gpui::test]
fn the_input_method_is_told_of_the_line_with_the_composition_in_it(cx: &mut TestAppContext) {
    let core = TestCore::holding("a€b\n");
    let (window, cx) = window_of_20_rows(core.settled_view(A_PATH), cx);
    let width = character_width(&window, cx);
    cx.simulate_keystrokes("l l i");
    compose(&window, cx, "𝄞");
    let composition = last_painted(&window, cx).composition.unwrap();

    by_the_input_method(&window, cx, |document, window, cx| {
        assert_eq!(document.marked_text_range(window, cx), Some(2..4));
        let selected = document.selected_text_range(false, window, cx).unwrap();
        assert_eq!(selected.range, 4..4);

        let mut adjusted = None;
        let text = document.text_for_range(1..90, &mut adjusted, window, cx);
        assert_eq!((text.as_deref(), adjusted), (Some("€𝄞b"), Some(1..5)));

        let element = Bounds::new(point(px(10.), px(0.)), size(px(800.), px(400.)));
        for (range, x) in [
            (2..4, composition.x),
            (4..4, composition.x + composition.width),
        ] {
            let bounds = document
                .bounds_for_range(range, element, window, cx)
                .unwrap();
            assert!(is_near(bounds.origin.x, MARGIN + x + px(10.)));
            assert_eq!(bounds.origin.y, LINE_HEIGHT);
        }
    });
    assert!(composition.x > width);
}

#[gpui::test]
fn an_input_method_gets_no_command_keys(cx: &mut TestAppContext) {
    let core = TestCore::holding("one\n");
    let (window, cx) = window_of_20_rows(core.settled_view(A_PATH), cx);
    let takes_text = |cx: &mut VisualTestContext| {
        by_the_input_method(&window, cx, |document, window, cx| {
            let selected = document.selected_text_range(false, window, cx);
            let accepts = document.accepts_text_input(window, cx);
            assert_eq!(selected.is_some(), accepts);
            accepts
        })
    };

    assert!(!takes_text(cx));
    cx.simulate_keystrokes("i");
    assert!(takes_text(cx));
    cx.simulate_keystrokes("escape");
    assert!(!takes_text(cx));
}

#[gpui::test]
fn a_composition_that_the_system_unmarks_is_typed(cx: &mut TestAppContext) {
    let core = TestCore::holding("one\n");
    let (window, cx) = window_of_20_rows(core.settled_view(A_PATH), cx);
    cx.simulate_keystrokes("i");
    compose(&window, cx, "´");

    by_the_input_method(&window, cx, |document, window, cx| {
        document.unmark_text(window, cx);
        document.unmark_text(window, cx);
    });

    assert_eq!(row_painted(1, &window, cx), "´one");
}

/// The view gives a composition up on a click, say. The system may not know, and
/// may give the marked text back later.
#[gpui::test]
fn a_composition_the_view_gave_up_is_marked_no_more_and_not_typed(cx: &mut TestAppContext) {
    let core = TestCore::holding("one\ntwo\n");
    let settled = core.settled_view(A_PATH);
    let link = Arc::clone(&settled.link);
    let (window, cx) = window_of_20_rows(settled, cx);
    cx.simulate_keystrokes("i");
    compose(&window, cx, "´");

    click(cx, on_row(2, px(1.)));
    let marked = by_the_input_method(&window, cx, |document, window, cx| {
        document.marked_text_range(window, cx)
    });
    assert_eq!(marked, None);
    end_with(&window, cx, "´");
    assert!(link.texts_typed().is_empty());

    end_with(&window, cx, "´");
    assert_eq!(link.texts_typed(), ["´"], "typed anew it is text again");
}

/// A correction of a word that was typed before, say. Put in at the cursor it would stand beside that word.
#[gpui::test]
fn text_for_another_place_than_the_cursor_is_left_out(cx: &mut TestAppContext) {
    let core = TestCore::holding("one\n");
    let settled = core.settled_view(A_PATH);
    let link = Arc::clone(&settled.link);
    let (window, cx) = window_of_20_rows(settled, cx);
    cx.simulate_keystrokes("i");

    by_the_input_method(&window, cx, |document, window, cx| {
        document.replace_text_in_range(Some(1..2), "x", window, cx);
        document.replace_and_mark_text_in_range(None, "´", None, window, cx);
        document.replace_and_mark_text_in_range(Some(1..3), "x", None, window, cx);
    });
    assert!(link.texts_typed().is_empty());
    assert_eq!(last_painted(&window, cx).composition, None);

    by_the_input_method(&window, cx, |document, window, cx| {
        document.replace_and_mark_text_in_range(None, "´", None, window, cx);
        document.replace_text_in_range(Some(0..1), "é", window, cx);
    });
    assert_eq!(link.texts_typed(), ["é"], "that is the composition's place");
}

// --- Which keys it gets ----------------------------------------------------------------------------

/// GPUI reports a dead key as one that types its accent. The system must have it, or no letter would ever
/// get that accent. GPUI does not say which keys are dead, so every key that would only type goes there.
#[gpui::test]
fn a_key_that_only_types_goes_on_to_the_system(cx: &mut TestAppContext) {
    let core = TestCore::holding("one\n");
    let view = view_with_the_mapping(Some(A_PATH.to_string()), Some(Ok(J_K.to_string())));
    let settled = core.settled(view);
    let link = Arc::clone(&settled.link);
    let (_window, cx) = window_of_20_rows(settled, cx);
    assert!(!goes_on(cx, key_down("alt-e->´")), "a command key stays");

    cx.simulate_keystrokes("i");
    for (keystroke, goes) in [
        ("alt-e->´", true),
        ("alt-f->ƒ", true),
        ("'->'", true),
        ("a->a", true),
        // The dead key of the Greek layout.
        (";->\u{384}", true),
        ("enter->\n", false),
        ("j->j", false),
    ] {
        assert_eq!(goes_on(cx, key_down(keystroke)), goes, "{keystroke}");
    }
    assert_eq!(link.texts_typed().concat(), "\n", "the view got no other");

    cx.simulate_keystrokes("escape");
    link.answers(Answers::WhenBrought);
    cx.simulate_keystrokes("o");
    assert!(goes_on(cx, key_down("alt-e->´")), "while the `o` waits");
    for keystroke in ["\"->\"", "a->a"] {
        let stays = !goes_on(cx, key_down(keystroke));
        assert!(stays, "{keystroke} may be a command");
    }
}

/// The system gives back as text every key that makes no accent.
#[gpui::test]
fn a_key_that_goes_to_the_system_is_typed_once(cx: &mut TestAppContext) {
    let core = TestCore::holding("one\n");
    let settled = core.settled_view(A_PATH);
    let link = Arc::clone(&settled.link);
    let (window, cx) = window_of_20_rows(settled, cx);

    cx.simulate_keystrokes("i alt-f->ƒ '->' a");

    assert_eq!(row_painted(1, &window, cx), "ƒ'aone");
    assert_eq!(link.texts_typed(), ["ƒ", "'", "a"]);
}

/// The system would offer the accents of a letter that is held down.
#[gpui::test]
fn a_key_held_down_does_not_go_on(cx: &mut TestAppContext) {
    let core = TestCore::holding("one\n");
    let (window, cx) = window_of_20_rows(core.settled_view(A_PATH), cx);
    cx.simulate_keystrokes("i");

    for keystroke in ["e->e", "alt-f->ƒ"] {
        assert!(!goes_on(cx, held_down(keystroke)));
    }

    assert_eq!(row_painted(1, &window, cx), "eƒone");
}

/// The view knows the key by its name, and the system would make a no-break space of the one with Option.
#[gpui::test]
fn a_space_is_a_plain_one_with_option_too(cx: &mut TestAppContext) {
    let core = TestCore::holding("one\n");
    let (window, cx) = window_of_20_rows(core.settled_view(A_PATH), cx);
    cx.simulate_keystrokes("i");

    for keystroke in ["space-> ", "alt-space->\u{a0}"] {
        assert!(!goes_on(cx, key_down(keystroke)), "{keystroke}");
    }

    assert_eq!(row_painted(1, &window, cx), "  one");
}

/// Some keys of Indian and Arabic layouts type two characters or more. No binding names such a key, so the
/// system has it whatever the view does, and gives the text back whole.
#[gpui::test]
fn a_key_that_types_several_characters_types_them_all(cx: &mut TestAppContext) {
    let core = TestCore::holding("one\n");
    let settled = core.settled_view(A_PATH);
    let link = Arc::clone(&settled.link);
    let (window, cx) = window_of_20_rows(settled, cx);

    cx.simulate_keystrokes("k->லா i k->லா");
    assert_eq!(row_painted(1, &window, cx), "லாone");

    link.answers(Answers::WhenBrought);
    cx.simulate_keystrokes("a k->லா");
    link.bring_the_reply();
    link.answers(Answers::AtOnce);
    cx.run_until_parked();
    cx.simulate_keystrokes("b");
    assert_eq!(row_painted(1, &window, cx), "லாaலாbone");
}

/// GPUI reports the letter without caps lock. One that goes to the system comes back raised, and one that
/// stays is raised here.
#[gpui::test]
fn caps_lock_raises_the_letters_that_stay(cx: &mut TestAppContext) {
    let core = TestCore::holding("one\ntwo\n");
    let settled = core.settled_view(A_PATH);
    let link = Arc::clone(&settled.link);
    let (window, cx) = window_of_20_rows(settled, cx);
    cx.simulate_capslock_change(true);

    // A command: `G`, which goes to the last line, and not the first `g` of `g g`.
    cx.simulate_keystrokes("g->g");
    assert_eq!(cursor_painted(&window, cx).row, 2);
    assert_eq!(last_key(&window, cx).unwrap().typed, Some('G'));
    press_as_reported(cx, "shift-g->G");
    assert_eq!(last_key(&window, cx).unwrap().typed, Some('G'));

    // Where a person types: one held down, and one that waits its turn.
    cx.simulate_keystrokes("i");
    assert!(goes_on(cx, key_down("a->a")), "the system raises it");
    assert!(!goes_on(cx, held_down("a->a")));
    assert_eq!(row_painted(2, &window, cx), "Atwo");
    link.answers(Answers::WhenBrought);
    end_with(&window, cx, "B");
    assert!(!goes_on(cx, key_down("é->é")), "it waits its turn");
    cx.simulate_capslock_change(false);
    assert!(!goes_on(cx, key_down("c->c")));
    link.answers(Answers::AtOnce);
    link.bring_the_reply();
    cx.run_until_parked();
    assert_eq!(row_painted(2, &window, cx), "ABÉctwo");
}

/// Option and `m` type `µ` on a US keyboard, with caps lock on too. Its capital in Unicode is a Greek
/// letter that no key types.
#[gpui::test]
fn caps_lock_leaves_what_option_types(cx: &mut TestAppContext) {
    let core = TestCore::holding("one\n");
    let (window, cx) = window_of_20_rows(core.settled_view(A_PATH), cx);
    cx.simulate_keystrokes("i");
    cx.simulate_capslock_change(true);

    assert!(!goes_on(cx, held_down("alt-m->µ")));

    assert_eq!(row_painted(1, &window, cx), "µone");
}

/// `a` goes by the system, and while its reply is awaited `b` and `j` stay keys, `é` is composed, and `c`
/// is a key again.
#[gpui::test]
fn letters_keep_their_order_whichever_way_each_one_comes(cx: &mut TestAppContext) {
    let core = TestCore::holding("one\n");
    let view = view_with_the_mapping(Some(A_PATH.to_string()), Some(Ok(J_K.to_string())));
    let settled = core.settled(view);
    let link = Arc::clone(&settled.link);
    let (window, cx) = window_of_20_rows(settled, cx);

    cx.simulate_keystrokes("i x j y j j z");
    assert_eq!(row_painted(1, &window, cx), "xjyjjzone");

    link.answers(Answers::WhenBrought);
    assert!(goes_on(cx, key_down("a->a")));
    end_with(&window, cx, "a");
    for stays in ["b->b", "j->j"] {
        assert!(!goes_on(cx, key_down(stays)), "{stays}");
    }
    assert!(goes_on(cx, key_down("alt-e->´")));
    compose(&window, cx, "´");
    end_with(&window, cx, "é");
    assert!(!goes_on(cx, key_down("c->c")));

    link.answers(Answers::AtOnce);
    link.bring_the_reply();
    cx.run_until_parked();
    cx.simulate_keystrokes("d j k");
    assert_eq!(row_painted(1, &window, cx), "xjyjjzabjécdone");
    assert_eq!(cursor_painted(&window, cx).shape, CursorShape::Block);
}

// --- What a test does ------------------------------------------------------------------------------

/// Has the system's input method do `what` to the window, and lets the window paint.
fn by_the_input_method<Given>(
    window: &Entity<DocumentWindow>,
    cx: &mut VisualTestContext,
    what: impl FnOnce(&mut DocumentWindow, &mut Window, &mut Context<DocumentWindow>) -> Given,
) -> Given {
    let given =
        cx.update(|system, cx| window.update(cx, |document, cx| what(document, system, cx)));
    cx.run_until_parked();
    given
}

/// The input method marks `text`: that is the open composition from now on.
fn compose(window: &Entity<DocumentWindow>, cx: &mut VisualTestContext, text: &str) {
    by_the_input_method(window, cx, |document, window, cx| {
        document.replace_and_mark_text_in_range(None, text, None, window, cx);
    });
}

/// The input method ends the composition with `text`.
fn end_with(window: &Entity<DocumentWindow>, cx: &mut VisualTestContext, text: &str) {
    by_the_input_method(window, cx, |document, window, cx| {
        document.replace_text_in_range(None, text, window, cx);
    });
}
