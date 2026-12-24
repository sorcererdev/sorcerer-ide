//! The start of a hex number, as a person types it to name a version or a hash.

use super::hash::Hash;

const SHORTEST: usize = 8;
const LONGEST: usize = 32;

/// 8 to 32 lowercase hex digits: the start of a version or hash as a person types it.
///
/// `HexStart::parse("5613ED5A")` keeps `5613ed5a`. It fits a hash whose 32 digits begin
/// `5613ed5a…`, and no other.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct HexStart(String);

/// Why some typed digits are not a start.
#[derive(Debug, PartialEq, Eq)]
pub enum HexStartError {
    /// Fewer than 8 digits: `5613ed5` has 7.
    TooShort { digits: usize },
    /// More than 32 digits: a hash has only 32.
    TooLong { digits: usize },
    /// A character that is not a hex digit. `at` counts digits from 0: in `5613ed5g` it is 7.
    NotHex { at: usize },
}

impl HexStart {
    /// The start named by 8 to 32 hex digits, upper or lower case. The first character that is
    /// not a hex digit is reported before the length is.
    pub fn parse(digits: &str) -> Result<HexStart, HexStartError> {
        if let Some(at) = digits.chars().position(|digit| !digit.is_ascii_hexdigit()) {
            return Err(HexStartError::NotHex { at });
        }
        match digits.len() {
            length if length < SHORTEST => Err(HexStartError::TooShort { digits: length }),
            length if length > LONGEST => Err(HexStartError::TooLong { digits: length }),
            _ => Ok(HexStart(digits.to_ascii_lowercase())),
        }
    }

    /// Whether the 32 digits of the hash begin with this start.
    pub fn fits(&self, hash: &Hash) -> bool {
        hash.to_string().starts_with(&self.0)
    }

    /// The digits, in lower case.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}
