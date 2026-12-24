//! What crosses a session's connection: the lines that come in, and what became of a reply.

/// The most one message may hold, 16 MiB without its line end: room for a whole file as the text
/// of a `replace_node`.
pub const LONGEST_MESSAGE: usize = 16 * 1024 * 1024;

/// One line a session sent.
///
/// `{"jsonrpc":"2.0","id":3,"method":"ping"}` and a line end arrive as `Whole` with the 40 bytes
/// before the line end. A line of 16,777,216 bytes is still `Whole`; one byte more is `TooLong`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionLine {
    /// The bytes of the line, without its line end. They need not be a message, or even text.
    Whole(Vec<u8>),
    /// A line of more than [`LONGEST_MESSAGE`] bytes. What it held is not kept.
    TooLong,
}

/// What became of a reply.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reached {
    /// It was handed to the client's connection.
    Client,
    /// The connection is broken, so neither this reply nor a later one can arrive.
    Nobody,
}
