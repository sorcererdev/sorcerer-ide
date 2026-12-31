//! Refusals: every reason the workspace gives for not doing what it was asked.

use crate::kernel::node_id::NodeId;

use super::author::Author;
use super::file_path::FilePath;
use super::held_node::short_id;
use super::node_now::NodeNow;

/// Why the workspace did not do what it was asked. Nothing is changed by a request that is
/// refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// The path would leave the repository's root, such as `../x.rs` or `/etc/passwd`, or spells
    /// a file another way, such as `./src/a.rs`.
    PathOutsideTheRoot { path: String },
    /// The path goes into `.git`, such as `.git/config`.
    PathIntoGit { path: String },
    /// The path goes into the editor's own folder, such as `.sorcerer-ide/notes.md`. Only a tool of an agent is refused so.
    EditorsOwn { path: FilePath },
    /// The path names a file the disk spells another way, through a link or in another case,
    /// such as `src/A.rs` for `src/a.rs`. One file is one open file, under its own spelling.
    AnotherSpelling { path: FilePath, spelling: FilePath },
    /// There is no file at the path.
    NoSuchFile { file: FilePath },
    /// There is already a file at the path of a file to be made, on the disk or open.
    AlreadyThere { file: FilePath },
    /// The file's bytes are not UTF-8 text.
    NotUtf8 { file: FilePath },
    /// The node the author read is no longer in the file.
    NodeGone,
    /// The node the author read has changed since; `now` is the node as it is now.
    NodeChanged { now: NodeNow },
    /// The node can no longer be followed for certain: the author must read it again.
    ReadAgain(ReadAgain),
    /// Two different versions both start with the digits given.
    TwoVersionsFit { start: String },
    /// The version has no node at the position given.
    NoSuchNode,
    /// Nothing can go on a line of its own beside the node, nor can its lines be deleted, since it
    /// has other code on its first or last line; `around` is its parent. The `u64` of
    /// `const START_OF_2026: u64 = …` is one.
    SharesALine { around: NodeId },
    /// The node is the whole file: nothing stands beside that, and it goes only with the file.
    NothingBesideTheRoot,
    /// A file's delete was given the id of a node inside `file`, not of the file's own node.
    NodeInsideTheFile { file: FilePath },
    /// The change would break the parse of a file that parsed cleanly.
    BreaksTheParse,
    /// The file would still parse, but `node`, which the edit does not touch, would have another
    /// text, in a language where the indent of a line decides what it is part of. In `- a`, `- b`
    /// and `  # note`, an item put before the comment would be indented as it is, and be more of the
    /// word `b`.
    ChangesANodeBeside { node: NodeId },
    /// The file would still parse and every value beside the edit would stay, but part of the new
    /// text would stand in another block than the place asked for, or would take in what stands
    /// beside it. Only in a language where the indent of a line decides what it is part of.
    /// `column`, from 1, is where the first line of the text starts in the file: 7 for an item put
    /// after `      - name: b`, whose second line, `  run: z`, would be beside the jobs of the file.
    LandsElsewhere { column: usize, text: NewText },
    /// The new text is empty.
    EmptyText,
    /// A typed edit cannot be placed in the file as it is now: a change since removed one of its
    /// bytes or put text inside its range, or the version it was measured in is no longer kept.
    /// Edits of one file that name two versions are refused so too.
    TextChanged { file: FilePath },
    /// The version a typed edit was measured in has no such range of whole characters. `é: €` has
    /// neither `0..1`, which splits the `é`, nor `0..99`.
    NoSuchRange { file: FilePath },
    /// Two typed edits of one file reach into each other, such as deletes of `5..10` and `9..12`.
    EditsOverlap { file: FilePath },
    /// A typed edit cannot be taken back, as `author` changed the file where the edit was made:
    /// took out a byte that it put in, or put text between them or where it took bytes out. An edit
    /// that was taken back already is refused so too, with who did that.
    ChangedSince { file: FilePath, author: Author },
    /// The file keeps no typed edit with that number: 10,000 or more changes came after it, the file
    /// went and another was made in its place, or the change was not typed.
    EditNotKept { file: FilePath },
    /// The file parsed before, typed edits broke it, and what was asked needs its nodes. `author`
    /// typed last. With `(` typed after `self.time` in version A, no node inside the file
    /// can be named until the `)` is there too. The file's own node can, to be read, replaced whole
    /// or deleted. There is no `author` when the file did not parse as it was opened: that is only said where a
    /// definition is asked for, as the file is one node then.
    NotParsing {
        file: FilePath,
        author: Option<Author>,
    },
    /// The file changed on the disk while it had unsaved edits, or a file has appeared at the
    /// path of a new one.
    ChangedOnDisk { file: FilePath },
    /// These files have unsaved edits.
    Unsaved { files: Vec<FilePath> },
    /// The disk refused to read, write, remove or rename the file, with the system's message.
    Disk { file: FilePath, message: String },
    /// The disk refused to give the list of the repository's files, with the system's message.
    FilesNotListed { message: String },
    /// The workspace was closed, as the core is stopping: nothing more is done or answered.
    Closed,
    /// A save of several files stopped part-way: the files in `saved` were written, then the
    /// disk refused `file`, and nothing after it was written. The message is the system's, or "a
    /// file has appeared there" when another program made a file at the path of a new one, or
    /// "part of its path is not a folder" when a new one has no folder to be in.
    SavedInPart {
        saved: Vec<FilePath>,
        file: FilePath,
        message: String,
    },
}

