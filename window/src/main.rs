#[cfg(target_os = "macos")]
fn main() -> std::process::ExitCode {
    sorcerer_ide_window::start::start(std::env::args().nth(1))
}

#[cfg(not(target_os = "macos"))]
fn main() -> std::process::ExitCode {
    eprintln!("sorcerer-ide-window runs on macOS only for now");
    std::process::ExitCode::from(2)
}
