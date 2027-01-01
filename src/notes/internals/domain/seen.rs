//! All that the person has in the editor, as it is written for an agent.

use crate::documents::{BlockNow, BlockNumber, BlockState, RoleKind};
use crate::kernel::nesting::Nesting;
use crate::workspace::FilePath;

/// The most that an agent is told of it, in bytes.
const MOST_SEEN: usize = 256 * 1024;

/// What is kept free for the headings and for what is said of the blocks that are left out.
const FOR_THE_HEADINGS: usize = 512;

const FOR_CONTEXT_ONLY: &str = "What the person has in the editor, for context only.\n";

/// The blocks of the notes and of the code buffer, but for code that no agent is told of.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Seen {
    notes: Vec<SeenBlock>,
    code: Vec<SeenBlock>,
}

impl Seen {
    /// Reads the two lists, each top first. `asked_in` is the block of the notes that the agent is given, and `may_be_told`
    /// says of the file of some code whether an agent may hear of it.
    pub fn of(
        notes: &[BlockNow],
        code: &[BlockNow],
        asked_in: Option<BlockNumber>,
        may_be_told: impl Fn(&FilePath) -> bool,
    ) -> Seen {
        let given = notes.iter().map(|block| block.role.as_ref());
        let nesting = Nesting::of(given.map(|role| role.map_or(0, |role| role.depth)));
        let of_the_notes = notes.iter().enumerate().map(|(index, block)| {
            let asked = match asked_in {
                Some(number) if number == block.number => Asked::Here,
                _ => Asked::Elsewhere,
            };
            SeenBlock::of(block, nesting.depth(index), asked)
        });
        let of_the_code = code
            .iter()
            .map(|block| SeenBlock::of(block, 0, Asked::Elsewhere));
        let is_told = |block: &SeenBlock| match &block.place {
            Some(place) => may_be_told(&place.file),
            None => !block.lines.is_empty(),
        };
        Seen {
            notes: of_the_notes.filter(is_told).collect(),
            code: of_the_code.filter(is_told).collect(),
        }
    }

    /// The whole as one text, each block below what it is. Two blanks stand before each line for each step of its depth, and
    /// the blanks that all lines of some code begin with are left out:
    ///
    /// ```text
    /// What the person has in the editor, for context only.
    ///
    /// The notes, in full:
    ///
    /// note:
    /// the clock is read twice
    ///
    ///   code, src/clock.rs, lines 35 to 37:
    ///   fn now(&self) -> SystemTime {
    ///       self.time
    ///   }
    ///
    ///   question, which is the one that you are asked:
    ///   who calls this?
    ///
    /// The code buffer, in full:
    ///
    /// code, src/main.rs, lines 1 to 20:
    /// …
    /// ```
    ///
    /// It has 256 KiB at most. Where it would have more:
    ///
    /// 1. The code buffer has the places of its blocks and no text.
    /// 2. Where that is not enough, the notes that are farthest from what is asked go, and it is said how many. Code in the
    ///    notes that is too long has its place before it goes.
    pub fn text(&self) -> String {
        let notes = told("The notes, in full:", in_full(&self.notes));
        let code = told("The code buffer, in full:", in_full(&self.code));
        let whole = together(&notes, &code);
        if whole.len() <= MOST_SEEN {
            return whole;
        }
        let code = told(
            "The code buffer, which is too long to have its text here:",
            self.places_of_the_code(),
        );
        let whole = together(&notes, &code);
        if whole.len() <= MOST_SEEN {
            return whole;
        }
        let room = MOST_SEEN - FOR_THE_HEADINGS - code.len();
        together(&told("The notes:", self.nearest_notes(room)), &code)
    }

    /// The topmost that are half of the whole together. That is thousands of blocks.
    fn places_of_the_code(&self) -> Vec<String> {
        let places: Vec<String> = self.code.iter().filter_map(SeenBlock::its_place).collect();
        let mut room = Room(MOST_SEEN / 2);
        let fitting = places.iter().take_while(|place| room.takes(place)).count();
        let left_out = left_out_text(places.len() - fitting, "block");
        places.into_iter().take(fitting).chain(left_out).collect()
    }

    /// The notes around what is asked, as many as fit into `room` bytes, top first. What is asked in the code stands below all
    /// of them.
    fn nearest_notes(&self, room: usize) -> Vec<String> {
        let mut room = Room(room);
        let nearest = self.nearest_first().into_iter();
        let mut told: Vec<(usize, String)> = nearest
            .map_while(|index| Some((index, self.notes[index].fitting(&mut room)?)))
            .collect();
        told.sort_unstable_by_key(|(index, _)| *index);
        let left_out = left_out_text(self.notes.len() - told.len(), "note");
        let told = told.into_iter().map(|(_, text)| text);
        left_out.into_iter().chain(told).collect()
    }

    /// Of two that are as near, the one above comes first.
    fn nearest_first(&self) -> Vec<usize> {
        let asked = self
            .notes
            .iter()
            .position(|block| block.asked == Asked::Here);
        let middle = asked.unwrap_or(self.notes.len());
        let mut nearest: Vec<usize> = (0..self.notes.len()).collect();
        nearest.sort_by_key(|index| (index.abs_diff(middle), *index));
        nearest
    }
}

