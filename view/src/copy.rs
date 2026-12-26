//! The view's copy of a document: its blocks as the core's replies gave them.

use sorcerer_ide::protocol::messages::{Answer, Reply, WireBlock, WireDocument};

/// A document's name and its blocks, top first, as the last replies left them. A `Document`
/// reply replaces it whole; a `BlockAdded` reply puts its block first.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DocumentCopy {
    name: String,
    blocks: Vec<WireBlock>,
}

impl DocumentCopy {
    /// The copy of `document` as the core sent it.
    pub fn of(document: WireDocument) -> DocumentCopy {
        DocumentCopy {
            name: document.name,
            blocks: document.blocks,
        }
    }

    /// This copy with `block` above every other.
    pub fn with_block_first(self, block: WireBlock) -> DocumentCopy {
        let blocks = std::iter::once(block).chain(self.blocks).collect();
        DocumentCopy { blocks, ..self }
    }

    /// This copy as `reply` leaves it: a document replaces it, a block added goes first, and every
    /// other reply leaves it as it was.
    pub fn after(self, reply: &Reply) -> DocumentCopy {
        match reply {
            Reply::Ok(Answer::Document(document)) => DocumentCopy::of(document.clone()),
            Reply::Ok(Answer::BlockAdded { block }) => self.with_block_first(block.clone()),
            _ => self,
        }
    }

    /// The document's name, such as `main`.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The blocks, top first.
    pub fn blocks(&self) -> &[WireBlock] {
        &self.blocks
    }

    /// Whether any block shows part or all of `file`.
    pub fn shows(&self, file: &str) -> bool {
        self.blocks.iter().any(|block| block.file == file)
    }

    /// The document's name and how many blocks it has, two spaces apart: `main  no blocks`,
    /// `main  1 block`, `main  2 blocks`.
    pub fn summary_text(&self) -> String {
        let blocks = match self.blocks.len() {
            0 => "no blocks".to_string(),
            1 => "1 block".to_string(),
            count => format!("{count} blocks"),
        };
        format!("{}  {blocks}", self.name)
    }
}
