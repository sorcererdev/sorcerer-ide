//! The `nodes` query of `workspace`: the nodes of a file as `sorcerer-ide nodes` lists them, read
//! from the in-memory disk, and the paths and files it refuses.

mod support;

use sorcerer_ide::workspace::main::Workspace;
use sorcerer_ide::workspace::queries::nodes::{NodesRequest, nodes};
use sorcerer_ide::workspace::{FilePath, NodeLine, Refusal};
use support::{A_PATH, VERSION_A};

/// A workspace whose disk holds version A at its path.
fn workspace_with_version_a() -> Workspace {
    let (workspace, disk) = Workspace::in_memory();
    disk.write(A_PATH, VERSION_A);
    workspace
}

fn request(path: &str) -> NodesRequest {
    NodesRequest {
        file: FilePath::new(path).unwrap(),
        kind: None,
        lines: None,
    }
}

fn all_nodes(workspace: &Workspace, path: &str) -> Vec<NodeLine> {
    nodes(workspace, &request(path)).unwrap()
}

fn at(lines: &[NodeLine], position: u32) -> &NodeLine {
    lines
        .iter()
        .find(|line| line.id.position == position)
        .unwrap()
}

#[test]
fn version_a_has_116_nodes() {
    let workspace = workspace_with_version_a();

    let lines = all_nodes(&workspace, A_PATH);

    assert_eq!(lines.len(), 116);
    assert_eq!(lines[0].kind, "file");
    assert_eq!(lines[0].lines, (1, 38));
    assert!(lines[0].id.version.to_string().starts_with("5613ed51"));
    assert!(lines[0].id.hash.to_string().starts_with("d254806c"));
}

#[test]
fn the_two_functions_of_version_a() {
    let workspace = workspace_with_version_a();
    let by_kind = NodesRequest {
        kind: Some("function_item".to_string()),
        ..request(A_PATH)
    };

    let lines = nodes(&workspace, &by_kind).unwrap();

    let positions: Vec<u32> = lines.iter().map(|line| line.id.position).collect();
    assert_eq!(positions, [88, 106]);
    assert_eq!(lines[0].lines, (29, 31));
    assert_eq!(lines[1].lines, (35, 37));
    assert_eq!(lines[0].first_line, "pub fn at(time: SystemTime) -> Self {");
    assert_eq!(lines[1].first_line, "fn now(&self) -> SystemTime {");
    assert!(lines[0].id.hash.to_string().starts_with("a1c689ce"));
    assert!(lines[1].id.hash.to_string().starts_with("76887934"));
}

#[test]
fn the_table_of_section_2() {
    let workspace = workspace_with_version_a();

    let lines = all_nodes(&workspace, A_PATH);

    let table = [
        (75, "struct_item", (23, 25), "0eaa1791"),
        (82, "impl_item", (27, 32), "66079ecd"),
        (102, "impl_item", (34, 38), "c0344e9f"),
    ];
    for (position, kind, node_lines, hash_start) in table {
        let line = at(&lines, position);
        assert_eq!(line.kind, kind, "the kind of {position}");
        assert_eq!(line.lines, node_lines, "the lines of {position}");
        assert!(
            line.id.hash.to_string().starts_with(hash_start),
            "the hash of {position}"
        );
    }
}

#[test]
fn narrowed_by_lines() {
    let workspace = workspace_with_version_a();
    let by_lines = NodesRequest {
        lines: Some((34, 38)),
        ..request(A_PATH)
    };

    let lines = nodes(&workspace, &by_lines).unwrap();

    // The file and the grammar's `source_file` cover lines 1 to 38, so they overlap too.
    let positions: Vec<u32> = lines.iter().map(|line| line.id.position).collect();
    assert_eq!(positions[..3], [0, 1, 102]);
    assert!(positions.is_sorted());
    let overlap = |line: &NodeLine| line.lines.0 <= 38 && 34 <= line.lines.1;
    assert!(lines.iter().all(overlap));
    let outside = all_nodes(&workspace, A_PATH)
        .into_iter()
        .filter(|line| !overlap(line));
    assert!(outside.into_iter().all(|line| !lines.contains(&line)));
}

#[test]
fn first_line_of_a_node_with_accents() {
    let (workspace, disk) = Workspace::in_memory();
    disk.write("src/a.rs", "fn café() {\n    \"€\"\n}\n");

    let lines = all_nodes(&workspace, "src/a.rs");

    let of_kind = |kind: &str| lines.iter().find(|line| line.kind == kind).unwrap();
    assert_eq!(of_kind("function_item").first_line, "fn café() {");
    assert_eq!(of_kind("string_literal").lines, (2, 2));
}

#[test]
fn a_markdown_file_is_one_node() {
    let (workspace, disk) = Workspace::in_memory();
    disk.write("README.md", "# Title\n\ntext\n");

    let lines = all_nodes(&workspace, "README.md");

    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0].kind, "file");
}

#[test]
fn a_broken_rust_file_is_one_node() {
    let (workspace, disk) = Workspace::in_memory();
    disk.write("src/b.rs", "fn x( {");

    let lines = all_nodes(&workspace, "src/b.rs");

    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0].kind, "file");
}

#[test]
fn paths_that_leave_the_root_are_refused() {
    let outside = [
        "../x.rs",
        "/etc/passwd",
        "src/../../x",
        "",
        "src//a.rs",
        "./src/a.rs",
    ];
    for path in outside {
        assert_eq!(
            FilePath::new(path),
            Err(Refusal::PathOutsideTheRoot {
                path: path.to_string()
            }),
            "{path:?}"
        );
    }
    for path in [".git/config", "src/.git/x", ".GIT/config", "src/.GiT/x"] {
        assert_eq!(
            FilePath::new(path),
            Err(Refusal::PathIntoGit {
                path: path.to_string()
            }),
            "{path:?}"
        );
    }
}

#[test]
fn a_missing_file_is_refused() {
    let (workspace, _disk) = Workspace::in_memory();

    let refused = nodes(&workspace, &request("src/missing.rs"));

    assert_eq!(
        refused,
        Err(Refusal::NoSuchFile {
            file: FilePath::new("src/missing.rs").unwrap()
        })
    );
}

#[test]
fn a_file_that_is_not_utf8_is_refused() {
    let (workspace, disk) = Workspace::in_memory();
    disk.write_bytes("src/a.rs", &[0xff, 0xfe]);

    let refused = nodes(&workspace, &request("src/a.rs"));

    assert_eq!(
        refused,
        Err(Refusal::NotUtf8 {
            file: FilePath::new("src/a.rs").unwrap()
        })
    );
}
