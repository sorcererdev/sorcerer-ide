//! The role of a block as the JSON document store writes it. Any change of its shape needs the next format of that store.

use std::time::{Duration, SystemTime};

use serde::{Deserialize, Serialize};

use crate::documents::internals::domain::role::{Asking, AskingState, PlaceAsked, Role, RoleKind};
use crate::workspace::FilePath;

/// A role: `{"depth":0,"kind":"note"}`, or, for a question that was asked at code and answered,
/// `{"depth":1,"kind":{"question":{"state":{"done":{"at":1798571100}},"place":{"file":"src/a.rs","lines":[35,37]}}}}`.
/// A kind or a state that is not known is a fault, as a name is.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JsonRole {
    depth: usize,
    kind: JsonKind,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum JsonKind {
    Note,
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

impl JsonRole {
    pub fn of(role: &Role) -> JsonRole {
        let kind = match &role.kind {
            RoleKind::Note => JsonKind::Note,
            RoleKind::Question(asking) => JsonKind::Question(JsonAsking::of(asking)),
            RoleKind::Task(asking) => JsonKind::Task(JsonAsking::of(asking)),
            RoleKind::Answer => JsonKind::Answer,
            RoleKind::Code => JsonKind::Code,
        };
        JsonRole {
            depth: role.depth,
            kind,
        }
    }

    /// The role that this says, or what is wrong with it.
    pub fn kept(self) -> Result<Role, String> {
        let kind = match self.kind {
            JsonKind::Note => RoleKind::Note,
            JsonKind::Question(asking) => RoleKind::Question(asking.kept()?),
            JsonKind::Task(asking) => RoleKind::Task(asking.kept()?),
            JsonKind::Answer => RoleKind::Answer,
            JsonKind::Code => RoleKind::Code,
        };
        Ok(Role {
            kind,
            depth: self.depth,
        })
    }
}

impl JsonAsking {
    fn of(asking: &Asking) -> JsonAsking {
        JsonAsking {
            state: JsonState::of(&asking.state),
            place: asking.place.as_ref().map(JsonPlace::of),
        }
    }

    fn kept(self) -> Result<Asking, String> {
        Ok(Asking {
            state: self.state.kept()?,
            place: self.place.map(JsonPlace::kept).transpose()?,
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
            AskingState::Done { at } => JsonState::Done {
                at: at.map(seconds_of),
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
            JsonState::Done { at } => AskingState::Done {
                at: at.map(time_of).transpose()?,
            },
            JsonState::Failed { at, why } => AskingState::Failed {
                at: at.map(time_of).transpose()?,
                why,
            },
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
