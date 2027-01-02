//! The messages of the protocol: plain data, a request, its reply, and the pushes that a watching
//! connection gets between replies. They hold no rule; the
//! encoding is the link adapter's business. They derive `serde` so that an adapter can write them
//! as JSON, with `snake_case` names and, for a request, its kind in the `ask` field.
//!
//! This file has no generator: it is a public file beside `main.rs`, which the feature's
//! generators do not make.

use std::collections::BTreeSet;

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
    Watch {
        document: String,
        /// Whether the connection can read a `progress` push. A window from before those leaves it out, and would close its
        /// connection on one.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        progress: bool,
    },
    /// The document `document` as it is now; `main` is always there, any other name is refused
    /// until it was opened.
    DocumentText { document: String },
    /// Add the whole lines of a node to a document as a block.
    /// With no `node` it is the whole file as it is now. Where a block shows the lines already nothing is added, and where
    /// the lines hold blocks of the document the new one takes their place. With `at`, a place in those lines, a block that
    /// shows that place is given in any case. It is refused as `text_changed` when the file has another text by now.
    AddBlock {
        document: String,
        file: String,
        #[serde(default)]
        node: Option<WireNode>,
        #[serde(default)]
        at: Option<WireByteInFile>,
        place: WirePlace,
    },
    /// Make edits in the blocks of a document, all of them or none, as part of one undo. `group` is
    /// the number a reply gave for the undo they belong to; `null`, or left out, starts a new one.
    TypeInBlocks {
        document: String,
        edits: Vec<WireBlockEdit>,
        group: Option<u64>,
    },
    /// Take the newest group of typed edits of a document back.
    Undo { document: String },
    /// Make the edits that the last undo took back again.
    Redo { document: String },
    /// Write each file of a document that has unsaved edits to the disk.
    SaveDocument { document: String },
    /// Write what is unsaved of the notes to the disk, and no source file whose code they show. It is answered with
    /// `DocumentSaved`. Read as JSON: `{"ask":"save_notes"}`.
    SaveNotes,
    /// Look at every file the core holds, as the disk may have changed. It is answered at once, and what
    /// the looks find is pushed to every client that watches. Read as JSON: `{"ask":"look_at_the_disk"}`.
    LookAtTheDisk,
    /// What a window asked from before the notes had blocks: the file that they were in then. It is refused in every case,
    /// with the reason `older_window`, as such a window would take a block for a line. Read as JSON: `{"ask":"open_notes"}`.
    OpenNotes,
    /// What a window asked from when a block of the notes could be under another. It is refused in every case too, as
    /// such a window reads a depth in each. Read as JSON: `{"ask":"open_note_blocks"}`.
    OpenNoteBlocks,
    /// Have the document `notes` show the person's notes, one block for each. Those of an older core become
    /// blocks first. The document is read or watched as any other then. Read as JSON: `{"ask":"open_flat_notes"}`.
    OpenFlatNotes,
    /// Make an empty text, question or task in the document `notes`, where the cursor is: in the block `at`, or in none. It
    /// is answered with `BlockAdded`, and its block was there before where an empty one became what is made. Read as JSON:
    /// `{"ask":"make_block_here","at":3,"what":"a_question"}`.
    MakeBlockHere {
        #[serde(default)]
        at: Option<u64>,
        what: WireToMake,
    },
    /// Put code into the document `notes` as a block there, where the cursor is: in the block `at`, or in none. It is the
    /// whole lines of a node, or the whole file with no `node`. With `byte`, a place in those lines, the answer says where in
    /// the block that is. It is answered with `BlockAdded`. Where those lines are there already nothing is added, and where a
    /// part of them is it is refused as `a_part_is_shown`. Read as JSON:
    /// `{"ask":"put_code_here","at":3,"file":"src/clock.rs","node":{"position":113,"version":"f5742195","hash":"5ba67b5e"}}`.
    PutCodeHere {
        #[serde(default)]
        at: Option<u64>,
        file: String,
        #[serde(default)]
        node: Option<WireNode>,
        #[serde(default)]
        byte: Option<WireByteInFile>,
    },
    /// Take a block out of a document. Read as JSON:
    /// `{"ask":"remove_block","document":"main","block":1}`.
    RemoveBlock { document: String, block: u64 },
    /// Take every block out of a document at once, which one `Undo` takes back. Read as JSON:
    /// `{"ask":"remove_all_blocks","document":"main"}`.
    RemoveAllBlocks { document: String },
    /// Move a block one place, with the exchange that it is in, which one `Undo` takes back. At the end of the list it is
    /// refused as `nowhere_to_move`. Read as JSON: `{"ask":"move_block","document":"notes","block":3,"to":"up"}`.
    MoveBlock {
        document: String,
        block: u64,
        to: WireDirection,
    },
    /// Close a block to its header, or open it again. It is no step that an `Undo` takes back. A block of the
    /// code buffer has no header to close to, and is refused as `has_no_role`. Read as JSON:
    /// `{"ask":"close_block","document":"notes","block":3,"closed":true}`.
    CloseBlock {
        document: String,
        block: u64,
        closed: bool,
    },
    /// Show the blocks again that a block took the place of, a whole file as `AddBlock` with no `node` makes one, and take
    /// that block out. Where there is none of them to show it is refused as `nothing_to_go_back_to`. Read as JSON:
    /// `{"ask":"shrink_block","document":"main","block":3}`.
    ShrinkBlock { document: String, block: u64 },
    /// Say which block the cursor of this window is in, `None` where it is in none, as in an empty document. The core uses it
    /// for one thing: no agent takes that block out. Only a connection that watches `document` may say it; any other is
    /// refused as `not_shown_there`. Until it is said on a connection, no agent takes any block out of the document. Read as
    /// JSON: `{"ask":"cursor_in","document":"main","block":3}`.
    CursorIn {
        document: String,
        block: Option<u64>,
    },
    /// The smallest definition around a byte of a block's text, to ask a person whether it is to go. The text is
    /// named as `WireBlockEdit` names it. Read as JSON:
    /// `{"ask":"definition_at","document":"main","block":1,"version":"f5742195","last_change":0,"byte":44}`.
    DefinitionAt {
        document: String,
        block: u64,
        version: String,
        last_change: u64,
        #[serde(default)]
        finding: u64,
        byte: usize,
    },
    /// Delete a definition, by the file and the node that `DefinitionAt` gave. It is one group of the document's
    /// history, and `Undo` brings the text back with the blocks that went. It is refused as `node_changed` when the lines
    /// that go have not the text of `lines_hash`, which `DefinitionAt` gave too.
    DeleteDefinition {
        document: String,
        file: String,
        node: WireNode,
        lines_hash: String,
    },
    /// The files of the repository, to pick one from.
    Files,
    /// The nodes of a file that a person may add to a document.
    NodesToAdd { document: String, file: String },
    /// The definitions, the files or the lines of the repository that have what was typed. Read as JSON:
    /// `{"ask":"find","what":"definitions","typed":"now clock"}`.
    Find { what: WireWhat, typed: String },
    /// What is in each of these folders and no deeper, and what is defined in each of these files, for a tree of them. The
    /// root is the folder `""`. More than 256 paths are refused as `too_many_paths`. The core answers as many as it can in a
    /// moment, at least one, and leaves the others out, to be asked for again. Read as JSON:
    /// `{"ask":"inside","folders":["","src"],"files":["src/lib.rs"]}`.
    Inside {
        folders: Vec<String>,
        files: Vec<String>,
    },
    /// The versions of the smallest definition around a byte of a block's text, the newest first and `most` at most. The text
    /// is named as `WireBlockEdit` names it. Read as JSON:
    /// `{"ask":"history","document":"main","block":1,"version":"f5742195","last_change":0,"byte":44,"most":100}`.
    History {
        document: String,
        block: u64,
        version: String,
        last_change: u64,
        #[serde(default)]
        finding: u64,
        byte: usize,
        most: usize,
    },
    /// The same for a line of a file, counted from 1. Read as JSON:
    /// `{"ask":"history_of_line","file":"src/a.rs","line":36,"most":100}`.
    HistoryOfLine {
        file: String,
        line: usize,
        most: usize,
    },
    /// The whole text of one version, by the `id` that `History` gave, with what it changed. Read as JSON:
    /// `{"ask":"version_lines","version":"9f…"}`, with its 64 digits.
    VersionLines { version: String },
    /// Puts the text of the version `id` in place of the definition, as one step of the history of `document` that is not
    /// saved. The place is the one that `History` was asked with, and `seen` is what came with its answer: where the
    /// definition has another text by now it is refused as `changed_since_read`, and nothing is typed. Read as JSON:
    /// `{"ask":"bring_back","document":"main","block":1,"version":"f5742195","last_change":0,"byte":44,"seen":"3c…",
    /// "id":"9f…"}`, on one line.
    ///
    /// Only a window asks for this: the command line and the agents' tools have no way to.
    BringBack {
        document: String,
        block: u64,
        version: String,
        last_change: u64,
        #[serde(default)]
        finding: u64,
        byte: usize,
        seen: String,
        id: String,
    },
    /// All that agents changed and no person has reviewed, by the agents that did it.
    ToReview,
    /// The rows are reviewed from now on, as the person has read them and agrees. No text changes.
    Accept { rows: Vec<WireRowSeen> },
    /// Puts back what the rows stand for: their old lines as one step of the history of `document`, and a file that
    /// was made, deleted or renamed as it was before, at once and as no step.
    Reject {
        document: String,
        rows: Vec<WireRowSeen>,
    },
    /// Start an agent on `instruction`, 1 to 4,096 bytes that are not only blanks, at `range` of a block's text: what is
    /// selected, or an empty range for the cursor alone. The text is named as `WireBlockEdit` names it. Read as JSON:
    /// `{"ask":"give_task","document":"main","block":1,"version":"5613ed51","last_change":0,"finding":0,
    /// "range":[44,44],"instruction":"make now monotonic"}`, on one line.
    ///
    /// Only a window asks for this: the command line and the agents' tools have no way to.
    GiveTask {
        document: String,
        block: u64,
        version: String,
        last_change: u64,
        #[serde(default)]
        finding: u64,
        range: (usize, usize),
        instruction: String,
    },
    /// Start an agent that answers a question and changes nothing: it gets only the tools that read. It is asked and answered
    /// as `GiveTask` is. A request of its own, as an older core knows none of it and refuses it: given as a task with a mark,
    /// the question would be one that may change code there. Read as JSON:
    /// `{"ask":"ask_question","document":"main","block":1,"version":"5613ed51","last_change":0,"finding":0,
    /// "range":[44,44],"instruction":"why now"}`, on one line.
    ///
    /// Only a window asks for this too.
    AskQuestion {
        document: String,
        block: u64,
        version: String,
        last_change: u64,
        #[serde(default)]
        finding: u64,
        range: (usize, usize),
        instruction: String,
    },
    /// Start an agent on `instruction` where the window shows no code: there is no place to name, and the agent is told so.
    /// It is answered as `GiveTask` is. A request of its own, so that an older core refuses it in words that the window knows.
    /// Read as JSON: `{"ask":"give_at_no_code","asked":"a_change","instruction":"show me the clock"}`.
    ///
    /// Only a window asks for this too.
    GiveAtNoCode {
        asked: WireAsked,
        instruction: String,
    },
    /// Start an agent on a block of the document `notes`, a question or a task that is open or failed, by its number. The
    /// agent is given its text as the core has it, with all that the person has in the editor. It is answered as `GiveTask`
    /// is. The role of the
    /// block says from then on that an agent is at work, and later what came of it. Read as JSON:
    /// `{"ask":"give_block","block":3}`.
    ///
    /// Only a window asks for this too.
    GiveBlock { block: u64 },
    /// Show in the document `main` what the agent offered that worked on the block `block` of the notes, or whose answer that
    /// block is. It is one step of `main`, which one `Undo` takes back. It is answered with `OfferedShown`, and refused as
    /// `nothing_offered` where nothing was. Read as JSON: `{"ask":"show_offered","block":4}`.
    ShowOffered { block: u64 },
    /// Have the agent of a task stop. What it changed stays. Read as JSON: `{"ask":"stop_task","task":2}`.
    StopTask { task: u64 },
    /// Take a task that is over out of the list. What its agent changed stays to review.
    ForgetTask { task: u64 },
    /// Stop the core; refused while anything is unsaved unless `discard` is true.
    Stop { discard: bool },
}

