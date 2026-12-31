//! The text of an old version as it is put in a file of now: with the line ends of that file, and as few edits as there
//! are places where it is another.

use std::borrow::Cow;
use std::ops::Range;

use crate::kernel::diff::lines_replaced;

/// `old`, which was a definition once, as it goes in place of `replaced` in `text`.
///
/// It gets the line ends that the rest of the file has: a file that was given `\r\n` since does not end up with both. Where
/// the rest has none or both kinds, and where the whole file comes back, the old ones stay. The indentation stays as it was.
///
/// Where the definition ends with a line end now, as a section of Markdown does, it does so again: the last section of a
/// file may have had none, and what stands below it now is not to be joined to it.
pub fn fitted(old: &str, text: &str, replaced: &Range<usize>) -> String {
    let around = [&text[..replaced.start], &text[replaced.end..]];
    let line_end = the_one_line_end(&around);
    let fitted = match line_end {
        Some(line_end) => with_line_ends(old, line_end),
        None => Cow::Borrowed(old),
    };
    let ends_a_line_now = text[replaced.clone()].ends_with('\n') && replaced.end < text.len();
    if ends_a_line_now && !fitted.ends_with('\n') {
        format!("{fitted}{}", line_end.unwrap_or("\n"))
    } else {
        fitted.into_owned()
    }
}

/// The edits that make `new` of the definition at `replaced` in `text`, down the file, each with its bytes there. A line
/// that is the same is in none, so the blocks in it stay as they are.
///
/// A text that is put at the very edge of a block, in place of no bytes, is in no block. So lines that only come at the
/// beginning or the end of the definition are given with the character beside them.
pub fn edits_that_make(
    new: &str,
    text: &str,
    replaced: &Range<usize>,
) -> Vec<(Range<usize>, String)> {
    let now = &text[replaced.clone()];
    if now.chars().nth(1).is_none() {
        let is_another = now != new;
        return is_another
            .then(|| (replaced.clone(), new.to_string()))
            .into_iter()
            .collect();
    }
    let edits = lines_replaced(now, new).into_iter();
    let edits = edits.map(|(bytes, lines)| over_a_character_at_the_edge(bytes, lines, now));
    let in_the_file =
        |bytes: Range<usize>| replaced.start + bytes.start..replaced.start + bytes.end;
    edits
        .map(|(bytes, lines)| (in_the_file(bytes), lines))
        .collect()
}

fn over_a_character_at_the_edge(
    bytes: Range<usize>,
    lines: String,
    now: &str,
) -> (Range<usize>, String) {
    let first = now.chars().next().filter(|_| bytes == (0..0));
    let last = now.chars().next_back();
    let last = last.filter(|_| bytes == (now.len()..now.len()));
    match (first, last) {
        (Some(first), _) => (0..first.len_utf8(), format!("{lines}{first}")),
        (None, Some(last)) => (
            now.len() - last.len_utf8()..now.len(),
            format!("{last}{lines}"),
        ),
        (None, None) => (bytes, lines),
    }
}

/// The line end of all lines of `texts`. `None` where there is none, or where some have the one and some the other.
fn the_one_line_end(texts: &[&str]) -> Option<&'static str> {
    let lines = texts.iter().flat_map(|text| text.split_inclusive('\n'));
    let mut ended = lines.filter(|line| line.ends_with('\n'));
    let has_a_return = ended.next()?.ends_with("\r\n");
    let all_do_the_same = ended.all(|line| line.ends_with("\r\n") == has_a_return);
    all_do_the_same.then_some(if has_a_return { "\r\n" } else { "\n" })
}

fn with_line_ends<'a>(text: &'a str, line_end: &str) -> Cow<'a, str> {
    if the_one_line_end(&[text]).is_none_or(|own| own == line_end) {
        return Cow::Borrowed(text);
    }
    Cow::Owned(text.replace("\r\n", "\n").replace('\n', line_end))
}
