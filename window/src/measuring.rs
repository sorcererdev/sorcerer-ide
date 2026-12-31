#![cfg(target_os = "macos")]
//! The measurement of typing: it presses 500 keys in a real window, each at a random moment between two
//! frames, and prints how long each took to be painted. `docs/measurements/` has the numbers and the
//! command. It types into a file, so it runs only in a repository in the system's temporary folder.

use std::fmt;
use std::path::Path;
use std::time::{Duration, Instant};

use async_channel::{Receiver, Sender, bounded, unbounded};
use gpui::{App, AsyncWindowContext, Entity, FutureExt, Keystroke, OperatingSystem, Window};

use crate::document_window::DocumentWindow;
use crate::frame_element::Painted;

/// The hidden argument that starts it.
pub const MEASURE_TYPING: &str = "--measure-typing";

/// The letter of each key that is timed.
const LETTER: &str = "x";

const TIMED_KEYS: usize = 500;

/// The letters typed first, which are not timed.
const WARM_UP: usize = 30;

/// How many letters a line gets before the next one is begun. All of them are in sight.
const LETTERS_IN_A_LINE: usize = 60;

/// How long a frame is waited for. A window that is not visible gets none.
const FRAME_WAIT: Duration = Duration::from_secs(1);

/// The gap that is taken where no frame comes: that of a display with 60 a second.
const GAP_WITH_NO_FRAMES: Duration = Duration::from_micros(16_667);

/// What to measure in: the file, the keys that go to a new line of it to type in, and those that begin the
/// next such line. Keys are written as GPUI writes them, with a space between two: `1 shift-g o` and
/// `enter / / space`.
pub struct Measuring {
    pub file: String,
    to_the_place: Vec<Keystroke>,
    to_the_next_line: Vec<Keystroke>,
}

impl Measuring {
    /// What the arguments after [`MEASURE_TYPING`] ask for. `None` when they are not three, or name a key
    /// that GPUI does not know.
    pub fn of_arguments(arguments: &[String]) -> Option<Measuring> {
        let [file, to_the_place, to_the_next_line] = arguments else {
            return None;
        };
        Some(Measuring {
            file: file.clone(),
            to_the_place: keys_of(to_the_place)?,
            to_the_next_line: keys_of(to_the_next_line)?,
        })
    }

    /// Whether the repository at `root` is one to type in: only one in the system's temporary folder, wherever
    /// a link or a `..` in the path says that it is.
    pub fn may_type_in(root: &Path) -> bool {
        let without_links = |path: &Path| std::fs::canonicalize(path).ok();
        without_links(root)
            .zip(without_links(&std::env::temp_dir()))
            .is_some_and(|(root, scratch)| root.starts_with(scratch))
    }

    /// Begins the run in `document`. It prints a line for each key and then the summary, and closes the
    /// window. Nothing it typed is saved.
    pub fn begin(self, document: Entity<DocumentWindow>, window: &Window, cx: &mut App) {
        let (told, paints) = unbounded();
        document.update(cx, |document, _| document.tells_of_paints = Some(told));
        let run = Run { document, paints };
        window
            .spawn(cx, async move |cx| {
                match run.times(&self, cx).await {
                    Ok(times) => println!("{}", report_text(&times)),
                    Err(error) => eprintln!("the measurement ended early: {error}"),
                }
                // The window can have been closed by hand.
                let _ = cx.update(|window, _| window.remove_window());
            })
            .detach();
    }
}

fn keys_of(written: &str) -> Option<Vec<Keystroke>> {
    written
        .split_whitespace()
        .map(|key| Keystroke::parse_with_os(key, OperatingSystem::Mac).ok())
        .collect()
}

/// One paint of the window's element: when it ended, and the text of the cursor's row.
pub(crate) struct Paint {
    ended: Instant,
    line: String,
}

/// Tells `told` that `painted` was painted, just now.
pub(crate) fn tell_of_the_paint(told: &Sender<Paint>, painted: &Painted) {
    let ended = Instant::now();
    let row = painted.cursor.as_ref().map(|cursor| cursor.row);
    let runs = row.and_then(|row| painted.rows.get(row));
    let line = runs.into_iter().flatten().map(|run| run.text.as_str());
    // The run can be over, and then nobody listens.
    let _ = told.try_send(Paint {
        ended,
        line: line.collect(),
    });
}

/// Who asked for the paint that a key was timed to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PaintedFor {
    /// The display, for its next frame.
    AFrame,
    /// This measurement, at once: the window was not visible, and gets no frames.
    TheMeasurement,
}

