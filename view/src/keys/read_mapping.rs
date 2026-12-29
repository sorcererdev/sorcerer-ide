//! Reading a mapping from the text of its file, and checking it whole.
//!
//! The file is TOML: a `name`, a `parent` or both, `context.<name> = [values]`,
//! `names.<short> = "<action>"`, and `[[layer]]` tables with a `when`, the five settings and the
//! bindings (`keys."<sequence>"`, `click`, `drag`, `wheel`). A binding is the text of an action,
//! a list of them, or `false`, or a table of that and a name for the list of keys:
//! `{ do = "save", name = "save it" }`. The same is read when a table is written out in full
//! (`[context]`, `[layer.keys]`).
//!
//! Every action is in the registry with arguments that fit, every condition names a context and a
//! value that exist, every key name is known. The first fault found stops the reading and gives
//! its line: `keys."escpe" = "quit"` on line 12 is `line: 12` and a text naming `escpe`.

use std::collections::BTreeMap;
use std::ops::Range;

use toml::Spanned;
use toml::de::{DeString, DeTable, DeValue};

use crate::actions::action::Action;
use crate::frame::CursorShape;
use crate::keys::built_in::editor_contexts;
use crate::keys::condition::{Condition, Test};
use crate::keys::key::Key;
use crate::keys::mapping::{
    Binding, Bound, Covers, DeclaredContext, Layer, Mapping, Moves, OwnParts, Rests, Settings,
    Step, Typed,
};

/// What is wrong with a mapping's text, and the line (counted from 1) it is on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MappingFault {
    pub line: usize,
    pub text: String,
}

/// Reads a mapping from `text`. `parent_named` gives the mapping a `parent` names, or `None`
/// when there is none of that name.
///
/// A file with `name = "mine"` and `parent = "base"` is a mapping whose layers are those of the
/// mapping named `base`, followed by its own. Without the `name` it is named `base` too. A file
/// with no `parent` must have a `name`.
pub fn read_mapping(
    text: &str,
    parent_named: &dyn Fn(&str) -> Option<Mapping>,
) -> Result<Mapping, MappingFault> {
    let reader = Reader { text };
    let document = DeTable::parse(text).map_err(|error| reader.fault_of_parsing(&error))?;
    let table = document.get_ref();
    reader.refuse_unknown_keys(table, &TOP_KEYS, "a mapping")?;
    let own_name = reader.own_name_of(table)?;
    let parent = reader.parent_of(table, parent_named)?;
    let name = reader.name_of(own_name, parent.as_ref())?;
    let parents_contexts = parent.as_ref().map_or(&[][..], Mapping::contexts);
    let contexts = reader.contexts_of(table, parents_contexts)?;
    let known = Known::of(parents_contexts, &contexts);
    let names = reader.names_of(table, &known)?;
    let layers = reader.layers_of(table, &known)?;
    let own = OwnParts {
        contexts,
        names,
        layers,
    };
    Ok(Mapping::new(parent, name, own))
}

const TOP_KEYS: [&str; 5] = ["name", "parent", "context", "names", "layer"];

const LAYER_KEYS: [&str; 10] = [
    "when",
    "cursor",
    "rests",
    "selection",
    "move",
    "typed",
    "keys",
    "click",
    "drag",
    "wheel",
];

/// The keys of a binding that is written as a table.
const NAMED_BINDING_KEYS: [&str; 2] = ["do", "name"];

const CURSORS: [(&str, CursorShape); 2] =
    [("bar", CursorShape::Bar), ("block", CursorShape::Block)];

const RESTS: [(&str, Rests); 2] = [
    ("anywhere", Rests::Anywhere),
    ("on_a_character", Rests::OnACharacter),
];

const COVERS: [(&str, Covers); 3] = [
    ("between", Covers::Between),
    ("with_its_ends", Covers::WithItsEnds),
    ("whole_lines", Covers::WholeLines),
];

const MOVES: [(&str, Moves); 2] = [
    ("collapses", Moves::Collapses),
    ("keeps_the_anchor", Moves::KeepsTheAnchor),
];

const TYPED: [(&str, Typed); 2] = [
    ("nowhere", Typed::Nowhere),
    ("into_the_text", Typed::IntoTheText),
];

/// The bindings that are the pointer's, and the step each is.
const POINTER_BINDINGS: [(&str, Step); 3] = [
    ("click", Step::Click),
    ("drag", Step::Drag),
    ("wheel", Step::Wheel),
];

type TomlKey<'t> = Spanned<DeString<'t>>;
type TomlValue<'t> = Spanned<DeValue<'t>>;

