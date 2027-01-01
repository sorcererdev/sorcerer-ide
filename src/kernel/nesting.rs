//! How a flat list with a depth for each entry is read as a tree: what is under an entry, and which one it is under.

use std::ops::Range;

/// The depths of a list as they are read. Each is at most one more than that of the entry above it, whatever was given, so
/// each entry that is not at depth 0 is under one of the entries above it.
///
/// ```text
/// given  read
/// 0      0     a
/// 3      1       b
/// 2      2         c
/// 1      1       d
/// 0      0     e
/// ```
///
/// Under `a` are `b`, `c` and `d`. The run of an entry is the entry with all that is under it: that of `b` is `b` and `c`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Nesting(Vec<usize>);

impl Nesting {
    /// Reads the depths that were `given`, the topmost first.
    pub fn of(given: impl IntoIterator<Item = usize>) -> Nesting {
        let read = given.into_iter().scan(0, |deepest, given| {
            let depth = given.min(*deepest);
            *deepest = depth + 1;
            Some(depth)
        });
        Nesting(read.collect())
    }

    /// How deep the entry at `index` is. This panics where there is no such entry, and so do the two below.
    pub fn depth(&self, index: usize) -> usize {
        self.0[index]
    }

    /// The entry at `index` with all that is under it: those behind it, up to the first that is not deeper.
    pub fn run_of(&self, index: usize) -> Range<usize> {
        let depth = self.0[index];
        let behind = &self.0[index + 1..];
        let deeper = behind.iter().take_while(|other| **other > depth);
        index..index + 1 + deeper.count()
    }

    /// The entry that the one at `index` is under: the nearest above it that is less deep. `None` at depth 0.
    pub fn above(&self, index: usize) -> Option<usize> {
        let depth = self.0[index];
        self.0[..index].iter().rposition(|other| *other < depth)
    }

    /// The entries that the one at `index` is under, then that one and all that is under it, the topmost first. In the
    /// list above those of `b` are `a`, `b` and `c`.
    pub fn with_those_it_is_under(&self, index: usize) -> Vec<usize> {
        let above = std::iter::successors(self.above(index), |above| self.above(*above));
        let mut above: Vec<usize> = above.collect();
        above.reverse();
        above.into_iter().chain(self.run_of(index)).collect()
    }
}
