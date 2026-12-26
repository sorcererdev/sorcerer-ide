//! Settling a view: the exchange with the core, run until the view has nothing left to send and
//! awaits nothing.

use std::time::{Duration, Instant};

use sorcerer_ide::protocol::messages::LinkError;

use crate::input::Input;
use crate::link::core_link::CoreLink;
use crate::view::View;

/// Sends the view's requests on `link` and gives it the replies, one at a time, until the view is
/// settled. Each reply is awaited for `wait` at most.
///
/// A view opening on `main` with the file `fixed_clock.rs` to show settles after three replies:
/// the document, the file's own node and the block added. A reply that does not come within
/// `wait` gives `LinkError::NoAnswer`; a core that has stopped gives `LinkError::NoCore`. Either
/// way it returns, so nothing waits for ever on a core that has gone.
pub fn settle(view: &mut View, link: &dyn CoreLink, wait: Duration) -> Result<(), LinkError> {
    while !view.settled() {
        if let Some(request) = view.next_request() {
            link.ask(&request)?;
        }
        let reply = link
            .next(Some(Instant::now() + wait))?
            .ok_or(LinkError::NoAnswer)?;
        view.take(Input::FromCore(reply));
    }
    Ok(())
}
