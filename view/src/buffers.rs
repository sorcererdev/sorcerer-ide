//! The two buffers of a window: the code and the person's notes. One is shown and has the keys.

use sorcerer_ide::protocol::messages::Request;

use crate::actions::action::Action;
use crate::effect::Effect;
use crate::exchange::InLine;
use crate::frame::Frame;
use crate::input::Input;
use crate::register::Register;
use crate::view::View;

/// Shown when the notes are asked for in a window that has none.
const NO_NOTES: &str = "there are no notes here";

/// Which buffer something is of, or for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Buffer {
    /// The document `main`.
    #[default]
    Code,
    /// The document `notes`, whose one block is the whole file of the notes.
    Notes,
}

impl Buffer {
    /// The value that the context `buffer` has in it.
    pub fn name(self) -> &'static str {
        match self {
            Buffer::Code => "code",
            Buffer::Notes => "notes",
        }
    }
}

/// The view of the code and that of the notes, each on a connection of its own. So each keeps its cursor, its mode and
/// its history, and hears of changes also while the other is shown. Neither reads the other's state.
///
/// With `i`, `a`, `space p`, `j` pressed at once in the code, the first three are the code's: the `space p` goes to the
/// notes, and the `j` moves the cursor there.
pub struct Buffers {
    code: View,
    notes: Option<View>,
    shown: Buffer,
    /// Whether the notes were shown once. Until then nothing is asked for them, so that no file is made for a person who
    /// never looks at them.
    notes_are_wanted: bool,
}

/// What a view leaves to the other one: what is left of the row that went there, and what was pressed behind it.
pub(crate) struct HandedOver {
    pub(crate) line: Vec<InLine>,
    /// What was copied last, to be pasted there as it was copied: whole lines as whole lines.
    pub(crate) register: Option<Register>,
}

impl Buffers {
    /// The code alone, which is shown.
    pub fn of(code: View) -> Buffers {
        Buffers {
            code,
            notes: None,
            shown: Buffer::Code,
            notes_are_wanted: false,
        }
    }

    /// Takes in the view of the notes, which is not shown yet.
    pub fn take_in_the_notes(&mut self, notes: View) {
        self.notes = Some(notes);
    }

    /// Which one is shown and has the keys.
    pub fn shown(&self) -> Buffer {
        self.shown
    }

    /// The view that is shown.
    pub fn view(&self) -> &View {
        match (self.shown, &self.notes) {
            (Buffer::Notes, Some(notes)) => notes,
            _ => &self.code,
        }
    }

    fn view_mut(&mut self) -> &mut View {
        match (self.shown, &mut self.notes) {
            (Buffer::Notes, Some(notes)) => notes,
            _ => &mut self.code,
        }
    }

    /// The view of `buffer`, or `None` for notes that are not there.
    pub fn view_of(&self, buffer: Buffer) -> Option<&View> {
        match buffer {
            Buffer::Code => Some(&self.code),
            Buffer::Notes => self.notes.as_ref(),
        }
    }

    fn view_of_mut(&mut self, buffer: Buffer) -> Option<&mut View> {
        match buffer {
            Buffer::Code => Some(&mut self.code),
            Buffer::Notes => self.notes.as_mut(),
        }
    }

    /// Takes what a person did, or what the window tells. A key, a click and the wheel are for the view that is shown.
    /// The size of the window, a moment that has passed and the colors of a long block are for both, as each view knows
    /// what of it is its own. That the window became active is for the code's: one look at the disk is enough.
    pub fn take(&mut self, input: Input) {
        match input {
            Input::Resize { .. }
            | Input::Width { .. }
            | Input::AMomentPassed
            | Input::Colored(_) => {
                if let Some(notes) = &mut self.notes {
                    notes.take(input.clone());
                }
                self.code.take(input);
            }
            Input::BecameActive => self.code.take(input),
            _ => self.view_mut().take(input),
        }
        self.go_where_a_key_said();
    }

    /// Takes what is for the view of `buffer` alone, shown or not: a message of its core, that its link has closed or is
    /// there again, and the clipboard's text that it asked for.
    pub fn take_for(&mut self, buffer: Buffer, input: Input) {
        if let Some(view) = self.view_of_mut(buffer) {
            view.take(input);
        }
        self.go_where_a_key_said();
    }

    /// Runs one action as a key bound to it would, in the view that is shown.
    pub fn run(&mut self, action: Action) {
        self.view_mut().run(action);
        self.go_where_a_key_said();
    }

    /// Shows the other buffer, once a key has said so, and gives it the keys that were pressed behind that one.
    fn go_where_a_key_said(&mut self) {
        while let Some(handed_over) = self.view_mut().hand_over() {
            if self.notes.is_none() {
                self.code.take_over(handed_over);
                self.code.give_notice(NO_NOTES.to_string());
                continue;
            }
            match self.shown {
                Buffer::Code => self.show_the_notes(),
                Buffer::Notes => self.show_the_code(),
            }
            self.view_mut().take_over(handed_over);
        }
    }

    fn show_the_notes(&mut self) {
        self.shown = Buffer::Notes;
        self.notes_are_wanted = true;
        self.code.have_the_answers_seen();
        self.view_mut().ask_for_missing_notes();
    }

    /// The notes are saved whenever they are left. Nothing waits for that, and where it cannot be done they are left all
    /// the same: the core has them.
    fn show_the_code(&mut self) {
        self.view_mut().save_the_notes();
        self.shown = Buffer::Code;
    }

    /// The next request to send on the link of `buffer`. Taking it means it is sent.
    pub fn next_request(&mut self, buffer: Buffer) -> Option<Request> {
        if !self.is_wanted(buffer) {
            return None;
        }
        self.view_of_mut(buffer)?.next_request()
    }

    /// Whether the view of `buffer` has nothing to send and awaits no reply.
    pub fn settled(&self, buffer: Buffer) -> bool {
        !self.is_wanted(buffer) || self.view_of(buffer).is_none_or(View::settled)
    }

    fn is_wanted(&self, buffer: Buffer) -> bool {
        buffer == Buffer::Code || self.notes_are_wanted
    }

    /// Whether one of the views wants [`Input::AMomentPassed`] in a moment.
    pub fn wants_a_moment(&self) -> bool {
        let notes = self.notes.as_ref().filter(|_| self.notes_are_wanted);
        self.code.wants_a_moment() || notes.is_some_and(View::wants_a_moment)
    }

    /// The next thing for the window to do, and the view that asks for it.
    pub fn next_effect(&mut self) -> Option<(Buffer, Effect)> {
        let of_the_code = self.code.next_effect().map(|effect| (Buffer::Code, effect));
        of_the_code.or_else(|| {
            let effect = self.notes.as_mut()?.next_effect()?;
            Some((Buffer::Notes, effect))
        })
    }

    /// What the window shows now.
    pub fn frame(&self) -> Frame {
        self.view().frame()
    }
}
