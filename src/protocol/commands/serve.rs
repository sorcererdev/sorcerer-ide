//! The `serve` command of the protocol feature: takes requests from clients and answers each.

use std::cell::OnceCell;
use std::panic::{AssertUnwindSafe, catch_unwind};

use crate::documents::commands::close_window::close_window;
use crate::documents::commands::open_window::open_window;
use crate::documents::{DocumentName, WindowNumber};
use crate::protocol::commands::answer::{answer, cursor_noted};
use crate::protocol::internals::ports::link::OneClient;
use crate::protocol::main::{Listening, Protocol};
use crate::protocol::messages::{LinkError, Reply, Request, WireRefusal};

/// The `serve` command: answers every request that arrives on `listening`, which the `listen`
/// command gave, until it has answered a `Stop` that was done. Then it ends the listening and
/// returns `Ok(())`.
///
/// With a client sending `Nodes` and then `Stop { discard: false }` on a workspace with nothing
/// unsaved, it answers both and returns `Ok(())`.
///
/// A panic while answering one request ends that request only: the client gets a refusal with the
/// reason `core_fault`, and the core goes on with the next. With a `Nodes` that panics and then a
/// `Nodes` that does not, the first is refused and the second answered.
pub fn serve(protocol: &Protocol, listening: Listening) -> Result<(), LinkError> {
    listening.0.serve(&|| {
        Box::new(Client {
            protocol,
            window: OnceCell::new(),
        })
    })
}

/// One connection. With a `Watch` it counts as a window that shows the document, until it ends.
struct Client<'a> {
    protocol: &'a Protocol,
    /// The number that it has as a window, once it has asked to watch.
    window: OnceCell<WindowNumber>,
}

impl OneClient for Client<'_> {
    fn answer(&self, request: Request) -> Reply {
        // Asserting that unwinding is safe holds for what the workspace keeps in memory: it is swapped
        // in whole, and a lock a panic poisoned is taken over. It does not hold for the disk: a save
        // that panics between two files may have written the first. The workspace still lists that
        // file as unsaved, so `status` shows it and `discard` settles it.
        catch_unwind(AssertUnwindSafe(|| self.answer_as_a_window(request)))
            .unwrap_or_else(|_| core_fault())
    }
}

impl Client<'_> {
    fn answer_as_a_window(&self, request: Request) -> Reply {
        match request {
            Request::Watch { document } => {
                self.count_as_a_window(&document);
                answer(self.protocol, Request::Watch { document })
            }
            Request::CursorIn { document, block } => {
                let window = self.window.get().copied();
                cursor_noted(self.protocol, window, &document, block)
                    .map_or_else(|refusal| Reply::Refused(*refusal), Reply::Ok)
            }
            other => answer(self.protocol, other),
        }
    }

    /// Only the first `Watch` counts: what a connection is told is about that document. A name that is none is refused by
    /// the answer.
    fn count_as_a_window(&self, document: &str) {
        if let Ok(name) = DocumentName::new(document) {
            self.window
                .get_or_init(|| open_window(&self.protocol.documents, &name));
        }
    }
}

impl Drop for Client<'_> {
    fn drop(&mut self) {
        if let Some(window) = self.window.get() {
            close_window(&self.protocol.documents, *window);
        }
    }
}

fn core_fault() -> Reply {
    Reply::Refused(WireRefusal {
        reason: "core_fault".to_string(),
        text: "the core failed on this request. `sorcerer-ide status` lists what is unsaved."
            .to_string(),
        now: None,
        files: Vec::new(),
    })
}
