//! What a person typed for an agent, and the whole of what the agent is told.

use crate::documents::PlaceInFile;

use crate::workspace::short_id;

use super::asked::Asked;
use super::refusal::TasksRefusal;

/// The most that an instruction may have, in bytes.
pub const LONGEST_INSTRUCTION: usize = 4_096;

/// The most of its first line that is the title, in characters.
const LONGEST_TITLE: usize = 64;

/// What every agent is told first.
const HOW_TO_WORK: &str = "\
You work on one task in a repository of code. A person gave it to you in their editor. You have the tools of the \
`sorcerer` server and no others: find code with `search` and `find`, list the nodes of a file with `nodes`, and read \
one with `read_node`. If the repository has a CLAUDE.md or an AGENTS.md at its root, read it first with these tools and \
follow it. The person or another agent may have edited the code since, and only the tools show edits that are not \
saved. The person reads code in a buffer of blocks, each a definition or a file. `blocks` lists it, and `add_blocks` \
puts code there with a few words that say why. Do not show what you only read to find your way. You cannot run programs \
or tests. Nobody answers questions while you work.";

/// What an agent is told first that goes on from an earlier conversation. That one may have been about an answer alone, so how
/// to change or to answer is told anew.
const HOW_TO_GO_ON: &str = "\
The person goes on from this conversation. What you were told of how to work still holds, but for what you may change: that is \
told anew here. The code may have changed since, by the person or by another agent: read it again before you speak of it or \
change it.";

/// What an agent is told next that is to change something.
const HOW_TO_CHANGE: &str = "\
Change files only through these tools, and read the code before you change it. The person reviews each change that you \
make, so change only what the task needs. When the task is to show code, show it and change no file. `remove_blocks` \
takes blocks out of the buffer: do that only when the task asks for it. When you need to know something, end with that \
question; else end with one or two sentences that say what you did.";

/// The same for one that is to answer.
const HOW_TO_ANSWER: &str = "\
You were asked a question, so change no file: the tools that change one are refused. Show the code that your answer \
speaks of with `add_blocks`. End with the answer, in plain text and short. It is written into the person's notes.";

/// What is said of the place of a task that was given at none.
const NO_PLACE: &str = "- at no code: the person's buffer showed none\n";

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
    pub fn with_its_place(&self, asked: Asked, place: &PlaceInFile, given_at: GivenAt) -> String {
        let place = place_text(place, given_at);
        self.told(asked, &format!("Where the task was given:\n{place}\n"))
    }

    /// The same for one that was given where the person's buffer showed no code: that is said in place of where it was given.
    pub fn with_no_place(&self, asked: Asked) -> String {
        self.told(asked, &format!("Where the task was given:\n{NO_PLACE}\n"))
    }

    /// The same for one that was given in the person's notes: what is above it there in place of where it was given. It
    /// is said to be for context only, as notes hold many things that nobody asked for.
    pub fn with_the_notes(&self, asked: Asked, notes: &str) -> String {
        let notes = notes.trim();
        if notes.is_empty() {
            return self.told(asked, "");
        }
        let about = format!("The person's notes so far, for context only:\n{notes}\n\n");
        self.told(asked, &about)
    }

    /// The same for one that goes on from an earlier conversation: what the person's notes say from there on, as they are now.
    /// How to work is not told again.
    pub fn going_on(&self, asked: Asked, since: &str) -> String {
        let since = since.trim();
        let about = format!(
            "The person's notes from there on, as they are now, for context only:\n{since}\n\n"
        );
        self.told_after(HOW_TO_GO_ON, asked, &about)
    }

    /// `about` is empty, or ends with a blank line.
    fn told(&self, asked: Asked, about: &str) -> String {
        self.told_after(HOW_TO_WORK, asked, about)
    }

    /// `first` is what the agent is told of its work before all else.
    fn told_after(&self, first: &str, asked: Asked, about: &str) -> String {
        let (how, name) = match asked {
            Asked::AChange => (HOW_TO_CHANGE, "The task"),
            Asked::AnAnswer => (HOW_TO_ANSWER, "The question"),
        };
        format!("{first} {how}\n\n{about}{name}:\n{}\n", self.0)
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
