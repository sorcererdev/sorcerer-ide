#![cfg(target_os = "macos")]
//! What each row of the window says and in which colors: the text or the panel over it, the list of keys on the last
//! rows above the status row, the list to add from in the same place, and the status row. An empty document has its start
//! page where the text would be.

use std::iter;
use std::ops::Range;

use gpui::{Bounds, Hsla, Pixels, point, px, size};
use sorcerer_ide_view::frame::{
    Choice, ChoiceIs, Frame, KeyHint, PanelRow, PanelRowIs, Row, SideRow, SideRowIs,
};
use sorcerer_ide_view::star::{STAR, Star};

use crate::moving::CursorIsOn;
use crate::shaped_rows::LINE_HEIGHT;
use crate::start_page::{color_of, color_of_a_star};
use crate::theme::{CodeStyle, Palette};

/// Which rows of the window hold what, counted from 0 at the top.
///
/// In a window of 20 rows the text is on rows 0 to 18 and the status row is row 19. With the list
/// of keys opened by hand the text is on rows 0 to 2 and the list on rows 3 to 18.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Places {
    /// The rows that show the text, or the panel over it with its title. A short one leaves rows empty below them.
    pub(crate) text: Range<usize>,
    /// The rows of the start page of an empty document, which has no text: rows 3 to 14 of 20. Else there are none.
    pub(crate) start_page: Range<usize>,
    /// The rows of the list of keys: none while it is closed.
    pub(crate) keys: Range<usize>,
    /// The rows of the list that the prompt's line narrows, to add from or of the document's lines, just above
    /// the status row: none while it is closed. It and the list of keys are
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
        let of_keys = frame.key_rows;
        let of_choices = frame.choices.as_ref().map_or(0, |list| list.rows.len());
        let of_the_panel = frame.panel.as_ref().map(|panel| 1 + panel.rows.len());
        let of_the_text = of_the_panel.unwrap_or(frame.rows.len());
        let first_of_the_choices = above_the_status.saturating_sub(of_choices);
        let first_of_the_keys = first_of_the_choices.saturating_sub(of_keys);
        let start_page = frame.start_page.as_ref().map_or(0..0, |page| {
            page.first_row..(page.first_row + page.lines.len()).min(first_of_the_keys)
        });
        Places {
            text: 0..of_the_text.min(first_of_the_keys),
            start_page,
            keys: first_of_the_keys..first_of_the_choices,
            choices: first_of_the_choices..above_the_status,
            status,
        }
    }

    /// The number of rows above the open list, or above the status row: those the text can be on.
    pub(crate) fn rows_for_the_text(&self) -> usize {
        self.keys.start
    }

    /// What a cursor on row `row` is on.
    pub(crate) fn what_is_on(&self, row: usize) -> CursorIsOn {
        match self.status == Some(row) {
            true => CursorIsOn::TheStatusRow,
            false => CursorIsOn::TheText,
        }
    }

    /// The part of an element at `bounds` that the text slides in: the rows for it, below the first one.
    pub(crate) fn where_the_text_slides(&self, bounds: Bounds<Pixels>) -> Bounds<Pixels> {
        let top = bounds.origin + point(px(0.), LINE_HEIGHT);
        let rows = self.rows_for_the_text().saturating_sub(1);
        Bounds::new(top, size(bounds.size.width, LINE_HEIGHT * rows as f32))
    }
}

/// A stretch of one painted row, and the color it was painted in.
#[derive(Clone, Debug, PartialEq)]
pub struct PaintedRun {
    pub text: String,
    pub color: Hsla,
    /// The color behind the text, or `None` where the row's own background shows.
    pub behind: Option<Hsla>,
}

/// The runs of one row, and the row they go on.
pub(crate) struct PlacedRow {
    pub(crate) row: usize,
    pub(crate) runs: Vec<PaintedRun>,
}

/// The rows to paint in `palette`'s colors, top first: the text from row 0 on, then the list of
/// keys or the list to add from, then the status row. The start page has its rows where the text would be.
pub(crate) fn placed_rows(frame: &Frame, palette: &Palette, places: &Places) -> Vec<PlacedRow> {
    let text = rows_of_the_text(frame, palette);
    let start_page = rows_of_the_start_page(frame, palette);
    let listed = frame.keys.as_deref().unwrap_or_default();
    let keys = key_rows(listed, places.keys.len(), palette);
    let to_add_from = frame.choices.as_ref().map_or(&[][..], |list| &list.rows);
    let of_a_star = color_of_a_star(frame.stars_are, palette);
    let choices = choice_rows(to_add_from, places.choices.len(), palette, of_a_star);
    let text = places.text.clone().zip(text);
    let start_page = places.start_page.clone().zip(start_page);
    let keys = places.keys.clone().zip(keys);
    let choices = places.choices.clone().zip(choices);
    let status = places.status.map(|row| (row, status_row(frame, palette)));
    text.chain(start_page)
        .chain(keys)
        .chain(choices)
        .chain(status)
        .map(|(row, runs)| PlacedRow { row, runs })
        .collect()
}

