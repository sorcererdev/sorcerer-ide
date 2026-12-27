#[cfg(target_os = "macos")]
fn main() -> std::process::ExitCode {
    let arguments: Result<Vec<String>, _> = std::env::args_os()
        .skip(1)
        .map(std::ffi::OsString::into_string)
        .collect();
    match arguments {
        Ok(arguments) => sorcerer_ide_window::start::run(&arguments),
        Err(_) => {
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
