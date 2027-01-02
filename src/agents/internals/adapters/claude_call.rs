//! Reads the call of a tool, as the `claude` program prints it: which tool, and the one thing that says what it is about.

use serde_json::Value;

use crate::agents::internals::domain::program_said::ToolCalled;

use super::claude_command::TOOLS_OF_THE_CORE;

/// Tools that the program gives an agent to find and wait for the others, and to end. They reach nothing.
const HARMLESS: [&str; 3] = ["ToolSearch", "WaitForMcpServers", "EndConversation"];

/// The most that is told of what a call is about, in characters.
const LONGEST_ABOUT: usize = 200;

/// The call in a `tool_use` block. `None` for a harmless one, or where there is no name.
///
/// A call that has only begun has an empty `input`, so it is about nothing yet: the same is read of it once it is whole.
pub fn call_in(block: &Value) -> Option<ToolCalled> {
    let name = block["name"].as_str()?;
    if HARMLESS.contains(&name) {
        return None;
    }
    Some(match name.strip_prefix(TOOLS_OF_THE_CORE) {
        Some(tool) => ToolCalled::OfTheCore {
            tool: tool.to_string(),
            about: about(tool, &block["input"]),
        },
        None => ToolCalled::Other(name.to_string()),
    })
}

/// What `tool` was called with, for a person to read on one line: the name that `find` looks for, the text that `search`
/// does, and the file of any other. The first 200 characters, without line ends and the like.
///
/// No other argument is ever read: the `text` of `replace_node` is code.
fn about(tool: &str, input: &Value) -> Option<String> {
    let argument = match tool {
        "find" => "name",
        "search" => "text",
        _ => "file",
    };
    let letters = input[argument].as_str()?.chars();
    let printed = letters.filter(|letter| !letter.is_control());
    Some(printed.take(LONGEST_ABOUT).collect())
}
