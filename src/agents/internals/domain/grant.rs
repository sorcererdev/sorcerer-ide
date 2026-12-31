//! What a session may call.

use std::collections::BTreeSet;

/// The names of the tools a session may call.
///
/// `Grant::of(["nodes", "read_node"])` allows those two and nothing else.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Grant(BTreeSet<String>);

/// The answer to "may this session call this tool?".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Permission {
    Allowed,
    Refused,
}

impl Grant {
    /// A grant of these tool names; a name given twice counts once.
    pub fn of<'a>(names: impl IntoIterator<Item = &'a str>) -> Grant {
        Grant(names.into_iter().map(str::to_string).collect())
    }

    /// Whether `tool` is one of the names.
    ///
    /// ```
    /// use sorcerer_ide::agents::{Grant, Permission};
    /// let grant = Grant::of(["nodes"]);
    /// assert_eq!(grant.permission_for("nodes"), Permission::Allowed);
    /// assert_eq!(grant.permission_for("save_file"), Permission::Refused);
    /// ```
    pub fn permission_for(&self, tool: &str) -> Permission {
        if self.0.contains(tool) {
            Permission::Allowed
        } else {
            Permission::Refused
        }
    }

    /// The names that this grant and `most` both have.
    pub fn at_most(&self, most: &Grant) -> Grant {
        Grant(self.0.intersection(&most.0).cloned().collect())
    }
}
