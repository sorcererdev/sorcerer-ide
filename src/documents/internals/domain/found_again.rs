//! A document once the nodes of its blocks of one file were looked for again, or the file cannot be read,
//! and what is told of that (§5.2 of the pieces design).

use std::ops::Range;

use crate::workspace::{FilePath, FileText, NodeFound, NodeSought};

use super::block::{Block, BlockNow, BlockNumber, Known};
use super::document::Document;
use super::document_event::DocumentEvent;
use super::document_name::DocumentName;
use super::stretch::is_apart;

impl Document {
    /// The nodes of the blocks of `file` as they are to be looked for in `text`, in the document's order.
    pub fn sought_in(&self, file: &FilePath, text: &FileText) -> Vec<NodeSought> {
        self.blocks_of(file)
            .map(|block| block.sought_in(text.version, text.last_change))
            .collect()
    }

    /// The document with its blocks of `file` where their nodes were found. `found` has one answer for
    /// each of them, in the document's order.
    ///
    /// - A block found takes the lines and the label of its node.
    /// - A divided one keeps its number for its own part. Each other part is a new block with the next
    ///   number, just above it or below it, as the parts lie in the file.
    /// - One that is nowhere is lost, and so is one that a guess put over another (see
    ///   `with_none_over_another`).
    /// - An empty block beside another block of the file goes, as there is nothing to see of it.
    ///
    /// With `later` typed below `now` in block 1, the document `[1]` becomes `[1, 2]`: block 1 is `now`
    /// and the blank line on lines 35 to 38, and block 2 is `later` on line 39.
    pub fn found_again(self, file: &FilePath, found: Vec<NodeFound>) -> Document {
        let looked_for: Vec<&Block> = self.blocks_of(file).collect();
        let found = with_none_over_another(&looked_for, found);
        self.with_blocks_where_found(file, found)
            .with_their_order_from_the_bytes(file)
            .without_empty_blocks_beside_others(file)
    }

    fn with_blocks_where_found(self, file: &FilePath, found: Vec<NodeFound>) -> Document {
        let mut found = found.into_iter();
        let mut next_number = self.next_number;
        let mut blocks = Vec::with_capacity(self.blocks.len());
        for block in self.blocks {
            if block.file() == file {
                let found = found.next().expect("each block of the file has an answer");
                let (parts, next) = where_found(block, found, next_number);
                blocks.extend(parts);
                next_number = next;
            } else {
                blocks.push(block);
            }
        }
        Document {
            blocks,
            next_number,
            ..self
        }
    }

    /// The document with `down_the_files` worked out anew for the blocks of `file`, from their bytes. Two
    /// at one byte keep the order they had. One that is nowhere comes last, until it is found.
    fn with_their_order_from_the_bytes(self, file: &FilePath) -> Document {
        let held = self.down_the_files.iter().copied();
        let new = self.order().into_iter();
        let new = new.filter(|number| !self.down_the_files.contains(number));
        let is_of_the_file =
            |number: &BlockNumber| self.block(*number).is_ok_and(|block| block.file() == file);
        let start = |number: &BlockNumber| {
            let bytes = self.block(*number).ok().and_then(Block::bytes);
            bytes.map_or(usize::MAX, |bytes| bytes.start)
        };
        let (mut of_the_file, mut down_the_files): (Vec<_>, Vec<_>) =
            held.chain(new).partition(is_of_the_file);
        of_the_file.sort_by_key(start);
        down_the_files.extend(of_the_file);
        Document {
            down_the_files,
            ..self
        }
    }

    /// The document without the blocks of `file` that have no bytes and border another block of it. Of
    /// two with no bytes at one place the lower goes.
    fn without_empty_blocks_beside_others(self, file: &FilePath) -> Document {
        let down_the_file: Vec<(BlockNumber, &Range<usize>)> = self
            .down_the_files
            .iter()
            .filter_map(|number| self.block(*number).ok())
            .filter(|block| block.file() == file)
            .filter_map(|block| Some((block.number(), block.bytes()?)))
            .collect();
        let goes = |at: usize, bytes: &Range<usize>| {
            let mut others = down_the_file.iter().enumerate();
            bytes.is_empty()
                && others.any(|(other, (_, beside))| {
                    let borders = beside.start <= bytes.start && bytes.end <= beside.end;
                    borders && (!beside.is_empty() || other < at)
                })
        };
        let gone: Vec<BlockNumber> = down_the_file
            .iter()
            .enumerate()
            .filter(|(at, (_, bytes))| goes(*at, bytes))
            .map(|(_, (number, _))| *number)
            .collect();
        self.without(&gone)
    }

    fn without(mut self, gone: &[BlockNumber]) -> Document {
        self.blocks.retain(|block| !gone.contains(&block.number()));
        self.down_the_files.retain(|number| !gone.contains(number));
        self
    }

