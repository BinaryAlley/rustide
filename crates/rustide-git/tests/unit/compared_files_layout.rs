//! Unit tests for [`ArrangedFiles`] and [`ComparedFilesLayout`].

use std::path::MAIN_SEPARATOR_STR;

use rustide_editor_view::StepDirection;

use crate::{
    ChangeKind, CommitFile, RepositoryPath,
    changes_filter::ChangesFilter,
    changes_model::{SectionSort, SortColumn},
    compared_files_layout::{ArrangedFiles, ComparedFilesLayout},
};

/// Returns the path `path`.
fn place(path: &str) -> RepositoryPath {
    RepositoryPath::from_bytes(path.as_bytes().to_vec())
}

/// Returns `folder/deep/x.txt`, `folder/z.txt`, `b.txt` and `Other/a.txt`, all of them modified, by path.
fn files() -> Vec<CommitFile> {
    ["Other/a.txt", "b.txt", "folder/deep/x.txt", "folder/z.txt"]
        .map(|path| CommitFile { path: place(path), old_path: None, kind: ChangeKind::Modified })
        .to_vec()
}

/// Returns the paths of the files that `arranged` shows, top to bottom.
fn shown(arranged: &ArrangedFiles) -> Vec<String> {
    arranged.rows.iter().filter_map(|row| row.path.as_ref()).map(RepositoryPath::to_shown_text).collect()
}

#[test]
fn new_when_the_layout_differs_should_show_the_files_in_its_order() {
    // Arrange
    let sorted = |column, is_ascending| ComparedFilesLayout { is_list: true, sort: SectionSort { column, is_ascending }, ..ComparedFilesLayout::default() };
    let cases = [
        ("a tree", ComparedFilesLayout::default(), vec!["Other/a.txt", "folder/deep/x.txt", "folder/z.txt", "b.txt"]),
        ("by path", sorted(SortColumn::Path, true), vec!["b.txt", "folder/deep/x.txt", "folder/z.txt", "Other/a.txt"]),
        ("by name", sorted(SortColumn::Name, true), vec!["Other/a.txt", "b.txt", "folder/deep/x.txt", "folder/z.txt"]),
        ("by name, down", sorted(SortColumn::Name, false), vec!["folder/z.txt", "folder/deep/x.txt", "b.txt", "Other/a.txt"]),
    ];

    for (case, layout, expected) in cases {
        // Act
        let arranged = ArrangedFiles::new(&files(), layout);

        // Assert
        assert_eq!(shown(&arranged), expected, "case: {case}");
        assert_eq!(arranged.rows.iter().any(|row| row.is_folder), !arranged.layout.is_list, "case: {case}");
    }
}

#[test]
fn new_when_files_are_filtered_should_leave_out_the_others_and_their_folders() {
    // Arrange
    let layout = ComparedFilesLayout { filter: ChangesFilter::new("DEEP"), ..ComparedFilesLayout::default() };

    // Act
    let arranged = ArrangedFiles::new(&files(), layout);

    // Assert
    let texts: Vec<&str> = arranged.rows.iter().map(|row| row.text.as_str()).collect();
    assert_eq!((texts, arranged.shown_count), (vec!["folder", "deep", "x.txt"], 1));
    assert_eq!((arranged.row_of(&place("folder/deep/x.txt")), arranged.row_of(&place("b.txt"))), (Some(2), None));
}

#[test]
fn new_when_a_folder_is_collapsed_should_count_its_files_as_shown() {
    // Arrange
    let layout = ComparedFilesLayout { collapsed: ["folder".to_owned()].into_iter().collect(), ..ComparedFilesLayout::default() };

    // Act
    let arranged = ArrangedFiles::new(&files(), layout);

    // Assert
    assert_eq!((shown(&arranged), arranged.shown_count), (vec!["Other/a.txt".to_owned(), "b.txt".to_owned()], 4));
}

#[test]
fn nearest_when_files_are_left_out_should_pass_over_them_and_start_at_the_place_of_one() {
    // Arrange
    let arranged = ArrangedFiles::new(&files(), ComparedFilesLayout { filter: ChangesFilter::new("t"), ..ComparedFilesLayout::default() });
    let filtered = ArrangedFiles::new(&files(), ComparedFilesLayout { filter: ChangesFilter::new("o"), ..ComparedFilesLayout::default() });
    let cases = [
        ("the next one", &arranged, "folder/z.txt", StepDirection::Next, Some("b.txt")),
        ("the one before", &arranged, "folder/z.txt", StepDirection::Previous, Some("Other/a.txt")),
        ("none below", &filtered, "folder/z.txt", StepDirection::Next, None),
        ("from one that is left out", &filtered, "b.txt", StepDirection::Previous, Some("folder/z.txt")),
        ("none above", &arranged, "Other/a.txt", StepDirection::Previous, None),
        ("an unknown file", &arranged, "nothing", StepDirection::Next, None),
    ];

    for (case, files_there, from, direction, expected) in cases {
        // Act
        let found = files_there.nearest(&place(from), direction, |path| *path != place("folder/deep/x.txt"));

        // Assert
        assert_eq!(found.map(RepositoryPath::to_shown_text).as_deref(), expected, "case: {case}");
    }
}

#[test]
fn new_when_a_filter_leaves_one_folder_should_not_join_it_with_the_one_around_it() {
    // Arrange
    let files = ["outer/inner/deep/x.txt", "outer/inner/z.txt"].map(|path| CommitFile { path: place(path), old_path: None, kind: ChangeKind::Modified });
    let layout = ComparedFilesLayout { filter: ChangesFilter::new("deep"), ..ComparedFilesLayout::default() };

    // Act
    let texts: Vec<String> = ArrangedFiles::new(&files, layout).rows.into_iter().map(|row| row.text).collect();

    // Assert
    assert_eq!(texts, [format!("outer{MAIN_SEPARATOR_STR}inner"), "deep".to_owned(), "x.txt".to_owned()]);
}
