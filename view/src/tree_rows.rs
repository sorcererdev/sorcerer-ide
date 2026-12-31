//! One row of the tree: what it is of, its text as it is drawn, and the mark that says how much of it is in the
//! document.

use std::collections::BTreeMap;

use sorcerer_ide::protocol::messages::{WireBlock, WireDefinitionInside, WireEntry, WireNode};

use crate::columns::cut_to_fit;
use crate::frame::{SideRow, SideRowIs};
use crate::out_of_date::{is_in_the_list, is_up_to_date};

/// The kind of a block that shows a whole file.
const WHOLE_FILE: &str = "file";

/// The columns at the right of a row that its text has not: a blank, the mark, and a blank before the document.
const COLUMNS_FOR_THE_MARK: usize = 3;

/// What a row is of. By this it is found again once the rows are others.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum RowName {
    /// A folder, a file or a link, by its path.
    Path(String),
    /// The definition number `which`, counted from 0, of those in `file` with this `word` and `name`.
    Definition {
        file: String,
        word: String,
        name: String,
        which: usize,
        /// The hash of its text.
        hash: String,
        /// Its number, counted from 0, among those of its word and name that have this hash too.
        which_with_the_hash: usize,
    },
    /// What is said below the folder or the file with this path.
    SaidBelow(String),
}

/// One row of the tree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TreeRow {
    pub name: RowName,
    /// How many rows it is in: 0 for what is in the root.
    pub depth: usize,
    pub is: TreeRowIs,
    pub stands_back: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum TreeRowIs {
    Folder(Fold),
    File(Fold),
    Definition {
        node: WireNode,
        /// Its first and last lines, counted from 1.
        lines: (usize, usize),
    },
    Link {
        leads_to: String,
    },
    /// A row that only says something: `it has no definitions`.
    Said(String),
}

/// Whether what is in a folder or a file is shown below it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Fold {
    Open,
    Closed,
}

/// How much of a row is in the document.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum InTheDocument {
    Nothing,
    Part,
    All,
}

impl InTheDocument {
    fn mark(self) -> Option<char> {
        match self {
            InTheDocument::Nothing => None,
            InTheDocument::Part => Some('◦'),
            InTheDocument::All => Some('●'),
        }
    }
}

impl RowName {
    /// Whether both are of one folder or file, or of one definition with the same text. The second of two with one text
    /// is still the second, as nothing else tells them apart.
    pub(crate) fn is_the_node_of(&self, other: &RowName) -> bool {
        match (self.without_its_rank(), other.without_its_rank()) {
            (Some(one), Some(other)) => one == other,
            _ => self == other,
        }
    }

    /// The file, the word, the name, the hash and the number with that hash.
    fn without_its_rank(&self) -> Option<(&str, &str, &str, &str, usize)> {
        match self {
            RowName::Definition {
                file,
                word,
                name,
                hash,
                which_with_the_hash,
                ..
            } => Some((file, word, name, hash, *which_with_the_hash)),
            RowName::Path(_) | RowName::SaidBelow(_) => None,
        }
    }

    /// Whether both are of one folder or file, or of the definition at one place among those of its name, whatever its text.
    pub(crate) fn has_the_name_of(&self, other: &RowName) -> bool {
        match (self.without_its_text(), other.without_its_text()) {
            (Some(one), Some(other)) => one == other,
            _ => self == other,
        }
    }

    /// The file, the word, the name and the number with that name.
    fn without_its_text(&self) -> Option<(&str, &str, &str, usize)> {
        match self {
            RowName::Definition {
                file,
                word,
                name,
                which,
                ..
            } => Some((file, word, name, *which)),
            RowName::Path(_) | RowName::SaidBelow(_) => None,
        }
    }
}

impl TreeRow {
    /// The row of `entry`, whose path is `path`.
    pub(crate) fn of_an_entry(
        path: String,
        entry: &WireEntry,
        depth: usize,
        fold: Fold,
    ) -> TreeRow {
        let is = match entry.is.as_str() {
            "folder" => TreeRowIs::Folder(fold),
            "link" => TreeRowIs::Link {
                leads_to: entry.leads_to.clone().unwrap_or_default(),
            },
            _ => TreeRowIs::File(fold),
        };
        TreeRow {
            name: RowName::Path(path),
            depth,
            stands_back: entry.ignored || matches!(is, TreeRowIs::Link { .. }),
            is,
        }
    }

