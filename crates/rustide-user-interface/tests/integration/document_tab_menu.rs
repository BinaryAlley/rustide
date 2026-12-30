//! Integration tests for the context menu of a document tab and its commands (DOCWELL-057 to DOCWELL-063).

use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::Arc,
};

use gpui::{Modifiers, MouseButton, MouseDownEvent, MouseUpEvent};
use parking_lot::Mutex;
use rustide_commands::{AgentAccess, CommandId, CommandOutcome, PermissionNeed};
use rustide_user_interface::{ANSWER_QUESTION, CommandDispatcher, FolderOpener, FolderProgram, FolderPrograms, RUN_PROGRAMS};
use serde_json::{Value, json};

use crate::{
    asked_questions::question_state,
    file_command_shell::{EXPLORER, FileCommandShell, entry_of},
    focus_after_closing::FocusShell,
    shell_outline::SEPARATOR,
    window_menu::row_text,
};

/// Closes every tab.
const CLOSE_ALL: &str = "window.close-all-tabs";

/// Closes the tabs of the documents.
const CLOSE_DOCUMENTS: &str = "window.close-document-tabs";

/// Closes every tab but one.
const CLOSE_OTHERS: &str = "window.close-other-tabs";

/// Closes every tab that is not pinned.
const CLOSE_ALL_BUT_PINNED: &str = "window.close-all-but-pinned";

/// Opens the file again whose tab was closed last.
const RESTORE: &str = "window.restore-closed-tab";

/// Shows the folder of a file.
const OPEN_FOLDER: &str = "window.open-containing-folder";

/// An opener that writes down the folders it is told to show.
#[derive(Debug, Default)]
struct ShownFolders(Mutex<Vec<(FolderProgram, PathBuf)>>);

impl FolderOpener for ShownFolders {
    fn open(&self, program: FolderProgram, folder: &Path) -> io::Result<()> {
        self.0.lock().push((program, folder.to_path_buf()));
        Ok(())
    }
}

/// Returns the rows of the menu of the active document's tab, as the state lists them.
fn menu(shell: &FileCommandShell) -> Value {
    shell.state("shell.documents").get("tabMenu").cloned().unwrap_or_default()
}

/// Returns the rows of that menu as a person sees them.
fn rows(shell: &FileCommandShell) -> Vec<String> {
    menu(shell).as_array().map_or_else(Vec::new, |rows| rows.iter().map(row_text).collect())
}

/// Returns the names of the open documents in tab order.
fn names(shell: &FileCommandShell) -> Vec<String> {
    shell.tabs().0.iter().filter_map(|path| path.file_name()).map(|name| name.to_string_lossy().into_owned()).collect()
}

/// Opens `names`, each in the first place, so that the last one is the first tab.
fn open_all(shell: &FileCommandShell, names: &[&str]) -> Vec<PathBuf> {
    names.iter().map(|name| shell.open(name)).collect()
}

/// Gives `answer` to the open question.
fn answer(shell: &FileCommandShell, answer: &str) -> CommandOutcome {
    let id = question_state(&shell.context).get("id").map(|id| id.as_str().map_or_else(|| id.to_string(), str::to_owned)).unwrap_or_default();
    shell.run(ANSWER_QUESTION.as_str(), &[("question", &id), ("answer", answer)])
}

/// Covers DOCWELL-057 and DOCWELL-063: the rows, their order and their marks for an ordinary tab, and that no document has no menu.
#[test]
fn tab_menu_when_a_file_is_active_should_have_the_rows_of_an_ordinary_tab() {
    // Arrange
    let shell = FileCommandShell::new().expect("the shell can be set up");
    let without_document = menu(&shell);
    open_all(&shell, &["first.txt", "second.txt"]);

    // Act
    let rows = rows(&shell);

    // Assert
    assert_eq!(without_document, Value::Null);
    let expected = [
        "Save second.txt",
        "Close",
        "Close All Tabs",
        "Close Document Tabs",
        "Close Other Tabs",
        "Restore Closed Tab (gray)",
        SEPARATOR,
        "Copy Full Path",
        "Open Containing Folder",
        SEPARATOR,
        "Float",
        "Float All",
        SEPARATOR,
        "Pin Tab",
        "Set Tab Color > (red)",
        SEPARATOR,
        "Git > (red)",
        SEPARATOR,
        "New Horizontal Document Group (red)",
        "New Vertical Document Group (red)",
        SEPARATOR,
        "Set Tab Layout > (red)",
        "Show Tabs in Multiple Rows",
        "[x] Toggle Multiple Rows with Mouse Wheel",
    ];
    assert_eq!(rows, expected);
    let shortcut = |command| entry_of(&menu(&shell), command).get("shortcut").cloned();
    assert_eq!(
        [shortcut("file.save"), shortcut("window.close-document"), shortcut(RESTORE)],
        ["Ctrl+S", "Ctrl+F4", "Ctrl+K, Ctrl+Z"].map(|keys| Some(json!(keys)))
    );
}