/// The contexts a condition or a `set` may name: the editor's and the mapping's, its parent's
/// included.
struct Known {
    editor: Vec<DeclaredContext>,
    mapping: Vec<DeclaredContext>,
}

impl Known {
    fn of(parents: &[DeclaredContext], own: &[DeclaredContext]) -> Known {
        Known {
            editor: editor_contexts(),
            mapping: [parents, own].concat(),
        }
    }

    fn check_condition(&self, condition: &Condition) -> Result<(), String> {
        let value_is_there = |test: &Test| self.check_value(&test.context, &test.value);
        condition.tests().iter().try_for_each(value_is_there)
    }

    /// A `set` names a context of the mapping, never one of the editor's, and a value it has.
    fn check_set(&self, action: &Action) -> Result<(), String> {
        let Action::Set { context, value } = action else {
            return Ok(());
        };
        if self.editor.iter().any(|own| own.name == *context) {
            return Err(format!(
                "`{context}` is a context of the editor, which a mapping cannot set"
            ));
        }
        self.check_value(context, value)
    }

    fn check_value(&self, context: &str, value: &str) -> Result<(), String> {
        let declared = self
            .editor
            .iter()
            .chain(&self.mapping)
            .find(|declared| declared.name == context)
            .ok_or_else(|| format!("no context named `{context}` is declared"))?;
        if declared.values.iter().any(|candidate| candidate == value) {
            return Ok(());
        }
        Err(format!(
            "the context `{context}` has no value `{value}`, only {}",
            declared.values.join(", ")
        ))
    }
}

struct Reader<'t> {
    text: &'t str,
}

