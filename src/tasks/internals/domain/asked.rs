//! What the agent of a task is asked for, and what it may call for that.

/// What a person asks an agent for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asked {
    /// The agent changes files.
    AChange,
    /// The agent reads, and its last words are the answer. The core refuses it every tool that changes something.
    AnAnswer,
}

/// The names of the core's tools that the agent of a task may call.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ToolsOfTasks {
    /// All of them, such as `read_node` and `replace_node`: for a change.
    pub all: Vec<String>,
    /// Those that change nothing, such as `read_node`: for an answer.
    pub reading: Vec<String>,
}

impl ToolsOfTasks {
    pub fn to_do(&self, asked: Asked) -> &[String] {
        match asked {
            Asked::AChange => &self.all,
            Asked::AnAnswer => &self.reading,
        }
    }
}
