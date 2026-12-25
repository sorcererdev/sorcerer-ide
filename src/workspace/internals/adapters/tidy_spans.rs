//! The tidying of what the grammars of TOML, YAML, Markdown and JSON give, so that the domain's
//! rules about lines hold for them as they do for Rust: no node says nothing of its own, a comment
//! stands beside what it is written beside, and a node ends at its text.
//!
//! White space is that of ASCII: a space, a tab, `\r`, `\n` and a form feed. A no-break space is not
//! white space in any of the four languages: in YAML and Markdown it is text. Only `\n` ends a line
//! here, so in a file whose lines end with `\r` alone a comment stays where the grammar has it.
//!
//! The spans are the named nodes in pre-order, so a node is followed by the nodes inside it, and
//! the first is the grammar's root. The root is never changed.

use std::collections::HashMap;
use std::ops::Range;

use super::language::Language;

/// The kind of a node and the bytes it covers.
pub type Span = (String, Range<usize>);

/// The spans of a `text` that parsed cleanly as `language`, tidied. Those of Rust need nothing.
pub fn tidied(language: Language, text: &str, spans: Vec<Span>) -> Vec<Span> {
    match language {
        Language::Rust => spans,
        Language::Json => ended_at_their_text(text, spans),
        Language::Toml => {
            let spans = with_comments_beside_the_table_below(text, spans);
            ended_at_their_text(text, spans)
        }
        Language::Yaml => {
            let spans = without_kinds(&YAML_WRAPPERS, spans);
            let spans = with_comments_out_of_deeper_blocks(text, spans);
            let spans = with_comments_in_the_place_of_a_value(text, spans);
            let spans = with_comments_in_the_block_below(text, spans);
            ended_at_their_text(text, spans)
        }
        Language::Markdown => {
            let line_starts = LineStartsInBlocks::of(text, &spans);
            let spans = without_kinds(&MARKDOWN_WRAPPERS, spans);
            let end_at_text = |range: &Range<usize>| line_starts.end_before_them(text, range);
            ended_at(end_at_text, spans)
        }
    }
}

/// The word `a` is a `flow_node`, a `plain_scalar` and a `string_scalar`, all over the same byte.
const YAML_WRAPPERS: [&str; 3] = ["block_node", "flow_node", "plain_scalar"];

const MARKDOWN_WRAPPERS: [&str; 2] = ["inline", BLOCK_CONTINUATION];

/// The indent or the `>` at the start of a line inside a Markdown block.
const BLOCK_CONTINUATION: &str = "block_continuation";

/// The spans but for those of `kinds`. What was inside one is then in the node around it.
fn without_kinds(kinds: &[&str], spans: Vec<Span>) -> Vec<Span> {
    spans
        .into_iter()
        .filter(|(kind, _)| !kinds.contains(&kind.as_str()))
        .collect()
}

// --- where a node ends ---

/// The spans, each but the root ended at its last character that is not white space. In
/// `[a]\nx = 1\n\n[b]\n` the grammar ends the first table at the `[` of the second, and here it ends
/// at the `1`.
fn ended_at_their_text(text: &str, spans: Vec<Span>) -> Vec<Span> {
    ended_at(|range| end_of_text(text, range), spans)
}

/// The spans, each but the root ended where `end_of` says, and without those that have nothing
/// left.
fn ended_at(end_of: impl Fn(&Range<usize>) -> usize, spans: Vec<Span>) -> Vec<Span> {
    let mut spans = spans.into_iter();
    let root = spans.next();
    let inner = spans
        .map(|(kind, range)| (kind, range.start..end_of(&range)))
        .filter(|(_, range)| !range.is_empty());
    root.into_iter().chain(inner).collect()
}

fn end_of_text(text: &str, range: &Range<usize>) -> usize {
    range.start + text[range.clone()].trim_ascii_end().len()
}

/// The `block_continuation` nodes of a Markdown text that are not white space alone: the start of
/// each, by the end of its text. In `> q1\n>\n> q2` they are the last two `>`.
struct LineStartsInBlocks {
    start_by_end: HashMap<usize, usize>,
}

