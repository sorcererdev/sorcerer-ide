#![cfg(target_os = "macos")]
//! What passes between the window and the core: the thread that reads the link, what it tells the window,
//! what the window asks, and the short wait for the reply to what was just typed. The window's own thread
//! never works through more than a few milliseconds of messages at once.

use std::cell::RefCell;
use std::future::{Future, poll_fn};
use std::pin::Pin;
use std::rc::Rc;
use std::sync::Arc;
use std::task::{Context as Polled, Poll, Waker};
use std::time::Duration;

use async_channel::{Receiver, Sender};
use gpui::{AsyncWindowContext, Context, Task, WeakEntity, Window};
use sorcerer_ide_view::buffers::Buffer;
use sorcerer_ide_view::core_wait::CoreWait;
use sorcerer_ide_view::input::Input;
use sorcerer_ide_view::link::core_link::CoreLink;
use sorcerer_ide_view::link::reading::{FromTheLink, Reading, read_for_ever};
use sorcerer_ide_view::sorcerer_ide::protocol::messages::{LinkError, Request};

use crate::document_window::DocumentWindow;

use crate::timings::{CORE_WAIT, KEYS_WAIT, STAR_STEP};

/// How long a frame waits for the reply to what was just typed.
const ECHO_WAIT: Duration = Duration::from_millis(4);

/// How long the listening task takes messages before the event loop has its turn.
const A_TURN: Duration = Duration::from_millis(4);

/// How long the listening task then pauses. It is a timer, and no mere yield: the system runs all that is
/// ready on the window's thread before it looks for keys, a frame to paint or a click on the close button.
const BETWEEN_TURNS: Duration = Duration::from_millis(1);

/// The moment that `View::wants_a_moment` asks for.
const A_MOMENT: Duration = Duration::from_millis(250);

/// How long the reading waits before each try to connect again.
const PAUSE_BEFORE_A_TRY: Duration = Duration::from_secs(1);

/// Reads `link` on a thread of its own, and gives what it tells, in order. When the core closes the
/// connection, `connect` is called once a second until there is another.
///
/// The thread ends with the window, which closes the link it asks on as it goes.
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
///
/// Waiting takes nothing: a message is there until [`Arrivals::take`] gives it. So whoever waited and
/// then cannot go on loses none, and all of them are taken in the order they were told.
pub struct Arrivals {
    messages: Receiver<FromTheLink>,
    /// The message that a wait ended with, before all that is still in `messages`.
    first: RefCell<Option<FromTheLink>>,
    next: RefCell<NextMessage>,
    listener: RefCell<Option<Waker>>,
}

type NextMessage = Pin<Box<dyn Future<Output = Option<FromTheLink>>>>;

/// Whether there is a message to take, once a wait is over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Come {
    AMessage,
    /// The reading has ended, and all it told was taken.
    TheEnd,
}

impl Arrivals {
    pub fn of(messages: Receiver<FromTheLink>) -> Arrivals {
        Arrivals {
            first: RefCell::default(),
            next: RefCell::new(next_of(messages.clone())),
            messages,
            listener: RefCell::default(),
        }
    }

    /// Waits until there is a message, for the listening task.
    pub async fn wait(&self) -> Come {
        poll_fn(|polled| {
            self.listener.replace(Some(polled.waker().clone()));
            self.poll_next(polled)
        })
        .await
    }

    /// Waits until there is a message, for whoever holds up the listening task. From now on a message
    /// wakes that one alone, until [`Arrivals::wake_the_listener`].
    pub async fn wait_before_the_listener(&self) -> Come {
        poll_fn(|polled| self.poll_next(polled)).await
    }

    /// Has the listening task look again, and wait for what comes from now on.
    pub fn wake_the_listener(&self) {
        if let Some(listener) = self.listener.take() {
            listener.wake();
        }
    }

    /// Takes the oldest message, if there is one.
    pub fn take(&self) -> Option<FromTheLink> {
        let first = self.first.take();
        first.or_else(|| self.messages.try_recv().ok())
    }

    fn is_empty(&self) -> bool {
        self.first.borrow().is_none() && self.messages.is_empty()
    }

    fn poll_next(&self, polled: &mut Polled<'_>) -> Poll<Come> {
        if !self.is_empty() {
            return Poll::Ready(Come::AMessage);
        }
        let mut next = self.next.borrow_mut();
        next.as_mut().poll(polled).map(|message| {
            *next = next_of(self.messages.clone());
            self.first.replace(message);
            match *self.first.borrow() {
                Some(_) => Come::AMessage,
                None => Come::TheEnd,
            }
        })
    }
}

