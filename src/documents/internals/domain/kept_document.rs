//! A document as it is kept between two runs of the core: its blocks without their texts, each with what
//! its node is found again by.

use std::collections::BTreeSet;

use crate::kernel::hash::Hash;
use crate::workspace::{FilePath, NodeMark, Rank};

use super::block::{Block, BlockNumber};
use super::brought::{Brought, Why};
use super::closing::Shut;
use super::document::Document;
use super::document_name::DocumentName;
use super::role::Role;

/// A document as it is kept. The groups of what was typed are not: an undo ends with the core.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeptDocument {
    pub name: DocumentName,
    /// The number that the next new block gets. It is kept because the numbers of blocks that went are not
    /// used again: with block 2 removed from `[1, 2]` it is 3.
    pub next_number: BlockNumber,
    /// The blocks in the document's order, top first, lost ones too.
    pub blocks: Vec<KeptBlock>,
}

/// A block as it is kept.
///
/// The block of `now` in version A of `fixed_clock.rs` is number 1, lines 35 to 37, with the mark of a
/// `function_item` that begins `fn now(&self) -> SystemTime {` and has the hash `76887934`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeptBlock {
    pub number: BlockNumber,
    pub file: FilePath,
    /// The first and the last line, as last known when the documents were written. They are for a person to
    /// see while the block is lost. The node is found by its mark alone.
    pub lines: (usize, usize),
    pub mark: NodeMark,
    /// Who brought it and why, where that was an agent.
    pub brought: Option<KeptBrought>,
    /// What it is in a document for work with agents. `None` for a block of the code buffer.
    pub role: Option<Role>,
    /// Whether it is closed to its header.
    pub shut: Shut,
}

/// The agent that brought a block, as it is kept: by its name alone, as another run of the core gives the numbers of its
/// sessions to others.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeptBrought {
    pub by: String,
    pub why: String,
}

impl KeptBrought {
    fn of(brought: &Brought) -> KeptBrought {
        KeptBrought {
            by: brought.name.clone(),
            why: brought.why.as_str().to_string(),
        }
    }

    /// `None` for a `why` that says nothing, which no core has written.
    fn restored(self) -> Option<Brought> {
        let (why, _) = Why::read(&self.why).ok()?;
        Some(Brought {
            session: None,
            name: self.by,
            why,
        })
    }
}

/// Whether `now` says something that `last`, which was last written, does not: another list, or another
/// label, hash, rank, role or next number.
///
/// Other lines alone do not count, as each line typed above a block gives it others. Nor does the empty
/// document `main` that every core starts with: a store without it says the same.
///
/// Neither does another hash or rank alone, of a block whose file is one of the `unsaved`. They are of a text
/// that only this core has. The next core finds the saved text, and in that the node that was kept last. So ten
/// letters typed in a body are no reason to write, and the save after them is one.
///
/// A write for another reason, as a block that was added, takes the hash of the unsaved text with it. If that
/// text is never saved, the next core finds the node by its label.
pub fn is_worth_a_write(
    last: &[KeptDocument],
    now: &[KeptDocument],
    unsaved: &BTreeSet<FilePath>,
) -> bool {
    all_that_is_said_in(last, unsaved) != all_that_is_said_in(now, unsaved)
}

fn all_that_is_said_in<'a>(
    documents: &'a [KeptDocument],
    unsaved: &BTreeSet<FilePath>,
) -> Vec<Says<'a>> {
    let with_something = documents.iter().filter(|it| !it.is_as_a_core_starts());
    with_something.map(|it| it.says(unsaved)).collect()
}

/// What a document says that is worth a write.
#[derive(PartialEq)]
struct Says<'a> {
    name: &'a DocumentName,
    next_number: BlockNumber,
    blocks: Vec<BlockSays<'a>>,
}

#[derive(PartialEq)]
struct BlockSays<'a> {
    number: BlockNumber,
    file: &'a FilePath,
    kind: &'a str,
    first_line: &'a str,
    /// `None` while the file has unsaved edits.
    hash_and_rank: Option<(Hash, Rank)>,
    brought: Option<&'a KeptBrought>,
    role: Option<&'a Role>,
    shut: Shut,
}

impl KeptDocument {
    /// `document`, whose name is `name`, as it is to be kept.
    pub fn of(name: &DocumentName, document: &Document) -> KeptDocument {
        KeptDocument {
            name: name.clone(),
            next_number: document.next_number,
            blocks: document.blocks().map(KeptBlock::of).collect(),
        }
    }

    /// The document that was kept, each block of it lost until its node is looked for.
    pub fn restored(self) -> Document {
        let blocks: Vec<Block> = self.blocks.into_iter().map(KeptBlock::restored).collect();
        let restored = Document {
            down_the_files: blocks.iter().map(Block::number).collect(),
            next_number: self.next_number,
            ..Document::default()
        };
        restored.with_order(blocks)
    }

    /// Whether each number names one block, and the next one none yet. Were it not so, a block added later
    /// could have the number of another.
    pub fn uses_each_number_once(&self) -> bool {
        let numbers: BTreeSet<BlockNumber> = self.blocks.iter().map(|block| block.number).collect();
        let is_free = numbers.last().is_none_or(|last| *last < self.next_number);
        numbers.len() == self.blocks.len() && is_free
    }

    fn is_as_a_core_starts(&self) -> bool {
        self.name == DocumentName::main()
            && self.blocks.is_empty()
            && self.next_number == BlockNumber::FIRST
    }

    fn says<'a>(&'a self, unsaved: &BTreeSet<FilePath>) -> Says<'a> {
        Says {
            name: &self.name,
            next_number: self.next_number,
            blocks: self.blocks.iter().map(|it| it.says(unsaved)).collect(),
        }
    }
}

impl KeptBlock {
    fn says(&self, unsaved: &BTreeSet<FilePath>) -> BlockSays<'_> {
        let is_saved = !unsaved.contains(&self.file);
        BlockSays {
            number: self.number,
            file: &self.file,
            kind: &self.mark.kind,
            first_line: &self.mark.first_line,
            hash_and_rank: is_saved.then_some((self.mark.hash, self.mark.rank)),
            brought: self.brought.as_ref(),
            role: self.role.as_ref(),
            shut: self.shut,
        }
    }

    fn of(block: &Block) -> KeptBlock {
        KeptBlock {
            number: block.number(),
            file: block.file().clone(),
            lines: block.lines(),
            mark: block.mark().clone(),
            brought: block.brought().map(KeptBrought::of),
            role: block.role().cloned(),
            shut: block.shut(),
        }
    }

    fn restored(self) -> Block {
        let block = Block::not_looked_for_yet(self.number, self.file, self.lines, self.mark)
            .with_role(self.role.map(Role::after_a_restart))
            .with_shut(self.shut);
        match self.brought.and_then(KeptBrought::restored) {
            Some(brought) => block.brought_by(brought),
            None => block,
        }
    }
}
