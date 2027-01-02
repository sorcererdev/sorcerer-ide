//! Code that an agent offers to show: `enter` on the question or its answer shows it in the code, and nothing else does.

mod support;

use sorcerer_ide_view::buffers::Buffer;

use sorcerer_ide_view::frame::Row;
use sorcerer_ide_view::view::View;
use support::two_buffers::{NOTES, TwoBuffers};
use support::{A_PATH, SYSTEM_CLOCK_PATH, TestCore};

const NOW: &str = "fn now(&self) -> SystemTime {";
const START: &str = "const START_OF_2026: u64 = 1_767_225_600;";

/// What was asked as `old` is done with the answer `so`, and its agent offered `now` and a line of the system clock.
fn answered_with_two_places(old: &str) -> TwoBuffers {
    let mut two = given(old);
    two.core.agent_offers(A_PATH, NOW, "reads the time");
    two.core.agent_offers(SYSTEM_CLOCK_PATH, START, "the start");
    two.core.task_agents.is_done(0, "so");
    two.take_the_answer_of_the_task("so");
    two.press("g g");
    two
}

/// What was asked as `old` is given, and its agent is there.
fn given(old: &str) -> TwoBuffers {
    let core = TestCore::with_version_a();
    core.disk.write(NOTES, old);
    let mut two = TwoBuffers::over(core);
    two.press("space p enter");
    two.core.task_agents.connects(0);
    two
}

fn status(two: &TwoBuffers) -> String {
    two.buffers.view().status().into_owned()
}

/// The file of each block of the code, and the one with the cursor.
fn shown(two: &TwoBuffers) -> (Vec<String>, String) {
    let code = two.view(Buffer::Code);
    let head = code.selections()[0].head().block;
    let here = code.blocks().iter().find(|block| block.number == head);
    let files = code.blocks().iter().map(|block| block.file.clone());
    (files.collect(), here.unwrap().file.clone())
}

#[test]
fn enter_shows_the_places_and_goes_to_the_first() {
    for old in ["- [?] why\n", "- [ ] do it\n"] {
        for keys in ["enter", "j enter"] {
            let mut two = answered_with_two_places(old);
            two.press("g g");
            let (before, _) = shown(&two);

            two.press(keys);

            assert_eq!(two.buffers.shown(), Buffer::Code, "{old} {keys}");
            let (files, here) = shown(&two);
            assert_eq!(files.len(), before.len() + 1, "{old} {keys}: {files:?}");
            assert_eq!(files.last().unwrap(), SYSTEM_CLOCK_PATH);
            assert_eq!(here, A_PATH);
        }
    }
}

/// Its answer says how many places there are, so they are reached from there.
#[test]
fn a_task_with_an_answer_leads_to_its_changes_first() {
    for (keys, last) in [("enter", A_PATH), ("j enter", SYSTEM_CLOCK_PATH)] {
        let mut two = given("- [ ] do it\n");
        let changed = "fn now(&self) -> SystemTime { self.time }";
        two.core.agent_replaces(A_PATH, NOW, changed);
        two.core.agent_offers(SYSTEM_CLOCK_PATH, START, "the start");
        two.core.task_agents.is_done(0, "so");
        two.take_the_answer_of_the_task("so");
        two.press("g g");

        two.press(keys);

        assert_eq!(two.buffers.shown(), Buffer::Code, "{keys}");
        assert_eq!(shown(&two).0.last().unwrap(), last, "{keys}");
    }
}

/// `enter` is there to give it again, and its places go with that. So it tells of none.
#[test]
fn a_task_that_failed_tells_of_no_places_and_is_given_again() {
    let mut two = given("- [ ] do it\n");
    two.core.agent_offers(A_PATH, NOW, "reads the time");
    two.core.task_agents.programs.ends(0);
    let has_failed = |view: &View| {
        let role = view.blocks()[0].role.as_deref().unwrap();
        role.state.as_deref() == Some("failed")
    };
    two.take_until(Buffer::Notes, has_failed);

    let Row::Header { text, .. } = &two.buffers.frame_of(Buffer::Notes).rows[0] else {
        panic!("the first row is a header");
    };
    assert!(text.contains("failed") && !text.contains("place"), "{text}");

    two.press("g g enter");
    assert_eq!(two.core.task_agents.programs.started().len(), 2);
}

/// Each key pressed behind `enter` is for the code that it goes to.
#[test]
fn what_is_pressed_behind_enter_is_for_the_code() {
    let mut two = answered_with_two_places("- [?] why\n");

    two.press_at_once("enter O / / space x escape");
    two.settle();

    let code = two.view(Buffer::Code).blocks();
    assert!(code.iter().any(|block| block.text.contains("// x")));
    assert!(!two.text_of_the_notes().contains("// x"));
}

#[test]
fn it_is_said_how_many_places_are_gone() {
    let mut two = answered_with_two_places("- [?] why\n");
    two.core.agent_takes_out(SYSTEM_CLOCK_PATH, START);

    two.press("enter");

    assert_eq!(shown(&two).1, A_PATH);
    assert_eq!(status(&two), "1 of them is gone");
}

#[test]
fn where_none_is_left_that_is_said() {
    let mut two = answered_with_two_places("- [?] why\n");
    two.core.agent_takes_out(SYSTEM_CLOCK_PATH, START);
    two.core.agent_takes_out(A_PATH, NOW);

    two.press("enter");

    assert_eq!(status(&two), "the places are all gone");
}

#[test]
fn an_answer_with_no_places_leads_nowhere() {
    let core = TestCore::with_version_a();
    core.disk.write(NOTES, "- [?] why\n");
    let mut two = TwoBuffers::over(core);
    two.press("space p enter");
    two.core.task_agents.connects(0);
    two.core.task_agents.is_done(0, "so");
    two.take_the_answer_of_the_task("so");

    two.press("g g enter");
    assert_eq!(status(&two), "it is answered: the answer is below it");
    two.press("j enter");
    assert_eq!(
        status(&two),
        "a text is only for you: space q asks, space t makes a task"
    );
    assert_eq!(two.buffers.shown(), Buffer::Notes);
}