impl LineStartsInBlocks {
    fn of(text: &str, spans: &[Span]) -> LineStartsInBlocks {
        let start_by_end = spans
            .iter()
            .filter(|(kind, _)| kind == BLOCK_CONTINUATION)
            .map(|(_, range)| (end_of_text(text, range), range.start))
            .filter(|(end, start)| start < end)
            .collect();
        LineStartsInBlocks { start_by_end }
    }

    /// Where the text of a node over `range` ends, with every `>` that is only the start of a line
    /// cut off its end. The grammar gives the first paragraph of `> q1\n>\n> q2` as `q1\n>`, and
    /// its text ends after `q1`.
    fn end_before_them(&self, text: &str, range: &Range<usize>) -> usize {
        let end_of_text_before = |end: usize| end_of_text(text, &(range.start..end));
        let cut = |end: &usize| {
            let start = self.start_by_end.get(end)?;
            (*start >= range.start).then(|| end_of_text_before(*start))
        };
        std::iter::successors(Some(end_of_text_before(range.end)), cut)
            .last()
            .unwrap_or(range.start)
    }
}

// --- which node a comment stands beside ---

/// The spans of a TOML text, with the comments directly above a table's header between that table
/// and the one before it. The grammar has them inside the one before: in `[a]\n# about b\n[b]\n` it
/// ends the table `a` after the comment, and here it ends at its `]`.
///
/// A comment is the last thing in the table it leaves, so the order of the spans stands.
fn with_comments_beside_the_table_below(text: &str, mut spans: Vec<Span>) -> Vec<Span> {
    let tables: Vec<usize> = (0..spans.len())
        .filter(|at| is_a_toml_table(&spans[*at].0))
        .collect();
    for neighbours in tables.windows(2) {
        let (above, below) = (neighbours[0], neighbours[1]);
        let run = run_directly_above(text, &spans, below);
        if !run.is_empty() {
            spans[above].1.end = spans[run.start].1.start;
        }
    }
    spans
}

fn is_a_toml_table(kind: &str) -> bool {
    matches!(kind, "table" | "table_array_element")
}

/// The spans of a YAML text, with each comment at the end of a block out of every block it is not
/// indented for. In `b:\n  c: 1\n# about f\nf: 3\n` the grammar has the comment inside the mapping
/// `c: 1`, and here it stands between the pairs `b` and `f`.
///
/// The last comment is moved first, so that the one above it is then at the end of its block. A
/// comment is the last thing in each block it leaves, so the order of the spans stands.
fn with_comments_out_of_deeper_blocks(text: &str, mut spans: Vec<Span>) -> Vec<Span> {
    let parents = parents_of(&spans);
    let comments = (0..spans.len())
        .rev()
        .filter(|at| is_a_comment_on_its_own_line(text, &spans[*at]));
    for comment in comments.collect::<Vec<_>>() {
        let range = spans[comment].1.clone();
        let mut around = parents[comment];
        while let Some(block) = around {
            let outside = parents[block].map(|parent| &spans[parent]);
            if !leaves(text, &range, &spans[block], outside) {
                break;
            }
            spans[block].1.end = range.start;
            around = parents[block];
        }
    }
    spans
}

/// Whether the comment over `comment` is the last thing in the node `around`, which holds it, and is
/// not indented as what that node holds: less than a mapping or a sequence, or no more than a pair
/// or an item.
///
/// A sequence need not be indented more than the pair it is the value of. In
/// `c:\n- 1\n# about d\nd: 2\n` the comment is indented as the items are, but no item follows, so it
/// is taken to stand beside the pair: `outside`, the node around the sequence.
fn leaves(
    text: &str,
    comment: &Range<usize>,
    (kind, around): &Span,
    outside: Option<&Span>,
) -> bool {
    let indent = column(text, comment.start);
    let start = column(text, around.start);
    let is_a_pair_at_the_indent =
        |(kind, pair): &Span| kind == "block_mapping_pair" && column(text, pair.start) == indent;
    let is_not_indented_for_it = match kind.as_str() {
        "block_mapping" => indent < start,
        "block_sequence" => indent < start || outside.is_some_and(is_a_pair_at_the_indent),
        "block_mapping_pair" | "block_sequence_item" => indent <= start,
        _ => false,
    };
    is_not_indented_for_it && text[comment.end..around.end].trim_ascii().is_empty()
}

