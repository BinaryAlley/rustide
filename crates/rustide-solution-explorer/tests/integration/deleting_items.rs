//! Integration tests for deleting files and folders with the command Delete (specs/solution-explorer/file-operations.md, FILEOP-050 to FILEOP-057, FILEOP-141
//! to FILEOP-143, FILEOP-183 and FILEOP-210 to FILEOP-215). Everything is deleted from the temporary folder of the test, into a recycle bin in another one.

use std::{fs, path::Path};

use rustide_commands::{CommandId, CommandOutcome};
use rustide_platform::fixtures::recycle_bin_in;
use rustide_testkit::link_folder;
use rustide_user_interface::{CommandDispatcher, DELETE_FILES, DISCARD_UNSAVED_WORK, QuestionService, RecycleBinInUse, StateRegistry, permission_refusal};
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::{
    deletion_limits::{ANSWER_QUESTION, CUSTOMER as LIMITS_CUSTOMER, Desk as LimitsDesk, LINKED, LISTING as LISTING_PROJECT, SECRET_FILE},
    file_shell::FileShell,
    reference_shell::{REMOVE, ReferenceShell},
    selecting_several::SELECT_NODE,
    unloading_projects::show_beside,
};

/// The command that deletes.
const DELETE: &str = "solution-explorer.delete";

/// The file that most of these tests delete.
const CUSTOMER: &str = "Sample.Library/Models/Customer.cs";

/// The file beside it.
const ORDER: &str = "Sample.Library/Models/Order.cs";

/// The project file that lists its files.
const LISTING: &str = "Sample.Listing/Sample.Listing.csproj";

/// The solution on the disk with a recycle bin of its own.
struct Desk {
    /// The shell with the files.
    files: FileShell,
    /// The folder with the recycle bin.
    bin_folder: TempDir,
}

impl Desk {
    /// Sets up the solution with [`ORDER`] beside [`CUSTOMER`], and a recycle bin that takes nothing larger than `largest_item` bytes.
    ///
    /// # Panics
    ///
    /// Panics when that is not possible, which makes the test fail.
    #[expect(clippy::expect_used, reason = "files that cannot be made must fail the test")]
    fn new(largest_item: Option<u64>) -> Self {
        let files = FileShell::loading(0).expect("the shell can be set up");
        fs::write(files.files.path(ORDER), "class Order;\n").expect("the file can be written");
        files.files.finish_everything();
        files.shell.context.run_until_parked();
        let bin_folder = TempDir::new().expect("a folder can be made");
        let bin = recycle_bin_in(&bin_folder.path().join("Trash"), largest_item);
        files.shell.context.update(|app| RecycleBinInUse::set(app, bin));
        Self { files, bin_folder }
    }

    /// Deletes the nodes of `places` up to the question.
    fn delete(&self, places: &[&str]) -> CommandOutcome {
        let keys: Vec<String> = places.iter().map(|place| self.files.key(place)).collect();
        self.files.shell.run(DELETE, &[("nodes", &keys.join(";"))])
    }

    /// Returns the names of what lies in the recycle bin, sorted.
    fn binned(&self) -> Vec<String> {
        names_in(&self.bin_folder.path().join("Trash").join("files"))
    }
}

/// Returns the names of what lies in `folder`, sorted.
fn names_in(folder: &Path) -> Vec<String> {
    let entries = fs::read_dir(folder).into_iter().flatten().filter_map(Result::ok);
    let mut names: Vec<String> = entries.map(|entry| entry.file_name().to_string_lossy().into_owned()).collect();
    names.sort_unstable();
    names
}

/// Returns the open question, or `null` when there is none.
pub(crate) fn question(files: &FileShell) -> Value {
    // The state has all of its fields also while no question is open (QUESTION-060).
    let state = files.shell.context.read(|app| StateRegistry::read(app, "shell.question"));
    state.filter(|told| told.get("id").is_some_and(Value::is_number)).unwrap_or_default()
}

/// Returns the text `name` of the open question.
fn text(files: &FileShell, name: &str) -> String {
    question(files).get(name).and_then(Value::as_str).unwrap_or_default().to_owned()
}

/// Gives the open question the answer `answer`, and lets what follows finish.
pub(crate) fn answer(files: &FileShell, answer: &str) -> CommandOutcome {
    let number = question(files).get("id").and_then(Value::as_u64).unwrap_or_default().to_string();
    files.shell.run("window.answer-question", &[("question", &number), ("answer", answer)])
}

