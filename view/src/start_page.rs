//! The page that a document with no block shows, as plain lines: what its pane is for and the keys that begin something, and
//! above them a drawing with stars and a greeting. The pages of the code and of the notes have the same rows, so that they are
//! level side by side.

use crate::buffers::Buffer;

/// The drawing of the code. Each digit is a star, and its place in the order in which they turn bright: 0, 1 and 2 are at
/// first, and then 7, 0 and 1.
const HAT: [&str; 6] = [
    "     5        0     ",
    "  2       3      7  ",
    "         /\\         ",
    " 6      /  \\     1  ",
    "       /____\\   4   ",
    "      ( o  o )      ",
];

/// The drawing of the notes. The order of its stars goes from the top down, so the sparks climb out of the book.
const SPELLBOOK: [&str; 6] = [
    "      1       0     ",
    "    4     2      3  ",
    "       7     5   6  ",
    "   ______  ______   ",
    "  /  ~~  \\/  ~~  \\  ",
    " /_______||_______\\ ",
];

/// The characters of each line of a drawing, with the blanks at its end.
const DRAWING_WIDTH: usize = 20;

/// How many of the stars are bright at a time.
const BRIGHT_STARS: u32 = 3;

/// How many stars there are.
const STARS: u32 = 8;

/// What the page of a buffer says above its keys.
struct Words {
    greeting: &'static str,
    /// What the pane is for.
    purpose: &'static str,
}

fn words_of(buffer: Buffer) -> &'static Words {
    match buffer {
        Buffer::Code => &Words {
            greeting: "welcome to the sorcerer's abode",
            purpose: "code: read and change it here",
        },
        Buffer::Notes => &Words {
            greeting: "open the sorcerer's spellbook",
            purpose: "notes: think here, give agents work",
        },
    }
}

/// Lines of the page that are moved into its middle as one, by the widest of them: the drawing, the greeting, or the keys.
struct Part {
    width: usize,
    lines: Vec<Line>,
}

type Line = Vec<StartRun>;

/// The blanks between the longest key and the names.
const BEFORE_THE_NAMES: usize = 3;

/// The page as the window shows it. `lines` go on the rows of the window from `first_row` on, counted from 0.
///
/// In a window of 20 rows its 16 lines begin on row 2. A list that takes 15 of the rows leaves the first 3 of them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StartPage {
    pub first_row: usize,
    /// The characters of the widest line of the whole page, also where a list covers that line: 31 and 35 with the keys of the
    /// built-in mapping, and never more than the 40 of the narrowest of two panes. So the page stays in the middle as it is.
    pub width: usize,
    pub lines: Vec<Vec<StartRun>>,
}

/// A stretch of one line of the page, with the blanks before it or behind it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StartRun {
    pub text: String,
    pub is: StartPart,
}

/// What a stretch of the page is, for the window to color it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartPart {
    Drawing,
    /// A `.` of the sky.
    FaintStar,
    /// A `*` of the sky.
    BrightStar,
    Greeting,
    /// What the pane is for.
    Purpose,
    /// The same in a pane that does not have the keys.
    PurposeAside,
    /// `space a`, or `:find_definition` where no key has the action.
    Key,
    /// What the key does.
    Name,
}

/// One line of the keys: `space a` and `find a definition`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct StartKey {
    pub(crate) keys: String,
    pub(crate) name: &'static str,
}

/// The rows that the page can have: `height` is those of the window, and `shown` those that no list has taken.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Room {
    pub(crate) height: usize,
    pub(crate) shown: usize,
}

impl StartPage {
    /// The page of `buffer` with `keys`, in the middle of the rows of the window. It has the drawing of its buffer, unless the
    /// rows are too few. Each part of it is in the middle of the page.
    ///
    /// Only the height of the window says where it stands and whether it has the drawing. So a list that opens covers
    /// the end of the page and moves nothing. `step` says how often the stars have moved on: with each step one turns
    /// bright and one faint, and after 8 all is as it was.
    pub(crate) fn of(buffer: Buffer, keys: &[StartKey], room: Room, step: u32) -> StartPage {
        let said = what_is_said(words_of(buffer), keys);
        let rows_said: usize = said.iter().map(|part| part.lines.len()).sum();
        let drawing = [drawing_of(buffer, step), Part::empty_line()];
        let rows_drawn: usize = drawing.iter().map(|part| part.lines.len()).sum();
        let has_room = rows_drawn + rows_said <= room.height;
        let drawing = drawing.into_iter().filter(|_| has_room);
        let parts: Vec<Part> = drawing.chain(said).collect();
        let width = parts.iter().map(|part| part.width).max().unwrap_or(0);
        let lines: Vec<Line> = parts
            .into_iter()
            .flat_map(|part| part.in_the_middle_of(width))
            .collect();
        let first_row = room.height.saturating_sub(lines.len()) / 2;
        let lines_shown = room.shown.saturating_sub(first_row);
        StartPage {
            first_row,
            width,
            lines: lines.into_iter().take(lines_shown).collect(),
        }
    }

