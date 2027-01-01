//! `kernel::nesting`: a flat list with depths, read as a tree.

use proptest::prelude::*;
use proptest::test_runner::{Config, RngSeed};
use sorcerer_ide::kernel::nesting::Nesting;

fn read(given: &[usize]) -> Vec<usize> {
    let nesting = Nesting::of(given.iter().copied());
    (0..given.len()).map(|index| nesting.depth(index)).collect()
}

#[test]
fn a_depth_is_at_most_one_more_than_the_one_above() {
    assert_eq!(read(&[0, 3, 2, 1, 0]), [0, 1, 2, 1, 0]);
    assert_eq!(read(&[4, 4, 4]), [0, 1, 2]);
    assert_eq!(read(&[]), Vec::<usize>::new());
}

#[test]
fn a_run_ends_before_the_first_that_is_not_deeper() {
    let nesting = Nesting::of([0, 1, 2, 1, 0]);

    let runs: Vec<_> = (0..5).map(|index| nesting.run_of(index)).collect();

    assert_eq!(runs, [0..4, 1..3, 2..3, 3..4, 4..5]);
}

#[test]
fn an_entry_is_under_the_nearest_above_that_is_less_deep() {
    let nesting = Nesting::of([0, 1, 2, 1, 0]);

    let above: Vec<_> = (0..5).map(|index| nesting.above(index)).collect();

    assert_eq!(above, [None, Some(0), Some(1), Some(0), None]);
}

/// The same lists in every run.
fn config() -> Config {
    Config {
        rng_seed: RngSeed::Fixed(20_261_231),
        failure_persistence: None,
        ..Config::default()
    }
}

proptest! {
    #![proptest_config(config())]

    /// An entry is in the run of itself, of the one it is under, of the one that is under, and of no other.
    #[test]
    fn an_entry_is_in_the_runs_of_all_that_it_is_under(given in prop::collection::vec(0usize..5, 1..20)) {
        let nesting = Nesting::of(given.iter().copied());
        for index in 0..given.len() {
            let around = std::iter::successors(Some(index), |at| nesting.above(*at));
            let mut around: Vec<usize> = around.collect();
            around.reverse();
            let with_it = (0..given.len()).filter(|other| nesting.run_of(*other).contains(&index));
            prop_assert_eq!(with_it.collect::<Vec<_>>(), around.clone());
            prop_assert_eq!(nesting.depth(index), around.len() - 1);
        }
    }
}
