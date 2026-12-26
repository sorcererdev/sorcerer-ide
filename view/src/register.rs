//! The register: the text last copied, and whether it was made of characters or of lines.

/// What was copied.
///
/// The word `time` of version A of `fixed_clock.rs` is `time` as `Characters`, and line 36 is
/// `        self.time` with its line end as `Lines`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Register {
    pub text: String,
    pub kind: RegisterKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RegisterKind {
    Characters,
    /// Whole lines. The text always ends in a line end.
    Lines,
}

/// The register a copy may name. The view holds one register, and each copy goes there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RegisterName {
    /// `"`, which is also what a copy uses when none was named.
    Unnamed,
    /// `+`: the copy goes to the system's clipboard too.
    Clipboard,
}

impl RegisterName {
    /// The register that `character` names: `+` or `"`. `None` for any other, as there are no
    /// more registers.
    pub fn of(character: char) -> Option<RegisterName> {
        match character {
            '"' => Some(RegisterName::Unnamed),
            '+' => Some(RegisterName::Clipboard),
            _ => None,
        }
    }
}
