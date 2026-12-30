//! Unit tests for what several selected nodes have in common (SECTX-046). The menus of nodes of loaded projects are tested with the whole Solution Explorer.

use std::{path::Path, sync::Arc};

use rustide_user_interface::SelectedKind;
use rustide_workspace::{NodeId, SolutionFile, SolutionSession, SolutionTree};

use crate::several_nodes::{CommonKind, CommonRemoval, SeveralNodes, paths_of};

/// Returns a solution with two folders, the first of which holds two files, and two projects that nothing is known of yet, with its tree.
fn sample() -> (SolutionSession, Arc<SolutionTree>) {
    let text = r#"<Solution>
  <Folder Name="/docs/"><File Path="docs/first.md" /><File Path="docs/second.md" /></Folder>
  <Folder Name="/more/" />
  <Project Path="Lamp/Lamp.csproj" />
  <Project Path="Shade/Shade.csproj" />
</Solution>"#;
    let solution = SolutionFile::parse(Path::new("/solutions/Sample.slnx"), text).expect("the sample is a valid slnx file");
    let session = SolutionSession::new(solution);
    let tree = Arc::new(session.build_tree());
    (session, tree)
}

/// Returns the nodes of `tree` whose texts begin with `texts`, in that order.
fn nodes(tree: &SolutionTree, texts: &[&str]) -> Vec<NodeId> {
    let find = |text: &&str| {
        let mut pending = vec![tree.root()];
        while let Some(node_id) = pending.pop() {
            let node = tree.node(node_id)?;
            if node.text().starts_with(*text) {
                return Some(node_id);
            }
            pending.extend(node.children());
        }
        None
    };
    texts.iter().map(|text| find(text).expect("there is such a node")).collect()
}

/// Covers SECTX-046 and FILEOP-141: the kind and the way to take the nodes away are those that all of them have.
#[test]
fn common_when_nodes_are_of_some_kinds_should_say_what_all_of_them_have() {
    // Arrange
    let (session, tree) = sample();
    let cases: [(&[&str], CommonKind, CommonRemoval); 6] = [
        (&["first.md", "second.md"], CommonKind::Files, CommonRemoval::Remove),
        (&["docs", "more"], CommonKind::SolutionFolders, CommonRemoval::Remove),
        (&["Lamp", "Shade"], CommonKind::Projects, CommonRemoval::Remove),
        (&["first.md", "Lamp"], CommonKind::Changeable, CommonRemoval::Remove),
        (&["first.md", "docs"], CommonKind::WithProperties, CommonRemoval::Remove),
        (&["Solution", "Lamp"], CommonKind::Changeable, CommonRemoval::Mixed),
    ];

    for (texts, kind, removal) in cases {
        // Act
        let common = SeveralNodes::new(&tree, &session, nodes(&tree, texts)).common();

        // Assert
        assert_eq!((common.kind, common.removal), (kind, removal), "case: {texts:?}");
        assert!(!common.can_all_be_excluded && !common.can_all_be_included, "none of them is in a project: {texts:?}");
        assert!(common.are_two, "case: {texts:?}");
    }
}

/// Covers MENUBAR-052: the menus take the nodes for files or projects when all of them are.
#[test]
fn selected_kind_when_nodes_are_mixed_should_be_other() {
    // Arrange
    let (session, tree) = sample();
    let cases: [(&[&str], SelectedKind); 3] =
        [(&["first.md", "second.md"], SelectedKind::File), (&["Lamp", "Shade"], SelectedKind::Project), (&["first.md", "Lamp"], SelectedKind::Other)];

    for (texts, expected) in cases {
        // Act
        let kind = SeveralNodes::new(&tree, &session, nodes(&tree, texts)).selected_kind();

        // Assert
        assert_eq!(kind, expected, "case: {texts:?}");
    }
}

/// Covers FILECMD-022: saving several files saves each of them and no other.
#[test]
fn saves_file_when_files_are_selected_should_be_so_for_these_files_only() {
    // Arrange
    let (session, tree) = sample();
    let all = nodes(&tree, &["first.md", "second.md"]);
    let paths = paths_of(&tree, &all).expect("files have paths");
    let several = SeveralNodes::new(&tree, &session, all);

    // Act
    let of_these: Vec<bool> = paths.iter().map(|path| several.saves_file(path)).collect();
    let of_another = several.saves_file(Path::new("/solutions/elsewhere/other.md"));

    // Assert
    assert_eq!(of_these, [true, true]);
    assert!(!of_another);
    assert!(several.is_savable());
}

/// Covers SECTX-046: a node that stands for nothing on the disk leaves no list of paths.
#[test]
fn paths_of_when_a_node_has_no_path_should_be_none() {
    // Arrange
    let (_session, tree) = sample();

    // Act
    let paths = paths_of(&tree, &nodes(&tree, &["first.md", "docs"]));

    // Assert
    assert_eq!(paths, None);
}
