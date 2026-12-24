//! One open file: its text, its tree, what the disk held, and the steps since it was opened.

use std::sync::Arc;

use crate::kernel::carry::{Map, carry};
use crate::kernel::hash::Version;
use crate::kernel::kept::{Applied, Kept};
use crate::kernel::text::Text;
use crate::kernel::tree::{Parse, Tree};

use super::author::Author;
use super::node_now::NodeNow;
use super::steps::{Step, Steps};

/// A file as the workspace holds it: the text now, its tree, the version the disk held when the
/// workspace last looked, and the steps since it was opened. A file that is not open is read into
/// one of these too, for the time a query needs it, with no steps yet.
#[derive(Clone, Debug)]
pub struct OpenFile {
    /// The text now.
    pub text: Text,
    /// The tree of `text`.
    pub tree: Tree,
    /// The version of the file on the disk when the workspace last looked, or `None` when the
    /// file was gone from the disk. Edits are unsaved when it is not `text`'s version.
    pub disk: Option<Version>,
    /// The maps from the version the file was opened at to `text`'s, one per change.
    pub steps: Steps,
}

/// A file after one change, and the kernel's map across it: `None` when either parse is broken.
pub struct ChangedFile {
    pub file: OpenFile,
    pub map: Option<Arc<Map>>,
}

impl OpenFile {
    /// Whether the text held is not the one on the disk: edited and not saved, or deleted from
    /// the disk while edited. Version A opened and left alone has nothing unsaved; with `now`
    /// commented it has, until it is saved or `now` is put back.
    pub fn unsaved(&self) -> bool {
        self.disk != Some(self.text.version())
    }

    /// The whole text held, as the bytes a save writes.
    pub fn whole_text(&self) -> String {
        self.text
            .slice(0..self.text.len())
            .expect("the whole text lies inside itself")
    }

    /// This file changed to `applied`'s text, whose tree is `tree`, by `by`, with one step more.
    /// The disk is left as it was: a change through the editor is not saved.
    ///
    /// The kernel carries the nodes across the kept bytes when both trees parsed cleanly.
    pub fn changed(&self, applied: Applied, tree: Tree, by: Author) -> ChangedFile {
        let map = map_across(&self.tree, &tree, &applied.kept);
        let steps = steps_after(&self.steps, map.as_ref(), &tree, by);
        let file = OpenFile {
            text: applied.text,
            tree,
            disk: self.disk,
            steps,
        };
        ChangedFile { file, map }
    }

    /// The node at `position` as it is now: its id, text and lines. `now` in version A is
    /// position 106, on lines 35 to 37. Panics if there is no such node.
    pub fn node_now(&self, position: u32) -> NodeNow {
        NodeNow {
            id: self.tree.id(position),
            text: self.node_text(position),
            lines: self.lines(position),
        }
    }

    /// The text of the node at `position`, exactly as the file holds it.
    pub fn node_text(&self, position: u32) -> String {
        let range = self.tree.nodes()[position as usize].range.clone();
        self.text
            .slice(range)
            .expect("a node's bytes lie inside its text, on character boundaries")
    }

    /// The lines of the first and last characters of the node at `position`, counted from 1. A
    /// node that ends with its line end is not counted on the next line, and an empty node is on
    /// the line it starts on. The last character is found by its start, as `€` is three bytes and
    /// its last byte is not a place in the text.
    pub fn lines(&self, position: u32) -> (usize, usize) {
        let start = self.tree.nodes()[position as usize].range.start;
        let node_text = self.node_text(position);
        let last_character = node_text.char_indices().last().map_or(0, |(at, _)| at);
        (self.line_of(start), self.line_of(start + last_character))
    }

    fn line_of(&self, offset: usize) -> usize {
        self.text
            .line_column(offset)
            .expect("a node starts inside its text, on a character boundary")
            .line
    }
}

/// The kernel's map from the old tree to the new, or `None` when either parse is broken: the
/// nodes of a broken parse are guesses, so nothing is carried across it.
fn map_across(old: &Tree, new: &Tree, kept: &Kept) -> Option<Arc<Map>> {
    let both_clean = old.parse() == Parse::Clean && new.parse() == Parse::Clean;
    both_clean.then(|| {
        let map = carry(old, new, kept).expect("two clean trees carry across their kept bytes");
        Arc::new(map)
    })
}

/// The steps with this change after them. A broken version ends the chain: without a map, ids
/// from before it cannot be followed, so the steps start again at the new version.
fn steps_after(steps: &Steps, map: Option<&Arc<Map>>, new: &Tree, by: Author) -> Steps {
    match map {
        Some(map) => steps.then(Step {
            map: Arc::clone(map),
            to: new.version(),
            by,
        }),
        None => Steps::starting_at(new.version()),
    }
}
