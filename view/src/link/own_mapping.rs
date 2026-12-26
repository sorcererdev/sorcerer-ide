//! The person's own mapping, which is the file `sorcerer-ide/keys.toml` in their folder for
//! settings.

use std::ffi::OsStr;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

/// Where the file is. `config_home` is `$XDG_CONFIG_HOME`, `home` is `$HOME` and `app_data` is
/// `%APPDATA%`, which is given on Windows only and then decides alone. An empty one counts as not
/// set. A folder's name need not be UTF-8.
///
/// With a `config_home` of `/c` the file is `/c/sorcerer-ide/keys.toml`; with only a `home` of
/// `/h` it is `/h/.config/sorcerer-ide/keys.toml`. `None` when none of the three is set.
pub fn own_mapping_path(
    config_home: Option<&OsStr>,
    home: Option<&OsStr>,
    app_data: Option<&OsStr>,
) -> Option<PathBuf> {
    let folder = folder_of(app_data)
        .or_else(|| folder_of(config_home))
        .or_else(|| Some(folder_of(home)?.join(".config")))?;
    Some(folder.join("sorcerer-ide").join("keys.toml"))
}

/// The text of the file at `path`. `None` when there is no file. One that cannot be read, or is
/// not UTF-8, gives an `Err` with a notice to show, such as `keys.toml cannot be read: ` and the
/// reason. It names no line, since there is no text to count lines in.
pub fn own_mapping_text_at(path: &Path) -> Option<Result<String, String>> {
    match std::fs::read_to_string(path) {
        Ok(text) => Some(Ok(text)),
        Err(error) if error.kind() == ErrorKind::NotFound => None,
        Err(error) => Some(Err(format!("keys.toml cannot be read: {error}"))),
    }
}

/// The text of the person's file, found by the environment. `None` and `Err` are as for
/// `own_mapping_text_at`.
pub fn own_mapping_text() -> Option<Result<String, String>> {
    let path = if cfg!(windows) {
        own_mapping_path(None, None, std::env::var_os("APPDATA").as_deref())
    } else {
        let config_home = std::env::var_os("XDG_CONFIG_HOME");
        let home = std::env::var_os("HOME");
        own_mapping_path(config_home.as_deref(), home.as_deref(), None)
    };
    own_mapping_text_at(&path?)
}

fn folder_of(value: Option<&OsStr>) -> Option<PathBuf> {
    value.filter(|folder| !folder.is_empty()).map(PathBuf::from)
}
