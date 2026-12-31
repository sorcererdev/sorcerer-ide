//! The `tool_text` query of the tool server feature: the words of each answer, written for an
//! agent.

use std::collections::BTreeMap;

use crate::definitions::queries::find::FoundRows;
use crate::definitions::{FoundLine, FoundRow, Rest, What};
use crate::tool_server::Tool;
use crate::tool_server::queries::buffer_text::{BufferAnswer, buffer_text};
use crate::workspace::queries::nodes::NodesFound;
use crate::workspace::queries::unsaved_files::UnsavedFile;
use crate::workspace::{Author, Event, FilePath, NodeLine, NodeNow, ReadAgain, Refusal, short_id};

/// The most nodes `nodes` lists. A longer answer is counted by kind instead, so that one call
/// stays well under the size Claude Code cuts a tool's answer at.
const MOST_NODES_LISTED: usize = 200;

/// The most rows that `find` and `search` tell.
const MOST_ROWS_TOLD: usize = 50;

/// The most bytes that those rows have together. Rows of plain text have 8 KB or less; only odd names and long paths come
/// near this.
const MOST_BYTES_TOLD: usize = 20_000;

/// The most characters of a name, a path or a line in a row. The node ids are never cut.
const LONGEST_TOLD: usize = 160;

/// The most files that are named as not read.
const MOST_FILES_NAMED: usize = 3;

/// What is said below rows where a text was longer than that.
const IS_CUT: &str = "what ends in `…` is cut";

/// What is said below the rows when no reading of the repository has ended yet.
const NOT_ALL_READ: &str = "the repository was not read to its end, so there may be more";

/// What the caller asks `tool_text` for: the words of one outcome.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolTextRequest<'a> {
    pub outcome: &'a ToolOutcome,
}

/// How a call to a tool ended, before it is put in words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ToolOutcome {
    /// What `find` found, or the lines that `search` did.
    Found { what: What, found: FoundRows },
    /// The nodes found, and how the call narrowed them.
    Nodes {
        file: FilePath,
        found: NodesFound,
        asked: Narrowing,
    },
    /// The node as `read_node` read it.
    Read(NodeNow),
    /// The change `replace_node` made: the node in the new version, if the replaced node
    /// became one, and the events.
    Replaced {
        node: Option<NodeNow>,
        events: Vec<Event>,
    },
    /// The change `insert_node` made: the lines the text stands on, the text as it landed, the
    /// new nodes and the events.
    Inserted {
        lines: (usize, usize),
        text: String,
        nodes: Vec<NodeLine>,
        events: Vec<Event>,
    },
    /// The lines `delete_node` took out, their text and the events.
    Deleted {
        lines: (usize, usize),
        text: String,
        events: Vec<Event>,
    },
    /// The file `delete_file` deleted.
    FileDeleted { file: FilePath, events: Vec<Event> },
    /// The file `rename_file` moved from `file` to `to`.
    Renamed {
        file: FilePath,
        to: FilePath,
        events: Vec<Event>,
    },
    /// The new file `create_file` made at `file`: its own node and the events.
    Created {
        file: FilePath,
        node: Box<NodeLine>,
        events: Vec<Event>,
    },
    /// What `save_file` did to `file`: no events when there was nothing to save.
    Saved { file: FilePath, events: Vec<Event> },
    /// The files with unsaved edits.
    Unsaved(Vec<UnsavedFile>),
    /// What `blocks`, `add_blocks` or `remove_blocks` did.
    Buffer(BufferAnswer),
    /// The session was not given this tool.
    NotAllowed(Tool),
    /// An argument that is missing, unknown or of the wrong type.
    Faulty(ArgumentFault),
    /// The workspace refused.
    Refused(Refusal),
}

/// How a call to `nodes` narrowed its answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Narrowing {
    pub kind: Option<String>,
    pub lines: Option<(usize, usize)>,
}

