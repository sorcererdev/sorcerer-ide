#![cfg(target_os = "macos")]
//! How long what moves in the window takes, and when it is at rest. Every number of the movement is here and nowhere
//! else, so that a person can try another.
//!
//! A length is what Neovide calls one: half the way is done after 0.42 of it, and 9 % is left at its end.

use std::time::Duration;

use gpui::{Pixels, px};

/// The length of a slide of the text: 10 rows are half done after 126 ms, and at rest after about 0.67 s.
pub const SLIDE: Duration = Duration::from_millis(300);

/// The length of the glide of the corners at the cursor's back, as it moves.
pub const GLIDE: Duration = Duration::from_millis(150);

/// That of the corners at its front. The shorter it is, the more the cursor stretches: the same as [`GLIDE`] would
/// keep its shape, and 0 have its front there at once.
pub const GLIDE_IN_FRONT: Duration = Duration::from_millis(75);

/// The length for all four corners where the way is short, as behind a letter that is typed.
pub const SHORT_GLIDE: Duration = Duration::from_millis(40);

/// The most columns of a short glide, all on one row.
pub const COLUMNS_OF_A_SHORT_GLIDE: f32 = 2.;

/// How many rows of the way slide where it is a screen or longer, as after `G`: the last one.
pub const ROWS_OF_A_FAR_SLIDE: f32 = 1.;

/// What is at most this far from its place, and slow, is there.
pub const AT_REST: Pixels = px(0.25);

/// The most that one paint moves on, however long the last one is ago. So the first paint after a rest moves on
/// already, and one that comes late makes no leap.
pub const LONGEST_STEP: Duration = Duration::from_micros(33_333);

/// How long the stars stay as they are, before they turn from bright to faint or back. Of those of the start page two change.
pub const STAR_STEP: Duration = Duration::from_millis(700);

/// How long the core has for an answer before a star says that it is waited for. Until then nothing does.
pub const CORE_WAIT: Duration = Duration::from_millis(250);

/// How long keys that have begun wait for the next one before the menu shows what goes on with them.
pub const KEYS_WAIT: Duration = Duration::from_millis(250);

/// How long the light takes to go once over the header of what an agent works at.
pub const LIGHT: Duration = Duration::from_millis(2_600);

/// How often the clock of an agent at work has another text.
pub const A_SECOND: Duration = Duration::from_secs(1);

/// How long a new line of what an agent does takes to push the one before out of its row.
pub const LINE_PUSH: Duration = Duration::from_millis(220);

/// How long the glow of a header takes to fade once its agent has ended.
pub const GLOW_FADE: Duration = Duration::from_millis(500);
