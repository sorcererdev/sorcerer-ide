//! What the tool server tells an agent about its tools: plain data, written as JSON by
//! `answer_message` in the reply to `tools/list`.

use serde_json::{Value, json};

/// One tool as `tools/list` shows it to an agent.
///
/// For `read_node`: the name `read_node`, the description "The text of one node as it is now,
/// with its id and lines.", and a schema of an object with `file` and `node`, both text and both
/// required.
#[derive(Debug, Clone, PartialEq)]
pub struct ToolDescription {
    pub name: &'static str,
    pub description: &'static str,
    /// The JSON schema of the arguments: an object that takes no argument it does not name.
    pub input_schema: Value,
}

impl ToolDescription {
    /// The tool as MCP names the parts: `name`, `description` and `inputSchema`.
    pub fn as_json(&self) -> Value {
        json!({
            "name": self.name,
            "description": self.description,
            "inputSchema": self.input_schema,
        })
    }
}