/// What is wrong with the arguments of a call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ArgumentFault {
    /// The tool needs `argument` and it was not given.
    Missing { tool: Tool, argument: &'static str },
    /// The tool takes no argument called `argument`.
    Unknown { tool: Tool, argument: String },
    /// `argument` must be text and is not.
    NotText { argument: &'static str },
    /// `lines` is not two whole numbers.
    NotTwoNumbers,
    /// `given` is not a node id such as `106@5613ed51.76887934`.
    NotANodeId { given: String },
    /// `insert_node` was given both `before` and `after`, or neither.
    NotOnePlace,
    /// `given` is nothing that `find` can look for.
    NotAKindToFind { given: String },
    /// `search` was given a text with a line end in it, which no line has.
    MoreThanOneLine,
    /// `blocks` of `add_blocks` is not a list of a file, a node and a reason each.
    NotCodeToShow,
    /// `blocks` of `remove_blocks` is not a list of whole numbers.
    NotBlockNumbers,
}

impl ToolOutcome {
    /// Whether the agent is told no: it is not allowed, its arguments are wrong, or the
    /// workspace refused. The text is then what to do next.
    pub fn is_refusal(&self) -> bool {
        match self {
            ToolOutcome::NotAllowed(_) | ToolOutcome::Faulty(_) | ToolOutcome::Refused(_) => true,
            ToolOutcome::Buffer(answer) => answer.is_refusal(),
            _ => false,
        }
    }
}

/// The `tool_text` query: the words of one outcome, written for an agent, who reads them and
/// calls again. It says what to call next by the tool's name.
///
/// With the replace of the example (`now` of version A, commented), the words are `changed, not
/// saved. The node is now 106@82d8e9cc.89d5d34a`. For the same replace from a stale id they are
/// `the node changed since you read it. It is now:`, then the node as `read_node` gives it.
///
/// ```
/// use sorcerer_ide::tool_server::queries::tool_text::{ToolOutcome, ToolTextRequest, tool_text};
/// use sorcerer_ide::workspace::Refusal;
///
/// let outcome = ToolOutcome::Refused(Refusal::Closed);
/// assert_eq!(
///     tool_text(&ToolTextRequest { outcome: &outcome }),
///     "the core is stopping. Nothing was done."
/// );
/// ```
pub fn tool_text(request: &ToolTextRequest<'_>) -> String {
    match request.outcome {
        ToolOutcome::Found { what, found } => found_text(*what, found),
        ToolOutcome::Nodes { file, found, asked } => nodes_text(file, found, asked),
        ToolOutcome::Read(now) => node_now_text(now),
        ToolOutcome::Replaced { node, .. } => replaced_text(node.as_ref()),
        ToolOutcome::Inserted {
            lines, text, nodes, ..
        } => inserted_text(*lines, text, nodes),
        ToolOutcome::Deleted { lines, text, .. } => deleted_text(*lines, text),
        ToolOutcome::Created { file, node, .. } => created_text(file, node),
        ToolOutcome::FileDeleted { file, .. } => format!("deleted {file}"),
        ToolOutcome::Renamed { file, to, .. } => format!("renamed {file} to {to}"),
        ToolOutcome::Saved { file, events } => saved_text(file, events),
        ToolOutcome::Unsaved(files) => unsaved_text(files),
        ToolOutcome::Buffer(answer) => buffer_text(answer),
        ToolOutcome::NotAllowed(tool) => {
            format!("this session may not call `{}`.", tool.name())
        }
        ToolOutcome::Faulty(fault) => fault_text(fault),
        ToolOutcome::Refused(refusal) => refusal_text(refusal),
    }
}

// --- nodes ---

fn nodes_text(file: &FilePath, found: &NodesFound, asked: &Narrowing) -> String {
    let listing = nodes_listing(&found.lines, asked);
    match found.typed_broken_by {
        Some(author) => format!("{}\n{listing}", one_node_text(file, author)),
        None => listing,
    }
}

/// What `nodes` says above the one line of a file typed broken.
fn one_node_text(file: &FilePath, author: Author) -> String {
    let not_parsing = Refusal::NotParsing {
        file: file.clone(),
        author: Some(author),
    };
    typed_broken_text(&not_parsing, "Until it parses, the file is one node.")
}

/// What is said of a file typed broken: that it does not parse and who changed it last, that they
/// may still be typing, and then `what_next`.
fn typed_broken_text(not_parsing: &Refusal, what_next: &str) -> String {
    format!(
        "{} Somebody may still be typing. {what_next}",
        not_parsing.text()
    )
}

fn nodes_listing(found: &[NodeLine], asked: &Narrowing) -> String {
    if found.is_empty() {
        return "no nodes there. Try another kind or other lines, or call `nodes` with the file \
                alone."
            .to_string();
    }
    if found.len() <= MOST_NODES_LISTED {
        return listed_text(found);
    }
    counted_text(found, asked)
}

/// One line per node: the id, right-aligned so that the `@`s stand under each other, the kind, the
/// lines and the first line of the node, two spaces between the columns.
fn listed_text(found: &[NodeLine]) -> String {
    let width = found
        .iter()
        .map(|line| short_id(&line.id).len())
        .max()
        .unwrap_or(0);
    let lines: Vec<String> = found.iter().map(|line| listed_line(line, width)).collect();
    lines.join("\n")
}

fn listed_line(line: &NodeLine, id_width: usize) -> String {
    format!(
        "{:>id_width$}  {}  lines {}-{}  {}",
        short_id(&line.id),
        line.kind,
        line.lines.0,
        line.lines.1,
        line.first_line
    )
}

/// The count of nodes in place of the list, and how to narrow it. For 6,320 nodes: `6,320 nodes.
/// Narrow by kind or by lines. 1,122 identifier, 642 field_identifier, …`.
fn counted_text(found: &[NodeLine], asked: &Narrowing) -> String {
    let total = with_commas(found.len());
    match (&asked.kind, asked.lines) {
        (None, None) => format!(
            "{total} nodes. Narrow by kind or by lines. {}",
            counts_by_kind(found)
        ),
        (None, Some((first, last))) => format!(
            "{total} nodes on lines {first}-{last}. Narrow by kind as well. {}",
            counts_by_kind(found)
        ),
        (Some(kind), None) => format!("{total} {kind} nodes. Narrow by lines as well."),
        (Some(kind), Some((first, last))) => {
            format!("{total} {kind} nodes on lines {first}-{last}. Narrow to fewer lines.")
        }
    }
}

/// Every kind with its count, most frequent first and, among equals, by name:
/// `60 block, 60 function_item, 1 source_file`.
fn counts_by_kind(found: &[NodeLine]) -> String {
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for line in found {
        *counts.entry(line.kind.as_str()).or_default() += 1;
    }
    let mut counts: Vec<(&str, usize)> = counts.into_iter().collect();
    counts.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
    let counts: Vec<String> = counts
        .into_iter()
        .map(|(kind, count)| format!("{} {kind}", with_commas(count)))
        .collect();
    counts.join(", ")
}

/// The number with a comma before each group of three digits: 6320 is `6,320`.
fn with_commas(number: usize) -> String {
    let digits = number.to_string();
    let mut grouped = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    grouped
}

// --- find and search ---

/// The rows, 50 at most, and below them what is missing from them or cut.
fn found_text(what: What, found: &FoundRows) -> String {
    let told = rows_that_fit(what, &found.rows);
    let rows = if told.is_empty() {
        nothing_found_text(what).to_string()
    } else {
        rows_text(what, told)
    };
    let is_cut = told.iter().any(has_a_text_too_long);
    let are_more = found.rest == Rest::LeftOut || told.len() < found.rows.len();
    let below = [
        is_cut.then(|| IS_CUT.to_string()),
        are_more.then(|| more_text(what, told.len())),
        (!found.not_read.is_empty()).then(|| not_read_text(&found.not_read)),
        (!found.complete).then(|| NOT_ALL_READ.to_string()),
    ];
    each_on_a_line([rows].into_iter().chain(below.into_iter().flatten()))
}

/// The first rows, as many as an answer may have: 50, or fewer where those would be over 20,000 bytes. One always fits.
fn rows_that_fit(what: What, rows: &[FoundRow]) -> &[FoundRow] {
    let most = rows.len().min(MOST_ROWS_TOLD);
    (1..=most)
        .rev()
        .map(|count| &rows[..count])
        .find(|told| rows_text(what, told).len() <= MOST_BYTES_TOLD)
        .unwrap_or_default()
}

fn rows_text(what: What, rows: &[FoundRow]) -> String {
    match what {
        What::Definitions | What::Files => each_on_a_line(rows.iter().map(named_row_text)),
        What::Lines => each_on_a_line(rows.chunk_by(|a, b| a.file == b.file).map(lines_of_a_file)),
    }
}

fn has_a_text_too_long(row: &FoundRow) -> bool {
    let piece = row.line.as_ref().map(|line| line.piece.as_str());
    let texts = [row.name.as_str(), row.file.as_str()].into_iter();
    texts.chain(piece).any(is_too_long)
}

pub(super) fn each_on_a_line(texts: impl Iterator<Item = String>) -> String {
    texts.collect::<Vec<String>>().join("\n")
}

fn nothing_found_text(what: What) -> &'static str {
    match what {
        What::Definitions => "no definition has that name.",
        What::Files => "no file has that name.",
        What::Lines => "no line has that text.",
    }
}

