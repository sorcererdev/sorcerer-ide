//! Who brought a block into a document and why, where that was an agent.

use crate::workspace::SessionNumber;

use super::refusal::DocumentsRefusal;

/// Why a block is in the document, in an agent's words: one line of 1 to 120 characters.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Why(String);

/// Whether something of what an agent gave as the reason was left out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WasCut {
    No,
    Yes,
}

impl Why {
    /// The most characters that are kept.
    pub const LONGEST: usize = 120;

    /// The first line of `given` that has text, without the blanks around it. It is shown in one row, so each control
    /// character in it is `�`, and it is cut after 120 characters.
    ///
    /// `"  draws the rows\nand more"` is `draws the rows`, cut. Where nothing is left it is refused as `NoWhy`.
    pub fn read(given: &str) -> Result<(Why, WasCut), DocumentsRefusal> {
        let given = given.trim();
        let line = given.lines().next().unwrap_or_default().trim_end();
        if line.is_empty() {
            return Err(DocumentsRefusal::NoWhy);
        }
        let kept: String = line.chars().take(Why::LONGEST).map(in_one_row).collect();
        let was_cut = if line.len() < given.len() || line.chars().count() > Why::LONGEST {
            WasCut::Yes
        } else {
            WasCut::No
        };
        Ok((Why(kept), was_cut))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

fn in_one_row(character: char) -> char {
    if character.is_control() {
        char::REPLACEMENT_CHARACTER
    } else {
        character
    }
}

/// The agent that changes a list: its session of this run of the core, and what that is called, such as
/// `task 1  show the clock`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AgentNamed {
    pub session: SessionNumber,
    pub name: String,
}

/// Who put a block into the document, and why. A block that a person added has none.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Brought {
    /// `None` for an agent of an earlier run of the core, as another one may have its number now.
    pub session: Option<SessionNumber>,
    pub name: String,
    pub why: Why,
}

impl Brought {
    pub fn by(agent: &AgentNamed, why: Why) -> Brought {
        Brought {
            session: Some(agent.session),
            name: agent.name.clone(),
            why,
        }
    }
}
