//! What a key is: a press as the window saw it, and the key a mapping binds.

use std::fmt;

/// The modifier keys held during a press.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Modifiers {
    pub control: bool,
    pub option: bool,
    pub shift: bool,
    pub command: bool,
}

/// One press of a key: the key's name, the modifiers held, and the character it typed, if any.
///
/// Shift and the `g` key have the name `g` and type `G`. `escape` types nothing, and neither do
/// `enter`, `tab` and `backspace`: `typed` is never a control character. With Control or Command
/// held a press types nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyPress {
    pub name: String,
    pub modifiers: Modifiers,
    pub typed: Option<char>,
}

impl KeyPress {
    /// The key a mapping knows this press by. The `g` key with Shift is `G`, the character it
    /// types. The `f` key with Option is `alt-f`, never the `ƒ` it types. A key whose name is a
    /// word is matched by that name: `space`, `shift-tab`.
    pub fn key(&self) -> Key {
        match self.typed {
            Some(typed) if !self.is_matched_by_name() => Key::Typed(typed),
            _ => Key::Named {
                name: self.name.clone(),
                modifiers: self.modifiers,
            },
        }
    }

    fn is_matched_by_name(&self) -> bool {
        self.modifiers.name_the_key() || self.name.chars().count() > 1
    }
}

impl Modifiers {
    /// Whether a press with these held is matched by the key's name. Shift alone does not make it
    /// so: it only changes the character typed.
    fn name_the_key(self) -> bool {
        self.control || self.option || self.command
    }

    /// These modifiers and `more`, all held.
    fn and(self, more: Modifiers) -> Modifiers {
        Modifiers {
            control: self.control || more.control,
            option: self.option || more.option,
            shift: self.shift || more.shift,
            command: self.command || more.command,
        }
    }
}

/// A key as a mapping binds it: a character, whatever keys type it, or a key by its name with the
/// modifiers held.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Key {
    Typed(char),
    Named { name: String, modifiers: Modifiers },
}

const NO_MODIFIERS: Modifiers = Modifiers {
    control: false,
    option: false,
    shift: false,
    command: false,
};

/// The prefixes of a spelling, in the order a key is written with them.
const PREFIXES: [(&str, Modifiers); 4] = [
    (
        "ctrl-",
        Modifiers {
            control: true,
            ..NO_MODIFIERS
        },
    ),
    (
        "alt-",
        Modifiers {
            option: true,
            ..NO_MODIFIERS
        },
    ),
    (
        "shift-",
        Modifiers {
            shift: true,
            ..NO_MODIFIERS
        },
    ),
    (
        "cmd-",
        Modifiers {
            command: true,
            ..NO_MODIFIERS
        },
    ),
];

/// The names of more than one character, but for `f1` to `f35`.
const NAMES: [&str; 15] = [
    "backspace",
    "delete",
    "down",
    "end",
    "enter",
    "escape",
    "home",
    "insert",
    "left",
    "pagedown",
    "pageup",
    "right",
    "space",
    "tab",
    "up",
];

impl Key {
    /// The key a mapping spells as `spelling`: a character (`G`, `$`), or a name with the
    /// modifiers held before it (`escape`, `ctrl-d`, `shift-tab`). The modifiers are `ctrl-`,
    /// `alt-`, `shift-` and `cmd-`, in any order.
    ///
    /// A capital letter with Control, Option or Command held can never match, because the press
    /// is reported with Shift and the small letter: `ctrl-D` is refused, and `ctrl-shift-d` is
    /// how it is spelled. A press that types nothing is matched by its name, so a one-character
    /// name is the character itself: a bare `d` is the typed character, never a key by name.
    ///
    /// The error is a sentence for the person who wrote it. `escpe` is refused as a name that is
    /// not known, and `shift-g` because that press is `G`.
    pub fn of_spelling(spelling: &str) -> Result<Key, String> {
        let (modifiers, name) = modifiers_and_name(spelling, NO_MODIFIERS)?;
        match the_only_character(name) {
            Some(' ') => Err("a space is written `space`".to_string()),
            Some(typed) if modifiers == NO_MODIFIERS => Ok(Key::Typed(typed)),
            Some(_) if !modifiers.name_the_key() => {
                Err(format!("`{spelling}` is written as the character it types"))
            }
            Some(typed) if typed.is_uppercase() => Err(capital_with_a_modifier(spelling, name)),
            None if !is_a_name(name) => Err(format!("no key named `{name}`")),
            _ => Ok(Key::Named {
                name: name.to_string(),
                modifiers,
            }),
        }
    }

    /// The character a press of this key types: `G` for `G`, and a space for `space`, the one
    /// character that is spelled as a name. `escape`, `ctrl-d` and `ctrl-space` type nothing.
    pub(crate) fn types(&self) -> Option<char> {
        match self {
            Key::Typed(typed) => Some(*typed),
            Key::Named { name, modifiers } => {
                (name == "space" && !modifiers.name_the_key()).then_some(' ')
            }
        }
    }
}

/// The modifiers `spelling` starts with, added to those `held`, and the name left after them:
/// `ctrl-d` gives Control and `d`, and `ctrl--` gives Control and `-`.
fn modifiers_and_name(spelling: &str, held: Modifiers) -> Result<(Modifiers, &str), String> {
    let found = PREFIXES.iter().find_map(|(prefix, modifier)| {
        let rest = spelling.strip_prefix(prefix)?;
        Some((prefix, *modifier, rest))
    });
    match found {
        None => Ok((held, spelling)),
        Some((prefix, modifier, _)) if held.and(modifier) == held => {
            Err(format!("`{prefix}` is written twice"))
        }
        Some((_, modifier, rest)) => modifiers_and_name(rest, held.and(modifier)),
    }
}

fn the_only_character(name: &str) -> Option<char> {
    let mut characters = name.chars();
    characters.next().filter(|_| characters.next().is_none())
}

/// The refusal of `ctrl-D`, which says how to spell it: `ctrl-shift-d`.
fn capital_with_a_modifier(spelling: &str, name: &str) -> String {
    let held = &spelling[..spelling.len() - name.len()];
    let shift = if held.contains("shift-") {
        ""
    } else {
        "shift-"
    };
    let better = format!("{held}{shift}{}", name.to_lowercase());
    format!(
        "`{spelling}` can never match, as a press with a modifier is reported with `shift-` and the small letter: write `{better}`"
    )
}

fn is_a_name(name: &str) -> bool {
    NAMES.contains(&name) || (1..=35).any(|number| name == format!("f{number}"))
}

/// The spelling a mapping uses, with the modifiers in one order: `G`, `ctrl-d`, `shift-tab`.
impl fmt::Display for Key {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Key::Typed(typed) => write!(formatter, "{typed}"),
            Key::Named { name, modifiers } => {
                write!(formatter, "{}{name}", prefixes_of(*modifiers))
            }
        }
    }
}

fn prefixes_of(modifiers: Modifiers) -> String {
    PREFIXES
        .iter()
        .filter(|(_, modifier)| modifiers.and(*modifier) == modifiers)
        .map(|(prefix, _)| *prefix)
        .collect()
}