    /// What is told once this document came of `before`, whose blocks of `file` were looked for in `text`:
    /// one `BlockLost` for each block that is lost now and was not, and then one `BlocksChanged`, with each
    /// block in full that is new, was lost, or is elsewhere or labelled otherwise than before. It is
    /// told also when a block went. When nothing of this happened, nothing is told.
    pub fn told_of_the_finding(
        &self,
        name: &DocumentName,
        before: &Document,
        file: &FilePath,
        text: &FileText,
    ) -> Vec<DocumentEvent> {
        let is_news = |block: &&Block| match before.block(block.number()) {
            Ok(before) => block.bytes().is_some() && block.is_news_after(before),
            Err(_) => true,
        };
        let news: Vec<BlockNow> = self
            .blocks_of(file)
            .filter(is_news)
            .map(|block| block.read_in(text))
            .collect();
        let one_went = before
            .blocks_of(file)
            .any(|block| self.block(block.number()).is_err());
        let mut told = self.told_of_those_lost(name, before);
        if one_went || !news.is_empty() {
            told.push(self.list_changed(name, news));
        }
        told
    }

    /// The document of `name` once `file` is not there any more, and what is told of that: that each block
    /// of it is lost, top first, but for those that were told so before.
    pub fn with_its_file_gone(
        &self,
        name: &DocumentName,
        file: &FilePath,
    ) -> (Document, Vec<DocumentEvent>) {
        let lost = self.clone().with_blocks_of(file, Block::lost);
        let told = lost.told_of_those_lost(name, self);
        (lost, told)
    }

    /// The document of `name` once the bytes of `file` are not UTF-8 text any more, and what is told of
    /// that: the list as it is, with each block of the file in full, as unreadable. Nothing is told
    /// when all were told so before.
    pub fn with_its_file_unreadable(
        &self,
        name: &DocumentName,
        file: &FilePath,
    ) -> (Document, Vec<DocumentEvent>) {
        let newly: Vec<BlockNow> = self
            .blocks_of(file)
            .filter(|block| !block.is_unreadable())
            .map(Block::now_unreadable)
            .collect();
        let unreadable = self.clone().with_blocks_of(file, Block::unreadable);
        let told = (!newly.is_empty()).then(|| unreadable.list_changed(name, newly));
        (unreadable, told.into_iter().collect())
    }

    fn told_of_those_lost(&self, name: &DocumentName, before: &Document) -> Vec<DocumentEvent> {
        let was_lost = |block: &Block| before.block(block.number()).is_ok_and(Block::is_lost);
        let lost_now = self
            .blocks
            .iter()
            .filter(|block| block.is_lost() && !was_lost(block));
        lost_now
            .map(|block| DocumentEvent::BlockLost {
                document: name.clone(),
                block: block.number().0,
            })
            .collect()
    }

    fn list_changed(&self, name: &DocumentName, blocks: Vec<BlockNow>) -> DocumentEvent {
        DocumentEvent::BlocksChanged {
            document: name.clone(),
            order: self.order(),
            blocks,
        }
    }
}

/// `found`, the answers for `blocks`, with `Nowhere` in place of each that shares a byte with one placed
/// before it. Those whose edges were kept are placed first, then those followed by a guess, and then those
/// that were nowhere, each kind in the document's order.
///
/// So of two blocks `fn a() {` whose file has one such function left, the upper one is that function and
/// the lower one is lost. A block that was lost takes no node from one that is shown.
fn with_none_over_another(blocks: &[&Block], found: Vec<NodeFound>) -> Vec<NodeFound> {
    let mut best_known_first: Vec<usize> = (0..found.len()).collect();
    best_known_first.sort_by_key(|at| how_known(blocks[*at], &found[*at]));
    let mut placed: Vec<Range<usize>> = Vec::new();
    let mut apart = found;
    for at in best_known_first {
        let Some(bytes) = bytes_of(&apart[at]) else {
            continue;
        };
        if placed.iter().all(|other| is_apart(other, &bytes)) {
            placed.push(bytes);
        } else {
            apart[at] = NodeFound::Nowhere;
        }
    }
    apart
}

/// How well it was known where `block` is, in the text it was found in.
fn how_known(block: &Block, found: &NodeFound) -> Known {
    match found {
        NodeFound::Here(lines) => block.how_known_in(lines),
        NodeFound::Divided { parts, own } => block.how_known_in(&parts[*own]),
        NodeFound::Nowhere => Known::NotAtAll,
    }
}

/// The bytes that a block was found on, with all its parts.
fn bytes_of(found: &NodeFound) -> Option<Range<usize>> {
    match found {
        NodeFound::Here(lines) => Some(lines.bytes.clone()),
        NodeFound::Divided { parts, .. } => {
            Some(parts.first()?.bytes.start..parts.last()?.bytes.end)
        }
        NodeFound::Nowhere => None,
    }
}

/// `block` where it was found, with a new block for each other part, down the file, and the number that
/// the next new block gets. The new ones are numbered from `next_number` on.
fn where_found(
    block: Block,
    found: NodeFound,
    next_number: BlockNumber,
) -> (Vec<Block>, BlockNumber) {
    match found {
        NodeFound::Nowhere => (vec![block.lost()], next_number),
        NodeFound::Here(lines) => (vec![block.found_at(lines)], next_number),
        NodeFound::Divided { parts, own } => {
            let mut next_number = next_number;
            let mut blocks = Vec::with_capacity(parts.len());
            for (at, lines) in parts.into_iter().enumerate() {
                if at == own {
                    blocks.push(block.clone().found_at(lines));
                } else {
                    blocks.push(Block::new(next_number, block.file().clone(), lines));
                    next_number = next_number.next();
                }
            }
            (blocks, next_number)
        }
    }
}