    /// Whether a star is among the lines that are shown.
    pub(crate) fn has_stars(&self) -> bool {
        let is_a_star =
            |run: &StartRun| matches!(run.is, StartPart::FaintStar | StartPart::BrightStar);
        self.lines.iter().flatten().any(is_a_star)
    }

    /// The same page in a pane that does not have the keys: what it is for stands back.
    pub(crate) fn without_the_keys(mut self) -> StartPage {
        for run in self.lines.iter_mut().flatten() {
            if run.is == StartPart::Purpose {
                run.is = StartPart::PurposeAside;
            }
        }
        self
    }
}

fn drawing_of(buffer: Buffer, step: u32) -> Part {
    let drawing = match buffer {
        Buffer::Code => &HAT,
        Buffer::Notes => &SPELLBOOK,
    };
    let lines = drawing.iter().map(|line| line_of_the_drawing(line, step));
    Part {
        width: DRAWING_WIDTH,
        lines: lines.collect(),
    }
}

/// At step 0 `  2         3` is two blanks, a bright star, nine blanks and a faint one.
fn line_of_the_drawing(line: &str, step: u32) -> Line {
    let is_a_star = |character: char| character.is_ascii_digit();
    let pieces = line.trim_end().split_inclusive(is_a_star);
    let runs = pieces.flat_map(|piece| {
        let drawn = piece.trim_end_matches(is_a_star);
        let place = piece.chars().next_back().and_then(|last| last.to_digit(10));
        let drawn = (!drawn.is_empty()).then(|| run(drawn, StartPart::Drawing));
        let star = place.map(|place| star_at(place, step));
        drawn.into_iter().chain(star)
    });
    runs.collect()
}

/// The star that is at `place` in the order in which they turn bright. At step 0 those at 0, 1 and 2 are bright, and at
/// step 1 those at 7, 0 and 1.
fn star_at(place: u32, step: u32) -> StartRun {
    if (place + step % STARS) % STARS < BRIGHT_STARS {
        run("*", StartPart::BrightStar)
    } else {
        run(".", StartPart::FaintStar)
    }
}

/// What `words` has to say, an empty line and a line for each of `keys`.
fn what_is_said(words: &Words, keys: &[StartKey]) -> Vec<Part> {
    vec![
        Part::of(vec![vec![run(words.greeting, StartPart::Greeting)]]),
        Part::of(vec![vec![run(words.purpose, StartPart::Purpose)]]),
        Part::empty_line(),
        Part::of(lines_of_the_keys(keys)),
    ]
}

/// A line for each of `keys`, with the names below each other.
fn lines_of_the_keys(keys: &[StartKey]) -> Vec<Line> {
    let longest = keys.iter().map(|key| key.keys.chars().count()).max();
    let width = longest.unwrap_or(0) + BEFORE_THE_NAMES;
    let line_of = |key: &StartKey| {
        vec![
            run(&format!("{:<width$}", key.keys), StartPart::Key),
            run(key.name, StartPart::Name),
        ]
    };
    keys.iter().map(line_of).collect()
}

impl Part {
    fn of(lines: Vec<Line>) -> Part {
        let width = width_of(&lines);
        Part { width, lines }
    }

    fn empty_line() -> Part {
        Part::of(vec![Vec::new()])
    }

    /// Its lines on a page of `width` characters: 20 on one of 31 have 5 blanks before them.
    fn in_the_middle_of(self, width: usize) -> impl Iterator<Item = Line> {
        let before = " ".repeat(width.saturating_sub(self.width) / 2);
        self.lines.into_iter().map(move |mut line| {
            if let Some(first) = line.first_mut() {
                first.text.insert_str(0, &before);
            }
            line
        })
    }
}

/// The characters of the widest of `lines`.
fn width_of(lines: &[Line]) -> usize {
    let widths = lines.iter().map(|line| {
        let characters = line.iter().map(|run| run.text.chars().count());
        characters.sum()
    });
    widths.max().unwrap_or(0)
}

fn run(text: &str, is: StartPart) -> StartRun {
    StartRun {
        text: text.to_string(),
        is,
    }
}
