//! Typing, and what passes between the window and the core: the reply to a key in the next frame, the
//! changes of others, a core that is late or gone, and the threads that read and write. Each test settles
//! a view on a core served in memory, and then makes the window over it.
#![cfg(target_os = "macos")]

mod support;

use std::future::Future;
use std::pin::pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::task::{self, Poll, Wake};
use std::time::Duration;

use gpui::{ClipboardItem, InputEvent, Keystroke, TestAppContext, px, size};
use sorcerer_ide_view::color::colors::{Colors, Span};
use sorcerer_ide_view::frame::CursorShape;
use sorcerer_ide_view::keys::built_in::default_mapping;
use sorcerer_ide_view::link::asked_on_a_thread::AskedOnAThread;
use sorcerer_ide_view::link::core_link::CoreLink;
use sorcerer_ide_view::link::in_process_core_link::InProcessCoreLink;
use sorcerer_ide_view::link::reading::{FromTheLink, Reading, read_for_ever, read_with_pauses};
use sorcerer_ide_view::sorcerer_ide::protocol::messages::{LinkError, Request};
use sorcerer_ide_view::sorcerer_ide::workspace::{Author, SessionNumber};
use sorcerer_ide_view::view::View;
use sorcerer_ide_window::messages::{Arrivals, Come, tell_the_window};
use sorcerer_ide_window::shaped_rows::LINE_HEIGHT;
use sorcerer_ide_window::start::view_with_the_mapping;
use support::{
    A_PATH, Answers, J_K, Settled, TestCore, TestLink, WAIT, all_rows_painted, cursor_painted,
    key_down, last_painted, row_painted, text_of, text_of_the_last_row, window_of_20_rows,
    window_on, window_over,
};

/// The status row while the core is gone.
const GONE: &str = "the core is not answering; trying again";

// --- Typing, and what the core tells ---------------------------------------------------------------

/// The frame painted next after a key already holds what the key typed.
#[gpui::test]
fn a_key_is_in_the_next_frame(cx: &mut TestAppContext) {
    let core = TestCore::holding("one\n");
    let (window, cx) = window_of_20_rows(core.settled_view(A_PATH), cx);

    let painted = cx.update(|system, cx| {
        for keystroke in ["i", "x"] {
            system.dispatch_keystroke(Keystroke::parse(keystroke).unwrap(), cx);
        }
        system.draw(cx).clear(cx);
        window.read(cx).painted().cloned().unwrap()
    });

    assert_eq!(text_of(&painted.rows[1]), "xone");
}

#[gpui::test]
fn every_key_typed_is_shown_and_sent_once(cx: &mut TestAppContext) {
    let core = TestCore::holding("one\n");
    let settled = core.settled_view(A_PATH);
    let link = Arc::clone(&settled.link);
    let (window, cx) = window_of_20_rows(settled, cx);

    cx.simulate_keystrokes("i a j k space");

    assert_eq!(row_painted(1, &window, cx), "ajk one");
    assert_eq!(link.texts_typed(), ["a", "j", "k", " "]);
}

/// The keys of a sequence come to the view as keys, and never as text of the input method.
#[gpui::test]
fn a_sequence_bound_where_a_person_types_works(cx: &mut TestAppContext) {
    let core = TestCore::holding("one\n");
    let view = view_with_the_mapping(Some(A_PATH.to_string()), Some(Ok(J_K.to_string())));
    let (window, cx) = window_of_20_rows(core.settled(view), cx);

    cx.simulate_keystrokes("i a j k");

    assert_eq!(row_painted(1, &window, cx), "aone");
    let cursor = cursor_painted(&window, cx);
    assert_eq!((cursor.shape, cursor.x), (CursorShape::Block, px(0.)));
}

#[gpui::test]
fn an_agent_s_change_is_painted_with_no_key(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let settled = core.settled_view(A_PATH);
    let link = Arc::clone(&settled.link);
    let (window, cx) = window_over(settled, cx);
    cx.simulate_resize(size(px(800.), LINE_HEIGHT * 60.));

    core.change_now(Author::Session(SessionNumber::FIRST), "by an agent");
    link.bring_a_message();
    cx.run_until_parked();

    assert!(all_rows_painted(&window, cx).contains("// by an agent"));
}