/// One key: from the press to the end of the paint that shows its letter.
struct TimedKey {
    to_the_paint: Duration,
    /// How long the window's thread was held by the press, the wait for the reply included. So is the paint
    /// of colors that came since the last one, as GPUI draws a window that has changed before it passes a
    /// key on.
    held: Duration,
    /// The paints after the press, up to the one with the letter. 1 when it was in the first.
    paints: usize,
    active: bool,
    painted_for: PaintedFor,
}

struct Run {
    document: Entity<DocumentWindow>,
    paints: Receiver<Paint>,
}

impl Run {
    /// The times of all the keys, in the order they were pressed.
    async fn times(
        &self,
        measuring: &Measuring,
        cx: &mut AsyncWindowContext,
    ) -> Result<Vec<TimedKey>, String> {
        self.press_untimed(&measuring.to_the_place, cx).await?;
        self.press_untimed(&measuring.to_the_next_line, cx).await?;
        let gap = gap_between_frames(cx).await;
        println!("{}", gap_text(gap));
        let mut moments = Moments::new(gap.unwrap_or(GAP_WITH_NO_FRAMES));
        let mut times = Vec::with_capacity(TIMED_KEYS);
        for key in 0..WARM_UP + TIMED_KEYS {
            let letters = key % LETTERS_IN_A_LINE;
            if key > 0 && letters == 0 {
                self.press_untimed(&measuring.to_the_next_line, cx).await?;
            }
            let time = self.time_a_key(letters + 1, moments.next(), cx).await?;
            if key >= WARM_UP {
                println!("{time}");
                times.push(time);
            }
        }
        Ok(times)
    }

    /// Presses each of `keys`, and waits until the core has answered.
    async fn press_untimed(
        &self,
        keys: &[Keystroke],
        cx: &mut AsyncWindowContext,
    ) -> Result<(), String> {
        for key in keys {
            cx.update(|window, cx| window.dispatch_keystroke(key.clone(), cx))
                .map_err(|_| closed_text())?;
            while !self
                .document
                .read_with(cx, |document, _| document.view().settled())
            {
                pause(cx).await;
            }
        }
        Ok(())
    }

    /// Presses the letter at `moment` after a frame, and waits for the paint in which the line ends in
    /// `letters` of them. A window that is visible is painted when its next frame comes, and another one
    /// at once.
    async fn time_a_key(
        &self,
        letters: usize,
        moment: Duration,
        cx: &mut AsyncWindowContext,
    ) -> Result<TimedKey, String> {
        next_frame(cx).await;
        cx.background_executor().timer(moment).await;
        let (pressed, held, active, painted_for) = cx
            .update(|window, cx| {
                let seen = (window.is_window_active(), window.is_visible());
                let pressed = Instant::now();
                window.dispatch_keystroke(letter(), cx);
                (pressed, pressed.elapsed(), seen.0, painted_for(seen.1))
            })
            .map_err(|_| closed_text())?;
        // GPUI paints what had changed before it passes a key on: that paint is not the key's.
        while self.paints.try_recv().is_ok() {}
        let (paints, ended) = self.paint_with(letters, painted_for, cx).await?;
        Ok(TimedKey {
            to_the_paint: ended - pressed,
            held,
            paints,
            active,
            painted_for,
        })
    }

    /// How many paints there were up to the first with `letters` at the end of the line, and when that
    /// ended.
    async fn paint_with(
        &self,
        letters: usize,
        painted_for: PaintedFor,
        cx: &mut AsyncWindowContext,
    ) -> Result<(usize, Instant), String> {
        let mut paints = 0;
        loop {
            if painted_for == PaintedFor::TheMeasurement {
                cx.update(paint_now).map_err(|_| closed_text())?;
            }
            let paint = self
                .paints
                .recv()
                .with_timeout(FRAME_WAIT, cx.background_executor())
                .await
                .map_err(|_| no_paint_text())?
                .map_err(|_| closed_text())?;
            paints += 1;
            if letters_at_the_end(&paint.line) == letters {
                return Ok((paints, paint.ended));
            }
            if painted_for == PaintedFor::TheMeasurement {
                pause(cx).await;
            }
        }
    }
}

fn letter() -> Keystroke {
    Keystroke::parse(LETTER).expect("a letter is a key")
}

fn letters_at_the_end(line: &str) -> usize {
    line.len() - line.trim_end_matches(LETTER).len()
}

fn painted_for(visible: bool) -> PaintedFor {
    match visible {
        true => PaintedFor::AFrame,
        false => PaintedFor::TheMeasurement,
    }
}

fn paint_now(window: &mut Window, cx: &mut App) {
    let drawn = window.draw(cx);
    drawn.clear(cx);
}

/// Gives the core and the window's tasks a turn.
async fn pause(cx: &mut AsyncWindowContext) {
    cx.background_executor()
        .timer(Duration::from_millis(1))
        .await;
}

