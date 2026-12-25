#[cfg(target_os = "macos")]
fn main() -> std::process::ExitCode {
    match std::env::args_os()
        .nth(1)
        .map(std::ffi::OsString::into_string)
    {
        None => sorcerer_ide_window::start::start(None),
        Some(Ok(typed)) => sorcerer_ide_window::start::start(Some(typed)),
        Some(Err(_)) => {
            eprintln!("sorcerer-ide-window: the file name is not valid text (UTF-8)");
            std::process::ExitCode::from(2)
        }
    }
}

#[cfg(not(target_os = "macos"))]
fn main() -> std::process::ExitCode {
    eprintln!("sorcerer-ide-window runs on macOS only for now");
    std::process::ExitCode::from(2)
}