/// With a core that does not answer, the key returns and the window paints what it has. The reply is
/// shown when it comes, with no key pressed.
#[gpui::test]
fn a_late_reply_does_not_hold_the_window(cx: &mut TestAppContext) {
    let core = TestCore::holding("one\n");
    let settled = core.settled_view(A_PATH);
    let link = Arc::clone(&settled.link);
    let (window, cx) = window_of_20_rows(settled, cx);
    link.answers(Answers::WhenBrought);

    cx.simulate_keystrokes("i x y");
    assert_eq!(row_painted(1, &window, cx), "one");
    assert_eq!(link.texts_typed(), ["x"], "the `y` waits in the view");

    link.bring_the_reply();
    cx.run_until_parked();
    assert_eq!(row_painted(1, &window, cx), "xone");
    assert_eq!(link.texts_typed(), ["x", "y"]);

    link.bring_the_reply();
    cx.run_until_parked();
    assert_eq!(row_painted(1, &window, cx), "xyone");
}

#[gpui::test]
fn the_clipboard_is_pasted(cx: &mut TestAppContext) {
    let core = TestCore::holding("one\n");
    let (window, cx) = window_of_20_rows(core.settled_view(A_PATH), cx);
    cx.write_to_clipboard(ClipboardItem::new_string("x\n".to_string()));

    cx.simulate_keystrokes("p");

    assert_eq!(row_painted(1, &window, cx), "one");
    assert_eq!(row_painted(2, &window, cx), "x");
}

/// A clipboard that is empty, or holds a picture, is answered too, or every later key would wait.
#[gpui::test]
fn a_clipboard_with_no_text_holds_nothing_up(cx: &mut TestAppContext) {
    let core = TestCore::holding("one\n");
    let (window, cx) = window_of_20_rows(core.settled_view(A_PATH), cx);

    cx.simulate_keystrokes("p cmd-v i x");

    assert_eq!(row_painted(1, &window, cx), "xone");
}

/// The document is read again 250 ms after the first change that leaves it in doubt whether the text is
/// saved, although others follow in the meantime.
#[gpui::test]
fn a_moment_is_not_begun_again_by_each_push(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    core.change_now(Author::Person, "unsaved from the start");
    let settled = core.settled_view(A_PATH);
    let link = Arc::clone(&settled.link);
    let (_window, cx) = window_over(settled, cx);

    for (comment, readings_after_100_ms) in [("a", 0), ("b", 0), ("c", 1)] {
        core.change_now(Author::Person, comment);
        link.bring_a_message();
        cx.run_until_parked();
        cx.executor().advance_clock(Duration::from_millis(100));
        cx.run_until_parked();
        assert_eq!(link.readings(), readings_after_100_ms, "after `{comment}`");
    }
}

/// The menu of keys comes 250 ms after the `g`, although somebody else changes the text in the meantime.
#[gpui::test]
fn a_push_does_not_begin_the_wait_again(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let settled = core.settled_view(A_PATH);
    let link = Arc::clone(&settled.link);
    let (window, cx) = window_of_20_rows(settled, cx);

    cx.simulate_keystrokes("g");
    cx.executor().advance_clock(Duration::from_millis(200));
    core.change_now(Author::Person, "of another person");
    link.bring_a_message();
    cx.run_until_parked();
    assert_eq!(last_painted(&window, cx).frame.keys, None);

    cx.executor().advance_clock(Duration::from_millis(50));
    cx.run_until_parked();
    let menu = last_painted(&window, cx).frame.keys;
    assert_eq!(menu.expect("the menu is shown").len(), 1);
}

