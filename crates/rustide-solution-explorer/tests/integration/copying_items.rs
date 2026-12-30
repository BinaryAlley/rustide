//! Integration tests for Copy and Cut (specs/solution-explorer/file-operations.md, FILEOP-007, FILEOP-120, FILEOP-121, FILEOP-210, FILEOP-212 to FILEOP-214
//! and FILEOP-217). The files are in the temporary folder of the test, and the clipboard is one that only the test knows.

use std::{
    fs, io,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

use rustide_commands::{CommandId, CommandOutcome};
use rustide_platform::{ClipboardMark, CopiedFiles};
use rustide_user_interface::{CommandDispatcher, EditTarget, FileClipboard, FileClipboardInUse, LocalFileClipboard};
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::{
    file_shell::FileShell,
    reference_shell::{ReferenceShell, failed_message},
    removing_links::{project_text, shell_with_links},
    selecting_several::SELECT_NODE,
};

/// The command that copies.
const COPY: &str = "solution-explorer.copy";

/// The command that cuts.
const CUT: &str = "solution-explorer.cut";

/// The command that takes Cut back.
const CANCEL_CUT: &str = "solution-explorer.cancel-cut";

/// The command that expands a node.
const EXPAND_NODE: &str = "solution-explorer.expand-node";

/// The file that most of these tests copy.
const CUSTOMER: &str = "Sample.Library/Models/Customer.cs";

/// The folder that it is in.
const MODELS: &str = "Sample.Library/Models";

/// The project that it is in.
const LIBRARY: &str = "Sample.Library";

/// In how many steps [`Desk::wait_a_moment`] lets time go by, since one pause begins only after the other. Together they are longer than Rustide needs to see
/// that something else is on the clipboard.
const STEPS: usize = 40;

/// How long each step is.
const STEP: Duration = Duration::from_millis(25);

/// The solution on the disk with a clipboard of its own.
struct Desk {
    /// The shell with the files.
    files: FileShell,
    /// The clipboard.
    clipboard: Arc<LocalFileClipboard>,
}

impl Desk {
    /// Gives `files` a clipboard of their own.
    fn new(files: FileShell) -> Self {
        let clipboard = Arc::new(LocalFileClipboard::default());
        let handed_in = Arc::clone(&clipboard);
        files.shell.context.update(|app| FileClipboardInUse::set(app, handed_in));
        Self { files, clipboard }
    }

    /// Runs the command `id` on the nodes of `places`.
    fn run_on(&self, id: &'static str, places: &[&str]) -> CommandOutcome {
        let keys: Vec<String> = places.iter().map(|place| self.files.key(place)).collect();
        self.files.shell.run(id, &[("nodes", &keys.join(";"))])
    }

    /// Runs the command `id`, which takes one node, on that of `place`.
    fn run_on_node(&self, id: &'static str, place: &str) -> CommandOutcome {
        self.files.shell.run(id, &[("node", &self.files.key(place))])
    }

    /// Returns the paths of the files on the clipboard, and whether they were cut.
    fn copied(&self) -> Option<(Vec<PathBuf>, bool)> {
        self.clipboard.files().ok().flatten().map(|files| (files.paths, files.is_cut))
    }

    /// Lets so much time go by that Rustide has looked at the clipboard.
    fn wait_a_moment(&self) {
        for _ in 0..STEPS {
            self.files.shell.context.executor().advance_clock(STEP);
            self.files.shell.context.run_until_parked();
        }
    }

    /// Returns the texts of the rows that are cut.
    fn cut_rows(&self) -> Vec<String> {
        let state = self.files.shell.state();
        let rows = state.get("rows").and_then(Value::as_array).cloned().unwrap_or_default();
        rows.iter().filter(|row| row.get("isCut") == Some(&json!(true))).filter_map(|row| row.get("text")?.as_str().map(str::to_owned)).collect()
    }
}

/// Returns `name` of the last operation in the state.
fn last(files: &FileShell, name: &str) -> Value {
    files.operations().last().and_then(|operation| operation.get(name)).cloned().unwrap_or_default()
}

/// Returns the desk with the solution of three projects, with the folder of [`CUSTOMER`] expanded.
///
/// # Errors
///
/// Returns why the shell could not be set up.
fn desk() -> Result<Desk, String> {
    let desk = Desk::new(FileShell::new()?);
    desk.run_on_node(EXPAND_NODE, LIBRARY);
    desk.run_on_node(EXPAND_NODE, MODELS);
    Ok(desk)
}

/// Covers FILEOP-120 and FILEOP-213: the files are on the clipboard, to be copied or moved, nothing changes on the disk, and the state tells of it.
#[test]
fn copy_and_cut_when_a_file_is_named_should_put_it_on_the_clipboard_and_leave_the_disk() {
    for (command, is_cut, kind) in [(COPY, false, "copy"), (CUT, true, "cut")] {
        // Arrange
        let desk = desk().expect("the shell can be set up");
        let before = desk.files.everything_on_disk();

        // Act
        let outcome = desk.run_on(command, &[CUSTOMER]);

        // Assert
        assert!(matches!(outcome, CommandOutcome::Started { .. }), "{command}: {outcome:?}");
        assert_eq!(desk.copied(), Some((vec![desk.files.files.path(CUSTOMER)], is_cut)), "{command}");
        assert_eq!(desk.files.everything_on_disk(), before, "{command}");
        let told = ["kind", "target", "done", "total", "result"].map(|name| last(&desk.files, name));
        assert_eq!(told, [json!(kind), json!("Customer.cs"), json!(1), json!(1), json!("succeeded")], "{command}");
        let expected = if is_cut { vec!["Customer.cs".to_owned()] } else { Vec::new() };
        assert_eq!(desk.cut_rows(), expected, "{command}");
    }
}

/// Covers FILEOP-120 and FILEOP-124: what is in a folder goes with it, so that nobody pastes it twice.
#[test]
fn copy_when_a_folder_and_a_file_in_it_are_named_should_put_only_the_folder_on_the_clipboard() {
    // Arrange
    let desk = desk().expect("the shell can be set up");

    // Act
    desk.run_on(CUT, &[MODELS, CUSTOMER]);

    // Assert
    assert_eq!(desk.copied(), Some((vec![desk.files.files.path(MODELS)], true)));
    assert_eq!(desk.cut_rows(), ["Models", "Customer.cs"], "both rows were cut");
}

/// Covers FILEOP-121: the item is cut until something else is on the clipboard, whoever puts it there.
#[test]
fn cut_when_something_else_comes_onto_the_clipboard_should_end() {
    // Arrange
    let desk = desk().expect("the shell can be set up");
    desk.run_on(CUT, &[CUSTOMER]);
    desk.wait_a_moment();
    let after_a_moment = desk.cut_rows();
    let other = CopiedFiles { paths: vec![PathBuf::from("other")], is_cut: false };

    // Act
    desk.clipboard.put(&other).expect("it takes everything");
    desk.wait_a_moment();

    // Assert
    assert_eq!(after_a_moment, ["Customer.cs"]);
    assert_eq!(desk.cut_rows(), Vec::<String>::new());
    assert_eq!(desk.copied(), Some((other.paths, false)), "what the other program copied stays");
    assert!(matches!(desk.files.shell.run(CANCEL_CUT, &[]), CommandOutcome::Failed { .. }), "nothing is cut any more");
}

/// Covers FILEOP-121: copying another file ends the cut at once.
#[test]
fn copy_when_another_item_was_cut_should_end_the_cut() {
    // Arrange
    let desk = desk().expect("the shell can be set up");
    desk.run_on(CUT, &[CUSTOMER]);

    // Act
    desk.run_on(COPY, &[MODELS]);

    // Assert
    assert_eq!(desk.cut_rows(), Vec::<String>::new());
    assert_eq!(desk.copied(), Some((vec![desk.files.files.path(MODELS)], false)));
}

/// Covers FILEOP-006, FILEOP-120 and FILEOP-121: the keys work in the tree, and Esc takes the cut back and empties the clipboard.
#[test]
fn simulate_keystrokes_when_escape_follows_the_keys_of_cut_should_empty_the_clipboard() {
    // Arrange
    let mut desk = desk().expect("the shell can be set up");
    let mut window = desk.files.shell.open_window();
    desk.run_on_node(SELECT_NODE, CUSTOMER);
    window.simulate_keystrokes("ctrl-c");
    window.run_until_parked();
    let after_copy = desk.copied();
    window.simulate_keystrokes("ctrl-x");
    window.run_until_parked();
    let (after_cut, rows) = (desk.copied(), desk.cut_rows());

    // Act
    window.simulate_keystrokes("escape");
    window.run_until_parked();

    // Assert
    let path = desk.files.files.path(CUSTOMER);
    assert_eq!((after_copy, after_cut), (Some((vec![path.clone()], false)), Some((vec![path], true))));
    assert_eq!(rows, ["Customer.cs"]);
    assert_eq!((desk.copied(), desk.cut_rows()), (None, Vec::new()));
}

/// Covers FILEOP-121: Esc does not take away what another program has put on the clipboard since Rustide looked last.
#[test]
fn cancel_cut_when_something_else_is_on_the_clipboard_should_leave_it_there() {
    // Arrange
    let desk = desk().expect("the shell can be set up");
    desk.run_on(CUT, &[CUSTOMER]);
    let other = CopiedFiles { paths: vec![PathBuf::from("other")], is_cut: true };
    desk.clipboard.put(&other).expect("it takes everything");

    // Act
    let outcome = desk.files.shell.run(CANCEL_CUT, &[]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!((desk.copied(), desk.cut_rows()), (Some((other.paths, true)), Vec::new()));
}

/// Covers FILEOP-007: files and folders of projects can be cut and copied, and neither the solution, nor a project, nor what is below Dependencies.
#[test]
fn is_enabled_when_a_node_is_selected_should_go_by_its_kind() {
    // Arrange
    let desk = desk().expect("the shell can be set up");
    let project = desk.files.key(LIBRARY);
    let solution = desk.files.shell.state().pointer("/rows/0/key").and_then(Value::as_str).unwrap_or_default().to_owned();
    let cases = [(desk.files.key(CUSTOMER), true), (desk.files.key(MODELS), true), (project, false), (solution, false)];
    for (key, expected) in cases {
        // Act
        desk.files.shell.run(SELECT_NODE, &[("node", &key)]);

        // Assert
        let enabled = [CUT, COPY].map(|id| desk.files.shell.context.read(|app| CommandDispatcher::is_enabled(app, CommandId::new(id))));
        assert_eq!(enabled, [expected; 2], "{key}");
        let outcome = desk.files.shell.run(COPY, &[]);
        assert_eq!(matches!(outcome, CommandOutcome::Started { .. }), expected, "{key}: {outcome:?}");
    }
}

/// Covers FILEOP-180: a file that another program has deleted is not put on the clipboard, which keeps what it has.
#[test]
fn copy_when_one_of_the_files_is_gone_should_leave_the_clipboard_and_say_so() {
    // Arrange
    let desk = desk().expect("the shell can be set up");
    desk.run_on(COPY, &[MODELS]);
    let before = desk.copied();
    let keys = desk.files.key(CUSTOMER);
    fs::remove_file(desk.files.files.path(CUSTOMER)).expect("the file can be deleted");

    // Act
    desk.files.shell.run(COPY, &[("node", &keys)]);

    // Assert
    assert_eq!(desk.copied(), before);
    assert_eq!(last(&desk.files, "result"), json!("failed"));
    let failures = last(&desk.files, "failures").to_string();
    assert!(failures.contains("Nothing was copied, because Customer.cs cannot be found"), "{failures}");
}

/// A clipboard that another program has open for the first few attempts, or for good.
#[derive(Debug)]
struct BusyClipboard {
    /// The clipboard beneath.
    held: LocalFileClipboard,
    /// How many attempts still fail.
    refusals: AtomicUsize,
}

impl FileClipboard for BusyClipboard {
    fn put(&self, files: &CopiedFiles) -> io::Result<ClipboardMark> {
        let refuses = self.refusals.try_update(Ordering::SeqCst, Ordering::SeqCst, |left| left.checked_sub(1)).is_ok();
        if refuses { Err(io::Error::other("another program has it open")) } else { self.held.put(files) }
    }

    fn files(&self) -> io::Result<Option<CopiedFiles>> {
        self.held.files()
    }

    fn mark(&self) -> ClipboardMark {
        self.held.mark()
    }

    fn empty(&self, mark: ClipboardMark) -> io::Result<()> {
        self.held.empty(mark)
    }
}

/// Covers FILEOP-120 and FILEOP-180: a clipboard that is busy for a moment takes the files a little later, and nothing is shown as cut that is not on it.
#[test]
fn cut_when_the_clipboard_is_busy_should_try_again_and_then_say_why_it_failed() {
    for (refusals, result, cut_rows) in [(3, "succeeded", vec!["Customer.cs".to_owned()]), (1_000, "failed", Vec::new())] {
        // Arrange
        let desk = desk().expect("the shell can be set up");
        let clipboard = Arc::new(BusyClipboard { held: LocalFileClipboard::default(), refusals: AtomicUsize::new(refusals) });
        let handed_in = Arc::clone(&clipboard);
        desk.files.shell.context.update(|app| FileClipboardInUse::set(app, handed_in));

        // Act
        desk.run_on(CUT, &[CUSTOMER]);
        desk.wait_a_moment();

        // Assert
        assert_eq!(last(&desk.files, "result"), json!(result), "{refusals}");
        assert_eq!(desk.cut_rows(), cut_rows, "{refusals}");
        assert_eq!(clipboard.files().expect("it can be read").is_some(), !cut_rows.is_empty(), "{refusals}");
        let failures = last(&desk.files, "failures").to_string();
        assert_eq!(failures.contains("another program has it open"), cut_rows.is_empty(), "{failures}");
    }
}

/// Covers FILEOP-007, FILEOP-212 and FILEOP-217: a file of a solution folder can be copied, but not by an agent that may not use the folder it is in, which is
/// not told its name either.
#[test]
fn copy_when_the_file_is_outside_the_folders_of_an_agent_should_refuse_the_agent_alone() {
    // Arrange
    let elsewhere = TempDir::new().expect("a temporary folder can be created");
    let secret = elsewhere.path().join("Zanzibar.md");
    fs::write(&secret, "").expect("the file can be written");
    let elements = format!("<Folder Name=\"/docs/\"><File Path=\"{}\" /></Folder>", secret.to_string_lossy());
    let shell = ReferenceShell::with_solution(&elements).expect("the shell can be set up");
    let clipboard = Arc::new(LocalFileClipboard::default());
    let handed_in = Arc::clone(&clipboard);
    shell.files.shell.context.update(|app| FileClipboardInUse::set(app, handed_in));
    shell.files.shell.run_on(EXPAND_NODE, "docs");
    let key = shell.files.shell.key("Zanzibar.md");

    // Act
    let by_agent = shell.run_as_an_agent_with(&[], COPY, &[("node", &key)]);
    let after_agent = clipboard.files().expect("it can be read");
    let by_person = shell.run(COPY, &[("node", &key)]);

    // Assert
    assert!(!failed_message(&by_agent).is_empty() && !failed_message(&by_agent).contains("Zanzibar"), "{by_agent:?}");
    assert_eq!(after_agent, None);
    assert!(matches!(by_person, CommandOutcome::Started { .. }), "{by_person:?}");
    assert_eq!(clipboard.files().expect("it can be read").map(|files| files.is_cut), Some(false));
    let told = shell.state_for_an_agent("solution-explorer.file-operations").to_string();
    assert!(told.contains("an item outside the folders AI agents may use") && !told.contains("Zanzibar"), "{told}");
}

/// Covers FILEOP-120 and FILEOP-121: another program that pastes a cut link must not move the real file, so the clipboard says copied, while the row is cut.
/// A file that is cut together with a link goes there as a copy too.
#[test]
fn cut_when_an_item_is_only_a_link_should_put_it_on_the_clipboard_as_a_copy() {
    for names in [vec!["One.cs"], vec!["One.cs", "Program.cs"]] {
        // Arrange
        let desk = Desk::new(shell_with_links(&project_text(&["One.cs", "Two.cs"])));
        let keys: Vec<String> = names.iter().map(|name| desk.files.shell.key(name)).collect();

        // Act
        desk.files.shell.run(CUT, &[("nodes", &keys.join(";"))]);

        // Assert
        let (paths, is_cut) = desk.copied().expect("the files are on the clipboard");
        assert_eq!((paths.len(), is_cut), (names.len(), false), "{names:?}");
        let cut_rows = desk.cut_rows();
        assert!(cut_rows.len() == names.len() && names.iter().all(|name| cut_rows.iter().any(|row| row == name)), "{cut_rows:?}");
        assert_eq!((last(&desk.files, "kind"), last(&desk.files, "result")), (json!("cut"), json!("succeeded")), "{names:?}");
        desk.wait_a_moment();
        assert_eq!(desk.cut_rows(), cut_rows, "looking at the clipboard again does not end the cut");
    }
}

/// Covers FILEOP-120: a solution folder only links to its files.
#[test]
fn cut_when_the_file_is_in_a_solution_folder_should_put_it_on_the_clipboard_as_a_copy() {
    // Arrange
    let shell = ReferenceShell::with_solution("<Folder Name=\"/docs/\"><File Path=\"notes.md\" /></Folder>").expect("the shell can be set up");
    fs::write(shell.files.files.path("notes.md"), "").expect("the file can be written");
    let clipboard = Arc::new(LocalFileClipboard::default());
    let handed_in = Arc::clone(&clipboard);
    shell.files.shell.context.update(|app| FileClipboardInUse::set(app, handed_in));
    shell.files.shell.run_on(EXPAND_NODE, "docs");

    // Act
    let outcome = shell.run(CUT, &[("node", &shell.files.shell.key("notes.md"))]);

    // Assert
    assert!(matches!(outcome, CommandOutcome::Started { .. }), "{outcome:?}");
    assert_eq!(clipboard.files().expect("it can be read").map(|files| files.is_cut), Some(false));
}

/// Covers FILEOP-006 and FILEOP-008: Edit > Delete deletes a selected file and removes a selected link, as Del does.
#[test]
fn edit_delete_when_a_link_is_selected_should_remove_it() {
    // Arrange
    let mut files = shell_with_links(&project_text(&["One.cs", "Two.cs"]));
    let _window = files.shell.open_window();
    files.shell.run_on(SELECT_NODE, "One.cs");

    // Act
    let (is_enabled, outcome) = files.shell.context.update(|app| {
        let Some(EditTarget::ToolWindow(commands)) = EditTarget::current(app) else { return (false, Err("the tree is not in use".to_owned())) };
        (commands.is_enabled(CommandId::new("edit.delete"), app), commands.run(CommandId::new("edit.delete"), app))
    });
    files.shell.context.run_until_parked();

    // Assert
    assert_eq!((is_enabled, outcome), (true, Ok(())));
    assert_eq!((last(&files, "kind"), last(&files, "result")), (json!("remove-links"), json!("succeeded")));
    assert!(files.path_exists("shared/One.cs") && files.shell.row("One.cs").is_none());
}
