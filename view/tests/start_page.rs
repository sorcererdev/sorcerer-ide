//! The page that an empty document shows: the drawing, the greeting and the keys that begin something.

mod support;

use sorcerer_ide_view::color::colors::NoColors;
use sorcerer_ide_view::frame::Frame;
use sorcerer_ide_view::input::{Input, Pointer};
use sorcerer_ide_view::keys::built_in::default_mapping;
use sorcerer_ide_view::star::Star;
use sorcerer_ide_view::start_page::{StartPage, StartPart, StartRun};
use sorcerer_ide_view::view::View;
use support::by_hand::{list_changed, refused};
use support::{A_PATH, Desk, block, document, lost_block, press, view_of_blocks_with_mapping};

const BUILT_IN: &str = "name = \"test\"\nparent = \"vim\"\n";

const AT: &str = "pub fn at(time: SystemTime) -> Self {";

/// The picture of the design, without the blanks that all its lines begin with.
const PICTURE: [&str; 15] = [
    "       .        *",
    "  *         .          .",
    "       /\\",
    ".     /  \\      *",
    "     /____\\          .",
    "    ( o  o )",
    "         welcome to the sorcerer's abode",
    "         code: read and change it here",
    "",
    "         space a   find a definition",
    "         space f   open a file",
    "         space t   ask an agent for code",
    "         space n   make a new file",
    "         space p   to the notes",
    "         space ?   all keys",
];

/// A view of an empty document with the mapping `toml`, in a window of `rows` rows.
fn empty_view(toml: &str, rows: usize) -> View {
    let mut view = view_of_blocks_with_mapping(toml, vec![]);
    view.take(Input::Resize { rows });
    view
}

fn page(view: &View) -> StartPage {
    view.frame().start_page.expect("the page is shown")
}

fn text_of(line: &[StartRun]) -> String {
    line.iter().map(|run| run.text.as_str()).collect()
}

fn texts(page: &StartPage) -> Vec<String> {
    page.lines.iter().map(|line| text_of(line)).collect()
}

/// The line of the page that ends with `name`, without the blanks before it.
fn line_for(view: &View, name: &str) -> String {
    let texts = texts(&page(view)).into_iter();
    let mut lines = texts.filter(|text| text.ends_with(name));
    let line = lines.next().expect("the page has the line");
    line.trim_start().to_string()
}

fn assert_only_the_page(frame: &Frame) {
    assert!(frame.start_page.is_some());
    assert!(frame.rows.is_empty());
    assert_eq!(frame.cursor, None);
}

// --- What it shows ---------------------------------------------------------------------------------

#[test]
fn an_empty_document_shows_the_page() {
    let view = empty_view(BUILT_IN, 20);

    assert_only_the_page(&view.frame());
    assert_eq!(texts(&page(&view)), PICTURE);
    assert_eq!(page(&view).first_row, 2);
    assert_eq!(page(&view).width, 40);
    assert_eq!(view.frame().status, "main  no blocks");
}

#[test]
fn each_part_says_what_it_is() {
    let parts = |line: usize| -> Vec<(String, StartPart)> {
        let page = page(&empty_view(BUILT_IN, 20));
        let runs = page.lines[line].iter();
        runs.map(|run| (run.text.clone(), run.is)).collect()
    };
    let part = |text: &str, is| (text.to_string(), is);

    assert_eq!(
        parts(0),
        [
            part("       ", StartPart::Drawing),
            part(".", StartPart::FaintStar),
            part("        ", StartPart::Drawing),
            part("*", StartPart::BrightStar),
        ]
    );
    assert_eq!(parts(6), [part(PICTURE[6], StartPart::Greeting)]);
    assert_eq!(parts(7), [part(PICTURE[7], StartPart::Purpose)]);
    assert_eq!(
        parts(9),
        [
            part("         space a   ", StartPart::Key),
            part("find a definition", StartPart::Name),
        ]
    );
}

#[test]
fn the_keys_are_those_of_the_persons_mapping() {
    let own = |bindings: &str| empty_view(&format!("{BUILT_IN}[[layer]]\n{bindings}"), 20);

    let another = own("keys.\"space f\" = false\nkeys.\"ctrl-p\" = \"find_file\"\n");
    assert_eq!(line_for(&another, "open a file"), "ctrl-p    open a file");

    let unbound = own("keys.\"space a\" = false\n");
    assert_eq!(
        line_for(&unbound, "find a definition"),
        ":find_definition   find a definition"
    );
    assert_eq!(
        line_for(&unbound, "open a file"),
        "space f            open a file"
    );
}