/// `more than 50: give a longer text`, where `told` is how many rows stand above it.
fn more_text(what: What, told: usize) -> String {
    let what_to_give = match what {
        What::Definitions | What::Files => "more of the name",
        What::Lines => "a longer text",
    };
    format!("more than {told}: give {what_to_give}")
}

/// Three of the files at most: `could not be read just now, so what is found in them may be old or missing: src/a.rs,
/// src/b.rs, src/c.rs and 2 more`.
fn not_read_text(files: &[FilePath]) -> String {
    let named = files.iter().take(MOST_FILES_NAMED);
    let named: Vec<String> = named.map(|file| shown(file.as_str())).collect();
    let others = match files.len() - named.len() {
        0 => String::new(),
        others => format!(" and {others} more"),
    };
    let them = if files.len() == 1 { "it" } else { "them" };
    format!(
        "could not be read just now, so what is found in {them} may be old or missing: {}{others}",
        named.join(", ")
    )
}

/// `fn FixedClock::now  src/platform/adapters/fixed_clock.rs  106@5613ed51.76887934`, or the path alone for a file.
fn named_row_text(row: &FoundRow) -> String {
    let file = shown(row.file.as_str());
    match &row.node {
        Some(node) => format!(
            "{} {}  {file}  {}",
            row.word,
            shown(&row.name),
            short_id(node)
        ),
        None => file,
    }
}

