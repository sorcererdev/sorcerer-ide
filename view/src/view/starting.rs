//! When the page of a document with no block shows, and which keys it names.

use crate::buffers::{Buffer, Neighbor};
use crate::context::Context;
use crate::frame::KeyHint;
use crate::keys::key_list::key_list;
use crate::keys::lookup::active_layers;
use crate::keys::mapping::Mapping;
use crate::start_page::{Room, StartKey, StartPage};
use crate::view::View;

impl View {
    /// Whether the start page is what the pane shows: the document has come, the notes too where it is theirs, it has no block
    /// and no panel is
    /// over it. It stays while the core is gone, and beside the tree.
    pub fn shows_the_start_page(&self) -> bool {
        self.has_opened_once && self.blocks().is_empty() && !self.has_a_panel_over_the_text()
    }

    /// The start page, while it shows.
    pub(super) fn start_page(&self) -> Option<StartPage> {
        let room = Room {
            height: self.document.window_height(),
            shown: self.document.rows_shown(),
        };
        self.shows_the_start_page()
            .then(|| StartPage::of(self.buffer(), &self.start_keys, room, self.star_step))
    }

    /// Whether the other pane is beside this one. The key that the page names for going over there follows from that.
    pub(crate) fn say_what_is_beside(&mut self, beside: Neighbor) {
        self.start_keys = start_keys(self.keys.mapping(), self.buffer(), beside);
    }

    /// Moves the stars one step on, those of the start page too.
    pub(super) fn move_the_stars_on(&mut self) {
        self.star_step = self.star_step.wrapping_add(1);
    }

    /// The same with its stars at the step of those of `other`, so that they turn bright together.
    pub(crate) fn with_the_stars_of(mut self, other: &View) -> View {
        self.star_step = other.star_step;
        self
    }
}

/// The lines of the start page's keys, as `mapping` has them when nothing has been pressed yet.
///
/// The keys are those bound to the one action: `space f` for `find_file`, or `ctrl-p` where a person's own mapping has
/// that.
pub(super) fn start_keys(mapping: &Mapping, buffer: Buffer, beside: Neighbor) -> Vec<StartKey> {
    let line_of = |(action, name): (&str, &'static str)| StartKey {
        keys: key_at_the_start(mapping, buffer, action),
        name,
    };
    let going_over = match (beside, buffer) {
        (Neighbor::None, _) => "other_buffer",
        (Neighbor::TheOtherPane, Buffer::Code) => "to_the_notes",
        (Neighbor::TheOtherPane, Buffer::Notes) => "to_the_code",
    };
    let what_begins = match buffer {
        Buffer::Code => vec![
            ("find_definition", "find a definition"),
            ("find_file", "open a file"),
            ("give_task", "ask an agent for code"),
            ("new_file", "make a new file"),
            (going_over, "to the notes"),
            ("show_keys", "all keys"),
        ],
        Buffer::Notes => vec![
            ("first_note", "write a note"),
            ("insert_question", "ask a question"),
            ("insert_task", "give a task"),
            (going_over, "to the code"),
            ("show_keys", "all keys"),
        ],
    };
    what_begins.into_iter().map(line_of).collect()
}

/// The key bound to the one `action` when nothing has been pressed yet: `u` for `undo`. An action that no key has is given
/// as it is typed at the prompt: `:undo`.
pub(super) fn key_at_the_start(mapping: &Mapping, buffer: Buffer, action: &str) -> String {
    let context = Context::at_the_start(mapping).with_the_buffer(buffer);
    let bound = key_list(&active_layers(mapping, &context), &|_| true);
    let is_it_alone = |hint: &&KeyHint| hint.actions == action;
    let begins_with_it = |hint: &&KeyHint| hint.actions.split(", ").next() == Some(action);
    let hint = bound
        .iter()
        .find(is_it_alone)
        .or_else(|| bound.iter().find(begins_with_it));
    hint.map_or_else(|| format!(":{action}"), |hint| hint.keys.clone())
}
