//! The tools an agent can call.

/// One of the tools, each one command or query of the workspace, or a search in the list of the repository.
///
/// `Tool::named("read_node")` is `Some(Tool::ReadNode)`, and `Tool::ReadNode.name()` is
/// `"read_node"` again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Find,
    Search,
    Nodes,
    ReadNode,
    ReplaceNode,
    InsertNode,
    DeleteNode,
    CreateFile,
    DeleteFile,
    RenameFile,
    SaveFile,
    UnsavedFiles,
    Blocks,
    AddBlocks,
    RemoveBlocks,
}

impl Tool {
    /// Every tool, in the order an agent is told of them.
    pub const ALL: [Tool; 15] = [
        Tool::Find,
        Tool::Search,
        Tool::Nodes,
        Tool::ReadNode,
        Tool::ReplaceNode,
        Tool::InsertNode,
        Tool::DeleteNode,
        Tool::CreateFile,
        Tool::DeleteFile,
        Tool::RenameFile,
        Tool::SaveFile,
        Tool::UnsavedFiles,
        Tool::Blocks,
        Tool::AddBlocks,
        Tool::RemoveBlocks,
    ];

    /// Those that change nothing, for an agent that is only asked a question.
    pub const READING: [Tool; 7] = [
        Tool::Find,
        Tool::Search,
        Tool::Nodes,
        Tool::ReadNode,
        Tool::UnsavedFiles,
        Tool::Blocks,
        Tool::AddBlocks,
    ];

    /// What `find` can look for, in the words of its argument `what`.
    pub const KINDS_TO_FIND: [&str; 2] = ["definitions", "files"];