/// A block as it is told.
#[derive(Clone, Debug, PartialEq, Eq)]
struct SeenBlock {
    is: &'static str,
    asked: Asked,
    depth: usize,
    /// Where its lines are. `None` for what is no code.
    place: Option<SeenPlace>,
    /// Empty where nobody knows its lines.
    lines: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct SeenPlace {
    file: FilePath,
    /// The first and the last line, or `None` where they are not known now.
    lines: Option<(usize, usize)>,
}

/// Whether a block is the one that the agent is given.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Asked {
    Here,
    Elsewhere,
}

impl SeenBlock {
    fn of(block: &BlockNow, depth: usize, asked: Asked) -> SeenBlock {
        let is = match block.role.as_ref().map(|role| &role.kind) {
            Some(RoleKind::Note) => "note",
            Some(RoleKind::Question(_)) => "question",
            Some(RoleKind::Task(_)) => "task",
            Some(RoleKind::Answer) => "answer",
            Some(RoleKind::Code) | None => "code",
        };
        let place = (is == "code").then(|| SeenPlace {
            file: block.file.clone(),
            lines: (block.state == BlockState::Shown).then_some(block.lines),
        });
        let text = block.text.trim_end();
        let lines = match &place {
            Some(_) => without_the_blanks_they_share(text),
            None => text.lines().map(str::to_string).collect(),
        };
        SeenBlock {
            is,
            asked,
            depth,
            place,
            lines,
        }
    }

    /// What it is, and its text below that.
    fn in_full(&self) -> String {
        if self.lines.is_empty() {
            return self.written(&[self.heading()]);
        }
        let heading = format!("{}:", self.heading());
        self.written(&[&[heading], self.lines.as_slice()].concat())
    }

    /// Where its code is and no text. `None` for what is no code.
    fn its_place(&self) -> Option<String> {
        self.place.as_ref()?;
        Some(self.written(&[self.heading()]))
    }

    /// As much of it as fits into `room`, which is smaller then.
    fn fitting(&self, room: &mut Room) -> Option<String> {
        let in_full = self.in_full();
        if room.takes(&in_full) {
            return Some(in_full);
        }
        self.its_place().filter(|place| room.takes(place))
    }

    /// Such as `code, src/clock.rs, lines 35 to 37`.
    fn heading(&self) -> String {
        let place = self.place.as_ref().map(SeenPlace::text);
        let asked = match (self.asked, self.is) {
            (Asked::Elsewhere, _) => "",
            (Asked::Here, "task") => ", which is the one that you are given",
            (Asked::Here, _) => ", which is the one that you are asked",
        };
        format!("{}{}{asked}", self.is, place.unwrap_or_default())
    }

    /// The `lines` as deep as the block is.
    fn written(&self, lines: &[String]) -> String {
        let blanks = "  ".repeat(self.depth);
        let written = lines.iter().map(|line| match line.as_str() {
            "" => "\n".to_string(),
            line => format!("{blanks}{line}\n"),
        });
        written.collect()
    }
}

impl SeenPlace {
    fn text(&self) -> String {
        let lines = self
            .lines
            .map(|(first, last)| format!(", lines {first} to {last}"));
        format!(", {}{}", self.file, lines.unwrap_or_default())
    }
}

/// How many bytes are left.
struct Room(usize);

impl Room {
    /// Whether `text` and the blank line behind it fit in. They are taken then.
    fn takes(&mut self, text: &str) -> bool {
        let left = self.0.checked_sub(text.len() + 1);
        self.0 = left.unwrap_or(self.0);
        left.is_some()
    }
}

fn in_full(blocks: &[SeenBlock]) -> Vec<String> {
    blocks.iter().map(SeenBlock::in_full).collect()
}

/// The `blocks` below their heading, or nothing where there are none.
fn told(heading: &str, blocks: Vec<String>) -> String {
    if blocks.is_empty() {
        return String::new();
    }
    format!("{heading}\n\n{}", blocks.join("\n"))
}

/// The two lists with what they are, or nothing where both are empty.
fn together(notes: &str, code: &str) -> String {
    let lists = [notes, code].into_iter().filter(|list| !list.is_empty());
    let lists: Vec<&str> = lists.collect();
    if lists.is_empty() {
        return String::new();
    }
    [&[FOR_CONTEXT_ONLY], lists.as_slice()].concat().join("\n")
}

/// Such as `12 notes are left out`, or `None` where none is.
fn left_out_text(count: usize, what: &str) -> Option<String> {
    match count {
        0 => None,
        1 => Some(format!("1 {what} is left out\n")),
        many => Some(format!("{many} {what}s are left out\n")),
    }
}

/// The lines of `text` without the blanks that all of them begin with. A line of blanks alone is an empty one.
fn without_the_blanks_they_share(text: &str) -> Vec<String> {
    let lines = text.lines().filter(|line| !line.trim().is_empty());
    let blanks = lines.map(|line| &line[..line.len() - line.trim_start().len()]);
    let shared = blanks.reduce(start_of_both).unwrap_or_default();
    let without = text.lines().map(|line| match line.trim() {
        "" => String::new(),
        _ => line[shared.len()..].to_string(),
    });
    without.collect()
}

/// What `one` and `other` both begin with.
fn start_of_both<'a>(one: &'a str, other: &str) -> &'a str {
    let both = one.chars().zip(other.chars());
    let same = both.take_while(|(one, other)| one == other);
    &one[..same.map(|(one, _)| one.len_utf8()).sum::<usize>()]
}
