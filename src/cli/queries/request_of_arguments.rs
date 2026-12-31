//! The command line as a protocol request.
//!
//! `sorcerer-ide read src/a.rs 106@5613ed51.76887934`, typed from `/r/src` in a repository rooted
//! at `/r`, becomes the request to read node 106 of `src/a.rs`; typed from `/r/src/platform`, the
//! file `../kernel/text.rs` becomes `src/kernel/text.rs`. Nothing here touches the disk: paths
//! are resolved by their text alone.

use std::path::{Component, Path, PathBuf};

use clap::{ArgGroup, Parser, Subcommand, error::ErrorKind};

use crate::agents::Ticket;
use crate::protocol::messages::{Request, WireBeside, WireNode, WirePlace};
use crate::workspace::ShortForm;

/// Where the person stands: the repository's root and the folder they typed the command in, both
/// absolute (the caller makes them canonical).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Standing {
    pub root: PathBuf,
    pub here: PathBuf,
}

/// How many versions `history` lists at most.
const VERSIONS_LISTED: usize = 100;

/// What the command line asks the program to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Invocation {
    /// Run the core, for the repository holding `folder` (or the current folder).
    Serve { folder: Option<PathBuf> },
    /// Connect an agent to the running core, over standard input and output.
    ///
    /// With a `ticket` the core itself started that agent, and knows its session by it.
    Tools { ticket: Option<Ticket> },
    /// Send one request. When `stdin_needed` is true the request's `text` is empty and the caller
    /// fills it with [`request_with_input`].
    Send {
        request: Request,
        stdin_needed: bool,
    },
}

/// Turns the arguments (without the program's name) into what to do.
///
/// A mistake in the arguments is `Err` with the usage text to print. What asks for help is for [`help_text`], which is
/// to be asked first.
///
/// ```
/// use std::path::PathBuf;
/// use sorcerer_ide::cli::queries::request_of_arguments::{Invocation, Standing, request_of_arguments};
/// use sorcerer_ide::protocol::messages::Request;
///
/// let standing = Standing { root: PathBuf::from("/r"), here: PathBuf::from("/r/src") };
/// let arguments = vec!["save".to_string(), "a.rs".to_string()];
/// assert_eq!(
///     request_of_arguments(&arguments, &standing),
///     Ok(Invocation::Send {
///         request: Request::SaveFile { file: Some("src/a.rs".to_string()) },
///         stdin_needed: false,
///     })
/// );
/// ```
pub fn request_of_arguments(
    arguments: &[String],
    standing: &Standing,
) -> Result<Invocation, String> {
    let parsed = Arguments::try_parse_from(words_of(arguments));
    parsed
        .map_err(|error| error.to_string())
        .and_then(|parsed| invocation_of_command(parsed.command, standing))
}

/// The text to print where the arguments ask for help or for the version, which is so in any folder, also in one that is
/// in no repository. `None` for any other arguments.
///
/// ```
/// use sorcerer_ide::cli::queries::request_of_arguments::help_text;
/// assert!(help_text(&["--version".to_string()]).unwrap().starts_with("sorcerer-ide "));
/// assert_eq!(help_text(&["status".to_string()]), None);
/// ```
pub fn help_text(arguments: &[String]) -> Option<String> {
    let error = Arguments::try_parse_from(words_of(arguments)).err()?;
    let is_help = matches!(
        error.kind(),
        ErrorKind::DisplayHelp | ErrorKind::DisplayVersion
    );
    is_help.then(|| error.to_string())
}