fn next_of(messages: Receiver<FromTheLink>) -> NextMessage {
    Box::pin(async move { messages.recv().await.ok() })
}

impl Drop for Arrivals {
    /// Nobody takes what is left. A link among it would stay open, with the reading thread waiting on it.
    fn drop(&mut self) {
        self.messages.close();
        while let Some(told) = self.take() {
            if let FromTheLink::Opened(link) = told {
                link.close();
            }
        }
    }
}

/// Whether the core was asked for something, so that there is a reply to wait for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Asked {
    Something,
    Nothing,
}

/// The connection of one of the two buffers to the core: the link that it asks on and what that tells.
pub(crate) struct Connection {
    /// `None` while the core is gone.
    pub(crate) link: Option<Arc<dyn CoreLink>>,
    arrivals: Rc<Arrivals>,
    /// The task that takes what the core tells. It ends with the window.
    _listens: Task<()>,
}

/// Something that the view of `buffer` waits for, and its timer. That has ended where the view was told already.
pub(crate) struct TimedWait {
    buffer: Buffer,
    wait: CoreWait,
    _ends: Task<()>,
}

impl Connection {
    /// The connection of `buffer` on `link`, of which `messages` tell.
    pub(crate) fn of(
        buffer: Buffer,
        link: Arc<dyn CoreLink>,
        messages: Receiver<FromTheLink>,
        window: &Window,
        cx: &Context<DocumentWindow>,
    ) -> Connection {
        let arrivals = Rc::new(Arrivals::of(messages));
        Connection {
            link: Some(link),
            _listens: DocumentWindow::listen(buffer, Rc::clone(&arrivals), window, cx),
            arrivals,
        }
    }
}

impl DocumentWindow {
    /// The task that takes each message as it comes, for as long as the window is there. It waits for no
    /// frame, as a window that is covered gets none.
    ///
    /// With 1,000 messages there at once it takes them for 4 ms, lets the event loop have its turn, and goes
    /// on with the others.
    fn listen(
        buffer: Buffer,
        arrivals: Rc<Arrivals>,
        window: &Window,
        cx: &Context<DocumentWindow>,
    ) -> Task<()> {
        cx.spawn_in(window, async move |document, cx| {
            while arrivals.wait().await == Come::AMessage {
                let heard = change(&document, cx, |document, window, cx| {
                    document.hear_for_a_turn(buffer, window, cx);
                });
                if heard.await.is_none() {
                    return;
                }
                if !arrivals.is_empty() {
                    cx.background_executor().timer(BETWEEN_TURNS).await;
                }
            }
        })
    }

    /// Takes the messages that are there, for [`A_TURN`] and one message more at most.
    fn hear_for_a_turn(
        &mut self,
        buffer: Buffer,
        window: &mut Window,
        cx: &mut Context<DocumentWindow>,
    ) {
        let Some(arrivals) = self.arrivals_of(buffer) else {
            return;
        };
        let until = cx.background_executor().now() + A_TURN;
        while let Some(told) = arrivals.take() {
            self.hear(buffer, told, window, cx);
            if cx.background_executor().now() >= until {
                break;
            }
        }
        cx.notify();
    }

    /// Takes what the reading told. The link is changed and the view told of it in one step, so that
    /// nothing is asked on the wrong one.
    fn hear(
        &mut self,
        buffer: Buffer,
        told: FromTheLink,
        window: &mut Window,
        cx: &mut Context<DocumentWindow>,
    ) {
        let Some(connection) = self.connection_mut(buffer) else {
            return;
        };
        let input = match told {
            FromTheLink::Message(message) => Input::FromCore(*message),
            FromTheLink::Closed => {
                connection.link = None;
                Input::LinkClosed
            }
            FromTheLink::Opened(link) => {
                connection.link = Some(link);
                Input::LinkOpened
            }
            FromTheLink::TryingAgain => return,
        };
        self.give_to(buffer, input, window, cx);
        self.ask_what_the_views_ask();
    }

    /// Asks each link for what its view has to ask, if anything, and says whether the view that is shown asked. The link
    /// writes it on a thread of its own. One that fails is no fault here: the link is closing, and the
    /// reading tells of that.
    pub(crate) fn ask_what_the_views_ask(&mut self) -> Asked {
        let of_the_code = self.ask_what_the_view_asks(Buffer::Code);
        let of_the_notes = self.ask_what_the_view_asks(Buffer::Notes);
        match self.buffers.shown() {
            Buffer::Code => of_the_code,
            Buffer::Notes => of_the_notes,
        }
    }

