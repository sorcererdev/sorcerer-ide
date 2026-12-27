#![cfg(target_os = "macos")]
//! What passes between the window and the core: the thread that reads the link, what it tells the window,
//! what the window asks, and the short wait for the reply to what was just typed.

use std::cell::RefCell;
use std::future::{Future, poll_fn};
use std::pin::Pin;
use std::rc::Rc;
use std::sync::Arc;
use std::task::{Context as Polled, Poll, Waker};
use std::time::Duration;

use async_channel::{Receiver, Sender};
use gpui::{Context, Task, Window};
use sorcerer_ide_view::input::Input;
use sorcerer_ide_view::link::core_link::CoreLink;
use sorcerer_ide_view::link::reading::{FromTheLink, Reading, read_for_ever};
use sorcerer_ide_view::sorcerer_ide::protocol::messages::LinkError;

use crate::document_window::DocumentWindow;

/// How long a frame waits for the reply to what was just typed.
const ECHO_WAIT: Duration = Duration::from_millis(4);

/// The moment that `View::wants_a_moment` asks for.
const A_MOMENT: Duration = Duration::from_millis(250);

/// How long the reading waits before each try to connect again.
const PAUSE_BEFORE_A_TRY: Duration = Duration::from_secs(1);

/// Reads `link` on a thread of its own, and gives what it tells, in order. When the core closes the
/// connection, `connect` is called once a second until there is another.
///
/// The thread ends when it has something to tell and the window is gone. With a core that is silent it
/// ends with the program: nothing waits for it.
pub fn read_on_a_thread(
    link: Arc<dyn CoreLink>,
    connect: impl Fn() -> Result<Arc<dyn CoreLink>, LinkError> + Send + 'static,
) -> Receiver<FromTheLink> {
    let (messages, for_the_window) = async_channel::unbounded();
    std::thread::spawn(move || {
        read_for_ever(link, connect, PAUSE_BEFORE_A_TRY, tell_the_window(messages));
    });
    for_the_window
}

/// Passes on what the reading tells, and changes nothing itself. The reading ends once the window, which
/// holds the other end of `messages`, is gone.
pub fn tell_the_window(messages: Sender<FromTheLink>) -> impl Fn(FromTheLink) -> Reading {
    move |told| match messages.try_send(told) {
        Ok(()) => Reading::GoesOn,
        Err(_) => Reading::Ends,
    }
}

/// What the reading thread has told, for the two on the window's thread that take it: the listening task,
/// and the wait for the echo, which holds that task up while it lasts.
///
/// Both wait in one place. Were each to wait on the channel by itself, a reply would wake only the one that
/// came first, the task, and the wait for the echo would sleep to its end with the reply there.
pub struct Arrivals {
    messages: Receiver<FromTheLink>,
    next: RefCell<NextMessage>,
    listener: RefCell<Option<Waker>>,
}

type NextMessage = Pin<Box<dyn Future<Output = Option<FromTheLink>>>>;

impl Arrivals {
    pub fn of(messages: Receiver<FromTheLink>) -> Arrivals {
        Arrivals {
            next: RefCell::new(next_of(messages.clone())),
            messages,
            listener: RefCell::default(),
        }
    }

    /// The next message, for the listening task. `None` once the reading has ended.
    pub async fn next(&self) -> Option<FromTheLink> {
        poll_fn(|polled| {
            self.listener.replace(Some(polled.waker().clone()));
            self.poll_next(polled)
        })
        .await
    }

    /// The next message, for whoever holds up the listening task. From now on a message wakes that one
    /// alone, until [`Arrivals::wake_the_listener`].
    pub async fn next_before_the_listener(&self) -> Option<FromTheLink> {
        poll_fn(|polled| self.poll_next(polled)).await
    }

    /// Has the listening task look again, and wait for what comes from now on.
    pub fn wake_the_listener(&self) {
        if let Some(listener) = self.listener.take() {
            listener.wake();
        }
    }

