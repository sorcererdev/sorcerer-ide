//! Edits typed in the blocks of a document as edits of the blocks' files, wherever the bytes they name are
//! now (§5.2 of the pieces design, "An edit measured before a finding").

use std::collections::BTreeMap;
use std::iter;
use std::ops::Range;

use crate::workspace::{FilePath, LastChange, Refusal};

use super::block_text_edit::{BlockTextEdit, EditInFile};
use super::document::Document;
use super::finding::InABlock;
use super::passed::{Brought, OnItsWay, StillToPass};
use super::refusal::DocumentsRefusal;
use super::stretch::overlap;

impl Document {
    /// `edits` as edits of the blocks' files, those of one file from the top of the file down, block by
    /// block. One whose bytes are in two blocks now gives two, and each names the block that holds its bytes
    /// now.
    ///
    /// Those of one file name one version of it, and one time when it had that version more than once,
    /// or they are refused as `TextChanged`. They may name two findings, as those change no text.
    ///
    /// Two texts put at one byte stay in the order they are sent in. So one typed at the end of a
    /// block lands above one typed at the start of the block that touches it, whichever a window
    /// sent first.
    pub fn in_the_files(
        &self,
        edits: &[BlockTextEdit],
    ) -> Result<Vec<EditInFile>, DocumentsRefusal> {
        self.one_time_of_each_file(edits)?;
        let mut as_measured: Vec<&BlockTextEdit> = edits.iter().collect();
        as_measured.sort_by_key(|edit| {
            let place = self.place_with_those_gone(edit.block);
            (place, edit.range.start, edit.range.end)
        });
        let in_the_files = as_measured.into_iter().map(|edit| self.in_its_file(edit));
        let in_the_files = in_the_files.collect::<Result<Vec<_>, _>>()?;
        none_reaches_into_one_cut(&in_the_files)?;
        let mut now = in_the_files.concat();
        now.sort_by_key(|edit| {
            let range = &edit.edit.range;
            let place = self.place_down_the_files(edit.block);
            (place, range.start, range.end)
        });
        Ok(now)
    }

    /// `Ok` unless two of `edits` are measured in two texts of one file.
    fn one_time_of_each_file(&self, edits: &[BlockTextEdit]) -> Result<(), DocumentsRefusal> {
        let mut named: BTreeMap<&FilePath, LastChange> = BTreeMap::new();
        for edit in edits {
            let block = self.block_or_one_that_went(edit.block)?;
            if !block.knows_the_text_of(edit) {
                continue;
            }
            let time = edit.last_change;
            if *named.entry(block.file()).or_insert(time) != time {
                let file = block.file().clone();
                return Err(Refusal::TextChanged { file }.into());
            }
        }
        Ok(())
    }

    /// `edit`, which was typed in a block, as edits of the block's file.
    ///
    /// - In a whole file a byte of the block is that byte of the file, in any version and after any finding.
    ///   So the edit goes on as it is, and whoever makes it judges its version, its number and its range.
    /// - In a stretch the range is counted in the text that the edit names. It is given where its bytes are
    ///   now (see `where_it_is_now`), in the version now. The text goes in at the first of its parts, and the
    ///   others only take out.
    ///
    /// `51..51` in the block of `now` at `5613ed51`, where it is bytes 986 to 1,044, is the point 1,037
    /// of the file. With `later` typed below it and divided off since the text was read, `50..70` is
    /// `1036..1045` in block 1 and `1045..1056` in block 2.
    fn in_its_file(&self, edit: &BlockTextEdit) -> Result<Vec<EditInFile>, DocumentsRefusal> {
        let block = self.block_or_one_that_went(edit.block)?;
        if block.is_a_whole_file() {
            return Ok(vec![EditInFile {
                block: edit.block,
                edit: block.edit_as_named(edit),
            }]);
        }
        let texts = iter::once(edit.text.as_str()).chain(iter::repeat(""));
        let parts = self.where_it_is_now(edit)?.into_iter().zip(texts);
        let in_the_file = parts.map(|(part, text)| {
            Ok(EditInFile {
                block: part.block,
                edit: self.block(part.block)?.edit_now(&part.range, text),
            })
        });
        in_the_file.collect()
    }