/// How long a refused text is, which decides what there is to say of its lines.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NewText {
    OneLine,
    SeveralLines,
}

/// Why a node must be read again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadAgain {
    /// The file changed outside the core, and the node was followed through that change only by
    /// a guess.
    ChangedOutside,
    /// A replace changed the file, and the node was followed through it only by a guess.
    GuessedInsideAReplace,
    /// The version the author read is not among those kept.
    VersionNotKept,
    /// The version is kept, but its node at the id's position has another hash: the file was read
    /// under a name of another language, or the id was mistyped.
    NotANodeOfItsVersion,
}

impl Refusal {
    /// The refusal in plain words, as a person at the command line reads it. `NodeChanged` is
    /// "the node changed since you read it", and `Unsaved` for `src/a.rs` and `src/b.rs` is
    /// "these files have unsaved edits: src/a.rs, src/b.rs".
    pub fn text(&self) -> String {
        match self {
            Refusal::PathOutsideTheRoot { path } => {
                format!("`{path}` is not a path inside the repository.")
            }
            Refusal::PathIntoGit { path } => format!("`{path}` is inside .git, which is not read."),
            Refusal::EditorsOwn { path } => {
                format!("`{path}` is the editor's own, and no tool reads or changes it.")
            }
            Refusal::AnotherSpelling { path, spelling } => {
                format!("`{path}` is another name for `{spelling}`: use `{spelling}`.")
            }
            Refusal::NoSuchFile { file } => format!("no such file: {file}."),
            Refusal::AlreadyThere { file } => format!("there is already a file at {file}."),
            Refusal::NotUtf8 { file } => format!("{file} is not UTF-8 text."),
            Refusal::NodeGone => "the node is gone.".to_string(),
            Refusal::NodeChanged { .. } => "the node changed since you read it.".to_string(),
            Refusal::ReadAgain(why) => why.text(),
            Refusal::TwoVersionsFit { start } => {
                format!("two versions of the file start with `{start}`: type more digits.")
            }
            Refusal::NoSuchNode => "the version has no node at that position.".to_string(),
            Refusal::SharesALine { around } => format!(
                "the node shares its line with other code. Replace the node around it, {}, \
                 instead.",
                short_id(around)
            ),
            Refusal::NothingBesideTheRoot => {
                "nothing can be put beside a file's root, or deleted in its place. Give a node \
                 inside it; to change the whole file, replace the file's own node; to delete the \
                 file, use `delete-file`."
                    .to_string()
            }
            Refusal::NodeInsideTheFile { file } => format!(
                "the node is inside {file}. To delete the node, use `delete`; to delete the file, \
                 give its own node, which `nodes {file} --kind file` lists."
            ),
            Refusal::BreaksTheParse => {
                "the change would leave the file with a parse error.".to_string()
            }
            Refusal::ChangesANodeBeside { node } => format!(
                "the change would make a line beside it part of another node, {}, and change its \
                 value. Replace a node around both instead.",
                short_id(node)
            ),
            Refusal::LandsElsewhere { column, text } => text.lands_elsewhere_text(*column),
            Refusal::EmptyText => "the new text is empty.".to_string(),
            Refusal::TextChanged { file } => {
                format!("the text of {file} changed where this edit was made: read it again.")
            }
            Refusal::NoSuchRange { file } => format!("{file} has no such range of bytes."),
            Refusal::EditsOverlap { file } => format!("two edits of {file} overlap."),
            Refusal::ChangedSince { file, author } => format!(
                "{file} was changed by {author} where this edit was made, so it cannot be taken \
                 back."
            ),
            Refusal::EditNotKept { file } => {
                format!("that edit of {file} can no longer be taken back.")
            }
            Refusal::NotParsing { file, author } => match author {
                Some(author) => {
                    format!("{file} does not parse as it stands; {author} changed it last.")
                }
                None => format!("{file} does not parse as it stands."),
            },
            Refusal::ChangedOnDisk { file } => {
                format!("{file} changed on disk since it was opened.")
            }
            Refusal::Unsaved { files } => {
                format!("these files have unsaved edits: {}", names(files))
            }
            Refusal::Disk { file, message } => format!("the disk refused {file}: {message}."),
            Refusal::FilesNotListed { message } => {
                format!("cannot list the files of this repository: {message}.")
            }
            Refusal::Closed => "the workspace is closed: the core is stopping.".to_string(),
            Refusal::SavedInPart {
                saved,
                file,
                message,
            } => format!(
                "saved {}, then the disk refused {file}: {message}. Nothing after it was saved.",
                names(saved)
            ),
        }
    }

