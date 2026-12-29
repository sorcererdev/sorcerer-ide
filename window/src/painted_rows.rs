#![cfg(target_os = "macos")]
//! What each row of the window says and in which colours: the text, the list of keys on the last
//! rows above the status row, the list to add from in the same place, and the status row.

use std::ops::Range;

use gpui::Hsla;
use sorcerer_ide_view::frame::{Choice, ChoiceIs, Frame, KeyLine, Row};

use crate::theme::{CodeStyle, Palette};
use sorcerer_ide_view::keys::key_list::KEY_LIST_ROWS;

/// Which rows of the window hold what, counted from 0 at the top.
///
/// In a window of 20 rows the text is on rows 0 to 18 and the status row is row 19. With the list
/// of keys open the text is on rows 0 to 6 and the list on rows 7 to 18.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Places {
    /// The rows that show the text. A short document leaves rows empty below them.
    pub(crate) text: Range<usize>,
    /// The rows of the list of keys: none while it is closed.
    pub(crate) keys: Range<usize>,
    /// The rows of the list to add from, just above the status row: none while it is closed. The two lists are
    /// never open at once.
    pub(crate) choices: Range<usize>,
    /// `None` in a window less than one row high.
    pub(crate) status: Option<usize>,
}

impl Places {
    /// The places for `frame` where `rows` rows fit. The view has left free the rows of the open list. In a
    /// window too small for them a list has all the rows above the status row, and the text none.
    pub(crate) fn of(frame: &Frame, rows: usize) -> Places {
        let status = rows.checked_sub(1);
        let above_the_status = status.unwrap_or(0);
        let of_keys = frame.keys.as_ref().map_or(0, Vec::len).min(KEY_LIST_ROWS);
        let of_choices = frame.choices.as_ref().map_or(0, |list| list.rows.len());
        let first_of_the_choices = above_the_status.saturating_sub(of_choices);
        let first_of_the_keys = first_of_the_choices.saturating_sub(of_keys);
        Places {
            text: 0..frame.rows.len().min(first_of_the_keys),
            keys: first_of_the_keys..first_of_the_choices,
            choices: first_of_the_choices..above_the_status,
            status,
        }
    }

    /// The number of rows above the open list, or above the status row: those the text can be on.
    pub(crate) fn rows_for_the_text(&self) -> usize {
        self.keys.start
    }
}

/// A stretch of one painted row, and the colour it was painted in.
#[derive(Clone, Debug, PartialEq)]
pub struct PaintedRun {
    pub text: String,
    pub colour: Hsla,
    /// The colour behind the text, or `None` where the row's own background shows.
    pub behind: Option<Hsla>,
}

/// The runs of one row, and the row they go on.
pub(crate) struct PlacedRow {
    pub(crate) row: usize,
    pub(crate) runs: Vec<PaintedRun>,
}

/// The rows to paint in `palette`'s colours, top first: the text from row 0 on, then the list of
/// keys or the list to add from, then the status row.
pub(crate) fn placed_rows(frame: &Frame, palette: &Palette, places: &Places) -> Vec<PlacedRow> {
    let text = frame.rows.iter().map(|row| text_row(row, palette));
    let listed = frame.keys.as_deref().unwrap_or_default();
    let keys = key_rows(listed, places.keys.len(), palette);
    let to_add_from = frame.choices.as_ref().map_or(&[][..], |list| &list.rows);
    let choices = choice_rows(to_add_from, places.choices.len(), palette);
    let text = places.text.clone().zip(text);
    let keys = places.keys.clone().zip(keys);
    let choices = places.choices.clone().zip(choices);
    let status = places.status.map(|row| (row, status_row(frame, palette)));
    text.chain(keys)
        .chain(choices)
        .chain(status)
        .map(|(row, runs)| PlacedRow { row, runs })
        .collect()
}

