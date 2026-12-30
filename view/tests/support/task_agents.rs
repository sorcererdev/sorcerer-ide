//! The agents of the tasks that a test gives: what their programs print, and their sessions. No program is started.

use std::sync::Arc;

use serde_json::{Value, json};
use sorcerer_ide::agents::commands::claim_session::{ClaimSessionRequest, claim_session};
use sorcerer_ide::agents::commands::open_session::{OpenSessionRequest, open_session};
use sorcerer_ide::agents::main::{Agents, TestPrograms};
use sorcerer_ide::agents::{Claimed, Grant, Ticket};
use sorcerer_ide::workspace::SessionNumber;

/// The agents of a core in memory. Their programs are counted from 0, in the order in which they were started.
pub struct TaskAgents {
    pub agents: Arc<Agents>,
    pub programs: TestPrograms,
}

impl TaskAgents {
    /// The agent of `program` connects and shows its ticket. Its session is given, whose changes are then the task's.
    pub fn connects(&self, program: usize) -> SessionNumber {
        let may_call = Grant::default();
        let session = open_session(&self.agents, &OpenSessionRequest { may_call });
        let ticket = self.ticket_of(program);
        let claimed = claim_session(&self.agents, &ClaimSessionRequest { session, ticket });
        assert_eq!(claimed, Claimed::Yes);
        session
    }

    /// The agent calls `tool` of the core, such as `replace_node`.
    pub fn calls(&self, program: usize, tool: &str) {
        let name = format!("mcp__sorcerer__{tool}");
        let call = json!({"type": "tool_use", "name": name, "input": {}});
        self.prints(program, &message_of(&call));
    }

    pub fn says(&self, program: usize, text: &str) {
        self.prints(program, &message_of(&json!({"type": "text", "text": text})));
    }

    /// The agent has answered with `words`, and its program ends.
    pub fn is_done(&self, program: usize, words: &str) {
        self.prints(
            program,
            &json!({"type": "result", "is_error": false, "result": words}),
        );
        self.programs.ends(program);
    }

    /// All that the agent of `program` was told: how to work, the place, and the instruction.
    pub fn told(&self, program: usize) -> String {
        self.programs.started()[program].input.clone()
    }

    fn prints(&self, program: usize, line: &Value) {
        self.programs.prints(program, format!("{line}\n"));
    }

    /// The ticket on the command line of `program`.
    fn ticket_of(&self, program: usize) -> Ticket {
        let started = &self.programs.started()[program];
        let servers = started.arguments.iter().find(|it| it.contains("--task"));
        let (_, rest) = servers.unwrap().split_once(r#""--task",""#).unwrap();
        Ticket::read(&rest[..32]).unwrap()
    }
}

fn message_of(content: &Value) -> Value {
    json!({"type": "assistant", "message": {"content": [content]}})
}
