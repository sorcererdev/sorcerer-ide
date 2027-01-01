//! The code and the notes side by side in one window: where each is painted, what moves, and which of them the pointer
//! and the wheel reach. A window 800 pixels wide has room for both.
#![cfg(target_os = "macos")]

mod support;

use std::sync::Arc;

use gpui::{
    Entity, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, Pixels, Point, ScrollDelta,
    ScrollEvent, TestAppContext, VisualTestContext, point, px, size,
};
use sorcerer_ide_view::buffers::Buffer;
use sorcerer_ide_view::sorcerer_ide::workspace::{Author, SessionNumber};
use sorcerer_ide_window::document_window::DocumentWindow;
use sorcerer_ide_window::frame_element::Painted;
use sorcerer_ide_window::shaped_rows::{LINE_HEIGHT, MARGIN};
use support::{
    A_PATH, Settled, TestCore, TestLink, character_width, click, frames_until_it_rests,
    last_painted, moving_window_of_20_rows, on_row, row_painted, text_of, text_of_the_last_row,
};

/// The columns that the code has beside the notes, in a window of 800 pixels.
const COLUMNS_OF_THE_CODE: f32 = 49.;

/// A window with its movement on, and the links of its two buffers.
struct Both {
    window: Entity<DocumentWindow>,
    code: Arc<TestLink>,
    notes: Arc<TestLink>,
    cx: VisualTestContext,
}

/// The window over `core` with one pane, that of the code.
fn window_with_the_code(core: &TestCore, cx: &mut TestAppContext) -> Both {
    let of_the_code = core.settled_view(A_PATH);
    let code = Arc::clone(&of_the_code.link);
    let Settled {
        view,
        link,
        messages,
    } = core.notes();
    let notes = Arc::clone(&link);
    let (window, cx) = moving_window_of_20_rows(of_the_code, cx);
    window.update_in(cx, |document, window, cx| {
        document.take_in_the_notes(view, link, messages, window, cx);
    });
    cx.run_until_parked();
    let cx = cx.clone();
    Both {
        window,
        code,
        notes,
        cx,
    }
}

/// The same with both panes open and at rest. The code has the keys, and the notes have the lines `one` to `three`.
fn window_with_both(core: &TestCore, cx: &mut TestAppContext) -> Both {
    let mut both = window_with_the_code(core, cx);
    let keys = "space p i o n e enter t w o enter t h r e e escape g g space p space v ctrl-h";
    both.cx.simulate_keystrokes(keys);
    frames_until_it_rests(&mut both.cx);
    both
}

impl Both {
    fn painted_in(&mut self, pane: Buffer) -> Option<Painted> {
        self.window
            .read_with(&self.cx, |window, _| window.painted_in(pane).cloned())
    }

    fn row_in(&mut self, pane: Buffer, row: usize) -> String {
        text_of(&self.painted_in(pane).expect("the pane is there").rows[row])
    }

    /// The point `x` from where the text of the notes begins, half way down row `row`.
    fn on_row_of_the_notes(&mut self, row: usize, x: Pixels) -> Point<Pixels> {
        let the_code = MARGIN + character_width(&self.window, &mut self.cx) * COLUMNS_OF_THE_CODE;
        let half_a_column_and_the_line = character_width(&self.window, &mut self.cx) * 0.5 + px(1.);
        on_row(row, x) + point(the_code + half_a_column_and_the_line, px(0.))
    }

    /// The buffers whose panes show a cursor.
    fn with_a_cursor(&mut self) -> Vec<Buffer> {
        let buffers = [Buffer::Code, Buffer::Notes].into_iter();
        buffers
            .filter(|buffer| {
                self.painted_in(*buffer)
                    .is_some_and(|painted| painted.cursor.is_some())
            })
            .collect()
    }
}