/// The path of the file that `rows` are all of, and its lines below that. What they are in stands once for lines that
/// follow each other in the same definition:
///
/// ```text
/// src/platform/adapters/fixed_clock.rs
///   35: fn now(&self) -> SystemTime {
///   36: self.time
///       in fn FixedClock::now, node 106@5613ed51.76887934
/// ```
fn lines_of_a_file(rows: &[FoundRow]) -> String {
    let file = rows.first().map(|row| shown(row.file.as_str()));
    let in_one_definition = rows.chunk_by(|a, b| a.node == b.node);
    each_on_a_line(
        file.into_iter()
            .chain(in_one_definition.map(lines_and_what_is_around_them)),
    )
}

fn lines_and_what_is_around_them(rows: &[FoundRow]) -> String {
    let lines: Vec<&FoundLine> = rows.iter().filter_map(|row| row.line.as_ref()).collect();
    let told = lines
        .iter()
        .map(|line| format!("  {}: {}", line.number, shown(&line.piece)));
    let around = rows.first().map(|row| match &row.node {
        Some(node) => format!(
            "in {} {}, node {}",
            row.word,
            shown(&row.name),
            short_id(node)
        ),
        // Not all the lines as one range: two that are far from each other may have the whole file between them.
        None => {
            let first = lines.first().map_or(0, |line| line.number);
            format!("in no definition: use `nodes` with `lines` such as [{first}, {first}]")
        }
    });
    each_on_a_line(told.chain(around.map(|around| format!("      {around}"))))
}

/// A name, a path or a line as an answer tells it: on one line, and with 160 characters at most and then `…` where it was
/// longer.
///
/// A file may have a character in it that begins a new line without being its line end, such as a lone `\r` or U+2028.
/// What stands behind that would look like a row of the answer. So each of those is shown as `�`, and a tab as a blank.
pub(super) fn shown(text: &str) -> String {
    let told = text
        .chars()
        .take(LONGEST_TOLD)
        .map(|character| match character {
            '\t' => ' ',
            '\u{2028}' | '\u{2029}' => char::REPLACEMENT_CHARACTER,
            _ if character.is_control() => char::REPLACEMENT_CHARACTER,
            _ => character,
        });
    let cut = is_too_long(text).then_some('…');
    told.chain(cut).collect()
}

fn is_too_long(text: &str) -> bool {
    text.chars().nth(LONGEST_TOLD).is_some()
}

// --- one node ---

/// The node's id and lines, then its text below.
fn node_now_text(now: &NodeNow) -> String {
    format!(
        "{}  lines {}-{}\n{}",
        short_id(&now.id),
        now.lines.0,
        now.lines.1,
        now.text
    )
}

