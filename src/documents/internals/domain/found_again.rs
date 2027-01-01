//! A document once the nodes of its blocks of one file were looked for again, or the file cannot be read,
//! and what is told of that (§5.2 of the pieces design).

use std::cmp::{max, min};
use std::collections::BTreeMap;
use std::ops::Range;
use std::sync::Arc;

use crate::kernel::hash::Version;

use crate::workspace::{FilePath, FileText, NodeFound, NodeSought};

use super::block::{Block, BlockNow, BlockNumber, Known};
use super::document::{Document, Gone, KEPT_GONE};
use super::document_event::DocumentEvent;
use super::document_name::DocumentName;
use super::finding::BytesFound;
use super::list_number::ListNumber;
use super::stretch::overlap;

impl Document {
    /// The nodes of the blocks of `file`, shown and away, as they are to be looked for in `text`, in the
    /// document's order.
    pub fn sought_in(&self, file: &FilePath, text: &FileText) -> Vec<NodeSought> {
        self.shown_and_away_of(file)
            .map(|block| block.sought_in(text.version, text.last_change))
            .collect()
    }

    /// The document with its blocks of `file` where their nodes were found. `found` has one answer for
    /// each of them, in the document's order.
    ///
    /// - A block found takes the lines and the label of its node.
    /// - A divided one keeps its number for its own part. Each other part is a new block with the next
    ///   number, just above it or below it, as the parts lie in the file. The groups that name the divided one
    ///   name them too.
    /// - One that is nowhere is lost, and so is one that a guess put over another (see
    ///   `with_none_over_another`).
    /// - One that holds nothing but blanks, beside another block of the file, goes, and that one gets its
    ///   bytes (see `without_blank_blocks_beside_others`).
    /// - An away block is alone. It takes the lines and the label of its node, or is lost. It is not divided while
    ///   nobody sees the parts: it keeps all its bytes, and is divided once it is shown.
    ///
    /// With `later` typed below `now` in block 1, the document `[1]` becomes `[1, 2]`: block 1 is `now`
    /// and the blank line on lines 35 to 38, and block 2 is `later` on line 39.
    pub fn found_again(self, file: &FilePath, found: Vec<NodeFound>, text: &FileText) -> Document {
        let looked_for: Vec<&Block> = self.shown_and_away_of(file).collect();
        let found = with_none_over_another(&looked_for, found, &text.text);
        self.clone()
            .with_blocks_where_found(file, found, &text.text)
            .with_their_order_from_the_bytes(file)
            .without_blank_blocks_beside_others(file, &text.text)
            .with_the_finding_counted(&self, file, text.version)
    }

    fn with_blocks_where_found(
        self,
        file: &FilePath,
        found: Vec<NodeFound>,
        text: &str,
    ) -> Document {
        let mut found = found.into_iter();
        let mut next_number = self.next_number;
        let mut groups = self.groups;
        let mut blocks = Vec::with_capacity(self.blocks.len());
        for block in self.blocks {
            if block.file() == file {
                let found = found.next().expect("each block of the file has an answer");
                let divided = block.number();
                let (parts, next) = where_found(block, found, next_number, text);
                let new = parts.iter().map(Block::number);
                let new: Vec<BlockNumber> = new.filter(|part| *part != divided).collect();
                groups = groups.with_a_block_divided(divided, &new);
                blocks.extend(parts);
                next_number = next;
            } else {
                blocks.push(block);
            }
        }
        Document {
            blocks,
            next_number,
            groups,
            ..self
        }
    }