/// Covers DOCWELL-057 and DOCWELL-058: a pinned tab can be unpinned, and Close All But Pinned is there while a tab is pinned.
#[test]
fn tab_menu_when_a_tab_is_pinned_should_offer_to_unpin_it_and_to_close_all_others() {
    // Arrange
    let shell = FileCommandShell::new().expect("the shell can be set up");
    let paths = open_all(&shell, &["first.txt", "second.txt"]);
    shell.run("window.pin-tab", &[("path", &paths[1].to_string_lossy())]);

    // Act
    let of_the_pinned = rows(&shell);
    shell.run("window.activate-document", &[("path", &paths[0].to_string_lossy())]);
    let of_the_other = rows(&shell);

    // Assert
    let has = |rows: &[String], label: &str| rows.iter().any(|row| row == label);
    assert!(has(&of_the_pinned, "Unpin Tab") && !has(&of_the_pinned, "Pin Tab"), "{of_the_pinned:?}");
    assert!(has(&of_the_other, "Pin Tab") && !has(&of_the_other, "Unpin Tab"), "{of_the_other:?}");
    assert!([of_the_pinned, of_the_other].iter().all(|rows| has(rows, "Close All But Pinned")));
}

/// Covers DOCWELL-058: a preview can be kept, a single tab has no others to close, and what has no file has no path and no folder.
#[test]
fn tab_menu_when_the_document_is_a_preview_or_has_no_file_should_say_what_applies() {
    // Arrange
    let shell = FileCommandShell::new().expect("the shell can be set up");
    let path = std::env::temp_dir().join("looked-at.txt");

    // Act
    shell.run("file.open-file", &[("path", &path.to_string_lossy()), ("preview", "true")]);
    let of_the_preview = rows(&shell);
    shell.open_new("Untitled");
    let of_the_new_one = rows(&shell);

    // Assert
    let has = |rows: &[String], label: &str| rows.iter().any(|row| row == label);
    let keep = of_the_preview.iter().position(|row| row == "Keep Tab Open").expect("a preview can be kept");
    assert_eq!(of_the_preview.get(keep + 1).map(String::as_str), Some("Pin Tab"));
    assert!(has(&of_the_preview, "Close Other Tabs (gray)"), "{of_the_preview:?}");
    assert!(!has(&of_the_new_one, "Keep Tab Open"), "{of_the_new_one:?}");
    assert!(["Save Untitled", "Copy Full Path (gray)", "Open Containing Folder (gray)"].iter().all(|label| has(&of_the_new_one, label)), "{of_the_new_one:?}");
}

/// Covers DOCWELL-057 with DOCWELL-070: the menu of a document that floats has the same rows, and there is nothing left to float with Float All.
#[test]
fn tab_menu_when_the_only_document_floats_should_dim_float_all() {
    // Arrange
    let shell = FileCommandShell::new().expect("the shell can be set up");
    open_all(&shell, &["first.txt"]);
    let before = rows(&shell);

    // Act
    let outcome = shell.run("window.float-document", &[]);

    // Assert
    let has = |rows: &[String], label: &str| rows.iter().any(|row| row == label);
    let after = rows(&shell);
    assert_eq!(outcome, CommandOutcome::Completed);
    assert!(has(&before, "Float") && has(&before, "Float All"), "{before:?}");
    assert!(has(&after, "Float") && has(&after, "Float All (gray)"), "{after:?}");
}

