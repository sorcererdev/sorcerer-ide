//! The edits that a view asks for now, and those that a core was sent.

use sorcerer_ide::protocol::messages::{Request, WireBlockEdit};
use sorcerer_ide_view::view::View;

use super::keys::Desk;

/// The edits that the core was sent on the desk's link, a list for each request.
pub fn edits_sent(desk: &Desk) -> Vec<Vec<WireBlockEdit>> {
    let seen = desk.link.requests_seen();
    seen.into_iter().filter_map(edits_in).collect()
}

/// The edits of a request to type, and `None` for any other.
pub fn edits_in(request: Request) -> Option<Vec<WireBlockEdit>> {
    match request {
        Request::TypeInBlocks { edits, .. } => Some(edits),
        _ => None,
    }
}

/// The one edit the view asks for now: its range and its text.
pub fn edit_asked(view: &mut View) -> ((usize, usize), String) {
    let (range, text, _) = edit_and_group_asked(view);
    (range, text)
}

/// The one edit the view asks for now: its range, its text and the group it names.
pub fn edit_and_group_asked(view: &mut View) -> ((usize, usize), String, Option<u64>) {
    match view.next_request() {
        Some(Request::TypeInBlocks { edits, group, .. }) if edits.len() == 1 => {
            (edits[0].range, edits[0].text.clone(), group)
        }
        other => panic!("not one edit: {other:?}"),
    }
}
