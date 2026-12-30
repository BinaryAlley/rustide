//! Integration tests for Exclude From Project and Include In Project, and for the menus and the other commands on what a project does not include
//! (specs/solution-explorer/file-operations.md, FILEOP-096, FILEOP-210, FILEOP-213 and FILEOP-220 to FILEOP-222; specs/solution-explorer/context-menus.md,
//! SECTX-041 and SECTX-046). The files, the recycle bin and the clipboard are those of the test alone.

use std::fs;

use rustide_commands::{CommandId, CommandOutcome};
use rustide_user_interface::{CommandDispatcher, DocumentEntry, RENAME_AND_MOVE_FILES, fixtures::expect_other_threads, main_document_well};
use serde_json::{Value, json};

use crate::{
    context_menus::lines_of,
    deleting_items::{answer, question},
    file_shell::FileShell,
    pasting_items::Desk,
    reference_shell::{ReferenceShell, failed_message},
    selecting_several::{SELECT_NODE, SELECT_NODES},
    showing_all_files::SHOW_ALL_FILES,
};

/// The command that takes items out of their project.
pub(crate) const EXCLUDE: &str = "solution-explorer.exclude-from-project";

/// The command that brings them in again.
const INCLUDE: &str = "solution-explorer.include-in-project";

/// The project that most of these tests change.
const LIBRARY: &str = "Sample.Library";

/// Its file.
const LIBRARY_FILE: &str = "Sample.Library/Sample.Library.csproj";

/// A file of it.
const CUSTOMER: &str = "Sample.Library/Models/Customer.cs";

/// The file beside it.
const ORDER: &str = "Sample.Library/Models/Order.cs";

/// The project file that lists its files.
const LISTING_FILE: &str = "Sample.Listing/Sample.Listing.csproj";

/// The text of [`LIBRARY_FILE`] at first.
const PLAIN: &str = "<Project Sdk=\"Microsoft.NET.Sdk\">\n\n  <PropertyGroup>\n    <Nullable>enable</Nullable>\n  </PropertyGroup>\n\n</Project>\n";

/// Returns the shell with [`ORDER`] beside [`CUSTOMER`] and [`PLAIN`] in the project file. The library shows all files when `shows_all_files`.
///
/// # Panics
///
/// Panics when that is not possible, which makes the test fail.
#[expect(clippy::expect_used, reason = "files that cannot be made must fail the test")]
pub(crate) fn shell_with_order(shows_all_files: bool) -> FileShell {
    let files = FileShell::loading(0).expect("the shell can be set up");
    fs::write(files.files.path(ORDER), "class Order;\n").expect("the file can be written");
    fs::write(files.files.path(LIBRARY_FILE), PLAIN).expect("the file can be written");
    files.files.finish_everything();
    files.shell.context.run_until_parked();
    if shows_all_files {
        // The folder of the project is followed, which has a thread of the system.
        expect_other_threads(&files.shell.context);
        files.shell.run("solution-explorer.expand-node", &[("node", &files.key(LIBRARY))]);
        files.shell.run(SELECT_NODE, &[("node", &files.key(LIBRARY))]);
        files.shell.run(SHOW_ALL_FILES, &[]);
    }
    files
}

/// Runs the command `id` on the nodes of `places`, after these are selected.
fn run_on(files: &FileShell, id: &'static str, places: &[&str]) -> CommandOutcome {
    let keys: Vec<String> = places.iter().map(|place| files.key(place)).collect();
    files.shell.run(SELECT_NODES, &[("nodes", &keys.join(";"))]);
    files.shell.run(id, &[])
}

/// Returns `name` of the last operation in the state.
fn last(files: &FileShell, name: &str) -> Value {
    files.operations().last().and_then(|operation| operation.get(name)).cloned().unwrap_or_default()
}

/// Returns whether the row whose text is `text` is outside its project, or `null` when there is no such row.
pub(crate) fn is_excluded(files: &FileShell, text: &str) -> Value {
    files.shell.row(text).and_then(|row| row.get("isExcluded").cloned()).unwrap_or_default()
}

