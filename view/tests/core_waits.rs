//! What a person waits for of the core: nothing is said of it at first, and a star once the window has timed it.

mod support;

use sorcerer_ide::protocol::messages::{
    Answer, Message, Push, Request, WireLineIs, WireVersionLine, WireWhat,
};
use sorcerer_ide_view::buffers::{Buffer, Buffers};
use sorcerer_ide_view::color::colors::NoColors;
use sorcerer_ide_view::core_wait::CoreWait;
use sorcerer_ide_view::frame::Panel;
use sorcerer_ide_view::input::Input;
use sorcerer_ide_view::keys::built_in::default_mapping;
use sorcerer_ide_view::view::View;
use support::by_hand::{answered, change, lasts_long, typed};
use support::found_list::{choices, found_rows, list_read, row_of, said};
use support::versions::{history_of, panel, says, version};
use support::{block, document, press, view_of_blocks_with_mapping};

const BUILT_IN: &str = "name = \"test\"\nparent = \"vim\"\n";
const ONE: &str = "fn one() {\n    1;\n}\n";

fn view_of_one() -> View {
    view_of_blocks_with_mapping(BUILT_IN, vec![block(1, ONE)])
}

/// The one thing that is waited for.
fn the_wait(view: &View) -> CoreWait {
    let waits = view.core_waits();
    assert_eq!(waits.len(), 1, "{waits:?}");
    waits[0]
}

/// What stands in the title from its star on.
fn star_of_the_title(panel: &Panel) -> Option<&str> {
    panel.title_star.map(|star| &panel.title[star..])
}

// --- The answer to a request -----------------------------------------------------------------------

#[test]
fn a_slow_answer_has_the_star_in_the_margin_until_it_comes() {
    let mut view = view_of_one();
    assert_eq!(view.core_waits(), []);
    press(&mut view, "i x");
    // It is not sent yet.
    assert_eq!(view.core_waits(), []);
    view.next_request().expect("the edit is asked for");
    let before = view.frame();
    assert!(!before.star_in_the_margin);

    lasts_long(&mut view);

    let after = view.frame();
    assert!(after.star_in_the_margin);
    assert_eq!(after.status, before.status);
    assert_eq!(after.rows, before.rows);

    view.take(typed(vec![change(1, 0, "x")]));
    assert!(!view.frame().star_in_the_margin);
    assert_eq!(view.core_waits(), []);
}

/// The window can give a wait back that ended in the same moment. The next one is timed from its own beginning.
#[test]
fn a_wait_that_is_over_says_nothing_of_the_next_one() {
    let mut view = view_of_one();
    press(&mut view, "i x y");
    view.next_request().expect("the first edit is asked for");
    let first = the_wait(&view);
    view.take(typed(vec![change(1, 0, "x")]));
    view.next_request().expect("the second edit is asked for");
    let second = the_wait(&view);
    assert_ne!(first, second);

    view.take(Input::CoreWaitedFor(first));
    assert!(!view.frame().star_in_the_margin);
    view.take(Input::CoreWaitedFor(second));
    assert!(view.frame().star_in_the_margin);
}

#[test]
fn a_long_wait_ends_no_keys_that_have_begun() {
    let mut view = view_of_one();
    press(&mut view, "x g");
    view.next_request().expect("the edit is asked for");
    let begun = view.pending_keys();

    lasts_long(&mut view);

    assert_eq!(view.pending_keys(), begun);
    assert_eq!(view.next_request(), None);
}

#[test]
fn nobody_waits_for_a_word_of_the_cursor() {
    let mut view = view_of_one();

    view.next_word_of_the_cursor()
        .expect("the core is told where the cursor is");

    assert_eq!(view.core_waits(), []);
}

// --- Without a document, and without a core --------------------------------------------------------

#[test]
fn a_document_that_is_slow_to_come_is_waited_for() {
    let mut view = View::opening(None, Box::new(NoColors), default_mapping());
    view.take(Input::Resize { rows: 20 });
    lasts_long(&mut view);
    assert!(view.frame().star_in_the_margin);

    view.take(document(vec![block(1, ONE)]));

    assert!(!view.frame().star_in_the_margin);
    assert_eq!(view.core_waits(), []);
}

