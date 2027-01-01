//! Where the texts of the notes are: one small file for each block.

use crate::workspace::{FilePath, FolderPath, Refusal};

/// The folder of the blocks that a list names.
const BLOCKS: &str = ".sorcerer-ide/blocks";

/// The folder of those that no list names any more.
const REMOVED: &str = ".sorcerer-ide/removed";

/// The file of a block, by its number: 3 is `.sorcerer-ide/blocks/3.md`. The number is that of the file and not of the block
/// in its document.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct BlockFile(u32);

impl BlockFile {
    /// What stands before the first one. No file is made with it.
    pub const BEFORE_ALL: BlockFile = BlockFile(0);

    /// `None` for a file that is none of a block, as `blocks/a.md` and `blocks/03.md` are.
    pub fn of(file: &FilePath) -> Option<BlockFile> {
        let number = file.name().strip_suffix(".md")?.parse().ok()?;
        let block = BlockFile(number);
        (block.path().ok()? == *file).then_some(block)
    }

    /// The one with the name `name` in the folder of the blocks.
    pub fn named(name: &str) -> Option<BlockFile> {
        let file = FilePath::new(&format!("{BLOCKS}/{name}")).ok()?;
        BlockFile::of(&file)
    }

    pub fn path(self) -> Result<FilePath, Refusal> {
        FilePath::new(&format!("{BLOCKS}/{}.md", self.0))
    }

    pub fn next(self) -> BlockFile {
        BlockFile(self.0.saturating_add(1))
    }

    /// Where it goes once no list names it: `removed/3.md`, and where that is taken `removed/3-2.md`, and so on.
    pub fn places_when_removed(self) -> impl Iterator<Item = Result<FilePath, Refusal>> {
        places_that_may_be_taken(format!("{REMOVED}/{}", self.0))
    }
}

/// The folder of the blocks.
pub fn folder_of_the_blocks() -> Result<FolderPath, Refusal> {
    FolderPath::new(BLOCKS)
}

/// Where the notes of an older core are kept: `notes-before-blocks.md`, and where that is taken `notes-before-blocks-2.md`.
pub fn places_of_the_old_notes() -> impl Iterator<Item = Result<FilePath, Refusal>> {
    places_that_may_be_taken(".sorcerer-ide/notes-before-blocks".to_string())
}

fn places_that_may_be_taken(name: String) -> impl Iterator<Item = Result<FilePath, Refusal>> {
    let first = FilePath::new(&format!("{name}.md"));
    let others = (2..).map(move |number: u32| FilePath::new(&format!("{name}-{number}.md")));
    std::iter::once(first).chain(others)
}
