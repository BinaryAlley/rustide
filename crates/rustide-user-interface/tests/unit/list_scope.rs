//! Unit tests for [`ListScope`].

use std::path::Path;

use rustide_workspace::fixtures::SampleSolutionLoad;

use crate::{FileKey, ListScope, ScopeDocument, ScopeFiles};

/// Returns three open documents: `A.cs`, which is the active one, `B.cs`, which has unsaved changes, and `C.cs`.
fn documents() -> Vec<ScopeDocument> {
    let document = |name: &str, is_active: bool, is_dirty: bool| ScopeDocument { path: Path::new("shop").join(name), is_active, is_dirty };
    vec![document("A.cs", true, false), document("B.cs", false, true), document("C.cs", false, false)]
}

/// Returns the files of a scope with the documents `names` of the folder `shop`.
fn files(names: &[&str]) -> ScopeFiles {
    ScopeFiles::Files(names.iter().map(|name| FileKey::of(&Path::new("shop").join(name))).collect())
}

/// Covers ERRORLIST-019 and TASKLIST-035: the scopes of the box, in its order, by what the box and the commands call them.
#[test]
fn from_argument_when_given_each_name_should_return_its_scope() {
    // Arrange
    let names = ListScope::ALL.map(ListScope::name);

    // Act
    let scopes = names.map(ListScope::from_argument);

    // Assert
    assert_eq!(scopes, ListScope::ALL.map(Ok));
    assert_eq!(names, ["entire-solution", "current-project", "current-document", "changed-documents", "open-documents"]);
    let labels = ListScope::ALL.map(ListScope::label);
    assert_eq!(labels, ["Entire Solution", "Current Project", "Current Document", "Changed Documents", "Open Documents"]);
    assert_eq!(ListScope::default(), ListScope::EntireSolution);
}

/// Covers ERRORLIST-061 and TASKLIST-061: a scope that is not known is refused with a message that names it and those that there are.
#[test]
fn from_argument_when_the_scope_is_not_known_should_name_it_and_the_scopes_that_there_are() {
    // Arrange
    let unknown = "Entire Solution";

    // Act
    let refusal = ListScope::from_argument(unknown).expect_err("the label is not the name");

    // Assert
    assert!(refusal.contains("\"Entire Solution\""), "{refusal}");
    assert!(ListScope::ALL.iter().all(|scope| refusal.contains(scope.name())), "{refusal}");
}

/// Covers ERRORLIST-019 and TASKLIST-035: which documents each scope means.
#[test]
fn files_when_asked_for_each_scope_should_return_the_documents_that_it_means() {
    // Arrange
    let open = documents();

    // Act
    let meant = ListScope::ALL.map(|scope| scope.files(&open, None));

    // Assert
    let expected = [ScopeFiles::All, ScopeFiles::Project(None), files(&["A.cs"]), files(&["B.cs"]), files(&["A.cs", "B.cs", "C.cs"])];
    assert_eq!(meant, expected, "without a solution the active document belongs to no project");
}

#[test]
fn files_when_no_document_is_open_should_mean_no_file() {
    // Arrange
    let scopes = [ListScope::CurrentProject, ListScope::CurrentDocument, ListScope::ChangedDocuments, ListScope::OpenDocuments];

    // Act
    let meant = scopes.map(|scope| scope.files(&[], None));

    // Assert
    assert_eq!(meant, [ScopeFiles::Project(None), files(&[]), files(&[]), files(&[])]);
}

/// Covers ERRORLIST-019 and TASKLIST-006: the title names every scope but the entire solution, and the current document with the name of its file. Without an
/// active document, or without a project, nothing stands in parentheses.
#[test]
fn title_when_asked_for_each_scope_should_name_it_and_the_current_document() {
    // Arrange
    let open = documents();

    // Act
    let with_documents = ListScope::ALL.map(|scope| scope.title("List", &open, None));
    let without_documents = ListScope::ALL.map(|scope| scope.title("List", &[], None));

    // Assert
    let expected = ["List", "List - Current Project", "List - Current Document (A.cs)", "List - Changed Documents", "List - Open Documents"];
    assert_eq!(with_documents, expected);
    assert_eq!(without_documents.get(2).map(String::as_str), Some("List - Current Document"));
}

/// Covers ERRORLIST-019 and TASKLIST-035: the current project is the one of the active document.
#[test]
fn files_when_the_active_document_is_in_a_project_should_mean_that_project() {
    // Arrange
    let sample = SampleSolutionLoad::new();
    let open = [ScopeDocument { path: sample.project_file("Sample.App", "Program.cs"), is_active: true, is_dirty: false }];
    let tree = sample.tree();

    // Act
    let meant = ListScope::CurrentProject.files(&open, Some(&tree));

    // Assert
    assert_eq!(meant, ScopeFiles::Project(Some(FileKey::of(&sample.project_path("Sample.App")))));
    assert_eq!(ListScope::CurrentProject.title("List", &open, Some(&tree)), "List - Current Project (Sample.App)");
}

#[test]
fn holds_when_an_item_has_no_file_or_project_should_show_it_in_the_entire_solution_only() {
    // Arrange
    let [file, project] = ["A.cs", "Shop.csproj"].map(|name| FileKey::of(&Path::new("shop").join(name)));
    let of_project = ScopeFiles::Project(Some(project.clone()));
    let scopes = [ScopeFiles::All, ScopeFiles::Project(None), of_project, files(&["A.cs"])];

    // Act
    let homeless = scopes.each_ref().map(|scope| scope.holds(None, None));
    let of_file = scopes.each_ref().map(|scope| scope.holds(Some(&file), Some(&project)));

    // Assert
    assert_eq!((homeless, of_file), ([true, false, false, false], [true, false, true, true]));
}
