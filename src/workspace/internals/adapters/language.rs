//! The languages the tree-sitter parser reads: which files are of each, its grammar, and what it
//! says of the lines its nodes stand on.

use crate::workspace::internals::domain::file_path::FilePath;
use crate::workspace::internals::domain::line_facts::{
    DefinitionKind, Indent, LineFacts, NameStands, NamesThoseInside, NodeEnds,
};

/// A language the parser has a grammar for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Language {
    Rust,
    Toml,
    Markdown,
    Json,
    Yaml,
}

impl Language {
    /// The language a file's name ends with: YAML for `ci.yml` and `ci.yaml`. `None` for any other
    /// name, such as `LICENSE` or `notes.txt`.
    pub fn of(file: &FilePath) -> Option<Language> {
        let (_, ending) = file.as_str().rsplit_once('.')?;
        match ending {
            "rs" => Some(Language::Rust),
            "toml" => Some(Language::Toml),
            "md" => Some(Language::Markdown),
            "json" => Some(Language::Json),
            "yml" | "yaml" => Some(Language::Yaml),
            _ => None,
        }
    }

    /// The grammar tree-sitter reads the language with. Markdown's is the grammar of blocks alone:
    /// a paragraph is a node, and the words in it are not.
    pub fn grammar(self) -> tree_sitter::Language {
        match self {
            Language::Rust => tree_sitter_rust::LANGUAGE.into(),
            Language::Toml => tree_sitter_toml_ng::LANGUAGE.into(),
            Language::Markdown => tree_sitter_md::LANGUAGE.into(),
            Language::Json => tree_sitter_json::LANGUAGE.into(),
            Language::Yaml => tree_sitter_yaml::LANGUAGE.into(),
        }
    }

    /// Which nodes belong to the node below them, and what may follow a node on its line. Nothing
    /// does in Markdown: a comment there, `<!-- why -->`, is a block like any other.
    pub fn line_facts(self) -> LineFacts {
        match self {
            Language::Rust => RUST_LINE_FACTS,
            Language::Toml => LineFacts {
                separator: Some(','),
                definition_kinds: &TOML_DEFINITIONS,
                ..LINE_FACTS_OF_COMMENTS
            },
            Language::Json => LineFacts {
                separator: Some(','),
                ..LINE_FACTS_OF_COMMENTS
            },
            Language::Yaml => LineFacts {
                indent: Indent::SaysWhatALineIsPartOf,
                kinds_that_hold_nothing: &["document", "block_sequence_item"],
                ..LINE_FACTS_OF_COMMENTS
            },
            Language::Markdown => LineFacts {
                blank_line_beside_all_but: Some(&MARKDOWN_LINES_OF_A_BLOCK),
                block_edge_kinds: &["fenced_code_block_delimiter"],
                definition_kinds: &MARKDOWN_DEFINITIONS,
                ..LineFacts::default()
            },
        }
    }
}

/// The Markdown nodes that are lines of a list or a table, which a blank line would part, or of a
/// code block, where it would be code. A cell has a line to itself only when it is all of its row.
const MARKDOWN_LINES_OF_A_BLOCK: [&str; 7] = [
    "list_item",
    "pipe_table_header",
    "pipe_table_delimiter_row",
    "pipe_table_row",
    "pipe_table_delimiter_cell",
    "pipe_table_cell",
    "code_fence_content",
];

/// An inner attribute, `#![allow(dead_code)]`, is of the kind `inner_attribute_item`, so it leads
/// nothing; an inner doc comment is of the same kind as any other comment, so only its start
/// tells it apart.
const RUST_LINE_FACTS: LineFacts = LineFacts {
    leading_kinds: &["attribute_item", "line_comment", "block_comment"],
    inner_comment_starts: &["//!", "/*!"],
    inner_attribute_kinds: &["inner_attribute_item"],
    trailing_kinds: &["line_comment", "block_comment"],
    doc_comment_starts: &["///", "/**", "//!", "/*!"],
    separator: Some(','),
    blank_line_beside_all_but: None,
    block_edge_kinds: &[],
    node_ends: NodeEnds::MayTakeInALineEnd,
    indent: Indent::Free,
    kinds_that_hold_nothing: &[],
    definition_kinds: &RUST_DEFINITIONS,
};

/// The facts of a language whose comments are all of one sort, as `# why` is in TOML and YAML.
const LINE_FACTS_OF_COMMENTS: LineFacts = LineFacts {
    leading_kinds: &["comment"],
    inner_comment_starts: &[],
    inner_attribute_kinds: &[],
    trailing_kinds: &["comment"],
    doc_comment_starts: &[],
    separator: None,
    blank_line_beside_all_but: None,
    block_edge_kinds: &[],
    node_ends: NodeEnds::AtTheirText,
    indent: Indent::Free,
    kinds_that_hold_nothing: &[],
    definition_kinds: &[],
};

/// The definitions of Rust. A call of a macro, a `use` and an `extern` block are none, and the signature of a
/// function in an `extern` block or a trait is one.
const RUST_DEFINITIONS: [DefinitionKind; 13] = [
    named("function_item", "fn", FUNCTION_NAMES),
    named("function_signature_item", "fn", FUNCTION_NAMES),
    named("struct_item", "struct", TYPE_NAMES),
    named("enum_item", "enum", TYPE_NAMES),
    named("union_item", "union", TYPE_NAMES),
    named("trait_item", "trait", TYPE_NAMES),
    DefinitionKind {
        node: "impl_item",
        word: "impl",
        name: NameStands::BetweenChildren {
            after: "type_parameters",
            before: BELOW_THE_TYPE_OF_AN_IMPL,
        },
        names_those_inside: NamesThoseInside::ByTheTypeBefore(BELOW_THE_TYPE_OF_AN_IMPL),
    },
    named("mod_item", "mod", NAMES),
    named("const_item", "const", NAMES),
    named("static_item", "static", NAMES),
    named("type_item", "type", TYPE_NAMES),
    named("associated_type", "type", TYPE_NAMES),
    named("macro_definition", "macro", NAMES),
];

const NAMES: &[&str] = &["identifier"];
const TYPE_NAMES: &[&str] = &["type_identifier"];
/// Inside a macro a function may be called `$name`.
const FUNCTION_NAMES: &[&str] = &["identifier", "metavariable"];
/// What stands after `Clock for FixedClock` in an `impl`.
const BELOW_THE_TYPE_OF_AN_IMPL: &[&str] = &["where_clause", "declaration_list"];

const TOML_DEFINITIONS: [DefinitionKind; 2] = [
    DefinitionKind {
        node: "table",
        word: "table",
        name: NameStands::InBrackets,
        names_those_inside: NamesThoseInside::NotAtAll,
    },
    DefinitionKind {
        node: "table_array_element",
        word: "table",
        name: NameStands::InBrackets,
        names_those_inside: NamesThoseInside::NotAtAll,
    },
];

const MARKDOWN_DEFINITIONS: [DefinitionKind; 1] = [DefinitionKind {
    node: "section",
    word: "section",
    name: NameStands::InAHeading("atx_heading"),
    names_those_inside: NamesThoseInside::NotAtAll,
}];

/// A kind of node whose name is the first node of one of `names` directly inside it.
const fn named(
    node: &'static str,
    word: &'static str,
    names: &'static [&'static str],
) -> DefinitionKind {
    DefinitionKind {
        node,
        word,
        name: NameStands::InAChild(names),
        names_those_inside: NamesThoseInside::ByItsName,
    }
}