/// Returns the rows of the open question, each with its text and the text after it.
fn listed(files: &FileShell) -> Vec<(String, String)> {
    let items = question(files).get("items").and_then(Value::as_array).cloned().unwrap_or_default();
    let field = |item: &Value, name: &str| item.get(name).and_then(Value::as_str).unwrap_or_default().replace('\\', "/");
    items.iter().map(|item| (field(item, "text"), field(item, "detail"))).collect()
}

/// Returns `name` of the last operation in the state.
fn last(files: &FileShell, name: &str) -> Value {
    files.operations().last().and_then(|operation| operation.get(name)).cloned().unwrap_or_default()
}

/// Returns the message of `outcome` when the command did not run.
fn refusal(outcome: &CommandOutcome) -> Option<&str> {
    if let CommandOutcome::Failed { message } = outcome { Some(message) } else { None }
}

/// Covers FILEOP-050, FILEOP-052, FILEOP-054, FILEOP-210 and FILEOP-213: nothing goes before the answer; then the file is in the recycle bin, the next one is
/// selected and the state tells of it.
#[test]
fn delete_when_a_file_is_selected_should_ask_and_then_move_it_to_the_bin() {
    // Arrange
    let desk = Desk::new(None);
    let shell = &desk.files.shell;
    shell.run(SELECT_NODE, &[("node", &desk.files.key(CUSTOMER))]);

    // Act
    let outcome = shell.run(DELETE, &[]);
    let while_asking = (text(&desk.files, "title"), text(&desk.files, "question"), listed(&desk.files), desk.files.path_exists(CUSTOMER));
    answer(&desk.files, "delete");

    // Assert
    assert!(matches!(outcome, CommandOutcome::Started { .. }), "{outcome:?}");
    let (title, question_text, items, is_there) = while_asking;
    assert_eq!((title.as_str(), items, is_there), ("Delete File", Vec::new(), true));
    assert!(question_text.starts_with("Customer.cs will be deleted. You can bring it back from the "), "{question_text}");
    assert_eq!((desk.files.path_exists(CUSTOMER), desk.files.path_exists(ORDER), desk.binned()), (false, true, vec!["Customer.cs".to_owned()]));
    assert_eq!((shell.row("Customer.cs"), shell.selected().as_deref()), (None, Some("Order.cs")));
    assert_eq!([last(&desk.files, "kind"), last(&desk.files, "result"), last(&desk.files, "done")], [json!("delete"), json!("succeeded"), json!(1)]);
    assert_eq!(last(&desk.files, "target"), json!(CUSTOMER));
}

/// Covers FILEOP-050 and FILEOP-215: Cancel leaves everything as it is.
#[test]
fn delete_when_the_question_is_cancelled_should_change_nothing() {
    // Arrange
    let desk = Desk::new(None);
    let before = desk.files.everything_on_disk();
    desk.delete(&["Sample.Library/Models"]);

    // Act
    answer(&desk.files, "cancel");

    // Assert
    assert_eq!((desk.files.everything_on_disk(), desk.binned(), desk.files.results()), (before, Vec::new(), vec!["stopped".to_owned()]));
}

/// Covers FILEOP-050: the question before a folder goes counts its files and lists them with their folders, marked when the project does not have them.
#[test]
fn delete_when_a_folder_goes_should_list_its_files() {
    // Arrange
    let desk = Desk::new(None);
    let deep = desk.files.files.path("Sample.Library/Models/Deep");
    fs::create_dir_all(&deep).expect("the folder can be made");
    fs::write(deep.join("notes.tmp"), "").expect("the file can be written");

    // Act
    desk.delete(&["Sample.Library/Models"]);
    let (title, question_text, items) = (text(&desk.files, "title"), text(&desk.files, "question"), listed(&desk.files));
    answer(&desk.files, "delete");

    // Assert
    assert_eq!(title, "Delete Folder");
    assert!(question_text.starts_with("The folder Models and everything in it will be deleted: 3 files. You can bring it back"), "{question_text}");
    let row = |name: &str, detail: &str| (name.to_owned(), detail.to_owned());
    assert_eq!(items.len(), 3);
    assert!(items.contains(&row("Customer.cs", "Sample.Library/Models")), "{items:?}");
    assert!(items.contains(&row("notes.tmp", "Sample.Library/Models/Deep, not in the project")), "{items:?}");
    assert_eq!((desk.files.path_exists("Sample.Library/Models"), desk.binned()), (false, vec!["Models".to_owned()]));
}