#[gpui::test]
fn another_link_takes_the_place_of_a_closed_one(cx: &mut TestAppContext) {
    let core = TestCore::holding("one\n");
    let settled = core.settled_view(A_PATH);
    let first = Arc::clone(&settled.link);
    let (window, cx) = window_of_20_rows(settled, cx);

    first.tell(FromTheLink::Closed);
    cx.run_until_parked();
    assert_eq!(text_of_the_last_row(&last_painted(&window, cx)), GONE);
    cx.simulate_keystrokes("x");
    assert_eq!(row_painted(1, &window, cx), "one");

    let watching = InProcessCoreLink::watching(&core.core, "main").unwrap();
    let second = Arc::new(TestLink::of(watching, first.messages.clone()));
    second.tell(FromTheLink::TryingAgain);
    second.tell(FromTheLink::Opened(second.clone()));
    second.bring_the_reply();
    cx.run_until_parked();
    cx.simulate_keystrokes("i y");

    assert_eq!(row_painted(1, &window, cx), "yone");
    assert_eq!(
        text_of_the_last_row(&last_painted(&window, cx)),
        "main  1 block"
    );
    assert_eq!(second.texts_typed(), ["y"]);
    assert_eq!(second.edits_before_the_word_of_the_cursor(), Some(0));
    assert!(first.texts_typed().is_empty());
}

/// The request is lost, and the reading tells of the close right after.
#[gpui::test]
fn a_request_that_fails_is_no_fault(cx: &mut TestAppContext) {
    let core = TestCore::holding("one\n");
    let settled = core.settled_view(A_PATH);
    let link = Arc::clone(&settled.link);
    let (window, cx) = window_of_20_rows(settled, cx);
    link.answers(Answers::Never);

    cx.simulate_keystrokes("i x");
    assert_eq!(row_painted(1, &window, cx), "one");
    link.tell(FromTheLink::Closed);
    cx.run_until_parked();

    assert!(text_of_the_last_row(&last_painted(&window, cx)).starts_with(GONE));
}

/// The thread reads the core itself here. It ends with the window, although the core has nothing to say: it is
/// silent, and the window closes the link as it goes.
#[gpui::test]
fn the_reading_ends_once_the_window_is_closed(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let core = TestCore::with_version_a();
    let Settled { view, link, .. } = core.settled_view(A_PATH);
    let (messages, for_the_window) = async_channel::unbounded();
    let (has_ended, reading_ends) = std::sync::mpsc::channel();
    let read = Arc::clone(&link);
    std::thread::spawn(move || {
        let never = || Err(LinkError::NoCore);
        read_for_ever(read, never, Duration::ZERO, tell_the_window(messages));
        has_ended.send(()).unwrap();
    });
    let settled = Settled {
        view,
        link,
        messages: for_the_window,
    };
    let (window, cx) = window_over(settled, cx);

    drop(window);
    cx.simulate_keystrokes(": q enter");
    cx.run_until_parked();

    assert_eq!(reading_ends.recv_timeout(WAIT), Ok(()));
}

/// The thread that writes cannot write the `x`. It closes the link, so the reading tells of that and
/// connects again, and the window says that the `x` is in doubt.
#[gpui::test]
fn a_request_that_cannot_be_written_ends_the_connection(cx: &mut TestAppContext) {
    let core = TestCore::holding("one\n");
    let Settled {
        view,
        link,
        messages,
    } = core.settled_view(A_PATH);
    link.answers(Answers::Never);
    let told_by = link.messages.clone();
    let asked: Arc<dyn CoreLink> = Arc::new(AskedOnAThread::over(link));
    let (window, cx) = window_on(view, Arc::clone(&asked), messages, cx);
    cx.simulate_resize(size(px(800.), LINE_HEIGHT * 20.));

    cx.simulate_keystrokes("i x");
    let connect = || -> Result<Arc<dyn CoreLink>, LinkError> {
        let watching = InProcessCoreLink::watching(&core.core, "main")?;
        Ok(Arc::new(TestLink::of(watching, told_by.clone())))
    };
    read_with_pauses(
        asked,
        connect,
        || {},
        |told| {
            let is_the_document = matches!(told, FromTheLink::Message(_));
            told_by.try_send(told).unwrap();
            if is_the_document {
                Reading::Ends
            } else {
                Reading::GoesOn
            }
        },
    );
    cx.run_until_parked();

    assert_eq!(
        text_of_the_last_row(&last_painted(&window, cx)),
        "main  1 block. Look at the last thing you typed"
    );
    cx.simulate_keystrokes("y");
    assert_eq!(row_painted(1, &window, cx), "yone");
}