/// The text a node gets from standard input: the input without one final line break (`\n` or
/// `\r\n`), because a node's text does not end with one.
///
/// ```
/// use sorcerer_ide::cli::queries::request_of_arguments::new_text_of_standard_input;
/// assert_eq!(new_text_of_standard_input("x\n"), "x");
/// assert_eq!(new_text_of_standard_input("x\r\n"), "x");
/// assert_eq!(new_text_of_standard_input("x\n\n"), "x\n");
/// ```
pub fn new_text_of_standard_input(input: &str) -> String {
    let without_newline = input.strip_suffix('\n').unwrap_or(input);
    let without_return = if without_newline.len() < input.len() {
        without_newline
            .strip_suffix('\r')
            .unwrap_or(without_newline)
    } else {
        without_newline
    };
    without_return.to_string()
}

/// The request with the text read from standard input put in it: through
/// [`new_text_of_standard_input`] for a replace, which drops one final line end because a node's
/// text has none, and exactly as read for an insert or a create, whose text is whole lines. Any
/// other request is given back as it is.
///
/// ```
/// use sorcerer_ide::cli::queries::request_of_arguments::request_with_input;
/// use sorcerer_ide::protocol::messages::Request;
///
/// let create = Request::CreateFile { file: "src/new.rs".to_string(), text: String::new() };
/// assert_eq!(
///     request_with_input(create, "fn a() {}\n"),
///     Request::CreateFile { file: "src/new.rs".to_string(), text: "fn a() {}\n".to_string() }
/// );
/// ```
pub fn request_with_input(request: Request, input: &str) -> Request {
    match request {
        Request::ReplaceNode { file, node, .. } => Request::ReplaceNode {
            file,
            node,
            text: new_text_of_standard_input(input),
        },
        Request::InsertNode { file, beside, .. } => Request::InsertNode {
            file,
            beside,
            text: input.to_string(),
        },
        Request::CreateFile { file, .. } => Request::CreateFile {
            file,
            text: input.to_string(),
        },
        other => other,
    }
}

#[derive(Parser)]
#[command(name = "sorcerer-ide", version, about = "The Sorcerer IDE core")]
struct Arguments {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Run the core for this repository.
    Serve { folder: Option<PathBuf> },
    /// Connect an agent to the running core over standard input and output (an agent starts
    /// this; see .mcp.json).
    Tools {
        /// The ticket that the core gave to a program that it started itself; nobody types it.
        #[arg(long)]
        task: Option<String>,
    },
    /// Stop the core; refused while anything is unsaved unless --discard.
    Stop {
        #[arg(long)]
        discard: bool,
    },
    /// List the files with unsaved edits.
    Status,
    /// List the nodes of a file.
    Nodes {
        file: String,
        #[arg(long)]
        kind: Option<String>,
        /// Only nodes within these lines, as `<from>-<to>`.
        #[arg(long)]
        lines: Option<String>,
    },
    /// Print the text of a node, written `position@version.hash`.
    Read { file: String, node: String },
    /// Replace a node's text with the standard input.
    Replace { file: String, node: String },
    /// Put the standard input beside a node, on lines of its own.
    #[command(group(ArgGroup::new("place").required(true).multiple(false)))]
    Insert {
        file: String,
        /// Put it directly above this node, written `position@version.hash`.
        #[arg(long, group = "place")]
        before: Option<String>,
        /// Put it directly below this node, written `position@version.hash`.
        #[arg(long, group = "place")]
        after: Option<String>,
    },
    /// Delete a node, with its doc comment and attributes.
    Delete { file: String, node: String },
    /// Make a new file from the standard input; it is not on the disk until it is saved.
    Create { file: String },
    /// Delete a file from the disk, at once; the node is the file's own.
    DeleteFile { file: String, node: String },
    /// Give a file a new path, on the disk at once.
    Rename { file: String, to: String },
    /// Write a file, or every unsaved file, to the disk.
    Save { file: Option<String> },
    /// Drop a file's unsaved edits.
    Discard { file: String },
    /// List the coding-agent sessions connected now.
    Sessions,
    /// Print a document: each of its blocks with its text as it is now.
    Document {
        /// The document's name; `main` when none is given.
        #[arg(default_value = "main")]
        name: String,
    },
    /// List what agents changed and nobody has reviewed yet. It is accepted or rejected in the window.
    Review,
    /// List the versions of the definition on a line, or of the file where the line is in none.
    History {
        /// The line, written `<file>:<line>`, such as `src/a.rs:36`.
        place: String,
    },
    /// Add the whole lines of a node to a document as a block.
    Add {
        file: String,
        /// The node, written `position@version.hash`.
        node: String,
        /// Put the block below the others; it goes above them when this is left out.
        #[arg(long)]
        bottom: bool,
        /// The document to add it to.
        #[arg(long, default_value = "main")]
        document: String,
    },
    /// Take a block out of a document; refused for the last block of a file with unsaved edits.
    Remove {
        /// The block's number, as `document` prints it.
        block: u64,
        /// The document to take it out of.
        #[arg(long, default_value = "main")]
        document: String,
    },
}

