#![cfg(target_os = "macos")]
//! The system's input method: which keys it gets, the line it composes in, and what it composes. It counts
//! text in UTF-16 units, and only this file turns those to bytes and back.

use std::ops::Range;

use gpui::{
    Bounds, Capslock, Context, EntityInputHandler, KeyDownEvent, Pixels, Point, UTF16Selection,
    Window,
};
use sorcerer_ide_view::composition::PressWould;
use sorcerer_ide_view::input::Input;
use sorcerer_ide_view::keys::key::KeyPress;

use crate::document_window::{DocumentWindow, press_of, text_typed};
use crate::frame_element::on_row;
use crate::shaped_rows::{past_the_margin, width_of};

/// The characters a dead key is reported with. GPUI does not say that a key is dead: Option and `e`, which
/// waits for the letter that gets the `´`, comes as a key that types `´`. It is needed only while something
/// waits for the core, and holds the accents of the usual Western layouts.
const ACCENTS: &str = "´`ˆ^¨˜~'\"¸ˇ˘˙˚¯˝˛";

/// The line the input method composes in: the head's, with the open composition put in at the head.
struct ComposedLine {
    text: String,
    /// The bytes of the composition. Empty, at the head, when none is open.
    marked: Range<usize>,
}

impl DocumentWindow {
    /// Whether a key goes to the system in place of the view. The system gives back as text what it
    /// makes of it: `A` with caps lock on, or an accent that waits for its letter.
    ///
    /// It is a key that would only type. GPUI reports it without caps lock, and does not say that it is
    /// dead: only the system knows the text of it. `j` with `j k` bound does more, and stays with the view.
    ///
    /// While something waits for the core nobody knows yet what a key does, and only an accent goes: it
    /// is composed, and the view holds the composition. Any other stays a key and waits its turn.
    ///
    /// A key held down stays, or the system would offer the accents of its letter. So does the space bar,
    /// which the system would have type a no-break space with Option. A key that types several characters
    /// at once always goes: no binding names it, and the view takes one character of a key.
    pub(crate) fn is_for_the_system(&self, event: &KeyDownEvent, capslock: Capslock) -> bool {
        let keystroke = &event.keystroke;
        if text_typed(keystroke).is_some_and(|text| text.chars().nth(1).is_some()) {
            return true;
        }
        let press = press_of(keystroke, capslock);
        if event.is_held || press.name == "space" {
            return false;
        }
        match self.view().press_would(&press) {
            PressWould::OnlyType => true,
            PressWould::WaitItsTurn => is_an_accent_and_no_command(&press),
            PressWould::DoMore => false,
        }
    }

    fn composed_line(&self) -> ComposedLine {
        let (line, head) = self.view().line_at_the_head().unwrap_or_default();
        let composed = self.view().composition().map_or("", |open| &open.text);
        ComposedLine {
            text: [&line[..head], composed, &line[head..]].concat(),
            marked: head..head + composed.len(),
        }
    }

    /// Whether the input method means the place where text is typed: it names none, or that of the open
    /// composition, or with none open the head.
    fn is_where_text_is_typed(&self, range: Option<Range<usize>>) -> bool {
        let line = self.composed_line();
        range.is_none_or(|range| range == utf16_range_of(&line.text, line.marked))
    }

    /// Text for another place than the head is left out, as the view cannot put it there and it would
    /// otherwise stand beside what it was to replace. An open composition is given up with it.
    fn leave_out_the_text(&mut self, window: &mut Window, cx: &mut Context<DocumentWindow>) {
        self.marked_by_the_system = None;
        if self.view().composition().is_some() {
            self.take(Input::Composing(String::new()), window, cx);
        }
    }
}

/// Whether a key that waits its turn is a dead key all the same: it types an accent, and one that needs
/// Option or is beyond ASCII. Another, such as `"`, may be a command when its turn comes.
fn is_an_accent_and_no_command(press: &KeyPress) -> bool {
    press.typed.is_some_and(|typed| {
        ACCENTS.contains(typed) && (press.modifiers.option || !typed.is_ascii())
    })
}

