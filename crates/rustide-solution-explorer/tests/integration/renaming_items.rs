//! Integration tests for renaming files and folders with the command Rename and a name (specs/solution-explorer/file-operations.md, FILEOP-070 to FILEOP-083
//! and FILEOP-210).

use std::fs;

use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_user_interface::{
    CommandDispatcher, RENAME_AND_MOVE_FILES, StateRegistry,
    fixtures::{switch_agent_permissions_on, switch_mcp},
};
use serde_json::{Value, json};

use crate::{
    file_shell::{ADD_NEW_FOLDER, FileShell},
    reference_shell::ReferenceShell,
};

/// The command that renames.
const RENAME: &str = "solution-explorer.rename";

/// The file that most of these tests rename.
const CUSTOMER: &str = "Sample.Library/Models/Customer.cs";

/// The project file that lists its files.
const LISTING: &str = "Sample.Listing/Sample.Listing.csproj";

/// Gives the node of `place` the name `name`, and lets it finish.
fn rename(files: &FileShell, place: &str, name: &str) -> CommandOutcome {
    files.shell.run(RENAME, &[("node", &files.key(place)), ("name", name)])
}

/// Returns the message of `outcome` when the command did not run.
fn refusal(outcome: &CommandOutcome) -> Option<&str> {
    if let CommandOutcome::Failed { message } = outcome { Some(message) } else { None }
}

/// Returns `name` of the last operation in the state.
fn last(files: &FileShell, name: &str) -> Value {
    files.operations().last().and_then(|operation| operation.get(name)).cloned().unwrap_or_default()
}

/// Covers FILEOP-210, FILEOP-078, FILEOP-080 and FILEOP-213: the file has its new name with its contents, stays selected, and the state tells of the operation.
#[test]
fn rename_when_a_file_gets_a_new_name_should_rename_it_and_keep_it_selected() {
    // Arrange
    let files = FileShell::new().expect("the shell can be set up");
    let contents = files.text(CUSTOMER);
    files.shell.run("solution-explorer.select-node", &[("node", &files.key(CUSTOMER))]);

    // Act
    let outcome = files.shell.run(RENAME, &[("name", "Client.cs")]);

    // Assert
    assert!(matches!(outcome, CommandOutcome::Started { .. }), "{outcome:?}");
    assert_eq!((files.text("Sample.Library/Models/Client.cs"), files.text(CUSTOMER)), (contents, None));
    assert_eq!(files.shell.selected().as_deref(), Some("Client.cs"));
    assert!(files.shell.row("Customer.cs").is_none(), "the old name is gone from the tree");
    assert_eq!([last(&files, "kind"), last(&files, "result"), last(&files, "done")], [json!("rename"), json!("succeeded"), json!(1)]);
    assert_eq!(last(&files, "target"), json!("Sample.Library/Models/Customer.cs"));
    assert_eq!(files.shell.status(), "Ready");
}

/// Covers FILEOP-080: a renamed folder stays expanded, and what is selected in it stays selected.
#[test]
fn rename_when_a_folder_gets_a_new_name_should_keep_it_expanded_and_the_file_in_it_selected() {
    // Arrange
    let files = FileShell::new().expect("the shell can be set up");
    for folder in ["Sample.Library", "Sample.Library/Models"] {
        files.shell.run("solution-explorer.expand-node", &[("node", &files.key(folder))]);
    }
    files.shell.run("solution-explorer.select-node", &[("node", &files.key(CUSTOMER))]);

    // Act
    let outcome = rename(&files, "Sample.Library/Models", "Entities");

    // Assert
    assert!(matches!(outcome, CommandOutcome::Started { .. }), "{outcome:?}");
    assert!(files.text("Sample.Library/Entities/Customer.cs").is_some());
    assert!(!files.path_exists("Sample.Library/Models"));
    assert_eq!(files.shell.expansion("Entities").as_deref(), Some("expanded"));
    assert_eq!(files.shell.expansion("Services").as_deref(), Some("collapsed"));
    assert_eq!(files.shell.selected().as_deref(), Some("Customer.cs"));
    assert_eq!(files.shell.key("Customer.cs"), files.key("Sample.Library/Entities/Customer.cs"));
}

/// Covers FILEOP-080: an empty folder, which no file leads to, stays in the tree under its new name.
#[test]
fn rename_when_the_folder_is_empty_should_show_it_under_its_new_name() {
    // Arrange
    let files = FileShell::new().expect("the shell can be set up");

    // Act
    rename(&files, "Sample.Library/Nothing", "Something");

    // Assert
    assert_eq!(files.results(), ["succeeded"]);
    assert!(files.path_exists("Sample.Library/Something") && !files.path_exists("Sample.Library/Nothing"));
}