/// Returns the context menu of what is selected, one row on each line.
fn menu(files: &FileShell) -> Vec<String> {
    files.shell.state().get("contextMenu").map_or_default(lines_of)
}

/// Covers FILEOP-213, FILEOP-220, FILEOP-221 and FILEOP-222: the file stays on the disk and its row selected, the project file gets one entry, and including
/// the file again leaves the project file as it was.
#[test]
fn exclude_when_all_files_are_shown_should_keep_the_row_until_it_is_included_again() {
    // Arrange
    let files = shell_with_order(true);

    // Act
    let excluded = run_on(&files, EXCLUDE, &[CUSTOMER]);
    let while_out = (files.text(LIBRARY_FILE).unwrap_or_default(), is_excluded(&files, "Customer.cs"), files.shell.selected());
    let kinds_out = [last(&files, "kind"), last(&files, "target"), last(&files, "result")];
    let included = files.shell.run(INCLUDE, &[]);

    // Assert
    assert!(matches!((&excluded, &included), (CommandOutcome::Started { .. }, CommandOutcome::Started { .. })), "{excluded:?}, {included:?}");
    let (text, was_excluded, selected) = while_out;
    assert_eq!(text.matches("<Compile Remove=\"Models\\Customer.cs\" />").count(), 1, "{text}");
    assert_eq!((was_excluded, selected.as_deref()), (json!(true), Some("Customer.cs")));
    assert_eq!(kinds_out, [json!("exclude-from-project"), json!(CUSTOMER), json!("succeeded")]);
    assert_eq!([last(&files, "kind"), last(&files, "result")], [json!("include-in-project"), json!("succeeded")]);
    assert_eq!((files.text(LIBRARY_FILE).as_deref(), is_excluded(&files, "Customer.cs")), (Some(PLAIN), json!(false)));
    assert!(files.path_exists(CUSTOMER));
    assert_eq!(question(&files), Value::Null, "nobody is asked");
}

/// Covers FILEOP-222: without Show All Files the row goes, and the next one is selected.
#[test]
fn exclude_when_all_files_are_not_shown_should_select_the_next_row() {
    // Arrange
    let files = shell_with_order(false);

    // Act
    run_on(&files, EXCLUDE, &[CUSTOMER]);

    // Assert
    assert_eq!((files.shell.row("Customer.cs"), files.shell.selected().as_deref()), (None, Some("Order.cs")));
    assert!(files.path_exists(CUSTOMER));
}

/// Covers FILEOP-220 and FILEOP-213: several files and a folder of one project are one operation, whose entries stand in the project file together.
#[test]
fn exclude_when_several_rows_are_selected_should_write_all_entries() {
    // Arrange
    let files = shell_with_order(true);

    // Act
    run_on(&files, EXCLUDE, &[CUSTOMER, ORDER, "Sample.Library/Services"]);

    // Assert
    let text = files.text(LIBRARY_FILE).unwrap_or_default();
    for entry in ["Compile Remove=\"Models\\Customer.cs\"", "Compile Remove=\"Models\\Order.cs\"", "None Remove=\"Services\\**\""] {
        assert_eq!(text.matches(entry).count(), 1, "{entry}: {text}");
    }
    assert_eq!([last(&files, "done"), last(&files, "total"), last(&files, "result")], [json!(3), json!(3), json!("succeeded")]);
    assert_eq!(files.results().len(), 1);
    assert_eq!([is_excluded(&files, "Customer.cs"), is_excluded(&files, "Services")], [json!(true), json!(true)]);
}

/// Covers FILEOP-096: a project that names each file loses the entry.
#[test]
fn exclude_when_the_project_lists_its_files_should_take_the_entry_away() {
    // Arrange
    let files = shell_with_order(false);

    // Act
    run_on(&files, EXCLUDE, &["Sample.Listing/Program.cs"]);

    // Assert
    let text = files.text(LISTING_FILE).unwrap_or_default();
    assert!(!text.contains("Program.cs"), "{text}");
    assert_eq!((last(&files, "result"), files.path_exists("Sample.Listing/Program.cs")), (json!("succeeded"), true));
}

