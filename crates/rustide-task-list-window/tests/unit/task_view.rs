//! Unit tests for [`TaskView`].

use std::{collections::HashSet, path::Path, sync::Arc};

use rustide_user_interface::{ColumnSorting, FileKey, ListScope, ScopeDocument, ScopeFiles, SortDirection};

use crate::{
    task_column::TaskColumn,
    task_grouping::TaskGrouping,
    task_view::{ChosenView, GroupColumn},
};

/// Returns three open documents: `A.cs`, which is the active one, `B.cs`, which has unsaved changes, and `C.cs`.
fn documents() -> Vec<ScopeDocument> {
    let document = |name: &str, is_active: bool, is_dirty: bool| ScopeDocument { path: Path::new("shop").join(name), is_active, is_dirty };
    vec![document("A.cs", true, false), document("B.cs", false, true), document("C.cs", false, false)]
}

/// Returns the files of a scope with the documents `names` of the folder `shop`.
fn files(names: &[&str]) -> ScopeFiles {
    ScopeFiles::Files(names.iter().map(|name| FileKey::of(&Path::new("shop").join(name))).collect())
}

/// Covers TASKLIST-006: the title names every scope but the entire solution, and the current document with the name of its file. Without an active document,
/// or without a project, nothing stands in parentheses.
#[test]
fn title_when_asked_for_each_scope_should_name_it_and_the_current_document() {
    // Arrange
    let title = |scope: ListScope, open: &[ScopeDocument]| {
        let chosen = ChosenView {
            scope,
            documents: open.to_vec(),
            tree: None,
            search: String::new(),
            shown_columns: Vec::new(),
            sorting: None,
            grouping: TaskGrouping::NONE,
            collapsed: Arc::default(),
        };
        chosen.title()
    };

    // Act
    let with_documents = ListScope::ALL.map(|scope| title(scope, &documents()));
    let without_documents = ListScope::ALL.map(|scope| title(scope, &[]));

    // Assert
    let expected =
        ["Task List", "Task List - Current Project", "Task List - Current Document (A.cs)", "Task List - Changed Documents", "Task List - Open Documents"];
    assert_eq!(with_documents, expected);
    assert_eq!(without_documents.get(2).map(String::as_str), Some("Task List - Current Document"));
}

/// Covers TASKLIST-038: the columns of the menu Grouping, in its order.
#[test]
fn from_argument_when_given_each_name_should_return_its_group_column() {
    // Arrange
    let names = GroupColumn::ALL.map(GroupColumn::name);

    // Act
    let columns = names.map(GroupColumn::from_argument);

    // Assert
    assert_eq!(columns, GroupColumn::ALL.map(Ok));
    assert_eq!((names, GroupColumn::ALL.map(GroupColumn::label)), (["priority", "project", "path", "file"], ["Priority", "Project", "Path", "File"]));
}

/// Covers TASKLIST-061: a column that the tasks cannot be grouped by is refused with a message that names it.
#[test]
fn from_argument_when_the_tasks_cannot_be_grouped_by_the_column_should_say_so() {
    // Arrange
    let unknown = "line";

    // Act
    let refusal = GroupColumn::from_argument(unknown).expect_err("the tasks are not grouped by their lines");

    // Assert
    assert!(refusal.contains("\"line\""), "{refusal}");
    assert!(GroupColumn::ALL.iter().all(|column| refusal.contains(column.name())), "{refusal}");
}

/// Covers TASKLIST-036: the search does not look at capitals.
#[test]
fn resolve_when_the_search_has_capitals_should_take_it_in_small_letters_and_keep_the_rest() {
    // Arrange
    let collapsed: Arc<HashSet<u64>> = Arc::new(HashSet::from([4]));
    let sorting = Some(ColumnSorting { column: "line", direction: SortDirection::Down });
    let chosen = ChosenView {
        scope: ListScope::OpenDocuments,
        documents: documents(),
        tree: None,
        search: "The CART".to_owned(),
        shown_columns: vec![TaskColumn::Description],
        sorting,
        grouping: TaskGrouping::NONE.with_toggled(GroupColumn::File),
        collapsed: Arc::clone(&collapsed),
    };

    // Act
    let view = chosen.resolve();

    // Assert
    assert_eq!((view.search.as_str(), view.scope), ("the cart", files(&["A.cs", "B.cs", "C.cs"])));
    assert_eq!((view.shown_columns, view.sorting, view.collapsed), (vec![TaskColumn::Description], sorting, collapsed));
    assert_eq!(view.grouping.levels().collect::<Vec<_>>(), [GroupColumn::File]);
}
