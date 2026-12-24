//! The command line as a protocol request.
//!
//! `sorcerer-ide read src/a.rs 106@5613ed51.76887934`, typed from `/r/src` in a repository rooted
//! at `/r`, becomes the request to read node 106 of `src/a.rs`; typed from `/r/src/platform`, the
//! file `../kernel/text.rs` becomes `src/kernel/text.rs`. Nothing here touches the disk: paths
//! are resolved by their text alone.

use std::path::{Component, Path, PathBuf};

use clap::{Parser, Subcommand, error::ErrorKind};

use crate::protocol::messages::{Request, WireNode};
use crate::workspace::ShortForm;

/// Where the person stands: the repository's root and the folder they typed the command in, both
/// absolute (the caller makes them canonical).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Standing {
    pub root: PathBuf,
    pub here: PathBuf,
}

/// What the command line asks the program to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Invocation {
    /// Run the core, for the repository holding `folder` (or the current folder).
    Serve { folder: Option<PathBuf> },
    /// Connect an agent to the running core, over standard input and output.
    Tools,
    /// Send one request. When `stdin_needed` is true the request's `text` is empty and the caller
    /// fills it with [`new_text_of_standard_input`].
    Send {
        request: Request,
        stdin_needed: bool,
    },
    /// Print this help or version text and stop successfully.
    Help(String),
}

/// Turns the arguments (without the program's name) into what to do.
///
/// A mistake in the arguments is `Err` with the usage text to print.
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
    let words = std::iter::once("sorcerer-ide".to_string()).chain(arguments.iter().cloned());
    match Arguments::try_parse_from(words) {
        Ok(parsed) => invocation_of_command(parsed.command, standing),
        Err(error) if is_help_or_version(error.kind()) => Ok(Invocation::Help(error.to_string())),
        Err(error) => Err(error.to_string()),
    }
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
    Tools,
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
    /// Write a file, or every unsaved file, to the disk.
    Save { file: Option<String> },
    /// Drop a file's unsaved edits.
    Discard { file: String },
    /// List the coding-agent sessions connected now.
    Sessions,
}

fn is_help_or_version(kind: ErrorKind) -> bool {
    matches!(kind, ErrorKind::DisplayHelp | ErrorKind::DisplayVersion)
}

fn invocation_of_command(command: Command, standing: &Standing) -> Result<Invocation, String> {
    let file = |typed: &str| file_from_root(typed, standing);
    let sends = |request| Invocation::Send {
        request,
        stdin_needed: false,
    };
    match command {
        Command::Serve { folder } => Ok(Invocation::Serve { folder }),
        Command::Tools => Ok(Invocation::Tools),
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
        Command::Replace { file: typed, node } => Ok(Invocation::Send {
            request: Request::ReplaceNode {
                file: file(&typed),
                node: node_of_text(&node)?,
                text: String::new(),
            },
            stdin_needed: true,
        }),
        Command::Save { file: typed } => Ok(sends(Request::SaveFile {
            file: typed.as_deref().map(file),
        })),
        Command::Discard { file: typed } => Ok(sends(Request::DiscardEdits { file: file(&typed) })),
        Command::Sessions => Ok(sends(Request::Sessions)),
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
