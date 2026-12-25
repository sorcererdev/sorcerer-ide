#[cfg(target_os = "macos")]
fn main() {}

#[cfg(not(target_os = "macos"))]
fn main() -> std::process::ExitCode {
    eprintln!("sorcerer-ide-window runs on macOS only for now");
    std::process::ExitCode::from(2)
}