/// What the system asks and tells while text is composed. All ranges are within the head's line.
impl EntityInputHandler for DocumentWindow {
    /// The text of a range, or of as much of it as there is.
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        adjusted_range: &mut Option<Range<usize>>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<String> {
        let ComposedLine { text, .. } = self.composed_line();
        let bytes = byte_range_of(&text, range);
        *adjusted_range = Some(utf16_range_of(&text, bytes.clone()));
        Some(text[bytes].to_string())
    }

    /// The place after the composition, where nothing is selected. `None` where no text is taken: the
    /// system then offers nothing.
    fn selected_text_range(
        &mut self,
        ignore_disabled_input: bool,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        if !ignore_disabled_input && !self.view().takes_composed_text() {
            return None;
        }
        let line = self.composed_line();
        let end = utf16_range_of(&line.text, line.marked).end;
        Some(UTF16Selection {
            range: end..end,
            reversed: false,
        })
    }

    fn marked_text_range(
        &self,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Range<usize>> {
        self.view().composition()?;
        let line = self.composed_line();
        Some(utf16_range_of(&line.text, line.marked))
    }

    /// The composition ends as it is, on a click for example: its text is typed.
    fn unmark_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.marked_by_the_system = None;
        if let Some(open) = self.view().composition().cloned() {
            self.take(Input::Composed(open.text), window, cx);
        }
    }

    /// The composition ends with `text`, or `text` comes with none open. Where the view has given the
    /// composition up, the system can still give back what it had marked: that is typed no more.
    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.is_where_text_is_typed(range) {
            return self.leave_out_the_text(window, cx);
        }
        let marked = self.marked_by_the_system.take();
        let was_given_up = self.view().composition().is_none() && marked.as_deref() == Some(text);
        if !was_given_up {
            self.take(Input::Composed(text.to_string()), window, cx);
        }
    }

    /// A composition has begun or changed, and `text` is all of it.
    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        _selected_in_it: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.is_where_text_is_typed(range) {
            return self.leave_out_the_text(window, cx);
        }
        self.marked_by_the_system = (!text.is_empty()).then(|| text.to_string());
        self.take(Input::Composing(text.to_string()), window, cx);
    }

    /// Where the system puts its list of words to choose from: at a character of the composition, or at
    /// the cursor for any other place.
    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        element_bounds: Bounds<Pixels>,
        window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let painted = self.painted()?;
        let (row, x) = match (&painted.composition, &painted.cursor) {
            (Some(composed), _) => (composed.row, composed.x),
            (None, cursor) => cursor.as_ref().map(|cursor| (cursor.row, cursor.x))?,
        };
        let ComposedLine { text, marked } = self.composed_line();
        let at = byte_range_of(&text, range).start;
        let before = &text[marked.start..at.clamp(marked.start, marked.end)];
        let width = width_of(before, window);
        Some(on_row(
            row,
            x + width,
            Pixels::ZERO,
            past_the_margin(element_bounds),
        ))
    }

    /// The system asks this to look a word up under the pointer, which the window does not offer.
    fn character_index_for_point(
        &mut self,
        _point: Point<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        None
    }

    fn accepts_text_input(&self, _window: &mut Window, _cx: &mut Context<Self>) -> bool {
        self.view().takes_composed_text()
    }
}

/// The bytes of `text` that the UTF-16 units `units` cover. On `a€𝄞b` the units 1 to 2 are the bytes 1 to
/// 4, and 2 to 4 are 4 to 8. A place within a character is its start, and one past the end is the end.
pub fn byte_range_of(text: &str, units: Range<usize>) -> Range<usize> {
    let end = byte_at(text, units.end);
    byte_at(text, units.start).min(end)..end
}

/// The UTF-16 units of `text` that `bytes` cover: 4 to 8 on `a€𝄞b` are the units 2 to 4.
pub fn utf16_range_of(text: &str, bytes: Range<usize>) -> Range<usize> {
    let units_before = |byte: usize| text[..byte].encode_utf16().count();
    units_before(bytes.start)..units_before(bytes.end)
}

fn byte_at(text: &str, unit: usize) -> usize {
    text.char_indices()
        .scan(0, |units, (byte, character)| {
            *units += character.len_utf16();
            Some((byte, *units))
        })
        .find(|(_, units_with_it)| *units_with_it > unit)
        .map_or(text.len(), |(byte, _)| byte)
}