/// What the agent of a task is to do: change something, or answer and change nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WireAsked {
    AChange,
    AnAnswer,
}

/// What a person makes in the notes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WireToMake {
    AText,
    AQuestion,
    ATask,
}

/// Which way a block is moved: it changes places with the block, or the whole exchange, that is right above it or right
/// below it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WireDirection {
    Up,
    Down,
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

/// A node that a person may add to a document: its `lines` are the whole lines that a block of it
/// would show, and `in_block` is the block of the document that is in its way, `null` when it can be
/// added.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireNodeToAdd {
    pub node: WireNode,
    pub kind: String,
    pub lines: (usize, usize),
    pub first_line: String,
    pub in_block: Option<u64>,
}

/// What a person looks for in the repository.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WireWhat {
    Definitions,
    Files,
    /// The lines of every file that have the typed text.
    Lines,
}

/// A definition or a file that has what was typed. With `now` typed it is, on one line,
/// `{"name":"FixedClock::now","word":"fn","file":"src/platform/adapters/fixed_clock.rs","node":{…},
/// "in_name":[[12,15]],"in_file":[]}`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireFound {
    /// The name with the one around it. For a line it is that of the smallest definition around it. Empty for a file, and
    /// for a line that is in none.
    pub name: String,
    /// What it is, in the language's own word: `fn`, `impl`, `section`. Empty where `name` is.
    pub word: String,
    pub file: String,
    /// The node that `AddBlock` is to be given: `null` for a whole file.
    pub node: Option<WireNode>,
    /// The bytes of `name` that are what was typed, each stretch from its first byte to the one after its last.
    pub in_name: Vec<(usize, usize)>,
    /// The bytes of `file` that are.
    pub in_file: Vec<(usize, usize)>,
    /// The line, where `lines` were looked for.
    #[serde(default)]
    pub line: Option<WireFoundLine>,
    /// Whether it is a file that Git ignores.
    #[serde(default)]
    pub ignored: bool,
}