/// Covers FILEOP-076: another letter case is a rename of its own, and the same name does nothing.
#[test]
fn rename_when_only_the_letter_case_differs_should_rename_and_with_the_same_name_do_nothing() {
    // Arrange
    let files = FileShell::new().expect("the shell can be set up");

    // Act
    let same = rename(&files, CUSTOMER, "Customer.cs");
    let results_of_same = files.results();
    rename(&files, CUSTOMER, "customer.cs");

    // Assert
    assert_eq!((same, results_of_same), (CommandOutcome::Completed, Vec::new()));
    assert_eq!(files.results(), ["succeeded"]);
    let names = files.everything_on_disk();
    assert!(names.contains(&"Sample.Library/Models/customer.cs".to_owned()) && !names.contains(&CUSTOMER.to_owned()), "{names:?}");
}

/// Covers FILEOP-074 and FILEOP-075: a name that cannot be used is refused at once with its reason, and nothing changes.
#[test]
fn rename_when_the_name_cannot_be_used_should_refuse_with_the_reason_and_change_nothing() {
    // Arrange
    let files = FileShell::new().expect("the shell can be set up");
    fs::write(files.files.path("Sample.Library/Models/Order.cs"), "").expect("the file can be written");
    files.shell.run(ADD_NEW_FOLDER, &[("node", &files.key("Sample.Library/Models")), ("name", "Data")]);
    let before = (files.everything_on_disk(), files.results());
    let cases = [
        ("", "Enter a name."),
        ("a:b.cs", "A name cannot contain :."),
        ("Order.", "A name cannot end with a dot."),
        ("CON.cs", "Windows reserves this name."),
        ("Data", "Data already exists here."),
    ];

    for (name, expected) in cases {
        // Act
        let outcome = rename(&files, CUSTOMER, name);

        // Assert
        assert_eq!(refusal(&outcome), Some(expected), "{name}");
        assert_eq!((files.everything_on_disk(), files.results()), before, "{name}");
    }
    for name in ["Data/Order.cs", "Data\\Order.cs", "..", "../Order.cs"] {
        assert!(refusal(&rename(&files, CUSTOMER, name)).is_some_and(|message| message.ends_with('.')), "{name}");
        assert_eq!((files.everything_on_disk(), files.results()), before, "{name}");
    }
}

/// Covers FILEOP-002, FILEOP-074 and FILEOP-180: a file that the tree does not know of yet is not replaced, and the reason is in the status bar and the state.
#[test]
fn rename_when_the_disk_has_the_name_already_should_fail_and_leave_both_files() {
    // Arrange
    let files = FileShell::new().expect("the shell can be set up");
    let contents = files.text(CUSTOMER);
    fs::write(files.files.path("Sample.Library/Models/Client.cs"), "theirs").expect("the file can be written");

    // Act
    rename(&files, CUSTOMER, "Client.cs");

    // Assert
    assert_eq!(files.results(), ["failed"]);
    assert_eq!(files.shell.status(), "Client.cs already exists here.");
    assert_eq!(last(&files, "failures"), json!([{ "item": "Customer.cs", "reason": "Client.cs already exists here." }]));
    assert_eq!((files.text("Sample.Library/Models/Client.cs").as_deref(), files.text(CUSTOMER)), (Some("theirs"), contents));
}

/// Covers FILEOP-080, FILEOP-090 and FILEOP-091: in a project that lists its files the entry follows, and the file stays in the tree and selected.
#[test]
fn rename_when_the_project_file_names_the_file_should_change_its_entry_and_keep_it_selected() {
    // Arrange
    let files = FileShell::new().expect("the shell can be set up");
    let project_file = files.text(LISTING).unwrap_or_default();
    files.shell.run("solution-explorer.select-node", &[("node", &files.key("Sample.Listing/Program.cs"))]);

    // Act
    rename(&files, "Sample.Listing/Program.cs", "Start.cs");

    // Assert
    assert_eq!(files.results(), ["succeeded"], "{}", files.shell.status());
    assert!(files.path_exists("Sample.Listing/Start.cs") && !files.path_exists("Sample.Listing/Program.cs"));
    assert_eq!(files.text(LISTING), Some(project_file.replace("Program.cs", "Start.cs")));
    assert_eq!(files.shell.selected().as_deref(), Some("Start.cs"));
}