/// The status row says that the core is gone. A star would say that something is at work.
#[test]
fn a_core_that_is_gone_is_not_waited_for() {
    let mut view = view_of_one();
    press(&mut view, "i x");
    view.next_request().expect("the edit is asked for");
    let first = the_wait(&view);
    lasts_long(&mut view);

    view.take(Input::LinkClosed);
    assert_eq!(view.core_waits(), []);
    let frame = view.frame();
    assert!(!frame.star_in_the_margin && !frame.has_a_star_in_sight());

    view.take(Input::LinkOpened);
    assert_ne!(the_wait(&view), first);
    assert!(!view.frame().star_in_the_margin);
}

#[test]
fn notes_that_nobody_has_opened_are_not_waited_for() {
    let mut code = View::opening(None, Box::new(NoColors), default_mapping());
    code.take(document(vec![block(1, ONE)]));
    let mut buffers = Buffers::of(code);
    buffers.take_in_the_notes(View::opening_the_notes(
        Box::new(NoColors),
        default_mapping(),
    ));
    assert_eq!(buffers.core_waits(), []);

    press_in(&mut buffers, "space p");

    let waits = buffers.core_waits();
    assert!(
        matches!(waits[..], [(Buffer::Notes, CoreWait::Answer { .. })]),
        "{waits:?}"
    );
}

fn press_in(buffers: &mut Buffers, keys: &str) {
    for spelling in keys.split(' ') {
        buffers.take(support::keys::key_input(spelling));
    }
}

// --- The versions of a definition ------------------------------------------------------------------

#[test]
fn slow_versions_have_the_star_behind_the_title_and_none_in_the_margin() {
    let mut view = view_of_one();
    press(&mut view, "space h");
    assert_eq!(panel(&view).title, "history");
    view.next_request().expect("the versions are asked for");

    lasts_long(&mut view);

    let shown = panel(&view);
    assert_eq!(shown.title, "history  ✦");
    assert_eq!(star_of_the_title(&shown), Some("✦"));
    assert!(!view.frame().star_in_the_margin);

    view.take(says(history_of(vec![version(1)])));
    let shown = panel(&view);
    assert_eq!(shown.title, "history of one in a.rs: 1 version");
    assert_eq!(shown.title_star, None);
}

/// The panel waits from the key on, also while another answer is awaited before its question goes out.
#[test]
fn versions_wait_behind_another_answer_too() {
    let mut view = view_of_one();
    press(&mut view, "x");
    view.next_request().expect("the edit is asked for");
    press(&mut view, "space h");
    view.take(typed(vec![support::by_hand::replacing(1, (0, 1), "")]));
    let wait = the_wait(&view);
    assert!(matches!(wait, CoreWait::Versions { .. }), "{wait:?}");

    view.next_request().expect("the versions are asked for");

    assert_eq!(the_wait(&view), wait);
}

#[test]
fn versions_read_again_keep_their_title_and_have_the_star_in_a_narrow_window_too() {
    let mut view = view_of_one();
    press(&mut view, "space h");
    view.next_request();
    view.take(says(history_of(vec![version(1)])));
    press(&mut view, "g r");
    let title = panel(&view).title;
    assert_eq!(title, "history of one in a.rs: 1 version");

    lasts_long(&mut view);

    assert_eq!(panel(&view).title, format!("{title}  ✦"));
    view.take(Input::Width { columns: 20 });
    let shown = panel(&view);
    assert_eq!(star_of_the_title(&shown), Some("✦"));
    assert!(shown.title.chars().count() <= 20, "{}", shown.title);
    assert_eq!(shown.rows.len(), 1);
}

#[test]
fn slow_lines_have_a_row_with_the_star_below_their_version() {
    let mut view = view_of_one();
    press(&mut view, "space h");
    view.next_request();
    view.take(says(history_of(vec![version(1), version(2)])));
    press(&mut view, "tab");
    view.next_request().expect("the lines are asked for");
    assert_eq!(panel(&view).rows.len(), 2);

    lasts_long(&mut view);

    let shown = panel(&view);
    assert_eq!(shown.rows.len(), 3);
    assert_eq!(shown.rows[1].text, "      ✦");
    assert_eq!(shown.rows[1].star, Some(6));
    assert_eq!(shown.title_star, None);
    assert_eq!(shown.cursor, Some(0));

    view.take(answered(Answer::VersionLines {
        lines: vec![WireVersionLine {
            is: WireLineIs::New,
            text: "fn one() {}".to_string(),
        }],
        more: 0,
    }));
    let shown = panel(&view);
    assert_eq!(shown.rows.len(), 3);
    assert_eq!(shown.rows[1].text, "    + fn one() {}");
    assert_eq!(shown.rows[1].star, None);
}

