//! Reading the link for as long as a window runs, and connecting again when the core closes it.

use std::sync::Arc;
use std::time::Duration;

use sorcerer_ide::protocol::messages::{LinkError, Message, Reply};

use crate::link::core_link::CoreLink;

/// What the reading of a link tells.
pub enum FromTheLink {
    /// The next reply or push. On a link that has just opened the first is the document.
    Message(Message),
    /// The core has closed the connection. Nothing more comes from it.
    Closed,
    /// A try to connect again came to nothing, and the next is about to be made. There is nothing to do
    /// about it but to say whether the reading goes on.
    TryingAgain,
    /// There is another link, to ask on from now on.
    Opened(Arc<dyn CoreLink>),
}

/// Whether the reading goes on once something was told.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reading {
    GoesOn,
    Ends,
}

/// Reads `link` until `tell` says that the reading ends. When the core closes the connection it tells
/// `Closed`, and then calls `connect` until that gives a link, `pause` between two tries.
///
/// With a core that is started again after two tries it tells `Closed`, `TryingAgain` twice, `Opened`, and
/// then the document. A core that closes the new connection before it has given the document, or refuses to
/// give it, counts as one that is not there: that try has failed too.
///
/// It is for a thread of its own. It waits for the core as long as the core is silent, and `tell` can end
/// it only when there is something to tell. While there is no core that is at every try.
pub fn read_for_ever(
    link: Arc<dyn CoreLink>,
    connect: impl Fn() -> Result<Arc<dyn CoreLink>, LinkError>,
    pause: Duration,
    tell: impl Fn(FromTheLink) -> Reading,
) {
    let mut reading = read_until_it_closes(link, &tell);
    while reading == Reading::GoesOn {
        reading = match connect_again(&connect, pause, &tell) {
            Some(watching) => read_from_the_document_on(watching, &tell),
            None => Reading::Ends,
        };
    }
}

/// Tells all that comes on `link`, and that it has closed.
fn read_until_it_closes(
    link: Arc<dyn CoreLink>,
    tell: &impl Fn(FromTheLink) -> Reading,
) -> Reading {
    while let Ok(message) = link.next(None) {
        let told = message.map(|message| tell(FromTheLink::Message(message)));
        if told == Some(Reading::Ends) {
            return Reading::Ends;
        }
    }
    tell(FromTheLink::Closed)
}

/// A link that has just opened, and the document it gave.
struct Watching {
    link: Arc<dyn CoreLink>,
    document: Message,
}

/// Tries until there is a link that gives the document. `None` when `tell` has ended the reading.
fn connect_again(
    connect: &impl Fn() -> Result<Arc<dyn CoreLink>, LinkError>,
    pause: Duration,
    tell: &impl Fn(FromTheLink) -> Reading,
) -> Option<Watching> {
    loop {
        if let Some(watching) = connect().ok().and_then(Watching::of) {
            return Some(watching);
        }
        std::thread::sleep(pause);
        if tell(FromTheLink::TryingAgain) == Reading::Ends {
            return None;
        }
    }
}

impl Watching {
    /// `link` with the first thing it gives. `None` when that is no document: it has closed, or the core
    /// failed and refuses.
    fn of(link: Arc<dyn CoreLink>) -> Option<Watching> {
        let document = link.next(None).ok().flatten()?;
        let is_refused = matches!(document, Message::Reply(Reply::Refused(_)));
        (!is_refused).then_some(Watching { link, document })
    }
}

fn read_from_the_document_on(
    watching: Watching,
    tell: &impl Fn(FromTheLink) -> Reading,
) -> Reading {
    let Watching { link, document } = watching;
    let first = [
        FromTheLink::Opened(Arc::clone(&link)),
        FromTheLink::Message(document),
    ];
    for one in first {
        if tell(one) == Reading::Ends {
            return Reading::Ends;
        }
    }
    read_until_it_closes(link, tell)
}