/// A line that has what was typed. With `self.time` typed it is, on one line, `{"number":36,"at":{"version":"5613ed51…",
/// "byte":1028},"piece":"self.time","in_piece":[[0,9]]}`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireFoundLine {
    /// Counted from 1.
    pub number: usize,
    /// Where the first match begins.
    pub at: WireByteInFile,
    /// The line without the blanks at its ends, or 200 characters of it with the first match among them.
    pub piece: String,
    /// The bytes of `piece` that are what was typed.
    pub in_piece: Vec<(usize, usize)>,
}

/// A place in one text of a file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireByteInFile {
    /// The version of that text.
    pub version: String,
    /// Counted from the start of the file.
    pub byte: usize,
}

/// A folder and what is in it. `src` with a folder and a file is, on one line, `{"path":"src","is":"there","entries":[
/// {"name":"kernel","is":"folder","ignored":false,"leads_to":null},
/// {"name":"lib.rs","is":"file","ignored":false,"leads_to":null}],"more":0,"reason":null}`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireFolder {
    /// As it was asked for; empty for the root.
    pub path: String,
    /// `there`, `gone` when no folder is there, or `refused`.
    pub is: String,
    /// The folders first, then the files and the links, each by name: 1,000 at most. Empty unless `is` is `there`.
    pub entries: Vec<WireEntry>,
    /// How many more the folder has.
    pub more: usize,
    /// Why it is refused, for a person to read.
    pub reason: Option<String>,
}

/// One thing in a folder.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireEntry {
    /// Its own name, such as `lib.rs`.
    pub name: String,
    /// `folder`, `file` or `link`.
    pub is: String,
    /// Whether Git ignores it.
    pub ignored: bool,
    /// For a link where it leads, in its own words, such as `../shared/a.rs`.
    pub leads_to: Option<String>,
}

/// A file and what is defined in it. `src/a.rs` with one function is, on one line, `{"file":"src/a.rs","is":"listed",
/// "definitions":[{"node":{…},"word":"fn","name":"now","lines":[1,3]}],"reason":null}`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireFileInside {
    /// As it was asked for.
    pub file: String,
    /// `listed`, `does_not_parse`, `has_none` for a language without definitions and a text over 2 MB, `gone` or `refused`.
    pub is: String,
    /// In the order of the file. Empty unless `is` is `listed`.
    pub definitions: Vec<WireDefinitionInside>,
    /// Why it is refused, for a person to read.
    pub reason: Option<String>,
}

/// One definition of a file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireDefinitionInside {
    /// The node that `AddBlock` is to be given.
    pub node: WireNode,
    /// What it is, in the language's own word: `fn`, `impl`, `section`.
    pub word: String,
    /// Its own name, such as `now`. One whose lines are within another's is inside that one.
    pub name: String,
    /// Its first and last lines, counted from 1, with its doc comment and its attributes.
    pub lines: (usize, usize),
}

/// A definition that may be deleted, with all that the question about it names. The node of `now` in version A is
/// `{"file":"src/agents/internals/adapters/system_clock.rs","node":{…},"name":"now","word":"fn","lines":[35,37],
/// "lines_hash":"…"}`, on one line.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireDefinition {
    pub file: String,
    /// What `DeleteDefinition` is to be given.
    pub node: WireNode,
    pub name: String,
    /// What it is, in the language's own word: `fn`, `impl`, `section`.
    pub word: String,
    /// The first and the last line that go with it, counted from 1.
    pub lines: (usize, usize),
    /// The hash of the text of those lines. `None` when it shares a line with other code, and so cannot be deleted.
    pub lines_hash: Option<String>,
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
/// or `"bottom"`, or `{"below":3}` for right below block 3.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WirePlace {
    Top,
    Bottom,
    /// Right below the block of this number.
    Below(u64),
}

