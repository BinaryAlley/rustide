//! Integration tests for the list of recent solutions: its menu, its command, its state and its setting (specs/shell/recent-solutions.md).

use std::{
    fs,
    path::{Path, PathBuf},
};

use gpui::Modifiers;
use rustide_commands::{AgentAccess, CommandId, CommandOutcome, PermissionNeed};
use rustide_user_interface::{CommandDispatcher, OPEN_SOLUTIONS, RecentSolutions, Setting, SettingsRegistry, exit_rustide};
use rustide_workspace::{RecentSolutionChange, RecentSolutionsFile};
use serde_json::{Value, json};

use crate::file_command_shell::FileCommandShell;

/// The command that opens one.
pub(crate) const OPEN_RECENT: &str = "file.open-recent-solution";

/// A shell that keeps its list in a folder of the test, beside folders with solutions.
pub(crate) struct RecentShell {
    /// The shell.
    pub(crate) shell: FileCommandShell,
    /// Where the list and the solutions are.
    pub(crate) folder: tempfile::TempDir,
}

impl RecentShell {
    /// Creates the shell with the list that `stored` gives, the one opened last at the end, and waits until it was read.
    ///
    /// # Errors
    ///
    /// Returns why that was not possible.
    pub(crate) fn new(stored: &[&str]) -> Result<Self, String> {
        let shell = FileCommandShell::new()?;
        let folder = tempfile::tempdir().map_err(|error| error.to_string())?;
        let this = Self { shell, folder };
        for name in stored {
            this.add(name)?;
        }
        this.start();
        Ok(this)
    }

    /// Returns the file with the list.
    fn file(&self) -> RecentSolutionsFile {
        RecentSolutionsFile::new(self.folder.path())
    }

    /// Returns the path of the solution in the folder `name`.
    pub(crate) fn path(&self, name: &str) -> PathBuf {
        self.folder.path().join(name).join("Sample.slnx")
    }

    /// Writes the solution in the folder `name` and puts it on the stored list, as another Rustide does.
    ///
    /// # Errors
    ///
    /// Returns why that was not possible.
    pub(crate) fn add(&self, name: &str) -> Result<(), String> {
        fs::create_dir_all(self.folder.path().join(name)).map_err(|error| error.to_string())?;
        fs::write(self.path(name), "<Solution />").map_err(|error| error.to_string())?;
        self.file().change(&RecentSolutionChange::Opened(self.path(name))).map(drop).map_err(|error| error.to_string())
    }

    /// Begins to keep the list, as the application does at its start.
    pub(crate) fn start(&self) {
        self.shell.context.update(|app| RecentSolutions::start(app, Some(self.folder.path().to_path_buf())));
        self.shell.context.run_until_parked();
    }

    /// Opens the solution in the folder `name`, which exists then, with File > Open.
    pub(crate) fn open(&self, name: &str) -> Result<(), String> {
        fs::create_dir_all(self.folder.path().join(name)).map_err(|error| error.to_string())?;
        self.shell.open_solution_in(&self.folder.path().join(name))
    }

    /// Returns the folders of the solutions in the state, the one opened last first.
    pub(crate) fn listed(&self) -> Vec<String> {
        let state = self.shell.state("shell.recentSolutions");
        let paths = state.as_array().into_iter().flatten().filter_map(|row| row.get("path")?.as_str().map(PathBuf::from));
        paths.filter_map(|path| Some(path.parent()?.file_name()?.to_string_lossy().into_owned())).collect()
    }

    /// Returns the rows of the submenu.
    pub(crate) fn rows(&self) -> Vec<Value> {
        let menu = self.shell.file_menu();
        let submenu = menu.as_array().into_iter().flatten().find(|row| row.get("label") == Some(&json!("Recent Projects and Solutions")));
        submenu.and_then(|row| row.get("rows")?.as_array().cloned()).unwrap_or_default()
    }

    /// Returns the path of the open solution.
    pub(crate) fn open_solution(&self) -> Option<PathBuf> {
        self.shell.context.read(|app| self.shell.solution.read(app).session().map(|session| session.solution().path().to_path_buf()))
    }

