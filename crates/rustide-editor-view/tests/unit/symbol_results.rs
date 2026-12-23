//! Unit tests for [`SymbolResults`] and the grouping of its places.

use std::path::{Path, PathBuf};

use rustide_language::{DescriptionPart, SymbolLocation};

use crate::{
    symbol_results::{SymbolResults, compare_projects, grouped_entries},
    symbol_results_rows::MISCELLANEOUS_PROJECT,
};

/// Returns a place in `path` with the code label `code` on line `line`.
fn location(path: &str, code: &str, line: u32) -> SymbolLocation {
    SymbolLocation {
        path: PathBuf::from(path),
        start_line: line,
        start_column: 7,
        end_line: line,
        end_column: 12,
        code: vec![DescriptionPart { text: code.to_owned(), classification: None }],
    }
}

/// Covers GODEF-004: places are grouped by project, ordered by project name ignoring case with "Miscellaneous Files" last, keeping the order within each group.
#[test]
fn grouped_entries_when_places_are_in_different_projects_should_order_the_groups_and_keep_each_groups_order() {
    // Arrange
    let places = vec![
        location("z/One.cs", "class One", 1),
        location("m/Two.cs", "class Two", 2),
        location("a/Three.cs", "class Three", 3),
        location("z/Four.cs", "class Four", 4),
    ];
    let project_of = |path: &Path| match path.parent().and_then(|folder| folder.file_name()).and_then(|name| name.to_str()) {
        Some("z") => "Zeta".to_owned(),
        Some("a") => "alpha".to_owned(),
        _ => MISCELLANEOUS_PROJECT.to_owned(),
    };

    // Act
    let (entries, groups) = grouped_entries(&places, project_of);

    // Assert
    let projects: Vec<&str> = groups.iter().map(|group| group.project.as_str()).collect();
    assert_eq!(projects, ["alpha", "Zeta", MISCELLANEOUS_PROJECT]);
    let codes: Vec<&str> = entries.iter().map(|entry| entry.code.as_str()).collect();
    assert_eq!(codes, ["class Three", "class One", "class Four", "class Two"]);
    let ranges: Vec<(usize, usize)> = groups.iter().map(|group| (group.first, group.count)).collect();
    assert_eq!(ranges, [(0, 1), (1, 2), (3, 1)]);
    assert_eq!(entries.get(1).map(|entry| entry.start_line), Some(1), "the first place of Zeta stays before its second");
    assert_eq!(entries.get(2).map(|entry| entry.start_line), Some(4));
}

/// Covers GODEF-004 and AGENTS.md rule 24: finding the project of a file looks at every project of the solution, so each file is asked for once, however
/// many places it holds, and every place still gets the project of its file.
#[test]
fn grouped_entries_when_several_places_are_in_one_file_should_ask_for_the_project_of_each_file_once() {
    // Arrange
    let places = vec![
        location("z/One.cs", "class One", 1),
        location("a/Two.cs", "class Two", 2),
        location("z/One.cs", "class Three", 3),
        location("z/One.cs", "class Four", 4),
        location("a/Two.cs", "class Five", 5),
    ];
    let mut asked: Vec<PathBuf> = Vec::new();

    // Act
    let (entries, groups) = grouped_entries(&places, |path| {
        asked.push(path.to_path_buf());
        if path.starts_with("z") { "Zeta".to_owned() } else { "Alpha".to_owned() }
    });
    asked.sort();

    // Assert
    assert_eq!(asked, [PathBuf::from("a/Two.cs"), PathBuf::from("z/One.cs")]);
    let projects: Vec<(&str, &str)> = entries.iter().map(|entry| (entry.code.as_str(), entry.project.as_str())).collect();
    let expected = [("class Two", "Alpha"), ("class Five", "Alpha"), ("class One", "Zeta"), ("class Three", "Zeta"), ("class Four", "Zeta")];
    assert_eq!(projects, expected);
    assert_eq!(groups.iter().map(|group| (group.first, group.count)).collect::<Vec<(usize, usize)>>(), [(0, 2), (2, 3)]);
}

/// Covers GODEF-004: project names order ignoring case, and "Miscellaneous Files" goes last whatever its letters.
#[test]
fn compare_projects_when_names_differ_should_order_ignoring_case_and_put_miscellaneous_files_last() {
    // Arrange
    let names = vec!["Zeta".to_owned(), MISCELLANEOUS_PROJECT.to_owned(), "alpha".to_owned(), "Beta".to_owned()];

    // Act
    let mut sorted = names;
    sorted.sort_by(|first, second| compare_projects(first, second));

    // Assert
    assert_eq!(sorted, ["alpha", "Beta", "Zeta", MISCELLANEOUS_PROJECT]);
}

/// Covers GODEF-004: the title bar names the symbol in single quotes and the entire solution as the scope.
#[test]
fn title_when_the_results_are_for_a_symbol_should_name_it_and_the_entire_solution() {
    // Arrange
    let results = SymbolResults { symbol: "ValueObject".to_owned(), ..SymbolResults::default() };

    // Act
    let title = results.title();

    // Assert
    assert_eq!(title, "'ValueObject' implementations - Entire solution");
}

/// Covers GODEF-004: the tab names the symbol in single quotes and what was looked for, without the scope, and the title bar begins with the same words.
#[test]
fn tab_title_when_the_results_are_for_a_symbol_should_name_it_without_the_scope() {
    // Arrange
    let results = SymbolResults { symbol: "ValueObject".to_owned(), ..SymbolResults::default() };

    // Act
    let tab_title = results.tab_title();

    // Assert
    assert_eq!(tab_title, "'ValueObject' implementations");
    assert!(results.title().starts_with(&tab_title));
}