    /// The refusal of a path at which there is a folder, not a file: "the disk refused src: it is
    /// a folder."
    pub fn a_folder(file: &FilePath) -> Refusal {
        Refusal::Disk {
            file: file.clone(),
            message: A_FOLDER.to_string(),
        }
    }

    /// Whether this is the refusal of a path at which there is a folder, as [`Refusal::a_folder`]
    /// makes it: true for `src` in a repository whose `src` is a folder.
    pub fn is_a_folder(&self) -> bool {
        matches!(self, Refusal::Disk { message, .. } if message == A_FOLDER)
    }
}

/// The disk's message for a path at which there is a folder, not a file.
const A_FOLDER: &str = "it is a folder";

impl NewText {
    /// Why a text whose first line starts at `column` is refused, and the way on. Only a text of
    /// several lines can be put right by its indent.
    fn lands_elsewhere_text(self, column: usize) -> String {
        match self {
            NewText::OneLine => format!(
                "the text would land outside the place you gave: in this file the indent of a line \
                 says what it is part of, and at column {column} this line would be part of \
                 another node, or take in the lines below it. Put it beside a node that it is to \
                 stand with, or replace a node around the place."
            ),
            NewText::SeveralLines => format!(
                "part of the text would land outside the place you gave: in this file the indent \
                 of a line says what it is part of. The first line starts at column {column}; give \
                 every later line the indent it is to have in the file. If a line belongs where it \
                 would land, replace a node around the place instead. If the first line itself \
                 belongs elsewhere, put the text beside a node that it is to stand with."
            ),
        }
    }
}

/// The files' paths, with `, ` between them: `src/a.rs, src/b.rs`.
fn names(files: &[FilePath]) -> String {
    let names: Vec<&str> = files.iter().map(FilePath::as_str).collect();
    names.join(", ")
}

impl ReadAgain {
    /// Why, and the way on. `read` refuses the same id for the same reason, so the way on is a
    /// fresh id from the file's nodes: "the file changed outside the editor; list the file's
    /// nodes again (`nodes <file>`) for a fresh id."
    fn text(self) -> String {
        format!("{}; {}", self.reason_text(), list_the_nodes_again_text())
    }

    fn reason_text(self) -> &'static str {
        match self {
            ReadAgain::ChangedOutside => "the file changed outside the editor",
            ReadAgain::GuessedInsideAReplace => {
                "the node was followed through a replace only by a guess"
            }
            ReadAgain::VersionNotKept => "that version of the file is no longer kept",
            ReadAgain::NotANodeOfItsVersion => "the id names no node of the file as it was then",
        }
    }
}

fn list_the_nodes_again_text() -> &'static str {
    "list the file's nodes again (`nodes <file>`) for a fresh id."
}