    /// The row that says `text` below the folder or the file at `path`.
    pub(crate) fn saying(text: String, path: &str, depth: usize) -> TreeRow {
        TreeRow {
            name: RowName::SaidBelow(path.to_string()),
            depth,
            is: TreeRowIs::Said(text),
            stands_back: true,
        }
    }

    /// The row as it is drawn in a tree of so many `columns`: ` ▾ src`, and `●` or `◦` apart from that.
    pub(crate) fn drawn(&self, blocks: &[WireBlock], columns: usize) -> SideRow {
        let is = if self.stands_back {
            SideRowIs::StandsBack
        } else {
            SideRowIs::Plain
        };
        let Some(room) = columns.checked_sub(COLUMNS_FOR_THE_MARK) else {
            let (text, mark) = (String::new(), None);
            return SideRow { text, is, mark };
        };
        SideRow {
            text: cut_to_fit(&self.indented(room), room),
            is,
            mark: self.in_the_document(blocks).mark(),
        }
    }

    /// Its text behind two blanks for each row that it is in, and one more. In a narrow tree the indentation takes at most
    /// two thirds of the `room`, so that something of each name is seen.
    fn indented(&self, room: usize) -> String {
        let indent = (2 * self.depth).min(room * 2 / 3);
        let sign = match self.is {
            TreeRowIs::Folder(Fold::Open) | TreeRowIs::File(Fold::Open) => '▾',
            TreeRowIs::Folder(Fold::Closed) | TreeRowIs::File(Fold::Closed) => '▸',
            TreeRowIs::Definition { .. } | TreeRowIs::Link { .. } | TreeRowIs::Said(_) => ' ',
        };
        format!(" {}{sign} {}", " ".repeat(indent), self.label())
    }

    /// `clock.rs`, `fn now`, or `shared → ../shared`.
    fn label(&self) -> String {
        let label = match (&self.name, &self.is) {
            (_, TreeRowIs::Said(text)) => text.clone(),
            (RowName::Path(path), TreeRowIs::Link { leads_to }) => {
                format!("{} → {leads_to}", last_name(path))
            }
            (RowName::Path(path) | RowName::SaidBelow(path), _) => last_name(path).to_string(),
            (RowName::Definition { word, name, .. }, _) => named(word, name),
        };
        in_one_line(&label)
    }

    /// All that there is to say of the row, which the tree may have no room for: `src/clock.rs`, or
    /// `src/clock.rs  fn now  lines 35-37`.
    pub(crate) fn status(&self) -> String {
        let status = match (&self.name, &self.is) {
            (_, TreeRowIs::Said(text)) => text.clone(),
            (RowName::Path(path), TreeRowIs::Link { leads_to }) => {
                format!("{path} is a link to {leads_to}, which is not followed")
            }
            (RowName::Path(path) | RowName::SaidBelow(path), _) => path.clone(),
            (
                RowName::Definition {
                    file, word, name, ..
                },
                TreeRowIs::Definition { lines, .. },
            ) => format!("{file}  {}  {}", named(word, name), lines_text(*lines)),
            (RowName::Definition { file, .. }, _) => file.clone(),
        };
        in_one_line(&status)
    }

    /// How much of the row is in the document, from its `blocks` alone. A block whose text is not that of its file now has
    /// all of nothing.
    fn in_the_document(&self, blocks: &[WireBlock]) -> InTheDocument {
        match (&self.name, &self.is) {
            (RowName::Path(folder), TreeRowIs::Folder(_)) => {
                let is_below =
                    |block: &WireBlock| is_in_the_list(block) && is_below(&block.file, folder);
                part_if(blocks.iter().any(is_below))
            }
            (RowName::Path(file), TreeRowIs::File(_)) => {
                let is_all = |block: &WireBlock| block.kind == WHOLE_FILE;
                of_the_blocks(blocks, file, |_| true, is_all)
            }
            (RowName::Definition { file, .. }, TreeRowIs::Definition { lines, .. }) => {
                let shares_a_line =
                    |block: &WireBlock| block.lines.0 <= lines.1 && lines.0 <= block.lines.1;
                let has_all =
                    |block: &WireBlock| block.lines.0 <= lines.0 && lines.1 <= block.lines.1;
                of_the_blocks(blocks, file, shares_a_line, has_all)
            }
            _ => InTheDocument::Nothing,
        }
    }

