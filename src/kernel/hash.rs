//! Hashes: short fingerprints of bytes. Equal bytes always give the same hash, on every machine.

use std::fmt;

/// 16 bytes of a BLAKE3 digest. Printing it gives 32 hexadecimal digits.
///
/// The parts given to [`Hash::of`] are length-prefixed, so where one part ends and the next
/// begins matters: `Hash::of(&[b"ab", b"c"])` differs from `Hash::of(&[b"a", b"bc"])`.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct Hash([u8; 16]);

impl Hash {
    /// The hash of the parts, in order.
    pub fn of(parts: &[&[u8]]) -> Hash {
        let mut hasher = blake3::Hasher::new();
        for part in parts {
            feed_part(&mut hasher, part.len(), std::iter::once(*part));
        }
        finish(&hasher)
    }

    /// The hash of one part that arrives in pieces: it equals `Hash::of(&[all the pieces joined])`,
    /// without joining them. `length` is the total length of the pieces.
    pub(super) fn of_pieces<'a>(length: usize, pieces: impl Iterator<Item = &'a [u8]>) -> Hash {
        let mut hasher = blake3::Hasher::new();
        feed_part(&mut hasher, length, pieces);
        finish(&hasher)
    }

    /// The hash that is printed as these 32 hexadecimal digits, or `None` when they are not 32 of them.
    pub fn from_digits(digits: &str) -> Option<Hash> {
        if digits.len() != 32 || !digits.bytes().all(|digit| digit.is_ascii_hexdigit()) {
            return None;
        }
        let mut bytes = [0; 16];
        for (at, byte) in bytes.iter_mut().enumerate() {
            *byte = u8::from_str_radix(&digits[2 * at..2 * at + 2], 16).ok()?;
        }
        Some(Hash(bytes))
    }

    /// The 16 bytes of the hash.
    pub fn as_bytes(&self) -> &[u8; 16] {
        &self.0
    }
}

impl fmt::Display for Hash {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0
            .iter()
            .try_for_each(|byte| write!(formatter, "{byte:02x}"))
    }
}

/// The hash of a file's whole text. Two texts with the same bytes have the same version.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct Version(Hash);

impl Version {
    pub(super) fn from_hash(hash: Hash) -> Version {
        Version(hash)
    }

    /// The hash a version is made of: the same 32 digits when printed.
    pub fn hash(&self) -> Hash {
        self.0
    }
}

impl fmt::Display for Version {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}

fn feed_part<'a>(
    hasher: &mut blake3::Hasher,
    length: usize,
    pieces: impl Iterator<Item = &'a [u8]>,
) {
    hasher.update(&(length as u64).to_le_bytes());
    pieces.for_each(|piece| {
        hasher.update(piece);
    });
}

fn finish(hasher: &blake3::Hasher) -> Hash {
    let digest = hasher.finalize();
    let mut first_16_bytes = [0u8; 16];
    first_16_bytes.copy_from_slice(&digest.as_bytes()[..16]);
    Hash(first_16_bytes)
}
