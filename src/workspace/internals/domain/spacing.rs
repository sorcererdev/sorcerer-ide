//! The blank lines beside a unit, which an insert copies and a delete tidies (§5.3).

use super::held_node::Beside;
use super::line_facts::LineFacts;
use super::open_file::{OpenFile, SettledFile};
use super::unit::Unit;

/// The blank lines directly above the unit, or `None` when nothing beside it stands above: the
/// first method of an `impl` has the brace above it, not a neighbour.
///
/// In `fn a() {}`, a blank line and `fn b() {}`, the unit of `b` has `Some(1)` and the unit of
/// `a` has `None`.
pub fn blank_lines_above(file: &SettledFile, unit: &Unit) -> Option<usize> {
    let around = file.tree().nodes()[unit.bottom as usize].parent?;
    let first_sibling = around + 1;
    let has_a_neighbour = file.lines(first_sibling).1 < unit.first_line;
    has_a_neighbour.then(|| blank_lines_directly_above(file, unit))
}

/// The blank lines directly below the unit, or `None` when no node beside it stands below. The
/// comment after a node is part of its unit, so it is no neighbour.
///
/// In `fn a() {}`, a blank line and `fn b() {}`, the unit of `a` has `Some(1)` and the unit of
/// `b` has `None`.
pub fn blank_lines_below(file: &SettledFile, unit: &Unit) -> Option<usize> {
    let nodes = file.tree().nodes();
    let node = &nodes[unit.bottom as usize];
    let has_a_neighbour = node.end < nodes[node.parent? as usize].end;
    has_a_neighbour.then(|| blank_lines_directly_below(file, unit))
}

/// The blank lines directly above the unit, whatever is beyond them: 1 for the only method of an
/// `impl` with a blank line under its brace, where [`blank_lines_above`] gives `None`.
pub fn blank_lines_directly_above(file: &OpenFile, unit: &Unit) -> usize {
    let lines_up = (1..unit.first_line).rev();
    lines_up.take_while(|line| is_blank(file, *line)).count()
}

/// The blank lines directly below the unit, whether or not anything stands below them. With a blank
/// line and then the closing brace below the only method of an `impl`, it is 1.
///
/// A file that ends with a line end has one more, empty line after it, and that line counts: for
/// `fn a() {}` in a file of that line alone it is 1. It has no bytes, so removing it removes
/// nothing.
pub fn blank_lines_directly_below(file: &OpenFile, unit: &Unit) -> usize {
    let lines_down = unit.last_line + 1..;
    lines_down
        .take_while(|line| file.text().start_of_line(*line).is_some() && is_blank(file, *line))
        .count()
}

/// The fewest blank lines to leave between new text and the node at `position`, which `beside`
/// names. Text that lands inside a block, below the fence that opens it or above the one that closes
/// it, needs none.
pub fn least_gap(file: &SettledFile, position: u32, beside: &Beside, facts: &LineFacts) -> usize {
    let kind = file.tree().kind(position);
    let opens_its_block = file.tree().nodes()[position as usize].parent == position.checked_sub(1);
    let lands_inside = match beside {
        Beside::Before(_) => !opens_its_block,
        Beside::After(_) => opens_its_block,
    };
    if facts.block_edge_kinds.contains(&kind) && lands_inside {
        return 0;
    }
    facts.least_gap_beside(kind)
}

/// Whether nothing but the white space of ASCII is on `line`. A no-break space is text, so
/// a line of one is not blank, and a delete does not take it along.
fn is_blank(file: &OpenFile, line: usize) -> bool {
    file.slice(file.line_range(line)).trim_ascii().is_empty()
}
