//! The notes of an older core, read once to make blocks of them. They were one file, where a line was a question or a task by
//! the mark at its beginning.
//!
//! | mark      | the line                     | mark       | the line                         |
//! |-----------|------------------------------|------------|----------------------------------|
//! | `- [ ] `  | a task that is not given yet | `- [?] `   | a question that is not given yet |
//! | `- [~3] ` | was given, as task 3         | `- [?~3] ` | was given, as task 3             |
//! | `- [x3] ` | is done                      | `- [?x3] ` | is answered                      |
//! | `- [!3] ` | failed                       | `- [?!3] ` | failed                           |

use crate::documents::{Asking, AskingState, Begins, BlockNumber, PlaceAsked, Role, RoleKind};
use crate::workspace::FilePath;

/// What a line below a marked one begins with when it belongs to that one.
const BELONGS: &str = "  ";

/// What a line that belongs to a marked one begins with when it says why its task failed.
const FAILED: &str = "  failed: ";

/// What stands between the text of a line and the place in the code where it was asked.
const AT: &str = "  @ ";

/// A block that is to be made of a part of the old notes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OldBlock {
    /// What the other blocks call it. An answer names its question by this.
    pub called: BlockNumber,
    pub role: Role,
    pub text: String,
}

/// The blocks that `notes` becomes, from the first to the last.
///
/// ```text
/// the clock is read twice
/// - [?x3] who reads it?  @ src/clock.rs:35
///   It is `now`.
/// ```
///
/// is the text `the clock is read twice`, the question `who reads it?`, done and asked at line 35, and the answer of that
/// ``It is `now`.``. Plain lines are one text up to the next mark, without the blank lines at its ends. What was given is open
/// again, as no agent outlives its core. A line with a mark that is off by a byte is plain text, as it always was.
///
/// No text is lost but the marks, the places and the reasons, which are in the roles then. Each text that is not empty ends
/// with a line end.
pub fn blocks_of_old_notes(notes: &str, first_called: BlockNumber) -> Vec<OldBlock> {
    let lines: Vec<&str> = notes.lines().collect();
    blocks_of(&lines, first_called)
}

fn blocks_of(lines: &[&str], first_called: BlockNumber) -> Vec<OldBlock> {
    let mut blocks: Vec<OldBlock> = Vec::new();
    let mut left = lines;
    while let Some((first, below)) = left.split_first() {
        let last = blocks.last().map(|block| block.called);
        let called = last.map_or(first_called, BlockNumber::next);
        let Some((mark, asked)) = Mark::read(first) else {
            let (plain, others) = split_where(left, |line| Mark::read(line).is_some());
            blocks.extend(text_written_in(plain).map(|text| OldBlock {
                called,
                role: Role {
                    kind: RoleKind::Text,
                },
                text,
            }));
            left = others;
            continue;
        };
        let (belongs, others) = split_where(below, |line| !line.starts_with(BELONGS));
        blocks.extend(asked_and_answered(mark, asked, belongs, called));
        left = others;
    }
    blocks
}

/// The lines before the first one that `is_another`, and the rest.
fn split_where<'a, 'b>(
    lines: &'a [&'b str],
    is_another: impl Fn(&str) -> bool,
) -> (&'a [&'b str], &'a [&'b str]) {
    let end = lines.iter().position(|line| is_another(line));
    lines.split_at(end.unwrap_or(lines.len()))
}

/// `None` for blank lines alone.
fn text_written_in(lines: &[&str]) -> Option<String> {
    let is_written = |line: &&str| !line.trim().is_empty();
    let first = lines.iter().position(is_written)?;
    let last = lines.iter().rposition(is_written)?;
    Some(text_of(&lines[first..=last]))
}

