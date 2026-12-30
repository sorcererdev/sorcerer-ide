//! What a person typed for an agent, and the whole of what the agent is told.

use crate::documents::PlaceInFile;

use crate::workspace::short_id;

use super::refusal::TasksRefusal;

/// The most that an instruction may have, in bytes.
pub const LONGEST_INSTRUCTION: usize = 4_096;

/// The most of its first line that is the title, in characters.
const LONGEST_TITLE: usize = 64;

/// What every agent is told first.
const HOW_TO_WORK: &str = "\
You work on one task in a repository of code. A person gave it to you in their editor. You have the tools of the \
`sorcerer` server and no others: find code with `search` and `find`, list the nodes of a file with `nodes`, read one \
with `read_node`, and change files only through these \
tools. If the repository has a CLAUDE.md or an AGENTS.md at its root, read it first with these tools and follow it. \
Read the code before you change it: the person or another agent may have edited it since, and only the tools show \
edits that are not saved. You cannot run programs or tests. The person reviews each change that you make, so change only \
what the task needs. Nobody answers questions while you work. When you need to know something, end with that question; \
else end with one or two sentences that say what you did.";

/// The instruction of a task: 1 to 4,096 bytes, not only blanks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Instruction(String);

/// What the range is that a task was given at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GivenAt {
    TheCursor,
    ASelection,
}

impl Instruction {
    pub fn read(typed: &str) -> Result<Instruction, TasksRefusal> {
        if typed.trim().is_empty() || typed.len() > LONGEST_INSTRUCTION {
            return Err(TasksRefusal::BadInstruction);
        }
        Ok(Instruction(typed.to_string()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The first line that has text, without control characters and the blanks around it, 64 characters of it at most.
    ///
    /// `\n  make now monotonic\nand test it` is called `make now monotonic`.
    pub fn title(&self) -> String {
        let without_control = |line: &str| -> String {
            let letters = line.chars().filter(|letter| !letter.is_control());
            letters.collect::<String>().trim().to_string()
        };
        let lines = self.0.lines().map(without_control);
        let first = lines.into_iter().find(|line| !line.is_empty());
        let title: String = first
            .unwrap_or_default()
            .chars()
            .take(LONGEST_TITLE)
            .collect();
        title.trim_end().to_string()
    }

    /// All that the agent is told: how to work, where the task was given, and the instruction as it was typed. No text of
    /// the code is in it, as the agent reads that as it is by then.
    ///
    /// It never begins with the person's words, which could be a command of the program such as `/clear`.
    pub fn with_its_place(&self, place: &PlaceInFile, given_at: GivenAt) -> String {
        let place = place_text(place, given_at);
        format!(
            "{HOW_TO_WORK}\n\nWhere the task was given:\n{place}\nThe task:\n{}\n",
            self.0
        )
    }
}

/// For `now` in version A with the cursor in it:
///
/// ```text
/// - file: src/platform/adapters/fixed_clock.rs
/// - lines: 35-37
/// - definition: fn now, node 108@5613ed51.b5e29f8d
/// ```
fn place_text(place: &PlaceInFile, given_at: GivenAt) -> String {
    let (first, last) = place.lines;
    let selected = match given_at {
        GivenAt::TheCursor => "",
        GivenAt::ASelection => ", which the person selected",
    };
    let definition = place.definition.as_ref().map(|definition| {
        let (word, name) = (&definition.word, &definition.name);
        let node = short_id(&definition.node);
        format!("- definition: {word} {name}, node {node}\n")
    });
    format!(
        "- file: {}\n- lines: {first}-{last}{selected}\n{}",
        place.file,
        definition.unwrap_or_default()
    )
}