/// Covers DOCWELL-057: a right click makes the tab's document the active one and opens the menu, and a row acts on that document.
#[test]
fn simulate_event_when_a_tab_is_clicked_with_the_right_button_should_open_the_menu_of_that_tab() {
    // Arrange
    let mut focus_shell = FocusShell::new().expect("the shell can be set up");
    let paths = open_all(&focus_shell.shell, &["first.txt", "second.txt"]);
    focus_shell.window.run_until_parked();
    let position = focus_shell.window.debug_bounds("document-tab-first.txt").expect("the tab is drawn").center();

    // Act
    let button = MouseButton::Right;
    focus_shell.window.simulate_event(MouseDownEvent { button, position, modifiers: Modifiers::none(), click_count: 1, first_mouse: false });
    focus_shell.window.simulate_event(MouseUpEvent { button, position, modifiers: Modifiers::none(), click_count: 1 });
    focus_shell.window.run_until_parked();
    let active = focus_shell.shell.tabs().1;
    focus_shell.click("menu-0-row-1");

    // Assert
    assert_eq!(active.as_ref(), paths.first(), "the tab that was clicked is the active one");
    assert_eq!(names(&focus_shell.shell), ["second.txt"], "Close closes the document of the tab that was clicked");
    assert!(focus_shell.window.debug_bounds("menu-0-row-1").is_none(), "the menu is closed");
}

/// Covers DOCWELL-059: which tabs each of the commands closes, and that it is disabled when it would close none.
#[test]
fn run_when_several_tabs_are_closed_should_close_those_that_the_command_is_about() {
    let cases: [(&str, &[&str]); 4] =
        [(CLOSE_ALL, &[]), (CLOSE_DOCUMENTS, &["Window"]), (CLOSE_OTHERS, &["first.txt"]), (CLOSE_ALL_BUT_PINNED, &["pinned.txt"])];
    for (command, left) in cases {
        // Arrange
        let shell = FileCommandShell::new().expect("the shell can be set up");
        let is_enabled_at_first = shell.is_enabled(command);
        let paths = open_all(&shell, &["pinned.txt", "first.txt"]);
        shell.run("window.pin-tab", &[("path", &paths[0].to_string_lossy())]);
        shell.open_window_document("Window");

        // Act
        let kept = paths[1].to_string_lossy();
        let outcome = if command == CLOSE_OTHERS { shell.run(command, &[("path", &kept)]) } else { shell.run(command, &[]) };

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed, "{command}");
        assert_eq!(names(&shell), left, "{command}");
        assert_eq!((is_enabled_at_first, shell.is_enabled(command)), (false, false), "{command}");
    }
}

/// Covers DOCWELL-059: one question names everything unsaved before anything closes, Cancel leaves every tab, and the other answers close all.
#[test]
fn run_when_tabs_with_unsaved_changes_are_closed_should_ask_once_about_all_of_them() {
    for (given, are_open, saves) in [("cancel", true, 0), ("dont-save", false, 0), ("save", false, 1)] {
        // Arrange
        let shell = FileCommandShell::new().expect("the shell can be set up");
        let paths = open_all(&shell, &["first.txt", "second.txt", "clean.txt"]);
        for path in &paths[..2] {
            shell.change(path);
        }

        // Act
        shell.run(CLOSE_ALL, &[]);
        let (question, open_meanwhile) = (question_state(&shell.context), names(&shell).len());
        answer(&shell, given);

        // Assert
        assert_eq!((question.get("kind"), open_meanwhile), (Some(&json!("documents.save-changes")), 3), "{given}: {question}");
        let text = question.to_string();
        assert!(text.contains("first.txt") && text.contains("second.txt") && !text.contains("clean.txt"), "{given}: {question}");
        assert_eq!(names(&shell).len(), if are_open { 3 } else { 0 }, "{given}");
        assert_eq!(shell.changes_and_saves(&paths[0]).map(|(_, count)| count), Some(saves), "{given}");
    }
}

