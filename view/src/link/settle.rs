//! Settling a view: the exchange with the core, run until the view has nothing left to send and
//! awaits nothing.

use std::time::{Duration, Instant};

use sorcerer_ide::protocol::messages::{LinkError, Message};

use crate::input::Input;
use crate::link::core_link::CoreLink;
use crate::view::View;

/// Sends the view's requests on `link` and gives it the replies, one at a time, until the view is
/// settled. A push that comes before a reply is given to the view too. Each reply is awaited for
/// `wait` at most, however many pushes come before it.
///
/// A view opening on `main` with the file `fixed_clock.rs` to show settles after four replies:
/// the document, the file's own node, the block added and the document with it. A reply that does not come within
/// `wait` gives `LinkError::NoAnswer`; a core that has stopped gives `LinkError::NoCore`. Either
/// way it returns, so nothing waits for ever on a core that has gone.
pub fn settle(view: &mut View, link: &dyn CoreLink, wait: Duration) -> Result<(), LinkError> {
    while !view.settled() {
        if let Some(request) = view.next_request() {
            link.ask(&request)?;
        }
        take_up_to_the_next_reply(view, link, Instant::now() + wait)?;
    }
    Ok(())
}

/// Gives the view the next reply, and the pushes that come before it.
fn take_up_to_the_next_reply(
    view: &mut View,
    link: &dyn CoreLink,
    until: Instant,
) -> Result<(), LinkError> {
    loop {
        let message = link.next(Some(until))?.ok_or(LinkError::NoAnswer)?;
        let is_the_reply = matches!(message, Message::Reply(_));
        view.take(Input::FromCore(message));
        if is_the_reply {
            return Ok(());
        }
    }
}
