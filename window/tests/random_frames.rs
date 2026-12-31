//! The same random steps in a window that moves and in a still one. The movement changes where things are drawn on the
//! way and nothing else: every frame has the same rows, colors and cursor, and at rest the paintings are the same.
#![cfg(target_os = "macos")]

mod support;

use std::sync::Arc;
use std::time::Duration;

use gpui::{Entity, ScrollDelta, ScrollEvent, TestAppContext, VisualTestContext, point, px, size};
use sorcerer_ide_view::sorcerer_ide::workspace::{Author, SessionNumber};
use sorcerer_ide_window::document_window::DocumentWindow;
use sorcerer_ide_window::frame_element::Painted;
use sorcerer_ide_window::shaped_rows::LINE_HEIGHT;
use support::{
    A_PATH, Chance, TestCore, TestLink, click, frames_until_it_rests, last_painted,
    moving_window_of_20_rows, next_frame, on_row, window_of_20_rows,
};

const SEEDS: u64 = 6;
const STEPS: usize = 40;

const KEYS_THAT_CHANGE_NO_TEXT: [&str; 33] = [
    "j",
    "k",
    "5 j",
    "7 k",
    "ctrl-d",
    "ctrl-d",
    "ctrl-u",
    "ctrl-u",
    "g g",
    "shift-g",
    "2 0 shift-g",
    "1 2 0 shift-g",
    "w",
    "v",
    "escape",
    "escape",
    "enter",
    "n",
    "shift-n",
    "/ t i",
    "/ 9 escape",
    "/ 1 enter",
    "space ?",
    "space r",
    "q",
    "space s s",
    "space s s 7 enter",
    // The first opens the tree, or closes it where it is open.
    "space e",
    "space e",
    "space h",
    "space h tab ctrl-d q",
    "l l l",
    "space e ctrl-d q",
];

const EDITS: [&str; 7] = [
    "o",
    "i x y escape",
    "shift-o z escape",
    "d d",
    "3 d d",
    "p",
    "u",
];

/// Who changes the text beside the person who scrolls.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WhoEdits {
    ThePerson,
    AnAgent,
}

#[derive(Clone, Copy, Debug)]
enum Step {
    Keys(&'static str),
    /// So many rows down.
    Wheel(f32),
    /// On a row, so many pixels from where the text begins. At rest, as else the two windows have other lines there.
    ClickAtRest(usize, f32),
    AnAgentsChange,
    /// The window is so many rows high and about so many columns wide, in which the lines can wrap.
    Resize(usize, usize),
}

impl Step {
    fn by_chance(chance: &mut Chance, who_edits: WhoEdits) -> Step {
        match (chance.below(12), who_edits) {
            (0..=5, _) => Step::Keys(chance.one_of(&KEYS_THAT_CHANGE_NO_TEXT)),
            (6 | 7, _) => Step::Wheel(chance.below(50) as f32 - 25.),
            (8, _) => Step::ClickAtRest(chance.below(20), chance.below(200) as f32),
            (9, _) => Step::Resize(3 + chance.below(30), 5 + chance.below(95)),
            (_, WhoEdits::ThePerson) => Step::Keys(chance.one_of(&EDITS)),
            (_, WhoEdits::AnAgent) => Step::AnAgentsChange,
        }
    }

    /// Whether the person moves the window with it. Nothing else slides the text.
    fn can_slide_the_text(self) -> bool {
        !matches!(self, Step::AnAgentsChange | Step::Resize(..))
    }
}

/// A window with a core of its own.
struct TestWindow<'a> {
    core: TestCore,
    link: Arc<TestLink>,
    window: Entity<DocumentWindow>,
    cx: &'a mut VisualTestContext,
}

