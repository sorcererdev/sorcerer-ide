//! The page that a document with no block shows, as plain lines: what its pane is for and the keys that begin something, and
//! in the code a drawing with stars and a greeting above them.

use crate::buffers::Buffer;

/// The drawing. Each digit is a star, and its place in the order in which they turn bright: 0, 1 and 2 are at first.
const DRAWING: [&str; 6] = [
    "       5        0",
    "  2         3          7",
    "       /\\",
    "6     /  \\      1",
    "     /____\\          4",
    "    ( o  o )",
];

/// How many of the stars are bright at a time.
const BRIGHT_STARS: u32 = 3;

/// How many stars there are.
const STARS: u32 = 8;

/// What the page of a buffer says above its keys.
struct Words {
    greeting: Option<&'static str>,
    /// What the pane is for. Each text has a line of its own, as a pane can have no more than 40 columns.
    purpose: &'static [&'static str],
}

fn words_of(buffer: Buffer) -> &'static Words {
    match buffer {
        Buffer::Code => &Words {
            greeting: Some("welcome to the sorcerer's abode"),
            purpose: &["code: read and change it here"],
        },
        Buffer::Notes => &Words {
            greeting: None,
            purpose: &["notes: think here,", "and give work to agents"],
        },
    }
}

/// The blanks before the greeting and the keys, which stand to the right below the drawing.
const BESIDE_THE_DRAWING: usize = 9;

/// The blanks between the longest key and the names.
const BEFORE_THE_NAMES: usize = 3;

/// The page as the window shows it. `lines` go on the rows of the window from `first_row` on, counted from 0.
///
/// In a window of 20 rows the 15 lines of the code's begin on row 2. A list that takes 15 of the rows leaves the first 3 of them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StartPage {
    pub first_row: usize,
    /// The characters of the widest line of the whole page, also where a list covers that line: 40 with the keys of the
    /// built-in mapping, which is what the narrowest of two panes has. So the page stays in the middle as it is.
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
    /// The page of `buffer` with `keys`, in the middle of the rows of the window. That of the code has the drawing, unless the
    /// rows are too few.
    ///
    /// Only the height of the window says where it stands and whether it has the drawing. So a list that opens covers
    /// the end of the page and moves nothing. `step` says how often the stars have moved on: with each step one turns
    /// bright and one faint, and after 8 all is as it was.
    pub(crate) fn of(buffer: Buffer, keys: &[StartKey], room: Room, step: u32) -> StartPage {
        let words = words_of(buffer);
        let with_the_drawing = match buffer {
            Buffer::Code => {
                Some([drawing(step), words_and(words, keys, BESIDE_THE_DRAWING)].concat())
            }
            Buffer::Notes => None,
        };
        let lines = with_the_drawing
            .filter(|lines| lines.len() <= room.height)
            .unwrap_or_else(|| words_and(words, keys, 0));
        let first_row = room.height.saturating_sub(lines.len()) / 2;
        let lines_shown = room.shown.saturating_sub(first_row);
        StartPage {
            first_row,
            width: width_of(&lines),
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

fn drawing(step: u32) -> Vec<Vec<StartRun>> {
    DRAWING
        .iter()
        .map(|line| line_of_the_drawing(line, step))
        .collect()
}

/// At step 0 `  2         3` is two blanks, a bright star, nine blanks and a faint one.
fn line_of_the_drawing(line: &str, step: u32) -> Vec<StartRun> {
    let is_a_star = |character: char| character.is_ascii_digit();
    let pieces = line.split_inclusive(is_a_star);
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

/// What `words` has to say, an empty line and a line for each of `keys`, all behind `blanks` blanks.
fn words_and(words: &Words, keys: &[StartKey], blanks: usize) -> Vec<Vec<StartRun>> {
    let before = " ".repeat(blanks);
    let alone_on_a_line = |text: &str, is| vec![run(&format!("{before}{text}"), is)];
    let greeting = words.greeting.iter();
    let greeting = greeting.map(|text| alone_on_a_line(text, StartPart::Greeting));
    let purpose = words.purpose.iter();
    let purpose = purpose.map(|text| alone_on_a_line(text, StartPart::Purpose));
    let longest = keys.iter().map(|key| key.keys.chars().count()).max();
    let width = longest.unwrap_or(0) + BEFORE_THE_NAMES;
    let line_of = |key: &StartKey| {
        vec![
            run(&format!("{before}{:<width$}", key.keys), StartPart::Key),
            run(key.name, StartPart::Name),
        ]
    };
    greeting
        .chain(purpose)
        .chain([Vec::new()])
        .chain(keys.iter().map(line_of))
        .collect()
}

/// The characters of the widest of `lines`.
fn width_of(lines: &[Vec<StartRun>]) -> usize {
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