/// Covers FILEOP-096: what is out cannot be taken out, what is in cannot be brought in, and a project is neither.
#[test]
fn commands_when_they_do_not_fit_the_row_should_be_refused_and_disabled() {
    // Arrange
    let files = shell_with_order(true);
    let cases = [(EXCLUDE, "Sample.Library/bin"), (INCLUDE, CUSTOMER), (EXCLUDE, LIBRARY), (INCLUDE, LIBRARY)];

    for (id, place) in cases {
        // Act
        let outcome = run_on(&files, id, &[place]);

        // Assert
        assert!(matches!(outcome, CommandOutcome::Failed { .. }), "case: {id} on {place}: {outcome:?}");
        assert!(!files.shell.context.read(|app| CommandDispatcher::is_enabled(app, CommandId::new(id))), "case: {id} on {place}");
    }
    assert_eq!((files.text(LIBRARY_FILE).as_deref(), files.results().len()), (Some(PLAIN), 0));
}

/// Covers FILEOP-096: unsaved edits of the project file are asked about, and Cancel leaves the disk as it is.
#[test]
fn exclude_when_the_project_file_has_unsaved_edits_should_ask_first() {
    for (reply, is_written) in [("save", true), ("cancel", false)] {
        // Arrange
        let shell = ReferenceShell::new(0, &[]).expect("the shell can be set up");
        let path = shell.path("Sample.Listing");
        shell.run("file.open-file", &[("path", &path)]);
        shell.files.shell.edit(&path, "<Project><!-- edited --><ItemGroup><Compile Include=\"Program.cs\" /></ItemGroup></Project>\n");

        // Act
        shell.run(EXCLUDE, &[("node", &shell.files.key("Sample.Listing/Program.cs"))]);
        let asked = question(&shell.files).to_string();
        answer(&shell.files, reply);

        // Assert
        assert!(asked.contains("Sample.Listing.csproj has unsaved edits"), "{asked}");
        let text = shell.files.text(LISTING_FILE).unwrap_or_default();
        assert_eq!((text.contains("<!-- edited -->"), text.contains("Program.cs")), (is_written, !is_written), "answer: {reply}: {text}");
        assert_eq!(shell.files.results(), [if is_written { "succeeded" } else { "stopped" }], "answer: {reply}");
    }
}

/// Covers FILEOP-210: an agent needs the permission Rename and Move Files.
#[test]
fn exclude_when_an_agent_asks_should_need_the_permission() {
    // Arrange
    let shell = ReferenceShell::new(0, &[]).expect("the shell can be set up");
    let before = shell.files.text(LISTING_FILE);
    let key = shell.files.key("Sample.Listing/Program.cs");

    // Act
    let refused = shell.run_as_an_agent_with(&[], EXCLUDE, &[("node", &key)]);
    let after_refusal = shell.files.text(LISTING_FILE);
    let allowed = shell.run_as_an_agent_with(&[RENAME_AND_MOVE_FILES.name], EXCLUDE, &[("node", &key)]);

    // Assert
    assert!(failed_message(&refused).contains("is off"), "{refused:?}");
    assert_eq!(after_refusal, before);
    assert!(matches!(allowed, CommandOutcome::Started { .. }), "{allowed:?}");
    assert!(shell.files.text(LISTING_FILE).is_some_and(|text| !text.contains("Program.cs")));
}