/// Covers DOCWELL-059: a save that fails leaves every tab open.
#[test]
fn run_when_one_of_several_tabs_cannot_be_saved_should_leave_all_of_them_open() {
    // Arrange
    let shell = FileCommandShell::new().expect("the shell can be set up");
    let paths = open_all(&shell, &["first.txt", "second.txt"]);
    shell.change(&paths[0]);
    shell.fail_saving(&paths[0], "the disk is full");

    // Act
    shell.run(CLOSE_ALL, &[]);
    answer(&shell, "save");

    // Assert
    assert_eq!(names(&shell), ["second.txt", "first.txt"]);
    assert!(shell.status().contains("the disk is full"), "{}", shell.status());
}

/// Covers DOCWELL-060: the file closed last comes back first, of those closed together the one used last, and one that is open again is passed over.
#[test]
fn run_when_closed_tabs_are_restored_should_go_back_from_the_last_one() {
    // Arrange
    let shell = FileCommandShell::new().expect("the shell can be set up");
    let paths = open_all(&shell, &["first.txt", "second.txt", "third.txt"]);
    let is_enabled_at_first = shell.is_enabled(RESTORE);
    shell.run("window.close-document", &[("path", &paths[0].to_string_lossy())]);
    shell.run(CLOSE_ALL, &[]);
    shell.open("third.txt");

    // Act
    let restored: Vec<Option<PathBuf>> = (0..2)
        .map(|_| {
            shell.run(RESTORE, &[]);
            shell.tabs().1
        })
        .collect();

    // Assert
    assert_eq!(restored, [Some(paths[1].clone()), Some(paths[0].clone())]);
    assert_eq!((is_enabled_at_first, shell.is_enabled(RESTORE)), (false, false), "there is nothing to restore before and after");
}

/// Covers DOCWELL-060: what closes with its solution, and what shows no file, does not come back.
#[test]
fn run_when_tabs_closed_with_the_solution_should_have_nothing_to_restore() {
    // Arrange
    let mut shell = FileCommandShell::new().expect("the shell can be set up");
    shell.open_solution().expect("the solution opens");
    shell.open("first.txt");
    shell.open_window_document("Window");

    // Act
    shell.run("file.close-solution", &[]);
    shell.run(CLOSE_ALL, &[]);

    // Assert
    assert_eq!(names(&shell), Vec::<String>::new());
    assert!(!shell.is_enabled(RESTORE));
}

/// Covers DOCWELL-061: the path of the file goes on the clipboard, of the document that is named or of the active one, and the status bar says so.
#[test]
fn run_when_the_path_is_copied_should_put_it_on_the_clipboard() {
    // Arrange
    let shell = FileCommandShell::new().expect("the shell can be set up");
    let paths = open_all(&shell, &["first.txt", "second.txt"]);
    let first = paths[0].to_string_lossy().into_owned();
    let copied = |shell: &FileCommandShell| shell.context.read_from_clipboard().and_then(|item| item.text());

    // Act
    shell.run("window.copy-full-path", &[]);
    let of_the_active = copied(&shell);
    shell.run("window.copy-full-path", &[("path", &first)]);

    // Assert
    assert_eq!(of_the_active, Some(paths[1].to_string_lossy().into_owned()));
    assert_eq!(copied(&shell), Some(first.clone()));
    assert!(shell.status().contains(&first), "{}", shell.status());
}

/// Covers DOCWELL-061: the folder of the file is shown, a folder that is gone is named in the status bar, and an agent needs Run Programs.
#[test]
fn run_when_the_containing_folder_is_opened_should_show_the_folder_of_the_file() {
    // Arrange
    let shell = FileCommandShell::new().expect("the shell can be set up");
    let shown = Arc::new(ShownFolders::default());
    let used = Arc::<ShownFolders>::clone(&shown);
    shell.context.update(|app| FolderPrograms::use_opener(app, used));
    let root = tempfile::tempdir().expect("a temporary folder can be created");
    let folder = root.path().join("notes");
    fs::create_dir(&folder).expect("the folder can be created");
    let path = folder.join("first.txt").to_string_lossy().into_owned();
    shell.run("file.open-file", &[("path", &path)]);

    // Act
    let outcome = shell.run(OPEN_FOLDER, &[]);
    fs::remove_dir(&folder).expect("the folder can be removed");
    shell.run(OPEN_FOLDER, &[("path", &path)]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(*shown.0.lock(), [(FolderProgram::FileManager, folder)]);
    assert!(shell.status().contains("cannot be opened"), "{}", shell.status());
    let access = shell.context.read(|app| CommandDispatcher::command(app, CommandId::new(OPEN_FOLDER))).map(|command| command.agent_access);
    assert_eq!(access, Some(AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&RUN_PROGRAMS)])));
}

