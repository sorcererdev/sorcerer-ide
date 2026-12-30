//! What a client says it is, kept safe to print.

/// The name and version a coding agent gives when it connects, such as `claude-code` and
/// `2.1.337`.
///
/// The text comes from outside and `sessions` prints it in a terminal, so [`Client::cleaned`]
/// is the way to make one. The core itself names the session of a program that it started.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Client {
    name: String,
    version: String,
}

/// The longest a name or a version is kept, in characters.
const LONGEST_PART: usize = 64;

impl Client {
    /// A client from what it said, with each part cleaned: anything that is not a letter, a
    /// digit, a dot, a dash or a space is dropped, then the first 64 characters are kept. Letters
    /// and digits of any script are kept: `café` stays `café`.
    ///
    /// ```
    /// use sorcerer_ide::agents::Client;
    /// let client = Client::cleaned("claude\u{1b}[31m-code", "2.1.337");
    /// assert_eq!(client.name(), "claude31m-code");
    /// assert_eq!(client.version(), "2.1.337");
    /// assert_eq!(Client::cleaned(&"a".repeat(100), "1").name().len(), 64);
    /// ```
    pub fn cleaned(name: &str, version: &str) -> Client {
        Client {
            name: cleaned_part(name),
            version: cleaned_part(version),
        }
    }

    /// A session that the core has its own name for, such as `task 2  make now monotonic`. The words of a person stay as
    /// they typed them, but for control characters, which a terminal would obey.
    pub(in crate::agents) fn named_by_the_core(name: &str) -> Client {
        Client {
            name: name.chars().filter(|letter| !letter.is_control()).collect(),
            version: String::new(),
        }
    }

    /// The name, cleaned.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The version, cleaned.
    pub fn version(&self) -> &str {
        &self.version
    }

    /// The name and the version with a space between, trimmed; `None` when that leaves nothing.
    ///
    /// ```
    /// use sorcerer_ide::agents::Client;
    /// assert_eq!(
    ///     Client::cleaned("claude-code", "2.1.337").in_one_line().as_deref(),
    ///     Some("claude-code 2.1.337")
    /// );
    /// assert_eq!(Client::cleaned("", "").in_one_line(), None);
    /// ```
    pub fn in_one_line(&self) -> Option<String> {
        let line = format!("{} {}", self.name, self.version);
        let line = line.trim();
        (!line.is_empty()).then(|| line.to_string())
    }
}

fn cleaned_part(text: &str) -> String {
    text.chars()
        .filter(|letter| is_safe_to_print(*letter))
        .take(LONGEST_PART)
        .collect()
}

fn is_safe_to_print(letter: char) -> bool {
    letter.is_alphanumeric() || matches!(letter, '.' | '-' | ' ')
}
