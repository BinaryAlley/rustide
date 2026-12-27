//! Behavior test for staging differences of a file whose name has other letter cases on disk than in the path of the document (COMPARE-080).

use rustide_editor_view::register_text_editor;
use rustide_git::fixtures::TestRepository;
use serde_json::{Value, json};

use crate::repository_window::RepositoryWindow;

/// Covers COMPARE-080 and COMPARE-086: on Windows a project can name the file `cart.cs` that the repository has as `Cart.cs`. A difference of it is staged
/// where the repository has the file, and the index gets no second entry. It is refused, because `cart.cs` is looked up in the index letter by letter.
#[cfg(windows)]
#[test]
fn stage_difference_when_the_document_has_other_letter_cases_should_stage_the_file_of_the_repository() {
    // Arrange
    let repository = TestRepository::new().expect("the repository is made");
    repository.commit_file("Cart.cs", "one\ntwo\nthree\n").expect("the file is committed");
    repository.write("Cart.cs", "one\n2\nthree\n").expect("the file is written");
    let mut window = RepositoryWindow::open_changes_only(repository).expect("the repository opens");
    window.git.shell.context.update(register_text_editor).expect("the editor is registered");
    let path = window.repo.path("cart.cs").to_string_lossy().into_owned();
    let is_ready = |state: &Value| state["differences"].is_array() && state["isComputing"] == json!(false);
    let opened = window.run("git.compare-with-unmodified", &[("path", path.as_str())]);
    let shown = window.wait_state("comparison.active", is_ready);

    // Act
    let outcome = window.run("git.stage-difference", &[]);

    // Assert
    window.wait_state("comparison.active", is_ready);
    let staged = window.repo.git(["show", ":Cart.cs"]).unwrap_or_default();
    let entries = window.repo.git(["ls-files"]).unwrap_or_default();
    let said = window.repository_message().to_string();
    assert_eq!((staged.trim_end(), entries.trim_end()), ("one\n2\nthree", "Cart.cs"), "{opened:?}, {outcome:?}, {said}, {shown}");
}
