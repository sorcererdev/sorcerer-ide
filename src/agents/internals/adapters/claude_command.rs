//! The command line of the `claude` program, for an agent that has the core's tools and nothing else.

use serde_json::json;

use crate::agents::internals::domain::program_start::ProgramStart;

/// The name of the program in the person's PATH.
#[cfg(unix)]
pub const PROGRAM: &str = "claude";

/// What the program puts before the names of the core's tools: `read_node` is its `mcp__sorcerer__read_node`.
pub const TOOLS_OF_THE_CORE: &str = "mcp__sorcerer__";

/// The arguments of the program for `start`, when the core's own program is at `core`. The instruction is not among them:
/// it is for the program's input, so nothing in it can be taken for a flag.
///
/// By the documentation of version 2.1.358:
/// - `--include-partial-messages` has it print what the agent writes as it is written, and a call as it begins.
/// - `--tools ""` takes the built-in tools away. `--strict-mcp-config` has it load no server that the person or the
///   repository has set up. The few that come with it are turned off one by one: publishing pages, the browser and
///   charts.
/// - `--setting-sources user` leaves the settings files of the repository unread. They can name commands to run, and an
///   agent could write one with the core's tools.
/// - `--settings` turns off the hooks, which are commands of the person's that would run at each step, and the services
///   that are connected to their account.
/// - `dontAsk` with `none` refuses every call that is not one of the core's tools, and waits for nobody.
/// - `--resume` with `--fork-session` has it go on in a copy of an earlier conversation. Which tools it has is said anew by
///   the flags above, and not by that conversation.
pub fn arguments(start: &ProgramStart, core: &str) -> Vec<String> {
    let of_every_start = [
        "-p",
        "--output-format",
        "stream-json",
        "--verbose",
        "--include-partial-messages",
        "--tools",
        "",
        "--strict-mcp-config",
        "--mcp-config",
        &servers(start, core),
        "--allowedTools",
        &tools_it_may_call(start),
        "--disallowedTools",
        "mcp__easel",
        "--no-chrome",
        "--permission-mode",
        "dontAsk",
        "--permission-prompts",
        "none",
        "--disable-slash-commands",
        "--setting-sources",
        "user",
        "--settings",
        &settings(),
        "--session-id",
        &start.conversation.to_string(),
    ]
    .map(str::to_string);
    of_every_start.into_iter().chain(going_on(start)).collect()
}

/// What has the program go on from an earlier conversation, in a copy of it that has the name of `--session-id`.
fn going_on(start: &ProgramStart) -> Vec<String> {
    let Some(from) = &start.goes_on_from else {
        return Vec::new();
    };
    let fork = "--fork-session".to_string();
    vec!["--resume".to_string(), from.to_string(), fork]
}

/// The one server of tools: the bridge to this core, run from the core's own program, as another version may be in PATH.
/// Its tools are there from the start, and not only once the agent has looked for them.
fn servers(start: &ProgramStart, core: &str) -> String {
    let bridge = json!({
        "command": core,
        "args": ["tools", "--task", start.ticket.digits()],
        "alwaysLoad": true,
    });
    json!({"mcpServers": {"sorcerer": bridge}}).to_string()
}

fn tools_it_may_call(start: &ProgramStart) -> String {
    let names: Vec<String> = start
        .tools
        .iter()
        .map(|tool| format!("{TOOLS_OF_THE_CORE}{tool}"))
        .collect();
    names.join(",")
}

fn settings() -> String {
    json!({
        "disableAllHooks": true,
        "disableClaudeAiConnectors": true,
        "enableArtifact": false,
    })
    .to_string()
}