fn words_of(arguments: &[String]) -> impl Iterator<Item = String> {
    std::iter::once("sorcerer-ide".to_string()).chain(arguments.iter().cloned())
}

fn invocation_of_command(command: Command, standing: &Standing) -> Result<Invocation, String> {
    let file = |typed: &str| file_from_root(typed, standing);
    let sends = |request| Invocation::Send {
        request,
        stdin_needed: false,
    };
    match command {
        Command::Serve { folder } => Ok(Invocation::Serve { folder }),
        Command::Tools { task } => Ok(Invocation::Tools {
            ticket: task.as_deref().map(ticket_of_text).transpose()?,
        }),
        Command::Stop { discard } => Ok(sends(Request::Stop { discard })),
        Command::Status => Ok(sends(Request::UnsavedFiles)),
        Command::Nodes {
            file: typed,
            kind,
            lines,
        } => Ok(sends(Request::Nodes {
            file: file(&typed),
            kind,
            lines: lines.as_deref().map(lines_of_text).transpose()?,
        })),
        Command::Read { file: typed, node } => Ok(sends(Request::ReadNode {
            file: file(&typed),
            node: node_of_text(&node)?,
        })),
        Command::Replace { file: typed, node } => Ok(needs_input(Request::ReplaceNode {
            file: file(&typed),
            node: node_of_text(&node)?,
            text: String::new(),
        })),
        Command::Insert {
            file: typed,
            before,
            after,
        } => Ok(needs_input(Request::InsertNode {
            file: file(&typed),
            beside: beside_of_text(before.as_deref(), after.as_deref())?,
            text: String::new(),
        })),
        Command::Delete { file: typed, node } => Ok(sends(Request::DeleteNode {
            file: file(&typed),
            node: node_of_text(&node)?,
        })),
        Command::DeleteFile { file: typed, node } => Ok(sends(Request::DeleteFile {
            file: file(&typed),
            node: node_of_text(&node)?,
        })),
        Command::Rename { file: typed, to } => Ok(sends(Request::RenameFile {
            file: file(&typed),
            to: file(&to),
        })),
        Command::Create { file: typed } => Ok(needs_input(Request::CreateFile {
            file: file(&typed),
            text: String::new(),
        })),
        Command::Save { file: typed } => Ok(sends(Request::SaveFile {
            file: typed.as_deref().map(file),
        })),
        Command::Discard { file: typed } => Ok(sends(Request::DiscardEdits { file: file(&typed) })),
        Command::Sessions => Ok(sends(Request::Sessions)),
        Command::Document { name } => Ok(sends(Request::DocumentText { document: name })),
        Command::Review => Ok(sends(Request::ToReview)),
        Command::History { place } => {
            let (typed, line) = place_of_text(&place)?;
            Ok(sends(Request::HistoryOfLine {
                file: file(typed),
                line,
                most: VERSIONS_LISTED,
            }))
        }
        Command::Add {
            file: typed,
            node,
            bottom,
            document,
        } => Ok(sends(Request::AddBlock {
            document,
            file: file(&typed),
            node: Some(node_of_text(&node)?),
            at: None,
            place: place_of_flag(bottom),
        })),
        Command::Remove { block, document } => Ok(sends(Request::RemoveBlock { document, block })),
    }
}

