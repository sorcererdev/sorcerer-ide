//! The messages of the protocol: plain data, one request and one reply. They hold no rule; the
//! encoding is the link adapter's business. They derive `serde` so that an adapter can write them
//! as JSON, with `snake_case` names and, for a request, its kind in the `ask` field.
//!
//! This file has no generator: it is a public file beside `main.rs`, which the feature's
//! generators do not make.

use serde::{Deserialize, Serialize};

/// What a client asks. One request is one row of the workspace's commands and queries, plus
/// `Stop`.
///
/// Read as JSON, the request for the text of `now` in version A is
/// `{"ask":"read_node","file":"src/platform/adapters/fixed_clock.rs","node":{"position":106,
/// "version":"5613ed51","hash":"76887934"}}`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "ask", rename_all = "snake_case")]
pub enum Request {
    /// The nodes of a file, only those of one kind or within a range of lines when given.
    Nodes {
        file: String,
        kind: Option<String>,
        lines: Option<(usize, usize)>,
    },
    /// The text of one node.
    ReadNode { file: String, node: WireNode },
    /// The files with unsaved edits.
    UnsavedFiles,
    /// Replace one node's text.
    ReplaceNode {
        file: String,
        node: WireNode,
        text: String,
    },
    /// Put new code, on lines of its own, beside a node.
    InsertNode {
        file: String,
        beside: WireBeside,
        text: String,
    },
    /// Delete one node, with its doc comment and attributes.
    DeleteNode { file: String, node: WireNode },
    /// Make a new file holding `text`; it is not on the disk until it is saved.
    CreateFile { file: String, text: String },
    /// Delete a file from the disk at once; `node` is the file's own.
    DeleteFile { file: String, node: WireNode },
    /// Give a file a new path, on the disk at once.
    RenameFile { file: String, to: String },
    /// Write one file, or every unsaved file when none is named, to the disk.
    SaveFile { file: Option<String> },
    /// Drop a file's unsaved edits.
    DiscardEdits { file: String },
    /// The sessions connected now.
    Sessions,
    /// Open the document `document`, made empty when it does not exist, and answer with it.
    /// Read as JSON: `{"ask":"watch","document":"main"}`.
    Watch { document: String },
    /// The document `document` as it is now; `main` is always there, any other name is refused
    /// until it was opened.
    DocumentText { document: String },
    /// Add the whole lines of a node to a document as a block.
    AddBlock {
        document: String,
        file: String,
        node: WireNode,
        place: WirePlace,
    },
    /// Stop the core; refused while anything is unsaved unless `discard` is true.
    Stop { discard: bool },
}

/// A node as a client writes or reads it: its position, and the digits of its version and hash.
/// A request may carry 8 to 32 digits of each; a reply always carries all 32.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireNode {
    pub position: u32,
    pub version: String,
    pub hash: String,
}

/// A place beside a node: directly above it or directly below. Below node 113 of version A is
/// `{"after":{"position":113,"version":"f5742195","hash":"5ba67b5e"}}`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WireBeside {
    Before(WireNode),
    After(WireNode),
}

/// A node as it is now: its id, its text and its first and last lines (from 1, both included).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireNodeNow {
    pub node: WireNode,
    pub text: String,
    pub lines: (usize, usize),
}

/// One line of a file's list of nodes: `now` of version A is kind `function_item`, lines
/// `(35, 37)`, first line `fn now(&self) -> SystemTime {`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireNodeLine {
    pub node: WireNode,
    pub kind: String,
    pub lines: (usize, usize),
    pub first_line: String,
}

/// A file with unsaved edits, and whether the disk has moved since it was read.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireUnsaved {
    pub file: String,
    pub disk_moved: bool,
}

/// A connected session: its number, its client as `name version` once it has said so, and the
/// whole seconds it has been connected. `claude-code 2.1.337` connected for 185 seconds is
/// `{"number":1,"client":"claude-code 2.1.337","connected_seconds":185}`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireSession {
    pub number: u64,
    pub client: Option<String>,
    pub connected_seconds: u64,
}

/// Where a new block goes in a document: above every block, or below. Read as JSON it is `"top"`
/// or `"bottom"`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WirePlace {
    Top,
    Bottom,
}

/// A block of a document as it is now. The whole file `fixed_clock.rs` in version A is block 1,
/// kind `file`, first line `//! The fixed clock: the test double of the clock port.`, `state`
/// `shown`, `lines` `(1, 38)`, its 1,046 bytes in `text`, and `version` `5613ed51` followed by
/// the other 24 digits.
///
/// `state` is `shown` (the text is there), `behind` (the file is at another version than the one
/// the block's lines were measured in), `unreadable` (the file is there but cannot be read) or
/// `lost` (the file is gone, or a folder stands at its path). Only a shown block has `text`. For
/// `unreadable`, `reason` says why in plain words; for every other state it is `None` and is
/// left out of the JSON.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireBlock {
    pub number: u64,
    pub file: String,
    pub kind: String,
    pub first_line: String,
    pub state: String,
    /// The refusal's text, for `unreadable` only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    pub lines: (usize, usize),
    pub text: String,
    /// All 32 digits of the version.
    pub version: String,
    pub unsaved: bool,
}