/// A block of a document as it is now. The whole file `fixed_clock.rs` in version A is block 1,
/// kind `file`, first line `//! The fixed clock: the test double of the clock port.`, `state`
/// `shown`, `lines` `(1, 38)`, its 1,046 bytes in `text`, and `version` `5613ed51` followed by
/// the other 24 digits.
///
/// `state` is `shown` (the text is there), `unreadable` (the bytes at the file's path are not UTF-8
/// text) or `lost` (the block's node is not found in its file, or the file is gone, or a folder
/// stands at its path). Only a shown block has `text`. For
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
    /// The number of the last change to the file that `text` holds, and 0 when the file was never
    /// changed. An edit of this text names it, as the file may have one version more than once.
    pub last_change: u64,
    /// The number of the last finding that the block went through, and 0 when it went through none. A
    /// finding looks for the nodes of a file's blocks again, and may move the edges of a block without a
    /// change to the file. An edit of this text names it too.
    #[serde(default)]
    pub finding: u64,
    pub unsaved: bool,
    /// The first and the last line of each run of lines of the whole file that agents wrote and no person has
    /// reviewed, as in the push `to_review`. It and `taken_out` are empty where the review stands at another change
    /// than `text`, as its lines are then those of another text. What is left to review is pushed after the change.
    #[serde(default)]
    pub to_review: Vec<(usize, usize)>,
    /// The line of the file below each place where agents only took lines out.
    #[serde(default)]
    pub taken_out: Vec<usize>,
    /// Left out for a block that no agent brought.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub brought: Option<Box<WireBrought>>,
    /// Left out for a block of the code buffer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<Box<WireRole>>,
}

/// Who brought a block and why, where that was an agent:
/// `{"by":"task 1  show the clock","task":1,"why":"reads the time"}`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireBrought {
    /// The agent's name as the core that it called had it, in one line.
    pub by: String,
    /// The number of its task, while the core knows one of that agent. A core started since does not.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task: Option<u64>,
    /// In the agent's words: one line of at most 120 characters.
    pub why: String,
}

/// What a block is in a document for work with agents. A text is `{"kind":"text"}`, the answer to block 2 is
/// `{"kind":"answer","of":2}`, and a question that an agent could not answer is
/// `{"kind":"question","state":"failed","at":1798571100,"why":"claude ended with no answer","place":{"file":"src/a.rs","lines":[35,37]}}`.
///
/// The kind and the state are words, as the `state` of a block is, so a window reads a list that has one from a newer core.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireRole {
    /// `text`, `question`, `task`, `answer` or `code`.
    pub kind: String,
    /// The question or the task that an answer is to, or whose agent changed this code. Left out for all else.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub of: Option<u64>,
    /// Whether the block is closed to its header. The list has its text all the same. Left out where it is open.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub closed: bool,
    /// `open`, `at_work`, `done` or `failed`, for a question and a task only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<String>,
    /// When that state began, in whole seconds since the start of 1970, UTC. Not for `open`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<u64>,
    /// What went wrong, for a person to read. For `failed` only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
    /// Left out where it was asked at no code, and for a kind that is not asked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<WirePlaceAsked>,
    /// How many definitions and files its agent had changed when it ended. Left out where that is none.
    #[serde(default, skip_serializing_if = "is_none")]
    pub changed: usize,
    /// How many places in the code its agent offered to show. Left out where that is none. `ShowOffered` shows them.
    #[serde(default, skip_serializing_if = "is_none")]
    pub offered: usize,
    /// How much its agent was told when it was last given. Left out where it never was.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sent: Option<WireSent>,
}

fn is_none(count: &usize) -> bool {
    *count == 0
}

/// The bytes of all that an agent was told, and when, in whole seconds since the start of 1970, UTC:
/// `{"bytes":5120,"at":1798571100}`. Nothing of the text is in any message.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireSent {
    pub bytes: usize,
    pub at: u64,
}

/// Where in the code something was asked, as the file was then: `{"file":"src/a.rs","lines":[35,37]}`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WirePlaceAsked {
    pub file: String,
    /// The first and the last line, counted from 1.
    pub lines: (usize, usize),
}

/// Where a place is shown that was offered: `{"block":2,"line":35}`. The line is that of its file as it is now, from 1, and the
/// block can begin above it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WirePlaceShown {
    pub block: u64,
    pub line: usize,
}

/// A document: its name and its blocks, top first.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireDocument {
    pub name: String,
    /// The number of the last push of this document's list, `blocks_changed` or `block_lost`, that the
    /// blocks have already. It is 0 before the first. A push with this number or a lower one may still come.
    #[serde(default)]
    pub list: u64,
    pub blocks: Vec<WireBlock>,
}

/// One edit in a block: `text` in place of the bytes `range` of the block's text, as the block was
/// read at `version`, holding the change `last_change` and none later (0 for no change yet).
///
/// `(` typed after `time` in version A of `fixed_clock.rs`, the whole file being block 1, is
/// `{"block":1,"version":"5613ed51","last_change":0,"range":[1037,1037],"text":"("}`. The version
/// may have 8 to 32 digits.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireBlockEdit {
    pub block: u64,
    pub version: String,
    pub last_change: u64,
    /// The `finding` that the block was read with. Left out, it is 0: the text is from before the block's
    /// first finding.
    #[serde(default)]
    pub finding: u64,
    /// The first byte and the one after the last, counted from the block's first byte.
    pub range: (usize, usize),
    pub text: String,
}