/// 60 changes of an agent came before the reply, each with what is to review after it, and the view takes 1 ms or
/// more for each change. The key returns
/// after 4 ms of them. The window's task then takes the others, some at a time, with the event loop's turn
/// in between.
#[gpui::test]
fn many_messages_do_not_hold_the_window(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let clock = cx.dispatcher.scheduler().clock();
    let colors = SlowColors(move || clock.advance(Duration::from_millis(1)));
    let view = View::opening(
        Some(A_PATH.to_string()),
        Box::new(colors),
        default_mapping(),
    );
    let settled = core.settled(view);
    let link = Arc::clone(&settled.link);
    let (window, cx) = window_over(settled, cx);
    cx.simulate_resize(size(px(800.), LINE_HEIGHT * 60.));
    cx.simulate_keystrokes("i");
    for number in 1..=60 {
        core.change_now(
            Author::Session(SessionNumber::FIRST),
            &format!("change {number}"),
        );
    }

    let event = key_down("alt-space->\u{a0}").to_platform_input();
    cx.update(|window, cx| window.dispatch_event(event, cx));
    let left_by_the_key = link.messages.len();
    assert!((1..121).contains(&left_by_the_key), "{left_by_the_key}");
    cx.run_until_parked();
    let left_by_a_turn = link.messages.len();
    assert!(
        (1..left_by_the_key).contains(&left_by_a_turn),
        "{left_by_a_turn}"
    );

    for _ in 0..200 {
        cx.executor().advance_clock(Duration::from_millis(1));
        cx.run_until_parked();
    }
    assert!(link.messages.is_empty());
    assert!(all_rows_painted(&window, cx).contains("// change 60"));
    assert_eq!(row_painted(1, &window, cx).chars().next(), Some(' '));
    assert_eq!(
        link.readings(),
        0,
        "a change out of its order is asked for again"
    );
}

/// GPUI refuses a change while another is being made. What came then is heard after it, and so is all that
/// comes later.
#[gpui::test]
fn a_change_refused_once_loses_no_message(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let settled = core.settled_view(A_PATH);
    let link = Arc::clone(&settled.link);
    let (window, cx) = window_over(settled, cx);
    cx.simulate_resize(size(px(800.), LINE_HEIGHT * 60.));
    let executor = cx.executor();

    for comment in ["the first", "the second"] {
        core.change_now(Author::Session(SessionNumber::FIRST), comment);
        link.bring_the_next_change();
        cx.update(|_, _| executor.run_until_parked());
        assert!(!all_rows_painted(&window, cx).contains(comment));
        cx.executor().advance_clock(Duration::from_millis(10));
        cx.run_until_parked();
        assert!(all_rows_painted(&window, cx).contains(comment));
    }
}

/// The same for the moment that the view waits for before it reads the document again.
#[gpui::test]
fn a_moment_that_ends_during_a_change_is_not_lost(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    core.change_now(Author::Person, "unsaved from the start");
    let settled = core.settled_view(A_PATH);
    let link = Arc::clone(&settled.link);
    let (_window, cx) = window_over(settled, cx);
    core.change_now(Author::Person, "a");
    link.bring_a_message();
    cx.run_until_parked();
    let executor = cx.executor();

    cx.update(|_, _| {
        executor.advance_clock(Duration::from_millis(250));
        executor.run_until_parked();
    });
    assert_eq!(link.readings(), 0);
    cx.executor().advance_clock(Duration::from_millis(10));
    cx.run_until_parked();

    assert_eq!(link.readings(), 1);
}