/// Covers DOCWELL-061 and AGENTS.md rule 30: a document that is no file has neither a path nor a folder, and where nothing can start programs it says so.
#[test]
fn run_when_there_is_no_path_or_no_opener_should_say_why_nothing_happened() {
    // Arrange
    let shell = FileCommandShell::new().expect("the shell can be set up");
    shell.open("first.txt");
    let without_opener = shell.run(OPEN_FOLDER, &[]);
    let identifier = shell.open_new("Untitled").to_string_lossy().into_owned();

    for command in ["window.copy-full-path", OPEN_FOLDER] {
        // Act
        let outcome = shell.run(command, &[("path", &identifier)]);

        // Assert
        assert!(matches!(outcome, CommandOutcome::Failed { .. }), "{command}: {outcome:?}");
    }
    assert!(matches!(without_opener, CommandOutcome::Failed { .. }), "{without_opener:?}");
}

/// Covers DOCWELL-062: each of the two rows switches its setting, and Set Tab Layout changes the same one.
#[test]
fn run_when_the_rows_about_the_layout_are_chosen_should_switch_their_settings() {
    // Arrange
    let shell = FileCommandShell::new().expect("the shell can be set up");
    shell.open("first.txt");
    let marks = |shell: &FileCommandShell| {
        let menu = menu(shell);
        ["window.show-tabs-in-multiple-rows", "window.toggle-multiple-rows-with-mouse-wheel"]
            .map(|command| entry_of(&menu, command).get("isChecked").and_then(Value::as_bool))
    };
    let at_first = marks(&shell);

    // Act
    shell.run("window.show-tabs-in-multiple-rows", &[]);
    shell.run("window.toggle-multiple-rows-with-mouse-wheel", &[]);
    let (switched, layout) = (marks(&shell), shell.state("shell.documents").get("tabLayout").cloned());
    shell.run("window.set-tab-layout", &[("layout", "single-row")]);

    // Assert
    assert_eq!(at_first, [Some(false), Some(true)]);
    assert_eq!((switched, layout), ([Some(true), Some(false)], Some(json!("multiple-rows"))));
    assert_eq!(marks(&shell), [Some(false), Some(false)]);
}

/// Covers DOCWELL-063: Save with a path saves that document, whatever is active or selected, and says when no document has the path.
#[test]
fn save_when_a_path_is_given_should_save_that_document() {
    // Arrange
    let shell = FileCommandShell::new().expect("the shell can be set up");
    let paths = open_all(&shell, &["first.txt", "second.txt"]);
    for path in &paths {
        shell.change(path);
    }

    // Act
    shell.run("file.save", &[("path", &paths[0].to_string_lossy())]);
    let unknown = shell.run("file.save", &[("path", &std::env::temp_dir().join("not-open.txt").to_string_lossy())]);

    // Assert
    assert_eq!(paths.iter().map(|path| shell.changes_and_saves(path)).collect::<Vec<_>>(), [Some((false, 1)), Some((true, 0))]);
    assert!(matches!(unknown, CommandOutcome::Failed { .. }), "{unknown:?}");
}

/// Covers DOCWELL-057: the rows for document groups are not built, and their commands say so.
#[test]
fn run_when_a_row_for_document_groups_is_chosen_should_say_that_it_is_not_built() {
    // Arrange
    let shell = FileCommandShell::new().expect("the shell can be set up");
    shell.show(EXPLORER);

    for id in ["window.new-horizontal-document-group", "window.new-vertical-document-group"] {
        // Act
        let outcome = shell.run(id, &[]);

        // Assert
        assert!(matches!(outcome, CommandOutcome::NotImplemented { .. }), "{id}: {outcome:?}");
    }
}