/// A part of a change that is inside a block: `text` came in place of the bytes `range` of the
/// block's text. The edits of one change are applied in order, each to what the one before left.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireEdit {
    pub range: (usize, usize),
    pub text: String,
}

/// One change to a block's file, as the block saw it. `number` counts the changes of that file, and
/// a client that has had a number already skips it. `old` and `new` are the file's versions, all 32
/// digits of each, and `lines` are the block's lines after the change. `edits` is empty when the
/// change was all outside the block.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireBlockChange {
    pub block: u64,
    pub number: u64,
    pub old: String,
    pub new: String,
    /// The finding that the ranges of `edits` are counted after, 0 for none. Where it is not that of the
    /// client's copy of the block, the change is not one of that copy's text, and the document is to be
    /// read again.
    #[serde(default)]
    pub finding: u64,
    pub author: String,
    pub edits: Vec<WireEdit>,
    pub lines: (usize, usize),
}

/// The number of the change that typing in `block` made to its file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireMade {
    pub block: u64,
    pub number: u64,
}

/// What became of one file of a document that was saved: the `version` written, or the `refusal`
/// that says why it was not. One of the two is always there.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireSavedFile {
    pub file: String,
    pub version: Option<String>,
    pub refusal: Option<WireRefusal>,
}

/// The rows whose lines were changed by the same agents.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireReviewGroup {
    pub by: Vec<WireAgent>,
    /// By file, and down each file.
    pub rows: Vec<WireReviewRow>,
    /// The number of the task that these rows are of: they were all changed by its agent and no other. `None` for an agent
    /// that has no task, or whose task was forgotten.
    #[serde(default)]
    pub task: Option<u64>,
}

/// A task that a person gave to an agent, as it is now.
///
/// The first task of a core, given with the cursor in `now`, is `{"number":1,"title":"make now monotonic",
/// "file":"src/platform/adapters/fixed_clock.rs","lines":[35,37],"instruction":"make now monotonic",
/// "given_at":1798571100,"state":"working","tool":"nodes","why":null,"words":"","session":3}`, on one line.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireTask {
    pub number: u64,
    /// The first line of the instruction, 64 characters of it at most.
    pub title: String,
    /// Where it was given. It is empty for a task that was given at no code, and `lines` is `(0, 0)` then: they are there all
    /// the same, as a window from before such tasks could not read the list of the tasks without them.
    pub file: String,
    /// The first and the last line that it was given for, as the file was then.
    pub lines: (usize, usize),
    pub instruction: String,
    /// In whole seconds since the start of 1970, UTC.
    pub given_at: u64,
    /// `starting`, `working`, `stopping`, `done`, `stopped` or `failed`.
    pub state: String,
    /// The tool that the agent called last, such as `replace_node`, while the state is `working`.
    pub tool: Option<String>,
    /// Why it failed, in words for the person, such as `not logged in: run claude in a terminal`.
    pub why: Option<String>,
    /// The last that the agent said, 8 KiB of it at most. It is empty until it said something.
    pub words: String,
    /// What the agent does now. It is left out once the task is over, and a core from before the progress never says it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub doing: Option<WireDoing>,
    /// The agent's session, once it is known.
    pub session: Option<u64>,
    /// Whether it stands in the person's notes, on the line whose mark has its number. What became of it is written below
    /// that line.
    #[serde(default)]
    pub noted: bool,
    /// The block of the document `notes` that asks for it. What became of it is in the role of that block, and its answer is
    /// below. A core from before the notes had blocks leaves it out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub in_block: Option<u64>,
}

/// What the agent of a task does now. One that reads a file is `{"is":"calls","tool":"read_node","about":"src/clock.rs"}`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireDoing {
    /// `thinks`, `calls` or `says`.
    pub is: String,
    /// The tool that it calls.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool: Option<String>,
    /// The file, the name or the text that the call names, in 200 characters at most. It comes once the whole call is there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub about: Option<String>,
}

/// What is new of a task whose agent is at work.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireProgress {
    pub task: u64,
    pub doing: WireDoing,
    /// The words are those of before up to this byte, and then `text`.
    pub from: usize,
    pub text: String,
}

impl WireTask {
    /// The task once `progress` was told of it. With the words `A clock can` and `{"from":7,"text":" is"}` they are
    /// `A clock is`. `None` where that does not fit, as it is of other words: the next list has all of them.
    pub fn after(&self, progress: &WireProgress) -> Option<WireTask> {
        let kept = self.words.get(..progress.from)?;
        let calls = self.state == "working" && progress.doing.is == "calls";
        let called = calls.then(|| progress.doing.tool.clone()).flatten();
        Some(WireTask {
            doing: Some(progress.doing.clone()),
            tool: called.or_else(|| self.tool.clone()),
            words: [kept, &progress.text].concat(),
            ..self.clone()
        })
    }
}

/// The versions of one definition, or of one file. That there is none is an answer too, and `why` says why.
///
/// `now` of `fixed_clock.rs`, saved once and changed again, is `{"file":"src/fixed_clock.rs","name":"impl Clock for
/// FixedClock.now","kind":"function","asked_at":1798725900,"now":{"unsaved":true,"changed":[2,1]},"versions":[{…}],
/// "more":false}`, on one line.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireHistory {
    pub file: String,
    /// The definition as it is called in the text of now. It is empty for the file itself.
    pub name: String,
    /// What it is, such as `function`. It is empty where nobody knows.
    pub kind: String,
    /// Says which text the definition had as this was read, for `BringBack`: 32 hex digits. It is empty from a core that
    /// brings nothing back.
    #[serde(default)]
    pub seen: String,
    /// The core's clock at the request, in whole seconds since the start of 1970, UTC, so that `today` can be told.
    pub asked_at: u64,
    /// There when the text of now is in no version.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub now: Option<WireTextNow>,
    /// The newest first.
    pub versions: Vec<WireVersion>,
    /// Whether there are older ones.
    pub more: bool,
    /// Why there is no version, or why the newest changes may be missing, in words for the person.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
}

