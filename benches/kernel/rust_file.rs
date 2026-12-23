//! The Rust file the benchmark parses: a real one when `SORCERER_BENCH_FILE` names it, else a
//! generated one of 5,000 lines.

/// Functions in the generated file, each eight lines with its blank line: 5,000 lines in all.
const GENERATED_FUNCTIONS: usize = 625;

pub fn source() -> String {
    match std::env::var_os("SORCERER_BENCH_FILE") {
        Some(path) if !path.is_empty() => {
            std::fs::read_to_string(path).expect("SORCERER_BENCH_FILE is a readable UTF-8 file")
        }
        _ => generated(),
    }
}

/// The same file on every run: function `n` has a body that depends only on `n`.
fn generated() -> String {
    (0..GENERATED_FUNCTIONS).map(function_text).collect()
}

/// A function of seven lines and a blank one, with a few statements and a branch that vary by
/// `n`.
fn function_text(n: usize) -> String {
    let multiplier = n % 13 + 2;
    let limit = n % 7 + 3;
    let branch = match n % 3 {
        0 => format!("total = total.wrapping_add(values[{}]);", n % 4),
        1 => format!("total ^= (total >> {}) + {n};", n % 5 + 1),
        _ => format!("total = total.saturating_sub({});", n % 11 + 1),
    };
    format!(
        "pub fn step_{n}(input: u64, values: &[u64; 4]) -> u64 {{\n\
         \x20   let mut total = input.wrapping_mul({multiplier});\n\
         \x20   for round in 0..{limit} {{\n\
         \x20       if total % {limit} == round {{ {branch} }}\n\
         \x20   }}\n\
         \x20   total\n\
         }}\n\n"
    )
}
