//! Actions: the text form reads back, mistakes are named, and the registry has every action.

use sorcerer_ide_view::actions::action::{
    Action, AgentAction, End, Object, OperatorName, Pair, PaneAction, Place, Side, Sideways, Target,
};
use sorcerer_ide_view::actions::registry::{registry, sentence_of};
use sorcerer_ide_view::buffers::Buffer;

use sorcerer_ide_view::sorcerer_ide::protocol::messages::{WireDirection, WireToMake, WireWhat};

const PLAIN_TARGETS: [Target; 33] = [
    Target::Left,
    Target::Right,
    Target::LeftOrStay,
    Target::RightOrStay,
    Target::PastTheCharacter,
    Target::Up,
    Target::Down,
    Target::NextWordStart,
    Target::NextWordStartOrLineEnd,
    Target::NextWordStartOrLinesLeftBlank,
    Target::PreviousWordStart,
    Target::PreviousWordStartOrWholeLines,
    Target::PreviousWordStartOrLinesLeftBlank,
    Target::NextWordEnd,
    Target::NextWordEndOrStay,
    Target::NextWordEndOrLinesLeftBlank,
    Target::EndOfTheRun,
    Target::EndOfTheRunOrNextWordStart,
    Target::LineStart,
    Target::FirstNonBlank,
    Target::FirstNonBlankOrLineEnd,
    Target::LineEnd,
    Target::LineEndOrLinesLeftBlank,
    Target::FirstLine,
    Target::Line,
    Target::LastCharacterOfTheCount,
    Target::LastLineOfTheCount,
    Target::HalfWindowDown,
    Target::HalfWindowUp,
    Target::NextMatch,
    Target::PreviousMatch,
    Target::NextToReview,
    Target::PreviousToReview,
];

fn every_target() -> Vec<Target> {
    let mut targets = PLAIN_TARGETS.to_vec();
    targets.extend([
        Target::ToCharacter(None),
        Target::ToCharacter(Some('t')),
        Target::BeforeCharacter(None),
        Target::BeforeCharacter(Some(' ')),
    ]);
    targets
}

fn every_object() -> Vec<Object> {
    let pairs = [Pair::Round, Pair::Square, Pair::Curly, Pair::Quote];
    let mut objects = vec![
        Object::Line,
        Object::InsideWord,
        Object::InsideWordOrWholeLines,
        Object::InsideWordOrLinesLeftBlank,
        Object::AroundWord,
        Object::AroundWordOrLinesLeftBlank,
    ];
    for pair in pairs {
        objects.push(Object::Inside(pair));
        objects.push(Object::InsideBeforeLineEnd(pair));
        objects.push(Object::Around(pair));
        objects.push(Object::AroundOrLinesLeftBlank(pair));
    }
    objects
}

fn one_of_every_action() -> Vec<Action> {
    let mut actions = vec![
        Action::Collapse(End::Start),
        Action::Collapse(End::End),
        Action::Collapse(End::Head),
        Action::Collapse(End::FirstLine),
        Action::Operator(OperatorName::Copy),
        Action::Operator(OperatorName::Delete),
        Action::Operator(OperatorName::Change),
        Action::Copy,
        Action::Delete,
        Action::InsertClipboard,
        Action::Change,
        Action::Operator(OperatorName::Shift(Sideways::Right)),
        Action::Operator(OperatorName::Shift(Sideways::Left)),
        Action::Shift(Sideways::Right),
        Action::Shift(Sideways::Left),
        Action::Register(None),
        Action::Register(Some('+')),
        Action::CountDigit(0),
        Action::CountDigit(9),
        Action::Set {
            context: "mode".to_string(),
            value: "visual".to_string(),
        },
        Action::Cancel,
        Action::DeleteBack,
        Action::Indent,
        Action::BreakLine,
        Action::OpenLine(Side::Below),
        Action::OpenLine(Side::Above),
        Action::Undo,
        Action::Redo,
        Action::Repeat,
        Action::Save,
        Action::SaveNotes,
        Action::ShowKeys,
        Action::HideKeys,
        Action::AskAction,
        Action::Search,
        Action::SearchLines,
        Action::HideMatches,
        Action::InsertText(None),
        Action::InsertText(Some("x".to_string())),
        Action::InsertText(Some(" ".to_string())),
        Action::PromptAccept,
        Action::PromptCancel,
        Action::AddToDocument,
        Action::RemoveFromDocument,
        Action::DeleteDefinition,
        Action::GiveTask,
        Action::ChooseNext,
        Action::ChoosePrevious,
        Action::PromptDeleteBack,
        Action::PlaceCursor,
        Action::DragSelection,
        Action::ScrollWithWheel,
        Action::ChooseTheme,
        Action::Quit,
    ];
    actions.push(Action::NewFile);
    actions.push(Action::RemoveAllFromDocument);
    actions.push(Action::WholeFile);
    actions.extend(
        [
            PaneAction::Other,
            PaneAction::Both,
            PaneAction::To(Buffer::Code),
            PaneAction::To(Buffer::Notes),
        ]
        .map(Action::Pane),
    );
    actions.extend(
        [
            AgentAction::FirstNote,
            AgentAction::Insert(WireToMake::ANote),
            AgentAction::Insert(WireToMake::AQuestion),
            AgentAction::Insert(WireToMake::ATask),
            AgentAction::GiveBlock,
            AgentAction::Fold,
            AgentAction::MoveBlock(WireDirection::Up),
            AgentAction::MoveBlock(WireDirection::Down),
            AgentAction::MoveBlock(WireDirection::Out),
            AgentAction::MoveBlock(WireDirection::In),
            AgentAction::CodeOfTask(3),
            AgentAction::CodeAt {
                file: "src/a file.rs".to_string(),
                lines: (35, 37),
                line: 36,
            },
            AgentAction::KeepHere,
            AgentAction::TakeBackHere,
        ]
        .map(Action::Agent),
    );
    actions.extend([Place::After, Place::Before].map(Action::Paste));
    actions.extend([WireWhat::Definitions, WireWhat::Files, WireWhat::Lines].map(Action::Find));
    actions.extend(every_target().into_iter().map(Action::Move));
    actions.extend(every_target().into_iter().map(Action::Extend));
    actions.extend(every_object().into_iter().map(Action::Select));
    actions
}