    /// Waits until the solution at `path` is open.
    fn wait_for(&self, path: &Path) {
        let (signal, opened) = async_channel::bounded::<()>(1);
        let expected = path.to_path_buf();
        let _subscription = self.shell.context.update(|app| {
            app.observe(&self.shell.solution, move |service, observer_app| {
                if service.read(observer_app).session().is_some_and(|session| session.solution().path() == expected) {
                    signal.close();
                }
            })
        });
        self.shell.context.executor().allow_parking();
        if self.open_solution().as_deref() != Some(path) {
            let _closed = self.shell.context.foreground_executor().block_test(opened.recv());
        }
        self.shell.context.run_until_parked();
    }
}

/// Covers RECENTSLN-001 and RECENTSLN-006.
#[test]
fn read_when_the_list_is_empty_should_show_one_disabled_row() {
    // Act
    let recent = RecentShell::new(&[]).expect("the shell can be set up");

    // Assert
    let rows = recent.rows();
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0]["label"], "(None)");
    assert_eq!((&rows[0]["isEnabled"], &rows[0]["isImplemented"]), (&json!(false), &json!(true)));
    assert_eq!(recent.shell.state("shell.recentSolutions"), json!([]));
}

/// Covers RECENTSLN-001, RECENTSLN-005 and RECENTSLN-007.
#[test]
fn start_when_a_list_is_stored_should_show_it_with_the_last_one_at_the_top() {
    // Act
    let recent = RecentShell::new(&["Older", "Newer"]).expect("the shell can be set up");

    // Assert
    let rows = recent.rows();
    let labels: Vec<&str> = rows.iter().filter_map(|row| row["label"].as_str()).collect();
    let expected = json!([{ "place": 1, "path": recent.path("Newer") }, { "place": 2, "path": recent.path("Older") }]);
    assert_eq!(recent.shell.state("shell.recentSolutions"), expected);
    assert_eq!(labels.len(), 2);
    assert!(labels[0].starts_with("1 Sample.slnx (") && labels[0].ends_with("Newer)"), "{labels:?}");
    assert!(labels[1].starts_with("2 Sample.slnx (") && labels[1].ends_with("Older)"), "{labels:?}");
    assert!(rows.iter().all(|row| row["isEnabled"] == true && row["command"] == OPEN_RECENT));
}

/// Covers RECENTSLN-001: a long folder loses its middle.
#[test]
fn read_when_a_folder_is_long_should_shorten_it_in_its_middle() {
    // Arrange
    let long = "deep".repeat(30);

    // Act
    let recent = RecentShell::new(&[&long]).expect("the shell can be set up");

    // Assert
    let rows = recent.rows();
    let label = rows[0]["label"].as_str().expect("a row has a label");
    assert!(label.chars().count() < long.len(), "{label}");
    assert!(label.ends_with("deep)"), "{label}");
    assert_eq!(recent.listed(), [long]);
}

/// Covers RECENTSLN-002 and RECENTSLN-005.
#[test]
fn open_when_a_solution_was_read_should_put_it_at_the_top_and_keep_it() {
    // Arrange
    let recent = RecentShell::new(&["One", "Two"]).expect("the shell can be set up");

    // Act
    recent.open("One").expect("the solution can be opened");

    // Assert
    assert_eq!(recent.listed(), ["One", "Two"]);
    assert_eq!(recent.file().read(), Ok(vec![recent.path("One"), recent.path("Two")]));
}

/// Covers RECENTSLN-002: one that could not be read is not added.
#[test]
fn open_when_the_solution_cannot_be_read_should_not_add_it() {
    // Arrange
    let recent = RecentShell::new(&["One"]).expect("the shell can be set up");
    let missing = recent.path("Missing");
    recent.shell.context.executor().allow_parking();

    // Act
    recent.shell.run("file.open-project-solution", &[("path", &missing.to_string_lossy())]);
    recent.open("Two").expect("the solution can be opened");

    // Assert
    assert_eq!(recent.listed(), ["Two", "One"]);
}

