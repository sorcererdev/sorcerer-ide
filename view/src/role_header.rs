//! What the header of a block says that has a role: what it is, and how far its agent is.

use sorcerer_ide::protocol::messages::{WirePlaceAsked, WireRole};

use crate::local_time::LocalTime;
use crate::star::STAR;

/// The header of a block with `role`, which stands in place of its file and lines:
///
/// | Kind and state | Header |
/// |---|---|
/// | note, answer | `note`, `answer` |
/// | open | `○ question`, `□ task` |
/// | at work | `✦ question  since 15:40` |
/// | done | `● question  answered 12-31 15:31`, `■ task  done 12-31 15:52` |
/// | failed | `✗ task  failed 12-31 15:52: claude ended with no answer` |
///
/// What was asked in the code has the place behind its kind: `● question  src/clock.rs:35  answered 12-31 15:31`. An end
/// whose time nobody knows is told without one. A kind or a state that this window does not know is its word.
///
/// Where the agent of a task changed definitions or files their number is at the end, whatever became of it:
/// `■ task  done 12-31 15:52 · 2 changed`.
pub(crate) fn role_text(role: &WireRole, time: LocalTime) -> String {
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
    match role.changed {
        0 => text,
        changed => format!("{text} · {changed} changed"),
    }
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
        // It began in this run of the core, and mostly minutes ago.
        "at_work" => match role.at {
            Some(at) => format!("since {}", time.hour_and_minute(at)),
            None => "at work".to_string(),
        },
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
