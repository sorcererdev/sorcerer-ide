//! Code that an agent offers to show: `enter` on the question or its answer shows it in the code, and nothing else does.

mod support;

use sorcerer_ide_view::buffers::Buffer;
use support::two_buffers::{NOTES, TwoBuffers};
use support::{A_PATH, SYSTEM_CLOCK_PATH, TestCore};

const NOW: &str = "fn now(&self) -> SystemTime {";
const START: &str = "const START_OF_2026: u64 = 1_767_225_600;";

/// What was asked as `old` is done with the answer `so`, and its agent offered `now` and a line of the system clock.
fn answered_with_two_places(old: &str) -> TwoBuffers {
    let core = TestCore::with_version_a();
    core.disk.write(NOTES, old);
    let mut two = TwoBuffers::over(core);
    two.press("space p enter");
    two.core.task_agents.connects(0);
    two.core.agent_offers(A_PATH, NOW, "reads the time");
    two.core.agent_offers(SYSTEM_CLOCK_PATH, START, "the start");
    two.core.task_agents.is_done(0, "so");
    two.take_the_answer_of_the_task("so");
    two.press("g g");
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