/// Covers RECENTSLN-005: what another Rustide added meanwhile stays, and shows.
#[test]
fn open_when_another_rustide_added_one_should_keep_both() {
    // Arrange
    let recent = RecentShell::new(&["One"]).expect("the shell can be set up");
    recent.add("Other").expect("the other Rustide can write");

    // Act
    recent.open("Two").expect("the solution can be opened");

    // Assert
    assert_eq!(recent.listed(), ["Two", "Other", "One"]);
    assert_eq!(recent.file().read().map(|list| list.len()), Ok(3));
}

/// Covers RECENTSLN-005: a broken file is an empty list, and one that cannot be written does not keep the list from working.
#[test]
fn start_when_the_file_cannot_be_used_should_begin_with_an_empty_list() {
    for text in ["{ broken", r#"{ "format": 9, "solutions": [] }"#] {
        // Arrange
        let recent = RecentShell { shell: FileCommandShell::new().expect("the shell can be set up"), folder: tempfile::tempdir().expect("a folder") };
        fs::write(recent.file().path(), text).expect("the file can be written");

        // Act
        recent.start();

        // Assert
        assert_eq!(recent.listed(), Vec::<String>::new(), "case: {text}");
        recent.open("One").expect("the solution can be opened");
        assert_eq!(recent.listed(), ["One"], "case: {text}");
    }
}

/// Covers RECENTSLN-005: Rustide ends only when the list is written.
#[test]
fn exit_rustide_when_a_solution_was_just_opened_should_write_it_first() {
    // Arrange
    let recent = RecentShell::new(&[]).expect("the shell can be set up");
    recent.open("One").expect("the solution can be opened");

    // Act
    recent.shell.context.update(exit_rustide);
    recent.shell.context.run_until_parked();

    // Assert
    assert_eq!(recent.file().read(), Ok(vec![recent.path("One")]));
}

/// Covers RECENTSLN-003.
#[test]
fn set_when_the_number_of_items_changes_should_show_as_many() {
    // Arrange
    let names: Vec<String> = (1..=12).map(|number| format!("S{number}")).collect();
    let stored: Vec<&str> = names.iter().map(String::as_str).collect();
    let recent = RecentShell::new(&stored).expect("the shell can be set up");
    let setting = Setting { name: "environment.recent-item-count", default: Value::Null, description: "" };
    let by_default = recent.listed().len();

    for (value, expected) in [(json!(3), 3), (json!(1), 1), (json!(24), 12), (json!(0), 10), (json!(25), 10), (json!("3"), 10), (json!(-1), 10)] {
        // Act
        recent.shell.context.update(|app| SettingsRegistry::set(app, &setting, value.clone()));

        // Assert
        assert_eq!(recent.listed().len(), expected, "case: {value}");
        assert_eq!(recent.rows().len(), expected, "case: {value}");
        assert_eq!(recent.listed().first().map(String::as_str), Some("S12"), "case: {value}");
    }
    assert_eq!(by_default, 10);
}

/// Covers RECENTSLN-004 and RECENTSLN-007.
#[test]
fn open_recent_solution_when_the_place_is_on_the_list_should_open_it() {
    // Arrange
    let recent = RecentShell::new(&["One", "Two"]).expect("the shell can be set up");

    // Act
    let outcome = recent.shell.run(OPEN_RECENT, &[("place", "2")]);

    // Assert
    recent.wait_for(&recent.path("One"));
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(recent.open_solution(), Some(recent.path("One")));
    assert_eq!(recent.listed(), ["One", "Two"]);
    let access = recent.shell.context.read(|app| CommandDispatcher::command(app, CommandId::new(OPEN_RECENT)).map(|command| command.agent_access));
    assert_eq!(access, Some(AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&OPEN_SOLUTIONS)])));
}

/// Covers RECENTSLN-007.
#[test]
fn open_recent_solution_when_the_place_is_wrong_should_fail() {
    // Arrange
    let recent = RecentShell::new(&["One"]).expect("the shell can be set up");

    for pairs in [&[][..], &[("place", "0")], &[("place", "2")], &[("place", "-1")], &[("place", "x")], &[("place", "99999999999999999999999")]] {
        // Act
        let outcome = recent.shell.run(OPEN_RECENT, pairs);

        // Assert
        assert!(matches!(outcome, CommandOutcome::Failed { .. }), "case: {pairs:?}: {outcome:?}");
        assert_eq!(recent.open_solution(), None);
    }
}