fn replaced_text(node: Option<&NodeNow>) -> String {
    match node {
        Some(now) => format!("changed, not saved. The node is now {}", short_id(&now.id)),
        None => "changed, not saved. The new text is not one node of the same kind, so the id \
                 leads nowhere: call `nodes` for fresh ids."
            .to_string(),
    }
}

// --- new code and new files ---

/// The lines the text stands on, the new nodes when there are any, and the text as it landed:
///
/// ```text
/// inserted at lines 37-43, not saved. The new nodes:
/// 185@6710f452.0010e6bb  attribute_item  lines 37-37  #[test]
/// 188@6710f452.27c6dc82  function_item  lines 38-43  fn two_fixed_clocks_set_to_one_time_agree() {
/// as it landed:
/// #[test]
/// ...
/// ```
fn inserted_text(lines: (usize, usize), text: &str, nodes: &[NodeLine]) -> String {
    let said = format!("inserted at lines {}-{}, not saved.", lines.0, lines.1);
    let listed = if nodes.is_empty() {
        said
    } else {
        format!("{said} The new nodes:\n{}", listed_text(nodes))
    };
    format!("{listed}\nas it landed:\n{text}")
}

/// The lines taken out and their text: `deleted line 9, not saved:` for one line,
/// `deleted lines 45-50, not saved:` for more, then the text.
fn deleted_text(lines: (usize, usize), text: &str) -> String {
    let place = if lines.0 == lines.1 {
        format!("line {}", lines.0)
    } else {
        format!("lines {}-{}", lines.0, lines.1)
    };
    format!("deleted {place}, not saved:\n{text}")
}

/// `created src/new.rs, not saved. The file is 0@6c751d0e.4671137c (16 lines)`.
fn created_text(file: &FilePath, node: &NodeLine) -> String {
    let (first, last) = node.lines;
    let count = last + 1 - first;
    let lines = if count == 1 {
        "1 line".to_string()
    } else {
        format!("{count} lines")
    };
    format!(
        "created {file}, not saved. The file is {} ({lines})",
        short_id(&node.id)
    )
}

// --- saving ---

fn saved_text(file: &FilePath, events: &[Event]) -> String {
    if events.is_empty() {
        format!("nothing to save in {file}")
    } else {
        format!("saved {file}")
    }
}

fn unsaved_text(files: &[UnsavedFile]) -> String {
    if files.is_empty() {
        return "nothing unsaved".to_string();
    }
    let lines: Vec<String> = files.iter().map(unsaved_line).collect();
    lines.join("\n")
}

fn unsaved_line(unsaved: &UnsavedFile) -> String {
    if unsaved.disk_moved {
        format!("{}  unsaved, and changed on disk", unsaved.file)
    } else {
        format!("{}  unsaved", unsaved.file)
    }
}

// --- what is wrong with a call ---

fn fault_text(fault: &ArgumentFault) -> String {
    match fault {
        ArgumentFault::Missing { tool, argument } => {
            format!("`{}` needs `{argument}`.", tool.name())
        }
        ArgumentFault::Unknown { tool, argument } => {
            format!(
                "`{}` takes no `{argument}`. {}",
                tool.name(),
                what_the_tool_takes(*tool)
            )
        }
        ArgumentFault::NotText { argument } => format!("`{argument}` must be text."),
        ArgumentFault::NotTwoNumbers => "`lines` must be two whole numbers, the first and last \
                                         line, such as [35, 37]."
            .to_string(),
        ArgumentFault::NotANodeId { given } => format!(
            "`{given}` is not a node id. Copy one from `nodes`, such as 106@5613ed51.76887934."
        ),
        ArgumentFault::MoreThanOneLine => {
            "`text` is looked for within one line, and this one has a line end. Give a text that is on one line."
                .to_string()
        }
        ArgumentFault::NotOnePlace => {
            "`insert_node` needs one place: give either `before` or `after`.".to_string()
        }
        ArgumentFault::NotAKindToFind { given } => {
            let kinds = Tool::KINDS_TO_FIND.map(|kind| format!("`{kind}`"));
            format!("`what` is {}, and not `{given}`.", kinds.join(" or "))
        }
        ArgumentFault::NotCodeToShow => {
            "`blocks` must be a list such as [{\"file\": \"src/main.rs\", \"node\": \"106@5613ed51.76887934\", \
             \"why\": \"reads the time\"}]. Each has `file` and `why`, and `node` for less than the whole file."
                .to_string()
        }
        ArgumentFault::NotBlockNumbers => {
            "`blocks` must be a list of block numbers, such as [3, 7].".to_string()
        }
    }
}