    /// The document with `down_the_files` worked out anew for the blocks of `file`, from their bytes. Two
    /// at one byte keep the order they had. One that is nowhere comes last, until it is found.
    pub(super) fn with_their_order_from_the_bytes(self, file: &FilePath) -> Document {
        let held = self.down_the_files.iter().copied();
        let new = self.blocks.iter().map(Block::number);
        let new = new.filter(|number| !self.down_the_files.contains(number));
        let is_of_the_file = |number: &BlockNumber| {
            let block = self.shown_or_away(*number);
            block.is_some_and(|block| block.file() == file)
        };
        let start = |number: &BlockNumber| {
            let bytes = self.shown_or_away(*number).and_then(Block::bytes);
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

    /// The document without the blocks of `file` that hold nothing but blanks, or nothing at all, and
    /// border another block of it. Their bytes go to the block they border, the one above first, so no line
    /// leaves the document. Of several that border each other and no other block the highest stays. Before that each
    /// line is made one block's where it can be (see `on_whole_lines`).
    ///
    /// `later` is typed below `now` from the end of its last line, as `o` does it, and undone. All that is
    /// left in the block of `later` is the line end that `now` had, and `now` gets it back.
    fn without_blank_blocks_beside_others(self, file: &FilePath, text: &str) -> Document {
        let bytes_now: BTreeMap<BlockNumber, Range<usize>> = self
            .placed_down(file, text)
            .into_iter()
            .fold(Vec::new(), |above, next| on_whole_lines(above, next, text))
            .into_iter()
            .fold(Vec::new(), joined_down_the_file)
            .into_iter()
            .map(|placed| (placed.number, placed.bytes))
            .collect();
        let has_gone =
            |block: &&Block| block.bytes().is_some() && !bytes_now.contains_key(&block.number());
        let gone: Vec<BlockNumber> = self
            .blocks_of(file)
            .filter(has_gone)
            .map(Block::number)
            .collect();
        self.without(&gone)
            .with_blocks_of(file, |block| match bytes_now.get(&block.number()) {
                Some(bytes) => block.over(bytes.clone(), text),
                None => block,
            })
    }

    /// The blocks of `file` that are in its `text`, from its top down.
    fn placed_down(&self, file: &FilePath, text: &str) -> Vec<Placed> {
        self.down_the_files
            .iter()
            .filter_map(|number| self.block(*number).ok())
            .filter(|block| block.file() == file)
            .filter_map(|block| {
                let bytes = block.bytes()?.clone();
                Some(Placed {
                    number: block.number(),
                    is_blank: is_blank(text, &bytes),
                    bytes,
                })
            })
            .collect()
    }

    /// The document with its block of the whole of `file` shown again, with all of `text`, when it was
    /// nowhere. `None` when it has no such block.
    pub fn with_its_whole_file(&self, file: &FilePath, text: &FileText) -> Option<Document> {
        self.has_a_whole_file_nowhere(file).then(|| {
            self.clone()
                .with_blocks_of(file, |block| block.with_its_whole_file(text))
        })
    }

    /// Whether a block of the whole of `file` is nowhere.
    pub fn has_a_whole_file_nowhere(&self, file: &FilePath) -> bool {
        self.shown_and_away_of(file)
            .any(Block::is_a_whole_file_nowhere)
    }

    /// This document, which came of `before` by a finding in the text `version` of `file`, with that finding
    /// counted when it moved an edge, made a block or took one out. A block that was only lost, or has
    /// another label, does not count.
    ///
    /// Each block of the file then remembers where the bytes it had went, and has the new number. So do
    /// those that went, which the document keeps for the keys that still name them. The block of a whole
    /// file needs neither: its bytes are the file's whatever is found.
    ///
    /// Where the bytes went is said of a block whose edges were a guess too. What an edit
    /// measured before went through says whether it may go there (see `OnItsWay`).
    fn with_the_finding_counted(
        self,
        before: &Document,
        file: &FilePath,
        version: Version,
    ) -> Document {
        let had = before.bytes_of_blocks(file, version);
        let has = self.bytes_of_blocks(file, version);
        let went: Vec<&Block> = before
            .blocks_of(file)
            .filter(|block| self.block(block.number()).is_err())
            .collect();
        let moved_an_edge = has.iter().any(|held| !had.contains(held));
        if went.is_empty() && !moved_an_edge {
            return self;
        }
        let number = self.findings.next();
        let after_it = |block: Block| {
            if block.is_a_whole_file() {
                return block;
            }
            let held = had.iter().find(|held| held.block == block.number());
            let found = held.map_or_else(
                || BytesFound::of_no_text(number),
                |held| BytesFound::of(number, held, &has),
            );
            let before = before.block(block.number()).ok();
            block.after_the_finding(found, before)
        };
        let went = went.into_iter().map(|block| Gone {
            block: after_it(block.clone()),
            above: before.block_above_in_its_file(block),
        });
        let mut gone = self.gone.clone();
        gone.extend(went.map(Arc::new));
        gone.drain(..gone.len().saturating_sub(KEPT_GONE));
        Document {
            findings: number,
            gone,
            ..self.with_blocks_of(file, after_it)
        }
    }

    pub(super) fn without(mut self, gone: &[BlockNumber]) -> Document {
        self.blocks.retain(|block| !gone.contains(&block.number()));
        self.down_the_files.retain(|number| !gone.contains(number));
        self
    }

    /// What is told once this document came of `before`, whose blocks of `file` were looked for in `text`:
    /// one `BlockLost` for each block that is lost now and was not, and then one `BlocksChanged`.
    ///
    /// - After a finding with a new number that has every block of the file in full, as the edits typed from
    ///   now on name that number, and a block that went is not in its order.
    /// - Else it has those with another label or on other lines than before, and is not told when there
    ///   are none.
    ///
    /// When `later` is divided off from `now`, block 1 and the new block 2 are both in full. When `now` only
    /// has another name, block 1 is, with the finding it had.
    pub fn told_of_the_finding(
        &self,
        name: &DocumentName,
        before: &Document,
        file: &FilePath,
        text: &FileText,
    ) -> Vec<DocumentEvent> {
        let is_counted = self.findings != before.findings;
        let is_news = |block: &&Block| match before.block(block.number()) {
            Ok(before) => block.bytes().is_some() && block.is_news_after(before),
            Err(_) => true,
        };
        let news: Vec<BlockNow> = self
            .blocks_of(file)
            .filter(|block| is_counted || is_news(block))
            .map(|block| block.read_in(text))
            .collect();
        let mut told = self.told_of_those_lost(name, before);
        if is_counted || !news.is_empty() {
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
            .blocks()
            .filter(|block| block.is_lost() && !was_lost(block));
        lost_now
            .map(|block| DocumentEvent::BlockLost {
                document: name.clone(),
                block: block.number().0,
                list: ListNumber::default(),
            })
            .collect()
    }

    /// What is told of the list of this document, whose name is `name`: which blocks are shown, in order, and
    /// `blocks` in full.
    pub fn list_changed(&self, name: &DocumentName, blocks: Vec<BlockNow>) -> DocumentEvent {
        self.list_changed_by(None, name, blocks)
    }

    /// The same where the agent called `by` changed the list.
    pub fn list_changed_by(
        &self,
        by: Option<&str>,
        name: &DocumentName,
        blocks: Vec<BlockNow>,
    ) -> DocumentEvent {
        let order = self.order();
        let in_sight = blocks.into_iter();
        let in_sight = in_sight.filter(|block| order.contains(&block.number));
        DocumentEvent::BlocksChanged {
            document: name.clone(),
            list: ListNumber::default(),
            blocks: in_sight.collect(),
            order,
            by: by.map(str::to_string),
        }
    }
}

/// `found`, the answers for `blocks`, with `Nowhere` in place of each that shares a byte with one placed
/// before it. Those whose edges were kept are placed first, then those followed by a guess, and then those
/// that were nowhere, each kind in the document's order.
///
/// So of two blocks `fn a() {` whose file has one such function left, the upper one is that function and
/// the lower one is lost. A block that was lost takes no node from one that is shown, and an emptied one
/// takes none from one that has a text. A block with nothing but blanks has no node, so it is in the way
/// of no other. An away block is in the way of none, and none is in its way.
fn with_none_over_another(blocks: &[&Block], found: Vec<NodeFound>, text: &str) -> Vec<NodeFound> {
    let is_empty = |at: usize| blocks[at].bytes().is_some_and(Range::is_empty);
    let shown = (0..found.len()).filter(|at| blocks[*at].is_shown());
    let mut best_known_first: Vec<usize> = shown.collect();
    best_known_first.sort_by_key(|at| (how_known(blocks[*at], &found[*at]), is_empty(*at)));
    let mut placed: Vec<Range<usize>> = Vec::new();
    let mut apart = found;
    for at in best_known_first {
        let Some(bytes) = bytes_of(&apart[at]).filter(|bytes| !is_blank(text, bytes)) else {
            continue;
        };
        if placed.iter().any(|other| overlap(other, &bytes)) {
            apart[at] = NodeFound::Nowhere;
        } else {
            placed.push(bytes);
        }
    }
    apart
}

/// Whether `bytes` of `text` hold nothing but blanks and line ends, or nothing at all.
fn is_blank(text: &str, bytes: &Range<usize>) -> bool {
    text[bytes.clone()].trim().is_empty()
}

/// A block of a file on the way down that file, as the blank ones are joined to their neighbors.
struct Placed {
    number: BlockNumber,
    bytes: Range<usize>,
    is_blank: bool,
}

impl Placed {
    /// The two in one: the one that is not blank, or else this one, which is the higher.
    fn joined_with(self, next: Placed) -> Placed {
        let bytes = self.bytes.start..max(self.bytes.end, next.bytes.end);
        let stays = if self.is_blank && !next.is_blank {
            next
        } else {
            self
        };
        Placed { bytes, ..stays }
    }
}

/// `above`, blocks of `text` from the top of their file down, and `next`, the one below them. Where the last of them
/// ends inside a line that `next` goes on with, the line goes whole to the one that has something on it. Where both have
/// something on it, each keeps its part.
///
/// `fn later` was typed at the `f` of `    fn now` and undone. The four blanks are then in the block that `later` had,
/// and go to that of `now`. A line end that is left in a block below a `}` goes to the block of the `}`.
fn on_whole_lines(mut above: Vec<Placed>, next: Placed, text: &str) -> Vec<Placed> {
    let next = match above.last_mut() {
        Some(last) if last.bytes.end == next.bytes.start => {
            let edge = edge_between(&last.bytes, &next.bytes, text);
            last.bytes.end = edge;
            Placed {
                bytes: edge..next.bytes.end,
                ..next
            }
        }
        _ => next,
    };
    above.push(next);
    above
}

/// Where `upper` is to end and `lower`, which begins where that ends now, is to begin.
fn edge_between(upper: &Range<usize>, lower: &Range<usize>, text: &str) -> usize {
    let edge = upper.end;
    let begun = &text[upper.start..edge];
    let begun_at = begun
        .rfind('\n')
        .map_or(upper.start, |end| upper.start + end + 1);
    let goes_on = &text[lower.clone()];
    let ends_at = goes_on.find('\n').map_or(lower.end, |end| edge + end + 1);
    if is_blank(text, &(begun_at..edge)) {
        begun_at
    } else if is_blank(text, &(edge..ends_at)) {
        ends_at
    } else {
        edge
    }
}

/// `above`, blocks from the top of their file down, and `next`, which begins no higher than the last of
/// them. Two that touch, one of them blank, are joined.
fn joined_down_the_file(mut above: Vec<Placed>, next: Placed) -> Vec<Placed> {
    match above.pop() {
        None => above.push(next),
        Some(last) if next.bytes.start <= last.bytes.end && (last.is_blank || next.is_blank) => {
            above.push(last.joined_with(next));
        }
        Some(mut last) => {
            // A blank block joined to it may have reached into the bytes that `next` was found on.
            last.bytes.end = min(last.bytes.end, next.bytes.start);
            above.extend([last, next]);
        }
    }
    above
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
/// the next new block gets. The new ones are numbered from `next_number` on. An away block keeps the bytes of
/// all its parts, in `text`, and the mark of its own.
fn where_found(
    block: Block,
    found: NodeFound,
    next_number: BlockNumber,
    text: &str,
) -> (Vec<Block>, BlockNumber) {
    let all_its_bytes = bytes_of(&found);
    match found {
        NodeFound::Nowhere => (vec![block.lost()], next_number),
        NodeFound::Here(lines) => (vec![block.found_at(lines)], next_number),
        NodeFound::Divided { mut parts, own } if !block.is_shown() => {
            let found = block.found_at(parts.swap_remove(own));
            let undivided = match all_its_bytes {
                Some(bytes) => found.over(bytes, text),
                None => found,
            };
            (vec![undivided], next_number)
        }
        NodeFound::Divided { parts, own } => {
            let mut next_number = next_number;
            let mut blocks = Vec::with_capacity(parts.len());
            for (at, lines) in parts.into_iter().enumerate() {
                if at == own {
                    blocks.push(block.clone().found_at(lines));
                } else {
                    let part = Block::new(next_number, block.file().clone(), lines);
                    blocks.push(part.with_role(block.role().cloned()));
                    next_number = next_number.next();
                }
            }
            (blocks, next_number)
        }
    }
}
