//! A question that the status row asks before something goes that is not easily had back, and one key answers.

use sorcerer_ide::protocol::messages::{
    WireDefinition, WireNode, WireReviewRow, WireRowIs, WireRowSeen,
};

use crate::review_rows::count_text;
use crate::review_step::Decision;

/// The most characters of a name that the question has, and of the name of a file. A window of the size it opens with
/// has about 120 columns, and the lines and `y/n` stand behind the names.
const MOST_OF_A_NAME: usize = 40;
const MOST_OF_A_FILE: usize = 30;

/// The same for the path of a file, and for the agents of a group: they stand alone.
const MOST_OF_A_PATH: usize = 60;

/// What stands for the middle of a name that is cut.
const THE_MIDDLE: &str = "...";

/// A question that is open: what the status row says, and what a yes does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Question {
    pub text: String,
    pub(crate) after_a_yes: AfterAYes,
}

/// What a yes does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum AfterAYes {
    Delete(DefinitionToDelete),
    /// These rows of the panel, as the person has read them, are accepted or rejected.
    Decide {
        decision: Decision,
        rows: Vec<WireRowSeen>,
    },
}

/// `node` of `file` is a definition, as the core gave it: deleting it is refused when it has changed since, or when the
/// lines that go with it have another text than `lines_hash` is of.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DefinitionToDelete {
    pub file: String,
    pub node: WireNode,
    pub lines_hash: String,
}

impl Question {
    /// Whether to delete `definition`, or `None` when it shares a line with other code and cannot be deleted.
    ///
    /// For `now` of version A of `src/platform/adapters/fixed_clock.rs` it is
    /// `delete fn now from fixed_clock.rs, lines 35-37? y/n`.
    pub fn about(definition: &WireDefinition) -> Option<Question> {
        let to_delete = DefinitionToDelete {
            file: definition.file.clone(),
            node: definition.node.clone(),
            lines_hash: definition.lines_hash.clone()?,
        };
        Some(Question {
            text: question_text(definition),
            after_a_yes: AfterAYes::Delete(to_delete),
        })
    }

    /// Whether to reject `row`, a file that an agent made. It is deleted then, and no undo brings it back:
    /// `delete src/x.rs, 40 lines? y/n`.
    pub(crate) fn about_a_new_file(row: &WireReviewRow) -> Question {
        let file = cut_in_the_middle(&row.file, MOST_OF_A_PATH);
        let lines = row.hunks.iter().map(|hunk| hunk.new.len()).sum();
        Question {
            text: format!("delete {file}, {}? y/n", count_text(lines, "line")),
            after_a_yes: AfterAYes::Decide {
                decision: Decision::Reject,
                rows: vec![row.as_seen()],
            },
        }
    }

    /// Whether to accept or to reject `rows`, all that are left of the changes of `agents`:
    /// `reject 4 changes of session 2, deleting 1 new file? y/n`.
    pub(crate) fn about_the_rows_of(
        agents: &str,
        decision: Decision,
        rows: &[&WireReviewRow],
    ) -> Question {
        let agents = cut_in_the_middle(agents, MOST_OF_A_PATH);
        let word = decision.word();
        let changes = count_text(rows.len(), "change");
        let deleting = deleting_text(decision, rows);
        Question {
            text: format!("{word} {changes} of {agents}{deleting}? y/n"),
            after_a_yes: AfterAYes::Decide {
                decision,
                rows: rows.iter().map(|row| row.as_seen()).collect(),
            },
        }
    }
}

/// `, deleting 2 new files` where a reject of `rows` does that, and else nothing.
fn deleting_text(decision: Decision, rows: &[&WireReviewRow]) -> String {
    let is_new = |row: &&&WireReviewRow| row.what == WireRowIs::NewFile;
    match rows.iter().filter(is_new).count() {
        0 => String::new(),
        _ if decision == Decision::Accept => String::new(),
        new => format!(", deleting {}", count_text(new, "new file")),
    }
}

fn question_text(definition: &WireDefinition) -> String {
    let word = &definition.word;
    let name = cut_in_the_middle(&definition.name, MOST_OF_A_NAME);
    let file = file_name_text(&definition.file);
    let lines = lines_text(definition.lines);
    format!("delete {word} {name} from {file}, {lines}? y/n")
}

/// `lines 35-37`, or `line 6` for one.
pub(crate) fn lines_text((first, last): (usize, usize)) -> String {
    if first == last {
        format!("line {first}")
    } else {
        format!("lines {first}-{last}")
    }
}

/// The last part of the path `file`, cut where it is long: `fixed_clock.rs`.
pub(crate) fn file_name_text(file: &str) -> String {
    let last_part = file.rsplit('/').next().unwrap_or(file);
    cut_in_the_middle(last_part, MOST_OF_A_FILE)
}

/// `name`, or where it has more than `most` characters its beginning and its end: `abc...xyz` with 9 at most.
pub(crate) fn cut_in_the_middle(name: &str, most: usize) -> String {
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
