//! The documents over a workspace in memory, and what a person and an agent do to them, for the tests of blocks that go
//! and come back.

use std::ops::Range;
use std::sync::Arc;

use sorcerer_ide::documents::commands::add_block::{AddBlockRequest, Added, add_block};
use sorcerer_ide::documents::commands::add_blocks::{
    AddBlocksRequest, AddedOrNot, BlockToAdd, add_blocks,
};
use sorcerer_ide::documents::commands::delete_definition::{
    DefinitionDeleted, DeleteDefinitionRequest, delete_definition,
};
use sorcerer_ide::documents::commands::follow_changes::follow_changes;
use sorcerer_ide::documents::commands::move_block::{MoveBlockRequest, move_block};
use sorcerer_ide::documents::commands::redo::redo;
use sorcerer_ide::documents::commands::remove_all_blocks::remove_all_blocks;
use sorcerer_ide::documents::commands::remove_block::remove_block;
use sorcerer_ide::documents::commands::remove_blocks::{
    RemoveBlocksRequest, RemovedOrNot, remove_blocks,
};
use sorcerer_ide::documents::commands::save_document::save_document;
use sorcerer_ide::documents::commands::shrink_block::shrink_block;
use sorcerer_ide::documents::commands::type_in_blocks::{TypeInBlocksRequest, type_in_blocks};
use sorcerer_ide::documents::commands::undo::{Undone, undo};
use sorcerer_ide::documents::main::Documents;
use sorcerer_ide::documents::queries::definition_in_block::{
    DefinitionInBlockRequest, DefinitionInFile, definition_in_block,
};
use sorcerer_ide::documents::queries::document_text::document_text;
use sorcerer_ide::documents::{
    AgentNamed, BlockNow, BlockNumber, BlockTextEdit, ByteInFile, Direction, DocumentName,
    DocumentsRefusal, GroupNumber, InGroup, Place, Why,
};
use sorcerer_ide::kernel::hex_start::HexStart;
use sorcerer_ide::workspace::commands::edit_text::{EditTextRequest, edit_text};
use sorcerer_ide::workspace::commands::rename_file::{RenameFileRequest, rename_file};
use sorcerer_ide::workspace::commands::replace_node::{ReplaceNodeRequest, replace_node};
use sorcerer_ide::workspace::commands::save_file::{SaveFileRequest, save_file};
use sorcerer_ide::workspace::commands::settle::settle;
use sorcerer_ide::workspace::main::{Announced, TestDisk, Workspace};
use sorcerer_ide::workspace::queries::file_text::file_text;
use sorcerer_ide::workspace::{
    Author, FilePath, NodeLine, SessionNumber, TextEdit, TimeOfTheVersion,
};

use super::fixed_clock::{A_PATH, VERSION_A, held};
use super::lines_of_nodes::{NodesRequest, nodes};

pub const FN_NOW: &str = "fn now(&self) -> SystemTime {";
pub const FN_AT: &str = "pub fn at(time: SystemTime) -> Self {";
pub const IMPL_CLOCK: &str = "impl Clock for FixedClock {";

pub const AGENT: Author = Author::Session(SessionNumber::FIRST);

/// The documents over a workspace, and what it announces.
pub struct Core {
    pub documents: Arc<Documents>,
    pub workspace: Arc<Workspace>,
    pub disk: TestDisk,
    pub announced: Announced,
}

impl Core {
    pub fn over(path: &str, text: &str) -> Core {
        let (workspace, disk, announced) = Workspace::in_memory_announcing();
        disk.write(path, text);
        let workspace = Arc::new(workspace);
        Core {
            documents: Arc::new(Documents::in_memory(Arc::clone(&workspace))),
            workspace,
            disk,
            announced,
        }
    }

    /// Version A with `at` as block 1 and `now` as block 2.
    pub fn with_at_and_now() -> Core {
        let core = Core::over(A_PATH, VERSION_A);
        core.add(A_PATH, FN_AT);
        core.add(A_PATH, FN_NOW);
        core
    }

    pub fn add(&self, path: &str, first_line: &str) -> u64 {
        let node = self.node(path, first_line);
        self.try_to_add(path, Some(&node), Place::Bottom)
            .unwrap()
            .block
            .number
            .0
    }