/// A request whose `text` the caller fills from standard input.
fn needs_input(request: Request) -> Invocation {
    Invocation::Send {
        request,
        stdin_needed: true,
    }
}

/// Where `add` puts a block: below the others with `--bottom`, else above them.
fn place_of_flag(bottom: bool) -> WirePlace {
    if bottom {
        WirePlace::Bottom
    } else {
        WirePlace::Top
    }
}

/// The one of `--before` and `--after` that was given, as a place. The command line's group has
/// seen to it that exactly one is.
fn beside_of_text(before: Option<&str>, after: Option<&str>) -> Result<WireBeside, String> {
    match (before, after) {
        (Some(node), None) => Ok(WireBeside::Before(node_of_text(node)?)),
        (None, Some(node)) => Ok(WireBeside::After(node_of_text(node)?)),
        _ => Err("give one of --before and --after".to_string()),
    }
}

/// `30-40` as the lines `(30, 40)`.
fn lines_of_text(text: &str) -> Result<(usize, usize), String> {
    let bad =
        || format!("`{text}` is not a range of lines: write it as <from>-<to>, such as 30-40");
    let (from, to) = text.split_once('-').ok_or_else(bad)?;
    Ok((
        from.parse().map_err(|_| bad())?,
        to.parse().map_err(|_| bad())?,
    ))
}

/// The ticket of 32 hex digits. The answer does not repeat what is wrong, as it may be most of a ticket.
fn ticket_of_text(text: &str) -> Result<Ticket, String> {
    Ticket::read(text).ok_or_else(|| "--task takes 32 hex digits".to_string())
}

/// `src/a.rs:36` as the file, as it was typed, and its line 36.
fn place_of_text(text: &str) -> Result<(&str, usize), String> {
    let place = text.rsplit_once(':').and_then(|(file, line)| {
        let line = line.parse().ok().filter(|line| *line > 0)?;
        (!file.is_empty()).then_some((file, line))
    });
    place.ok_or_else(|| {
        format!("`{text}` is not a place: write it as <file>:<line>, such as src/a.rs:36")
    })
}

/// `106@5613ed51.76887934` as a node. The digits themselves are for the workspace to judge.
fn node_of_text(text: &str) -> Result<WireNode, String> {
    let form = ShortForm::parse(text).ok_or_else(|| {
        format!(
            "`{text}` is not a node: write it as <position>@<version>.<hash>, such as 106@5613ed51.76887934"
        )
    })?;
    Ok(WireNode {
        position: form.position,
        version: form.version.to_string(),
        hash: form.hash.to_string(),
    })
}

/// A file as typed, as a path from the root with `/` between its parts. A path that climbs above
/// the root keeps its leading `..` parts, so the workspace refuses it.
///
/// From `/r/src`, `../../x` is `../x`.
fn file_from_root(typed: &str, standing: &Standing) -> String {
    let path = resolved_parts(&standing.here.join(typed));
    let root = resolved_parts(&standing.root);
    let shared = root.iter().zip(&path).take_while(|(a, b)| a == b).count();
    let climbs = std::iter::repeat_n("..".to_string(), root.len() - shared);
    climbs
        .chain(path[shared..].iter().cloned())
        .collect::<Vec<_>>()
        .join("/")
}

/// The named parts of an absolute path, with `.` dropped and each `..` removing the part before
/// it. Nothing is read from the disk, so a link in the path is not followed.
fn resolved_parts(path: &Path) -> Vec<String> {
    path.components().fold(Vec::new(), |mut parts, component| {
        match component {
            Component::Normal(part) => parts.push(part.to_string_lossy().into_owned()),
            Component::ParentDir => {
                parts.pop();
            }
            _ => {}
        }
        parts
    })
}
