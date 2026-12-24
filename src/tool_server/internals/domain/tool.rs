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
}
