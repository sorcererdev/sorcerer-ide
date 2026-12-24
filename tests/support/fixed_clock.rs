//! Version A of the thin path's example file: `src/platform/adapters/fixed_clock.rs` as it was
//! when the thin path was designed, kept as a copy so the tests do not follow the live file, and
//! the texts the tests put in it.

use std::sync::LazyLock;

use sorcerer_ide::kernel::hex_start::HexStart;
use sorcerer_ide::kernel::node_id::NodeId;
use sorcerer_ide::workspace::HeldNode;

/// The 1,046 bytes of version A, whose version starts `5613ed51`.
pub const VERSION_A: &str = include_str!("../fixtures/fixed_clock_a.rs.txt");

/// The path of the example file from the repository's root.
pub const A_PATH: &str = "src/platform/adapters/fixed_clock.rs";

/// `at` (node 88 of version A) with its parameter renamed: replacing it gives version B.
pub const AT_RENAMED: &str =
    "pub fn at(instant: SystemTime) -> Self {\n        Self { time: instant }\n    }";

/// Version D of §5.4: version A with `at` renamed as in [`AT_RENAMED`] and its doc line saying
/// `instant` for `time`, as a formatter or `git checkout` might leave it on the disk. 1,061 bytes,
/// whose version starts `9ae981a5`.
pub static VERSION_D: LazyLock<String> = LazyLock::new(|| {
    let at_in_a = "pub fn at(time: SystemTime) -> Self {\n        Self { time }\n    }";
    VERSION_A
        .replacen(
            "/// A clock that always says `time`.",
            "/// A clock that always says `instant`.",
            1,
        )
        .replacen(at_in_a, AT_RENAMED, 1)
});

/// `now` (node 106 of version A) with a comment line added, 79 bytes.
pub const NOW_COMMENTED: &str =
    "fn now(&self) -> SystemTime {\n        // the time given\n        self.time\n    }";

/// The id as an author holds it after reading it: its position, and the first 8 digits of its
/// version and its hash.
pub fn held(id: NodeId) -> HeldNode {
    let start = |digits: String| HexStart::parse(&digits[..8]).unwrap();
    HeldNode {
        position: id.position,
        version: start(id.version.to_string()),
        hash: start(id.hash.to_string()),
    }
}