/// The lines of the start page, while the frame has it. An empty document has no other rows.
fn rows_of_the_start_page(frame: &Frame, palette: &Palette) -> Vec<Vec<PaintedRun>> {
    let lines = frame.start_page.iter().flat_map(|page| &page.lines);
    lines
        .map(|line| {
            let runs = line.iter();
            runs.map(|part| run(&part.text, color_of(part.is, palette)))
                .collect()
        })
        .collect()
}

/// The rows of the document, or those of the panel that is open over it, its title first.
fn rows_of_the_text(frame: &Frame, palette: &Palette) -> Vec<Vec<PaintedRun>> {
    let of_a_star = color_of_a_star(frame.stars_are, palette);
    match &frame.panel {
        Some(panel) => {
            let title = runs_with_a_star(&panel.title, palette.header, panel.title_star, of_a_star);
            let rows = panel.rows.iter();
            let rows = rows.map(|row| panel_runs(row, palette, of_a_star));
            iter::once(title).chain(rows).collect()
        }
        None => frame
            .rows
            .iter()
            .map(|row| text_row(row, palette, of_a_star))
            .collect(),
    }
}

/// What is there now is plain. What is not there any more, a line taken out or a change that is out of date, has the
/// color of the status row.
fn panel_runs(row: &PanelRow, palette: &Palette, of_a_star: Hsla) -> Vec<PaintedRun> {
    let color = match row.is {
        PanelRowIs::Header => palette.header,
        PanelRowIs::Change | PanelRowIs::NewLine | PanelRowIs::SameLine | PanelRowIs::OfATask => {
            palette.code.plain.letters
        }
        PanelRowIs::ChangedSince | PanelRowIs::OldLine => palette.status,
    };
    runs_with_a_star(&row.text, color, row.star, of_a_star)
}

fn text_row(row: &Row, palette: &Palette, of_a_star: Hsla) -> Vec<PaintedRun> {
    match row {
        Row::Gap => Vec::new(),
        Row::Doing { text, .. } => vec![run(text, palette.status)],
        Row::Header {
            text,
            brought,
            star,
            at_work,
            ..
        } => {
            let clock = at_work
                .as_ref()
                .and_then(|at_work| at_work.clock.as_deref());
            let color = match at_work {
                Some(_) => palette.at_work(),
                None => palette.header,
            };
            let text = runs_with_a_star(text, color, *star, of_a_star);
            header_runs(text, brought.as_deref(), clock, color)
        }
        Row::Line { runs, .. } => runs
            .iter()
            .map(|shown| code_run(&shown.text, palette.style(shown.color)))
            .collect(),
    }
}

/// The header's `text`, and two blanks behind it which agent `brought` the block and why. All have the one `color` that is
/// easy to read on the band.
/// The view has cut that to the columns that are left. Behind the header of what an agent works at is its `clock`, with the
/// blanks before it.
fn header_runs(
    text: Vec<PaintedRun>,
    brought: Option<&str>,
    clock: Option<&str>,
    color: Hsla,
) -> Vec<PaintedRun> {
    let brought = brought.map(|brought| run(&format!("  {brought}"), color));
    let clock = clock.map(|clock| run(clock, color));
    text.into_iter().chain(brought).chain(clock).collect()
}

/// The rows of the tree beside the text, those that there is room for above an open list. There are none while it is
/// closed.
pub(crate) fn rows_of_the_side(
    frame: &Frame,
    palette: &Palette,
    places: &Places,
) -> Vec<PaintedRun> {
    let rows = frame.side.iter().flat_map(|side| &side.rows);
    rows.take(places.rows_for_the_text())
        .map(|row| run(&row.text, side_color(row, palette)))
        .collect()
}

/// The marks of those rows, each with the row that it is on.
pub(crate) fn marks_of_the_side(
    frame: &Frame,
    palette: &Palette,
    places: &Places,
) -> Vec<(usize, PaintedRun)> {
    let rows = frame.side.iter().flat_map(|side| &side.rows);
    let shown = rows.take(places.rows_for_the_text()).enumerate();
    let mark_of = |(number, row): (usize, &SideRow)| {
        let mark = row.mark?.to_string();
        Some((number, run(&mark, side_color(row, palette))))
    };
    shown.filter_map(mark_of).collect()
}

fn side_color(row: &SideRow, palette: &Palette) -> Hsla {
    match row.is {
        SideRowIs::Plain => palette.header,
        SideRowIs::StandsBack => palette.status,
    }
}

fn code_run(text: &str, style: CodeStyle) -> PaintedRun {
    PaintedRun {
        text: text.to_string(),
        color: style.letters,
        behind: style.behind,
    }
}