    fn ask_what_the_view_asks(&mut self, buffer: Buffer) -> Asked {
        // It goes first: the core is to know where the cursor is before it is asked for an edit there. Nobody waits for the
        // answer, so it is not said to be asked.
        if let Some(word) = self.buffers.next_word_of_the_cursor(buffer) {
            self.send_on_the_link_of(buffer, &word);
        }
        match self.buffers.next_request(buffer) {
            Some(request) => self.send_on_the_link_of(buffer, &request),
            None => Asked::Nothing,
        }
    }

    fn send_on_the_link_of(&mut self, buffer: Buffer, request: &Request) -> Asked {
        let connection = self.connection_mut(buffer);
        match connection.and_then(|connection| connection.link.as_ref()) {
            Some(link) if link.ask(request).is_ok() => Asked::Something,
            _ => Asked::Nothing,
        }
    }

    /// Takes messages until the view has all it asked for, or [`ECHO_WAIT`] has passed, so that the next
    /// frame shows what was typed. What comes later the listening task takes, and so what is still there
    /// after that time: with many changes of others before the reply, the key does not wait for them all.
    pub(crate) fn wait_for_the_echo(
        &mut self,
        window: &mut Window,
        cx: &mut Context<DocumentWindow>,
    ) {
        let shown = self.buffers.shown();
        let Some(arrivals) = self.arrivals_of(shown) else {
            return;
        };
        let executor = cx.foreground_executor().clone();
        let until = cx.background_executor().now() + ECHO_WAIT;
        let echo = async {
            while self.awaits_an_echo_in(shown)
                && cx.background_executor().now() < until
                && arrivals.wait_before_the_listener().await == Come::AMessage
            {
                if let Some(told) = arrivals.take() {
                    self.hear(shown, told, window, cx);
                }
            }
        };
        // Too late is no fault: the frame then shows the text as it is.
        let _ = executor.block_with_timeout(ECHO_WAIT, echo);
        arrivals.wake_the_listener();
    }

    /// Whether `buffer` is shown and awaits a reply. A key in line can have gone to the other one meanwhile.
    fn awaits_an_echo_in(&self, buffer: Buffer) -> bool {
        self.buffers.shown() == buffer && !self.view().settled()
    }

    fn arrivals_of(&self, buffer: Buffer) -> Option<Rc<Arrivals>> {
        let connection = match buffer {
            Buffer::Code => Some(&self.code),
            Buffer::Notes => self.notes.as_ref(),
        };
        connection.map(|connection| Rc::clone(&connection.arrivals))
    }

    fn connection_mut(&mut self, buffer: Buffer) -> Option<&mut Connection> {
        match buffer {
            Buffer::Code => Some(&mut self.code),
            Buffer::Notes => self.notes.as_mut(),
        }
    }

    /// Gives the view the moment it wants, once [`A_MOMENT`] has passed. One that has begun goes on
    /// whatever comes: begun again at each push, it would never end while somebody types elsewhere.
    pub(crate) fn begin_a_moment(&mut self, window: &Window, cx: &Context<DocumentWindow>) {
        if self.moment.is_some() || !self.buffers.wants_a_moment() {
            return;
        }
        self.moment = Some(cx.spawn_in(window, async move |document, cx| {
            cx.background_executor().timer(A_MOMENT).await;
            // The window can be gone by now, and then nobody wants it.
            let _ = change(&document, cx, DocumentWindow::end_the_moment).await;
        }));
    }

    fn end_the_moment(&mut self, window: &mut Window, cx: &mut Context<DocumentWindow>) {
        self.moment = None;
        if self.buffers.wants_a_moment() {
            self.give(Input::AMomentPassed, window, cx);
            self.ask_what_the_views_ask();
            cx.notify();
        }
    }

    /// Times the wait that the view wants for the keys that have begun, so that the menu comes [`KEYS_WAIT`]
    /// after the last of them. One that is timed already goes on, whatever comes meanwhile. The timer of one
    /// that is no longer wanted is dropped, which stops it.
    pub(crate) fn follow_the_keys(&mut self, window: &Window, cx: &Context<DocumentWindow>) {
        let wanted = self.view().wait_wanted();
        let timed = self.keys_wait.as_ref().map(|(wait, _)| *wait);
        if wanted != timed {
            self.keys_wait = wanted.map(|wait| (wait, DocumentWindow::time_the_keys(window, cx)));
        }
    }