/// Covers FILEOP-050 and FILEOP-052: a recycle bin that nobody handed in takes nothing, so the question says that nothing brings the file back, and it stays.
#[test]
fn delete_when_no_bin_was_handed_in_should_delete_nothing() {
    // Arrange
    let files = FileShell::new().expect("the shell can be set up");
    let before = files.everything_on_disk();
    files.shell.run(DELETE, &[("node", &files.key(CUSTOMER))]);
    let question_text = text(&files, "question");

    // Act
    answer(&files, "delete");

    // Assert
    assert_eq!(question_text, "Customer.cs will be deleted. Nothing will bring it back.");
    assert_eq!((files.everything_on_disk(), files.results()), (before, vec!["failed".to_owned()]));
}

/// Covers FILEOP-051, FILEOP-054 and FILEOP-215: unsaved edits are listed and need an answer of their own, and the document is closed without a question.
#[test]
fn delete_when_the_file_has_unsaved_edits_should_say_so() {
    // Arrange
    let desk = Desk::new(None);
    let path = desk.files.files.path(CUSTOMER).to_string_lossy().into_owned();
    desk.files.shell.run("file.open-file", &[("path", &path)]);
    desk.files.shell.edit(&path, "edited");
    desk.delete(&[CUSTOMER]);
    let (items, note) = (listed(&desk.files), text(&desk.files, "note"));

    // Act
    let without = answer(&desk.files, "delete");
    let is_there = desk.files.path_exists(CUSTOMER);
    answer(&desk.files, "delete-unsaved");

    // Assert
    assert_eq!(items, [("Customer.cs".to_owned(), "Sample.Library/Models, unsaved edits".to_owned())]);
    assert_eq!(note, "Unsaved edits are lost for good.");
    assert!(refusal(&without).is_some() && is_there, "the question has no such answer: {without:?}");
    assert_eq!((desk.files.path_exists(CUSTOMER), question(&desk.files)), (false, Value::Null));
}

/// Covers COMPARE-109 with FILEOP-051 and FILEOP-054: the unsaved edits of a document without a tab, which only a tab of something else shows, are listed too.
/// Cancel keeps them and the file, and only the answer that names them gives them up.
#[test]
fn delete_when_the_unsaved_document_has_no_tab_should_say_so_and_keep_it_on_cancel() {
    // Arrange
    let desk = Desk::new(None);
    let shell = &desk.files.shell;
    let path = desk.files.files.path(CUSTOMER).to_string_lossy().into_owned();
    shell.run("file.open-file", &[("path", &path)]);
    assert!(shell.context.update(|app| show_beside(&path, app)), "the document is not open");
    shell.edit(&path, "edited");
    let closed = shell.run("window.close-document", &[("path", &path)]);
    let unsaved = || {
        let state = shell.context.read(|app| StateRegistry::read(app, "shell.documents")).unwrap_or_default();
        state.get("withoutTab").and_then(Value::as_array).into_iter().flatten().filter(|document| document.get("isDirty") == Some(&json!(true))).count()
    };
    let before = unsaved();

    // Act
    desk.delete(&[CUSTOMER]);
    let items = listed(&desk.files);
    answer(&desk.files, "cancel");
    let after_cancel = (unsaved(), desk.files.path_exists(CUSTOMER));
    desk.delete(&[CUSTOMER]);
    answer(&desk.files, "delete-unsaved");

    // Assert
    assert_eq!((closed, before), (CommandOutcome::Completed, 1));
    assert_eq!(items, [("Customer.cs".to_owned(), "Sample.Library/Models, unsaved edits".to_owned())]);
    assert_eq!(after_cancel, (1, true));
    assert_eq!((unsaved(), desk.files.path_exists(CUSTOMER)), (0, false));
}

/// Covers FILEOP-057: what changes while the question is open is asked about again, and stays until then.
#[test]
fn delete_when_the_file_changes_during_the_question_should_ask_again() {
    // Arrange
    let desk = Desk::new(None);
    desk.delete(&[CUSTOMER]);
    let first = question(&desk.files).get("id").cloned();
    fs::write(desk.files.files.path(CUSTOMER), "something that another program wrote").expect("the file can be written");

    // Act
    answer(&desk.files, "delete");
    let second = question(&desk.files).get("id").cloned();
    let is_there = desk.files.path_exists(CUSTOMER);
    answer(&desk.files, "cancel");

    // Assert
    assert!(second.is_some() && second != first, "{second:?}");
    assert_eq!((is_there, desk.files.path_exists(CUSTOMER), desk.binned()), (true, true, Vec::new()));
}

