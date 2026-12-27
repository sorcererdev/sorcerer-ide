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

impl Register {
    /// What the clipboard holds, `text`, as a register to paste from. The clipboard does not say what its
    /// text is made of. Where `last`, what was last copied here, has the same text, it is that. Any
    /// other text is lines when it ends in a line end: `a\n` is a line, and `a` is a character.
    pub fn of_clipboard(text: String, last: Option<&Register>) -> Register {
        if let Some(last) = last.filter(|last| last.text == text) {
            return last.clone();
        }
        let kind = if text.ends_with('\n') {
            RegisterKind::Lines
        } else {
            RegisterKind::Characters
        };
        Register { text, kind }
    }

    /// The same with `line_end` for every line end in it: `a\nb\r\n` with `\r\n` is `a\r\nb\r\n`. A `\r`
    /// that has no `\n` after it is no line end, and stays.
    pub(crate) fn with_line_ends(&self, line_end: &str) -> Register {
        Register {
            text: self.text.replace("\r\n", "\n").replace('\n', line_end),
            kind: self.kind,
        }
    }
}

/// The register a copy or a paste may name. The view holds one register, and each copy goes there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RegisterName {
    /// `"`, which is also what a copy and a paste use when none was named.
    Unnamed,
    /// `+`: the copy goes to the system's clipboard too, and what is pasted comes from there.
    Clipboard,
}

/// What is copied: the `register` it makes, and the `name` that waited for it, if any did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Copied {
    pub register: Register,
    pub name: Option<RegisterName>,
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