/// The spans of a YAML text, with the comments that stand in the place of a value inside the pair or
/// item that has none: the one on its line, and those directly below, indented more than it. In
/// `env:\n  # X: 1\nb: 2\n` the grammar has the comment beside the pair `env`, and here it is in it,
/// so it goes with it.
///
/// The comments come right after the pair or item in pre-order, and what is around it is indented
/// no more than it, so the order of the spans stands once all of them end after the comments.
fn with_comments_in_the_place_of_a_value(text: &str, mut spans: Vec<Span>) -> Vec<Span> {
    let parents = parents_of(&spans);
    let holders: Vec<usize> = (0..spans.len())
        .filter(|at| has_no_value(text, &spans, *at))
        .collect();
    for holder in holders {
        let Some(end) = end_of_the_comments_after(text, &spans, holder) else {
            continue;
        };
        for around in std::iter::successors(Some(holder), |node| parents[*node]) {
            spans[around].1.end = spans[around].1.end.max(end);
        }
    }
    spans
}

/// Whether the node at `position` is a pair or an item with nothing after its `:` or `-`, comments
/// aside, or only an anchor or a tag, as `&x` and `!t` are.
fn has_no_value(text: &str, spans: &[Span], position: usize) -> bool {
    let (kind, range) = &spans[position];
    let inside = &spans[position + 1..first_after(spans, position)];
    let last_inside = inside
        .iter()
        .filter(|(kind, _)| kind != "comment")
        .max_by_key(|(_, range)| end_of_text(text, range));
    let ends_with_a_mark_alone = |(kind, _): &Span| matches!(kind.as_str(), "anchor" | "tag");
    match (kind.as_str(), last_inside) {
        ("block_sequence_item", None) => true,
        ("block_sequence_item", Some(last)) => ends_with_a_mark_alone(last),
        ("block_mapping_pair", Some(last)) => {
            let after_it = text[end_of_text(text, &last.1)..range.end].trim_ascii_start();
            ends_with_a_mark_alone(last) || after_it.starts_with(':')
        }
        _ => false,
    }
}

/// The end of the comments after the node at `position` that stand in the place of its value: the
/// one on its line, and the run below, each on a line of its own, on the line below the one before,
/// and indented more than the node. `None` when there is none.
fn end_of_the_comments_after(text: &str, spans: &[Span], position: usize) -> Option<usize> {
    let indent = column(text, spans[position].1.start);
    let after = first_after(spans, position);
    let on_its_line = spans
        .get(after)
        .filter(|next| next.0 == "comment" && !is_a_comment_on_its_own_line(text, next));
    let end_of_its_line = end_of_text(text, &on_its_line.unwrap_or(&spans[position]).1);
    let below = &spans[after + usize::from(on_its_line.is_some())..];
    let next_of_the_run = |end: &mut usize, next: &Span| {
        let is_in_the_run = is_a_comment_on_its_own_line(text, next)
            && column(text, next.1.start) > indent
            && is_one_line_end(&text[*end..next.1.start]);
        *end = end_of_text(text, &next.1);
        is_in_the_run.then_some(*end)
    };
    let end_of_the_run = below.iter().scan(end_of_its_line, next_of_the_run).last();
    end_of_the_run.or(on_its_line.map(|_| end_of_its_line))
}

/// The position of the first node after the one at `position` that is not inside it. The spans are
/// in order of their starts.
fn first_after(spans: &[Span], position: usize) -> usize {
    let end = spans[position].1.end;
    let after = spans.partition_point(|(_, range)| range.start < end);
    after.max(position + 1)
}