/// While the wait for the echo lasts a message wakes that and not the listening task. After it the task is
/// woken, to wait for the next one.
#[test]
fn a_message_wakes_the_one_that_waited_last() {
    let (messages, arrived) = async_channel::unbounded();
    let arrivals = Arrivals::of(arrived);
    let (listener, echo) = (Arc::<Wakes>::default(), Arc::<Wakes>::default());
    let (for_the_listener, for_the_echo) = (listener.clone().into(), echo.clone().into());
    let mut listener_polled = task::Context::from_waker(&for_the_listener);
    let mut echo_polled = task::Context::from_waker(&for_the_echo);

    let mut listening = pin!(arrivals.wait());
    assert!(listening.as_mut().poll(&mut listener_polled).is_pending());
    let mut waiting = pin!(arrivals.wait_before_the_listener());
    assert!(waiting.as_mut().poll(&mut echo_polled).is_pending());
    messages.try_send(FromTheLink::TryingAgain).unwrap();
    assert_eq!((listener.so_far(), echo.so_far()), (0, 1));
    assert!(waiting.as_mut().poll(&mut echo_polled).is_ready());
    assert!(arrivals.take().is_some());

    arrivals.wake_the_listener();
    assert_eq!(listener.so_far(), 1);
    assert!(listening.as_mut().poll(&mut listener_polled).is_pending());
    messages.try_send(FromTheLink::TryingAgain).unwrap();
    assert_eq!((listener.so_far(), echo.so_far()), (2, 1));
    assert!(listening.as_mut().poll(&mut listener_polled).is_ready());
}

/// The wait for the echo can end with a message there that it has no time for. The other one then finds it,
/// before those that came later, and the end only after them all.
#[test]
fn a_message_that_was_waited_for_and_not_taken_is_still_there() {
    let (messages, arrived) = async_channel::unbounded();
    let arrivals = Arrivals::of(arrived);
    let mut polled = task::Context::from_waker(task::Waker::noop());
    messages.try_send(FromTheLink::Closed).unwrap();
    messages.try_send(FromTheLink::TryingAgain).unwrap();
    drop(messages);

    let mut waited = || {
        let first = pin!(arrivals.wait_before_the_listener()).poll(&mut polled);
        let second = pin!(arrivals.wait()).poll(&mut polled);
        assert_eq!(first, second);
        first
    };

    assert_eq!(waited(), Poll::Ready(Come::AMessage));
    assert!(matches!(arrivals.take(), Some(FromTheLink::Closed)));
    assert_eq!(waited(), Poll::Ready(Come::AMessage));
    assert!(matches!(arrivals.take(), Some(FromTheLink::TryingAgain)));
    assert_eq!(waited(), Poll::Ready(Come::TheEnd));
}

/// The window went while a link was on its way to it. The threads that hold the link end with it.
#[test]
fn a_link_that_the_window_never_took_is_closed() {
    let core = TestCore::with_version_a();
    let link: Arc<dyn CoreLink> =
        Arc::new(InProcessCoreLink::watching(&core.core, "main").unwrap());
    let (messages, arrived) = async_channel::unbounded();
    let arrivals = Arrivals::of(arrived);
    let opened = FromTheLink::Opened(Arc::clone(&link));
    messages.try_send(opened).unwrap();

    drop(arrivals);

    assert!(messages.is_closed());
    let document = Request::DocumentText {
        document: "main".to_string(),
    };
    assert_eq!(link.ask(&document), Err(LinkError::NoCore));
}

// --- What a test measures with ---------------------------------------------------------------------

/// Colors a text plain, and does what it holds each time: a test moves its clock there, so that taking a
/// change takes time.
struct SlowColors<Passes>(Passes);

impl<Passes: Fn() + Send> Colors for SlowColors<Passes> {
    fn color(&self, _file: &str, _text: &str) -> Vec<Span> {
        (self.0)();
        Vec::new()
    }
}

/// How often a task was woken.
#[derive(Default)]
struct Wakes(AtomicUsize);

impl Wakes {
    fn so_far(&self) -> usize {
        self.0.load(Ordering::SeqCst)
    }
}

impl Wake for Wakes {
    fn wake(self: Arc<Self>) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
}