/// `It takes `file`, `kind`, `lines`.`, or `It takes no arguments.`
fn what_the_tool_takes(tool: Tool) -> String {
    let names: Vec<String> = tool
        .arguments()
        .iter()
        .map(|name| format!("`{name}`"))
        .collect();
    if names.is_empty() {
        "It takes no arguments.".to_string()
    } else {
        format!("It takes {}.", names.join(", "))
    }
}

// --- the workspace's refusals ---

/// The refusal in the words an agent needs: what happened and the call that goes on. Every
/// variant is named, so a new one does not compile until it is placed here.
pub(super) fn refusal_text(refusal: &Refusal) -> String {
    match refusal {
        Refusal::PathOutsideTheRoot { path } => format!(
            "`{path}` is not a path inside the repository. Give the path from its root, such as \
             `src/main.rs`."
        ),
        Refusal::NodeChanged { now } => format!(
            "the node changed since you read it. It is now:\n{}",
            node_now_text(now)
        ),
        Refusal::ReadAgain(why) => read_again_text(*why),
        Refusal::NodeGone => "the node is gone; call `nodes` again.".to_string(),
        Refusal::NoSuchNode => "that version has no such node; call `nodes` again.".to_string(),
        Refusal::TwoVersionsFit { start } => {
            format!("two versions of the file start with `{start}`; give the id with more digits.")
        }
        Refusal::NothingBesideTheRoot => {
            "nothing can be put beside a file's root, or deleted in its place. Give a node inside \
             it; to change the whole file, replace the file's own node; to delete the file, use \
             `delete_file`."
                .to_string()
        }
        Refusal::NodeInsideTheFile { file } => format!(
            "that node is inside {file}. To delete the node, use `delete_node`; to delete the \
             file, give its own node: call `nodes` with kind `file`."
        ),
        Refusal::BreaksTheParse => {
            "the change would leave the file with a parse error. Nothing was changed. If the text has \
             several lines, check that every later line carries the indent it is to have in the \
             file."
                .to_string()
        }
        Refusal::EmptyText => "the new text is empty. Nothing was changed.".to_string(),
        Refusal::ChangedOnDisk { file } => format!(
            "{file} changed on disk since it was opened, so nothing was done. Only the person \
             can settle this, with `sorcerer-ide discard {file}`."
        ),
        Refusal::NotParsing { .. } => typed_broken_text(
            refusal,
            "Try again shortly; if it stays broken, read the file as one node (ask nodes for the \
             kind file) and replace it whole.",
        ),
        Refusal::Closed => "the core is stopping. Nothing was done.".to_string(),
        Refusal::EditorsOwn { .. } => refusal.text(),
        Refusal::PathIntoGit { .. }
        | Refusal::AnotherSpelling { .. }
        | Refusal::NoSuchFile { .. }
        | Refusal::AlreadyThere { .. }
        | Refusal::SharesALine { .. }
        | Refusal::ChangesANodeBeside { .. }
        | Refusal::LandsElsewhere { .. }
        | Refusal::NotUtf8 { .. }
        | Refusal::TextChanged { .. }
        | Refusal::NoSuchRange { .. }
        | Refusal::EditsOverlap { .. }
        | Refusal::ChangedSince { .. }
        | Refusal::EditNotKept { .. }
        | Refusal::Unsaved { .. }
        | Refusal::Disk { .. }
        // `find` and `search` give it, where the repository's files could never be listed.
        | Refusal::FilesNotListed { .. }
        | Refusal::SavedInPart { .. } => refusal.text(),
    }
}

fn read_again_text(why: ReadAgain) -> String {
    match why {
        ReadAgain::ChangedOutside => {
            "the file changed outside the editor; call `nodes` again for a fresh id."
        }
        ReadAgain::GuessedInsideAReplace => {
            "the node was followed through a replace only by a guess; call `nodes` again for a \
             fresh id."
        }
        ReadAgain::VersionNotKept => {
            "that version of the file is no longer kept; call `nodes` again for a fresh id."
        }
        ReadAgain::NotANodeOfItsVersion => {
            "that id names no node of the file as it was then; call `nodes` again for a fresh id."
        }
    }
    .to_string()
}