fn turn_the_wheel_down(rows: f32, position: Point<Pixels>, cx: &mut VisualTestContext) {
    cx.simulate_event(ScrollEvent {
        position,
        delta: ScrollDelta::Pixels(point(px(0.), -LINE_HEIGHT * rows)),
        ..ScrollEvent::default()
    });
    cx.run_until_parked();
}

#[gpui::test]
fn both_are_painted_and_one_has_the_cursor(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let mut both = window_with_both(&core, cx);

    assert!(both.row_in(Buffer::Code, 1).starts_with("//! "));
    assert_eq!(both.row_in(Buffer::Notes, 1), "one");
    assert_eq!(both.with_a_cursor(), [Buffer::Code]);

    both.cx.simulate_keystrokes("ctrl-l");

    assert_eq!(both.with_a_cursor(), [Buffer::Notes]);
    assert_eq!(frames_until_it_rests(&mut both.cx), 0, "nothing moves");
}

/// The list is open in the pane that has the keys, and the other one goes along.
#[gpui::test]
fn a_theme_is_tried_on_in_both_panes(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let mut both = window_with_both(&core, cx);
    let mut backgrounds = |keys: &str| {
        both.cx.simulate_keystrokes(keys);
        [Buffer::Code, Buffer::Notes].map(|pane| both.painted_in(pane).unwrap().background)
    };

    for to_the_pane in ["ctrl-h", "ctrl-l"] {
        let before = backgrounds(to_the_pane);
        let tried_on = backgrounds("space c ctrl-n");

        assert_eq!(before[0], before[1], "{to_the_pane}");
        assert_eq!(tried_on[0], tried_on[1], "{to_the_pane}");
        assert_ne!(tried_on, before, "{to_the_pane}");
        assert_eq!(backgrounds("escape"), before, "{to_the_pane}");
    }
}

#[gpui::test]
fn a_pane_that_opens_or_closes_slides_nothing(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let mut both = window_with_the_code(&core, cx);
    both.cx.simulate_keystrokes("shift-g");
    frames_until_it_rests(&mut both.cx);

    both.cx.simulate_keystrokes("space v");

    assert!(both.painted_in(Buffer::Notes).is_some());
    assert_eq!(frames_until_it_rests(&mut both.cx), 0, "nothing moves");

    both.cx.simulate_keystrokes("space v");

    let panes_left = [Buffer::Code, Buffer::Notes].map(|pane| both.painted_in(pane).is_some());
    assert_eq!(panes_left.iter().filter(|is_there| **is_there).count(), 1);
    assert_eq!(frames_until_it_rests(&mut both.cx), 0, "nothing moves");
}

#[gpui::test]
fn a_typed_letter_is_in_the_first_paint(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let mut both = window_with_both(&core, cx);

    both.cx.simulate_keystrokes("ctrl-l 0 i a");

    assert_eq!(both.row_in(Buffer::Notes, 1), "aone");
    assert_eq!(both.notes.texts_typed().last().unwrap(), "a");
}

/// The code changes under an agent's hand while the person writes in the notes.
#[gpui::test]
fn a_push_is_painted_in_the_pane_without_the_keys(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let mut both = window_with_both(&core, cx);
    both.cx.simulate_keystrokes("shift-g ctrl-l");
    frames_until_it_rests(&mut both.cx);

    core.change_now(Author::Session(SessionNumber::FIRST), "Pushed.");
    both.code.bring_the_next_change();
    both.cx.run_until_parked();

    let rows = both.painted_in(Buffer::Code).unwrap().rows;
    let texts: Vec<String> = rows.iter().map(|row| text_of(row)).collect();
    assert!(
        texts.iter().any(|text| text.contains("// Pushed.")),
        "{texts:?}"
    );
    assert_eq!(both.with_a_cursor(), [Buffer::Notes]);
}