/// The text of now, which is in no version: `{"unsaved":true,"changed":[2,1]}`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireTextNow {
    /// Whether the file is not saved. The change of one that is saved is on its way to the history.
    pub unsaved: bool,
    /// How many lines came and how many went, from the newest version to it. Left out where that was not counted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub changed: Option<(usize, usize)>,
}

/// One version of a definition: `{"id":"9f…","at":1798725900,"by":"claude-code","how":"by an agent","changed":[2,1]}`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireVersion {
    /// What `VersionLines` is to be given: 64 hex digits.
    pub id: String,
    /// In whole seconds since the start of 1970, UTC.
    pub at: u64,
    /// The name of the person, or of the agent's program. Left out where nobody knows who it was.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<String>,
    /// How it came to be, in words for the person, such as `saved` or `by an agent`.
    pub how: String,
    /// How many lines came and how many went, from the version before. Left out where that was not counted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub changed: Option<(usize, usize)>,
    /// Where the definition was before, when it moved or got another name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub was: Option<WireWas>,
    /// Whether it is a guess that it goes on from the version before.
    #[serde(default)]
    pub guess: bool,
    /// Whether the definition was deleted then.
    #[serde(default)]
    pub gone: bool,
}

/// The place of a definition before it moved: `{"file":"src/b.rs","name":"now"}`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireWas {
    pub file: String,
    pub name: String,
}

/// One line of a version: `{"is":"new","text":"    self.time"}`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireVersionLine {
    pub is: WireLineIs,
    /// Without its line end, and 1,000 characters of it at most.
    pub text: String,
}

/// What a version made of a line.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WireLineIs {
    /// It was there before too.
    Same,
    New,
    /// It was there before, and is no line of this version.
    Gone,
}

/// An agent that changed something. The numbers of the sessions begin again with each run of the core, so session 1 of
/// an earlier run is another agent than session 1 of this one: `of_this_run` and `first_change` tell them apart.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireAgent {
    pub session: u64,
    /// What its client said it is, such as `claude-code 2.1.337`.
    pub client: Option<String>,
    /// When its first change was followed, in whole seconds since the start of 1970, UTC.
    pub first_change: u64,
    pub of_this_run: bool,
}

/// The hunks of one definition, or of what is in none. They are accepted and rejected together.
///
/// Two lines in place of line 36 of version A are a row with the definition `fn` `now`, `lines` `(35, 38)` and one hunk.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireReviewRow {
    pub file: String,
    /// The number of the last change of the file that is in the row, 0 for none. A push `to_review` of the file with a
    /// larger one tells that the file has changed since.
    #[serde(default)]
    pub change: u64,
    pub what: WireRowIs,
    /// The first and the last line of the definition or of the file, or from the first hunk to the last.
    pub lines: (usize, usize),
    /// Down the file. A renamed file has none.
    pub hunks: Vec<WireHunk>,
    /// Goes back with the answer of the person, to say what they have read.
    pub seen: String,
}

/// What the hunks of a row are in.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WireRowIs {
    /// The smallest definition that has them, such as the `fn` `now`.
    Definition { word: String, name: String },
    /// No definition, or a file that does not parse.
    RestOfFile,
    /// A file that an agent made, while no line of it is reviewed.
    NewFile,
    /// A file that an agent deleted. Its one hunk has the lines that it had.
    DeletedFile,
    /// A file that an agent renamed.
    Renamed { from: String },
}

/// Whole lines that agents wrote, `new`, and the reviewed lines that they stand for, `old`. Either may be empty, and
/// each line has its line end.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireHunk {
    pub number: u64,
    /// The line of the file that its first new line is, or that its old lines stood above.
    pub first_line: usize,
    pub new: Vec<String>,
    pub old: Vec<String>,
    /// What a row of this hunk alone would have as its `seen`: a person who has read only this one can accept or reject
    /// it, and nothing else of its definition.
    #[serde(default)]
    pub seen: String,
}

/// A row as a person has read it, to be accepted or rejected: [`WireReviewRow::as_seen`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireRowSeen {
    pub file: String,
    /// The numbers of its hunks, the lowest first. In the row they are in the order of the lines: a hunk that an agent
    /// made later, above another, has the higher number.
    pub hunks: Vec<u64>,
    /// All 32 digits that the row came with.
    pub seen: String,
}

/// A row that could not be turned back, and why.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireRowRefused {
    pub row: WireRowSeen,
    pub refusal: WireRefusal,
}

impl WireReviewRow {
    /// What a person who has read this row says to have read. It is equal to what the core names in its reply once the
    /// row is decided.
    pub fn as_seen(&self) -> WireRowSeen {
        let numbers: BTreeSet<u64> = self.hunks.iter().map(|hunk| hunk.number).collect();
        WireRowSeen {
            file: self.file.clone(),
            hunks: numbers.into_iter().collect(),
            seen: self.seen.clone(),
        }
    }
}

