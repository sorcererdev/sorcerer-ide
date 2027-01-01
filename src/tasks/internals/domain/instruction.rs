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
follow it. What the person has in their editor comes with the task. It is for context and asks for nothing by itself. \
The person or another agent may have edited the code since, and only the tools show edits that are not saved: read code \
with these tools before you change it. The person reads code in a buffer of blocks, each a definition or a file, and \
`blocks` lists it. You cannot run programs or tests. Nobody answers questions while you work.";

/// What an agent is told first that goes on from an earlier conversation. That one may have been about an answer alone, so how
/// to change or to answer is told anew.
const HOW_TO_GO_ON: &str = "\
The person goes on from this conversation. What you were told of how to work still holds, but for what you may change: that is \
told anew here. What the person has in their editor is given as it is now. It is for context and asks for nothing by itself. \
The code may have changed since, by the person or by another agent: read it again before you speak of it or change it.";

/// What an agent is told next that is to change something.
const HOW_TO_CHANGE: &str = "\
Change files only through these tools, and read the code before you change it. The person reviews each change that you \
make, so change only what the task needs. Put no code in the person's buffer with `add_blocks`, and take none out with \
`remove_blocks`, unless the task asks for it: they are at work there. When the task is to show code, show it and change \
no file. When you need to know something, end with that question; else end with one or two sentences that say what you \
did.";

/// The same for one that is to answer.
const HOW_TO_ANSWER: &str = "\
You were asked a question, so change no file: the tools that change one are refused. Put no code in the person's buffer \
with `add_blocks`, unless the question asks you to show or to open some: they are at work there. Say in the answer where \
the code is that it speaks of, by its file and its name. End with the answer, in plain text and short. It is written into \
the person's notes.";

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

/// Whether an agent knows anything before it is told of its task.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BeginsWith {
    Nothing,
    /// An earlier conversation, in which it was told how to work.
    AConversation,
}

/// What an agent is told beside the instruction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Context<'a> {
    /// What the person has in the editor, as the notes write it. It is empty or ends with a line end.
    pub seen: &'a str,
    pub place: Option<(&'a PlaceInFile, GivenAt)>,
}

impl Context<'_> {
    /// Each part with a blank line behind it.
    fn text(&self) -> String {
        let seen = match self.seen {
            "" => String::new(),
            seen => format!("{seen}\n"),
        };
        let place = match self.place {
            Some((place, given_at)) => place_text(place, given_at),
            None if self.seen.is_empty() => NO_PLACE.to_string(),
            None => return seen,
        };
        format!("{seen}Where the task was given:\n{place}\n")
    }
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

    /// All that the agent is told: how to work, what the person has in the editor, where the task was given, and the
    /// instruction as it was typed. The place stands right above the instruction, as what the person has can be long.
    ///
    /// Of one that was given at no place that is said, but only where there is nothing else to see: what was given in the notes
    /// is named among those.
    ///
    /// It never begins with the person's words, which could be a command of the program such as `/clear`.
    pub fn told(&self, asked: Asked, begins: BeginsWith, context: &Context) -> String {
        let first = match begins {
            BeginsWith::Nothing => HOW_TO_WORK,
            BeginsWith::AConversation => HOW_TO_GO_ON,
        };
        let (how, name) = match asked {
            Asked::AChange => (HOW_TO_CHANGE, "The task"),
            Asked::AnAnswer => (HOW_TO_ANSWER, "The question"),
        };
        format!("{first} {how}\n\n{}{name}:\n{}\n", context.text(), self.0)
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
