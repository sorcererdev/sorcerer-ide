#![cfg(target_os = "macos")]
//! What shows that an agent works: the light that goes over the header of what it was asked, the glow of that header, which
//! fades once the agent has ended, and the time of day, by which
//! the view counts how long it works. With nobody at work in sight, and while the window is not in front, nothing here runs.

use std::collections::BTreeMap;
use std::f32::consts::PI;
use std::ops::Range;
use std::time::{Duration, Instant, SystemTime};

use gpui::{
    App, Bounds, ContentMask, Context, Hsla, Pixels, Task, Window, fill, linear_color_stop,
    linear_gradient, point, px, size,
};
use sorcerer_ide_view::frame::Row;
use sorcerer_ide_view::input::Input;

use crate::document_window::DocumentWindow;
use crate::messages::change;
use crate::timings::{A_SECOND, GLOW_FADE, LIGHT};

/// How wide the light is, as a part of the header.
const WIDTH_OF_THE_LIGHT: f32 = 0.45;

/// Where the light begins and where it ends its way, in widths of its own from the left edge of the header. It is out of
/// sight in both places.
const WAY_OF_THE_LIGHT: Range<f32> = -1.1..3.3;

/// From the left to the right, as the angle of a gradient.
const TO_THE_RIGHT: f32 = 90.;

/// The part of a header of `width` that the light is over, so long since it began: it goes over the header once in
/// [`LIGHT`], the fastest in the middle, and then begins anew. Of 800 pixels it covers 360, which begin at 396 after 1.3 s.
pub fn light_at(since_it_began: Duration, width: Pixels) -> Range<Pixels> {
    let of_its_way = since_it_began.as_secs_f32() % LIGHT.as_secs_f32() / LIGHT.as_secs_f32();
    let gone = (1. - (of_its_way * PI).cos()) / 2.;
    let light = width * WIDTH_OF_THE_LIGHT;
    let way = WAY_OF_THE_LIGHT.end - WAY_OF_THE_LIGHT.start;
    let from = light * (WAY_OF_THE_LIGHT.start + way * gone);
    from..from + light
}

/// Paints the light over the part `across` of `band`, and nothing beside that. It has `color` in its middle and is clear at
/// both ends.
pub(crate) fn paint_the_light(
    across: &Range<Pixels>,
    band: Bounds<Pixels>,
    color: Hsla,
    window: &mut Window,
) {
    let half = (across.end - across.start) / 2.;
    let clear = color.opacity(0.);
    let halves = [
        (across.start, clear, color),
        (across.start + half, color, clear),
    ];
    window.with_content_mask(Some(ContentMask { bounds: band }), |window| {
        for (from, begins, ends) in halves {
            let origin = band.origin + point(from, px(0.));
            let covered = Bounds::new(origin, size(half, band.size.height));
            let begins = linear_color_stop(begins, 0.);
            let ends = linear_color_stop(ends, 1.);
            window.paint_quad(fill(covered, linear_gradient(TO_THE_RIGHT, begins, ends)));
        }
    });
}

/// Now, for what moves to show that an agent works. `None` where nothing of it is to move: in a window that is not in front,
/// and with the movement off.
pub(crate) fn moment_of_the_movement(window: &Window, cx: &App) -> Option<Instant> {
    let moves = window.is_window_active() && !cx.reduce_motion();
    moves.then(|| cx.background_executor().now())
}

/// The headers of a pane that glowed as they were painted last, by the number of their block.
#[derive(Default)]
pub(crate) struct GlowsShown(BTreeMap<u64, Glow>);

#[derive(Clone, Copy)]
enum Glow {
    /// Its agent is at work.
    Lasts,
    /// Its agent has ended, and the glow fades since then.
    Fades(Instant),
}

/// The header on row `row`, whose glow fades. What is left of that is 1 as it begins to fade, and 0.5 half way.
pub(crate) struct GlowFading {
    pub(crate) row: usize,
    pub(crate) left: f32,
}

impl GlowsShown {
    /// The glows as they are once `rows` are painted. It is `now`, or `None` while nothing is to move. Only a glow that was
    /// painted before fades.
    pub(crate) fn with(self, rows: &[Row], now: Option<Instant>) -> GlowsShown {
        let glow_of = |row: &Row| match row {
            Row::Header { block, at_work, .. } => {
                let glow = match at_work {
                    Some(_) => Glow::Lasts,
                    None => self.fades(*block, now?)?,
                };
                Some((*block, glow))
            }
            Row::Gap | Row::Doing { .. } | Row::Line { .. } => None,
        };
        GlowsShown(rows.iter().filter_map(glow_of).collect())
    }