/// Something a command did to a file. `what` is `file_changed` (with `old` and `new`),
/// `file_saved` (with `new` only, the version written), `file_created` (with `new` only),
/// `file_deleted` or `file_unreadable` (with `old` only, the version it held; the second says that the
/// bytes on the disk are no longer UTF-8) or `file_renamed` (with `to` only, the new
/// path; `file` is the old one). Each carries `author`: `person`, `disk` or a session such as
/// `session 1`. The one exception is `file_settled` (with `new` only, the version whose nodes were
/// recorded), which has no author and which no reply carries.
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
    /// It is one that was there before, where that shows the lines already.
    BlockAdded {
        block: WireBlock,
        /// The first byte of the lines that is no blank, counted in the text of `block`: 4 for a block of `now` alone, and
        /// 990 where the whole of version A shows it. With a place `at` in the request it is that place.
        #[serde(default)]
        at: usize,
        /// Whether the block was there before, so that nothing was added.
        #[serde(default)]
        was_there: bool,
    },
    /// `RemoveBlock` took the block `block` out of `document`.
    BlockRemoved {
        document: String,
        block: u64,
    },
    /// `RemoveAllBlocks` took every block out of `document`, or there was none.
    AllBlocksRemoved {
        document: String,
    },
    /// `MoveBlock` moved the block `block` of `document`, and the exchange that it is in.
    BlockMoved {
        document: String,
        block: u64,
    },
    /// The block `block` of `document` is closed to its header now, or open, as `CloseBlock` asked for.
    BlockClosed {
        document: String,
        block: u64,
        closed: bool,
    },
    /// `CursorIn` was noted.
    CursorNoted,
    /// `ShrinkBlock` took the block out, and `shown` came back for it, as they are now, in the order of the document,
    /// top first.
    BlockShrunk {
        document: String,
        shown: Vec<WireBlock>,
    },
    /// The files of the repository, in path order.
    Files(Vec<String>),
    /// The file's own node, and then every node that fills whole lines, in the order of the file.
    NodesToAdd(Vec<WireNodeToAdd>),
    /// What a `Find` found: the best 50 at most, the best first, or the first 200 lines, in the order of the files and of
    /// their lines. `complete` is false until the core has read the
    /// repository once: there may be more, and `ListRead` tells when.
    Found {
        rows: Vec<WireFound>,
        complete: bool,
        /// Whether more were found than `rows` has.
        #[serde(default)]
        more: bool,
    },
    /// What is inside the paths of an `Inside`, the folders first, each in its order. One that is gone or refused says so for
    /// itself. A path that is not in it was not come to: ask for it again. There is always one, if any was named.
    Inside {
        folders: Vec<WireFolder>,
        files: Vec<WireFileInside>,
    },
    /// The edits of `TypeInBlocks` are made. `group` is the undo they are part of, and `made` has the
    /// number of the change in each block's file. `changes` has every change after the ones that the
    /// request named, this one included, for every block of each file typed in: file by file, and oldest
    /// first.
    Typed {
        group: u64,
        made: Vec<WireMade>,
        changes: Vec<WireBlockChange>,
    },
    /// The group `group` was taken back, by these changes. Changes of others that no block had
    /// followed yet are among them.
    Undone {
        group: u64,
        changes: Vec<WireBlockChange>,
        /// The blocks that it shows again, in the order of the document, top first. `BlocksChanged` gives each in full,
        /// and `changes` has nothing of them.
        #[serde(default)]
        shown: Vec<u64>,
        /// The blocks that stay out of the list though the undo is of them, as their text is not there on its
        /// own: it is gone, or a larger block shows it.
        #[serde(default)]
        stayed_away: Vec<u64>,
        /// The blocks that went, where it was a step of an agent: those that it had brought. Empty for a person's own step.
        #[serde(default)]
        went: Vec<u64>,
    },
    /// The group `group` was made again, by these changes, as for `Undone`.
    Redone {
        group: u64,
        changes: Vec<WireBlockChange>,
        #[serde(default)]
        shown: Vec<u64>,
        #[serde(default)]
        stayed_away: Vec<u64>,
        #[serde(default)]
        went: Vec<u64>,
    },
    /// The smallest definition around the byte that `DefinitionAt` asked for. `None` when there is none.
    Definition {
        found: Option<WireDefinition>,
    },
    /// The definition is deleted, as the group `group`, by these changes, as for `Undone`. `lines` are the first
    /// and the last that went. `BlocksChanged` leaves out the blocks that went with it.
    DefinitionDeleted {
        group: u64,
        changes: Vec<WireBlockChange>,
        lines: (usize, usize),
    },
    /// Each file of the document that had unsaved edits, and what became of it.
    DocumentSaved {
        files: Vec<WireSavedFile>,
    },
    /// What is to review: the changes of session 1 alone, those of sessions 1 and 2, and then those of session 2
    /// alone. Rows of earlier runs of the core come before those.
    ToReview {
        groups: Vec<WireReviewGroup>,
    },
    /// What became of the rows to accept. Each is in one of the two.
    Accepted {
        done: Vec<WireRowSeen>,
        /// Those that are not what the person has read any more. Nothing was done to them.
        changed: Vec<WireRowSeen>,
    },
    /// What became of the rows to reject. Each is in one of the three.
    Rejected {
        done: Vec<WireRowSeen>,
        changed: Vec<WireRowSeen>,
        /// The rows of whole files that could not be turned back, and why. They stay to review.
        refused: Vec<WireRowRefused>,
        /// The group that the old lines were typed in, and `None` when no line was.
        group: Option<u64>,
        /// The changes that this brought to the blocks of the document, as for `Typed`.
        changes: Vec<WireBlockChange>,
    },
    /// The files the core holds are about to be looked at.
    Looking,
    /// The task was given, and its program was started.
    TaskGiven {
        task: WireTask,
    },
    /// The task was told to stop, or was over already. A push tells when it is.
    TaskStopping,
    TaskForgotten,
    /// The document `notes` shows the person's notes now.
    NoteBlocksOpen,
    /// What was offered is shown in the document `main`, as `ShowOffered` asked for. `first` says where the first
    /// place is, new or not, and is `None` where none is left. `gone` is how many places are.
    OfferedShown {
        first: Option<WirePlaceShown>,
        gone: usize,
    },
    /// The versions of a definition, for `History` and `HistoryOfLine`.
    History(Box<WireHistory>),
    /// The lines of a version, with how many more there are than these.
    VersionLines {
        lines: Vec<WireVersionLine>,
        more: usize,
    },
    /// The text of a version is in the code again, not saved.
    BroughtBack {
        file: String,
        /// The first line of the definition as it is now, counted from 1.
        line: usize,
        /// The group that it was typed in, and `None` where the code had that text already.
        group: Option<u64>,
        /// The changes that this brought to the blocks of the document, as for `Typed`.
        changes: Vec<WireBlockChange>,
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
    /// let watch = Request::Watch { document: "main".to_string(), progress: true };
    /// let main = WireDocument { name: "main".to_string(), list: 0, blocks: vec![] };
    /// assert!(Reply::Ok(Answer::Document(main.clone())).keeps_the_connection_open(&watch));
    /// let text = Request::DocumentText { document: "main".to_string() };
    /// assert!(!Reply::Ok(Answer::Document(main)).keeps_the_connection_open(&text));
    /// ```
    pub fn keeps_the_connection_open(&self, first: &Request) -> bool {
        matches!(first, Request::Watch { .. }) && matches!(self, Reply::Ok(_))
    }
}