    /// Adds `node` of the file, or the whole file as it is now.
    pub fn try_to_add(
        &self,
        path: &str,
        node: Option<&NodeLine>,
        place: Place,
    ) -> Result<Added, DocumentsRefusal> {
        self.try_to_show(path, node, None, place)
    }

    /// Adds the same for a place in it, so that a block which shows that place will do.
    pub fn try_to_show(
        &self,
        path: &str,
        node: Option<&NodeLine>,
        at: Option<ByteInFile>,
        place: Place,
    ) -> Result<Added, DocumentsRefusal> {
        let request = AddBlockRequest {
            document: DocumentName::main(),
            file: file(path),
            node: node.map(|node| held(node.id)),
            at,
            place,
        };
        add_block(&self.documents, &request)
    }

    /// The outermost node whose first line is `first_line`, or the file itself for `file`.
    pub fn node(&self, path: &str, first_line: &str) -> NodeLine {
        let nodes = self.nodes(path);
        let is_it = |node: &&NodeLine| match first_line {
            "file" => node.kind == "file",
            _ => node.first_line == first_line && !is_a_root(node),
        };
        nodes.iter().find(is_it).unwrap().clone()
    }

    pub fn nodes(&self, path: &str) -> Vec<NodeLine> {
        let request = NodesRequest {
            file: file(path),
            kind: None,
            lines: None,
        };
        nodes(&self.workspace, &request).unwrap_or_default()
    }

    pub fn blocks(&self) -> Vec<BlockNow> {
        let document = document_text(&self.documents, &DocumentName::main());
        document.unwrap().blocks
    }

    pub fn block(&self, number: u64) -> BlockNow {
        let mut blocks = self.blocks().into_iter();
        blocks.find(|block| block.number.0 == number).unwrap()
    }

    pub fn order(&self) -> Vec<u64> {
        numbers(&self.blocks())
    }

    /// The number and the text of each block.
    pub fn shows(&self) -> Vec<(u64, String)> {
        let blocks = self.blocks().into_iter();
        blocks.map(|block| (block.number.0, block.text)).collect()
    }

    /// Types `text` in place of the bytes `range` of block `number`, as an undo of its own.
    pub fn type_in(&self, number: u64, range: Range<usize>, text: &str) {
        self.try_to_type(&self.block(number), range, text, InGroup::New)
            .unwrap();
    }

    pub fn try_to_type(
        &self,
        block: &BlockNow,
        range: Range<usize>,
        text: &str,
        group: InGroup,
    ) -> Result<GroupNumber, DocumentsRefusal> {
        let request = TypeInBlocksRequest {
            document: DocumentName::main(),
            edits: vec![BlockTextEdit {
                block: block.number,
                version: HexStart::parse(&block.version.to_string()).unwrap(),
                last_change: block.last_change,
                finding: block.finding,
                range,
                text: text.to_string(),
            }],
            group,
            author: Author::Person,
        };
        type_in_blocks(&self.documents, &request).map(|typed| typed.group)
    }

    /// Takes all of the block's text out.
    pub fn empty(&self, number: u64) {
        let length = self.block(number).text.len();
        self.type_in(number, 0..length, "");
    }

    pub fn take_out(&self, number: u64) {
        self.try_to_take_out(number).unwrap();
    }

    pub fn try_to_take_out(&self, number: u64) -> Result<(), DocumentsRefusal> {
        remove_block(&self.documents, &DocumentName::main(), BlockNumber(number))
    }

    pub fn take_all_out(&self) {
        remove_all_blocks(&self.documents, &DocumentName::main()).unwrap();
    }

    /// Moves block `number` one place that way.
    pub fn try_to_move(&self, number: u64, to: Direction) -> Result<(), DocumentsRefusal> {
        let request = MoveBlockRequest {
            document: DocumentName::main(),
            block: BlockNumber(number),
            to,
        };
        move_block(&self.documents, &request)
    }

    /// Shows the whole file, in the place of its blocks, as `space z` on one of them does. Gives the block that shows it.
    pub fn show_the_whole_file(&self, path: &str) -> u64 {
        let added = self.try_to_add(path, None, Place::Bottom).unwrap();
        added.block.number.0
    }