impl Reader<'_> {
    fn own_name_of(&self, table: &DeTable) -> Result<Option<String>, MappingFault> {
        let Some((_, value)) = entry(table, "name") else {
            return Ok(None);
        };
        match self.text_of(value)? {
            "" => Err(self.fault_at(value.span(), "the `name` is empty".to_string())),
            name => Ok(Some(name.to_string())),
        }
    }

    /// The mapping's own name, or else its parent's. With neither it is a fault.
    fn name_of(
        &self,
        own: Option<String>,
        parent: Option<&Mapping>,
    ) -> Result<String, MappingFault> {
        own.or_else(|| parent.map(|parent| parent.name().to_string()))
            .ok_or_else(|| self.fault_on_line(1, "the mapping has no `name`"))
    }

    fn parent_of(
        &self,
        table: &DeTable,
        parent_named: &dyn Fn(&str) -> Option<Mapping>,
    ) -> Result<Option<Mapping>, MappingFault> {
        let Some((_, value)) = entry(table, "parent") else {
            return Ok(None);
        };
        let name = self.text_of(value)?;
        parent_named(name)
            .map(Some)
            .ok_or_else(|| self.fault_at(value.span(), format!("no mapping named `{name}`")))
    }

    fn contexts_of(
        &self,
        table: &DeTable,
        parents: &[DeclaredContext],
    ) -> Result<Vec<DeclaredContext>, MappingFault> {
        let Some((_, value)) = entry(table, "context") else {
            return Ok(Vec::new());
        };
        self.table_in(value)?
            .iter()
            .map(|(key, values)| self.context_of(key, values, parents))
            .collect()
    }

    fn context_of(
        &self,
        key: &TomlKey,
        value: &TomlValue,
        parents: &[DeclaredContext],
    ) -> Result<DeclaredContext, MappingFault> {
        let name = word_of(key);
        if !can_be_tested(name) {
            return Err(self.fault_at(key.span(), not_testable_text("a context name", name)));
        }
        if editor_contexts().iter().any(|editor| editor.name == name) {
            return Err(self.fault_at(
                key.span(),
                format!("`{name}` is a context of the editor and cannot be declared"),
            ));
        }
        if parents.iter().any(|parent| parent.name == name) {
            return Err(self.fault_at(
                key.span(),
                format!("the parent already declares the context `{name}`"),
            ));
        }
        let values = self.values_of_context(name, value)?;
        Ok(DeclaredContext {
            name: name.to_string(),
            values,
        })
    }

    fn values_of_context(
        &self,
        name: &str,
        value: &TomlValue,
    ) -> Result<Vec<String>, MappingFault> {
        let Some(array) = value.get_ref().as_array() else {
            return Err(self.fault_at(
                value.span(),
                format!("the values of `{name}` are a list of text"),
            ));
        };
        let values = array
            .iter()
            .map(|each| self.value_of_context(each))
            .collect::<Result<Vec<_>, _>>()?;
        if values.is_empty() {
            return Err(self.fault_at(value.span(), format!("`{name}` has no values")));
        }
        match values
            .iter()
            .enumerate()
            .find(|(at, each)| values[..*at].contains(each))
        {
            Some((_, twice)) => Err(self.fault_at(
                value.span(),
                format!("`{name}` has the value `{twice}` twice"),
            )),
            None => Ok(values),
        }
    }

    fn value_of_context(&self, value: &TomlValue) -> Result<String, MappingFault> {
        let word = self.text_of(value)?;
        if !can_be_tested(word) {
            return Err(self.fault_at(value.span(), not_testable_text("a value", word)));
        }
        Ok(word.to_string())
    }

    fn names_of(
        &self,
        table: &DeTable,
        known: &Known,
    ) -> Result<BTreeMap<String, String>, MappingFault> {
        let Some((_, value)) = entry(table, "names") else {
            return Ok(BTreeMap::new());
        };
        self.table_in(value)?
            .iter()
            .map(|(short, action)| self.short_name_of(short, action, known))
            .collect()
    }

    fn short_name_of(
        &self,
        short: &TomlKey,
        value: &TomlValue,
        known: &Known,
    ) -> Result<(String, String), MappingFault> {
        let word = word_of(short);
        if word.is_empty() || word.contains(char::is_whitespace) {
            return Err(self.fault_at(short.span(), "a short name is one word".to_string()));
        }
        let text = self.text_of(value)?;
        let action = self.action_of(text, value.span(), known)?;
        if action.wants_a_character() {
            return Err(self.fault_at(
                value.span(),
                format!("`{text}` wants a character, which a short name cannot give"),
            ));
        }
        Ok((word.to_string(), text.to_string()))
    }

    fn layers_of(&self, table: &DeTable, known: &Known) -> Result<Vec<Layer>, MappingFault> {
        let Some((_, value)) = entry(table, "layer") else {
            return Ok(Vec::new());
        };
        let Some(array) = value.get_ref().as_array() else {
            return Err(self.fault_at(
                value.span(),
                "the layers are `[[layer]]` tables".to_string(),
            ));
        };
        array
            .iter()
            .map(|layer| self.layer_of(self.table_in(layer)?, known))
            .collect()
    }

    fn layer_of(&self, table: &DeTable, known: &Known) -> Result<Layer, MappingFault> {
        self.refuse_unknown_keys(table, &LAYER_KEYS, "a layer")?;
        Ok(Layer {
            when: self.when_of(table, known)?,
            settings: self.settings_of(table)?,
            bindings: self.bindings_of(table, known)?,
        })
    }

    fn when_of(&self, table: &DeTable, known: &Known) -> Result<Condition, MappingFault> {
        let Some((_, value)) = entry(table, "when") else {
            return Ok(Condition::default());
        };
        let fault = |text: String| self.fault_at(value.span(), text);
        let condition = Condition::of_text(self.text_of(value)?).map_err(fault)?;
        known.check_condition(&condition).map_err(fault)?;
        Ok(condition)
    }

    fn settings_of(&self, table: &DeTable) -> Result<Settings, MappingFault> {
        Ok(Settings {
            cursor: self.setting(table, "cursor", &CURSORS)?,
            rests: self.setting(table, "rests", &RESTS)?,
            selection: self.setting(table, "selection", &COVERS)?,
            moves: self.setting(table, "move", &MOVES)?,
            typed: self.setting(table, "typed", &TYPED)?,
        })
    }

    fn setting<T: Copy>(
        &self,
        table: &DeTable,
        key: &str,
        words: &[(&str, T)],
    ) -> Result<Option<T>, MappingFault> {
        let Some((_, value)) = entry(table, key) else {
            return Ok(None);
        };
        let text = self.text_of(value)?;
        match words.iter().find(|(word, _)| *word == text) {
            Some((_, found)) => Ok(Some(*found)),
            None => {
                let all: Vec<&str> = words.iter().map(|(word, _)| *word).collect();
                Err(self.fault_at(
                    value.span(),
                    format!(
                        "`{text}` is not a value of `{key}`, only {}",
                        all.join(", ")
                    ),
                ))
            }
        }
    }

    /// The bindings of a layer, in the order of the file (the table itself is sorted by key).
    fn bindings_of(&self, table: &DeTable, known: &Known) -> Result<Vec<Binding>, MappingFault> {
        let mut found = self.keyed_bindings_of(table, known)?;
        for (word, step) in POINTER_BINDINGS {
            if let Some((key, value)) = entry(table, word) {
                let binding = self.binding_of(vec![step], value, known)?;
                found.push((key.span().start, binding));
            }
        }
        found.sort_by_key(|(start, _)| *start);
        self.refuse_repeated_sequences(&found)?;
        Ok(found.into_iter().map(|(_, binding)| binding).collect())
    }

    /// Two spellings of one sequence (`"g g"` and `"g  g"`) in a layer: the later one could never
    /// be told from the first, so it is a fault that names the line of the first.
    fn refuse_repeated_sequences(&self, found: &[(usize, Binding)]) -> Result<(), MappingFault> {
        for (at, (start, binding)) in found.iter().enumerate() {
            let first = found[..at]
                .iter()
                .find(|(_, earlier)| earlier.sequence == binding.sequence);
            if let Some((first_start, _)) = first {
                let text = format!(
                    "these keys are already bound on line {}",
                    self.line_at(*first_start)
                );
                return Err(self.fault_at(*start..*start, text));
            }
        }
        Ok(())
    }

    fn keyed_bindings_of(
        &self,
        table: &DeTable,
        known: &Known,
    ) -> Result<Vec<(usize, Binding)>, MappingFault> {
        let Some((_, keys)) = entry(table, "keys") else {
            return Ok(Vec::new());
        };
        self.table_in(keys)?
            .iter()
            .map(|(key, value)| {
                let binding = self.binding_of(self.sequence_of(key)?, value, known)?;
                Ok((key.span().start, binding))
            })
            .collect()
    }

    fn sequence_of(&self, key: &TomlKey) -> Result<Vec<Step>, MappingFault> {
        let words: Vec<&str> = word_of(key).split_whitespace().collect();
        if words.is_empty() {
            return Err(self.fault_at(key.span(), "a binding needs a key".to_string()));
        }
        let last = words.len() - 1;
        words
            .iter()
            .enumerate()
            .map(|(at, word)| self.step_of(word, at == last, key.span()))
            .collect()
    }

    fn step_of(&self, word: &str, is_last: bool, span: Range<usize>) -> Result<Step, MappingFault> {
        match (word, is_last) {
            ("<character>", true) => Ok(Step::AnyCharacter),
            ("<character>", false) => {
                Err(self.fault_at(span, "`<character>` can only end a sequence".to_string()))
            }
            _ => Key::of_spelling(word)
                .map(Step::Key)
                .map_err(|text| self.fault_at(span, text)),
        }
    }

    fn binding_of(
        &self,
        sequence: Vec<Step>,
        value: &TomlValue,
        known: &Known,
    ) -> Result<Binding, MappingFault> {
        let (does, name) = self.does_and_name_of(value)?;
        let bound = self.bound_of(does, known)?;
        self.check_the_character(&sequence, &bound, does.span())?;
        Ok(Binding {
            sequence,
            bound,
            name,
        })
    }

    /// What a binding does, and its name if it has one: `{ do = "save", name = "save it" }` gives `"save"` and
    /// `save it`. One that is not written as a table is all of what it does, and has no name.
    fn does_and_name_of<'v, 't>(
        &self,
        value: &'v TomlValue<'t>,
    ) -> Result<(&'v TomlValue<'t>, Option<String>), MappingFault> {
        let Some(table) = value.get_ref().as_table() else {
            return Ok((value, None));
        };
        self.refuse_unknown_keys(table, &NAMED_BINDING_KEYS, "a binding")?;
        let Some((_, does)) = entry(table, "do") else {
            let text = "a binding written as a table has a `do`, which says what the keys do";
            return Err(self.fault_at(value.span(), text.to_string()));
        };
        let Some((_, name)) = entry(table, "name") else {
            return Ok((does, None));
        };
        if does.get_ref().as_bool() == Some(false) {
            let text = "a binding to `false` does nothing, so it has no name";
            return Err(self.fault_at(name.span(), text.to_string()));
        }
        Ok((does, Some(self.name_of_a_binding(name)?)))
    }

    /// The name is painted on one row, so it is one line, with something on it to read.
    fn name_of_a_binding(&self, value: &TomlValue) -> Result<String, MappingFault> {
        let name = self.text_of(value)?;
        if name.trim().is_empty() {
            let text = "the name of a binding is empty";
            return Err(self.fault_at(value.span(), text.to_string()));
        }
        if name.contains(char::is_control) {
            let text = "the name of a binding is one line, with no tab in it";
            return Err(self.fault_at(value.span(), text.to_string()));
        }
        Ok(name.to_string())
    }

    fn bound_of(&self, value: &TomlValue, known: &Known) -> Result<Bound, MappingFault> {
        match value.get_ref() {
            DeValue::Boolean(false) => Ok(Bound::Nothing),
            DeValue::String(text) => Ok(Bound::Actions(vec![self.action_of(
                text,
                value.span(),
                known,
            )?])),
            DeValue::Array(list) if !list.is_empty() => list
                .iter()
                .map(|each| self.action_of(self.text_of(each)?, each.span(), known))
                .collect::<Result<Vec<_>, _>>()
                .map(Bound::Actions),
            _ => Err(self.fault_at(
                value.span(),
                "a binding is the text of an action, a list of them, or `false`".to_string(),
            )),
        }
    }

    fn action_of(
        &self,
        text: &str,
        span: Range<usize>,
        known: &Known,
    ) -> Result<Action, MappingFault> {
        Action::of_text(text)
            .and_then(|action| known.check_set(&action).map(|()| action))
            .map_err(|fault| self.fault_at(span, fault))
    }

    /// An action that wants a character is bound to a sequence that ends in `<character>`, and
    /// only then.
    fn check_the_character(
        &self,
        sequence: &[Step],
        bound: &Bound,
        span: Range<usize>,
    ) -> Result<(), MappingFault> {
        let Bound::Actions(actions) = bound else {
            return Ok(());
        };
        let ends_in_character = sequence.last() == Some(&Step::AnyCharacter);
        let wanting = actions.iter().find(|action| action.wants_a_character());
        match (wanting, ends_in_character) {
            (Some(action), false) => Err(self.fault_at(
                span,
                format!(
                    "`{}` wants a character: end the keys with `<character>`",
                    action.text()
                ),
            )),
            (None, true) => Err(self.fault_at(
                span,
                "no action here takes the character `<character>` gives".to_string(),
            )),
            _ => Ok(()),
        }
    }

    fn refuse_unknown_keys(
        &self,
        table: &DeTable,
        allowed: &[&str],
        what: &str,
    ) -> Result<(), MappingFault> {
        match table
            .iter()
            .find(|(key, _)| !allowed.contains(&word_of(key)))
        {
            None => Ok(()),
            Some((key, _)) => Err(self.fault_at(
                key.span(),
                format!(
                    "{what} has no key `{}`, only {}",
                    word_of(key),
                    allowed.join(", ")
                ),
            )),
        }
    }

    fn text_of<'v>(&self, value: &'v TomlValue) -> Result<&'v str, MappingFault> {
        value.get_ref().as_str().ok_or_else(|| {
            let found = value.get_ref().type_str();
            self.fault_at(value.span(), format!("expected text, found {found}"))
        })
    }

    fn table_in<'v, 't>(&self, value: &'v TomlValue<'t>) -> Result<&'v DeTable<'t>, MappingFault> {
        value.get_ref().as_table().ok_or_else(|| {
            let found = value.get_ref().type_str();
            self.fault_at(value.span(), format!("expected a table, found {found}"))
        })
    }

    fn fault_of_parsing(&self, error: &toml::de::Error) -> MappingFault {
        let start = error.span().map_or(0, |span| span.start);
        self.fault_at(start..start, error.message().to_string())
    }

    fn fault_at(&self, span: Range<usize>, text: String) -> MappingFault {
        self.fault_on_line(self.line_at(span.start), &text)
    }

    /// The line, counted from 1, that the byte `start` of the text is on.
    fn line_at(&self, start: usize) -> usize {
        let before = &self.text.as_bytes()[..start.min(self.text.len())];
        1 + before.iter().filter(|byte| **byte == b'\n').count()
    }

    fn fault_on_line(&self, line: usize, text: &str) -> MappingFault {
        MappingFault {
            line,
            text: text.to_string(),
        }
    }
}

/// The entry of a table by its key, with the key (which knows its place in the text).
fn entry<'a, 't>(
    table: &'a DeTable<'t>,
    word: &str,
) -> Option<(&'a TomlKey<'t>, &'a TomlValue<'t>)> {
    table.iter().find(|(key, _)| word_of(key) == word)
}

fn word_of<'a>(key: &'a TomlKey) -> &'a str {
    key.get_ref()
}

/// Whether a context's name or value can be written in a condition: one word, and not `and`,
/// which joins tests.
fn can_be_tested(word: &str) -> bool {
    !word.is_empty() && !word.contains(char::is_whitespace) && word != "and"
}

fn not_testable_text(what: &str, word: &str) -> String {
    format!("{what} is one word, and not `and`, so that a condition can test it, but got `{word}`")
}
