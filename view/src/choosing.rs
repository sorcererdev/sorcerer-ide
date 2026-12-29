//! The list from which a person adds a block: the files of the repository, and then the nodes of the one that
//! was chosen.

use std::borrow::Cow;
use std::ops::Range;

use sorcerer_ide::protocol::messages::{WireNode, WireNodeToAdd};

use crate::frame::{Choice, ChoiceIs, Choices};
use crate::narrowed::narrowed;

/// The most rows of the list that a frame has.
pub const CHOICE_ROWS: usize = 10;

/// What the core calls the node that is a whole file.
const WHOLE_FILE: &str = "file";

/// The list, and which of its rows is chosen. What is typed to narrow it is the prompt's line, which each
/// method that asks for it is given.
///
/// It begins as the files. Once `src/platform/adapters/fixed_clock.rs` is accepted it has the nodes of that
/// file, and going back gives the files again.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Choosing {
    /// In path order. Empty until the core has given them.
    files: Vec<String>,
    /// The file that was accepted, while the rows are its nodes.
    opened: Option<OpenedFile>,
    /// How many rows that can be chosen are before the chosen one. Rows that cannot be are so stepped over.
    choosable_before: usize,
}

/// A file with what may be added of it.
#[derive(Clone, Debug, PartialEq, Eq)]
struct OpenedFile {
    file: String,
    /// The file itself first, and then the others in the order of the file.
    nodes: Vec<WireNodeToAdd>,
    /// The characters of the longest kind among them.
    widest_kind: usize,
    /// What was typed for the files, to go back to.
    line_of_the_files: String,
}

/// What the chosen row stands for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Accepted {
    AFile(String),
    ANode {
        file: String,
        node: WireNode,
    },
    /// No row is chosen.
    Nothing,
}

impl Choosing {
    /// The list as it opens: the files are still to come.
    pub(crate) fn of_files() -> Choosing {
        Choosing::default()
    }

    pub(crate) fn with_files(self, files: Vec<String>) -> Choosing {
        Choosing { files, ..self }
    }

    /// The list with the `nodes` of `file` for its rows. `typed` is the line that the file was found with.
    pub(crate) fn with_nodes(
        self,
        typed: String,
        file: String,
        nodes: Vec<WireNodeToAdd>,
    ) -> Choosing {
        let widths = nodes.iter().map(|node| node.kind.chars().count());
        let opened = OpenedFile {
            file,
            widest_kind: widths.max().unwrap_or(0),
            nodes,
            line_of_the_files: typed,
        };
        Choosing {
            opened: Some(opened),
            ..self.with_the_first_chosen()
        }
    }

    /// From the nodes back to the files, with the line that was typed for them. `None` from the files, where
    /// there is nothing to go back to.
    pub(crate) fn back(self) -> Option<(Choosing, String)> {
        let opened = self.opened?;
        let of_files = Choosing::of_files().with_files(self.files);
        Some((of_files, opened.line_of_the_files))
    }

    /// The same with the first row chosen that can be, as after each change of the line.
    pub(crate) fn with_the_first_chosen(self) -> Choosing {
        Choosing {
            choosable_before: 0,
            ..self
        }
    }

    /// The next row that can be chosen is chosen. At the last one that is the same.
    pub(crate) fn next(self, typed: &str) -> Choosing {
        let next = Choosing {
            choosable_before: self.choosable_before + 1,
            ..self
        };
        if next.chosen_of(&next.left_by(typed)).is_some() {
            next
        } else {
            next.previous()
        }
    }

    /// The one before is chosen. At the first one that is the same.
    pub(crate) fn previous(self) -> Choosing {
        Choosing {
            choosable_before: self.choosable_before.saturating_sub(1),
            ..self
        }
    }

    /// What is taken when the chosen row is accepted, with `typed` in the line.
    pub(crate) fn accepted(&self, typed: &str) -> Accepted {
        let left = self.left_by(typed);
        let Some(place) = self.chosen_of(&left) else {
            return Accepted::Nothing;
        };
        match &self.opened {
            None => Accepted::AFile(self.files[left[place]].clone()),
            Some(opened) => Accepted::ANode {
                file: opened.file.clone(),
                node: opened.nodes[left[place]].node.clone(),
            },
        }
    }

