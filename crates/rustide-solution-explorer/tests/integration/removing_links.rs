//! Integration tests for Remove on files that a project only links to (specs/solution-explorer/file-operations.md, FILEOP-141, FILEOP-143 and FILEOP-170).

use std::fs;

use rustide_commands::{CommandId, CommandOutcome};
use rustide_host_protocol::{EvaluatedProject, ProjectEvaluationOutcome, ProjectItem};
use rustide_user_interface::CommandDispatcher;
use serde_json::{Value, json};

use crate::{
    deleting_items::question,
    file_shell::FileShell,
    selecting_several::{SELECT_NODE, select_rows},
};

/// The command that removes.
const REMOVE: &str = "solution-explorer.remove";

/// The project that links to the files.
const PROJECT: &str = "Sample.Listing";

/// Its project file.
const LISTING: &str = "Sample.Listing/Sample.Listing.csproj";

/// The files that it links to.
const LINKED: [&str; 2] = ["shared/One.cs", "shared/Two.cs"];

/// Returns the shell in which [`PROJECT`] links to the files of [`LINKED`], with the text `project_text` in its file.
///
/// # Panics
///
/// Panics when the files cannot be written, which makes the test fail.
#[expect(clippy::expect_used, reason = "files that cannot be made must fail the test")]
pub(crate) fn shell_with_links(project_text: &str) -> FileShell {
    let files = FileShell::loading(0).expect("the shell can be set up");
    fs::create_dir_all(files.files.path("shared")).expect("the folder can be made");
    for name in LINKED {
        fs::write(files.files.path(name), "").expect("the file can be written");
    }
    fs::write(files.files.path(LISTING), project_text).expect("the file can be written");
    let ProjectEvaluationOutcome::Evaluated { project } = files.files.evaluation(PROJECT) else { return files };
    let link = |name: &str| {
        let path = files.files.path(name).to_string_lossy().into_owned();
        ProjectItem { item_type: "Compile".to_owned(), path, link: None, dependent_upon: None }
    };
    let items = project.items.iter().cloned().chain(LINKED.map(link)).collect();
    files.files.read_solution();
    files.files.report(PROJECT, ProjectEvaluationOutcome::Evaluated { project: Box::new(EvaluatedProject { items, ..*project }) });
    files.files.evaluate_project("Sample.Library");
    files.files.evaluate_project("Sample.Standard");
    files.files.finish();
    files.shell.context.run_until_parked();
    files.shell.run_on("solution-explorer.expand-node", PROJECT);
    files
}

/// Returns the text of the project file that names `names` in the folder `shared`, and `Program.cs`.
pub(crate) fn project_text(names: &[&str]) -> String {
    let links = names.iter().map(|name| format!("    <Compile Include=\"..\\shared\\{name}\" />\n")).collect::<Vec<String>>().concat();
    format!("<Project>\n  <ItemGroup>\n    <Compile Include=\"Program.cs\" />\n{links}  </ItemGroup>\n</Project>\n")
}

/// Returns `name` of the last operation in the state.
fn last(files: &FileShell, name: &str) -> Value {
    files.operations().last().and_then(|operation| operation.get(name)).cloned().unwrap_or_default()
}

/// Covers FILEOP-007 and FILEOP-170: the entry goes without a question, the file stays on the disk, and Delete is not for it.
#[test]
fn remove_when_a_link_is_selected_should_take_its_entry_out_and_leave_the_file() {
    // Arrange
    let files = shell_with_links(&project_text(&["One.cs", "Two.cs"]));
    files.shell.run_on(SELECT_NODE, "One.cs");
    let is_enabled = |id| files.shell.context.read(|app| CommandDispatcher::is_enabled(app, CommandId::new(id)));
    let enabled = (is_enabled(REMOVE), is_enabled("solution-explorer.delete"));

    // Act
    let outcome = files.shell.run(REMOVE, &[]);

    // Assert
    assert_eq!(enabled, (true, false));
    assert!(matches!(outcome, CommandOutcome::Started { .. }), "{outcome:?}");
    assert_eq!((question(&files), last(&files, "kind"), last(&files, "result")), (Value::Null, json!("remove-links"), json!("succeeded")));
    assert_eq!(files.text(LISTING), Some(project_text(&["Two.cs"])));
    assert!(files.path_exists("shared/One.cs") && files.shell.row("One.cs").is_none() && files.shell.row("Two.cs").is_some());
}

/// Covers FILEOP-141 and FILEOP-143: several links go together.
#[test]
fn remove_when_several_links_are_selected_should_take_all_entries_out() {
    // Arrange
    let files = shell_with_links(&project_text(&["One.cs", "Two.cs"]));
    select_rows(&files.shell, &["One.cs", "Two.cs"]);

    // Act
    files.shell.run(REMOVE, &[]);

    // Assert
    assert_eq!([last(&files, "result"), last(&files, "done"), last(&files, "total")], [json!("succeeded"), json!(2), json!(2)]);
    assert_eq!(files.text(LISTING), Some(project_text(&[])));
    assert!(LINKED.iter().all(|name| files.path_exists(name)));
}

/// Covers FILEOP-092 and FILEOP-170: a link that the project file does not name itself stays, with the reason.
#[test]
fn remove_when_the_project_file_does_not_name_the_link_should_say_so_and_change_nothing() {
    // Arrange
    let text = project_text(&["Two.cs"]);
    let files = shell_with_links(&text);

    // Act
    files.shell.run_on(REMOVE, "One.cs");

    // Assert
    assert_eq!((last(&files, "result"), files.text(LISTING)), (json!("failed"), Some(text)));
    assert!(files.shell.status().contains("Sample.Listing.csproj"), "{}", files.shell.status());
    assert!(files.shell.row("One.cs").is_some());
}

/// Covers FILEOP-141: a link and a file of the project have no command in common that takes them away.
#[test]
fn remove_when_a_link_and_a_file_of_the_project_are_selected_should_refuse() {
    // Arrange
    let text = project_text(&["One.cs", "Two.cs"]);
    let files = shell_with_links(&text);
    select_rows(&files.shell, &["One.cs", "Program.cs"]);

    // Act
    let outcomes = [REMOVE, "solution-explorer.delete"].map(|id| files.shell.run(id, &[]));

    // Assert
    assert!(outcomes.iter().all(|outcome| matches!(outcome, CommandOutcome::Failed { .. })), "{outcomes:?}");
    assert_eq!((question(&files), files.text(LISTING)), (Value::Null, Some(text)));
    assert!(files.path_exists("Sample.Listing/Program.cs"));
}
