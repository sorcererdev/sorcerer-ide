//! The example files of the missing edits' design (§2): `tests/clock.rs` as it was when the
//! example was worked out, the same after each edit of the example, and the new file made beside
//! it. They are copies, so the tests do not follow the live file.

/// The path of the example file from the repository's root.
pub const CLOCK_PATH: &str = "tests/clock.rs";

/// The 1,473 bytes of version A, whose version starts `f5742195`.
pub const CLOCK_A: &str = include_str!("../fixtures/clock_a.rs.txt");

/// The 1,749 bytes of version B, whose version starts `6710f452`: version A with [`AGREE_TEST`]
/// after its second test. Put together by hand, not by the code under test.
pub const CLOCK_B: &str = include_str!("../fixtures/clock_b.rs.txt");

/// The 1,542 bytes of version C, whose version starts `21a77f4e`: version B without its last test
/// and the blank line above it. Put together by hand, as B is.
pub const CLOCK_C: &str = include_str!("../fixtures/clock_c.rs.txt");

/// The 1,477 bytes of version D, whose version starts `9b0ae4ec`: version C without line 9, the
/// `use` of the system clock.
pub const CLOCK_D: &str = include_str!("../fixtures/clock_d.rs.txt");

/// The path of the new file of step 2.
pub const SYSTEM_CLOCK_PATH: &str = "tests/system_clock.rs";

/// The 538 bytes of the new file of step 2, whose version starts `6c751d0e`.
pub const SYSTEM_CLOCK: &str = include_str!("../fixtures/system_clock.rs.txt");

/// The 274 bytes of the test step 1 adds, as the agent sends them: no final line end.
pub const AGREE_TEST: &str = "#[test]
fn two_fixed_clocks_set_to_one_time_agree() {
    let start_of_2026 = SystemTime::UNIX_EPOCH + Duration::from_secs(START_OF_2026);
    let (first, second) = (FixedClock::at(start_of_2026), FixedClock::at(start_of_2026));

    assert_eq!(first.now(), second.now());
}";
