//! The `tools_of_session` query of the tool server feature: the tools a session may call, each
//! with its description and the shape of its arguments.

use serde_json::{Map, Value, json};

use crate::agents::Permission;
use crate::agents::queries::may_call::{MayCallRequest, may_call};
use crate::tool_server::Tool;
use crate::tool_server::main::ToolServer;
use crate::tool_server::messages::ToolDescription;
use crate::workspace::SessionNumber;

/// The `tools_of_session` query: the tools the session may call, in the order of `Tool::ALL`. A
/// session that is not connected may call none.
///
/// A session opened with `nodes` and `read_node` is given those two, and the schema of `nodes`
/// says that `file` is required while `kind` and `lines` are not.
pub fn tools_of_session(tool_server: &ToolServer, session: SessionNumber) -> Vec<ToolDescription> {
    Tool::ALL
        .into_iter()
        .filter(|tool| session_may_call(tool_server, session, *tool))
        .map(described)
        .collect()
}

fn session_may_call(tool_server: &ToolServer, session: SessionNumber, tool: Tool) -> bool {
    let asked = MayCallRequest {
        session,
        tool: tool.name(),
    };
    may_call(&tool_server.agents, &asked) == Permission::Allowed
}

fn described(tool: Tool) -> ToolDescription {
    ToolDescription {
        name: tool.name(),
        description: tool.description(),
        input_schema: schema_of(tool),
    }
}

/// An object with the tool's arguments as properties, the required ones listed, and no other
/// argument allowed.
fn schema_of(tool: Tool) -> Value {
    let properties: Map<String, Value> = tool
        .arguments()
        .iter()
        .map(|name| (name.to_string(), property_of(tool, name)))
        .collect();
    json!({
        "type": "object",
        "properties": properties,
        "required": tool.required_arguments(),
        "additionalProperties": false,
    })
}

/// `lines` is the first and last line, and `what` one of two words; every other argument is text. Each has its
/// description.
fn property_of(tool: Tool, argument: &str) -> Value {
    let description = tool.argument_description(argument);
    match argument {
        "lines" => json!({
            "type": "array",
            "items": {"type": "integer"},
            "minItems": 2,
            "maxItems": 2,
            "description": description,
        }),
        "what" => json!({
            "type": "string",
            "enum": Tool::KINDS_TO_FIND,
            "description": description,
        }),
        _ => json!({"type": "string", "description": description}),
    }
}