/// Covers SECTX-041 and SECTX-046: what is not in the project has Include In Project in the place of Exclude From Project, and rows of both kinds have neither.
#[test]
fn state_when_rows_are_not_in_the_project_should_offer_to_include_them() {
    // Arrange
    let files = shell_with_order(true);
    run_on(&files, EXCLUDE, &[CUSTOMER]);
    fs::create_dir_all(files.files.path("Sample.Library/obj")).expect("the folder can be made");
    let cases: [(&[&str], [bool; 2]); 5] = [
        (&[CUSTOMER], [false, true]),
        (&["Sample.Library/bin"], [false, true]),
        (&[ORDER], [true, false]),
        (&[CUSTOMER, "Sample.Library/bin"], [false, true]),
        (&[CUSTOMER, ORDER], [false, false]),
    ];

    for (places, expected) in cases {
        // Act
        let keys: Vec<String> = places.iter().map(|place| files.key(place)).collect();
        files.shell.run(SELECT_NODES, &[("nodes", &keys.join(";"))]);

        // Assert
        let lines = menu(&files);
        let has = ["Exclude From Project [works]", "Include In Project [works]"].map(|row| lines.iter().any(|line| line == row));
        assert_eq!(has, expected, "case: {places:?}: {lines:?}");
        assert!(lines.iter().any(|line| line.starts_with("Delete (Del) [works]")), "case: {places:?}: {lines:?}");
    }
}

/// Covers SECTX-041: renaming and deleting what is not in the project leaves the project file alone, and the rows follow.
#[test]
fn rename_and_delete_when_a_file_is_not_in_the_project_should_not_write_the_project_file() {
    // Arrange
    let desk = Desk::new(shell_with_order(true));
    let files = &desk.files;
    fs::write(files.files.path("Sample.Library/bin/notes.log"), "").expect("the file can be written");
    files.shell.run_on("solution-explorer.expand-node", "bin");

    // Act
    files.shell.run("solution-explorer.rename", &[("node", &files.key("Sample.Library/bin/notes.log")), ("name", "words.log")]);
    let renamed = (files.path_exists("Sample.Library/bin/words.log"), is_excluded(files, "words.log"), files.shell.row("notes.log"));
    files.shell.run("solution-explorer.delete", &[("node", &files.key("Sample.Library/bin/words.log"))]);
    answer(files, "delete");

    // Assert
    assert_eq!(renamed, (true, json!(true), None));
    assert_eq!((files.path_exists("Sample.Library/bin/words.log"), files.shell.row("words.log")), (false, None));
    assert_eq!(files.text(LIBRARY_FILE).as_deref(), Some(PLAIN));
    assert_eq!(files.results(), ["succeeded", "succeeded"]);
}

/// Covers SECTX-041: a file that is pasted into a folder that is not in the project is there without an entry in the project file.
#[test]
fn paste_when_the_folder_is_not_in_the_project_should_not_write_the_project_file() {
    // Arrange
    let desk = Desk::new(shell_with_order(true));
    let files = &desk.files;
    files.shell.run_on("solution-explorer.expand-node", "bin");
    files.shell.run("solution-explorer.copy", &[("node", &files.key(ORDER))]);
    desk.wait_a_moment();

    // Act
    files.shell.run("solution-explorer.paste", &[("node", &files.key("Sample.Library/bin"))]);
    desk.wait_a_moment();

    // Assert
    assert_eq!((desk.last("kind"), desk.last("result")), (json!("paste"), json!("succeeded")), "{}", files.shell.status());
    assert!(files.path_exists("Sample.Library/bin/Order.cs") && files.path_exists(ORDER));
    assert_eq!(files.text(LIBRARY_FILE).as_deref(), Some(PLAIN));
}

