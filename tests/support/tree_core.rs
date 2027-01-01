//! A document whose blocks are nested, each the whole of a small file, written as a tree: `a(b(c) d) e`.

use sorcerer_ide::documents::commands::fold_block::{FoldBlockRequest, fold_block};
use sorcerer_ide::documents::commands::lay_out_blocks::{
    LaidOut, LayOutBlocksRequest, lay_out_blocks,
};
use sorcerer_ide::documents::commands::make_block::{MadeBy, MakeBlockRequest, make_block};
use sorcerer_ide::documents::queries::every_block::every_block;
use sorcerer_ide::documents::{
    BlockListed, BlockNumber, BlocksInside, Direction, DocumentEvent, DocumentName,
    DocumentsRefusal, Fold, Place, Role, RoleKind, ShownOrAway,
};
use sorcerer_ide::kernel::nesting::Nesting;
use std::collections::BTreeMap;

use super::document_core::{Core, file};
use super::told;

/// The document `main` with a block for each letter. Its file is the letter with `.txt`, and its text the letter.
pub struct TreeCore {
    pub core: Core,
}

impl TreeCore {
    /// `a(b(c) d) e` is the blocks 1 to 5, of which `b` and `d` are at depth 1 and `c` at depth 2.
    pub fn of(tree: &str) -> TreeCore {
        let blocks = entries_of(tree);
        let core = Core::over(&path_of(blocks[0].0), "");
        for (letter, _) in &blocks {
            core.disk.write(&path_of(*letter), &format!("{letter}\n"));
        }
        let laid_out = blocks.iter().map(|(letter, depth)| LaidOut {
            file: file(&path_of(*letter)),
            role: a_note(*depth),
        });
        let request = LayOutBlocksRequest {
            document: DocumentName::main(),
            blocks: laid_out.collect(),
        };
        lay_out_blocks(&core.documents, &request).unwrap();
        told(&core.documents);
        TreeCore { core }
    }

    /// The blocks that are given to a window.
    pub fn shows(&self) -> String {
        let blocks = self.core.blocks().into_iter();
        tree_of(blocks.map(|block| {
            let letter = letter_of(block.file.as_str());
            let mark = match block.fold {
                Fold::Folded => "+",
                Fold::Open => "",
            };
            (format!("{letter}{mark}"), depth_of(block.role.as_ref()))
        }))
    }

    /// The same with those that are folded away.
    pub fn holds(&self) -> String {
        let shown = self.listed().into_iter();
        let shown = shown.filter(|block| block.is == ShownOrAway::Shown);
        tree_of(shown.map(|block| {
            let letter = letter_of(block.file.as_str());
            (letter.to_string(), depth_of(block.role.as_ref()))
        }))
    }

    fn listed(&self) -> Vec<BlockListed> {
        every_block(&self.core.documents, &DocumentName::main()).unwrap()
    }

    /// The number of the block of `letter`, shown or away.
    pub fn number(&self, letter: char) -> BlockNumber {
        let listed = self.listed();
        let mut of_it = listed
            .iter()
            .filter(|block| letter_of(block.file.as_str()) == letter);
        of_it.next().unwrap().number
    }

    pub fn takes_out(&self, letter: char) {
        self.core.take_out(self.number(letter).0);
    }

    pub fn moves(&self, letter: char, to: Direction) -> Result<(), DocumentsRefusal> {
        self.core.try_to_move(self.number(letter).0, to)
    }

    pub fn folds(&self, letter: char, fold: Fold) -> Result<(), DocumentsRefusal> {
        let request = FoldBlockRequest {
            document: DocumentName::main(),
            block: self.number(letter),
            fold,
        };
        fold_block(&self.core.documents, &request)
    }

    /// What each shown block is under.
    pub fn parents(&self) -> BTreeMap<char, Option<char>> {
        let blocks = self.core.blocks();
        let letters = blocks.iter().map(|block| letter_of(block.file.as_str()));
        let letters: Vec<char> = letters.collect();
        let given = blocks.iter().map(|block| depth_of(block.role.as_ref()));
        let nesting = Nesting::of(given);
        let parent = |index: usize| nesting.above(index).map(|above| letters[above]);
        let parents = letters.iter().enumerate();
        parents
            .map(|(index, letter)| (*letter, parent(index)))
            .collect()
    }

    pub fn makes(&self, letter: char, place: Place, made_by: MadeBy) {
        self.try_to_make(letter, place, made_by).unwrap();
    }

    /// Makes a block of a new file at `place`.
    pub fn try_to_make(
        &self,
        letter: char,
        place: Place,
        made_by: MadeBy,
    ) -> Result<(), DocumentsRefusal> {
        let path = path_of(letter);
        self.core.disk.write(&path, &format!("{letter}\n"));
        let add = sorcerer_ide::documents::commands::add_block::AddBlockRequest {
            document: DocumentName::main(),
            file: file(&path),
            node: None,
            at: None,
            place,
        };
        let role = a_note(0);
        let request = MakeBlockRequest {
            add,
            role,
            made_by,
            inside: BlocksInside::GoAway,
        };
        make_block(&self.core.documents, &request).map(|_| ())
    }

    /// Each list that was told of since the last call, as the letters of its order and of the blocks that it has in full.
    pub fn lists_told(&self) -> Vec<(String, String)> {
        let events = told(&self.core.documents).into_iter();
        let letters = |numbers: &mut dyn Iterator<Item = BlockNumber>| -> String {
            numbers.map(|number| self.letter(number)).collect()
        };
        let lists = events.filter_map(|event| match event {
            DocumentEvent::BlocksChanged { order, blocks, .. } => {
                let in_full = letters(&mut blocks.iter().map(|block| block.number));
                Some((letters(&mut order.into_iter()), in_full))
            }
            _ => None,
        });
        lists.collect()
    }

    pub fn letter(&self, number: BlockNumber) -> char {
        let listed = self.listed();
        let block = listed.iter().find(|block| block.number == number).unwrap();
        letter_of(block.file.as_str())
    }
}

pub fn path_of(letter: char) -> String {
    format!("{letter}.txt")
}

fn letter_of(path: &str) -> char {
    path.chars().next().unwrap()
}

fn a_note(depth: usize) -> Role {
    let kind = RoleKind::Note;
    Role { kind, depth }
}

fn depth_of(role: Option<&Role>) -> usize {
    role.map_or(0, |role| role.depth)
}

/// Each letter of `tree` with its depth.
fn entries_of(tree: &str) -> Vec<(char, usize)> {
    let mut depth = 0;
    let mut entries = Vec::new();
    for character in tree.chars() {
        match character {
            '(' => depth += 1,
            ')' => depth -= 1,
            ' ' => {}
            letter => entries.push((letter, depth)),
        }
    }
    entries
}

/// The tree that `blocks`, each with the depth it was given, are read as.
fn tree_of(blocks: impl Iterator<Item = (String, usize)>) -> String {
    let (names, given): (Vec<String>, Vec<usize>) = blocks.unzip();
    let nesting = Nesting::of(given);
    let mut tree = String::new();
    let mut open = 0;
    for (index, name) in names.iter().enumerate() {
        let depth = nesting.depth(index);
        if depth > open {
            tree.push('(');
        } else if index > 0 {
            tree.push_str(&")".repeat(open - depth));
            tree.push(' ');
        }
        tree.push_str(name);
        open = depth;
    }
    tree + &")".repeat(open)
}