    /// The glow of `block`, whose agent does not work any more.
    fn fades(&self, block: u64, now: Instant) -> Option<Glow> {
        let since = match self.0.get(&block)? {
            Glow::Lasts => now,
            Glow::Fades(since) => *since,
        };
        Some(Glow::Fades(since))
    }

    /// The headers among `rows` whose glow has not faded `now`.
    pub(crate) fn fading(&self, rows: &[Row], now: Instant) -> Vec<GlowFading> {
        let fading_on = |(row, shown): (usize, &Row)| {
            let Row::Header { block, .. } = shown else {
                return None;
            };
            let Glow::Fades(since) = self.0.get(block)? else {
                return None;
            };
            let left = 1. - (now - *since).as_secs_f32() / GLOW_FADE.as_secs_f32();
            (left > 0.).then_some(GlowFading { row, left })
        };
        rows.iter().enumerate().filter_map(fading_on).collect()
    }
}

/// What the window keeps to show that an agent works.
pub(crate) struct WorkShown {
    /// Where the time of day is read.
    time_of_day: fn() -> SystemTime,
    /// The second that the views were told last, since the start of 1970.
    second_told: Option<u64>,
    /// The next full second, while it is timed.
    next_second: Option<Task<()>>,
    /// When the light began that is painted now. All headers have the same one.
    light_began: Option<Instant>,
}

impl WorkShown {
    pub(crate) fn nothing_yet() -> WorkShown {
        WorkShown {
            time_of_day: SystemTime::now,
            second_told: None,
            next_second: None,
            light_began: None,
        }
    }

    /// The time of day since the start of 1970. A clock that is set to before that is at 0.
    fn now(&self) -> Duration {
        let since_1970 = (self.time_of_day)().duration_since(SystemTime::UNIX_EPOCH);
        since_1970.unwrap_or_default()
    }
}

impl DocumentWindow {
    /// The time of day is read from `clock` from now on, and no more from the system. It is there for the tests.
    pub fn take_the_time_from(&mut self, clock: fn() -> SystemTime) {
        self.work.time_of_day = clock;
    }

    /// Tells the views the time of day, where its second is another than they were told last. It is called before each paint,
    /// so that none shows a clock that is behind.
    pub(crate) fn tell_the_time(&mut self, window: &mut Window, cx: &mut Context<DocumentWindow>) {
        let seconds = self.work.now().as_secs();
        if self.work.second_told != Some(seconds) {
            self.work.second_told = Some(seconds);
            self.give(Input::TimeIs { seconds }, window, cx);
        }
    }

    /// How long the light goes over the headers by now, which begins with this call where there was none. `None` in a window
    /// that is not in front, and with the movement off.
    pub(crate) fn light_goes_on(
        &mut self,
        window: &Window,
        cx: &Context<DocumentWindow>,
    ) -> Option<Duration> {
        let now = moment_of_the_movement(window, cx)?;
        Some(now - *self.work.light_began.get_or_insert(now))
    }

    /// Times the next full second while a clock was painted last and the window is in front, so that the clock counts on. A
    /// light that was painted asks for each frame, and so needs no timer.
    pub(crate) fn follow_the_work(&mut self, window: &Window, cx: &Context<DocumentWindow>) {
        let has_a_light = self.has_painted_a_light();
        let counts = self.has_painted_work() && window.is_window_active();
        if !has_a_light {
            self.work.light_began = None;
        }
        self.work.next_second = (counts && !has_a_light).then(|| {
            let timed = self.work.next_second.take();
            timed.unwrap_or_else(|| self.time_the_next_second(window, cx))
        });
    }

    /// The person came to the window or left it: where somebody works, the light and the clock go on or stop.
    pub(crate) fn show_the_work_anew(&mut self, window: &Window, cx: &mut Context<DocumentWindow>) {
        self.follow_the_work(window, cx);
        if self.has_painted_work() {
            cx.notify();
        }
    }

    /// The task that has the window painted once the next full second has begun.
    fn time_the_next_second(&self, window: &Window, cx: &Context<DocumentWindow>) -> Task<()> {
        let of_this_second = Duration::from_nanos(self.work.now().subsec_nanos().into());
        let left = A_SECOND - of_this_second;
        cx.spawn_in(window, async move |document, cx| {
            cx.background_executor().timer(left).await;
            // The window can be gone by now, and then nobody wants it.
            let _ = change(&document, cx, |document, _, cx| {
                document.work.next_second = None;
                cx.notify();
            })
            .await;
        })
    }
}
