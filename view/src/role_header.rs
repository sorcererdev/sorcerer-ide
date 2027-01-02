//! What the header of a block says that has a role: what it is, and how far its agent is.

use sorcerer_ide::protocol::messages::{WireBlock, WirePlaceAsked, WireRole};

use crate::local_time::LocalTime;
use crate::star::STAR;

/// The header of a block with `role`, which stands in place of its file and lines:
///
/// | Kind and state | Header |
/// |---|---|
/// | text, answer | `text`, `answer` |
/// | open | `○ question`, `□ task` |
/// | at work | `✦ question`, and a clock at the end of the row |
/// | done | `● question  answered 12-31 15:31`, `■ task  done 12-31 15:52` |
/// | failed | `✗ task  failed 12-31 15:52: claude ended with no answer` |
///
/// What was asked in the code has the place behind its kind: `● question  src/clock.rs:35  answered 12-31 15:31`. An end
/// whose time nobody knows is told without one. A kind or a state that this window does not know is its word.
///
/// Where the agent of a task changed definitions or files their number is at the end, whatever became of it:
/// `■ task  done 12-31 15:52 · 2 changed`. Behind that are the `places` that an agent offers to show, if any: `answer · 3 places`.
pub(crate) fn role_text(role: &WireRole, places: usize, time: LocalTime) -> String {
    let kind = role.kind.as_str();
    let named = match sign_of(kind, role.state.as_deref()) {
        Some(sign) => format!("{sign} {kind}"),
        None => kind.to_string(),
    };
    let place = role.place.as_ref().map(place_text);
    let said = role
        .state
        .as_deref()
        .and_then(|state| state_text(role, state, time));
    let parts = [Some(named), place, said];
    let text = parts.into_iter().flatten().collect::<Vec<_>>().join("  ");
    let changed = (role.changed > 0).then(|| format!("{} changed", role.changed));
    let places = match places {
        0 => None,
        1 => Some("1 place".to_string()),
        places => Some(format!("{places} places")),
    };
    let all = [Some(text), changed, places];
    all.into_iter().flatten().collect::<Vec<_>>().join(" · ")
}

/// Whether an agent is at work on a block with `role`. Its header begins with the star then.
pub(crate) fn is_at_work(role: &WireRole) -> bool {
    role.state.as_deref() == Some("at_work")
}

/// Whether a block with `role` shows code of a file, and is no text of the notes.
pub(crate) fn is_code(role: &WireRole) -> bool {
    role.kind == "code"
}

/// Whether nobody types in a block with `role`: a question or a task that was sent and did not fail, and an answer. The core
/// says the same of it, and refuses an edit there.
pub(crate) fn is_kept_as_it_is(role: &WireRole) -> bool {
    role.kind == "answer" || matches!(role.state.as_deref(), Some("at_work" | "done"))
}

/// Whether `block` is closed to its header. Its text is there all the same.
pub(crate) fn is_closed(block: &WireBlock) -> bool {
    block.role.as_deref().is_some_and(|role| role.closed)
}

/// How many places in the code the header of `block`, one of `blocks`, says that an agent offers. They are told of once: on the
/// answer, or on the question or the task itself while it has none. One that failed or was stopped tells of none, as `enter`
/// there gives it again.
pub(crate) fn places_told_on(block: &WireBlock, blocks: &[WireBlock]) -> usize {
    let Some(role) = block.role.as_deref() else {
        return 0;
    };
    match role.of {
        Some(asked) if is_an_answer(role) => places_offered_for(asked, blocks),
        _ if has_an_answer(block.number, blocks) => 0,
        _ if role.state.as_deref() == Some("done") => role.offered,
        _ => 0,
    }
}

/// How many the agent offers that worked on the block `asked`.
fn places_offered_for(asked: u64, blocks: &[WireBlock]) -> usize {
    let asked = blocks.iter().find(|block| block.number == asked);
    let role = asked.and_then(|block| block.role.as_deref());
    role.map_or(0, |role| role.offered)
}

pub(crate) fn has_an_answer(asked: u64, blocks: &[WireBlock]) -> bool {
    the_answer_to(asked, blocks).is_some()
}

/// The block among `blocks` that answers the question or the task in the block `asked`.
pub(crate) fn the_answer_to(asked: u64, blocks: &[WireBlock]) -> Option<&WireBlock> {
    blocks.iter().find(|block| {
        let role = block.role.as_deref();
        role.is_some_and(|role| is_an_answer(role) && role.of == Some(asked))
    })
}

fn is_an_answer(role: &WireRole) -> bool {
    role.kind == "answer"
}

fn sign_of(kind: &str, state: Option<&str>) -> Option<&'static str> {
    Some(match (kind, state?) {
        ("question", "open") => "○",
        ("question", "done") => "●",
        ("task", "open") => "□",
        ("task", "done") => "■",
        (_, "at_work") => STAR,
        (_, "failed") => "✗",
        _ => return None,
    })
}

/// The line where it was asked, as the file was then.
fn place_text(place: &WirePlaceAsked) -> String {
    format!("{}:{}", place.file, place.lines.0)
}

/// `None` for one that is open, as its sign says that.
fn state_text(role: &WireRole, state: &str, time: LocalTime) -> Option<String> {
    let ended = |word: &str| match role.at {
        Some(at) => format!("{word} {}", time.day_and_time(at)),
        None => word.to_string(),
    };
    let text = match state {
        "open" => return None,
        // A clock at the end of the header counts how long by now.
        // Where nobody knows since when, a word says it.
        "at_work" if role.at.is_some() => return None,
        "at_work" => "at work".to_string(),
        "done" if role.kind == "question" => ended("answered"),
        "done" => ended("done"),
        "failed" => match &role.why {
            Some(why) => format!("{}: {why}", ended("failed")),
            None => ended("failed"),
        },
        other => other.to_string(),
    };
    Some(text)
}