/// Covers FILEOP-053: what the recycle bin does not take is asked about once more, with the reason, and goes for good only after that.
#[test]
fn delete_when_the_bin_does_not_take_the_file_should_ask_again_with_the_reason() {
    for (second_answer, is_left, expected) in [("delete", false, "succeeded"), ("cancel", true, "stopped")] {
        // Arrange
        let desk = Desk::new(Some(1));
        desk.delete(&[CUSTOMER]);

        // Act
        answer(&desk.files, "delete");
        let (question_text, is_there) = (text(&desk.files, "question"), desk.files.path_exists(CUSTOMER));
        answer(&desk.files, second_answer);

        // Assert
        assert!(question_text.starts_with("Customer.cs will be deleted. Nothing will bring it back.\n"), "{question_text}");
        assert!(question_text.contains("did not take it, because it is too large"), "{question_text}");
        assert!(is_there, "nothing goes for good on that account");
        assert_eq!((desk.files.path_exists(CUSTOMER), desk.binned()), (is_left, Vec::new()), "answer: {second_answer}");
        assert_eq!(desk.files.results(), [expected], "answer: {second_answer}");
    }
}

/// Covers FILEOP-091 and FILEOP-094: the entry of a project file goes with the file, and unsaved edits of the project file are asked about before that.
#[test]
fn delete_when_the_project_file_names_the_file_should_take_its_entry_out() {
    // Arrange
    let desk = Desk::new(None);
    let path = desk.files.files.path(LISTING).to_string_lossy().into_owned();
    desk.files.shell.run("file.open-file", &[("path", &path)]);
    desk.files.shell.edit(&path, "<Project><!-- edited --><ItemGroup><Compile Include=\"Program.cs\" /></ItemGroup></Project>\n");
    desk.delete(&["Sample.Listing/Program.cs"]);

    // Act
    answer(&desk.files, "delete");
    let kind = text(&desk.files, "kind");
    let is_there = desk.files.path_exists("Sample.Listing/Program.cs");
    answer(&desk.files, "save");

    // Assert
    assert_eq!((kind.as_str(), is_there), ("solution-explorer.save-project-file", true));
    assert_eq!(desk.files.results(), ["succeeded"], "{}", desk.files.shell.status());
    let project = desk.files.text(LISTING).unwrap_or_default();
    assert!(project.contains("<!-- edited -->") && !project.contains("Program.cs"), "{project}");
    assert!(!desk.files.path_exists("Sample.Listing/Program.cs") && desk.files.shell.row("Program.cs").is_none());
}

/// Covers FILEOP-141, FILEOP-142 and FILEOP-143: one question for all, in which an item inside another counts with that one.
#[test]
fn delete_when_several_items_are_named_should_ask_once_for_all() {
    // Arrange
    let desk = Desk::new(None);

    // Act
    desk.delete(&[CUSTOMER, "Sample.Library/Models", "Sample.Standard/Shelf.cs"]);
    let (title, question_text) = (text(&desk.files, "title"), text(&desk.files, "question"));
    answer(&desk.files, "delete");

    // Assert
    assert_eq!(title, "Delete Items");
    assert!(question_text.starts_with("These 2 items will be deleted, with 3 files. You can bring them back"), "{question_text}");
    assert_eq!(desk.binned(), ["Models", "Shelf.cs"]);
    assert_eq!([last(&desk.files, "result"), last(&desk.files, "done"), last(&desk.files, "total")], [json!("succeeded"), json!(2), json!(2)]);
}

/// Covers FILEOP-056: a folder that is a link goes as a link, and what it leads to stays.
#[test]
fn delete_when_the_folder_is_a_link_should_leave_what_it_leads_to() {
    // Arrange
    let desk = Desk::new(None);
    let elsewhere = TempDir::new().expect("a folder can be made");
    let kept = elsewhere.path().join("kept.cs");
    fs::write(&kept, "kept").expect("the file can be written");
    let link = desk.files.files.path("Sample.Library/Nothing");
    fs::remove_dir(&link).expect("the empty folder of the test can be removed");
    link_folder(elsewhere.path(), &link).expect("the link can be made");

    // Act
    desk.delete(&["Sample.Library/Nothing"]);
    let question_text = text(&desk.files, "question");
    answer(&desk.files, "delete");

    // Assert
    assert!(question_text.starts_with("The link Nothing will be deleted. What it leads to stays."), "{question_text}");
    assert!(fs::symlink_metadata(&link).is_err(), "the link is gone");
    assert_eq!(fs::read_to_string(&kept).ok().as_deref(), Some("kept"));
}