/// The moment of the next frame. `None` at once for a window that is not visible, and for one that got no
/// frame within a second.
async fn next_frame(cx: &mut AsyncWindowContext) -> Option<Instant> {
    let (told, comes) = bounded(1);
    let asked = cx.update(|window, _| {
        window.is_visible().then(|| {
            window.on_next_frame(move |_, _| {
                // Nobody waits any more once a second has passed.
                let _ = told.try_send(Instant::now());
            });
        })
    });
    asked.ok()??;
    let waited = comes
        .recv()
        .with_timeout(FRAME_WAIT, cx.background_executor());
    waited.await.ok()?.ok()
}

/// The median gap between 60 frames as they really come, and `None` where a frame does not come.
async fn gap_between_frames(cx: &mut AsyncWindowContext) -> Option<Duration> {
    let mut before = next_frame(cx).await?;
    let mut gaps = Vec::new();
    for _ in 0..60 {
        let now = next_frame(cx).await?;
        gaps.push(now - before);
        before = now;
    }
    gaps.sort();
    Some(gaps[gaps.len() / 2])
}

/// Random moments within a gap between two frames. They are the same in every run (xorshift, from a fixed
/// start).
struct Moments {
    gap: Duration,
    state: u64,
}

impl Moments {
    fn new(gap: Duration) -> Moments {
        Moments {
            gap,
            state: 0x9E37_79B9_7F4A_7C15,
        }
    }

    fn next(&mut self) -> Duration {
        self.state ^= self.state << 13;
        self.state ^= self.state >> 7;
        self.state ^= self.state << 17;
        self.gap.mul_f64(self.state as f64 / u64::MAX as f64)
    }
}

/// `9.312 ms, held 0.187 ms, paints 1, active, painted for a frame`
impl fmt::Display for TimedKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{:.3} ms, held {:.3} ms, paints {}, {}",
            in_ms(self.to_the_paint),
            in_ms(self.held),
            self.paints,
            state_text(self.active, self.painted_for)
        )
    }
}

fn state_text(active: bool, painted_for: PaintedFor) -> &'static str {
    match (active, painted_for) {
        (true, PaintedFor::AFrame) => "active, visible",
        (false, PaintedFor::AFrame) => "not active, visible",
        (true, PaintedFor::TheMeasurement) => "active, NOT visible: painted at once, for no frame",
        (false, PaintedFor::TheMeasurement) => {
            "not active, NOT visible: painted at once, for no frame"
        }
    }
}

/// The summary, with a line for each state the window was in. The numbers of a hidden window are never
/// among those of a visible one.
fn report_text(times: &[TimedKey]) -> String {
    let states = [
        (true, PaintedFor::AFrame),
        (false, PaintedFor::AFrame),
        (true, PaintedFor::TheMeasurement),
        (false, PaintedFor::TheMeasurement),
    ];
    let lines = states.into_iter().filter_map(|(active, painted_for)| {
        let of_the_state: Vec<&TimedKey> = times
            .iter()
            .filter(|time| (time.active, time.painted_for) == (active, painted_for))
            .collect();
        (!of_the_state.is_empty())
            .then(|| summary_text(state_text(active, painted_for), &of_the_state))
    });
    lines.collect::<Vec<_>>().join("\n")
}

fn summary_text(state: &str, times: &[&TimedKey]) -> String {
    let in_the_first = times.iter().filter(|time| time.paints == 1).count();
    format!(
        "{} keys, {state}\n  to the end of paint: {}\n  the window's thread held: {}\n  in the first paint: {in_the_first} of {}",
        times.len(),
        spread_text(times.iter().map(|time| time.to_the_paint).collect()),
        spread_text(times.iter().map(|time| time.held).collect()),
        times.len(),
    )
}

/// `p50 9.312 / p90 16.120 / p99 17.004 / greatest 17.350 ms`, for at least one time.
fn spread_text(mut times: Vec<Duration>) -> String {
    times.sort();
    let at = |share: f64| {
        let rank = (times.len() as f64 * share).ceil() as usize;
        in_ms(times[rank.clamp(1, times.len()) - 1])
    };
    format!(
        "p50 {:.3} / p90 {:.3} / p99 {:.3} / greatest {:.3} ms",
        at(0.5),
        at(0.9),
        at(0.99),
        at(1.0)
    )
}

fn in_ms(time: Duration) -> f64 {
    time.as_secs_f64() * 1000.0
}

fn gap_text(gap: Option<Duration>) -> String {
    match gap {
        Some(gap) => format!("a frame every {:.3} ms", in_ms(gap)),
        None => "no frame came: the window is not visible".to_string(),
    }
}

fn closed_text() -> String {
    "the window was closed".to_string()
}

fn no_paint_text() -> String {
    "no paint came within a second of a key; was the window covered?".to_string()
}
