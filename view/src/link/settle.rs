//! Settling a view: the exchange with the core, run until the view has nothing left to send and
//! awaits nothing.

use std::time::{Duration, Instant};

use sorcerer_ide::protocol::messages::LinkError;

use crate::input::Input;
use crate::link::core_link::CoreLink;
use crate::view::View;

/// Sends the view's requests on `link` and gives it the replies, one at a time, until the view is
/// settled. A push that comes before a reply is given to the view too. Each reply is awaited for
/// `wait` at most, however many pushes come before it, or after it where the view waits for one to judge it.
///
/// A view opening on `main` with the file `fixed_clock.rs` to show settles after four replies:
/// the document, the file's own node, the block added and the document with it. A fifth is to its word of where the cursor
/// is. A reply that does not come within
/// `wait` gives `LinkError::NoAnswer`; a core that has stopped gives `LinkError::NoCore`. Either
/// way it returns, so nothing waits for ever on a core that has gone.
pub fn settle(view: &mut View, link: &dyn CoreLink, wait: Duration) -> Result<(), LinkError> {
    let mut until = Instant::now() + wait;
    loop {
        let word = view.next_word_of_the_cursor();
        for request in word.into_iter().chain(view.next_request()) {
            link.ask(&request)?;
            until = Instant::now() + wait;
        }
        if view.settled() && !view.awaits_the_note_of_the_cursor() {
            return Ok(());
        }
        let message = link.next(Some(until))?.ok_or(LinkError::NoAnswer)?;
        view.take(Input::FromCore(message));
    }
}
