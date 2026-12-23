//! Times a function many times and reports the median and the 99th percentile against a budget.

use std::hint::black_box;
use std::time::{Duration, Instant};

/// Runs of each function that are timed, after the warm-up.
const TIMED_RUNS: usize = 300;
/// Runs before timing starts, so caches and the allocator settle.
const WARM_UP_RUNS: usize = 30;

/// One function's name, budget and measured times.
pub struct Result {
    pub name: &'static str,
    pub budget: Duration,
    /// Nanoseconds, with a fraction because a batched call can take less than one.
    pub median: f64,
    pub p99: f64,
}

impl Result {
    /// The same result for one call, when each timed run made `calls` of them. The clock ticks
    /// in tens of nanoseconds, so a call shorter than that is timed in a batch.
    pub fn per_call(self, calls: u32) -> Result {
        Result {
            median: self.median / f64::from(calls),
            p99: self.p99 / f64::from(calls),
            ..self
        }
    }

    pub fn is_over(&self) -> bool {
        self.p99 > self.budget.as_secs_f64() * 1e9
    }
}

/// Times `run` on a fresh input from `prepare` each time. Only `run` is inside the timing:
/// `prepare` is not, so a function that consumes or changes its input can be measured. The
/// result is dropped after the clock is read, so freeing it is not timed either.
///
/// Example: `measure("apply one edit", budget, || text.clone(), |text| text.replace(..))`.
pub fn measure<Input, Output>(
    name: &'static str,
    budget: Duration,
    mut prepare: impl FnMut() -> Input,
    mut run: impl FnMut(Input) -> Output,
) -> Result {
    for _ in 0..WARM_UP_RUNS {
        drop(black_box(run(prepare())));
    }
    let mut times: Vec<Duration> = (0..TIMED_RUNS)
        .map(|_| time_once(&mut prepare, &mut run))
        .collect();
    times.sort();
    Result {
        name,
        budget,
        median: times[TIMED_RUNS / 2].as_secs_f64() * 1e9,
        p99: times[(TIMED_RUNS * 99).div_ceil(100) - 1].as_secs_f64() * 1e9,
    }
}

fn time_once<Input, Output>(
    prepare: &mut impl FnMut() -> Input,
    run: &mut impl FnMut(Input) -> Output,
) -> Duration {
    let input = prepare();
    let started = Instant::now();
    let output = black_box(run(input));
    let elapsed = started.elapsed();
    drop(output);
    elapsed
}

pub fn print_table(results: &[Result]) {
    for result in results {
        println!("{}", line_text(result));
    }
}

/// 1 when any function is over budget and the report-only variable is not set, else 0.
pub fn exit_status(results: &[Result]) -> i32 {
    let report_only = std::env::var_os("SORCERER_BENCH_REPORT_ONLY").is_some_and(|v| !v.is_empty());
    i32::from(!report_only && results.iter().any(Result::is_over))
}

fn line_text(result: &Result) -> String {
    format!(
        "{:<30} p50 {:>9}   p99 {:>9}   budget {:>8}   {}",
        result.name,
        duration_text(result.median),
        duration_text(result.p99),
        duration_text(result.budget.as_secs_f64() * 1e9),
        if result.is_over() { "over" } else { "ok" },
    )
}

/// `0.8 ns`, `3.2 µs`, `1.10 ms`: nanoseconds below a microsecond, microseconds below a
/// millisecond, milliseconds above.
fn duration_text(nanoseconds: f64) -> String {
    if nanoseconds < 1000.0 {
        format!("{nanoseconds:.1} ns")
    } else if nanoseconds < 1e6 {
        format!("{:.1} µs", nanoseconds / 1e3)
    } else {
        format!("{:.2} ms", nanoseconds / 1e6)
    }
}
