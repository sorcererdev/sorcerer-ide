//! The number of a document's list: how often it was told of. By it a window tells what it has already.

/// How often a document's list was told of. The first `BlocksChanged` or `BlockLost` has 1.
///
/// Each document counts for itself, from 0 at each start of the core. A reading of the document has the
/// number of the last one that was put in line by then, whether it was handed over or not. With block 1
/// added and then block 2 the two are told with 1 and 2. A window that read the document in between has
/// number 1 and block 1, passes over the first when it comes, and takes the second.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct ListNumber(pub u64);

impl ListNumber {
    /// The number after this one: 2 after 1.
    pub fn next(self) -> ListNumber {
        ListNumber(self.0 + 1)
    }
}