#[test]
fn the_versions_of_a_closed_panel_are_not_those_that_the_next_one_waits_for() {
    let mut view = view_of_one();
    press(&mut view, "space h");
    view.next_request();
    let first = the_wait(&view);
    press(&mut view, "q");

    press(&mut view, "space h");
    assert_ne!(the_wait(&view), first);
    view.take(Input::CoreWaitedFor(first));

    assert_eq!(panel(&view).title, "history");
}

/// One request is in flight at a time, so what is typed waits for the versions that nobody reads any more.
#[test]
fn typing_behind_a_closed_panel_waits_for_its_answer() {
    let mut view = view_of_one();
    press(&mut view, "space h");
    view.next_request().expect("the versions are asked for");
    press(&mut view, "q i x");
    assert_eq!(view.next_request(), None);
    let wait = the_wait(&view);
    assert!(matches!(wait, CoreWait::Answer { .. }), "{wait:?}");

    lasts_long(&mut view);
    assert!(view.frame().star_in_the_margin);

    view.take(says(history_of(vec![version(1)])));
    view.next_request().expect("the edit is asked for");
    assert_ne!(the_wait(&view), wait);
    assert!(!view.frame().star_in_the_margin);
}

// --- The first reading of the repository -----------------------------------------------------------

/// A view whose list has the rows that were found before the whole repository was read.
fn view_that_finds_while_it_is_read() -> View {
    let mut view = view_of_one();
    press(&mut view, "space a n");
    while let Some(request) = view.next_request() {
        view.take(match request {
            Request::Find { .. } => found_rows(vec![row_of("now")], false),
            _ => answered(Answer::Looking),
        });
    }
    view
}

#[test]
fn a_repository_that_is_read_long_is_said_below_the_rows() {
    let mut view = view_that_finds_while_it_is_read();
    assert_eq!(said(&view), None);
    assert!(matches!(the_wait(&view), CoreWait::Repository { .. }));

    lasts_long(&mut view);

    assert_eq!(said(&view).as_deref(), Some("✦ reading the repository"));
    let star = choices(&view).rows.last().and_then(|row| row.star);
    assert_eq!(star, Some(0));
    assert!(view.frame().has_a_star_in_sight());
}

/// What is typed is another question, and the reading that is waited for is the same.
#[test]
fn typing_does_not_begin_that_wait_again() {
    let mut view = view_that_finds_while_it_is_read();
    let wait = the_wait(&view);
    press(&mut view, "o");
    view.next_request().expect("the core is asked for `no`");
    view.take(found_rows(Vec::new(), false));
    assert_eq!(the_wait(&view), wait);

    lasts_long(&mut view);
    view.take(list_read(WireWhat::Definitions));
    view.next_request().expect("the core is asked again");
    view.take(found_rows(vec![row_of("now")], true));

    assert_eq!(said(&view), None);
    assert_eq!(view.core_waits(), []);
}

/// Another core reads the repository anew, and has its own 250 ms for it.
#[test]
fn another_core_has_its_own_time_to_read_the_repository() {
    let mut view = view_that_finds_while_it_is_read();
    let wait = the_wait(&view);
    lasts_long(&mut view);
    view.take(Input::LinkClosed);

    view.take(Input::LinkOpened);
    view.take(document(vec![block(1, ONE)]));

    assert_eq!(said(&view), None);
    assert_ne!(the_wait(&view), wait);
}

/// What an agent is at work on has nothing to do with what the core is asked.
#[test]
fn an_agent_at_work_is_no_wait() {
    let mut view = view_of_one();
    view.take(Input::FromCore(Message::Push(Push::Tasks {
        working: 1,
        tasks: Vec::new(),
    })));

    assert_eq!(view.core_waits(), []);
    assert!(!view.frame().star_in_the_margin);
}
