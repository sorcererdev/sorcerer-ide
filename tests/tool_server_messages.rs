//! `tool_server`: one line of the Model Context Protocol in, at most one line out, on the
//! example of §2. No socket: a test gives each line to `answer_message` and reads the reply.

mod support;

use std::sync::Arc;

use serde_json::{Value, json};
use sorcerer_ide::agents::Grant;
use sorcerer_ide::agents::commands::open_session::{OpenSessionRequest, open_session};
use sorcerer_ide::agents::main::Agents;
use sorcerer_ide::agents::queries::sessions::sessions;
use sorcerer_ide::documents::main::Documents;
use sorcerer_ide::tool_server::commands::answer_message::answer_message;
use sorcerer_ide::tool_server::main::ToolServer;
use sorcerer_ide::tool_server::queries::tools_of_session::tools_of_session;
use sorcerer_ide::workspace::SessionNumber;
use sorcerer_ide::workspace::main::Workspace;
use support::{A_PATH, MovedClock, VERSION_A, definitions_nobody_reads};

const NOW_ID: &str = "106@5613ed51.76887934";
const ALL_TOOLS: [&str; 15] = [
    "find",
    "search",
    "nodes",
    "read_node",
    "replace_node",
    "insert_node",
    "delete_node",
    "create_file",
    "delete_file",
    "rename_file",
    "save_file",
    "unsaved_files",
    "blocks",
    "add_blocks",
    "remove_blocks",
];
/// The first line Claude Code 2.1.337 sent in the experiment of §8.
const DISCOVER_PROBE: &str = r#"{"jsonrpc":"2.0","id":"server-discover-probe-1","method":"server/discover","params":{"_meta":{"io.modelcontextprotocol/protocolVersion":"2026-07-28","io.modelcontextprotocol/clientInfo":{"name":"claude-code","title":"Claude Code","version":"2.1.337"}}}}"#;

struct Room {
    server: ToolServer,
    agents: Arc<Agents>,
    session: SessionNumber,
}

fn room() -> Room {
    room_granting(&ALL_TOOLS)
}

fn room_granting(tools: &[&str]) -> Room {
    let (workspace, disk) = Workspace::in_memory();
    disk.write(A_PATH, VERSION_A);
    let clock = Arc::new(MovedClock::at_seconds(1_000));
    let agents = Arc::new(Agents::in_memory(clock as Arc<_>));
    let workspace = Arc::new(workspace);
    let definitions = definitions_nobody_reads(&workspace);
    let documents = Arc::new(Documents::in_memory(Arc::clone(&workspace)));
    let server = ToolServer::in_memory(workspace, Arc::clone(&agents), definitions, documents);
    let may_call = Grant::of(tools.iter().copied());
    let session = open_session(&agents, &OpenSessionRequest { may_call });
    Room {
        server,
        agents,
        session,
    }
}

impl Room {
    /// The raw reply to one line, or `None` when there is none.
    fn raw(&self, line: &str) -> Option<String> {
        answer_message(&self.server, self.session, line.as_bytes())
    }

    /// The reply to one line as JSON; the test fails when there is no reply.
    fn reply(&self, line: &str) -> Value {
        let raw = self.raw(line).expect("a reply");
        serde_json::from_str(&raw).expect("a reply is JSON")
    }

    /// The reply to a `tools/call` as JSON.
    fn call(&self, id: u32, name: &str, arguments: Value) -> Value {
        let line = json!({"jsonrpc": "2.0", "id": id, "method": "tools/call",
            "params": {"name": name, "arguments": arguments, "_meta": {"progressToken": 3}}});
        self.reply(&line.to_string())
    }
}

fn error_code(reply: &Value) -> i64 {
    reply["error"]["code"].as_i64().expect("an error code")
}

fn text_of(reply: &Value) -> &str {
    reply["result"]["content"][0]["text"]
        .as_str()
        .expect("a text answer")
}

