use sorcerer_ide_view::sorcerer_ide::protocol::messages::Request;

#[test]
fn the_view_reaches_the_core_as_a_library() {
    let request = Request::UnsavedFiles;

    assert!(matches!(request, Request::UnsavedFiles));
}