    /// The range of `edit`, which was typed in a stretch, in the blocks that hold its bytes now, from the top
    /// of the file down.
    ///
    /// It is taken through all that happened since the text it names, in the order it happened. A change
    /// leaves it in its block: text that an agent put exactly where the block ends is outside the block, and
    /// a key typed at that end lands before it. A finding may put it in another block, or cut it in two, and
    /// from there on it goes through what that block went through (see `BytesFound::where_is`).
    ///
    /// Refused as `TextChanged` when a change touched the range or put a text between two parts of it, when no
    /// block holds its bytes any more, and when the text that the edit names is not known: it is neither the
    /// one now nor from before one of the last 256 changes and findings. A
    /// range that reaches past the block's text is refused as `OutsideTheBlock`.
    ///
    /// An edit is refused as `TextChanged` too when a guess touched the block it was in and the
    /// line of its place, or a line of its bytes, was not kept whole. A key in `one();` is not put in `and_more();`
    /// (see `KeptLines`). And once a guess touched it, no later finding puts the edit in another block
    /// (see `OnItsWay`): it stays there or is refused.
    fn where_it_is_now(&self, edit: &BlockTextEdit) -> Result<Vec<InABlock>, DocumentsRefusal> {
        let block = self.block_or_one_that_went(edit.block)?;
        let file = || block.file().clone();
        if edit.range.start > edit.range.end {
            return Err(Refusal::NoSuchRange { file: file() }.into());
        }
        let text_changed = || Refusal::TextChanged { file: file() };
        let since = block.passed_since(edit).ok_or_else(text_changed)?;
        let length = since.length_at_the_start();
        if edit.range.end > length.unwrap_or_else(|| block.length()) {
            return Err(DocumentsRefusal::OutsideTheBlock { block: edit.block });
        }
        let as_typed = OnItsWay::starting_at(InABlock {
            block: edit.block,
            range: edit.range.clone(),
        });
        let now = self.brought_to_now(as_typed, since);
        let in_one_piece = now.filter(|parts| self.touch_each_other(parts));
        Ok(in_one_piece.ok_or_else(text_changed)?)
    }

    /// Whether each of `parts`, which are in blocks of one file, ends where the next one begins. A text that
    /// was put where two blocks meet is in neither, and yet it is inside a range that has bytes of both.
    fn touch_each_other(&self, parts: &[InABlock]) -> bool {
        let start_of = |part: &InABlock| {
            let bytes = self.block(part.block).ok()?.bytes()?;
            Some(bytes.start + part.range.start)
        };
        parts.windows(2).all(|two| {
            let end = start_of(&two[0]).map(|start| start + two[0].range.len());
            end.is_some() && end == start_of(&two[1])
        })
    }

    /// `range` after `still_to_pass`, and after what happened then to each block that a finding put
    /// a part of it in. `None` when a part is nowhere, or may not go where its bytes are.
    fn brought_to_now(
        &self,
        range: OnItsWay,
        still_to_pass: StillToPass<'_>,
    ) -> Option<Vec<InABlock>> {
        match still_to_pass.bring(range)? {
            Brought::ToNow(range) => Some(vec![range]),
            Brought::ToAFinding(found, range) => {
                let parts = range.after_the_finding(found)?.into_iter().map(|part| {
                    let holder = self.block_or_one_that_went(part.at.block).ok()?;
                    let after_it = holder.passed_after(found.number)?;
                    self.brought_to_now(part, after_it)
                });
                Some(parts.collect::<Option<Vec<_>>>()?.concat())
            }
        }
    }
}

/// `Ok` unless an edit reaches into another that is cut in parts, and so overlaps it as they were typed.
/// Between two parts it shares no byte with either, and the workspace, which judges all other edits, would let
/// it pass. Each item is one edit, in its parts.
///
/// Of the undivided `50..70` and `59..59`, cut at 59, the second is strictly inside the first.
fn none_reaches_into_one_cut(edits: &[Vec<EditInFile>]) -> Result<(), DocumentsRefusal> {
    for (which, cut) in edits.iter().enumerate().filter(|(_, edit)| edit.len() > 1) {
        let others = edits
            .iter()
            .enumerate()
            .filter(|(other, _)| *other != which);
        let mut others = others.flat_map(|(_, edit)| edit).map(|part| &part.edit);
        let (file, whole) = (&cut[0].edit.file, whole_of(cut));
        if others.any(|other| other.file == *file && overlap(&other.range, &whole)) {
            let file = file.clone();
            return Err(Refusal::EditsOverlap { file }.into());
        }
    }
    Ok(())
}

/// The bytes of the file from the first of `parts`, at least one, to the last. They touch each other.
fn whole_of(parts: &[EditInFile]) -> Range<usize> {
    parts[0].edit.range.start..parts[parts.len() - 1].edit.range.end
}
