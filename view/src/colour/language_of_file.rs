//! The language a file is coloured as, chosen by the ending of its name.

use std::path::Path;

/// A language the view can colour, each with a grammar of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Language {
    Rust,
    Toml,
    Json,
    Markdown,
    Yaml,
}

/// The language of `file`, by the ending of its name: `rs`, `toml`, `json`, `md`, `yml` or
/// `yaml`. A file with any other ending, or none, has no language and is not coloured.
///
/// ```
/// use sorcerer_ide_view::colour::language_of_file::{Language, language_of_file};
/// assert_eq!(language_of_file("src/platform/adapters/fixed_clock.rs"), Some(Language::Rust));
/// assert_eq!(language_of_file("Cargo.toml"), Some(Language::Toml));
/// assert_eq!(language_of_file("LICENSE"), None);
/// ```
pub fn language_of_file(file: &str) -> Option<Language> {
    match Path::new(file).extension()?.to_str()? {
        "rs" => Some(Language::Rust),
        "toml" => Some(Language::Toml),
        "json" => Some(Language::Json),
        "md" => Some(Language::Markdown),
        "yml" | "yaml" => Some(Language::Yaml),
        _ => None,
    }
}
