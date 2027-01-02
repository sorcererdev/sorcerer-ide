//! What the program of an agent prints while the agent thinks, writes and calls a tool: a line for each part, and a whole line
//! at the end of each.

use serde_json::{Value, json};

use super::task_core::says;

/// The agent begins a thought.
pub fn thinks() -> String {
    begins(&json!({"type": "thinking", "thinking": ""}))
}

/// The agent begins a saying, of which nothing is there yet.
pub fn begins_to_speak() -> String {
    begins(&json!({"type": "text", "text": ""}))
}

/// The saying goes on with `piece`.
pub fn speaks_on(piece: &str) -> String {
    let delta = json!({"type": "text_delta", "text": piece});
    part(&json!({"type": "content_block_delta", "index": 0, "delta": delta}))
}

/// A saying from its begin to its end, in `pieces`.
pub fn says_in_pieces(pieces: &[&str]) -> String {
    let each: String = pieces.iter().map(|piece| speaks_on(piece)).collect();
    [begins_to_speak(), each, says(&pieces.concat())].concat()
}

/// The agent begins to call `tool` of the core, and has not said with what.
pub fn begins_to_call(tool: &str) -> String {
    begins(&json!({"type": "tool_use", "name": of_the_core(tool), "input": {}}))
}

/// The whole call of `tool` of the core with `input`.
pub fn calls_with(tool: &str, input: &Value) -> String {
    let content = json!([{"type": "tool_use", "name": of_the_core(tool), "input": input}]);
    format!(
        "{}\n",
        json!({"type": "assistant", "message": {"content": content}})
    )
}

fn of_the_core(tool: &str) -> String {
    format!("mcp__sorcerer__{tool}")
}

fn begins(block: &Value) -> String {
    part(&json!({"type": "content_block_start", "index": 0, "content_block": block}))
}

fn part(event: &Value) -> String {
    format!(
        "{}\n",
        json!({"type": "stream_event", "event": event, "parent_tool_use_id": null})
    )
}
