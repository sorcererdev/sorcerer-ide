//! The prompt: one line in which a person types the action to run.

use crate::actions::action::Action;
use crate::keys::mapping::Mapping;

/// The line typed so far, without the key that opened the prompt. It is empty to begin with.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Prompt {
    line: String,
}

impl Prompt {
    pub fn line(&self) -> &str {
        &self.line
    }

    /// The prompt with `text` added at the end of its line: `mo` with `v` is `mov`.
    pub fn with(self, text: &str) -> Prompt {
        Prompt {
            line: self.line + text,
        }
    }

    /// The prompt without its last character: `mo` becomes `m`. `None` when the line is empty, as
    /// there is nothing left to delete but the prompt itself.
    pub fn without_its_last_character(self) -> Option<Prompt> {
        let (last, _) = self.line.char_indices().next_back()?;
        Some(Prompt {
            line: self.line[..last].to_string(),
        })
    }

    /// The action the line asks for. It is the text of an action, such as `move line`, or a short
    /// name of `mapping`: `q` is `quit` with `names.q = "quit"`. A line of nothing but spaces asks
    /// for none.
    ///
    /// The error is a sentence for the person who typed it: `no action named w`.
    pub fn action(&self, mapping: &Mapping) -> Result<Option<Action>, String> {
        // Spaces at the end are kept: in `move to_character  ` the second is the character.
        let line = self.line.trim_start();
        if line.is_empty() {
            return Ok(None);
        }
        let text = mapping.short_name(line.trim_end()).unwrap_or(line);
        Action::of_text(text).map(Some)
    }
}
