//! The `tell` command of the documents feature: hands over what waits to be told of the documents, in
//! the order it happened.

use crate::documents::internals::domain::document_event::DocumentEvent;
use crate::documents::main::Documents;

/// The `tell` command: hands `give` all that waits to be told of the documents, oldest first, and it
/// waits no more. With nothing waiting `give` gets an empty list.
///
/// More than one thread changes the documents. Each command puts what it has to tell in one line while it
/// holds the documents' lock, so the line has the order in which things happened. With block 1 added by
/// one thread and block 2 by another, the list `[1]` is before the list `[1, 2]`, and whichever thread
/// calls `tell` first is given both.
///
/// One caller is served at a time, with `give` included: a second one waits until the first is done, and
/// is then given what came since. So what `give` passes on goes out in that order too. Whoever calls a
/// command that may tell something calls `tell` after it, and then nothing is left waiting.
///
/// `give` runs with the documents' lock free, so it holds up nobody who types. It may not call
/// `tell`, which would wait for itself for ever. It may call any other command, and what that one has to
/// tell waits for the next `tell`. So no command calls `tell`: `give` could then not call it. What `give` was
/// given and did not pass on, as it ended in a panic, is told to nobody.
pub fn tell(documents: &Documents, give: impl FnOnce(Vec<DocumentEvent>)) {
    documents.held.tell(give);
}