    /// What the window shows of the list: the rows around the chosen one, or the first where none is.
    pub(crate) fn choices(&self, typed: &str) -> Choices {
        let left = self.left_by(typed);
        let chosen = self.chosen_of(&left);
        let shown = shown_around(chosen.unwrap_or(0), left.len());
        Choices {
            label: self.label(),
            rows: shown
                .map(|place| Choice {
                    text: self.text_of(left[place]),
                    is: self.what_is(left[place], chosen == Some(place)),
                })
                .collect(),
        }
    }

    /// The rows that `typed` leaves, by their index among all, the best first.
    fn left_by(&self, typed: &str) -> Vec<usize> {
        match &self.opened {
            None => narrowed(typed, &self.files),
            Some(opened) => narrowed(typed, &opened.texts_to_narrow()),
        }
    }

    /// Which of the rows `left` is chosen, by its place among them. `None` where none can be.
    fn chosen_of(&self, left: &[usize]) -> Option<usize> {
        let mut choosable = (0..left.len()).filter(|place| self.can_be_chosen(left[*place]));
        choosable.nth(self.choosable_before)
    }

    fn can_be_chosen(&self, index: usize) -> bool {
        let opened = self.opened.as_ref();
        opened.is_none_or(|opened| opened.nodes[index].in_block.is_none())
    }

    fn what_is(&self, index: usize, chosen: bool) -> ChoiceIs {
        if chosen {
            ChoiceIs::Chosen
        } else if self.can_be_chosen(index) {
            ChoiceIs::ToChoose
        } else {
            ChoiceIs::NotToBeChosen
        }
    }

    /// `add: `, or `add: fixed_clock.rs > ` with the nodes of that file.
    fn label(&self) -> String {
        match &self.opened {
            None => "add: ".to_string(),
            Some(opened) => format!("add: {} > ", last_part(&opened.file)),
        }
    }

    fn text_of(&self, index: usize) -> String {
        match &self.opened {
            None => self.files[index].clone(),
            Some(opened) => opened.row_text(&opened.nodes[index]),
        }
    }
}

impl OpenedFile {
    /// What each node is found by: its kind, a space and its first line.
    fn texts_to_narrow(&self) -> Vec<String> {
        let nodes = self.nodes.iter();
        nodes
            .map(|node| format!("{} {}", node.kind, words_of(node)))
            .collect()
    }

    /// `function_item  fn now(&self) -> SystemTime {`, the kind as wide as the widest, and behind it
    /// `  (in the document)` when a block is in the way.
    fn row_text(&self, node: &WireNodeToAdd) -> String {
        let width = self.widest_kind;
        let mark = node.in_block.map_or("", |_| "  (in the document)");
        format!("{:width$}  {}{mark}", node.kind, words_of(node))
    }
}

/// The first line of a node, or `(whole file, 38 lines)` for the file itself.
fn words_of(node: &WireNodeToAdd) -> Cow<'_, str> {
    if node.kind != WHOLE_FILE {
        return Cow::Borrowed(&node.first_line);
    }
    let (first, last) = node.lines;
    let count = (last + 1).saturating_sub(first);
    let lines = if count == 1 { "line" } else { "lines" };
    Cow::Owned(format!("(whole file, {count} {lines})"))
}

/// `fixed_clock.rs` for `src/platform/adapters/fixed_clock.rs`.
fn last_part(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// The places, of `count`, that are shown so that `chosen` is among them, in the middle where there are rows
/// on both sides: 7 to 16 for place 12 of 25.
fn shown_around(chosen: usize, count: usize) -> Range<usize> {
    let last_top = count.saturating_sub(CHOICE_ROWS);
    let top = chosen.saturating_sub(CHOICE_ROWS / 2).min(last_top);
    top..count.min(top + CHOICE_ROWS)
}
