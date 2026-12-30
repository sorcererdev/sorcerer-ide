//! The question whether to delete a definition, which the status row asks and one key answers.

use sorcerer_ide::protocol::messages::{WireDefinition, WireNode};

/// The most characters of a name that the question has, and of the name of a file. A window of the size it opens with
/// has about 120 columns, and the lines and `y/n` stand behind the names.
const MOST_OF_A_NAME: usize = 40;
const MOST_OF_A_FILE: usize = 30;

/// What stands for the middle of a name that is cut.
const THE_MIDDLE: &str = "...";

/// A question that is open. `node` of `file` is the definition that it is about, as the core gave it: deleting it is
/// refused when it has changed since, or when the lines that go with it have another text than `lines_hash` is of.
///
/// For `now` of version A of `src/platform/adapters/fixed_clock.rs` the text is
/// `delete fn now from fixed_clock.rs, lines 35-37? y/n`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Question {
    pub file: String,
    pub node: WireNode,
    pub lines_hash: String,
    pub text: String,
}

impl Question {
    /// Whether to delete `definition`, or `None` when it shares a line with other code and cannot be deleted.
    pub fn about(definition: &WireDefinition) -> Option<Question> {
        Some(Question {
            file: definition.file.clone(),
            node: definition.node.clone(),
            lines_hash: definition.lines_hash.clone()?,
            text: question_text(definition),
        })
    }
}

fn question_text(definition: &WireDefinition) -> String {
    let WireDefinition { word, file, .. } = definition;
    let name = cut_in_the_middle(&definition.name, MOST_OF_A_NAME);
    let last_part = file.rsplit('/').next().unwrap_or(file);
    let file = cut_in_the_middle(last_part, MOST_OF_A_FILE);
    let lines = lines_text(definition.lines);
    format!("delete {word} {name} from {file}, {lines}? y/n")
}

/// `lines 35-37`, or `line 6` for one.
fn lines_text((first, last): (usize, usize)) -> String {
    if first == last {
        format!("line {first}")
    } else {
        format!("lines {first}-{last}")
    }
}

/// `name`, or where it has more than `most` characters its beginning and its end: `abc...xyz` with 9 at most.
fn cut_in_the_middle(name: &str, most: usize) -> String {
    let characters: Vec<char> = name.chars().collect();
    if characters.len() <= most {
        return name.to_string();
    }
    let kept = most - THE_MIDDLE.len();
    let at_the_end = kept / 2;
    let beginning = characters[..kept - at_the_end].iter();
    let end = characters[characters.len() - at_the_end..].iter();
    beginning
        .copied()
        .chain(THE_MIDDLE.chars())
        .chain(end.copied())
        .collect()
}
