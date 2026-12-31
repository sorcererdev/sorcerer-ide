//! When the page of an empty document shows, and which keys it names.

use crate::buffers::Buffer;
use crate::context::Context;
use crate::keys::key_list::key_list;
use crate::keys::lookup::active_layers;
use crate::keys::mapping::Mapping;
use crate::start_page::{Room, StartKey, StartPage};
use crate::view::View;

impl View {
    /// Whether the start page is what the window shows: the document has been read and has no block, and no panel is
    /// over it. It stays while the core is gone, and beside the tree.
    pub fn shows_the_start_page(&self) -> bool {
        let copy = self.document.copy();
        let has_been_read = !copy.name().is_empty();
        let is_of_the_code = self.buffer() == Buffer::Code;
        is_of_the_code
            && has_been_read
            && copy.blocks().is_empty()
            && !self.has_a_panel_over_the_text()
    }

    /// The start page, while it shows.
    pub(super) fn start_page(&self) -> Option<StartPage> {
        let room = Room {
            height: self.document.window_height(),
            shown: self.document.rows_shown(),
        };
        self.shows_the_start_page()
            .then(|| StartPage::of(&self.start_keys, room, self.star_step))
    }

    /// Whether a star is in sight, so that the window has something to move. The page may show without one: a list covers
    /// the drawing, or a low window has no room for it.
    pub fn shows_stars(&self) -> bool {
        self.start_page().is_some_and(|page| page.has_stars())
    }

    /// Moves the stars of the start page one step on.
    pub(super) fn move_the_stars_on(&mut self) {
        self.star_step = self.star_step.wrapping_add(1);
    }
}

/// The lines of the start page's keys, as `mapping` has them when nothing has been pressed yet.
///
/// The keys are those bound to the one action: `space f` for `find_file`, or `ctrl-p` where a person's own mapping has
/// that.
pub(super) fn start_keys(mapping: &Mapping) -> Vec<StartKey> {
    let what_begins = [
        ("find_definition", "find a definition"),
        ("find_file", "open a file"),
        ("give_task", "ask an agent for code"),
        ("new_file", "make a new file"),
        ("show_keys", "all keys"),
    ];
    let line_of = |(action, name): (&str, &'static str)| StartKey {
        keys: key_at_the_start(mapping, action),
        name,
    };
    what_begins.into_iter().map(line_of).collect()
}

/// The key bound to the one `action` when nothing has been pressed yet: `u` for `undo`. An action that no key has is given
/// as it is typed at the prompt: `:undo`.
pub(super) fn key_at_the_start(mapping: &Mapping, action: &str) -> String {
    let layers = active_layers(mapping, &Context::at_the_start(mapping));
    let bound = key_list(&layers, &|_| true);
    let hint = bound.into_iter().find(|hint| hint.actions == action);
    hint.map_or_else(|| format!(":{action}"), |hint| hint.keys)
}