/// A document: its name and its blocks, top first.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireDocument {
    pub name: String,
    pub blocks: Vec<WireBlock>,
}

/// Something a command did to a file. `what` is `file_changed` (with `old` and `new`),
/// `file_saved` (with `new` only, the version written), `file_created` (with `new` only),
/// `file_deleted` (with `old` only, the version it held) or `file_renamed` (with `to` only, the new
/// path; `file` is the old one). Each carries `author`: `person`, `disk` or a session such as
/// `session 1`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireEvent {
    pub what: String,
    pub file: String,
    pub old: Option<String>,
    pub new: Option<String>,
    pub to: Option<String>,
    pub author: Option<String>,
}

/// What a request gave when it was done.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Answer {
    Nodes(Vec<WireNodeLine>),
    NodeText(WireNodeNow),
    Unsaved(Vec<WireUnsaved>),
    /// `node` is `None` when the replaced node is no longer in the file.
    Replaced {
        node: Option<WireNodeNow>,
        events: Vec<WireEvent>,
    },
    /// The lines the new text stands on (from 1, both included), the text as it landed, the nodes
    /// that are new, and the events.
    Inserted {
        lines: (usize, usize),
        text: String,
        nodes: Vec<WireNodeLine>,
        events: Vec<WireEvent>,
    },
    /// The new file's own node, and the events.
    Created {
        file: WireNodeLine,
        events: Vec<WireEvent>,
    },
    /// The lines that were taken out (from 1, both included, as they stood before), their text,
    /// and the events.
    Deleted {
        lines: (usize, usize),
        text: String,
        events: Vec<WireEvent>,
    },
    /// The file is gone from the disk: the events, whose `file_deleted` names it.
    FileDeleted {
        events: Vec<WireEvent>,
    },
    /// The file has its new path: the events, whose `file_renamed` names both paths.
    Renamed {
        events: Vec<WireEvent>,
    },
    Saved {
        events: Vec<WireEvent>,
    },
    Discarded {
        events: Vec<WireEvent>,
    },
    /// The connected sessions, in order of number.
    Sessions(Vec<WireSession>),
    /// A document, as `Watch` and `DocumentText` answer it: each block as it is now, top first.
    Document(WireDocument),
    /// The block that `AddBlock` made, as it is now.
    BlockAdded {
        block: WireBlock,
    },
    Stopped,
}

/// Why a request was not done. `reason` is the name of the workspace's refusal in `snake_case`
/// (`node_changed`, `read_again`, `unsaved`, ...) or `bad_node`, the one `protocol` gives itself.
/// `text` says it in plain words. `now` is the node as it is now, for `node_changed`; `files`
/// are the unsaved files, for `unsaved`, and the files that were saved, for `saved_in_part`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireRefusal {
    pub reason: String,
    pub text: String,
    pub now: Option<WireNodeNow>,
    pub files: Vec<String>,
}

/// The one reply to a request.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reply {
    Ok(Answer),
    Refused(WireRefusal),
}

impl Reply {
    /// Whether the core stops after sending this reply: only for `Ok(Stopped)`.
    ///
    /// ```
    /// use sorcerer_ide::protocol::messages::{Answer, Reply};
    /// assert!(Reply::Ok(Answer::Stopped).ends_serving());
    /// assert!(!Reply::Ok(Answer::Saved { events: vec![] }).ends_serving());
    /// ```
    pub fn ends_serving(&self) -> bool {
        matches!(self, Reply::Ok(Answer::Stopped))
    }
    /// Whether the core keeps a connection open after this reply to `first`, the connection's first
    /// request: only for a `Watch` answered `Ok`. Every other connection is closed after its one
    /// reply.
    ///
    /// ```
    /// use sorcerer_ide::protocol::messages::{Answer, Reply, Request, WireDocument};
    /// let watch = Request::Watch { document: "main".to_string() };
    /// let main = WireDocument { name: "main".to_string(), blocks: vec![] };
    /// assert!(Reply::Ok(Answer::Document(main.clone())).keeps_the_connection_open(&watch));
    /// let text = Request::DocumentText { document: "main".to_string() };
    /// assert!(!Reply::Ok(Answer::Document(main)).keeps_the_connection_open(&text));
    /// ```
    pub fn keeps_the_connection_open(&self, first: &Request) -> bool {
        matches!(first, Request::Watch { .. }) && matches!(self, Reply::Ok(_))
    }
}

/// Why a request could not be sent, or the core could not serve.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LinkError {
    /// No core is serving.
    NoCore,
    /// Another core is already serving.
    AlreadyServing,
    /// The core did not answer in time.
    NoAnswer,
    /// This link does not exist on this system.
    NotOnThisSystem,
    /// The link failed, with the system's message.
    Broken(String),
}
