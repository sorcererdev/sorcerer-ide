//! The part of the `answer` command that asks the history: the versions of a definition, and the lines of one.

use std::time::{SystemTime, UNIX_EPOCH};

use crate::documents::queries::place_in_block::PlaceInBlockRequest;
use crate::history::commands::bring_back::{BringBackRequest, bring_back};
use crate::history::main::History;
use crate::history::queries::place_now::HistoryPlace;
use crate::history::queries::version_lines::{VersionLine, version_lines};
use crate::history::queries::versions_at::{
    TextNow, VersionWithCounts, VersionsAtRequest, VersionsFound, versions_at,
};
use crate::history::{CameToBe, HistoryRefusal, LinesCounted, MadeBy, VersionId};
use crate::kernel::compared_lines::LineIs;
use crate::kernel::hash::Hash;
use crate::protocol::commands::answer::{
    Refused, documents_refusal, refusal_of, wire_block_changes,
};
use crate::protocol::commands::pass_told_on::pass_told_on;
use crate::protocol::main::Protocol;
use crate::protocol::messages::{
    Answer, WireHistory, WireLineIs, WireTextNow, WireVersion, WireVersionLine, WireWas,
};

/// `History` and `HistoryOfLine`: the versions of what is at the place.
pub(super) fn versions_of(
    protocol: &Protocol,
    place: HistoryPlace,
    most: usize,
) -> Result<Answer, Refused> {
    let request = VersionsAtRequest { place, most };
    let found = versions_at(history_of(protocol)?, &request).map_err(history_refusal)?;
    Ok(Answer::History(Box::new(wire_history(found))))
}

/// `VersionLines`: the text of one version. An id that is no such number is that of no version.
pub(super) fn lines_of_a_version(protocol: &Protocol, version: &str) -> Result<Answer, Refused> {
    let found = version_lines(history_of(protocol)?, version_id(version)?);
    let found = found.map_err(history_refusal)?;
    Ok(Answer::VersionLines {
        lines: found.lines.into_iter().map(wire_version_line).collect(),
        more: found.more,
    })
}

/// `BringBack`: the text of the version `id` typed in place of the definition. The connections that watch are told of it,
/// also when it was refused: the document may have caught up with other changes by then.
pub(super) fn bring_a_version_back(
    protocol: &Protocol,
    place: PlaceInBlockRequest,
    seen: &str,
    id: &str,
) -> Result<Answer, Refused> {
    let nothing_read = || history_refusal(HistoryRefusal::ChangedSinceRead);
    let request = BringBackRequest {
        place,
        seen: Hash::from_digits(seen).ok_or_else(nothing_read)?,
        version: version_id(id)?,
    };
    let brought = bring_back(history_of(protocol)?, &request);
    pass_told_on(protocol);
    let brought = brought.map_err(history_refusal)?;
    let (group, changes) = brought.typed.map_or((None, Vec::new()), |typed| {
        (Some(typed.group.0), typed.changes)
    });
    Ok(Answer::BroughtBack {
        file: brought.file.to_string(),
        line: brought.line,
        group,
        changes: wire_block_changes(changes),
    })
}

fn version_id(digits: &str) -> Result<VersionId, Refused> {
    let no_such_version = || refusal_of("no_such_version", "there is no such version".to_string());
    VersionId::read(digits).ok_or_else(no_such_version)
}

fn history_of(protocol: &Protocol) -> Result<&History, Refused> {
    let none = || refusal_of("no_history", "this core keeps no history".to_string());
    protocol.history.as_deref().ok_or_else(none)
}

fn wire_history(found: VersionsFound) -> WireHistory {
    WireHistory {
        seen: found.seen.to_string(),
        file: found.of.file.to_string(),
        name: found.of.name,
        kind: found.kind,
        asked_at: in_seconds(found.asked_at),
        now: found.now.map(wire_text_now),
        versions: found.versions.into_iter().map(wire_version).collect(),
        more: found.more,
        why: found.why,
    }
}

fn wire_text_now(now: TextNow) -> WireTextNow {
    WireTextNow {
        unsaved: now.is_unsaved,
        changed: now.counts.map(wire_counts),
    }
}

fn wire_version(one: VersionWithCounts) -> WireVersion {
    let version = one.version;
    WireVersion {
        id: version.id.to_string(),
        at: in_seconds(version.at),
        how: how_text(version.came).to_string(),
        changed: one.counts.map(wire_counts),
        was: version.moved_from().map(|was| WireWas {
            file: was.file.to_string(),
            name: was.name.clone(),
        }),
        guess: version.is_a_guess(),
        gone: version.is_gone,
        by: match version.by {
            MadeBy::Person { name } => Some(name),
            MadeBy::Agent { program } => Some(program),
            MadeBy::NotKnown => None,
        },
    }
}

fn wire_counts(counts: LinesCounted) -> (usize, usize) {
    (counts.new, counts.gone)
}

fn wire_version_line(line: VersionLine) -> WireVersionLine {
    WireVersionLine {
        is: match line.is {
            LineIs::InBoth => WireLineIs::Same,
            LineIs::New => WireLineIs::New,
            LineIs::Gone => WireLineIs::Gone,
        },
        text: line.text,
    }
}

/// The words are the core's, so that a window from before a new way to come to be can still say it.
fn how_text(came: CameToBe) -> &'static str {
    match came {
        CameToBe::Saved => "saved",
        CameToBe::BuiltOn => "typed, and not saved",
        CameToBe::ByAnAgent => "by an agent",
        CameToBe::FoundOnTheDisk => "found on the disk",
        CameToBe::InACommit => "in a commit",
        CameToBe::BroughtBack => "brought back",
        CameToBe::FirstSeen => "there when the history began",
        CameToBe::ReadAnew => "read by newer rules",
        CameToBe::WhileNotParsing => "came while the file did not parse",
    }
}

/// A time before 1970 counts as the start of it.
pub(super) fn in_seconds(at: SystemTime) -> u64 {
    at.duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

fn history_refusal(refusal: HistoryRefusal) -> Refused {
    let reason = match refusal {
        HistoryRefusal::Documents(refusal) => return documents_refusal(refusal),
        HistoryRefusal::NoSuchLine { .. } => "no_such_line",
        HistoryRefusal::NoSuchVersion { .. } => "no_such_version",
        HistoryRefusal::TextNotThere => "text_not_there",
        HistoryRefusal::IsTheEnd => "is_the_end",
        HistoryRefusal::ChangedSinceRead => "changed_since_read",
        HistoryRefusal::NeverKept { .. } => "never_kept",
        HistoryRefusal::CannotBeRead { .. } => "history_not_read",
    };
    refusal_of(reason, refusal.text())
}