/// Covers FILEOP-092 and FILEOP-097: what only MSBuild can tell stops the rename with the reason, and nothing changes.
#[test]
fn rename_when_the_entry_has_a_property_should_say_so_and_change_nothing() {
    // Arrange
    let files = FileShell::new().expect("the shell can be set up");
    let text = r#"<Project><ItemGroup><Compile Include="$(Here)\Program.cs" /></ItemGroup></Project>"#;
    fs::write(files.files.path(LISTING), text).expect("the file can be written");
    let before = files.everything_on_disk();

    // Act
    rename(&files, "Sample.Listing/Program.cs", "Start.cs");

    // Assert
    assert_eq!(files.results(), ["failed"]);
    assert_eq!(files.shell.status(), "Sample.Listing.csproj names Program.cs by a property, so it has to be changed there by hand first.");
    assert_eq!((files.everything_on_disk(), files.text(LISTING).as_deref()), (before, Some(text)));
}

/// Covers FILEOP-094: a project file with unsaved edits that the rename changes is asked about first; Save keeps both, Cancel changes nothing.
#[test]
fn rename_when_the_project_file_has_unsaved_edits_should_ask_first() {
    for (answer, is_renamed) in [("save", true), ("cancel", false)] {
        // Arrange
        let shell = ReferenceShell::new(0, &[]).expect("the shell can be set up");
        let files = &shell.files;
        let path = shell.path("Sample.Listing");
        let before = files.text(LISTING);
        shell.run("file.open-file", &[("path", &path)]);
        files.shell.edit(&path, "<Project><!-- edited --><ItemGroup><Compile Include=\"Program.cs\" /></ItemGroup></Project>\n");

        // Act
        rename(files, "Sample.Listing/Program.cs", "Start.cs");
        let question = files.shell.context.read(|app| StateRegistry::read(app, "shell.question")).unwrap_or_default();
        let while_asking = (files.text(LISTING), files.path_exists("Sample.Listing/Program.cs"));
        let number = question.get("id").and_then(Value::as_u64).unwrap_or_default().to_string();
        shell.run("window.answer-question", &[("question", &number), ("answer", answer)]);

        // Assert
        let asked = question.to_string();
        assert!(asked.contains("Sample.Listing.csproj has unsaved edits, and this operation changes the file."), "{asked}");
        assert_eq!(while_asking, (before, true), "nothing happens before the answer");
        let text = files.text(LISTING).unwrap_or_default();
        assert_eq!((text.contains("<!-- edited -->"), text.contains("Start.cs")), (is_renamed, is_renamed), "answer: {answer}: {text}");
        assert_eq!(files.path_exists("Sample.Listing/Start.cs"), is_renamed, "answer: {answer}");
        assert_eq!(files.results(), [if is_renamed { "succeeded" } else { "stopped" }], "answer: {answer}: {}", files.shell.status());
    }
}

/// Covers FILEOP-094: when the rename does not change the project file, nobody is asked about its unsaved edits, and they stay unsaved.
#[test]
fn rename_when_the_project_file_stays_should_not_ask_about_its_unsaved_edits() {
    // Arrange
    let shell = ReferenceShell::new(0, &[]).expect("the shell can be set up");
    let path = shell.path("Sample.Library");
    let before = shell.text("Sample.Library");
    shell.run("file.open-file", &[("path", &path)]);
    shell.files.shell.edit(&path, "<Project Sdk=\"Microsoft.NET.Sdk\"><!-- edited --></Project>\n");

    // Act
    rename(&shell.files, CUSTOMER, "Client.cs");

    // Assert
    assert_eq!(shell.files.results(), ["succeeded"]);
    assert_eq!(shell.text("Sample.Library"), before);
}

/// Covers FILEOP-007 and FILEOP-082: what is no file or folder of a project is refused with a sentence that names it.
#[test]
fn rename_when_the_node_has_no_name_that_can_change_should_refuse() {
    // Arrange
    let files = FileShell::new().expect("the shell can be set up");
    for name in ["docs", "Sample.Library"] {
        files.shell.run_on("solution-explorer.expand-node", name);
    }
    let before = files.everything_on_disk();
    let cases = [
        ("docs", "Rustide cannot rename docs yet."),
        ("readme.md", "Rustide cannot rename readme.md yet."),
        ("Sample.Library", "Rustide cannot rename Sample.Library yet."),
        ("Dependencies", "Dependencies cannot be renamed."),
    ];

    for (row, expected) in cases {
        // Act
        let outcome = files.shell.run(RENAME, &[("node", &files.shell.key(row)), ("name", "Other")]);

        // Assert
        assert_eq!(refusal(&outcome), Some(expected), "{row}");
        assert_eq!((files.everything_on_disk(), files.results()), (before.clone(), Vec::new()), "{row}");
    }
}

