//! What an agent does now, in the words of the one line below what it works on.

use sorcerer_ide::protocol::messages::WireDoing;

/// What the line says from the start, until the first news of the agent.
pub(crate) const BEGINS: &str = "thinking";

/// `doing` in a few words: `thinking`, or for a call of `read_node` in `src/clock.rs` `reading src/clock.rs`. Until the whole
/// call has come it is `reading` alone. A tool that this window does not know is told by its name.
pub fn doing_text(doing: &WireDoing) -> String {
    match &doing.tool {
        Some(tool) => call_text(tool, doing.about.as_deref()),
        None => BEGINS.to_string(),
    }
}

fn call_text(tool: &str, about: Option<&str>) -> String {
    let word = match tool {
        "nodes" | "read_node" => "reading",
        "find" | "search" => "looking for",
        "replace_node" | "insert_node" | "delete_node" => "changing",
        "create_file" => "making",
        "delete_file" => "deleting",
        "rename_file" => "renaming",
        "save_file" => "saving",
        // These are about no one file or name.
        "unsaved_files" => return "looking at what is unsaved".to_string(),
        "blocks" => return "looking at the code shown".to_string(),
        "add_blocks" => return "picking code to show".to_string(),
        "remove_blocks" => return "taking code out".to_string(),
        unknown => return unknown.to_string(),
    };
    match about {
        Some(about) => format!("{word} {about}"),
        None => word.to_string(),
    }
}
