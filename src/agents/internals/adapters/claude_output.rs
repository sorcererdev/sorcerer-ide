//! Reads what the `claude` program prints: one JSON object for each line.

use serde_json::Value;

use crate::agents::internals::domain::program_said::{ProgramEnd, ProgramSaid, WhyFailed};

use crate::agents::internals::domain::program_start::ProgramStart;

use super::claude_call::call_in;

/// The most that a line may hold: 16 MiB, as a message to the core's tools. A longer one is dropped as it comes.
const LONGEST_LINE: usize = 16 * 1024 * 1024;

/// The output of one program, read as it comes, in pieces of any size.
///
/// Three kinds of line count: `assistant`, with what the agent said and the tools it called, `stream_event`, with a part of
/// that as it is written, and `result`, with how it ended.
/// Any other is skipped, also one that is no JSON. Of the first line of all only that it came is kept, as it names folders and
/// the kind of the person's account.
#[derive(Default)]
pub struct ClaudeOutput {
    line: Line,
    /// The last fault that a line named, for when the end is a failure.
    fault: Option<WhyFailed>,
    end: Option<ProgramEnd>,
    /// Why the program failed if it ends now with no other reason. It is set for one that goes on from a conversation, until
    /// it has begun to.
    if_it_ends_now: Option<WhyFailed>,
}

/// The line that has begun.
enum Line {
    Kept(Vec<u8>),
    TooLong,
}

impl Default for Line {
    fn default() -> Line {
        Line::Kept(Vec::new())
    }
}

impl ClaudeOutput {
    /// The output of the program that is started with `start`, of which nothing was read yet.
    pub fn of(start: &ProgramStart) -> ClaudeOutput {
        let goes_on = start.goes_on_from.is_some();
        ClaudeOutput {
            if_it_ends_now: goes_on.then_some(WhyFailed::NotTakenUp),
            ..ClaudeOutput::default()
        }
    }

    /// Reads `bytes`, which go on where the last ones stopped, and gives what the lines that ended in them say.
    pub fn take(&mut self, bytes: &[u8]) -> Vec<ProgramSaid> {
        let mut pieces = bytes.split(|byte| *byte == b'\n');
        self.line.go_on_with(pieces.next().unwrap_or_default());
        pieces
            .flat_map(|piece| {
                let said = self.end_the_line();
                self.line.go_on_with(piece);
                said
            })
            .collect()
    }

    /// Whether the program has said how it ended. It has nothing more to do then.
    #[cfg(unix)]
    pub fn has_a_result(&self) -> bool {
        self.end.is_some()
    }

    /// How the program ended, once it prints no more. With no `result` line it gave no answer.
    pub fn ended(mut self) -> ProgramEnd {
        self.end_the_line();
        let no_answer = self.if_it_ends_now.unwrap_or(WhyFailed::NoAnswer);
        self.end.unwrap_or(ProgramEnd::Failed(no_answer))
    }

    fn end_the_line(&mut self) -> Vec<ProgramSaid> {
        let Line::Kept(line) = std::mem::take(&mut self.line) else {
            return Vec::new();
        };
        let message: Value = serde_json::from_slice(&line).unwrap_or_default();
        match message["type"].as_str() {
            // A conversation that is not there is refused before this line, in words that a later version may change.
            Some("system") if message["subtype"] == "init" => {
                self.if_it_ends_now = None;
                Vec::new()
            }
            Some("assistant") => self.said_by_the_agent(&message),
            Some("stream_event") => said_in_part(&message).into_iter().collect(),
            Some("result") => {
                self.end = Some(self.end_in(&message));
                Vec::new()
            }
            _ => Vec::new(),
        }
    }

    /// What an `assistant` line says. With a fault its text is the program's and not the agent's, so only the kind of the
    /// fault is kept.
    fn said_by_the_agent(&mut self, message: &Value) -> Vec<ProgramSaid> {
        if let Some(fault) = message["error"].as_str() {
            self.fault = Some(kind_of(fault));
            return Vec::new();
        }
        // An agent that speaks or calls a tool has begun, whatever line came first.
        self.if_it_ends_now = None;
        let blocks = message["message"]["content"].as_array();
        blocks.into_iter().flatten().filter_map(said_in).collect()
    }

    /// The end that a `result` line tells: its text is the agent's last words, unless it says that it is a fault.
    fn end_in(&self, message: &Value) -> ProgramEnd {
        match (message["is_error"].as_bool(), message["result"].as_str()) {
            (Some(false), Some(words)) => ProgramEnd::Answered(words.to_string()),
            _ => {
                let why = self.fault.or(self.if_it_ends_now);
                ProgramEnd::Failed(why.unwrap_or(WhyFailed::ServiceFailed))
            }
        }
    }
}

impl Line {
    fn go_on_with(&mut self, piece: &[u8]) {
        match self {
            Line::Kept(line) if line.len() + piece.len() <= LONGEST_LINE => {
                line.extend_from_slice(piece);
            }
            _ => *self = Line::TooLong,
        }
    }
}

fn said_in(block: &Value) -> Option<ProgramSaid> {
    match block["type"].as_str()? {
        "text" => Some(ProgramSaid::Words(block["text"].as_str()?.to_string())),
        // A tool of the service behind the program is a `server_tool_use`.
        "tool_use" | "server_tool_use" => call_in(block).map(ProgramSaid::Called),
        _ => None,
    }
}

/// What a `stream_event` line says: that a part of a message begins, or how a text goes on. All else is skipped, and all that
/// belongs to an agent of the agent's own.
fn said_in_part(message: &Value) -> Option<ProgramSaid> {
    if !message["parent_tool_use_id"].is_null() {
        return None;
    }
    let event = &message["event"];
    match event["type"].as_str()? {
        "content_block_start" => begun_in(&event["content_block"]),
        "content_block_delta" if event["delta"]["type"] == "text_delta" => {
            let piece = event["delta"]["text"].as_str()?;
            Some(ProgramSaid::Piece(piece.to_string()))
        }
        _ => None,
    }
}

fn begun_in(block: &Value) -> Option<ProgramSaid> {
    match block["type"].as_str()? {
        "text" => Some(ProgramSaid::BeginsToSpeak),
        "thinking" => Some(ProgramSaid::Thinks),
        "tool_use" | "server_tool_use" => call_in(block).map(ProgramSaid::Called),
        _ => None,
    }
}

/// The kind of a fault that the program names in one word.
fn kind_of(fault: &str) -> WhyFailed {
    match fault {
        "authentication_failed" => WhyFailed::NotLoggedIn,
        "rate_limit" | "billing_error" => WhyFailed::LimitReached,
        _ => WhyFailed::ServiceFailed,
    }
}