/// Covers FILEOP-006 and FILEOP-210: without a selection, or with a node that is not there, nothing is renamed, with or without a name.
#[test]
fn rename_when_the_node_is_missing_should_say_so() {
    // Arrange
    let files = FileShell::new().expect("the shell can be set up");
    let before = files.everything_on_disk();

    // Act
    let without_selection = files.shell.run(RENAME, &[("name", "Client.cs")]);
    let unknown = files.shell.run(RENAME, &[("node", "nothing"), ("name", "Client.cs")]);
    let without_name = files.shell.run(RENAME, &[("node", "nothing")]);

    // Assert
    assert!(refusal(&without_selection).is_some(), "{without_selection:?}");
    assert!(refusal(&unknown).is_some(), "{unknown:?}");
    assert!(refusal(&without_name).is_some(), "{without_name:?}");
    assert_eq!(files.everything_on_disk(), before);
}

/// Covers FILEOP-004 and FILEOP-083: while one operation runs, no other begins, and the first one goes on to its end.
#[test]
fn rename_when_another_rename_runs_should_refuse_the_second_one() {
    // Arrange
    let files = FileShell::new().expect("the shell can be set up");
    let first = files.shell.start(RENAME, &[("node", &files.key(CUSTOMER)), ("name", "Client.cs")]);

    // Act
    let second = files.shell.start(RENAME, &[("node", &files.key("Sample.Library/Models")), ("name", "Entities")]);
    files.shell.context.run_until_parked();

    // Assert
    assert!(matches!(first, CommandOutcome::Started { .. }), "{first:?}");
    assert!(refusal(&second).is_some(), "{second:?}");
    assert_eq!(files.results(), ["succeeded"]);
    assert!(files.text("Sample.Library/Models/Client.cs").is_some());
}

/// Covers FILEOP-004 and FILEOP-213: a rename that is stopped before it began changes nothing.
#[test]
fn stop_file_operation_when_a_rename_has_not_begun_should_leave_the_file() {
    // Arrange
    let files = FileShell::new().expect("the shell can be set up");
    let before = files.everything_on_disk();
    files.shell.start(RENAME, &[("node", &files.key(CUSTOMER)), ("name", "Client.cs")]);

    // Act
    let outcome = files.shell.run("solution-explorer.stop-file-operation", &[]);

    // Assert
    assert_eq!((outcome, files.results()), (CommandOutcome::Completed, vec!["stopped".to_owned()]));
    assert_eq!(files.everything_on_disk(), before);
}

/// Covers FILEOP-011: nothing is renamed in a project that is still loading.
#[test]
fn rename_when_the_project_is_still_loading_should_refuse() {
    // Arrange
    let files = FileShell::loading(0).expect("the shell can be set up");
    let before = files.everything_on_disk();

    // Act
    let outcome = rename(&files, CUSTOMER, "Client.cs");

    // Assert
    assert!(refusal(&outcome).is_some(), "{outcome:?}");
    assert_eq!(files.everything_on_disk(), before);
}

/// Covers FILEOP-210 and FILEOP-211 with ADR 0006: an agent renames only when the user has turned Rename and Move Files on.
#[test]
fn rename_when_an_agent_asks_should_need_the_permission() {
    for is_allowed in [false, true] {
        // Arrange
        let files = FileShell::new().expect("the shell can be set up");
        let arguments = CommandArguments::default().with("node", files.key(CUSTOMER)).with("name", "Client.cs");

        // Act
        let outcome = files.shell.context.update(|app| {
            switch_mcp(app, true);
            if is_allowed {
                switch_agent_permissions_on(app, &[RENAME_AND_MOVE_FILES.name]);
            }
            CommandDispatcher::run_for(app, CommandOrigin::Agent(None), |agent_app| CommandDispatcher::run(CommandId::new(RENAME), &arguments, agent_app))
        });
        files.shell.context.run_until_parked();

        // Assert
        assert_eq!(matches!(outcome, CommandOutcome::Started { .. }), is_allowed, "{outcome:?}");
        assert_eq!(files.text("Sample.Library/Models/Client.cs").is_some(), is_allowed);
        assert_eq!(files.text(CUSTOMER).is_none(), is_allowed);
    }
}