#[test]
fn the_session_of_section_2_as_lines() {
    let room = room();

    let initialize = r#"{"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{"roots":{}},"clientInfo":{"name":"claude-code","title":"Claude Code","version":"2.1.337","description":"Anthropic's agentic coding tool","websiteUrl":"https://claude.com/claude-code"}}}"#;
    let reply = room.reply(initialize);
    assert_eq!(reply["id"], json!(0));
    assert_eq!(reply["result"]["protocolVersion"], "2025-11-25");
    assert_eq!(reply["result"]["capabilities"], json!({"tools": {}}));
    assert_eq!(reply["result"]["serverInfo"]["name"], "sorcerer");
    assert_eq!(
        reply["result"]["serverInfo"]["version"],
        env!("CARGO_PKG_VERSION")
    );
    assert!(
        reply["result"]["instructions"]
            .as_str()
            .unwrap()
            .starts_with("These tools read and change the code held by the Sorcerer IDE core")
    );

    assert_eq!(
        room.raw(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#),
        None
    );

    let listed = room.reply(r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#);
    let names: Vec<&str> = listed["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|tool| tool["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ALL_TOOLS);

    room.call(6, "nodes", json!({"file": A_PATH, "kind": "function_item"}));
    let read = room.reply(
        r#"{"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"read_node","arguments":{"file":"src/platform/adapters/fixed_clock.rs","node":"106@5613ed51.76887934"},"_meta":{"progressToken":2}}}"#,
    );
    let second_object_of_section_2: Value = serde_json::from_str(
        r#"{"jsonrpc":"2.0","id":7,"result":{"content":[{"type":"text","text":"106@5613ed51.76887934  lines 35-37\nfn now(&self) -> SystemTime {\n        self.time\n    }"}],"isError":false}}"#,
    )
    .unwrap();
    assert_eq!(read, second_object_of_section_2);
    let text = "fn now(&self) -> SystemTime {\n        // the time given\n        self.time\n    }";
    let replaced = room.call(
        8,
        "replace_node",
        json!({"file": A_PATH, "node": NOW_ID, "text": text}),
    );
    assert_eq!(replaced["result"]["isError"], false);
    let saved = room.call(9, "save_file", json!({"file": A_PATH}));
    assert_eq!(text_of(&saved), format!("saved {A_PATH}"));

    let client = sessions(&room.agents)[0].client.clone().expect("named");
    assert_eq!(client.name(), "claude-code");
    assert_eq!(client.version(), "2.1.337");
}

#[test]
fn each_row_of_the_message_table() {
    let room = room();

    assert_eq!(
        room.reply(r#"{"jsonrpc":"2.0","id":3,"method":"ping"}"#),
        json!({"jsonrpc": "2.0", "id": 3, "result": {}})
    );

    let unknown = room.reply(r#"{"jsonrpc":"2.0","id":4,"method":"resources/list"}"#);
    assert_eq!(error_code(&unknown), -32601);
    assert_eq!(unknown["id"], json!(4));
    assert_eq!(
        room.raw(r#"{"jsonrpc":"2.0","method":"resources/list"}"#),
        None
    );
    assert_eq!(
        room.raw(
            r#"{"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":1}}"#
        ),
        None
    );

    let not_json = room.reply("not json");
    assert_eq!(error_code(&not_json), -32700);
    assert_eq!(not_json["id"], Value::Null);

    for invalid in [
        "[]",
        "42",
        r#"{"id":1}"#,
        r#"{"jsonrpc":"2.0","id":null,"method":"ping"}"#,
    ] {
        let reply = room.reply(invalid);
        assert_eq!(error_code(&reply), -32600, "for {invalid}");
        assert_eq!(reply["id"], Value::Null, "for {invalid}");
    }

    let by_string = room.reply(r#"{"jsonrpc":"2.0","id":"abc","method":"ping"}"#);
    assert_eq!(by_string["id"], json!("abc"));

    let unknown_tool = room.call(5, "frobnicate", json!({}));
    assert_eq!(error_code(&unknown_tool), -32602);
    assert_eq!(unknown_tool["error"]["message"], "unknown tool: frobnicate");
    let no_name = room.reply(r#"{"jsonrpc":"2.0","id":6,"method":"tools/call","params":{}}"#);
    assert_eq!(error_code(&no_name), -32602);

    let probe = room.reply(DISCOVER_PROBE);
    assert_eq!(error_code(&probe), -32601);
    assert_eq!(probe["id"], json!("server-discover-probe-1"));
}

#[test]
fn a_missing_argument_is_an_ordinary_answer() {
    let room = room();

    let reply = room.reply(
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"read_node","arguments":{"file":"src/main.rs"}}}"#,
    );

    assert_eq!(reply["result"]["isError"], true);
    assert_eq!(reply.get("error"), None);
    assert_eq!(text_of(&reply), "`read_node` needs `node`.");

    let no_arguments = room.reply(
        r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"unsaved_files"}}"#,
    );
    assert_eq!(no_arguments["result"]["isError"], false);
}

#[test]
fn tools_list_shows_what_the_session_may_call() {
    let room = room_granting(&["nodes", "read_node"]);

    let listed = room.reply(r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#);

    let tools = listed["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 2);
    assert_eq!(tools[0]["name"], "nodes");
    assert_eq!(tools[1]["name"], "read_node");
    assert_eq!(
        tools[0]["inputSchema"],
        json!({
            "type": "object",
            "properties": {
                "file": {
                    "type": "string",
                    "description": "The file's path from the repository's root, such as src/main.rs.",
                },
                "kind": {
                    "type": "string",
                    "description": "Only nodes of this kind, such as function_item.",
                },
                "lines": {
                    "type": "array",
                    "items": {"type": "integer"},
                    "minItems": 2,
                    "maxItems": 2,
                    "description": "Only nodes with a line in this range: the first and the last line, counted from 1, both included, such as [35, 37].",
                },
            },
            "required": ["file"],
            "additionalProperties": false,
        })
    );
    assert_eq!(
        tools[1]["inputSchema"]["properties"]["node"]["description"],
        "The whole id of the node, as `nodes` gives it, such as 106@5613ed51.76887934."
    );
    assert_eq!(
        tools[1]["description"],
        "The text of one node as it is now, with its id and lines."
    );
    assert_eq!(tools_of_session(&room.server, room.session).len(), 2);
}

#[test]
fn the_text_crosses_json_unchanged() {
    let room = room();
    let body = "fn now(&self) -> SystemTime {\n    let s = \"a\\b é\";\t// tab\r\n    self.time\n}";

    let replaced = room.call(
        1,
        "replace_node",
        json!({"file": A_PATH, "node": NOW_ID, "text": body}),
    );
    let new_id = text_of(&replaced).rsplit(' ').next().unwrap().to_string();
    let raw = room
        .raw(
            &json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": {
                "name": "read_node", "arguments": {"file": A_PATH, "node": new_id}}})
            .to_string(),
        )
        .unwrap();

    assert!(!raw.contains('\n') && !raw.contains('\r'));
    let reply: Value = serde_json::from_str(&raw).unwrap();
    let (_, read_body) = text_of(&reply).split_once('\n').unwrap();
    assert_eq!(read_body, body);
}

#[test]
fn line_separators_of_unicode_do_not_cross_raw() {
    let room = room();
    let body = "fn now(&self) -> SystemTime {\n    // a\u{2028}b\u{2029}c\n    self.time\n}";
    let replaced = room.call(
        1,
        "replace_node",
        json!({"file": A_PATH, "node": NOW_ID, "text": body}),
    );
    let new_id = text_of(&replaced).rsplit(' ').next().unwrap().to_string();

    let raw = room
        .raw(
            &json!({"jsonrpc": "2.0", "id": "x\u{2028}y", "method": "tools/call", "params": {
                "name": "read_node", "arguments": {"file": A_PATH, "node": new_id}}})
            .to_string(),
        )
        .unwrap();

    for separator in ['\u{2028}', '\u{2029}', '\n', '\r'] {
        assert!(!raw.contains(separator), "raw {separator:?} in the reply");
    }
    let reply: Value = serde_json::from_str(&raw).unwrap();
    assert_eq!(reply["id"], "x\u{2028}y");
    let (_, read_body) = text_of(&reply).split_once('\n').unwrap();
    assert_eq!(read_body, body);
}

#[test]
fn ids_that_are_not_a_number_or_a_string() {
    let room = room();

    for id in ["true", "{}"] {
        let reply = room.reply(&format!(r#"{{"jsonrpc":"2.0","id":{id},"method":"ping"}}"#));
        assert_eq!(error_code(&reply), -32600, "for id {id}");
        assert_eq!(reply["id"], Value::Null, "for id {id}");
    }
    let fractional = room.reply(r#"{"jsonrpc":"2.0","id":1.5,"method":"ping"}"#);
    assert_eq!(fractional["id"], json!(1.5));
}

#[test]
fn a_notification_is_never_answered_nor_acted_on() {
    let room = room();
    let replace = json!({"jsonrpc": "2.0", "method": "tools/call", "params": {
        "name": "replace_node",
        "arguments": {"file": A_PATH, "node": NOW_ID, "text": "fn now(&self) -> SystemTime { self.time }"}}});

    assert_eq!(room.raw(&replace.to_string()), None);
    let unsaved = room.call(1, "unsaved_files", json!({}));
    assert_eq!(text_of(&unsaved), "nothing unsaved");

    let initialize = r#"{"jsonrpc":"2.0","method":"initialize","params":{"clientInfo":{"name":"claude-code","version":"2.1.337"}}}"#;
    assert_eq!(room.raw(initialize), None);
    assert_eq!(sessions(&room.agents)[0].client, None);
}

#[test]
fn lines_that_are_odd_but_readable() {
    let room = room();

    let not_utf8 = answer_message(&room.server, room.session, &[0xff, 0xfe, b'{']).unwrap();
    let not_utf8: Value = serde_json::from_str(&not_utf8).unwrap();
    assert_eq!(error_code(&not_utf8), -32700);

    let without_version = room.reply(r#"{"id":2,"method":"ping"}"#);
    assert_eq!(without_version["result"], json!({}));
}

#[test]
fn an_initialize_that_names_nothing() {
    let room = room();
    let wrong_types = [
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#,
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"clientInfo":"claude-code"}}"#,
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"clientInfo":{"name":1,"version":2}}}"#,
    ];

    for line in wrong_types {
        let reply = room.reply(line);
        assert_eq!(
            reply["result"]["protocolVersion"], "2025-11-25",
            "for {line}"
        );
        assert_eq!(sessions(&room.agents)[0].client, None, "for {line}");
    }
}

#[test]
fn arguments_that_are_not_an_object() {
    let room = room();

    for arguments in ["[]", r#""file""#, "7"] {
        let reply = room.reply(&format!(
            r#"{{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{{"name":"nodes","arguments":{arguments}}}}}"#
        ));
        assert_eq!(error_code(&reply), -32602, "for {arguments}");
    }
}

#[test]
fn the_instructions_and_descriptions_are_the_briefs() {
    let room = room();
    let instructions = "These tools read and change the code held by the Sorcerer IDE core for this repository. They work on Rust, TOML, Markdown, JSON and YAML files; a file of any other kind is one node.
Find code anywhere with `search` (a text) or `find` (a name). List the nodes of one file with `nodes`, narrowed by `kind` (such as function_item, section or pair) or by `lines`. Read a node with `read_node`.
`replace_node` names the node by the id you read, such as 106@5613ed51.76887934, and is refused if the node changed since.
New code goes in with `insert_node`, beside a node whose id you read, or with `create_file`.
Only the first line of a new text is indented for you: give every later line the indent it is to have in the file. In YAML the indent says what a line is part of, and text that would land outside the place you gave is refused.
Delete a node with `delete_node`, by the id you read. `delete_file` and `rename_file` act on the disk at once.
When a call is refused, do what the refusal says.
A change, or a new file, is not on the disk until `save_file`. Save before you run anything that reads the file, and before you change it with another tool.
The person reads code in a buffer of blocks, and `blocks` lists it. `add_blocks` shows them code there with a few words that say why, and `remove_blocks` takes blocks out. They are at work there: do either only when you are asked to, or where your task says that `add_blocks` only offers code. None of the three changes a file.
Paths are given from the repository's root.";
    let descriptions = [
        "Find definitions or files anywhere in the repository by a few letters of their name. Gives the node id of each definition, for `read_node`.",
        "Find a plain text in every file of the repository, unsaved changes included, like grep but with no patterns. Small letters match any case. Gives each line, and the node id of the definition around it, for `read_node`.",
        "The nodes of a file: id, kind, lines and first line of each. Over 200 nodes it gives a count of each kind instead, so narrow by `kind` or `lines`.",
        "The text of one node as it is now, with its id and lines.",
        "Replace the whole text of one node with `text`, exactly as given, with no line break added. Give the id you read; it is refused if the node changed since. The change is not on the disk until `save_file`. Every line stands as you give it, so a line after the first carries its own indent. In YAML the indent says what a line is part of, and text that would land outside the node's place is refused. A wrong indent inside the text is not always refused: compare the new nodes and the text as it landed, in the reply, with what you meant.",
        "Put new code beside a node, on lines of its own: give the id of the node as `after` or `before`. The comments and attributes above a node (a doc comment, or the comment above a pair) and a comment after it on its line count as part of it. Only the first line is indented for you; every later line must carry the indent it is to have in the file, as `read_node` shows the lines of the node beside it. In YAML the indent says what a line is part of, and text that would land outside the place you gave is refused. A wrong indent inside the text is not always refused: compare the list of new nodes and the text as it landed, in the reply, with what you meant. For `- name: c` and `run: z` below `      - name: b`, give `- name: c` and `        run: z`. Blank lines at the ends of the text are dropped, and the spacing around it is set for you. The change is not on the disk until `save_file`.",
        "Delete a node, with the comments and attributes above it and a comment after it on its line. Give the id you read; it is refused if the node changed since. The answer shows every line that went. The change is not on the disk until `save_file`.",
        "Make a new file with `text`, exactly as given. It is refused if a file is already there. The file is not on the disk until `save_file`, which makes any missing folders.",
        "Delete a file. It goes from the disk at once, with any unsaved changes. Give the id of the file's own node, which `nodes` lists as kind `file`; it is refused if the file changed since.",
        "Give a file a new path. It is renamed on the disk at once, and missing folders are made. It is refused if something is already there. Unsaved changes stay unsaved under the new name. The ids you hold go on working, unless the type of the file changes, as from `a.md` to `a.yaml`: then list the nodes again with `nodes`.",
        "Write one file's changes to the disk.",
        "The files with changes not yet on the disk, whoever made them.",
        "The person's buffer: the blocks of code that they see, top first. Each has its number, file and lines, and who brought it and why where an agent did.",
        "Show code to the person: up to 20 definitions or whole files, added at the bottom of their buffer in the order you give. For each give `file`, the `node` id as `find`, `search` or `nodes` gave it (leave it out for the whole file), and `why`: a few words for the person, at most 120 characters, that say why they should read it. It changes no file. Code that is shown already is not added again.",
        "Take blocks out of the person's buffer, by the numbers that `blocks` and `add_blocks` give. It changes no file, and the person can undo it. A block that the person's cursor is in stays.",
    ];

    let initialized = room.reply(r#"{"jsonrpc":"2.0","id":0,"method":"initialize","params":{}}"#);
    let listed = room.reply(r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#);

    assert_eq!(initialized["result"]["instructions"], instructions);
    let tools = listed["result"]["tools"].as_array().unwrap();
    let shown: Vec<&str> = tools
        .iter()
        .map(|tool| tool["description"].as_str().unwrap())
        .collect();
    assert_eq!(shown, descriptions);
}

#[test]
fn the_schemas_of_insert_node_and_create_file() {
    let room = room();

    let listed = room.reply(r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#);

    let tools = listed["result"]["tools"].as_array().unwrap();
    assert_eq!(
        tools[5]["inputSchema"],
        json!({
            "type": "object",
            "properties": {
                "file": {
                    "type": "string",
                    "description": "The file's path from the repository's root, such as src/main.rs.",
                },
                "before": {
                    "type": "string",
                    "description": "The whole id of the node to put the text above, as `nodes` gives it. Give this or `after`, not both.",
                },
                "after": {
                    "type": "string",
                    "description": "The whole id of the node to put the text below, as `nodes` gives it. Give this or `before`, not both.",
                },
                "text": {
                    "type": "string",
                    "description": "The new code. Where the lines around it end with a comma, end it with one too. In JSON a new last member goes `before` the last one, with its comma, or replace the object.",
                },
            },
            "required": ["file", "text"],
            "additionalProperties": false,
        })
    );
    assert_eq!(
        tools[7]["inputSchema"],
        json!({
            "type": "object",
            "properties": {
                "file": {
                    "type": "string",
                    "description": "The new file's path from the repository's root, such as src/new.rs.",
                },
                "text": {
                    "type": "string",
                    "description": "The file's whole text. It may be empty.",
                },
            },
            "required": ["file", "text"],
            "additionalProperties": false,
        })
    );
    assert_eq!(
        tools[4]["inputSchema"]["properties"]["text"]["description"],
        "The node's whole new text."
    );
}

#[test]
fn the_schemas_of_find_and_search() {
    let room = room();

    let listed = room.reply(r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#);

    let tools = listed["result"]["tools"].as_array().unwrap();
    assert_eq!(
        tools[0]["inputSchema"],
        json!({
            "type": "object",
            "properties": {
                "what": {
                    "type": "string",
                    "enum": ["definitions", "files"],
                    "description": "What to find: `definitions` or `files`.",
                },
                "name": {
                    "type": "string",
                    "description": "A few letters of the name, such as `now`. A space begins another word, which may also be of the path: `now clock`.",
                },
            },
            "required": ["what", "name"],
            "additionalProperties": false,
        })
    );
    assert_eq!(
        tools[1]["inputSchema"],
        json!({
            "type": "object",
            "properties": {
                "text": {
                    "type": "string",
                    "description": "What to look for: a part of one line, such as `self.time`. Its blanks count.",
                },
            },
            "required": ["text"],
            "additionalProperties": false,
        })
    );
}

#[test]
fn the_schemas_of_the_three_tools_of_the_buffer() {
    let room = room_granting(&["blocks", "add_blocks", "remove_blocks"]);

    let listed = room.reply(r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#);

    let tools = listed["result"]["tools"].as_array().unwrap();
    assert_eq!(
        tools[0]["inputSchema"],
        json!({"type": "object", "properties": {}, "required": [], "additionalProperties": false})
    );
    let of_the_code = json!({
        "type": "array",
        "items": {
            "type": "object",
            "properties": {
                "file": {
                    "type": "string",
                    "description": "The file's path from the repository's root, such as src/main.rs.",
                },
                "node": {
                    "type": "string",
                    "description": "The whole id of the node, as `nodes` gives it, such as 106@5613ed51.76887934.",
                },
                "why": {
                    "type": "string",
                    "description": "Why the person should read it, in a few words.",
                },
            },
            "required": ["file", "why"],
            "additionalProperties": false,
        },
        "minItems": 1,
        "maxItems": 20,
        "description": "The code to show, 1 to 20 definitions or files.",
    });
    assert_eq!(tools[1]["inputSchema"]["properties"]["blocks"], of_the_code);
    assert_eq!(tools[1]["inputSchema"]["required"], json!(["blocks"]));
    assert_eq!(
        tools[2]["inputSchema"]["properties"]["blocks"],
        json!({
            "type": "array",
            "items": {"type": "integer"},
            "minItems": 1,
            "maxItems": 20,
            "description": "The numbers of the blocks, 1 to 20 of them, such as [3, 7].",
        })
    );
}

#[test]
fn the_schemas_of_delete_node_delete_file_and_rename_file() {
    let room = room();
    let file = json!({
        "type": "string",
        "description": "The file's path from the repository's root, such as src/main.rs.",
    });

    let listed = room.reply(r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#);

    let tools = listed["result"]["tools"].as_array().unwrap();
    assert_eq!(
        tools[6]["inputSchema"],
        json!({
            "type": "object",
            "properties": {
                "file": file,
                "node": {
                    "type": "string",
                    "description": "The whole id of the node, as `nodes` gives it, such as 106@5613ed51.76887934.",
                },
            },
            "required": ["file", "node"],
            "additionalProperties": false,
        })
    );
    assert_eq!(
        tools[8]["inputSchema"],
        json!({
            "type": "object",
            "properties": {
                "file": file,
                "node": {
                    "type": "string",
                    "description": "The whole id of the file's own node, as `nodes` gives it for kind `file`, such as 0@6c751d0e.4671137c.",
                },
            },
            "required": ["file", "node"],
            "additionalProperties": false,
        })
    );
    assert_eq!(
        tools[9]["inputSchema"],
        json!({
            "type": "object",
            "properties": {
                "file": file,
                "to": {
                    "type": "string",
                    "description": "The file's new path from the repository's root, such as src/new_name.rs.",
                },
            },
            "required": ["file", "to"],
            "additionalProperties": false,
        })
    );
}
