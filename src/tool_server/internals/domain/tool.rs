//! The seven tools an agent can call.

/// One of the seven tools, each one command or query of the workspace.
///
/// `Tool::named("read_node")` is `Some(Tool::ReadNode)`, and `Tool::ReadNode.name()` is
/// `"read_node"` again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Nodes,
    ReadNode,
    ReplaceNode,
    InsertNode,
    CreateFile,
    SaveFile,
    UnsavedFiles,
}

impl Tool {
    /// Every tool, in the order an agent is told of them.
    pub const ALL: [Tool; 7] = [
        Tool::Nodes,
        Tool::ReadNode,
        Tool::ReplaceNode,
        Tool::InsertNode,
        Tool::CreateFile,
        Tool::SaveFile,
        Tool::UnsavedFiles,
    ];

    /// The name an agent calls the tool by, such as `replace_node`.
    pub fn name(self) -> &'static str {
        match self {
            Tool::Nodes => "nodes",
            Tool::ReadNode => "read_node",
            Tool::ReplaceNode => "replace_node",
            Tool::InsertNode => "insert_node",
            Tool::CreateFile => "create_file",
            Tool::SaveFile => "save_file",
            Tool::UnsavedFiles => "unsaved_files",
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
            Tool::Nodes => &["file", "kind", "lines"],
            Tool::ReadNode => &["file", "node"],
            Tool::ReplaceNode => &["file", "node", "text"],
            Tool::InsertNode => &["file", "before", "after", "text"],
            Tool::CreateFile => &["file", "text"],
            Tool::SaveFile => &["file"],
            Tool::UnsavedFiles => &[],
        }
    }

    /// The names of the arguments the tool cannot be called without: `file` and `node` for
    /// `read_node`. `kind` and `lines` of `nodes` are not among them, nor are `before` and `after`
    /// of `insert_node`, of which one is needed.
    pub fn required_arguments(self) -> &'static [&'static str] {
        match self {
            Tool::Nodes | Tool::SaveFile => &["file"],
            Tool::ReadNode => &["file", "node"],
            Tool::ReplaceNode => &["file", "node", "text"],
            Tool::InsertNode | Tool::CreateFile => &["file", "text"],
            Tool::UnsavedFiles => &[],
        }
    }

    /// What the tool does, in the words an agent is shown beside its name.
    pub fn description(self) -> &'static str {
        match self {
            Tool::Nodes => {
                "The nodes of a file: id, kind, lines and first line of each. Over 200 nodes it \
                 gives a count of each kind instead, so narrow by `kind` or `lines`."
            }
            Tool::ReadNode => "The text of one node as it is now, with its id and lines.",
            Tool::ReplaceNode => {
                "Replace the whole text of one node with `text`, exactly as given, with no line \
                 break added. Give the id you read; it is refused if the node changed since. The \
                 change is not on the disk until `save_file`."
            }
            Tool::InsertNode => {
                "Put new code beside a node, on lines of its own: give the id of the node as \
                 `after` or `before`. A node's doc comment and attributes count as part of it. \
                 The first line is indented for you; every other line stands as given. Blank \
                 lines at the ends of the text are dropped, and the spacing around it is set for \
                 you. The change is not on the disk until `save_file`."
            }
            Tool::CreateFile => {
                "Make a new file with `text`, exactly as given. It is refused if a file is \
                 already there. The file is not on the disk until `save_file`, which makes any \
                 missing folders."
            }
            Tool::SaveFile => "Write one file's changes to the disk.",
            Tool::UnsavedFiles => "The files with changes not yet on the disk, whoever made them.",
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
            (_, "kind") => "Only nodes of this kind, such as function_item.",
            (_, "lines") => {
                "Only nodes with a line in this range: the first and the last line, counted from 1, both included, such as [35, 37]."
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
                "The new code. Where the lines around it end with a comma, end it with one too."
            }
            (Tool::CreateFile, "text") => "The file's whole text. It may be empty.",
            (_, "text") => "The node's whole new text.",
            _ => "",
        }
    }
}