/// Covers FILEOP-055: files that only a nesting rule shows under a deleted one stay, and the question says so.
#[test]
fn delete_when_files_are_shown_under_the_file_should_say_that_they_stay() {
    // Arrange
    let names = ["Sample.Library/settings.json", "Sample.Library/settings.Development.json"];
    let files = FileShell::loading(0).expect("the shell can be set up");
    for name in names {
        fs::write(files.files.path(name), "{}").expect("the file can be written");
    }
    files.files.finish_everything();
    files.shell.context.run_until_parked();
    files.shell.run("solution-explorer.select-file-nesting-set", &[("set", "web")]);

    // Act
    files.shell.run(DELETE, &[("node", &files.key("Sample.Library/settings.json"))]);
    let note = text(&files, "note");
    answer(&files, "cancel");

    // Assert
    assert_eq!(note, "The files shown under it stay.");
}

/// Covers FILEOP-183: a write-protected file has a list that says so.
#[test]
fn delete_when_the_file_is_write_protected_should_mark_it() {
    // Arrange
    let desk = Desk::new(None);
    let path = desk.files.files.path(CUSTOMER);
    let before = fs::metadata(&path).expect("the file is there").permissions();
    let mut protected = before.clone();
    protected.set_readonly(true);
    fs::set_permissions(&path, protected).expect("the file can be protected");

    // Act
    desk.delete(&[CUSTOMER]);
    let items = listed(&desk.files);
    answer(&desk.files, "cancel");
    fs::set_permissions(&path, before).expect("the protection can be taken away");

    // Assert
    assert_eq!(items, [("Customer.cs".to_owned(), "Sample.Library/Models, write-protected".to_owned())]);
}

/// Covers FILEOP-007 and FILEOP-011: what is no file or folder of a project is refused with a sentence that names it, and nobody is asked.
#[test]
fn delete_when_the_node_cannot_be_deleted_should_refuse() {
    // Arrange
    let desk = Desk::new(None);
    for name in ["docs", "Sample.Library"] {
        desk.files.shell.run_on("solution-explorer.expand-node", name);
    }
    let before = desk.files.everything_on_disk();
    let cases = [
        ("docs", "Rustide cannot remove docs from the solution yet."),
        ("readme.md", "Rustide cannot remove readme.md from the solution yet."),
        ("Sample.Library", "Rustide cannot remove Sample.Library from the solution yet."),
        ("Dependencies", "Dependencies cannot be deleted."),
    ];

    for (row, expected) in cases {
        // Act
        let outcome = desk.files.shell.run_on(DELETE, row);
        let is_enabled = {
            desk.files.shell.run_on(SELECT_NODE, row);
            desk.files.shell.context.read(|app| CommandDispatcher::is_enabled(app, CommandId::new(DELETE)))
        };

        // Assert
        assert_eq!((refusal(&outcome), is_enabled), (Some(expected), false), "{row}");
        assert_eq!((question(&desk.files), desk.files.everything_on_disk()), (Value::Null, before.clone()), "{row}");
    }
}

/// Covers FILEOP-004 and FILEOP-213: a deletion that is stopped before anybody was asked asks nobody and deletes nothing.
#[test]
fn stop_file_operation_when_a_deletion_has_not_begun_should_leave_the_file() {
    // Arrange
    let desk = Desk::new(None);
    let before = desk.files.everything_on_disk();
    desk.files.shell.start(DELETE, &[("node", &desk.files.key(CUSTOMER))]);

    // Act
    desk.files.shell.run("solution-explorer.stop-file-operation", &[]);

    // Assert
    assert_eq!((desk.files.results(), question(&desk.files)), (vec!["stopped".to_owned()], Value::Null));
    assert_eq!(desk.files.everything_on_disk(), before);
}

/// Covers FILEOP-210 and FILEOP-211: without Delete Files an agent deletes nothing, and nobody is asked.
#[test]
fn delete_when_an_agent_has_no_permission_should_refuse() {
    // Arrange
    let shell = ReferenceShell::new(0, &[]).expect("the shell can be set up");
    let before = shell.files.everything_on_disk();

    // Act
    let outcome = shell.run_as_an_agent_with(&[], DELETE, &[("node", &shell.files.key(CUSTOMER))]);

    // Assert
    assert_eq!(refusal(&outcome), Some(permission_refusal(&DELETE_FILES).as_str()));
    assert_eq!((question(&shell.files), shell.files.everything_on_disk()), (Value::Null, before));
}

