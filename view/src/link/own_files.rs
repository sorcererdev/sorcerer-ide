//! The files that a person writes for this program, `keys.toml` with their mapping and `window.toml` with the settings
//! of the window. They are in the folder `sorcerer-ide` of the person's folder for settings.

use std::ffi::OsStr;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

/// Where the file named `file_name` is. `config_home` is `$XDG_CONFIG_HOME`, `home` is `$HOME` and `app_data`
/// is `%APPDATA%`, which is given on Windows only and then decides alone. An empty one counts as not
/// set. A folder's name need not be UTF-8.
///
/// With a `config_home` of `/c` the file `keys.toml` is `/c/sorcerer-ide/keys.toml`; with only a `home` of
/// `/h` it is `/h/.config/sorcerer-ide/keys.toml`. `None` when none of the three is set.
pub fn own_file_path(
    file_name: &str,
    config_home: Option<&OsStr>,
    home: Option<&OsStr>,
    app_data: Option<&OsStr>,
) -> Option<PathBuf> {
    let folder = folder_of(app_data)
        .or_else(|| folder_of(config_home))
        .or_else(|| Some(folder_of(home)?.join(".config")))?;
    Some(folder.join("sorcerer-ide").join(file_name))
}

/// The text of the file at `path`. `None` when there is no file. One that cannot be read, or is
/// not UTF-8, gives an `Err` with a notice to show, such as `keys.toml cannot be read: ` and the
/// reason. It names no line, since there is no text to count lines in.
pub fn own_file_text_at(path: &Path) -> Option<Result<String, String>> {
    match std::fs::read_to_string(path) {
        Ok(text) => Some(Ok(text)),
        Err(error) if error.kind() == ErrorKind::NotFound => None,
        Err(error) => Some(Err(unreadable_text(path, &error))),
    }
}

/// The text of the person's file named `file_name`, found by the environment. `None` and `Err` are as for
/// `own_file_text_at`.
pub fn own_file_text(file_name: &str) -> Option<Result<String, String>> {
    let path = if cfg!(windows) {
        let app_data = std::env::var_os("APPDATA");
        own_file_path(file_name, None, None, app_data.as_deref())
    } else {
        let config_home = std::env::var_os("XDG_CONFIG_HOME");
        let home = std::env::var_os("HOME");
        own_file_path(file_name, config_home.as_deref(), home.as_deref(), None)
    };
    own_file_text_at(&path?)
}

fn folder_of(value: Option<&OsStr>) -> Option<PathBuf> {
    value.filter(|folder| !folder.is_empty()).map(PathBuf::from)
}

fn unreadable_text(path: &Path, error: &std::io::Error) -> String {
    let file_name = path.file_name().unwrap_or_default().to_string_lossy();
    format!("{file_name} cannot be read: {error}")
}
