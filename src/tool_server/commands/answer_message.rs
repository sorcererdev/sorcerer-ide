//! The `answer_message` command of the tool server feature: answers one line of the Model
//! Context Protocol (MCP) as one session, or with nothing.

use serde_json::{Map, Value, json};

use crate::agents::Client;
use crate::agents::commands::name_client::{NameClientRequest, name_client};
use crate::tool_server::Tool;
use crate::tool_server::commands::call_tool::{CallToolRequest, call_tool};
use crate::tool_server::main::ToolServer;
use crate::tool_server::queries::tools_of_session::tools_of_session;
use crate::workspace::SessionNumber;

/// The MCP revision spoken, whatever revision the client asked for.
const PROTOCOL_VERSION: &str = "2025-11-25";

/// What the agent is told when it connects.
const INSTRUCTIONS: &str = "\
These tools read and change the code held by the Sorcerer IDE core for this repository. They work on Rust, TOML, Markdown, JSON and YAML files; a file of any other kind is one node.
Find code anywhere with `search` (a text) or `find` (a name). List the nodes of one file with `nodes`, narrowed by `kind` (such as function_item, section or pair) or by `lines`. Read a node with `read_node`.
`replace_node` names the node by the id you read, such as 106@5613ed51.76887934, and is refused if the node changed since.
New code goes in with `insert_node`, beside a node whose id you read, or with `create_file`.
Only the first line of a new text is indented for you: give every later line the indent it is to have in the file. In YAML the indent says what a line is part of, and text that would land outside the place you gave is refused.
Delete a node with `delete_node`, by the id you read. `delete_file` and `rename_file` act on the disk at once.
When a call is refused, do what the refusal says.
A change, or a new file, is not on the disk until `save_file`. Save before you run anything that reads the file, and before you change it with another tool.
The person reads code in a buffer of blocks, and `blocks` lists it. `add_blocks` shows them code there with a few words that say why, and `remove_blocks` takes blocks out. They are at work there: do either only when you are asked to, or where your task says that `add_blocks` only offers code. None of the three changes a file.
Paths are given from the repository's root.";

const PARSE_ERROR: i64 = -32700;
const INVALID_REQUEST: i64 = -32600;
const METHOD_NOT_FOUND: i64 = -32601;
const INVALID_PARAMS: i64 = -32602;

/// The `answer_message` command: one line from the session's connection, answered by one line
/// without a line end, or by nothing. A session has no more than one reply for each line, in the
/// order the lines came.
///
/// 1. Read the line as a request, or as a notification, which gets no answer.
/// 2. Do what the request's method asks: `initialize` names the client, `ping` answers, and
///    `tools/list` and `tools/call` give the session's tools and call one.
/// 3. Write the result, or the error, with the id exactly as it came.
///
/// `{"jsonrpc":"2.0","id":3,"method":"ping"}` is answered `{"jsonrpc":"2.0","id":3,"result":{}}`.
/// `not json` is answered with the error -32700 and the id `null`, and a `tools/call` of
/// `frobnicate` with the error -32602, "unknown tool: frobnicate".
pub fn answer_message(
    tool_server: &ToolServer,
    session: SessionNumber,
    line: &[u8],
) -> Option<String> {
    let reply = match read_message(line) {
        Ok(Message::Notification) => return None,
        Ok(Message::Request(request)) => reply_to(tool_server, session, &request),
        Err(unreadable) => Reply::failed(Value::Null, unreadable),
    };
    Some(reply.as_line())
}

/// The reply to a line over 16 MiB, which is not kept and so cannot be read: the error -32600,
/// with the id `null`.
pub(in crate::tool_server) fn too_long_reply() -> String {
    let too_long = Unreadable {
        code: INVALID_REQUEST,
        message: "the message is over 16 MiB".to_string(),
    };
    Reply::failed(Value::Null, too_long).as_line()
}

// --- reading a line ---

/// A line that is a message.
enum Message {
    /// A method with no id: nothing is sent back, whatever the method.
    Notification,
    Request(Request),
}

/// A request: the id to answer with, the method and its parameters.
struct Request {
    id: Value,
    method: String,
    params: Value,
}

/// Why a line is not a message, with the error to answer.
struct Unreadable {
    code: i64,
    message: String,
}

fn read_message(line: &[u8]) -> Result<Message, Unreadable> {
    let parsed: Value = serde_json::from_slice(line).map_err(|_| Unreadable {
        code: PARSE_ERROR,
        message: "parse error: the line is not JSON".to_string(),
    })?;
    let invalid = || Unreadable {
        code: INVALID_REQUEST,
        message: "invalid request: a request is an object with a method and an id".to_string(),
    };
    let Value::Object(mut object) = parsed else {
        return Err(invalid());
    };
    let Some(Value::String(method)) = object.remove("method") else {
        return Err(invalid());
    };
    match object.remove("id") {
        None => Ok(Message::Notification),
        Some(id @ (Value::String(_) | Value::Number(_))) => Ok(Message::Request(Request {
            id,
            method,
            params: object.remove("params").unwrap_or(Value::Null),
        })),
        Some(_) => Err(invalid()),
    }
}

