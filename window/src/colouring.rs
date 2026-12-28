#![cfg(target_os = "macos")]
//! The colours of long blocks, worked out on a thread of their own while the keys go on. The window asks for
//! them and never waits: it shows a block as it is, and paints again when an answer has come.

use std::cell::Cell;
use std::collections::VecDeque;
use std::panic::{AssertUnwindSafe, catch_unwind};

use async_channel::{Receiver, Sender};
use gpui::{Context, Task, Window};
use sorcerer_ide_view::colour::Colours;
use sorcerer_ide_view::effect::ColoursOwed;
use sorcerer_ide_view::input::{Coloured, Input};

use crate::document_window::DocumentWindow;
use crate::messages::change;

/// The window's two ends of a thread that colours: where it asks, and where the answers come.
pub type Colouring = (Sender<ColoursOwed>, Receiver<Coloured>);

/// Works out colours with `colours` on a thread of its own, and answers in the order it was asked.
///
/// Of each block only the newest that waits is coloured. Asked for block 1, block 2 and block 1 again while it
/// is busy, it then answers for block 2 and for the newer block 1.
///
/// A text on which `colours` panics gets no answer, and is not tried again. The thread goes on with the
/// next one. It ends with the window, which holds the two ends given here.
pub fn colour_on_a_thread(colours: Box<dyn Colours>) -> Colouring {
    let (asks, asked) = async_channel::unbounded();
    let (answers, for_the_window) = async_channel::unbounded();
    std::thread::spawn(move || {
        answer_until_the_window_is_gone(colours.as_ref(), Waiting::of(asked), &answers);
    });
    (asks, for_the_window)
}

fn answer_until_the_window_is_gone(
    colours: &dyn Colours,
    mut waiting: Waiting,
    answers: &Sender<Coloured>,
) {
    while let Some(owed) = waiting.next() {
        if let Some(answer) = coloured(colours, owed)
            && answers.try_send(answer).is_err()
        {
            return;
        }
    }
}

/// The answer to `owed`. `None` when `colours` panics on its text.
fn coloured(colours: &dyn Colours, owed: ColoursOwed) -> Option<Coloured> {
    // Nothing of a text is kept for the next one, so a panic leaves nothing half done.
    let spans = catch_unwind(AssertUnwindSafe(|| colours.colour(&owed.file, &owed.text))).ok()?;
    Some(Coloured {
        block: owed.block,
        version: owed.version,
        file: owed.file,
        lines: owed.lines,
        spans,
    })
}

/// What the thread was asked for and has not begun: the newest of each block, in the order asked.
struct Waiting {
    asked: Receiver<ColoursOwed>,
    in_line: VecDeque<ColoursOwed>,
}

impl Waiting {
    fn of(asked: Receiver<ColoursOwed>) -> Waiting {
        Waiting {
            asked,
            in_line: VecDeque::new(),
        }
    }

    /// The next to colour, once there is one. `None` when the window is gone.
    fn next(&mut self) -> Option<ColoursOwed> {
        if self.in_line.is_empty() {
            let first = self.asked.recv_blocking().ok()?;
            self.put_in_line(first);
        }
        while let Ok(owed) = self.asked.try_recv() {
            self.put_in_line(owed);
        }
        self.in_line.pop_front()
    }

    /// Puts `owed` last, and takes out what waited for the same block.
    fn put_in_line(&mut self, owed: ColoursOwed) {
        self.in_line.retain(|waiting| waiting.block != owed.block);
        self.in_line.push_back(owed);
    }
}

impl DocumentWindow {
    /// The task that takes each answer as it comes, for as long as the window is there.
    pub(crate) fn listen_for_colours(
        answers: Receiver<Coloured>,
        window: &Window,
        cx: &Context<DocumentWindow>,
    ) -> Task<()> {
        cx.spawn_in(window, async move |document, cx| {
            while let Ok(coloured) = answers.recv().await {
                // It stays here while the change is refused, and is taken by the one that is made.
                let answer = Cell::new(Some(coloured));
                let taken = change(&document, cx, |document, window, cx| {
                    if let Some(coloured) = answer.take() {
                        document.take_colours(coloured, window, cx);
                    }
                });
                if taken.await.is_none() {
                    return;
                }
            }
        })
    }

    fn take_colours(
        &mut self,
        coloured: Coloured,
        window: &mut Window,
        cx: &mut Context<DocumentWindow>,
    ) {
        self.give(Input::Coloured(coloured), window, cx);
        cx.notify();
    }
}
