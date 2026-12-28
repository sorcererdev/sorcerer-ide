//! Whether the disk may have changed since the workspace last looked at it.

/// Whether a hint came: something said that the disk may have changed. A hint names no file, so what the
/// workspace last saw of any file it holds may be old.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hinted {
    Yes,
    No,
}