#[test]
fn every_action_reads_back_from_its_own_text() {
    for action in one_of_every_action() {
        assert_eq!(
            Action::of_text(&action.text()),
            Ok(action.clone()),
            "{action:?}"
        );
    }
}

#[test]
fn the_text_form_is_the_name_then_its_arguments() {
    let text = |action: Action| action.text();
    assert_eq!(
        text(Action::Move(Target::NextWordStart)),
        "move next_word_start"
    );
    assert_eq!(
        text(Action::Select(Object::Inside(Pair::Round))),
        "select inside ("
    );
    assert_eq!(text(Action::Collapse(End::Start)), "collapse start");
    assert_eq!(text(Action::Operator(OperatorName::Copy)), "operator copy");
    assert_eq!(text(Action::CountDigit(3)), "count_digit 3");
    assert_eq!(text(Action::Register(Some('+'))), "register +");
    assert_eq!(
        text(Action::InsertText(Some("x".to_string()))),
        "insert_text x"
    );
    assert_eq!(
        text(Action::Set {
            context: "mode".to_string(),
            value: "visual".to_string()
        }),
        "set mode visual"
    );
}

#[test]
fn an_unknown_name_or_argument_is_refused_with_its_name() {
    assert!(
        Action::of_text("moov left")
            .unwrap_err()
            .contains("no action named moov")
    );
    assert!(
        Action::of_text("move sideways")
            .unwrap_err()
            .contains("sideways")
    );
    assert!(Action::of_text("count_digit 12").is_err());
    assert!(Action::of_text("collapse").is_err());
}

#[test]
fn arguments_an_action_does_not_take_are_refused() {
    assert!(Action::of_text("quit now").unwrap_err().contains("now"));
    assert!(Action::of_text("move left right").is_err());
    assert!(Action::of_text("register ab").is_err());
}

#[test]
fn an_action_that_wants_a_character_takes_one() {
    let action = Action::of_text("move to_character").unwrap();
    assert!(action.wants_a_character());
    let whole = action.given('t');
    assert_eq!(whole, Action::Move(Target::ToCharacter(Some('t'))));
    assert_eq!(whole.text(), "move to_character t");
    assert!(!whole.wants_a_character());
    assert!(Action::of_text("register").unwrap().wants_a_character());
    assert!(Action::of_text("insert_text").unwrap().wants_a_character());
    assert!(!Action::Quit.wants_a_character());
    assert_eq!(Action::Quit.given('x'), Action::Quit);
}

#[test]
fn doubled_spaces_between_words_are_skipped_but_text_is_kept_exactly() {
    assert_eq!(
        Action::of_text("move  left").unwrap(),
        Action::of_text("move left").unwrap()
    );
    assert_eq!(
        Action::of_text("collapse  start").unwrap(),
        Action::of_text("collapse start").unwrap()
    );
    assert_eq!(
        Action::of_text("insert_text  x").unwrap(),
        Action::InsertText(Some(" x".to_string()))
    );
    assert_eq!(
        Action::of_text("move to_character  ").unwrap(),
        Action::Move(Target::ToCharacter(Some(' ')))
    );
}

#[test]
fn the_registry_has_a_sentence_for_every_action() {
    for action in one_of_every_action() {
        let text = action.text();
        let name = text.split(' ').next().unwrap();
        let found = registry().iter().filter(|entry| entry.name == name).count();
        assert_eq!(found, 1, "{name}");
        let sentence = sentence_of(&action);
        assert!(
            !sentence.is_empty() && sentence.ends_with('.'),
            "{name}: {sentence}"
        );
    }
    for entry in registry() {
        let error = Action::of_text(entry.name).err().unwrap_or_default();
        assert!(
            !error.contains("no action named"),
            "{} is not an action",
            entry.name
        );
    }
}