    /// Goes back from block `number` to those that it took the place of, as `space z` on a whole file does.
    pub fn shrink(&self, number: u64) -> Vec<BlockNow> {
        self.try_to_shrink(number).unwrap()
    }

    pub fn try_to_shrink(&self, number: u64) -> Result<Vec<BlockNow>, DocumentsRefusal> {
        shrink_block(&self.documents, &DocumentName::main(), BlockNumber(number))
    }

    /// The definition around `byte` of the text of `block`, as `space d` asks for it.
    pub fn definition_at(
        &self,
        block: &BlockNow,
        byte: usize,
    ) -> Result<Option<DefinitionInFile>, DocumentsRefusal> {
        let request = DefinitionInBlockRequest {
            document: DocumentName::main(),
            block: block.number,
            version: HexStart::parse(&block.version.to_string()).unwrap(),
            last_change: block.last_change,
            finding: block.finding,
            byte,
        };
        definition_in_block(&self.documents, &request)
    }

    pub fn try_to_delete(
        &self,
        found: &DefinitionInFile,
    ) -> Result<DefinitionDeleted, DocumentsRefusal> {
        let node = found.definition.node;
        // One that shares a line has no hash of its lines. It is refused whatever is given.
        let lines_hash = found.definition.lines_hash.unwrap_or(node.hash);
        let request = DeleteDefinitionRequest {
            document: DocumentName::main(),
            file: found.file.clone(),
            node: held(node),
            lines_hash: HexStart::parse(&lines_hash.to_string()).unwrap(),
            author: Author::Person,
        };
        delete_definition(&self.documents, &request)
    }

    /// The definition around the first `mark` in the text of block `number`.
    pub fn definition_around(&self, number: u64, mark: &str) -> DefinitionInFile {
        let block = self.block(number);
        let byte = block.text.find(mark).unwrap();
        self.definition_at(&block, byte).unwrap().unwrap()
    }

    /// `space d` with the cursor at the first `mark` of block `number`, and yes to the question.
    pub fn delete_around(&self, number: u64, mark: &str) -> DefinitionDeleted {
        self.try_to_delete(&self.definition_around(number, mark))
            .unwrap()
    }

    /// An agent shows nodes of files, each by its path, its first line and why, in one call.
    pub fn agent_adds(&self, blocks: &[(&str, &str, &str)]) -> Vec<AddedOrNot> {
        self.adds_as(&first_agent(), blocks)
    }

    pub fn adds_as(&self, agent: &AgentNamed, blocks: &[(&str, &str, &str)]) -> Vec<AddedOrNot> {
        let named = blocks.iter().map(|(path, first_line, why)| {
            let node = self.node(path, first_line);
            block_to_add(path, Some(&node), why)
        });
        self.try_to_add_as(agent, named.collect()).unwrap()
    }

    pub fn try_to_add_as(
        &self,
        agent: &AgentNamed,
        blocks: Vec<BlockToAdd>,
    ) -> Result<Vec<AddedOrNot>, DocumentsRefusal> {
        let request = AddBlocksRequest {
            document: DocumentName::main(),
            agent: agent.clone(),
            blocks,
            place: Place::Bottom,
        };
        add_blocks(&self.documents, &request)
    }

    /// The same agent takes blocks out, in one call.
    pub fn agent_takes_out(&self, blocks: &[u64]) -> Vec<RemovedOrNot> {
        self.takes_out_as(&first_agent(), blocks)
    }

    pub fn takes_out_as(&self, agent: &AgentNamed, blocks: &[u64]) -> Vec<RemovedOrNot> {
        let request = RemoveBlocksRequest {
            document: DocumentName::main(),
            agent: agent.clone(),
            blocks: block_numbers(blocks),
        };
        remove_blocks(&self.documents, &request).unwrap()
    }

    pub fn undo(&self) -> Undone {
        self.try_to_undo().unwrap()
    }

    pub fn try_to_undo(&self) -> Result<Undone, DocumentsRefusal> {
        undo(&self.documents, &DocumentName::main(), Author::Person)
    }