/// The question or the task, and its answer where it was done and has one.
fn asked_and_answered(
    mark: Mark,
    asked: &str,
    belongs: &[&str],
    called: BlockNumber,
) -> Vec<OldBlock> {
    let (first, place) = without_its_place(asked);
    let (more, answer) = match mark.state {
        MarkState::Done => (Vec::new(), belongs.to_vec()),
        MarkState::Open | MarkState::Failed => {
            let more = belongs.iter().filter(|line| !line.starts_with(FAILED));
            (more.copied().collect(), Vec::new())
        }
    };
    let text = text_of(&[vec![first], without_the_blanks(&more)].concat());
    let state = match mark.state {
        MarkState::Open => AskingState::Open,
        MarkState::Done => AskingState::Done {
            at: None,
            conversation: None,
        },
        MarkState::Failed => AskingState::Failed {
            at: None,
            why: why_it_failed(belongs),
        },
    };
    let role = Role {
        kind: (mark.kind)(Asking {
            state,
            place,
            begins: Begins::Anew,
            changed: 0,
            sent: None,
            offered: Vec::new(),
        }),
    };
    let answered = text_written_in(&without_the_blanks(&answer)).map(|text| OldBlock {
        called: called.next(),
        role: Role {
            kind: RoleKind::Answer { of: Some(called) },
        },
        text,
    });
    std::iter::once(OldBlock { called, role, text })
        .chain(answered)
        .collect()
}

/// The reason that was written last.
fn why_it_failed(belongs: &[&str]) -> String {
    let mut reasons = belongs.iter().rev();
    let last = reasons.find_map(|line| line.strip_prefix(FAILED));
    last.unwrap_or("the notes did not say why").to_string()
}

/// Each line without the two blanks that made it belong to the one above.
fn without_the_blanks<'a>(lines: &[&'a str]) -> Vec<&'a str> {
    let strip = |line: &&'a str| line.strip_prefix(BELONGS).unwrap_or(line);
    lines.iter().map(strip).collect()
}

fn text_of(lines: &[&str]) -> String {
    match lines {
        [""] => String::new(),
        lines => format!("{}\n", lines.join("\n")),
    }
}

/// `who reads it?  @ src/clock.rs:35` is `who reads it?`, and line 35 of that file. What is no path and line there is text.
fn without_its_place(asked: &str) -> (&str, Option<PlaceAsked>) {
    let place = asked
        .rsplit_once(AT)
        .and_then(|(text, place)| Some((text, place_asked(place)?)));
    match place {
        Some((text, place)) => (text, Some(place)),
        None => (asked, None),
    }
}

fn place_asked(place: &str) -> Option<PlaceAsked> {
    let (file, line) = place.rsplit_once(':')?;
    let line: usize = line.parse().ok().filter(|line| *line > 0)?;
    Some(PlaceAsked {
        file: FilePath::new(file).ok()?,
        lines: (line, line),
    })
}

struct Mark {
    kind: fn(Asking) -> RoleKind,
    state: MarkState,
}

#[derive(Clone, Copy)]
enum MarkState {
    Open,
    Done,
    Failed,
}

impl Mark {
    /// The mark that `line` begins with, and the rest of the line. `- [~03] x` has none, and neither has `- [ ]x`: only what
    /// the older core wrote is a mark.
    fn read(line: &str) -> Option<(Mark, &str)> {
        let (inside, rest) = line.strip_prefix("- [")?.split_once("] ")?;
        let (kind, state): (fn(Asking) -> RoleKind, _) = match inside.strip_prefix('?') {
            Some("") => (RoleKind::Question, MarkState::Open),
            Some(given) => (RoleKind::Question, state_of_a_given_one(given)?),
            None if inside == " " => (RoleKind::Task, MarkState::Open),
            None => (RoleKind::Task, state_of_a_given_one(inside)?),
        };
        Some((Mark { kind, state }, rest))
    }
}

/// `x3` is done. The number is that of its task, as the core wrote it: with no zero before it, and no sign.
fn state_of_a_given_one(given: &str) -> Option<MarkState> {
    let mut letters = given.chars();
    let state = match letters.next()? {
        '~' => MarkState::Open,
        'x' => MarkState::Done,
        '!' => MarkState::Failed,
        _ => return None,
    };
    let number: u64 = letters.as_str().parse().ok()?;
    (number.to_string() == letters.as_str()).then_some(state)
}