/// Covers RECENTSLN-004: a solution that is gone.
#[test]
fn open_recent_solution_when_its_file_is_gone_should_offer_to_take_it_off_the_list() {
    for (answer, expected) in [("keep", &["Gone", "One"][..]), ("remove", &["One"])] {
        // Arrange
        let recent = RecentShell::new(&["One", "Gone"]).expect("the shell can be set up");
        recent.shell.run(OPEN_RECENT, &[("place", "2")]);
        recent.wait_for(&recent.path("One"));
        let gone = recent.listed().iter().position(|name| name == "Gone").map_or(0, |index| index + 1);
        fs::remove_file(recent.path("Gone")).expect("the file can be removed");

        // Act
        recent.shell.run(OPEN_RECENT, &[("place", &gone.to_string())]);

        // Assert
        let question = recent.shell.state("shell.question");
        assert!(question["question"].as_str().is_some_and(|text| text.contains("Gone")), "{question}");
        recent.shell.run("window.answer-question", &[("question", &question["id"].to_string()), ("answer", answer)]);
        let mut listed = recent.listed();
        listed.sort();
        assert_eq!(listed, expected, "case: {answer}");
        assert_eq!(recent.file().read().map(|list| list.len()), Ok(expected.len()), "case: {answer}");
        assert_eq!(recent.open_solution(), Some(recent.path("One")), "the open solution stays");
    }
}

/// Covers RECENTSLN-004 with RECENTSLN-008 and RECENTSLN-009: a solution chosen from the list takes the place of the open one and its documents, after the
/// question about unsaved changes, and Cancel leaves everything.
#[test]
fn open_recent_solution_when_a_document_is_unsaved_should_ask_and_close_all_documents() {
    for (answer, expected) in [("cancel", ("One", 2)), ("dont-save", ("Two", 0))] {
        // Arrange
        let recent = RecentShell::new(&["Two"]).expect("the shell can be set up");
        recent.open("One").expect("the solution can be opened");
        let [changed, _clean] = ["a.txt", "b.txt"].map(|name| recent.shell.open(name));
        recent.shell.change(&changed);

        // Act
        recent.shell.run(OPEN_RECENT, &[("place", "2")]);
        let question = recent.shell.state("shell.question");
        recent.shell.run("window.answer-question", &[("question", &question["id"].to_string()), ("answer", answer)]);

        // Assert
        recent.wait_for(&recent.path(expected.0));
        assert_eq!(question["kind"], "documents.save-changes-before-closing-solution", "{answer}");
        assert_eq!((recent.open_solution(), recent.shell.tabs().0.len()), (Some(recent.path(expected.0)), expected.1), "{answer}");
    }
}

/// Covers RECENTSLN-001 and RECENTSLN-004: the menu follows the list, and the digit chooses a row as a click does.
#[test]
fn press_key_when_the_submenu_is_open_should_open_the_solution_with_that_digit() {
    // Arrange
    let mut recent = RecentShell::new(&[]).expect("the shell can be set up");
    let mut window = recent.shell.open_window();
    recent.open("One").expect("the solution can be opened");
    recent.open("Two").expect("the solution can be opened");
    let file = window.debug_bounds("menu-strip-File").expect("the strip is drawn");
    window.simulate_click(file.center(), Modifiers::none());
    let menu = recent.shell.file_menu();
    let index = menu.as_array().into_iter().flatten().position(|row| row["label"] == "Recent Projects and Solutions").expect("the row is there");
    let row = window.debug_bounds(Box::leak(format!("menu-0-row-{index}").into_boxed_str())).expect("the row is drawn");
    window.simulate_mouse_move(row.center(), None, Modifiers::none());
    window.run_until_parked();
    let is_open = window.debug_bounds("menu-1-row-1").is_some();

    // Act
    window.simulate_keystrokes("2");

    // Assert
    recent.wait_for(&recent.path("One"));
    assert!(is_open, "the submenu shows both solutions");
    assert_eq!(recent.open_solution(), Some(recent.path("One")));
    window.run_until_parked();
    assert!(window.debug_bounds("menu-0").is_none(), "the menu closed");
}