    pub fn redo(&self) -> Undone {
        self.try_to_redo().unwrap()
    }

    pub fn try_to_redo(&self) -> Result<Undone, DocumentsRefusal> {
        redo(&self.documents, &DocumentName::main(), Author::Person)
    }

    /// An agent puts `text` in place of the outermost node whose first line is `first_line`.
    pub fn agent_replaces(&self, path: &str, first_line: &str, text: &str) {
        let request = ReplaceNodeRequest {
            file: file(path),
            node: held(self.node(path, first_line).id),
            text: text.to_string(),
            author: AGENT,
        };
        replace_node(&self.workspace, &request).unwrap();
        self.follow();
    }

    /// An agent puts `text` in place of the bytes `range` of the file, exactly.
    pub fn agent_types(&self, path: &str, range: Range<usize>, text: &str) {
        let now = file_text(&self.workspace, &file(path)).unwrap();
        let request = EditTextRequest {
            edits: vec![TextEdit {
                file: file(path),
                version: HexStart::parse(&now.version.to_string()).unwrap(),
                time: TimeOfTheVersion::Latest,
                range,
                text: text.to_string(),
            }],
            author: AGENT,
        };
        edit_text(&self.workspace, &request).unwrap();
    }

    pub fn agent_saves(&self, path: &str) {
        let request = SaveFileRequest {
            file: Some(file(path)),
            author: AGENT,
        };
        save_file(&self.workspace, &request).unwrap();
    }

    pub fn rename(&self, from: &str, to: &str) {
        let request = RenameFileRequest {
            file: file(from),
            to: file(to),
            author: AGENT,
        };
        rename_file(&self.workspace, &request).unwrap();
        self.follow();
    }

    /// Saves the document, and gives the files that were written, in their order.
    pub fn space_w(&self) -> Vec<String> {
        let saved = save_document(&self.documents, &DocumentName::main(), Author::Person).unwrap();
        self.follow();
        let written = saved.into_iter().filter(|saved| saved.outcome.is_ok());
        written.map(|saved| saved.file.to_string()).collect()
    }

    pub fn follow(&self) {
        follow_changes(&self.documents, &self.announced.take());
    }

    /// Settles the file, and follows that: the nodes of its blocks are found.
    pub fn settle(&self, path: &str) {
        self.follow();
        settle(&self.workspace, &file(path)).unwrap();
        self.follow();
    }

    pub fn text(&self, path: &str) -> String {
        file_text(&self.workspace, &file(path)).unwrap().text
    }
}

/// Session 1, which works on a task.
pub fn first_agent() -> AgentNamed {
    AgentNamed {
        session: SessionNumber::FIRST,
        name: "task 1  show the clock".to_string(),
    }
}

/// Session 2, which was joined by hand.
pub fn second_agent() -> AgentNamed {
    AgentNamed {
        session: SessionNumber::FIRST.next(),
        name: "claude-code 2.1".to_string(),
    }
}

/// The node, or the whole file, as an agent names it with `why`.
pub fn block_to_add(path: &str, node: Option<&NodeLine>, why: &str) -> BlockToAdd {
    BlockToAdd {
        file: file(path),
        node: node.map(|node| held(node.id)),
        why: Why::read(why).unwrap().0,
    }
}

pub fn file(path: &str) -> FilePath {
    FilePath::new(path).unwrap()
}

pub fn is_a_root(node: &NodeLine) -> bool {
    ["file", "source_file", "document"].contains(&node.kind.as_str())
}

pub fn numbers(blocks: &[BlockNow]) -> Vec<u64> {
    blocks.iter().map(|block| block.number.0).collect()
}

pub fn block_numbers(numbers: &[u64]) -> Vec<BlockNumber> {
    numbers.iter().copied().map(BlockNumber).collect()
}

/// Checks that `undone` brought back the blocks `shown` and that the blocks `stayed_away` did not come.
pub fn assert_turned(undone: &Undone, shown: &[u64], stayed_away: &[u64]) {
    assert_eq!(undone.shown, block_numbers(shown), "shown");
    assert_eq!(
        undone.stayed_away,
        block_numbers(stayed_away),
        "stayed away"
    );
}