/// What the core tells a connection that watches a document, without being asked. It is one JSON
/// object on one line, as a reply is, and has its kind in the `push` field: a file saved is
/// `{"push":"file_saved","document":"main","file":"src/a.rs","version":"769010e9...","author":"person"}`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "push", rename_all = "snake_case")]
pub enum Push {
    /// The file of one of the document's blocks changed, whoever changed it, also when this very
    /// connection asked for it and has the reply. A file with two blocks gives two of these.
    BlockChanged {
        document: String,
        change: WireBlockChange,
    },
    /// A file that the document has a block of was written to the disk, at `version`.
    FileSaved {
        document: String,
        file: String,
        version: String,
        author: String,
    },
    /// One of the document's blocks is lost: its node is not in its file any more, or the file was
    /// deleted, whoever did it. Its text is gone and it shows as `lost`. A file with two blocks that goes
    /// gives two of these. Once the block's node is found again, `blocks_changed` has the block in full.
    /// `list` is counted with that of `blocks_changed`.
    BlockLost {
        document: String,
        block: u64,
        #[serde(default)]
        list: u64,
    },
    /// The document's blocks changed otherwise than by an edit in them, whoever caused it, also when this
    /// very connection asked for it and has the reply. `order` has the number of each block there is now,
    /// top first, and `blocks` has in full those that are new, were found again after they were lost, are
    /// on other lines or have another label than before, or cannot be read any more. When one of them has
    /// another `finding` than before, every block of its file is there, with that number. With block 2 added
    /// above block 1 it is
    /// `{"push":"blocks_changed","document":"main","list":2,"order":[2,1],"blocks":[{"number":2,...}]}`. A block
    /// whose number is not in `order` is no longer in the document.
    ///
    /// `list` counts these and the lost blocks of the document together, from 1. A client that has the
    /// document at number 4 passes over a push with 4 or less, takes the one with 5, and reads the document
    /// again at 6, as one is missing.
    BlocksChanged {
        document: String,
        #[serde(default)]
        list: u64,
        order: Vec<u64>,
        blocks: Vec<WireBlock>,
        /// The name of the agent that showed or took out blocks, as in `"by":"task 1  show the clock"`. It is left out where
        /// no agent did, and where a person took back what one had done.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        by: Option<String>,
    },
    /// What is to review in `file` may be other than before: somebody changed, made, deleted or renamed it, or accepted
    /// or rejected something there. It goes to every connection that watches, whichever document it watches.
    ///
    /// `lines` has the first and the last line of each run of lines that agents wrote and no person has reviewed, and
    /// `taken_out` the line below each place where they only took lines out, both counted in the text after change
    /// number `change`, 0 for none. Two lines in place of line 36 of version A are
    /// `{"push":"to_review","file":"src/platform/adapters/fixed_clock.rs","change":1,"lines":[[36,37]],"taken_out":[]}`.
    /// Both are empty once all of the file is reviewed.
    ToReview {
        file: String,
        change: u64,
        lines: Vec<(usize, usize)>,
        taken_out: Vec<usize>,
    },
    /// Every task there is now, the oldest first, and how many of them are at work. It goes to every connection that
    /// watches, whichever document it watches: after a change to the tasks, and again after a `Watch` when there are any.
    /// A connection that was told of no tasks has none: what a client knew from another connection is of a core before.
    Tasks {
        working: usize,
        tasks: Vec<WireTask>,
    },
    /// What the agents at work do now, and what they wrote since the last push of the tasks: `{"push":"progress","tasks":
    /// [{"task":2,"doing":{"is":"says"},"from":12,"text":" back"}]}`. Only the tasks with something new are in it. It goes to
    /// every connection that said in its `Watch` that it hears progress, and any other is pushed `tasks` in its place. It
    /// fits the list that was pushed last with each `progress` since.
    Progress { tasks: Vec<WireProgress> },
    /// Other files or other definitions can be found than before, so the answer to a `Find` may be another. It goes to
    /// every connection that watches, whichever document it watches: `{"push":"list_read","what":"definitions"}`. It is
    /// told once the new list is there, also at the end of the first reading. `definitions` says that the lines may be others
    /// too, as a file's text and its definitions are read together: `lines` is never told.
    ListRead { what: WireWhat },
}

impl Push {
    /// Whether the connection of `who` is told of it: only of the document that it watches, and whatever that is of what is
    /// to review, of the tasks and of the list of the repository. Of what an agent writes only one that hears progress is.
    pub fn is_for(&self, who: &WhoWatches) -> bool {
        match self {
            Push::BlockChanged { document, .. }
            | Push::FileSaved { document, .. }
            | Push::BlockLost { document, .. }
            | Push::BlocksChanged { document, .. } => *document == who.document,
            Push::ToReview { .. } | Push::Tasks { .. } | Push::ListRead { .. } => true,
            Push::Progress { .. } => who.progress,
        }
    }

    /// The one of the two that the connection of `who` is told: this one where it is for that, and else `whole`.
    pub fn or_instead<'a>(&'a self, whole: &'a Push, who: &WhoWatches) -> &'a Push {
        if self.is_for(who) { self } else { whole }
    }
}

/// What a connection said of itself in its `Watch`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WhoWatches {
    pub document: String,
    /// Whether it can read a `progress` push.
    pub progress: bool,
}

/// One line from the core on a connection that stays open: a push, or the reply to a request. In JSON
/// they are told apart by the `push` field, which no reply has.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Message {
    Push(Push),
    Reply(Reply),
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
