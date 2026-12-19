//! Unit tests for [`ResultRows`].

use std::{path::PathBuf, sync::atomic::AtomicBool};

use regex::Regex;
use rustide_platform::{PathDestination, normalize_lexically};
use rustide_user_interface::ListRows;

use crate::{
    grouping::Grouping,
    matching_lines::MatchingLines,
    path_key::PathKey,
    result_filters::ResultFilters,
    result_row_key::ResultRowKey,
    result_rows::{ResultRowContent, ResultRows},
    searched_file::FoundFile,
};

/// Returns the folder that the paths of the tests begin with.
fn root() -> PathBuf {
    PathBuf::from(if cfg!(windows) { r"C:\" } else { "/" })
}

/// Returns what was found in the file `name`, which is a path below [`root`]: a match in each of its `line_count` lines.
fn found_in(name: &str, line_count: usize) -> FoundFile {
    let pattern = Regex::new("Total").expect("the expression is valid");
    let path: PathBuf = root().components().chain(PathBuf::from(name).components()).collect();
    let lines = MatchingLines::find(&"Total\n".repeat(line_count), &pattern, true, &AtomicBool::new(false)).expect("the search goes to its end");
    FoundFile { key: PathKey::new(&normalize_lexically(&path)), destination: PathDestination::by_name(&path), path, first_edit: None, lines }
}

/// Returns the rows of the files `names`, which are paths below [`root`] in their order, each with a match in each of its `line_count` lines.
fn rows_of(names: &[&str], line_count: usize) -> ResultRows {
    let mut rows = ResultRows::new(50);
    for name in names {
        rows.add(found_in(name, line_count), 0);
        rows.show_rest(&ResultFilters::default(), &AtomicBool::new(false));
    }
    rows
}

/// Returns the rows as text: two spaces for each level, then the name and the number of results of a group, or the line of a result.
fn written(rows: &ResultRows) -> Vec<String> {
    let text = |position: usize| {
        let row = rows.row(position)?;
        let content = match row.content {
            ResultRowContent::Group { name, count } => format!("{name} ({count})"),
            ResultRowContent::Result { position: place, .. } => place.line.to_string(),
        };
        Some(format!("{}{content}", "  ".repeat(row.level)))
    };
    (0..=rows.row_count()).map_while(text).collect()
}

/// Covers FINDFILES-033: the shared folder with its whole path first, then those below it, and a folder is not begun again for a file behind a folder in it.
#[test]
fn row_when_files_share_a_folder_should_show_that_folder_and_those_below_it() {
    // Act
    let rows = rows_of(&["code/Shop/App/A.cs", "code/Shop/App/Deep/Er/B.cs", "code/Shop/App/C.cs", "code/Shop/Library/D.cs"], 1);

    // Assert
    let shared = root().join("code").join("Shop").display().to_string();
    let expected = [
        &format!("{shared} (4)"),
        "  App (3)",
        "    A.cs (1)",
        "      1",
        "    Deep (1)",
        "      Er (1)",
        "        B.cs (1)",
        "          1",
        "    C.cs (1)",
        "      1",
        "  Library (1)",
        "    D.cs (1)",
        "      1",
    ];
    assert_eq!(written(&rows), expected);
}

/// Covers FINDFILES-033: one file has only its folder above it.
#[test]
fn row_when_there_is_one_file_should_show_its_folder_once() {
    // Act
    let rows = rows_of(&["code/Shop/App/A.cs"], 2);

    // Assert
    let folder = root().join("code").join("Shop").join("App").display().to_string();
    assert_eq!(written(&rows), [&format!("{folder} (2)"), "  A.cs (2)", "    1", "    2"]);
    assert_eq!(written(&ResultRows::default()), Vec::<String>::new());
}

/// Covers FINDFILES-033: files that share only the root have it as their folder.
#[test]
fn row_when_files_share_only_the_root_should_begin_with_it() {
    // Act
    let rows = rows_of(&["one/A.cs", "two/B.cs"], 1);

    // Assert
    let drive = root().display().to_string();
    assert_eq!(written(&rows), [&format!("{drive} (2)"), "  one (1)", "    A.cs (1)", "      1", "  two (1)", "    B.cs (1)", "      1"]);
}

/// Covers the contract of [`ListRows`]: each row is found by its key, and the keys stay when files come that share fewer folders.
#[test]
fn position_when_files_are_added_should_find_each_row_by_its_key() {
    // Arrange
    let before = rows_of(&["code/Shop/App/A.cs", "code/Shop/App/Deep/B.cs"], 2);
    let after = rows_of(&["code/Shop/App/A.cs", "code/Shop/App/Deep/B.cs", "code/Shop/Library/C.cs"], 2);

    for rows in [&before, &after] {
        // Act
        let positions: Vec<Option<usize>> = (0..rows.row_count()).map(|position| rows.key_at(position).and_then(|key| rows.position(key))).collect();

        // Assert
        assert_eq!(positions, (0..rows.row_count()).map(Some).collect::<Vec<_>>());
        assert_eq!((rows.key_at(rows.row_count()), rows.row(rows.row_count()).is_none()), (None, true));
    }
    let moved: Vec<Option<usize>> = (0..before.row_count()).map(|position| before.key_at(position).and_then(|key| after.position(key))).collect();
    assert_eq!(moved, (1..=before.row_count()).map(Some).collect::<Vec<_>>());
}

/// Covers the contract of [`ListRows`]: a row of another search is not found.
#[test]
fn position_when_the_key_is_of_another_search_should_return_none() {
    // Arrange
    let rows = rows_of(&["code/A.cs"], 2);
    let foreign = [
        ResultRowKey::Folder { first_id: 49, index: 1 },
        ResultRowKey::File { first_id: 49, index: 0 },
        ResultRowKey::Folder { first_id: 50, index: 0 },
        ResultRowKey::Folder { first_id: 50, index: 9 },
        ResultRowKey::File { first_id: 50, index: 9 },
        ResultRowKey::Result(49),
        ResultRowKey::Result(52),
    ];

    for key in foreign {
        // Act
        let position = rows.position(key);

        // Assert
        assert_eq!(position, None, "{key}");
    }
}

/// Covers FINDFILES-035: from a group, the next result is the first one in it.
#[test]
fn result_in_or_behind_when_asked_for_each_row_should_return_the_next_result() {
    // Arrange
    let rows = rows_of(&["code/App/A.cs", "code/Library/B.cs"], 2);

    // Act
    let results: Vec<usize> = (0..=rows.row_count()).map(|position| rows.result_in_or_behind(position)).collect();

    // Assert
    assert_eq!(results, [0, 0, 0, 0, 1, 2, 2, 2, 3, 4]);
}

/// Covers AGENTS.md rule 46: with many files everything is still found, so nothing depends on their number.
#[test]
fn row_when_there_are_thousands_of_files_should_find_the_last_one() {
    // Arrange
    let names: Vec<String> = (0..3_000).map(|number| format!("code/{:02}/{number:04}.cs", number / 100)).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();

    // Act
    let rows = rows_of(&names, 1);

    // Assert
    assert_eq!(rows.row_count(), 1 + 30 + 2 * 3_000);
    let last = rows.row_count() - 1;
    assert_eq!((rows.key_at(last), rows.position(ResultRowKey::Result(3_049))), (Some(ResultRowKey::Result(3_049)), Some(last)));
}

/// Covers FINDFILES-072: the rows that are left keep their keys and levels and count what is shown, in every grouping, and nothing hidden has a row.
#[test]
fn show_rest_when_results_are_hidden_should_keep_the_keys_of_the_others() {
    // Arrange
    let all = rows_of(&["code/Shop/App/A.cs", "code/Shop/App/Deep/B.cs", "code/Shop/Library/B.cs"], 2);
    let mut filters = ResultFilters::default();
    filters.set_text("B.cs").expect("the text is short");
    let shared = root().join("code").join("Shop").display().to_string();
    let groups = [format!("{shared} (4)"), "  App (2)".to_owned(), "    Deep (2)".to_owned()];
    let [shared_row, app_row, deep_row] = groups.each_ref().map(String::as_str);
    let cases = [
        (
            Grouping::PathThenFile,
            vec![shared_row, app_row, deep_row, "      B.cs (2)", "        1", "        2", "  Library (2)", "    B.cs (2)", "      1", "      2"],
        ),
        (Grouping::Path, vec![shared_row, app_row, deep_row, "      1", "      2", "  Library (2)", "    1", "    2"]),
        (Grouping::None, vec!["1", "2", "1", "2"]),
    ];

    for (grouping, expected) in cases {
        // Act
        let mut rows = all.with_nothing_shown(grouping);
        rows.show_rest(&filters, &AtomicBool::new(false));

        // Assert
        assert_eq!(written(&rows), expected, "{grouping:?}");
        let positions: Vec<Option<usize>> = (0..rows.row_count()).map(|position| rows.key_at(position).and_then(|key| rows.position(key))).collect();
        assert_eq!(positions, (0..rows.row_count()).map(Some).collect::<Vec<_>>(), "{grouping:?}");
        assert!((0..rows.row_count()).filter_map(|position| rows.key_at(position)).all(|key| all.position(key).is_some()), "{grouping:?}");
        assert_eq!((rows.count(), rows.shown_count()), (6, 4), "{grouping:?}");
        assert_eq!([0, 3, 4].map(|position| rows.position_of_shown(position)), [Some(2), Some(5), None], "{grouping:?}");
        let hidden = [ResultRowKey::Result(50), ResultRowKey::File { first_id: 50, index: 0 }];
        assert_eq!(hidden.map(|key| rows.position(key)), [None, None], "{grouping:?}");
    }
}

/// Covers AGENTS.md rule 24: many files, or many results with a text, are not looked at while the user interface waits.
#[test]
fn is_rest_small_when_there_is_much_to_look_at_should_return_false() {
    // Arrange
    let rows = rows_of(&["A.cs", "B.cs"], 600);
    let mut filters = ResultFilters::default();

    // Act
    let without_text = rows.with_nothing_shown(Grouping::None).is_rest_small(&filters);
    filters.set_text("Total").expect("the text is short");
    let with_text = rows.with_nothing_shown(Grouping::None).is_rest_small(&filters);

    // Assert
    assert_eq!((without_text, with_text, rows.is_rest_small(&filters), rows.has_rest()), (true, false, true, false));
}

/// Covers FINDFILES-073: each search has an order of its own, so a file that two of them found something in is there twice.
#[test]
fn find_files_when_several_searches_found_something_should_return_the_file_of_each() {
    // Arrange
    let mut rows = rows_of(&["a/B.cs", "a/D.cs"], 1);
    rows.begin_part();
    rows.begin_part();
    for name in ["a/A.cs", "a/B.cs"] {
        rows.add(found_in(name, 1), 0);
    }
    rows.show_rest(&ResultFilters::default(), &AtomicBool::new(false));

    // Act
    let indexes = ["a/A.cs", "a/B.cs", "a/D.cs", "a/E.cs"].map(|name| rows.find_files(&found_in(name, 1).key));

    // Assert
    assert_eq!(indexes, [vec![2], vec![0, 3], vec![1], Vec::new()]);
    let shared = root().join("a").display().to_string();
    let shared_row = format!("{shared} (4)");
    assert_eq!(written(&rows), [shared_row.as_str(), "  B.cs (1)", "    1", "  D.cs (1)", "    1", "  A.cs (1)", "    1", "  B.cs (1)", "    1"]);
}