/// The list of keys in `rows` rows. When they are too few for it, the last says how many keys are
/// left out: 50 keys in 12 rows are the first 11 and `… and 39 more`.
fn key_rows(keys: &[KeyHint], rows: usize, palette: &Palette) -> Vec<Vec<PaintedRun>> {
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
fn aligned(keys: &[KeyHint], palette: &Palette) -> Vec<Vec<PaintedRun>> {
    let keys_width = widest(keys.iter().map(|line| line.keys.as_str()));
    let labels_width = widest(keys.iter().map(KeyHint::label));
    keys.iter()
        .map(|line| {
            vec![
                run(&format!("{:<keys_width$}  ", line.keys), palette.key_name),
                run(
                    &format!("{:<labels_width$}  ", line.label()),
                    palette.code.plain.letters,
                ),
                run(&line.sentence, palette.status),
            ]
        })
        .collect()
}

/// The list that the prompt's line narrows in `rows` rows, one for each of `choices`. When they are too few, those
/// painted end at the chosen one or later, so that it is always seen: of 10 rows with the sixth chosen, 4 rows
/// hold the third to the sixth. With none chosen they are the first. The row below them that says something of the whole
/// list is painted always: with it, 4 rows hold the fourth to the sixth.
fn choice_rows(
    choices: &[Choice],
    rows: usize,
    palette: &Palette,
    of_a_star: Hsla,
) -> Vec<Vec<PaintedRun>> {
    let is_said = |choice: &Choice| choice.is == ChoiceIs::NotToBeChosen;
    let first_said = choices.iter().position(is_said).unwrap_or(choices.len());
    let (to_choose, said) = choices.split_at(first_said);
    let room = rows.saturating_sub(said.len());
    let chosen = to_choose
        .iter()
        .position(|choice| choice.is == ChoiceIs::Chosen);
    let first = (chosen.unwrap_or(0) + 1).saturating_sub(room);
    let shown = to_choose.iter().skip(first).take(room);
    shown
        .chain(said)
        .take(rows)
        .map(|choice| choice_runs(choice, palette, of_a_star))
        .collect()
}

/// `> src/main.rs` for the chosen row, in the color of a key's name, and two spaces before any other: plain,
/// or in the status row's color when it is not to be chosen or stands back. The letters that were typed are on the color of
/// a match.
fn choice_runs(choice: &Choice, palette: &Palette, of_a_star: Hsla) -> Vec<PaintedRun> {
    let (before, color) = match choice.is {
        ChoiceIs::Chosen => ("> ", palette.key_name),
        ChoiceIs::ToChoose if choice.stands_back => ("  ", palette.status),
        ChoiceIs::ToChoose => ("  ", palette.code.plain.letters),
        ChoiceIs::NotToBeChosen => ("  ", palette.status),
    };
    let mut runs = vec![run(before, color)];
    // Only a row that says something has a star, and nothing was typed for that.
    if choice.star.is_some() {
        let said = runs_with_a_star(&choice.text, color, choice.star, of_a_star);
        runs.extend(said);
        return runs;
    }
    let mut painted = 0;
    for mark in &choice.marks {
        runs.push(run(&choice.text[painted..mark.start], color));
        runs.push(PaintedRun {
            behind: Some(palette.found),
            ..run(&choice.text[mark.clone()], color)
        });
        painted = mark.end;
    }
    runs.push(run(&choice.text[painted..], color));
    runs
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
            let before = choices.map_or(frame.prompt_mark, |choices| choices.label.as_str());
            vec![run(&format!("{before}{line}"), palette.code.plain.letters)]
        }
        None => runs_with_a_star(
            &frame.status,
            palette.status,
            frame.status_star,
            color_of_a_star(frame.stars_are, palette),
        ),
    }
}

/// `text` in `color`, on whatever is behind the row.
fn run(text: &str, color: Hsla) -> PaintedRun {
    PaintedRun {
        text: text.to_string(),
        color,
        behind: None,
    }
}

/// A star that stands in no text.
pub(crate) fn star_run(star: Star, palette: &Palette) -> PaintedRun {
    run(STAR, color_of_a_star(star, palette))
}

/// `text` in `color`, but for the star that stands at the byte `star` of it, which has the color `of_a_star`.
fn runs_with_a_star(
    text: &str,
    color: Hsla,
    star: Option<usize>,
    of_a_star: Hsla,
) -> Vec<PaintedRun> {
    let Some((before, from_the_star)) = star.and_then(|star| text.split_at_checked(star)) else {
        return vec![run(text, color)];
    };
    let behind_it = from_the_star.chars().next().map_or(0, char::len_utf8);
    let (star, behind) = from_the_star.split_at(behind_it);
    let runs = [(before, color), (star, of_a_star), (behind, color)];
    let has_letters = runs.into_iter().filter(|(text, _)| !text.is_empty());
    has_letters.map(|(text, color)| run(text, color)).collect()
}