impl TestWindow<'_> {
    fn moving(core: TestCore, cx: &mut TestAppContext) -> TestWindow<'_> {
        let settled = core.settled_view(A_PATH);
        let link = Arc::clone(&settled.link);
        let (window, cx) = moving_window_of_20_rows(settled, cx);
        TestWindow {
            core,
            link,
            window,
            cx,
        }
    }

    fn still(core: TestCore, cx: &mut TestAppContext) -> TestWindow<'_> {
        let settled = core.settled_view(A_PATH);
        let link = Arc::clone(&settled.link);
        let (window, cx) = window_of_20_rows(settled, cx);
        TestWindow {
            core,
            link,
            window,
            cx,
        }
    }

    fn take(&mut self, step: Step) {
        match step {
            Step::Keys(keys) => self.cx.simulate_keystrokes(keys),
            Step::Wheel(rows) => self.cx.simulate_event(ScrollEvent {
                position: on_row(1, px(1.)),
                delta: ScrollDelta::Pixels(point(px(0.), -LINE_HEIGHT * rows)),
                ..ScrollEvent::default()
            }),
            Step::ClickAtRest(row, x) => {
                frames_until_it_rests(self.cx);
                click(self.cx, on_row(row, px(x)));
            }
            Step::AnAgentsChange => {
                let agent = Author::Session(SessionNumber::FIRST);
                self.core
                    .change_now(agent, "one line\n        // and another");
                self.link.bring_the_next_change();
            }
            Step::Resize(rows, columns) => {
                let width = px(8. * columns as f32);
                self.cx
                    .simulate_resize(size(width, LINE_HEIGHT * rows as f32));
            }
        }
        self.cx.run_until_parked();
    }

    fn painted(&mut self) -> Painted {
        last_painted(&self.window, self.cx)
    }
}

/// `painted` without what the movement adds to it.
fn without_the_movement(painted: &Painted) -> Painted {
    Painted {
        cursor_corners: None,
        text_away: px(0.),
        rows_beside: Vec::new(),
        ..painted.clone()
    }
}

/// Plays the steps of each seed, with frames that come early and late in between.
fn play(on: &mut TestAppContext, off: &mut TestAppContext, who_edits: WhoEdits) {
    let core = || match who_edits {
        WhoEdits::ThePerson => TestCore::holding(&lines_of_comment(200)),
        WhoEdits::AnAgent => TestCore::with_version_a(),
    };
    let mut paints_while_it_slides = 0;
    for seed in 0..SEEDS {
        let mut chance = Chance(seed);
        let mut moving = TestWindow::moving(core(), on);
        let mut still = TestWindow::still(core(), off);
        let mut story = Vec::new();
        for _ in 0..STEPS {
            let step = Step::by_chance(&mut chance, who_edits);
            story.push(step);
            let before = moving.painted();
            moving.take(step);
            still.take(step);

            let now = moving.painted();
            let told = format!("seed {seed}: {story:?}");
            assert_eq!(without_the_movement(&now), still.painted(), "{told}");
            if !step.can_slide_the_text() {
                assert!(now.text_away.abs() <= before.text_away.abs(), "{told}");
            }
            if now.frame.panel.is_some() {
                assert_eq!((now.text_away, now.rows_beside.len()), (px(0.), 0));
            }
            paints_while_it_slides += usize::from(now.text_away != px(0.));

            let_some_frames_come(&mut chance, &mut moving);
            if chance.is_one_in(4) {
                assert_the_same_at_rest(&mut moving, &mut still, &told);
            }
        }
    }
    assert!(paints_while_it_slides > 20, "{paints_while_it_slides}");
}

/// Up to 19 frames, each up to 20 ms after the one before.
fn let_some_frames_come(chance: &mut Chance, moving: &mut TestWindow) {
    for _ in 0..chance.below(20) {
        let elapsed = Duration::from_micros(chance.below(20_000) as u64);
        next_frame(elapsed, moving.cx);
    }
}

fn assert_the_same_at_rest(moving: &mut TestWindow, still: &mut TestWindow, told: &str) {
    frames_until_it_rests(moving.cx);
    // The wait for the menu goes by the same clock, so its time can be over in both.
    still.cx.run_until_parked();
    assert_eq!(moving.painted(), still.painted(), "at rest, {told}");
    assert!(!next_frame(Duration::from_millis(1), moving.cx), "{told}");
}

fn lines_of_comment(count: usize) -> String {
    (1..=count)
        .map(|line| format!("// line {line} time\n"))
        .collect()
}

#[gpui::test]
fn the_movement_changes_no_frame_while_a_person_edits(
    on: &mut TestAppContext,
    off: &mut TestAppContext,
) {
    play(on, off, WhoEdits::ThePerson);
}

#[gpui::test]
fn the_movement_changes_no_frame_while_an_agent_edits(
    on: &mut TestAppContext,
    off: &mut TestAppContext,
) {
    play(on, off, WhoEdits::AnAgent);
}