/// Covers FILEOP-215: what each answer needs from an agent.
#[test]
fn delete_question_when_registered_should_name_what_its_answers_need() {
    // Arrange
    let files = FileShell::new().expect("the shell can be set up");

    // Act
    let kinds = files.shell.context.read(QuestionService::kinds);

    // Assert
    let kind = kinds.iter().find(|kind| kind.id == "solution-explorer.delete").expect("the question is registered");
    let needs: Vec<(&str, Vec<&str>)> =
        kind.answers.iter().map(|answer| (answer.id, answer.permissions.iter().map(|permission| permission.name).collect())).collect();
    assert_eq!(needs, [("delete", vec![DELETE_FILES.name]), ("delete-unsaved", vec![DELETE_FILES.name, DISCARD_UNSAVED_WORK.name]), ("cancel", vec![])]);
}

/// Covers FILEOP-056 and FILEOP-212: an agent may delete a link in its folders that leads out of them. What it leads to stays, and no state tells where that
/// is.
#[test]
fn delete_when_an_agent_deletes_a_link_that_leads_outside_should_take_the_link_alone() {
    // Arrange
    let desk = LimitsDesk::new().expect("the shell can be set up");
    desk.shell.run_as_an_agent_with(&[DELETE_FILES.name], DELETE, &[("nodes", &desk.keys(&[LINKED]))]);
    let asked = desk.shell.state_for_an_agent("shell.question").to_string();

    // Act
    desk.shell.run_as_an_agent_with(&[DELETE_FILES.name], ANSWER_QUESTION, &[("question", &desk.number()), ("answer", "delete")]);

    // Assert
    assert_eq!(desk.shell.files.results(), ["succeeded"], "{}", desk.shell.failure());
    assert!(fs::symlink_metadata(desk.shell.files.files.path(LINKED)).is_err(), "the link is gone");
    assert!(desk.elsewhere.path().join("Behind").join("Behind.cs").exists());
    let outside = desk.elsewhere.path().file_name().expect("the folder has a name").to_string_lossy().into_owned();
    let told = format!("{asked}{}", desk.shell.state_for_an_agent("solution-explorer.file-operations"));
    assert!(asked.contains("Linked") && !told.contains(&outside), "{told}");
}

/// Covers FILEOP-170 and FILEOP-212: an agent may take the link of a project in its folders to a file outside out of the project. The file stays.
#[test]
fn remove_when_the_link_of_a_project_leads_outside_should_let_an_agent_take_the_entry_out() {
    // Arrange
    let desk = LimitsDesk::new().expect("the shell can be set up");
    desk.shell.files.shell.run_on("solution-explorer.expand-node", LISTING_PROJECT);
    let link = desk.shell.files.shell.key("Outward.cs");

    // Act
    desk.shell.run_as_an_agent_with(&[DELETE_FILES.name], REMOVE, &[("node", &link)]);

    // Assert
    assert_eq!(desk.shell.files.results(), ["succeeded"], "{}", desk.shell.failure());
    assert!(!desk.shell.text(LISTING_PROJECT).contains("Outward.cs"));
    assert!(desk.elsewhere.path().join("Outward.cs").exists());
}

/// Covers FILEOP-217: in the place of a question about files that an agent may not use, it reads that there is one about such files.
#[test]
fn delete_when_a_person_is_asked_about_files_outside_should_tell_an_agent_that_there_is_a_question() {
    // Arrange
    let desk = LimitsDesk::new().expect("the shell can be set up");

    // Act
    desk.shell.run(DELETE, &[("nodes", &desk.keys(&[LIMITS_CUSTOMER, SECRET_FILE]))]);

    // Assert
    let told = desk.shell.state_for_an_agent("shell.question");
    assert!(told["question"].as_str().is_some_and(|text| text.contains("outside the folders AI agents may use")), "{told}");
    assert_eq!(told["note"], Value::Null, "{told}");
    let names: Vec<&str> = told["items"].as_array().into_iter().flatten().filter_map(|item| item["text"].as_str()).collect();
    assert_eq!(names, ["Customer.cs", "an item outside the folders AI agents may use"], "{told}");
}
