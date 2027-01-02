//! The role of a block as the JSON document store writes it. Any change of its shape needs the next format of that store.

use std::time::{Duration, SystemTime};

use serde::{Deserialize, Serialize};

use crate::agents::ConversationId;
use crate::documents::internals::adapters::json_offered::JsonOffered;
use crate::documents::internals::domain::block::BlockNumber;
use crate::documents::internals::domain::role::{
    Asking, AskingState, Begins, PlaceAsked, Role, RoleKind, Sent,
};
use crate::workspace::FilePath;

/// A role: `{"kind":"text"}`, or, for a question that was asked at code and answered,
/// `{"kind":{"question":{"state":{"done":{"at":1798571100}},"place":{"file":"src/a.rs","lines":[35,37]}}}}`. The answer to
/// block 2 is `{"kind":"answer","of":2}`. A kind or a state that is not known is a fault, as a name is.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JsonRole {
    /// In a store of format 3 to 8 alone, for a block that was below another.
    #[serde(default, skip_serializing)]
    depth: usize,
    kind: JsonKind,
    /// Not in a store of format 1 to 8, nor of what is of no question and no task.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    of: Option<u64>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum JsonKind {
    /// It was called a note in a store of format 3 to 8.
    #[serde(alias = "note")]
    Text,
    Question(JsonAsking),
    Task(JsonAsking),
    Answer,
    Code,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct JsonAsking {
    state: JsonState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    place: Option<JsonPlace>,
    /// Not in a store of format 1 to 5, nor of one that begins anew.
    #[serde(default, skip_serializing_if = "JsonBegins::is_anew")]
    begins: JsonBegins,
    /// Not in a store of format 1 to 6, nor of one whose agent changed nothing.
    #[serde(default, skip_serializing_if = "is_none_changed")]
    changed: usize,
    /// Not in a store of format 1 to 7, nor of one that was never given.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    sent: Option<JsonSent>,
    /// Not in a store of format 1 to 8, nor of one whose agent offered nothing.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    offered: Vec<JsonOffered>,
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum JsonBegins {
    #[default]
    Anew,
    /// In a store of format 6 to 8 alone.
    FromAbove,
    /// Not in a store of format 1 to 8.
    From(u64),
}

impl JsonBegins {
    fn is_anew(&self) -> bool {
        *self == JsonBegins::Anew
    }
}

fn is_none_changed(changed: &usize) -> bool {
    *changed == 0
}

/// Each time is in whole seconds since the start of 1970, UTC.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
enum JsonState {
    Open,
    AtWork {
        since: u64,
    },
    Done {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        at: Option<u64>,
        /// Not in a store of format 1 to 5.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        conversation: Option<String>,
    },
    Failed {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        at: Option<u64>,
        why: String,
    },
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct JsonPlace {
    file: String,
    lines: (usize, usize),
}

/// `{"bytes":5120,"at":1798571100}`.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct JsonSent {
    bytes: usize,
    at: u64,
}

impl JsonRole {
    pub fn of(role: &Role) -> JsonRole {
        let kind = match &role.kind {
            RoleKind::Text => JsonKind::Text,
            RoleKind::Question(asking) => JsonKind::Question(JsonAsking::of(asking)),
            RoleKind::Task(asking) => JsonKind::Task(JsonAsking::of(asking)),
            RoleKind::Answer { .. } => JsonKind::Answer,
            RoleKind::Code { .. } => JsonKind::Code,
        };
        JsonRole {
            depth: 0,
            kind,
            of: role.kind.of().map(|number| number.0),
        }
    }

    /// The role that this says, or what is wrong with it. What an old one says of the block above it is not in that.
    pub fn kept(self) -> Result<Role, String> {
        let of = self.of.map(BlockNumber);
        let kind = match self.kind {
            JsonKind::Text => RoleKind::Text,
            JsonKind::Question(asking) => RoleKind::Question(asking.kept()?),
            JsonKind::Task(asking) => RoleKind::Task(asking.kept()?),
            JsonKind::Answer => RoleKind::Answer { of },
            JsonKind::Code => RoleKind::Code { of },
        };
        Ok(Role { kind })
    }

    /// How deep a block was in a store of format 3 to 8.
    pub fn old_depth(&self) -> usize {
        self.depth
    }

    /// Whether it went on from what was asked above it, in a store of format 6 to 8.
    pub fn went_on_from_above(&self) -> bool {
        match &self.kind {
            JsonKind::Question(asking) | JsonKind::Task(asking) => {
                asking.begins == JsonBegins::FromAbove
            }
            JsonKind::Text | JsonKind::Answer | JsonKind::Code => false,
        }
    }
}

impl JsonAsking {
    fn of(asking: &Asking) -> JsonAsking {
        JsonAsking {
            state: JsonState::of(&asking.state),
            place: asking.place.as_ref().map(JsonPlace::of),
            begins: match asking.begins {
                Begins::Anew => JsonBegins::Anew,
                Begins::From(number) => JsonBegins::From(number.0),
            },
            changed: asking.changed,
            sent: asking.sent.as_ref().map(JsonSent::of),
            offered: asking.offered.iter().map(JsonOffered::of).collect(),
        }
    }

    fn kept(self) -> Result<Asking, String> {
        let offered = self.offered.into_iter().map(JsonOffered::kept);
        Ok(Asking {
            state: self.state.kept()?,
            place: self.place.map(JsonPlace::kept).transpose()?,
            begins: match self.begins {
                JsonBegins::Anew | JsonBegins::FromAbove => Begins::Anew,
                JsonBegins::From(number) => Begins::From(BlockNumber(number)),
            },
            changed: self.changed,
            sent: self.sent.map(JsonSent::kept).transpose()?,
            offered: offered.collect::<Result<_, _>>()?,
        })
    }
}

impl JsonState {
    fn of(state: &AskingState) -> JsonState {
        match state {
            AskingState::Open => JsonState::Open,
            AskingState::AtWork { since } => JsonState::AtWork {
                since: seconds_of(*since),
            },
            AskingState::Done { at, conversation } => JsonState::Done {
                at: at.map(seconds_of),
                conversation: conversation.as_ref().map(ConversationId::to_string),
            },
            AskingState::Failed { at, why } => JsonState::Failed {
                at: at.map(seconds_of),
                why: why.clone(),
            },
        }
    }

    fn kept(self) -> Result<AskingState, String> {
        Ok(match self {
            JsonState::Open => AskingState::Open,
            JsonState::AtWork { since } => AskingState::AtWork {
                since: time_of(since)?,
            },
            JsonState::Done { at, conversation } => AskingState::Done {
                at: at.map(time_of).transpose()?,
                conversation: conversation.map(kept_conversation).transpose()?,
            },
            JsonState::Failed { at, why } => AskingState::Failed {
                at: at.map(time_of).transpose()?,
                why,
            },
        })
    }
}

impl JsonSent {
    fn of(sent: &Sent) -> JsonSent {
        JsonSent {
            bytes: sent.bytes,
            at: seconds_of(sent.at),
        }
    }

    fn kept(self) -> Result<Sent, String> {
        Ok(Sent {
            bytes: self.bytes,
            at: time_of(self.at)?,
        })
    }
}

impl JsonPlace {
    fn of(place: &PlaceAsked) -> JsonPlace {
        JsonPlace {
            file: place.file.to_string(),
            lines: place.lines,
        }
    }

    fn kept(self) -> Result<PlaceAsked, String> {
        let file = FilePath::new(&self.file)
            .map_err(|_| format!("`{}` is not a path in the repository", self.file))?;
        Ok(PlaceAsked {
            file,
            lines: self.lines,
        })
    }
}

/// It becomes an argument of a program, so what is no conversation is a fault of the store. What stands there is not said, as
/// no conversation is in a log.
fn kept_conversation(name: String) -> Result<ConversationId, String> {
    let fault = || "the name of a conversation is none".to_string();
    ConversationId::read(&name).ok_or_else(fault)
}

/// 0 for a time before 1970, which a clock that is wrong can give.
fn seconds_of(time: SystemTime) -> u64 {
    let since_1970 = time.duration_since(SystemTime::UNIX_EPOCH);
    since_1970.unwrap_or_default().as_secs()
}

fn time_of(seconds: u64) -> Result<SystemTime, String> {
    SystemTime::UNIX_EPOCH
        .checked_add(Duration::from_secs(seconds))
        .ok_or_else(|| format!("{seconds} seconds after 1970 is no time"))
}