/// The whole page has 15 lines, and 9 without the drawing.
#[test]
fn a_low_window_has_no_drawing() {
    let whole = page(&empty_view(BUILT_IN, 15));
    assert_eq!((whole.first_row, whole.lines.len()), (0, 15));

    let low = page(&empty_view(BUILT_IN, 14));
    let without_the_drawing = PICTURE[6..].iter().map(|line| line.trim_start());
    assert_eq!(texts(&low), without_the_drawing.collect::<Vec<_>>());
    assert_eq!(low.first_row, 2);

    for rows in 0..9 {
        let cut = page(&empty_view(BUILT_IN, rows));
        assert_eq!((cut.first_row, cut.lines.len()), (0, rows));
    }
}

// --- When it shows ---------------------------------------------------------------------------------

#[test]
fn there_is_no_page_before_the_document_is_read() {
    let mut view = View::opening(None, Box::new(NoColors), default_mapping());
    view.take(Input::Resize { rows: 20 });

    assert!(!view.shows_the_start_page());
    assert_eq!(view.frame().start_page, None);
}

/// The document itself has come, and has no block.
#[test]
fn a_file_that_cannot_be_opened_leaves_the_page() {
    let file = Some("src/gone.rs".to_string());
    let mut view = View::opening(file, Box::new(NoColors), default_mapping());
    view.take(Input::Resize { rows: 20 });
    view.take(document(vec![]));
    assert!(view.next_request().is_some());

    view.take(refused("no_such_file"));

    assert!(view.frame().start_page.is_some());
    assert_eq!(view.frame().status, "no.");
}

#[test]
fn there_is_no_page_beside_a_block() {
    for only in [block(1, "one\n"), lost_block(1)] {
        let view = view_of_blocks_with_mapping(BUILT_IN, vec![only]);

        assert!(!view.shows_the_start_page());
        assert_eq!(view.frame().start_page, None);
    }
}

#[test]
fn the_page_goes_with_the_first_block_and_comes_back_with_the_last() {
    let mut desk = Desk::on_nodes(&[]);
    let at_first = page(&desk.view);

    desk.press("space n x enter");
    assert_eq!(desk.view.frame().start_page, None);
    assert!(!desk.view.frame().rows.is_empty());

    desk.press("space x");
    assert_eq!(page(&desk.view), at_first);
}

#[test]
fn a_block_from_another_window_takes_the_page_away() {
    let mut desk = Desk::on_nodes(&[]);

    desk.core.add_at_the_bottom(A_PATH, AT);
    desk.take_pushes_until_blocks(1);

    assert_eq!(desk.view.frame().start_page, None);
}

#[test]
fn the_page_does_not_move_under_a_list() {
    let mut view = empty_view(BUILT_IN, 24);
    let at_first = page(&view);

    // The page begins on the fifth row of the 24. Under the whole list of keys there is nothing left of it.

    for (keys, lines_left) in [
        ("space", 3),
        ("escape", 15),
        ("space ?", 0),
        ("space ?", 15),
        (":", 15),
    ] {
        press(&mut view, keys);
        if let Some(wait) = view.wait_wanted() {
            view.take(Input::KeysHaveWaited(wait));
        }

        let now = page(&view);
        assert_eq!(
            (now.first_row, now.width),
            (at_first.first_row, 40),
            "{keys}"
        );
        assert_eq!(now.lines, at_first.lines[..lines_left], "{keys}");
    }
}

/// What is found is on the last rows of the window, and the page keeps the rows above it.
#[test]
fn a_list_does_not_take_the_drawing_away() {
    let mut desk = Desk::on_nodes(&[]);
    let at_first = page(&desk.view);

    desk.press("space a n o w");

    let choices = desk.view.frame().choices.expect("the list is open");
    assert!(!choices.rows.is_empty());
    let now = page(&desk.view);
    assert_eq!((now.first_row, now.width), (at_first.first_row, 40));
    assert!(at_first.lines.starts_with(&now.lines));
}

#[test]
fn the_page_is_the_same_whatever_has_begun() {
    for keys in ["i", "v", "space", "g", "3"] {
        let mut view = empty_view(BUILT_IN, 20);
        let at_first = page(&view);

        press(&mut view, keys);

        assert_eq!(page(&view), at_first, "{keys}");
    }
}

#[test]
fn the_panel_takes_its_place() {
    let mut desk = Desk::on_nodes(&[]);

    desk.press("space r");
    assert!(desk.view.frame().panel.is_some());
    assert!(!desk.view.shows_the_start_page());
    assert_eq!(desk.view.frame().start_page, None);

    desk.press("q");
    assert_only_the_page(&desk.view.frame());
}

#[test]
fn nothing_else_does_anything_on_it() {
    let mut view = empty_view(BUILT_IN, 20);
    let at_first = page(&view);
    let there = Pointer { row: 5, column: 9 };

    for input in [
        Input::Click(there),
        Input::Drag(there),
        Input::Wheel { rows: 3 },
    ] {
        view.take(input);
        assert_eq!(view.next_request(), None);
        assert_eq!(page(&view), at_first);
    }
    press(&mut view, "i x");
    assert_eq!(view.next_request(), None);
    assert_eq!(page(&view), at_first);
}