fn text_row(row: &Row, palette: &Palette) -> Vec<PaintedRun> {
    match row {
        Row::Header { text } => vec![run(text, palette.header)],
        Row::Line { runs, .. } => runs
            .iter()
            .map(|shown| code_run(&shown.text, palette.style(shown.colour)))
            .collect(),
    }
}

fn code_run(text: &str, style: CodeStyle) -> PaintedRun {
    PaintedRun {
        text: text.to_string(),
        colour: style.letters,
        behind: style.behind,
    }
}

/// The list of keys in `rows` rows. When they are too few for it, the last says how many keys are
/// left out: 50 keys in 12 rows are the first 11 and `… and 39 more`.
fn key_rows(keys: &[KeyLine], rows: usize, palette: &Palette) -> Vec<Vec<PaintedRun>> {
    if keys.len() <= rows {
        return aligned(keys, palette);
    }
    let (shown, left_out) = keys.split_at(rows.saturating_sub(1));
    let more = format!("… and {} more", left_out.len());
    let mut lines = aligned(shown, palette);
    lines.push(vec![run(&more, palette.status)]);
    lines
}

/// A row for each of `keys`, with the actions below one another and the sentences too:
/// `w    move next_word_start  Moves each cursor to the target.`
fn aligned(keys: &[KeyLine], palette: &Palette) -> Vec<Vec<PaintedRun>> {
    let keys_width = widest(keys.iter().map(|line| line.keys.as_str()));
    let actions_width = widest(keys.iter().map(|line| line.actions.as_str()));
    keys.iter()
        .map(|line| {
            vec![
                run(&format!("{:<keys_width$}  ", line.keys), palette.key_name),
                run(
                    &format!("{:<actions_width$}  ", line.actions),
                    palette.code.plain.letters,
                ),
                run(&line.sentence, palette.status),
            ]
        })
        .collect()
}

/// The list to add from in `rows` rows, a row for each of `choices`. When they are too few for them, those
/// painted end at the chosen one or later, so that it is always seen: of 10 rows with the sixth chosen, 4 rows
/// hold the third to the sixth. With none chosen they are the first.
fn choice_rows(choices: &[Choice], rows: usize, palette: &Palette) -> Vec<Vec<PaintedRun>> {
    let chosen = choices
        .iter()
        .position(|choice| choice.is == ChoiceIs::Chosen);
    let first = (chosen.unwrap_or(0) + 1).saturating_sub(rows);
    let shown = choices.iter().skip(first).take(rows);
    shown
        .map(|choice| vec![choice_run(choice, palette)])
        .collect()
}

/// `> src/main.rs` for the chosen row, in the colour of a key's name, and two spaces before any other: plain,
/// or in the status row's colour when it is not to be chosen.
fn choice_run(choice: &Choice, palette: &Palette) -> PaintedRun {
    let (mark, colour) = match choice.is {
        ChoiceIs::Chosen => ("> ", palette.key_name),
        ChoiceIs::ToChoose => ("  ", palette.code.plain.letters),
        ChoiceIs::NotToBeChosen => ("  ", palette.status),
    };
    run(&format!("{mark}{}", choice.text), colour)
}

/// The number of characters in the longest of `texts`.
fn widest<'a>(texts: impl Iterator<Item = &'a str>) -> usize {
    texts.map(|text| text.chars().count()).max().unwrap_or(0)
}

/// The prompt while it is open, such as `:q`, and else the status. With the list to add from open the line
/// is after its label, as in `add: fix`.
fn status_row(frame: &Frame, palette: &Palette) -> Vec<PaintedRun> {
    match &frame.prompt {
        Some(line) => {
            let choices = frame.choices.as_ref();
            let before = choices.map_or(":", |choices| choices.label.as_str());
            vec![run(&format!("{before}{line}"), palette.code.plain.letters)]
        }
        None => vec![run(&frame.status, palette.status)],
    }
}

/// `text` in `colour`, on whatever is behind the row.
fn run(text: &str, colour: Hsla) -> PaintedRun {
    PaintedRun {
        text: text.to_string(),
        colour,
        behind: None,
    }
}
