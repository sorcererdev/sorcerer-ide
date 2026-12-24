//! The five tools an agent can call.

/// One of the five tools, each one command or query of the workspace.
///
/// `Tool::named("read_node")` is `Some(Tool::ReadNode)`, and `Tool::ReadNode.name()` is
/// `"read_node"` again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Nodes,
    ReadNode,
    ReplaceNode,
    SaveFile,
    UnsavedFiles,
}

impl Tool {
    /// Every tool, in the order an agent is told of them.
    pub const ALL: [Tool; 5] = [
        Tool::Nodes,
        Tool::ReadNode,
        Tool::ReplaceNode,
        Tool::SaveFile,
        Tool::UnsavedFiles,
    ];

    /// The name an agent calls the tool by, such as `replace_node`.
    pub fn name(self) -> &'static str {
        match self {
            Tool::Nodes => "nodes",
            Tool::ReadNode => "read_node",
            Tool::ReplaceNode => "replace_node",
            Tool::SaveFile => "save_file",
            Tool::UnsavedFiles => "unsaved_files",
        }
    }

    /// The tool with this name, or `None` when there is none: `replace_nodes` is not a tool.
    pub fn named(name: &str) -> Option<Tool> {
        Tool::ALL.into_iter().find(|tool| tool.name() == name)
    }

    /// The names of the arguments the tool takes, such as `file`, `node` and `text` for
    /// `replace_node`. `unsaved_files` takes none.
    pub fn arguments(self) -> &'static [&'static str] {
        match self {
            Tool::Nodes => &["file", "kind", "lines"],
            Tool::ReadNode => &["file", "node"],
            Tool::ReplaceNode => &["file", "node", "text"],
            Tool::SaveFile => &["file"],
            Tool::UnsavedFiles => &[],
        }
    }

    /// The names of the arguments the tool cannot be called without: `file` and `node` for
    /// `read_node`. `kind` and `lines` of `nodes` are not among them.
    pub fn required_arguments(self) -> &'static [&'static str] {
        match self {
            Tool::Nodes | Tool::SaveFile => &["file"],
            Tool::ReadNode => &["file", "node"],
            Tool::ReplaceNode => &["file", "node", "text"],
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
            Tool::SaveFile => "Write one file's changes to the disk.",
            Tool::UnsavedFiles => "The files with changes not yet on the disk, whoever made them.",
        }
    }

    /// What an argument is, in the words an agent is shown beside its name: `node` is "The whole
    /// id of the node, as `nodes` gives it, such as 106@5613ed51.76887934." The same argument
    /// means the same in every tool that takes it.
    pub fn argument_description(argument: &str) -> &'static str {
        match argument {
            "file" => "The file's path from the repository's root, such as src/main.rs.",
            "kind" => "Only nodes of this kind, such as function_item.",
            "lines" => {
                "Only nodes with a line in this range: the first and the last line, counted from 1, both included, such as [35, 37]."
            }
            "node" => {
                "The whole id of the node, as `nodes` gives it, such as 106@5613ed51.76887934."
            }
            "text" => "The node's whole new text.",
            _ => "",
        }
    }
}