    /// The number of the block that shows this definition and nothing around it. `None` for any other row, and for a
    /// definition that is shown only as a part of its file or of a larger one.
    pub(crate) fn block_of_its_own(&self, blocks: &[WireBlock]) -> Option<u64> {
        let (RowName::Definition { file, .. }, TreeRowIs::Definition { lines, .. }) =
            (&self.name, &self.is)
        else {
            return None;
        };
        let shows_it_alone = |block: &&WireBlock| {
            is_up_to_date(block)
                && block.kind != WHOLE_FILE
                && block.file == *file
                && block.lines == *lines
        };
        blocks.iter().find(shows_it_alone).map(|block| block.number)
    }
}

fn of_the_blocks(
    blocks: &[WireBlock],
    file: &str,
    has_a_part: impl Fn(&WireBlock) -> bool,
    has_all: impl Fn(&WireBlock) -> bool,
) -> InTheDocument {
    let of_the_file = || {
        let listed = blocks.iter().filter(|block| is_in_the_list(block));
        listed.filter(|block| block.file == file)
    };
    if of_the_file().any(|block| is_up_to_date(block) && has_all(block)) {
        InTheDocument::All
    } else {
        part_if(of_the_file().any(has_a_part))
    }
}

fn part_if(is_there: bool) -> InTheDocument {
    if is_there {
        InTheDocument::Part
    } else {
        InTheDocument::Nothing
    }
}

/// The rows of the `definitions` of `file`, in its order, the first of them at `depth`. Each is under the nearest one
/// before it whose lines hold its own: `fn now` on lines 35 to 37 is under `impl Clock for FixedClock` on 34 to 38.
pub(crate) fn rows_of_the_definitions(
    file: &str,
    definitions: &[WireDefinitionInside],
    depth: usize,
    stands_back: bool,
) -> Vec<TreeRow> {
    let mut around: Vec<(usize, usize)> = Vec::new();
    let mut of_the_name = BTreeMap::new();
    let mut of_the_text = BTreeMap::new();
    let mut rows = Vec::with_capacity(definitions.len());
    for definition in definitions {
        while around
            .last()
            .is_some_and(|it| !holds(*it, definition.lines))
        {
            around.pop();
        }
        let WireDefinitionInside {
            node, word, name, ..
        } = definition;
        rows.push(TreeRow {
            name: RowName::Definition {
                file: file.to_string(),
                word: word.clone(),
                name: name.clone(),
                which: number_of_the_next(&mut of_the_name, (word, name)),
                hash: node.hash.clone(),
                which_with_the_hash: number_of_the_next(&mut of_the_text, (word, name, &node.hash)),
            },
            depth: depth + around.len(),
            is: TreeRowIs::Definition {
                node: node.clone(),
                lines: definition.lines,
            },
            stands_back,
        });
        around.push(definition.lines);
    }
    rows
}

/// How many there were of `kind` before this one, which `counts` keeps.
fn number_of_the_next<Kind: Ord>(counts: &mut BTreeMap<Kind, usize>, kind: Kind) -> usize {
    let count = counts.entry(kind).or_default();
    *count += 1;
    *count - 1
}

/// Whether the lines `outer` have those of `inner` among them, and more. Two definitions on one line hold neither the
/// other.
fn holds(outer: (usize, usize), inner: (usize, usize)) -> bool {
    outer.0 <= inner.0 && inner.1 <= outer.1 && outer != inner
}

/// Whether the file or folder at `path` is somewhere in `folder`: `src/kernel/text.rs` is in `src`.
pub(crate) fn is_below(path: &str, folder: &str) -> bool {
    folder.is_empty()
        || path
            .strip_prefix(folder)
            .is_some_and(|rest| rest.starts_with('/'))
}

/// `clock.rs` of `src/clock.rs`.
fn last_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// `fn now`, and only the name where the language has no word for it.
fn named(word: &str, name: &str) -> String {
    format!("{word} {name}").trim().to_string()
}

/// `lines 35-37`, or `line 35`.
fn lines_text((first, last): (usize, usize)) -> String {
    if first == last {
        format!("line {first}")
    } else {
        format!("lines {first}-{last}")
    }
}

/// `text` with a blank for each line end, tab and the like: a file's name may have them, and a row is one line.
fn in_one_line(text: &str) -> String {
    let or_a_blank = |character: char| {
        if character.is_control() {
            ' '
        } else {
            character
        }
    };
    text.chars().map(or_a_blank).collect()
}
