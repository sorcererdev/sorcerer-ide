//! The mark at the beginning of a line of the person's notes: whether the line is a question or a task for an agent, and
//! what has become of it. The core and the window both read it here and nowhere else.
//!
//! A key puts the mark there. A line without one, or with one that is off by a byte, is a note and nothing more: no text is
//! ever guessed to be meant for an agent.

/// What a marked line asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoteKind {
    /// An answer.
    Question,
    /// A change of the code.
    Task,
}

/// What has become of a marked line. The number is that of its task.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoteState {
    /// It was not given yet.
    Open,
    Given(u64),
    Done(u64),
    Failed(u64),
}

/// The mark of a line.
///
/// | mark      | the line                     | mark       | the line                         |
/// |-----------|------------------------------|------------|----------------------------------|
/// | `- [ ] `  | a task that is not given yet | `- [?] `   | a question that is not given yet |
/// | `- [~3] ` | is given, as task 3          | `- [?~3] ` | is given, as task 3              |
/// | `- [x3] ` | is done                      | `- [?x3] ` | is answered                      |
/// | `- [!3] ` | failed                       | `- [?!3] ` | failed                           |
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NoteMark {
    pub kind: NoteKind,
    pub state: NoteState,
}

/// What each mark begins with, and what it ends with.
const BEGINS: &str = "- [";
const ENDS: &str = "] ";

impl NoteMark {
    /// The mark that `line` begins with, and the rest of the line. `None` for a line that is a note.
    ///
    /// `- [?~3] which clock?` is a question that was given as task 3, and `which clock?`. `- [~03] x` is a note, as is
    /// `- [ ]x`: only what `text` writes is a mark.
    pub fn read(line: &str) -> Option<(NoteMark, &str)> {
        let (inside, rest) = line.strip_prefix(BEGINS)?.split_once(ENDS)?;
        let mark = NoteMark::of_what_is_inside(inside)?;
        (mark.inside() == inside).then_some((mark, rest))
    }

    /// The mark as it stands in the notes, the blank behind it included.
    pub fn text(self) -> String {
        format!("{BEGINS}{}{ENDS}", self.inside())
    }

    fn of_what_is_inside(inside: &str) -> Option<NoteMark> {
        let (kind, state) = match inside.strip_prefix('?') {
            Some(state) => (NoteKind::Question, state),
            None => (NoteKind::Task, inside),
        };
        let mut letters = state.chars();
        let of_the_number: fn(u64) -> NoteState = match letters.next() {
            None | Some(' ') => {
                let state = NoteState::Open;
                return Some(NoteMark { kind, state });
            }
            Some('~') => NoteState::Given,
            Some('x') => NoteState::Done,
            Some('!') => NoteState::Failed,
            Some(_) => return None,
        };
        let state = of_the_number(letters.as_str().parse().ok()?);
        Some(NoteMark { kind, state })
    }

    fn inside(self) -> String {
        let question = match self.kind {
            NoteKind::Question => "?",
            NoteKind::Task => "",
        };
        match (self.state, self.kind) {
            (NoteState::Open, NoteKind::Question) => question.to_string(),
            (NoteState::Open, NoteKind::Task) => " ".to_string(),
            (NoteState::Given(task), _) => format!("{question}~{task}"),
            (NoteState::Done(task), _) => format!("{question}x{task}"),
            (NoteState::Failed(task), _) => format!("{question}!{task}"),
        }
    }
}

/// What a line below a marked one begins with when it belongs to that one: more of what the person asks, or the answer.
pub const BELONGS: &str = "  ";

/// The file of the notes, from the root of the repository. The window knows by it what is of the notes.
pub const NOTES_FILE: &str = ".sorcerer-ide/notes.md";

/// Whether `line` belongs to the marked line above it.
pub fn belongs_to_the_line_above(line: &str) -> bool {
    line.starts_with(BELONGS)
}

/// Where in the code a line of the notes was given, as it stands behind its text: `@ src/a.rs:35` for line 35. The core
/// writes it, and the window knows by it that a line is the one of a task.
pub fn place_in_the_code(file: &str, line: usize) -> String {
    format!("@ {file}:{line}")
}
