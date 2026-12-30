//! The page that an empty document shows, as plain lines: a drawing with stars, a greeting, and the keys that begin
//! something.

/// The drawing. Each digit is the place of a star in the order in which they are bright: the first three are.
const DRAWING: [&str; 6] = [
    "       5        0",
    "  2         3          7",
    "       /\\",
    "6     /  \\      1",
    "     /____\\          4",
    "    ( o  o )",
];

/// How many of the stars are bright.
const BRIGHT_STARS: u32 = 3;

const GREETING: &str = "the page is blank. begin a spell:";

/// The blanks before the greeting and the keys, which stand to the right below the drawing.
const BESIDE_THE_DRAWING: usize = 9;

/// The blanks between the longest key and the names.
const BEFORE_THE_NAMES: usize = 4;

/// The page as the window shows it. `lines` go on the rows of the window from `first_row` on, counted from 0.
///
/// In a window of 20 rows the 12 lines begin on row 4. A list that takes 12 of the rows leaves the first 4 of them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StartPage {
    pub first_row: usize,
    /// The characters of the widest line of the whole page, also where a list covers that line: 42 with the keys of the
    /// built-in mapping. So the page stays in the middle as it is.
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
    /// The page with `keys`, in the middle of the rows of the window, and without the drawing where these are too few.
    ///
    /// Only the height of the window says where it stands and whether it has the drawing. So a list that opens covers
    /// the end of the page and moves nothing.
    pub(crate) fn of(keys: &[StartKey], room: Room) -> StartPage {
        let with_the_drawing = [drawing(), greeting_and(keys, BESIDE_THE_DRAWING)].concat();
        let lines = if with_the_drawing.len() <= room.height {
            with_the_drawing
        } else {
            greeting_and(keys, 0)
        };
        let first_row = room.height.saturating_sub(lines.len()) / 2;
        let lines_shown = room.shown.saturating_sub(first_row);
        StartPage {
            first_row,
            width: width_of(&lines),
            lines: lines.into_iter().take(lines_shown).collect(),
        }
    }
}

fn drawing() -> Vec<Vec<StartRun>> {
    DRAWING
        .iter()
        .map(|line| line_of_the_drawing(line))
        .collect()
}

/// `  2         3` is two blanks, a bright star, nine blanks and a faint one.
fn line_of_the_drawing(line: &str) -> Vec<StartRun> {
    let is_a_star = |character: char| character.is_ascii_digit();
    let pieces = line.split_inclusive(is_a_star);
    let runs = pieces.flat_map(|piece| {
        let drawn = piece.trim_end_matches(is_a_star);
        let star = piece.chars().next_back().and_then(|last| last.to_digit(10));
        let drawn = (!drawn.is_empty()).then(|| run(drawn, StartPart::Drawing));
        drawn.into_iter().chain(star.map(star_at))
    });
    runs.collect()
}

/// The star that has `place` in the order in which they are bright.
fn star_at(place: u32) -> StartRun {
    if place < BRIGHT_STARS {
        run("*", StartPart::BrightStar)
    } else {
        run(".", StartPart::FaintStar)
    }
}

/// The greeting, an empty line and a line for each of `keys`, all behind `blanks` blanks.
fn greeting_and(keys: &[StartKey], blanks: usize) -> Vec<Vec<StartRun>> {
    let before = " ".repeat(blanks);
    let greeting = vec![run(&format!("{before}{GREETING}"), StartPart::Greeting)];
    let longest = keys.iter().map(|key| key.keys.chars().count()).max();
    let width = longest.unwrap_or(0) + BEFORE_THE_NAMES;
    let line_of = |key: &StartKey| {
        vec![
            run(&format!("{before}{:<width$}", key.keys), StartPart::Key),
            run(key.name, StartPart::Name),
        ]
    };
    let above_the_keys = [greeting, Vec::new()];
    above_the_keys
        .into_iter()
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