/// Covers FILEOP-223: a file that is out stays so under another name and in another folder, by the entry of its own, and the row says it at once.
#[test]
fn rename_and_move_when_a_file_was_excluded_should_keep_it_out() {
    // Arrange
    let desk = Desk::new(shell_with_order(true));
    let files = &desk.files;
    run_on(files, EXCLUDE, &[CUSTOMER]);

    // Act
    files.shell.run("solution-explorer.rename", &[("node", &files.key(CUSTOMER)), ("name", "Client.cs")]);
    desk.wait_a_moment();
    let renamed = (files.text(LIBRARY_FILE).unwrap_or_default(), is_excluded(files, "Client.cs"));
    let target = files.key("Sample.Library/Services");
    files.shell.run("solution-explorer.move-to", &[("nodes", &files.key("Sample.Library/Models/Client.cs")), ("target", &target)]);
    desk.wait_a_moment();
    files.shell.run("solution-explorer.expand-node", &[("node", &target)]);

    // Assert
    let (text, was_excluded) = renamed;
    assert!(text.contains("<Compile Remove=\"Models\\Client.cs\" />") && !text.contains("Customer.cs"), "{text}");
    assert_eq!(was_excluded, json!(true));
    let after = files.text(LIBRARY_FILE).unwrap_or_default();
    assert!(after.contains("<Compile Remove=\"Services\\Client.cs\" />") && !after.contains("Models\\Client.cs"), "{after}");
    assert_eq!((files.path_exists("Sample.Library/Services/Client.cs"), is_excluded(files, "Client.cs")), (true, json!(true)));
}

/// Covers FILEOP-223: a pasted copy of a file that is out is out too, and the folder of an excluded one keeps its files out under another name.
#[test]
fn paste_and_rename_when_items_were_excluded_should_keep_them_out() {
    // Arrange
    let desk = Desk::new(shell_with_order(true));
    let files = &desk.files;
    run_on(files, EXCLUDE, &[CUSTOMER, "Sample.Library/Services"]);

    // Act
    files.shell.run("solution-explorer.copy", &[("node", &files.key(CUSTOMER))]);
    desk.wait_a_moment();
    files.shell.run("solution-explorer.paste", &[("node", &files.key(LIBRARY))]);
    desk.wait_a_moment();
    files.shell.run("solution-explorer.rename", &[("node", &files.key("Sample.Library/Services")), ("name", "Work")]);
    desk.wait_a_moment();

    // Assert
    let text = files.text(LIBRARY_FILE).unwrap_or_default();
    for entry in ["<Compile Remove=\"Customer.cs\" />", "<Compile Remove=\"Models\\Customer.cs\" />", "<Compile Remove=\"Work\\**\" />"] {
        assert_eq!(text.matches(entry).count(), 1, "{entry}: {text}");
    }
    assert!(files.path_exists("Sample.Library/Customer.cs") && !text.contains("Services"), "{text}");
    assert_eq!([is_excluded(files, "Customer.cs"), is_excluded(files, "Work")], [json!(true), json!(true)]);
}

/// Covers FILEOP-222: the open document of a file stays open with its unsaved edits when the file is excluded, whether or not its row stays.
#[test]
fn exclude_when_the_file_is_open_should_keep_its_document() {
    for shows_all_files in [true, false] {
        // Arrange
        let files = shell_with_order(shows_all_files);
        let path = files.files.path(CUSTOMER).to_string_lossy().into_owned();
        files.shell.run("file.open-file", &[("path", &path)]);
        files.shell.edit(&path, "class Customer; // edited\n");
        let before = open_documents(&files);

        // Act
        run_on(&files, EXCLUDE, &[CUSTOMER]);

        // Assert
        assert_eq!(last(&files, "result"), json!("succeeded"), "all files: {shows_all_files}");
        assert_eq!(before, [("Customer.cs".to_owned(), true)], "all files: {shows_all_files}");
        assert_eq!(open_documents(&files), before, "all files: {shows_all_files}");
        assert_eq!(question(&files), Value::Null, "all files: {shows_all_files}");
    }
}

/// Returns the names of the open documents, each with whether it has unsaved edits.
fn open_documents(files: &FileShell) -> Vec<(String, bool)> {
    let documents = files.shell.context.read(|app| {
        let entries: Vec<DocumentEntry> = main_document_well(app)?.read(app).documents().into_iter().cloned().collect();
        let named = |entry: &DocumentEntry| (entry.path().file_name().unwrap_or_default().to_string_lossy().into_owned(), entry.is_dirty(app));
        Some(entries.iter().map(named).collect())
    });
    documents.unwrap_or_default()
}
