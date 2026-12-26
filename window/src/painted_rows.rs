#![cfg(target_os = "macos")]
//! What each row of the window says and in which colours: the text, the list of keys on the last
//! rows above the status row, and the status row.

use std::ops::Range;

use gpui::Hsla;
use sorcerer_ide_view::colour::colours::Colour;
use sorcerer_ide_view::frame::{Frame, KeyLine, Row};

use crate::theme::Theme;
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
    /// `None` in a window less than one row high.
    pub(crate) status: Option<usize>,
}

impl Places {
    /// The places for `frame` where `rows` rows fit. The view has left free the rows of the list.
    pub(crate) fn of(frame: &Frame, rows: usize) -> Places {
        let status = rows.checked_sub(1);
        let above_the_status = status.unwrap_or(0);
        let listed = frame.keys.as_ref().map_or(0, Vec::len).min(KEY_LIST_ROWS);
        let first_of_the_list = above_the_status.saturating_sub(listed);
        Places {
            text: 0..frame.rows.len().min(first_of_the_list),
            keys: first_of_the_list..above_the_status,
            status,
        }
    }
}

/// A stretch of one painted row, and the colour it was painted in.
#[derive(Clone, Debug, PartialEq)]
pub struct PaintedRun {
    pub text: String,
    pub colour: Hsla,
}

/// The runs of one row, and the row they go on.
pub(crate) struct PlacedRow {
    pub(crate) row: usize,
    pub(crate) runs: Vec<PaintedRun>,
}

/// The rows to paint in `theme`'s colours, top first: the text from row 0 on, then the list of
/// keys, then the status row.
pub(crate) fn placed_rows(frame: &Frame, theme: Theme, places: &Places) -> Vec<PlacedRow> {
    let text = frame.rows.iter().map(|row| text_row(row, theme));
    let listed = frame.keys.as_deref().unwrap_or_default();
    let keys = key_rows(listed, places.keys.len(), theme);
    let text = places.text.clone().zip(text);
    let keys = places.keys.clone().zip(keys);
    let status = places.status.map(|row| (row, status_row(frame, theme)));
    text.chain(keys)
        .chain(status)
        .map(|(row, runs)| PlacedRow { row, runs })
        .collect()
}

fn text_row(row: &Row, theme: Theme) -> Vec<PaintedRun> {
    match row {
        Row::Header { text } => vec![run(text, theme.header())],
        Row::Line { runs, .. } => runs
            .iter()
            .map(|shown| run(&shown.text, theme.colour(shown.colour)))
            .collect(),
    }
}

/// The list of keys in `rows` rows. When they are too few for it, the last says how many keys are
/// left out: 50 keys in 12 rows are the first 11 and `… and 39 more`.
fn key_rows(keys: &[KeyLine], rows: usize, theme: Theme) -> Vec<Vec<PaintedRun>> {
    if keys.len() <= rows {
        return aligned(keys, theme);
    }
    let (shown, left_out) = keys.split_at(rows.saturating_sub(1));
    let more = format!("… and {} more", left_out.len());
    let mut lines = aligned(shown, theme);
    lines.push(vec![run(&more, theme.status())]);
    lines
}

/// A row for each of `keys`, with the actions below one another and the sentences too:
/// `w    move next_word_start  Moves each cursor to the target.`
fn aligned(keys: &[KeyLine], theme: Theme) -> Vec<Vec<PaintedRun>> {
    let keys_width = widest(keys.iter().map(|line| line.keys.as_str()));
    let actions_width = widest(keys.iter().map(|line| line.actions.as_str()));
    keys.iter()
        .map(|line| {
            vec![
                run(&format!("{:<keys_width$}  ", line.keys), theme.key_name()),
                run(
                    &format!("{:<actions_width$}  ", line.actions),
                    theme.colour(Colour::Plain),
                ),
                run(&line.sentence, theme.status()),
            ]
        })
        .collect()
}

/// The number of characters in the longest of `texts`.
fn widest<'a>(texts: impl Iterator<Item = &'a str>) -> usize {
    texts.map(|text| text.chars().count()).max().unwrap_or(0)
}

/// The prompt while it is open, such as `:q`, and else the status.
fn status_row(frame: &Frame, theme: Theme) -> Vec<PaintedRun> {
    match &frame.prompt {
        Some(line) => vec![run(&format!(":{line}"), theme.colour(Colour::Plain))],
        None => vec![run(&frame.status, theme.status())],
    }
}

fn run(text: &str, colour: Hsla) -> PaintedRun {
    PaintedRun {
        text: text.to_string(),
        colour,
    }
}
