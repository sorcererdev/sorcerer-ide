//! The context: the named values the conditions of a mapping's layers test.

use crate::buffers::Buffer;
use crate::keys::built_in::{
    BUFFER, CLOSED_TEXT, NO_PANEL, PANEL, TEXT, TO_CHANGE, TO_READ, editor_contexts,
};
use crate::keys::mapping::{DeclaredContext, Mapping};
use crate::prompt::Prompt;
use crate::question::Question;
use crate::waiting::Waiting;

/// The value each context has now: those the mapping declared, and the editor's own (`waiting`,
/// `count`, `register`, `prompt`, `list` and `panel`). Each starts at its first value.
///
/// With a mapping that declares `pane` as `left` or `right`, `value("pane")` is `Some("left")`
/// and `value("prompt")` is `Some("closed")` to begin with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Context {
    mappings: Vec<Held>,
    editors: Vec<Held>,
}

/// A context and the value it has now, which is one of those declared.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Held {
    declared: DeclaredContext,
    value: String,
}

/// What a person can do with the text that the cursor is in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TextAtTheCursor {
    /// Type in it.
    ToChange,
    /// Read it and copy it, whether its block is open or closed: nobody types in it.
    ToRead,
    /// Type in it once its block is open.
    Closed,
}

impl Context {
    /// The context a view with `mapping` starts in.
    pub fn at_the_start(mapping: &Mapping) -> Context {
        Context {
            mappings: held_at_the_start(mapping.contexts()),
            editors: held_at_the_start(&editor_contexts()),
        }
    }

    /// The value the context `name` has now, or `None` when there is no such context.
    pub fn value(&self, name: &str) -> Option<&str> {
        self.mappings
            .iter()
            .chain(&self.editors)
            .find(|held| held.declared.name == name)
            .map(|held| held.value.as_str())
    }

    /// Whether the action `set <name> <value>` can run: the mapping declared the context with that
    /// value. The editor's own contexts are not for a mapping to set, so `prompt` with `open` is
    /// `false`.
    pub fn can_be_set(&self, name: &str, value: &str) -> bool {
        self.mappings
            .iter()
            .any(|held| held.declared.name == name && held.can_be(value))
    }

    /// This context with the mapping's context `name` at `value`, or `None` where it cannot be set:
    /// [`Context::can_be_set`] says when.
    pub fn with(&self, name: &str, value: &str) -> Option<Context> {
        self.can_be_set(name, value).then(|| Context {
            mappings: self
                .mappings
                .iter()
                .map(|held| held.set_when_named(name, value))
                .collect(),
            editors: self.editors.clone(),
        })
    }

    /// This context with the editor's own contexts at the values that say what waits: `count` is
    /// `begun` once a digit has been typed.
    pub fn with_what_waits(&self, waiting: &Waiting) -> Context {
        self.with_the_editors(&waiting.contexts())
    }

    /// This context with `prompt` at `open` when there is a prompt, and else at `closed`. `list` is `open`
    /// too when the prompt's line narrows a list: the one to add from, or that of the document's lines.
    pub fn with_the_prompt(&self, prompt: Option<&Prompt>) -> Context {
        let open_or_closed = |is_open| if is_open { "open" } else { "closed" };
        let has_a_list = prompt.is_some_and(Prompt::has_a_list);
        self.with_the_editors(&[
            ("prompt", open_or_closed(prompt.is_some())),
            ("list", open_or_closed(has_a_list)),
        ])
    }

    /// This context with `prompt` at `question` while there is a `question` to answer, and else at `closed`. So
    /// every layer that asks for a closed prompt is off until it is answered.
    pub fn with_the_question(&self, question: Option<&Question>) -> Context {
        let value = if question.is_some() {
            "question"
        } else {
            "closed"
        };
        self.with_the_editors(&[("prompt", value)])
    }

    /// This context with `panel` at `value`: `review`, `tree` or `history` while that panel is open, and else `closed`.
    pub(crate) fn with_the_panel(&self, value: &str) -> Context {
        self.with_the_editors(&[(PANEL, value)])
    }

    /// This context with `buffer` at the name of `buffer`: `notes` in the view of the notes, for as long as there is one.
    pub(crate) fn with_the_buffer(&self, buffer: Buffer) -> Context {
        self.with_the_editors(&[(BUFFER, buffer.name())])
    }

    /// This context with `text` at `to_change`, `to_read` or `closed`, by what the cursor is in.
    pub(crate) fn with_the_text(&self, text: TextAtTheCursor) -> Context {
        let value = match text {
            TextAtTheCursor::ToChange => TO_CHANGE,
            TextAtTheCursor::ToRead => TO_READ,
            TextAtTheCursor::Closed => CLOSED_TEXT,
        };
        self.with_the_editors(&[(TEXT, value)])
    }

    /// Whether a panel is open, over the document or beside it.
    pub(crate) fn has_a_panel(&self) -> bool {
        self.value(PANEL) != Some(NO_PANEL)
    }

    fn with_the_editors(&self, values: &[(&str, &str)]) -> Context {
        let editors = values
            .iter()
            .fold(self.editors.clone(), |editors, (name, value)| {
                editors
                    .iter()
                    .map(|held| held.set_when_named(name, value))
                    .collect()
            });
        Context {
            mappings: self.mappings.clone(),
            editors,
        }
    }
}

impl Held {
    fn can_be(&self, value: &str) -> bool {
        self.declared.values.iter().any(|each| each == value)
    }

    fn set_when_named(&self, name: &str, value: &str) -> Held {
        let value = if self.declared.name == name {
            value
        } else {
            &self.value
        };
        Held {
            declared: self.declared.clone(),
            value: value.to_string(),
        }
    }
}

/// Each context at its first value. One with no value at all, which no mapping read from a file
/// has, is left out.
fn held_at_the_start(contexts: &[DeclaredContext]) -> Vec<Held> {
    contexts
        .iter()
        .filter_map(|declared| {
            Some(Held {
                declared: declared.clone(),
                value: declared.values.first()?.clone(),
            })
        })
        .collect()
}