    fn poll_next(&self, polled: &mut Polled<'_>) -> Poll<Option<FromTheLink>> {
        let mut next = self.next.borrow_mut();
        let message = next.as_mut().poll(polled);
        if message.is_ready() {
            *next = next_of(self.messages.clone());
        }
        message
    }
}

fn next_of(messages: Receiver<FromTheLink>) -> NextMessage {
    Box::pin(async move { messages.recv().await.ok() })
}

/// Whether the core was asked for something, so that there is a reply to wait for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Asked {
    Something,
    Nothing,
}

impl DocumentWindow {
    /// The task that takes each message as it comes, for as long as the window is there. It waits for no
    /// frame, as a window that is covered gets none.
    pub(crate) fn listen(
        arrivals: Rc<Arrivals>,
        window: &Window,
        cx: &Context<DocumentWindow>,
    ) -> Task<()> {
        cx.spawn_in(window, async move |document, cx| {
            while let Some(told) = arrivals.next().await {
                let heard = document.update_in(cx, |document, window, cx| {
                    document.hear(told, window, cx);
                    cx.notify();
                });
                if heard.is_err() {
                    return;
                }
            }
        })
    }

    /// Takes what the reading told. The link is changed and the view told of it in one step, so that
    /// nothing is asked on the wrong one.
    fn hear(&mut self, told: FromTheLink, window: &mut Window, cx: &mut Context<DocumentWindow>) {
        let input = match told {
            FromTheLink::Message(message) => Input::FromCore(message),
            FromTheLink::Closed => {
                self.link = None;
                Input::LinkClosed
            }
            FromTheLink::Opened(link) => {
                self.link = Some(link);
                Input::LinkOpened
            }
            FromTheLink::TryingAgain => return,
        };
        self.give(input, window, cx);
        self.ask_what_the_view_asks();
    }

    /// Sends the request the view has, if any, and says whether one was sent. One that fails is no fault
    /// here: the link is closing, and the reading tells of that.
    pub(crate) fn ask_what_the_view_asks(&mut self) -> Asked {
        match (self.view.next_request(), &self.link) {
            (Some(request), Some(link)) if link.ask(&request).is_ok() => Asked::Something,
            _ => Asked::Nothing,
        }
    }

    /// Takes messages until the view has all it asked for, or [`ECHO_WAIT`] has passed, so that the next
    /// frame shows what was typed. What comes later the listening task takes.
    pub(crate) fn wait_for_the_echo(
        &mut self,
        window: &mut Window,
        cx: &mut Context<DocumentWindow>,
    ) {
        let arrivals = Rc::clone(&self.arrivals);
        let executor = cx.foreground_executor().clone();
        let echo = async {
            while !self.view.settled() {
                let Some(told) = arrivals.next_before_the_listener().await else {
                    return;
                };
                self.hear(told, window, cx);
            }
        };
        // Too late is no fault: the frame then shows the text as it is.
        let _ = executor.block_with_timeout(ECHO_WAIT, echo);
        arrivals.wake_the_listener();
    }

    /// Gives the view the moment it wants, once [`A_MOMENT`] has passed. One that has begun goes on
    /// whatever comes: begun again at each push, it would never end while somebody types elsewhere.
    pub(crate) fn begin_a_moment(&mut self, window: &Window, cx: &Context<DocumentWindow>) {
        if self.moment.is_some() || !self.view.wants_a_moment() {
            return;
        }
        self.moment = Some(cx.spawn_in(window, async move |document, cx| {
            cx.background_executor().timer(A_MOMENT).await;
            // The window can be gone by now, and then nobody wants it.
            let _ = document.update_in(cx, DocumentWindow::end_the_moment);
        }));
    }

    fn end_the_moment(&mut self, window: &mut Window, cx: &mut Context<DocumentWindow>) {
        self.moment = None;
        if self.view.wants_a_moment() {
            self.give(Input::AMomentPassed, window, cx);
            self.ask_what_the_view_asks();
            cx.notify();
        }
    }
}
