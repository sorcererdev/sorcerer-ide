//! A version of a definition, as it is read back for a person.

use std::fmt;
use std::time::SystemTime;

use crate::workspace::FilePath;

/// Which version it is: 32 bytes that the store gave it, the same for as long as the history is there.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct VersionId([u8; 32]);

/// Where a definition is, or was.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct DefinitionNamed {
    pub file: FilePath,
    /// Its name in the file, as the store has it: `impl Clock for FixedClock.now`, and `impl A#2` for the second `impl A`.
    /// It is empty for the file itself.
    pub name: String,
}

/// Who made a version.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MadeBy {
    Person { name: String },
    Agent { program: String },
    NotKnown,
}

/// How a version came to be in the history.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CameToBe {
    /// The person saved it.
    Saved,
    /// The person typed it and had not saved it, and an agent went on from it or an old version was brought back.
    BuiltOn,
    ByAnAgent,
    FoundOnTheDisk,
    InACommit,
    BroughtBack,
    /// It was there when the history first heard of the file.
    FirstSeen,
    /// The file is the same, and is read by newer rules for what a definition is.
    ReadAnew,
    /// It came while the file did not parse.
    WhileNotParsing,
}

/// The version that another goes on from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GoesOnFrom {
    pub id: VersionId,
    /// Where the definition was then.
    pub was: DefinitionNamed,
    pub is_a_guess: bool,
}

/// One version of a definition, without its text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeptVersion {
    pub id: VersionId,
    /// Where the definition is from this version on.
    pub is: DefinitionNamed,
    /// Whether this is the end of the definition, which has no text.
    pub is_gone: bool,
    pub at: SystemTime,
    pub by: MadeBy,
    pub came: CameToBe,
    pub before: Before,
}

/// What there was before a version.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Before {
    /// This is the first one, that came from nowhere.
    Nothing,
    Version(GoesOnFrom),
    /// There was one, and nothing may be said of it: it was in a file that Git ignores now, or nobody can say where.
    NotShown,
}

/// What the store has as the text of a version.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TextOfAVersion {
    Text(String),
    /// The definition was gone then.
    Gone,
    /// It was erased, or it is no text.
    NotThere,
}

impl VersionId {
    pub fn new(bytes: [u8; 32]) -> VersionId {
        VersionId(bytes)
    }

    /// The 64 hex digits that [`fmt::Display`] writes. `None` for anything else.
    pub fn read(digits: &str) -> Option<VersionId> {
        let is_hex = digits.len() == 64 && digits.bytes().all(|digit| digit.is_ascii_hexdigit());
        let digits = is_hex.then_some(digits)?;
        let bytes: Vec<u8> = (0..32)
            .map(|at| u8::from_str_radix(&digits[at * 2..at * 2 + 2], 16))
            .collect::<Result<_, _>>()
            .ok()?;
        bytes.try_into().ok().map(VersionId)
    }

    pub fn bytes(&self) -> [u8; 32] {
        self.0
    }
}

impl fmt::Display for VersionId {
    fn fmt(&self, to: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.iter().try_for_each(|byte| write!(to, "{byte:02x}"))
    }
}

impl DefinitionNamed {
    /// The file at this path, as a whole.
    pub fn whole(file: FilePath) -> DefinitionNamed {
        DefinitionNamed {
            file,
            name: String::new(),
        }
    }
}

impl KeptVersion {
    /// What the definition was called and where it was before, where that is another place than from this version on.
    pub fn moved_from(&self) -> Option<&DefinitionNamed> {
        let was = &self.goes_on_from()?.was;
        (*was != self.is).then_some(was)
    }

    pub fn is_a_guess(&self) -> bool {
        self.goes_on_from().is_some_and(|from| from.is_a_guess)
    }

    /// Whether nothing is said of what was there before: nobody saw this come, or that is not to be shown. So no line of it
    /// is a new one.
    pub fn has_nothing_to_compare_with(&self) -> bool {
        match self.before {
            Before::Version(_) => false,
            Before::NotShown => true,
            Before::Nothing => matches!(
                self.came,
                CameToBe::FirstSeen | CameToBe::ReadAnew | CameToBe::WhileNotParsing
            ),
        }
    }

    pub fn goes_on_from(&self) -> Option<&GoesOnFrom> {
        match &self.before {
            Before::Version(from) => Some(from),
            Before::Nothing | Before::NotShown => None,
        }
    }
}
