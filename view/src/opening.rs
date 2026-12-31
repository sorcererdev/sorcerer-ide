//! The opening exchange: the requests the view sends to have its document on screen, and the
//! replies it awaits. Watching the document, finding the file's own node, adding it as the top block and
//! reading the document with it are four steps, one request in flight at a time.

use sorcerer_ide::protocol::messages::{
    Answer, Reply, Request, WireByteInFile, WireNode, WireNodeLine, WirePlace,
};

use crate::buffers::Buffer;
use crate::choosing::WHOLE_FILE;
use crate::copy::DocumentCopy;
use crate::exchange::request_to_read;

/// Where the opening exchange stands.
pub(crate) enum Opening {
    /// `request` is to be sent; once it is, `then` is awaited.
    ToSend { request: Request, then: Awaited },
    /// A reply is awaited.
    Awaiting(Awaited),
    /// Nothing is to be sent or awaited.
    Done,
    /// The connection has closed. Nothing is sent, and nothing that still comes is taken, until there is
    /// another.
    Closed,
}

/// The reply the opening exchange awaits.
pub(crate) enum Awaited {
    /// The document, whose `Watch` the link sent, and what it is to show then.
    Document { to_show: ToShow },
    /// The file of the notes, which the core makes where it is missing.
    NotesOpen,
    /// The own node of `file`, to add it.
    OwnNode { file: String },
    /// The block made of that node.
    Block,
    /// The document once more, now with that block: the reply before says nothing of the others, and so not
    /// where the block is among them.
    DocumentWithTheBlock,
}

/// What a document is to show once it has come. Each new connection is to show it too.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ToShow {
    /// What it has.
    Nothing,
    /// This file, which the window was opened with.
    TheFile(String),
    /// The person's notes, wherever the core has them.
    TheNotes,
}

impl ToShow {
    /// The buffer that shows it.
    pub(crate) fn buffer(&self) -> Buffer {
        match self {
            ToShow::TheNotes => Buffer::Notes,
            ToShow::Nothing | ToShow::TheFile(_) => Buffer::Code,
        }
    }
}

impl Opening {
    /// Where the exchange stands once `reply` is taken and `copy` is as it left it. A refusal ends
    /// it; a reply it does not await, such as a document the core sent of itself, leaves it where
    /// it was.
    pub(crate) fn after(self, reply: &Reply, copy: &DocumentCopy) -> Opening {
        match (self, reply) {
            (_, Reply::Refused(_)) => Opening::Done,
            (
                Opening::Awaiting(Awaited::Document {
                    to_show: ToShow::TheNotes,
                }),
                Reply::Ok(Answer::Document(_)),
            ) => Opening::of_the_notes(),
            (Opening::Awaiting(Awaited::NotesOpen), Reply::Ok(Answer::NotesOpen { file }))
                if !copy.shows(file) =>
            {
                Opening::with_the_block_added(copy, file.clone(), None)
            }
            (Opening::Awaiting(Awaited::NotesOpen), Reply::Ok(Answer::NotesOpen { .. })) => {
                Opening::Done
            }
            (
                Opening::Awaiting(Awaited::Document {
                    to_show: ToShow::TheFile(file),
                }),
                Reply::Ok(Answer::Document(_)),
            ) if !copy.shows(&file) => Opening::ToSend {
                request: own_node_of(&file),
                then: Awaited::OwnNode { file },
            },
            (
                Opening::Awaiting(Awaited::Document { .. } | Awaited::DocumentWithTheBlock),
                Reply::Ok(Answer::Document(_)),
            ) => Opening::Done,
            (Opening::Awaiting(Awaited::OwnNode { file }), Reply::Ok(Answer::Nodes(lines))) => {
                match the_file_node(lines) {
                    Some(node) => Opening::with_the_block_added(copy, file, Some(node)),
                    None => Opening::Done,
                }
            }
            (Opening::Awaiting(Awaited::Block), Reply::Ok(Answer::BlockAdded { .. })) => {
                Opening::ToSend {
                    request: request_to_read(copy.name()),
                    then: Awaited::DocumentWithTheBlock,
                }
            }
            (unchanged, _) => unchanged,
        }
    }

    /// The core is to make the notes where they are missing, and to say where they are.
    pub(crate) fn of_the_notes() -> Opening {
        Opening::ToSend {
            request: Request::OpenNotes,
            then: Awaited::NotesOpen,
        }
    }

    /// The core is to add `node` of `file` as the top block, or the whole file with no node.
    fn with_the_block_added(copy: &DocumentCopy, file: String, node: Option<WireNode>) -> Opening {
        Opening::ToSend {
            request: request_to_add(copy.name(), file, node, None, WirePlace::Top),
            then: Awaited::Block,
        }
    }

    /// Whether the next reply is the document of a connection that has just opened.
    pub(crate) fn awaits_the_document(&self) -> bool {
        matches!(self, Opening::Awaiting(Awaited::Document { .. }))
    }

    /// The request to send now, if there is one. Taking it means it is sent: its reply is awaited
    /// from then on.
    pub(crate) fn next_request(&mut self) -> Option<Request> {
        match std::mem::replace(self, Opening::Done) {
            Opening::ToSend { request, then } => {
                *self = Opening::Awaiting(then);
                Some(request)
            }
            awaiting_or_done => {
                *self = awaiting_or_done;
                None
            }
        }
    }
}

/// The request for the own node of `file`: the node of kind `file`, which spans the whole file.
fn own_node_of(file: &str) -> Request {
    Request::Nodes {
        file: file.to_string(),
        kind: Some(WHOLE_FILE.to_string()),
        lines: None,
    }
}

fn the_file_node(lines: &[WireNodeLine]) -> Option<WireNode> {
    lines
        .iter()
        .find(|line| line.kind == WHOLE_FILE)
        .map(|line| line.node.clone())
}

/// The request for a block of `node` of `file` at `place`, or of the whole file with no node, that shows the byte `at`.
pub(crate) fn request_to_add(
    document: &str,
    file: String,
    node: Option<WireNode>,
    at: Option<WireByteInFile>,
    place: WirePlace,
) -> Request {
    Request::AddBlock {
        document: document.to_string(),
        file,
        node,
        at,
        place,
    }
}