    /// The name an agent calls the tool by, such as `replace_node`.
    pub fn name(self) -> &'static str {
        match self {
            Tool::Find => "find",
            Tool::Search => "search",
            Tool::Nodes => "nodes",
            Tool::ReadNode => "read_node",
            Tool::ReplaceNode => "replace_node",
            Tool::InsertNode => "insert_node",
            Tool::DeleteNode => "delete_node",
            Tool::CreateFile => "create_file",
            Tool::DeleteFile => "delete_file",
            Tool::RenameFile => "rename_file",
            Tool::SaveFile => "save_file",
            Tool::UnsavedFiles => "unsaved_files",
            Tool::Blocks => "blocks",
            Tool::AddBlocks => "add_blocks",
            Tool::RemoveBlocks => "remove_blocks",
        }
    }

    /// The tool with this name, or `None` when there is none: `replace_nodes` is not a tool.
    pub fn named(name: &str) -> Option<Tool> {
        Tool::ALL.into_iter().find(|tool| tool.name() == name)
    }

    /// The names of the arguments the tool takes, such as `file`, `node` and `text` for
    /// `replace_node`, and `file`, `before`, `after` and `text` for `insert_node`.
    /// `unsaved_files` takes none.
    pub fn arguments(self) -> &'static [&'static str] {
        match self {
            Tool::Find => &["what", "name"],
            Tool::Search => &["text"],
            Tool::Nodes => &["file", "kind", "lines"],
            Tool::ReadNode => &["file", "node"],
            Tool::ReplaceNode => &["file", "node", "text"],
            Tool::InsertNode => &["file", "before", "after", "text"],
            Tool::DeleteNode | Tool::DeleteFile => &["file", "node"],
            Tool::CreateFile => &["file", "text"],
            Tool::RenameFile => &["file", "to"],
            Tool::SaveFile => &["file"],
            Tool::AddBlocks | Tool::RemoveBlocks => &["blocks"],
            Tool::UnsavedFiles | Tool::Blocks => &[],
        }
    }

    /// The names of the arguments the tool cannot be called without: `file` and `node` for
    /// `read_node`. `kind` and `lines` of `nodes` are not among them, nor are `before` and `after`
    /// of `insert_node`, of which one is needed.
    pub fn required_arguments(self) -> &'static [&'static str] {
        match self {
            Tool::Find => &["what", "name"],
            Tool::Search => &["text"],
            Tool::Nodes | Tool::SaveFile => &["file"],
            Tool::ReadNode | Tool::DeleteNode | Tool::DeleteFile => &["file", "node"],
            Tool::ReplaceNode => &["file", "node", "text"],
            Tool::InsertNode | Tool::CreateFile => &["file", "text"],
            Tool::RenameFile => &["file", "to"],
            Tool::AddBlocks | Tool::RemoveBlocks => &["blocks"],
            Tool::UnsavedFiles | Tool::Blocks => &[],
        }
    }

    /// What the tool does, in the words an agent is shown beside its name.
    pub fn description(self) -> &'static str {
        match self {
            Tool::Find => {
                "Find definitions or files anywhere in the repository by a few letters of their name. Gives the node id \
                 of each definition, for `read_node`."
            }
            Tool::Search => {
                "Find a plain text in every file of the repository, unsaved changes included, like grep but with no \
                 patterns. Small letters match any case. Gives each line, and the node id of the definition around it, \
                 for `read_node`."
            }
            Tool::Nodes => {
                "The nodes of a file: id, kind, lines and first line of each. Over 200 nodes it \
                 gives a count of each kind instead, so narrow by `kind` or `lines`."
            }
            Tool::ReadNode => "The text of one node as it is now, with its id and lines.",
            Tool::ReplaceNode => {
                "Replace the whole text of one node with `text`, exactly as given, with no line \
                 break added. Give the id you read; it is refused if the node changed since. The \
                 change is not on the disk until `save_file`. Every line stands as you give it, so a \
                 line after the first carries its own indent. In YAML the indent says what a line is \
                 part of, and text that would land outside the node's place is refused. A wrong indent \
                 inside the text is not always refused: compare the new nodes and the text as it \
                 landed, in the reply, with what you meant."
            }
            Tool::InsertNode => {
                "Put new code beside a node, on lines of its own: give the id of the node as \
                 `after` or `before`. The comments and attributes above a node (a doc \
                 comment, or the comment above a pair) and a comment after it on its line count \
                 as part of it. Only the first line is indented for you; every \
                 later line must carry the indent it is to have in the file, as `read_node` shows \
                 the lines of the node beside it. In YAML the indent says what a line is part of, and \
                 text that would land outside the place you gave is refused. A wrong indent inside \
                 the text is not always refused: compare the list of new nodes and the text as it \
                 landed, in the reply, with what you meant. For \
                 `- name: c` and `run: z` below `      - name: b`, give `- name: c` and \
                 `        run: z`. Blank lines at the ends of the text are dropped, \
                 and the spacing around it is set for you. The change is not on the disk until \
                 `save_file`."
            }
            Tool::DeleteNode => {
                "Delete a node, with the comments and attributes above it and a comment after it \
                 on its line. Give the id you read; it is refused if the node changed since. The \
                 answer shows every line that went. The change is not on the disk until \
                 `save_file`."
            }
            Tool::CreateFile => {
                "Make a new file with `text`, exactly as given. It is refused if a file is \
                 already there. The file is not on the disk until `save_file`, which makes any \
                 missing folders."
            }
            Tool::DeleteFile => {
                "Delete a file. It goes from the disk at once, with any unsaved changes. Give \
                 the id of the file's own node, which `nodes` lists as kind `file`; it is \
                 refused if the file changed since."
            }
            Tool::RenameFile => {
                "Give a file a new path. It is renamed on the disk at once, and missing folders \
                 are made. It is refused if something is already there. Unsaved changes stay \
                 unsaved under the new name. The ids you hold go on working, unless the type of \
                 the file changes, as from `a.md` to `a.yaml`: then list the nodes again with \
                 `nodes`."
            }
            Tool::SaveFile => "Write one file's changes to the disk.",
            Tool::UnsavedFiles => "The files with changes not yet on the disk, whoever made them.",
            Tool::Blocks => {
                "The person's buffer: the blocks of code that they see, top first. Each has its number, file and lines, \
                 and who brought it and why where an agent did."
            }
            Tool::AddBlocks => {
                "Show code to the person: up to 20 definitions or whole files, added at the bottom of their buffer in \
                 the order you give. For each give `file`, the `node` id as `find`, `search` or `nodes` gave it (leave \
                 it out for the whole file), and `why`: a few words for the person, at most 120 characters, that say \
                 why they should read it. It changes no file. Code that is shown already is not added again."
            }
            Tool::RemoveBlocks => {
                "Take blocks out of the person's buffer, by the numbers that `blocks` and `add_blocks` give. It changes \
                 no file, and the person can undo it. A block that the person's cursor is in stays."
            }
        }
    }

    /// What an argument is, in the words an agent is shown beside its name: for `read_node`,
    /// `node` is "The whole id of the node, as `nodes` gives it, such as
    /// 106@5613ed51.76887934." Most arguments mean the same in every tool that takes them; `file`
    /// and `text` differ between tools, so the tool is asked too.
    pub fn argument_description(self, argument: &str) -> &'static str {
        match (self, argument) {
            (Tool::CreateFile, "file") => {
                "The new file's path from the repository's root, such as src/new.rs."
            }
            (_, "file") => "The file's path from the repository's root, such as src/main.rs.",
            (_, "to") => "The file's new path from the repository's root, such as src/new_name.rs.",
            (Tool::DeleteFile, "node") => {
                "The whole id of the file's own node, as `nodes` gives it for kind `file`, such as \
                 0@6c751d0e.4671137c."
            }
            (_, "kind") => "Only nodes of this kind, such as function_item.",
            (_, "lines") => {
                "Only nodes with a line in this range: the first and the last line, counted from \
                 1, both included, such as [35, 37]."
            }
            (_, "node") => {
                "The whole id of the node, as `nodes` gives it, such as 106@5613ed51.76887934."
            }
            (_, "before") => {
                "The whole id of the node to put the text above, as `nodes` gives it. Give this or `after`, not both."
            }
            (_, "after") => {
                "The whole id of the node to put the text below, as `nodes` gives it. Give this or `before`, not both."
            }
            (Tool::InsertNode, "text") => {
                "The new code. Where the lines around it end with a comma, end it with one too. \
                 In JSON a new last member goes `before` the last one, with its comma, or replace \
                 the object."
            }
            (Tool::CreateFile, "text") => "The file's whole text. It may be empty.",
            (Tool::Search, "text") => {
                "What to look for: a part of one line, such as `self.time`. Its blanks count."
            }
            (_, "text") => "The node's whole new text.",
            (_, "what") => "What to find: `definitions` or `files`.",
            (_, "name") => {
                "A few letters of the name, such as `now`. A space begins another word, which may also be of the path: \
                 `now clock`."
            }
            (Tool::AddBlocks, "blocks") => "The code to show, 1 to 20 definitions or files.",
            (_, "blocks") => "The numbers of the blocks, 1 to 20 of them, such as [3, 7].",
            (_, "why") => "Why the person should read it, in a few words.",
            _ => "",
        }
    }
}
