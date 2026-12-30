#![cfg(target_os = "macos")]
//! One distance that goes to 0 with time: how far a thing is drawn from where it belongs.

use std::time::Duration;

use gpui::{Pixels, SpringConfig, SpringState, px};

use crate::timings::AT_REST;

/// How far a thing is drawn from its place, in one direction, and how fast that changes, in pixels a second. A spring
/// that never swings closes the distance.
///
/// Text that was scrolled down by 10 rows of 20 pixels has a distance of 200: it is still drawn that far below its
/// place. After 126 ms of a slide of 300 ms the distance is 100.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Away {
    distance: Pixels,
    speed: f32,
}

impl Away {
    /// `distance` from its place, and not moving yet.
    pub fn of(distance: Pixels) -> Away {
        Away {
            distance,
            speed: 0.,
        }
    }

    pub fn distance(&self) -> Pixels {
        self.distance
    }

    /// The same thing once its place is `farther` pixels more away from it. It does not jump on the screen, and keeps
    /// its speed.
    pub fn taking_up(self, farther: Pixels) -> Away {
        Away {
            distance: self.distance + farther,
            ..self
        }
    }

    /// The distance held to `most` on either side.
    pub fn held_to(self, most: Pixels) -> Away {
        Away {
            distance: self.distance.max(-most).min(most),
            ..self
        }
    }

    /// The distance `elapsed` later, on a way of `length`. Two steps of 8 ms give what one of 16 does. What is
    /// [`AT_REST`] is in its place exactly.
    pub fn after(self, elapsed: Duration, length: Duration) -> Away {
        // A spring of no length would be infinitely stiff.
        if length.is_zero() {
            return Away::default();
        }
        let spring = spring_of(length);
        let state = SpringState {
            position: self.distance.into(),
            velocity: self.speed,
        };
        let moved = spring.step(state, 0., elapsed.as_secs_f32());
        if spring.is_settled(moved, 0., AT_REST.into()) {
            return Away::default();
        }
        Away {
            distance: px(moved.position),
            speed: moved.velocity,
        }
    }

    pub fn is_at_rest(&self) -> bool {
        *self == Away::default()
    }
}

/// The spring that Neovide has for `length`: it is critically damped, with a rate of 4 in that time.
fn spring_of(length: Duration) -> SpringConfig {
    let rate = 4. / length.as_secs_f32();
    SpringConfig::new(rate * rate, 2. * rate, 1.)
}
