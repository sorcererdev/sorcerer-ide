use sorcerer_ide_view::sorcerer_ide::protocol::messages::{Answer, Reply};

#[test]
fn the_view_reaches_the_core_as_a_library() {
    let stopped = Reply::Ok(Answer::Stopped);
    let saved = Reply::Ok(Answer::Saved { events: vec![] });

    assert!(stopped.ends_serving());
    assert!(!saved.ends_serving());
}