#[gpui::test]
fn a_click_gives_the_other_pane_the_keys_and_places_the_cursor(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let mut both = window_with_both(&core, cx);
    let width = character_width(&both.window, &mut both.cx);

    let on_the_o_of_two = both.on_row_of_the_notes(2, width * 2.4);
    click(&mut both.cx, on_the_o_of_two);
    both.cx.simulate_keystrokes("x");

    assert_eq!(both.with_a_cursor(), [Buffer::Notes]);
    assert_eq!(both.row_in(Buffer::Notes, 2), "tw");

    click(&mut both.cx, on_row(3, px(1.)));

    assert_eq!(both.with_a_cursor(), [Buffer::Code]);
}

#[gpui::test]
fn a_click_below_the_text_gives_the_keys_too(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let mut both = window_with_both(&core, cx);

    let on_the_status_row = both.on_row_of_the_notes(19, px(1.));
    click(&mut both.cx, on_the_status_row);

    assert_eq!(both.with_a_cursor(), [Buffer::Notes]);
}

#[gpui::test]
fn the_wheel_scrolls_the_pane_under_the_pointer(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let mut both = window_with_both(&core, cx);
    both.cx.simulate_keystrokes("ctrl-l");
    frames_until_it_rests(&mut both.cx);
    let notes = both.painted_in(Buffer::Notes).unwrap().rows;
    let third_line = both.row_in(Buffer::Code, 4);

    turn_the_wheel_down(3., on_row(5, px(1.)), &mut both.cx);
    frames_until_it_rests(&mut both.cx);

    assert_eq!(both.row_in(Buffer::Code, 1), third_line);
    assert_eq!(both.painted_in(Buffer::Notes).unwrap().rows, notes);
    assert_eq!(both.with_a_cursor(), [Buffer::Notes]);
}

/// A selection begun in the code does not go on in the notes when the hand slips over the line.
#[gpui::test]
fn a_drag_stays_in_its_pane(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let mut both = window_with_both(&core, cx);
    let notes = both.painted_in(Buffer::Notes);
    let in_the_notes = both.on_row_of_the_notes(2, px(1.));

    both.cx.simulate_event(MouseDownEvent {
        button: MouseButton::Left,
        position: on_row(1, px(1.)),
        modifiers: Modifiers::default(),
        click_count: 1,
        first_mouse: false,
    });
    both.cx.simulate_event(MouseMoveEvent {
        position: in_the_notes,
        pressed_button: Some(MouseButton::Left),
        modifiers: Modifiers::default(),
    });
    both.cx.run_until_parked();

    assert_eq!(both.with_a_cursor(), [Buffer::Code]);
    assert_eq!(both.painted_in(Buffer::Notes), notes);
}

#[gpui::test]
fn a_narrow_window_shows_one_and_says_why(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let mut both = window_with_the_code(&core, cx);
    both.cx.simulate_resize(size(px(500.), LINE_HEIGHT * 20.));
    both.cx.run_until_parked();

    both.cx.simulate_keystrokes("space v");

    assert!(both.painted_in(Buffer::Notes).is_none());
    let status = text_of_the_last_row(&last_painted(&both.window, &mut both.cx));
    assert!(status.contains("too narrow for two panes"), "{status}");
    assert!(row_painted(1, &both.window, &mut both.cx).starts_with("//! "));
}

/// Nobody has pressed a key. The notes have no block, and their pane says what it is for.
#[gpui::test]
fn a_window_opens_with_both_panes(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let mut both = window_with_the_code(&core, cx);

    both.window.update(&mut both.cx, |document, cx| {
        document.open_with_both_panes(cx)
    });
    both.cx.run_until_parked();
    frames_until_it_rests(&mut both.cx);

    assert_eq!(both.with_a_cursor(), [Buffer::Code]);
    let notes = both.painted_in(Buffer::Notes).expect("it is on the screen");
    let page = notes.frame.start_page.expect("the page is shown");
    let mut runs = page.lines.iter().flatten();
    assert!(runs.any(|run| run.text == "notes: think here, give agents work"));
    assert!(notes.start_page_x.is_some());
}