#[test]
fn space_d_says_that_it_cannot_run() {
    let mut view = empty_view(BUILT_IN, 20);

    press(&mut view, "space d");

    let frame = view.frame();
    assert!(frame.status.ends_with("cannot run now"), "{}", frame.status);
    assert_only_the_page(&frame);
}

#[test]
fn the_page_stays_when_the_core_is_gone() {
    let mut view = empty_view(BUILT_IN, 20);
    let at_first = page(&view);

    view.take(Input::LinkClosed);
    assert_eq!(page(&view), at_first);

    // The document of the next connection is on its way.
    view.take(Input::LinkOpened);
    assert_eq!(page(&view), at_first);
}

/// A push that leaves no block brings it back too.
#[test]
fn the_page_comes_back_when_another_window_takes_the_last_block_out() {
    let mut view = view_of_blocks_with_mapping(BUILT_IN, vec![block(1, "one\n")]);

    view.take(list_changed(1, &[], vec![]));

    assert!(view.shows_the_start_page());
    assert_only_the_page(&view.frame());
}

// --- The stars -------------------------------------------------------------------------------------

/// Moves the stars on, and gives the page as it is then.
fn next_step(view: &mut View) -> StartPage {
    view.take(Input::StarsMoveOn);
    page(view)
}

fn runs_of(page: &StartPage) -> Vec<StartRun> {
    page.lines.concat()
}

fn is_a_star(run: &StartRun) -> bool {
    matches!(run.is, StartPart::FaintStar | StartPart::BrightStar)
}

#[test]
fn a_step_changes_two_stars_and_nothing_else() {
    let mut view = empty_view(BUILT_IN, 20);
    let mut before = page(&view);

    for step in 1..=8 {
        let after = next_step(&mut view);

        let (runs_before, runs_after) = (runs_of(&before), runs_of(&after));
        assert_eq!(runs_before.len(), runs_after.len());
        let pairs = runs_before.iter().zip(&runs_after);
        let changed: Vec<_> = pairs.filter(|(one, other)| one != other).collect();
        assert_eq!(changed.len(), 2, "step {step}");
        for (one, other) in changed {
            assert!(is_a_star(one) && is_a_star(other), "step {step}");
            assert_eq!(one.text.len(), other.text.len(), "step {step}");
        }
        before = after;
    }
}

#[test]
fn after_eight_steps_all_is_as_at_first() {
    let mut view = empty_view(BUILT_IN, 20);
    let at_first = page(&view);

    for _ in 1..8 {
        assert_ne!(next_step(&mut view), at_first);
    }
    assert_eq!(next_step(&mut view), at_first);
}

/// Every star is faint for a while and bright for a while.
#[test]
fn each_star_has_its_turn() {
    let mut view = empty_view(BUILT_IN, 20);
    let pages: Vec<StartPage> = (0..8).map(|_| next_step(&mut view)).collect();

    let stars_of = |page: &StartPage| -> Vec<StartPart> {
        let runs = runs_of(page).into_iter();
        runs.filter(is_a_star).map(|run| run.is).collect()
    };
    for star in 0..8 {
        let turns = pages.iter().map(|page| stars_of(page)[star]);
        let bright = turns.filter(|turn| *turn == StartPart::BrightStar);
        assert_eq!(bright.count(), 3, "star {star}");
    }
}

#[test]
fn a_step_asks_the_core_for_nothing_and_ends_nothing() {
    let but_the_stars = |view: &View| Frame {
        start_page: None,
        stars_are: Star::Bright,
        ..view.frame()
    };
    // A sequence that has begun, a line with something in it, and a notice.
    for keys in ["space", ": w", "space d"] {
        let mut view = empty_view(BUILT_IN, 20);
        press(&mut view, keys);
        let (before, begun) = (but_the_stars(&view), view.pending_keys());
        let (first, wait) = (page(&view), view.wait_wanted());

        assert_ne!(next_step(&mut view), first, "{keys}");

        assert_eq!(but_the_stars(&view), before, "{keys}");
        assert_eq!(view.pending_keys(), begun, "{keys}");
        assert_eq!(view.wait_wanted(), wait, "{keys}");
        assert_eq!(view.next_request(), None, "{keys}");
    }
}

#[test]
fn a_step_with_a_block_shown_changes_only_the_turn_of_the_stars() {
    let mut view = view_of_blocks_with_mapping(BUILT_IN, vec![block(1, "one\n")]);
    let before = view.frame();

    view.take(Input::StarsMoveOn);

    let after = view.frame();
    assert_ne!(after.stars_are, before.stars_are);
    let stars_are = before.stars_are;
    assert_eq!(Frame { stars_are, ..after }, before);
}