    /// The task that ends the wait now timed, once [`KEYS_WAIT`] has passed.
    fn time_the_keys(window: &Window, cx: &Context<DocumentWindow>) -> Task<()> {
        cx.spawn_in(window, async move |document, cx| {
            cx.background_executor().timer(KEYS_WAIT).await;
            // The window can be gone by now, and then nobody wants it.
            let _ = change(&document, cx, DocumentWindow::end_the_keys_wait).await;
        })
    }

    fn end_the_keys_wait(&mut self, window: &mut Window, cx: &mut Context<DocumentWindow>) {
        if let Some((wait, _)) = self.keys_wait.take() {
            self.give(Input::KeysHaveWaited(wait), window, cx);
            self.ask_what_the_views_ask();
            cx.notify();
        }
    }

    /// Times the next step of the stars while they are to move: one was painted last, the window is the active one and
    /// the movement is on. A step that is timed already goes on, whatever comes meanwhile. Else there is no timer.
    pub(crate) fn follow_the_stars(&mut self, window: &Window, cx: &Context<DocumentWindow>) {
        let are_to_move =
            self.has_painted_a_star() && window.is_window_active() && !cx.reduce_motion();
        self.stars = are_to_move.then(|| {
            let timed = self.stars.take();
            timed.unwrap_or_else(|| DocumentWindow::time_the_stars(window, cx))
        });
    }

    /// The task that moves the stars on, once [`STAR_STEP`] has passed.
    fn time_the_stars(window: &Window, cx: &Context<DocumentWindow>) -> Task<()> {
        cx.spawn_in(window, async move |document, cx| {
            cx.background_executor().timer(STAR_STEP).await;
            // The window can be gone by now, and then nobody wants it.
            let _ = change(&document, cx, DocumentWindow::move_the_stars_on).await;
        })
    }

    /// The step that was timed is over. The next one is timed once this one is painted.
    fn move_the_stars_on(&mut self, window: &mut Window, cx: &mut Context<DocumentWindow>) {
        self.stars = None;
        self.give(Input::StarsMoveOn, window, cx);
        cx.notify();
    }

    /// Times each thing that a view waits for of its core, from when it is first seen here. One that is timed already goes
    /// on, whatever comes meanwhile, and the timer of one that is over is dropped, which stops it.
    ///
    /// It is called behind each paint, as all that begins a wait is painted, and where the core is asked without that.
    pub(crate) fn follow_the_waits(&mut self, window: &Window, cx: &Context<DocumentWindow>) {
        let wanted = self.buffers.core_waits();
        self.core_waits
            .retain(|timed| wanted.contains(&(timed.buffer, timed.wait)));
        for (buffer, wait) in wanted {
            let is_it = |timed: &TimedWait| (timed.buffer, timed.wait) == (buffer, wait);
            if !self.core_waits.iter().any(is_it) {
                self.core_waits.push(TimedWait {
                    buffer,
                    wait,
                    _ends: DocumentWindow::time_the_wait(buffer, wait, window, cx),
                });
            }
        }
    }

    /// The task that says of `wait` that it lasts, once [`CORE_WAIT`] has passed.
    fn time_the_wait(
        buffer: Buffer,
        wait: CoreWait,
        window: &Window,
        cx: &Context<DocumentWindow>,
    ) -> Task<()> {
        cx.spawn_in(window, async move |document, cx| {
            cx.background_executor().timer(CORE_WAIT).await;
            let lasts = change(&document, cx, move |document, window, cx| {
                document.give_to(buffer, Input::CoreWaitedFor(wait), window, cx);
                cx.notify();
            });
            // The window can be gone by now, and then nobody wants it.
            let _ = lasts.await;
        })
    }
}

/// Makes `to_make` on the document from a task. `None` when the document is gone.
///
/// GPUI refuses a change while another is being made, although the window is there. This one is then
/// made after a pause: a task that took the refusal for the end would hear nothing more.
pub(crate) async fn change(
    document: &WeakEntity<DocumentWindow>,
    cx: &mut AsyncWindowContext,
    to_make: impl Fn(&mut DocumentWindow, &mut Window, &mut Context<DocumentWindow>),
) -> Option<()> {
    while document.update_in(cx, &to_make).is_err() {
        document.upgrade()?;
        cx.background_executor().timer(BETWEEN_TURNS).await;
    }
    Some(())
}
