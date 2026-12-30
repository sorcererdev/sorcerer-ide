//! Chance that is the same on every run.

/// Numbers that look random and are the same on every run. The number in it is the seed.
pub struct Chance(pub u64);

impl Chance {
    /// A number from 0 up to `count`, but not `count`.
    pub fn below(&mut self, count: usize) -> usize {
        let next = self.0.wrapping_mul(6_364_136_223_846_793_005);
        self.0 = next.wrapping_add(1_442_695_040_888_963_407);
        usize::try_from(self.0 >> 33).unwrap() % count
    }

    pub fn is_one_in(&mut self, count: usize) -> bool {
        self.below(count) == 0
    }

    pub fn one_of<T: Copy>(&mut self, things: &[T]) -> T {
        things[self.below(things.len())]
    }
}