// --- the methods ---

fn reply_to(tool_server: &ToolServer, session: SessionNumber, request: &Request) -> Reply {
    let id = request.id.clone();
    match request.method.as_str() {
        "initialize" => {
            name_the_client(tool_server, session, &request.params);
            Reply::succeeded(id, initialize_result())
        }
        "ping" => Reply::succeeded(id, json!({})),
        "tools/list" => Reply::succeeded(id, tools_list_result(tool_server, session)),
        "tools/call" => match tool_call_result(tool_server, session, &request.params) {
            Ok(result) => Reply::succeeded(id, result),
            Err(unreadable) => Reply::failed(id, unreadable),
        },
        _ => Reply::failed(
            id,
            Unreadable {
                code: METHOD_NOT_FOUND,
                message: "method not found".to_string(),
            },
        ),
    }
}

/// Gives the client's name and version to the session, when `clientInfo` has both as text.
fn name_the_client(tool_server: &ToolServer, session: SessionNumber, params: &Value) {
    let info = &params["clientInfo"];
    if let (Some(name), Some(version)) = (info["name"].as_str(), info["version"].as_str()) {
        let client = Client::cleaned(name, version);
        name_client(&tool_server.agents, &NameClientRequest { session, client });
    }
}

fn initialize_result() -> Value {
    json!({
        "protocolVersion": PROTOCOL_VERSION,
        "capabilities": {"tools": {}},
        "serverInfo": {"name": "sorcerer", "version": env!("CARGO_PKG_VERSION")},
        "instructions": INSTRUCTIONS,
    })
}

fn tools_list_result(tool_server: &ToolServer, session: SessionNumber) -> Value {
    let tools: Vec<Value> = tools_of_session(tool_server, session)
        .iter()
        .map(|tool| tool.as_json())
        .collect();
    json!({"tools": tools})
}

/// The result of a `tools/call`: the tool's answer, whose refusal is a result with `isError` set,
/// or the error of a call that names no tool or whose arguments are not an object.
fn tool_call_result(
    tool_server: &ToolServer,
    session: SessionNumber,
    params: &Value,
) -> Result<Value, Unreadable> {
    let tool = tool_named(params)?;
    let arguments = arguments_of(params)?;
    let answer = call_tool(
        tool_server,
        &CallToolRequest {
            session,
            tool,
            arguments,
        },
    );
    Ok(json!({
        "content": [{"type": "text", "text": answer.text}],
        "isError": answer.refused,
    }))
}

fn tool_named(params: &Value) -> Result<Tool, Unreadable> {
    let Some(name) = params["name"].as_str() else {
        return Err(Unreadable {
            code: INVALID_PARAMS,
            message: "a tool call needs the tool's `name`".to_string(),
        });
    };
    Tool::named(name).ok_or_else(|| Unreadable {
        code: INVALID_PARAMS,
        message: format!("unknown tool: {name}"),
    })
}

/// The `arguments` of a call; missing or `null` is the same as `{}`.
fn arguments_of(params: &Value) -> Result<Map<String, Value>, Unreadable> {
    match &params["arguments"] {
        Value::Null => Ok(Map::new()),
        Value::Object(arguments) => Ok(arguments.clone()),
        _ => Err(Unreadable {
            code: INVALID_PARAMS,
            message: "`arguments` must be an object".to_string(),
        }),
    }
}

// --- the reply ---

/// A reply to one request: a result or an error, for the id it came with.
struct Reply {
    id: Value,
    outcome: Result<Value, Unreadable>,
}

impl Reply {
    fn succeeded(id: Value, result: Value) -> Reply {
        Reply {
            id,
            outcome: Ok(result),
        }
    }

    fn failed(id: Value, error: Unreadable) -> Reply {
        Reply {
            id,
            outcome: Err(error),
        }
    }

    /// The reply as one line of JSON: the JSON writer escapes every line break in a text, but
    /// writes U+2028 and U+2029 as they are, and some line readers in JavaScript end a line at
    /// them.
    fn as_line(&self) -> String {
        let message = match &self.outcome {
            Ok(result) => json!({"jsonrpc": "2.0", "id": self.id, "result": result}),
            Err(error) => json!({
                "jsonrpc": "2.0",
                "id": self.id,
                "error": {"code": error.code, "message": error.message},
            }),
        };
        // Outside a string neither character can occur in JSON, so a replace only reaches
        // strings, where `\u2028` means the same character.
        message
            .to_string()
            .replace('\u{2028}', "\\u2028")
            .replace('\u{2029}', "\\u2029")
    }
}
