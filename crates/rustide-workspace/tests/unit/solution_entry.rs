//! Unit tests for [`SolutionEntry`].

use std::path::PathBuf;

use crate::SolutionEntry;

#[test]
fn insert_when_folders_do_not_exist_should_create_them_once() {
    // Arrange
    let mut entries = Vec::new();
    let folder_path = vec!["src".to_owned(), "tools".to_owned()];

    // Act
    SolutionEntry::insert(&mut entries, &folder_path, SolutionEntry::File { path: PathBuf::from("a.txt") });
    SolutionEntry::insert(&mut entries, &folder_path, SolutionEntry::File { path: PathBuf::from("b.txt") });

    // Assert
    let expected = vec![SolutionEntry::Folder {
        name: "src".to_owned(),
        entries: vec![SolutionEntry::Folder {
            name: "tools".to_owned(),
            entries: vec![SolutionEntry::File { path: PathBuf::from("a.txt") }, SolutionEntry::File { path: PathBuf::from("b.txt") }],
        }],
    }];
    assert_eq!(entries, expected);
}

#[test]
fn insert_when_folder_path_is_empty_should_add_at_the_top() {
    // Arrange
    let mut entries = Vec::new();

    // Act
    SolutionEntry::insert(&mut entries, &[], SolutionEntry::File { path: PathBuf::from("a.txt") });

    // Assert
    assert_eq!(entries, vec![SolutionEntry::File { path: PathBuf::from("a.txt") }]);
}

#[test]
fn collect_project_paths_when_projects_are_nested_should_return_all_in_order() {
    // Arrange
    let entries = vec![
        SolutionEntry::Project { name: "A".to_owned(), path: PathBuf::from("A.csproj") },
        SolutionEntry::Folder {
            name: "src".to_owned(),
            entries: vec![
                SolutionEntry::File { path: PathBuf::from("readme.md") },
                SolutionEntry::Project { name: "B".to_owned(), path: PathBuf::from("B.csproj") },
            ],
        },
    ];
    let mut project_paths = Vec::new();

    // Act
    SolutionEntry::collect_project_paths(&entries, &mut project_paths);

    // Assert
    assert_eq!(project_paths, vec![PathBuf::from("A.csproj"), PathBuf::from("B.csproj")]);
}