/// The spans of a YAML text, with the comments directly above a mapping or a sequence, at its own
/// indent, as the first things in it. In `b:\n  # first\n  c: 1\n` the grammar has the comment
/// beside the mapping `c: 1`, and here it is in it, beside the pair.
///
/// A node that starts where the mapping does, as the `document` of `# top\na: 1\n`, is around it and
/// takes the comments in too. So in pre-order the comments come after both.
fn with_comments_in_the_block_below(text: &str, mut spans: Vec<Span>) -> Vec<Span> {
    let blocks: Vec<usize> = (0..spans.len())
        .filter(|at| matches!(spans[*at].0.as_str(), "block_mapping" | "block_sequence"))
        .collect();
    for block in blocks {
        take_in_the_comments_above(text, &mut spans, block);
    }
    spans
}

/// Starts the node at `block`, and those around it that start where it does, at the first of the
/// comments directly above it, and puts the comments after them in the list.
fn take_in_the_comments_above(text: &str, spans: &mut [Span], block: usize) {
    let outermost = outermost_that_starts_with(spans, block);
    let run = run_at_the_indent_of(text, spans, outermost);
    let start = spans[run.start].1.start;
    for (_, range) in &mut spans[outermost..=block] {
        range.start = start;
    }
    spans[run.start..=block].rotate_left(run.len());
}

/// The position of the outermost node that starts at the byte the one at `position` does. Those
/// around it that do so stand just before it in pre-order.
fn outermost_that_starts_with(spans: &[Span], position: usize) -> usize {
    let start = spans[position].1.start;
    (0..position)
        .rev()
        .take_while(|before| spans[*before].1.start == start)
        .last()
        .unwrap_or(position)
}

/// The part of the run directly above the node at `below` that starts at the node's own column.
fn run_at_the_indent_of(text: &str, spans: &[Span], below: usize) -> Range<usize> {
    let run = run_directly_above(text, spans, below);
    let indent = column(text, spans[below].1.start);
    let is_at_the_indent = |comment: &usize| column(text, spans[*comment].1.start) == indent;
    let start = run.clone().rev().take_while(is_at_the_indent).last();
    start.unwrap_or(run.end)..run.end
}

/// The positions of the comments directly above the node at `below`: each on a line of its own, on
/// the line just above the next. Empty when there is none, or a blank line parts them from it.
fn run_directly_above(text: &str, spans: &[Span], below: usize) -> Range<usize> {
    let is_in_the_run = |comment: &usize| {
        let next = &spans[*comment + 1].1;
        is_a_comment_on_its_own_line(text, &spans[*comment])
            && is_one_line_end(&text[spans[*comment].1.end..next.start])
    };
    let start = (0..below).rev().take_while(is_in_the_run).last();
    start.unwrap_or(below)..below
}

fn is_a_comment_on_its_own_line(text: &str, (kind, range): &Span) -> bool {
    kind == "comment"
        && text[start_of_line(text, range.start)..range.start]
            .trim_ascii()
            .is_empty()
}

/// Whether `between`, the text from one node to the next, is one line end and white space.
fn is_one_line_end(between: &str) -> bool {
    between.trim_ascii().is_empty() && between.matches('\n').count() == 1
}

/// How many bytes stand before `offset` on its line.
fn column(text: &str, offset: usize) -> usize {
    offset - start_of_line(text, offset)
}

fn start_of_line(text: &str, offset: usize) -> usize {
    text[..offset]
        .rfind('\n')
        .map_or(0, |line_end| line_end + 1)
}

/// The position of the node around each node, and `None` for the root. Going back from a node, the
/// nearest that takes it in is the node just before it or one around that.
fn parents_of(spans: &[Span]) -> Vec<Option<usize>> {
    let mut parents: Vec<Option<usize>> = Vec::with_capacity(spans.len());
    for (position, (_, range)) in spans.iter().enumerate() {
        let takes_it_in = |outer: &usize| range.end <= spans[*outer].1.end;
        let parent =
            std::iter::successors(position.checked_sub(1), |node| parents[*node]).find(takes_it_in);
        parents.push(parent);
    }
    parents
}
