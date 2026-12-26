//! Times a function many times and reports the median, the 99th percentile and the worst time, the
//! 99th percentile against a budget. Both benchmarks use it.

use std::hint::black_box;
use std::time::{Duration, Instant};

/// Runs before timing starts, so caches and the allocator settle.
const WARM_UP_RUNS: usize = 30;

/// One function's name, budget and measured times.
pub struct Result {
    pub name: String,
    /// `None` for a row that is measured and not judged.
    pub budget: Option<Duration>,
    /// Nanoseconds, with a fraction because a batched call can take less than one.
    pub median: f64,
    pub p99: f64,
    pub worst: f64,
}

impl Result {
    /// The result of `times`, at least one, in any order. With 2,000 of them the 99th percentile is the
    /// 1,980th from the shortest; with fewer than 100 it is the worst.
    pub fn of(name: &str, budget: Option<Duration>, mut times: Vec<Duration>) -> Result {
        times.sort();
        let nanoseconds = |at: usize| times[at].as_secs_f64() * 1e9;
        Result {
            name: name.to_string(),
            budget,
            median: nanoseconds(times.len() / 2),
            p99: nanoseconds((times.len() * 99).div_ceil(100) - 1),
            worst: nanoseconds(times.len() - 1),
        }
    }

    pub fn is_over(&self) -> bool {
        self.budget
            .is_some_and(|budget| self.p99 > budget.as_secs_f64() * 1e9)
    }
}

/// Times `run` on a fresh input from `prepare`, `timed_runs` times after the warm-up. Only `run` is
/// inside the timing: `prepare` is not, so a function that consumes or changes its input can be
/// measured. The result is dropped after the clock is read, so freeing it is not timed either.
///
/// Example: `measure("apply one edit", budget, 300, || text.clone(), |text| text.replace(..))`.
pub fn measure<Input, Output>(
    name: &str,
    budget: Duration,
    timed_runs: usize,
    mut prepare: impl FnMut() -> Input,
    mut run: impl FnMut(Input) -> Output,
) -> Result {
    for _ in 0..WARM_UP_RUNS {
        drop(black_box(run(prepare())));
    }
    let times = (0..timed_runs)
        .map(|_| time_once(&mut prepare, &mut run))
        .collect();
    Result::of(name, Some(budget), times)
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
        "{:<48} p50 {:>9}   p99 {:>9}   worst {:>9}   {}",
        result.name,
        duration_text(result.median),
        duration_text(result.p99),
        duration_text(result.worst),
        judgement_text(result),
    )
}

fn judgement_text(result: &Result) -> String {
    let Some(budget) = result.budget else {
        return "not judged".to_string();
    };
    format!(
        "budget {:>8}   {}",
        duration_text(budget.as_secs_f64() * 1e9),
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
